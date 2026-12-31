//! Opt-in Windows x64 scheduler samples. Capture counters only. No process names or command lines.
use std::{
    fmt::Write,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Instant,
};
#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, buffer: *mut u8, size: u32, needed: *mut u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn CreateWaitableTimerExW(a: usize, n: usize, flags: u32, access: u32) -> isize;
    fn SetWaitableTimer(h: isize, t: *const i64, p: i32, cb: usize, arg: usize, resume: i32)
        -> i32;
    fn WaitForSingleObject(h: isize, ms: u32) -> u32;
    fn CloseHandle(h: isize) -> i32;
}
pub struct Samples(Arc<AtomicBool>, thread::JoinHandle<String>);
impl Samples {
    pub fn start(origin: Instant) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let tid = unsafe { GetCurrentThreadId() } as u64;
        let pid = std::process::id() as u64;
        Self(
            stop,
            thread::spawn(move || unsafe {
                let mut csv=String::from("us,cost_us,state,reason,ctx,thread100ns,cycles,external_cycles,idle100ns,kernel100ns,user100ns,dpc100ns,isr100ns,interrupts,ready\n");
                csv.reserve(5000000);
                let mut data = vec![0u8; 4194304];
                let mut cores = [0u64; 384];
                let mut n = 0;
                let timer = CreateWaitableTimerExW(0, 0, 2, 0x100002);
                if timer == 0 {
                    return csv;
                }
                while !done.load(Ordering::Relaxed) {
                    let at = origin.elapsed().as_micros();
                    let mut cpu = [0u64; 6];
                    if NtQuerySystemInformation(8, cores.as_mut_ptr().cast(), 3072, &mut n) == 0 {
                        for c in cores[..n as usize / 8].chunks_exact(6) {
                            for k in 0..6 {
                                cpu[k] += c[k]
                            }
                        }
                    }
                    let status =
                        NtQuerySystemInformation(5, data.as_mut_ptr(), data.len() as u32, &mut n);
                    if status != 0 {
                        if n as usize > data.len() && n < 33554432 {
                            data.resize(n as usize + 262144, 0);
                            continue;
                        }
                        break;
                    }
                    // SYSTEM_PROCESS_INFORMATION followed by SYSTEM_THREAD_INFORMATION on Win64.
                    let u = |i: usize| u32::from_ne_bytes(data[i..i + 4].try_into().unwrap());
                    let q = |i: usize| u64::from_ne_bytes(data[i..i + 8].try_into().unwrap());
                    let mut base = 0;
                    let mut main = None;
                    let mut ready = 0;
                    let mut external = 0u64;
                    while base + 256 <= n as usize {
                        let next = u(base) as usize;
                        let end = if next == 0 { n as usize } else { base + next };
                        if end > n as usize || end < base + 256 {
                            break;
                        }
                        let id = q(base + 80);
                        if id != 0 && id != pid {
                            external = external.wrapping_add(q(base + 24))
                        }
                        for j in 0..u(base + 4) as usize {
                            let t = base + 256 + j * 80;
                            if t + 80 > end {
                                break;
                            }
                            if u(t + 68) == 1 {
                                ready += 1
                            }
                            if id == pid && q(t + 48) == tid {
                                main = Some((
                                    u(t + 68),
                                    u(t + 72),
                                    u(t + 64),
                                    q(t) + q(t + 8),
                                    q(base + 24),
                                ))
                            }
                        }
                        if next == 0 {
                            break;
                        }
                        base = end;
                    }
                    if let Some((s, r, c, time, cycles)) = main {
                        writeln!(csv,"{at},{},{s},{r},{c},{time},{cycles},{external},{},{},{},{},{},{},{ready}",origin.elapsed().as_micros()-at,cpu[0],cpu[1],cpu[2],cpu[3],cpu[4],cpu[5]).unwrap();
                    }
                    if SetWaitableTimer(timer, &-40000, 0, 0, 0, 0) == 0 {
                        break;
                    }
                    WaitForSingleObject(timer, 100);
                }
                CloseHandle(timer);
                csv
            }),
        )
    }
    pub fn finish(self, path: &Path) {
        self.0.store(true, Ordering::Relaxed);
        std::fs::write(path.join("system.csv"), self.1.join().unwrap()).unwrap()
    }
}
