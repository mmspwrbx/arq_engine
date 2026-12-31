//! Optional FSR command timings. Only the device-procedure resolver supplied
//! to FidelityFX is instrumented. Never change device dispatch for the engine.
use super::*;
use std::cell::RefCell;
use std::sync::OnceLock;

const LIMIT: usize = 32;
static RESOLVE: OnceLock<vk::PFN_vkGetDeviceProcAddr> = OnceLock::new();
static DISPATCH: OnceLock<vk::PFN_vkCmdDispatch> = OnceLock::new();
struct Recording {
    command: vk::CommandBuffer,
    pool: vk::QueryPool,
    timestamp: vk::PFN_vkCmdWriteTimestamp,
    groups: Vec<[u32; 3]>,
}
thread_local! {
    static TRACE: RefCell<Option<Recording>> = const { RefCell::new(None) };
}
pub(super) fn resolver(real: vk::PFN_vkGetDeviceProcAddr) -> vk::PFN_vkGetDeviceProcAddr {
    if *RESOLVE.get_or_init(|| real) as usize != real as usize {
        return real;
    }
    resolve
}
unsafe extern "system" fn resolve(dev: vk::Device, name: *const i8) -> vk::PFN_vkVoidFunction {
    let Some(real) = RESOLVE.get() else {
        return None;
    };
    let original = real(dev, name);
    if original.is_some() && CStr::from_ptr(name) == c"vkCmdDispatch" {
        let call = std::mem::transmute::<vk::PFN_vkVoidFunction, vk::PFN_vkCmdDispatch>(original);
        if *DISPATCH.get_or_init(|| call) as usize != call as usize {
            return original;
        }
        return Some(std::mem::transmute::<
            vk::PFN_vkCmdDispatch,
            unsafe extern "system" fn(),
        >(dispatch));
    }
    original
}
unsafe extern "system" fn dispatch(c: vk::CommandBuffer, x: u32, y: u32, z: u32) {
    // The resolver only returns this callback after storing the original.
    let Some(call) = DISPATCH.get() else { return };
    TRACE.with(|state| {
        let mut state = state.borrow_mut();
        let Some(rec) = state.as_mut() else {
            call(c, x, y, z);
            return;
        };
        if rec.command != c || rec.groups.len() >= LIMIT {
            call(c, x, y, z);
            return;
        }
        let i = 2 * rec.groups.len() as u32;
        (rec.timestamp)(c, P::BOTTOM_OF_PIPE, rec.pool, i);
        call(c, x, y, z);
        (rec.timestamp)(c, P::BOTTOM_OF_PIPE, rec.pool, i + 1);
        rec.groups.push([x, y, z]);
    })
}
pub(super) struct Trace {
    pool: vk::QueryPool,
    pub csv: String,
}
impl Trace {
    pub unsafe fn new(d: &Device) -> Self {
        let pool = d
            .create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(2 * LIMIT as u32),
                None,
            )
            .unwrap();
        TRACE.with(|state| {
            *state.borrow_mut() = Some(Recording {
                pool,
                command: vk::CommandBuffer::null(),
                timestamp: d.fp_v1_0().cmd_write_timestamp,
                groups: Vec::with_capacity(LIMIT),
            })
        });
        Self {
            pool,
            csv: String::from("i,index,x,y,z,gap_ms,dispatch_ms,tail_ms\n"),
        }
    }
    pub unsafe fn reset(&self, d: &Device, c: vk::CommandBuffer) {
        TRACE.with(|state| {
            let mut r = state.borrow_mut();
            let rec = r.as_mut().unwrap();
            rec.groups.clear();
            rec.command = c;
        });
        d.cmd_reset_query_pool(c, self.pool, 0, 2 * LIMIT as u32)
    }
    pub unsafe fn read(&mut self, d: &Device, frame: i32, start: u64, end: u64, period: f32) {
        use std::fmt::Write;
        TRACE.with(|state| {
            let state = state.borrow();
            let groups = &state.as_ref().unwrap().groups;
            if groups.is_empty() {
                return;
            }
            let mut t = [0u64; LIMIT * 2];
            d.get_query_pool_results(
                self.pool,
                0,
                &mut t[..groups.len() * 2],
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )
            .unwrap();
            let ms = |b: u64, a: u64| b.wrapping_sub(a) as f64 * period as f64 / 1e6;
            let mut prev = start;
            for (i, [x, y, z]) in groups.iter().enumerate() {
                let tail = if i + 1 == groups.len() {
                    ms(end, t[2 * i + 1])
                } else {
                    0.
                };
                writeln!(
                    self.csv,
                    "{frame},{i},{x},{y},{z},{:.5},{:.5},{tail:.5}",
                    ms(t[2 * i], prev),
                    ms(t[2 * i + 1], t[2 * i])
                )
                .unwrap();
                prev = t[2 * i + 1];
            }
        })
    }
    pub unsafe fn release(self, d: &Device) {
        TRACE.with(|state| *state.borrow_mut() = None);
        d.destroy_query_pool(self.pool, None);
    }
}
