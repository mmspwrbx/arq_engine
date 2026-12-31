//! Environmental mixer. PCM is interleaved stereo, 24 kHz signed 16-bit.
#[path = "bank.rs"]
pub(super) mod bank;
use std::{
    path::Path,
    sync::mpsc::{self, TryRecvError},
    thread,
    time::Duration,
};
#[derive(Clone, Copy, Default)]
pub struct State {
    gain: [f32; 5],
    thunder: u32,
    volume: f32,
    pub bus: [f32; 3],
}
impl State {
    pub fn from_front(f: &crate::sky::weather::Front, volume: f32) -> Self {
        let rain = f.fall.x;
        let heavy = ((rain - 0.44) * 1.95).clamp(0., 1.);
        let air = (f.wind * 0.52 + f.squall * 0.51).min(1.05);
        Self {
            gain: [
                air,
                rain.sqrt() * (0.68 - 0.41 * heavy),
                0.85 * heavy,
                0.65 * rain.sqrt(),
                0.76 * f.fall.z,
            ],
            thunder: f.flash_number,
            volume,
            bus: [0.; 3],
        }
    }
}
pub struct Mixer {
    clips: Vec<Vec<i16>>,
    cursor: usize,
    gain: [f32; 5],
    thunder: u32,
    delay: usize,
    level: f32,
    pub bank: bank::Bank,
}
impl Mixer {
    pub fn open(path: &Path) -> Option<Self> {
        let mut clips = vec![];
        for name in [
            "air",
            "rain",
            "rain_heavy",
            "rain_leaves",
            "hail",
            "thunder0",
            "thunder1",
        ] {
            let b = std::fs::read(path.join("weather").join(format!("{name}.pcm"))).ok()?;
            if b.is_empty() || b.len() % 4 != 0 {
                return None;
            }
            clips.push(
                b.chunks_exact(2)
                    .map(|p| i16::from_le_bytes([p[0], p[1]]))
                    .collect::<Vec<_>>(),
            )
        }
        Some(Self {
            clips,
            cursor: 0,
            gain: [0.; 5],
            thunder: 0,
            delay: 0,
            level: 0.,
            bank: bank::Bank::open(path).unwrap_or_default(),
        })
    }
    pub fn render(&mut self, state: State, out: &mut [i16]) {
        if state.thunder != self.thunder {
            self.thunder = state.thunder;
            self.delay = self.cursor + 48000 + ((self.thunder % 4) as usize * 18400);
        }
        let boom = &self.clips[5 + self.thunder as usize % 2];
        for frame in out.chunks_exact_mut(2) {
            self.level += (state.volume - self.level) * 0.0015;
            let mut l = 0.;
            let mut r = 0.;
            for (i, c) in self.clips[..5].iter().enumerate() {
                self.gain[i] += (state.gain[i] - self.gain[i]) * 0.00019;
                let at = self.cursor % c.len();
                l += self.gain[i] * c[at] as f32;
                r += self.gain[i] * c[at + 1] as f32;
            }
            if self.thunder > 0 && self.cursor >= self.delay {
                let at = self.cursor - self.delay;
                if at < boom.len() {
                    l += 0.82 * boom[at] as f32;
                    r += 0.82 * boom[at + 1] as f32;
                }
            }
            frame[0] = (l * self.level) as i16;
            frame[1] = (r * self.level) as i16;
            self.cursor += 2;
        }
        self.bank.mix(out, state.bus[0], state.bus[1], state.bus[2]);
    }
}
type Packet = (State, Vec<(String, f32, f32, f32)>, bank::Sources);
pub struct Player {
    send: Option<mpsc::SyncSender<Packet>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Player {
    pub fn start(path: &Path) -> Option<Self> {
        let path = path.to_owned();
        let (send, recv) = mpsc::sync_channel(4);
        let worker = thread::Builder::new()
            .name("Weather audio".into())
            .spawn(move || {
                if let Some(mut mixer) = Mixer::open(&path) {
                    unsafe { play(&mut mixer, recv) }
                }
            })
            .ok()?;
        Some(Self {
            send: Some(send),
            worker: Some(worker),
        })
    }
    pub fn update(
        &self,
        s: State,
        events: &[(String, f32, f32, f32)],
        views: &[crate::motion::ActorView],
    ) {
        if let Some(tx) = &self.send {
            let _ = tx.try_send((s, events.to_vec(), bank::sources(views)));
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        drop(self.send.take());
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
#[repr(C)]
#[derive(Default)]
struct Header {
    data: usize,
    len: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: usize,
    reserved: usize,
}
#[repr(C)]
struct Pcm {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes: u32,
    align: u16,
    bits: u16,
    extra: u16,
}
#[link(name = "winmm", kind = "raw-dylib")]
extern "system" {
    fn waveOutOpen(
        h: *mut usize,
        id: u32,
        fmt: *const Pcm,
        callback: usize,
        user: usize,
        flags: u32,
    ) -> u32;
    fn waveOutPrepareHeader(h: usize, p: *mut Header, size: u32) -> u32;
    fn waveOutWrite(h: usize, p: *mut Header, size: u32) -> u32;
    fn waveOutReset(h: usize) -> u32;
    fn waveOutUnprepareHeader(h: usize, p: *mut Header, size: u32) -> u32;
    fn waveOutClose(h: usize) -> u32;
}
pub static VOICES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub static MIX_US: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
unsafe fn play(m: &mut Mixer, rx: mpsc::Receiver<Packet>) {
    let fmt = Pcm {
        tag: 1,
        channels: 2,
        rate: 24000,
        bytes: 96000,
        align: 4,
        bits: 16,
        extra: 0,
    };
    let mut device = 0;
    if waveOutOpen(&mut device, u32::MAX, &fmt, 0, 0, 0) != 0 {
        return;
    }
    // All headers and samples remain stationary until the device has returned them.
    let mut data = [[0i16; 960]; 4];
    let mut headers: [Header; 4] = Default::default();
    let size = std::mem::size_of::<Header>() as u32;
    let mut n = 0;
    for i in 0..4 {
        headers[i].data = data[i].as_mut_ptr() as usize;
        headers[i].len = 1920;
        if waveOutPrepareHeader(device, &mut headers[i], size) != 0 {
            break;
        }
        n += 1;
    }
    let mut state = State::default();
    let mut i = 0;
    'play: while n == 4 {
        loop {
            match rx.try_recv() {
                Ok((s, events, sources)) => {
                    state = s;
                    m.bank.enqueue(&events);
                    m.bank.actors(&sources);
                }
                Err(TryRecvError::Disconnected) => break 'play,
                Err(TryRecvError::Empty) => break,
            }
        }
        let h = headers.as_mut_ptr().add(i);
        if std::ptr::read_volatile(std::ptr::addr_of!((*h).flags)) & 16 != 0 {
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        let before = std::time::Instant::now();
        m.render(state, &mut data[i]);
        MIX_US.store(
            before.elapsed().as_micros() as usize,
            std::sync::atomic::Ordering::Relaxed,
        );
        VOICES.store(m.bank.active(), std::sync::atomic::Ordering::Relaxed);
        if waveOutWrite(device, h, size) != 0 {
            break;
        }
        i = (i + 1) % 4;
    }
    waveOutReset(device);
    for h in &mut headers[..n] {
        waveOutUnprepareHeader(device, h, size);
    }
    waveOutClose(device);
}
