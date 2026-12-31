//! AMD FidelityFX API v4.1.2, Vulkan Win64 ABI. Load locally, require exact provider.
use super::*;
use std::os::windows::ffi::OsStrExt;
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: isize, flags: u32) -> isize;
    fn GetProcAddress(lib: isize, name: *const i8) -> usize;
    fn FreeLibrary(lib: isize) -> i32;
}
#[repr(C)]
struct H(u64, *const H);
#[repr(C)]
struct Vk(vk::Device, vk::PhysicalDevice, vk::PFN_vkGetDeviceProcAddr);
#[repr(C)]
struct Backend(H, Vk);
#[repr(C)]
struct Versions(H, u64, *const Vk, *mut u64, *mut u64, *mut *const i8);
#[repr(C)]
struct Provider(H, u64, *const i8);
#[repr(C)]
struct Version(H, u32);
#[repr(C)]
struct Create(H, u32, [u32; 2], [u32; 2], usize);
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Res(vk::Image, [u32; 8], u32);
impl Res {
    fn image(i: Image, fmt: u32, usage: u32) -> Self {
        Self(
            i.im,
            [2, fmt, i.extent.width, i.extent.height, 1, 1, 0, usage],
            if usage == 2 { 2 } else { 4 },
        )
    }
}
#[repr(C)]
struct Dispatch {
    h: H,
    cmd: vk::CommandBuffer,
    images: [Res; 7],
    jitter: [f32; 2],
    scale: [f32; 2],
    render: [u32; 2],
    display: [u32; 2],
    sharpen: bool,
    sharpness: f32,
    ms: f32,
    exposure: f32,
    reset: bool,
    near: f32,
    far: f32,
    fov: f32,
    meters: f32,
    flags: u32,
}
type Call = unsafe extern "C" fn(*mut usize, *const H) -> u32;
type Query = unsafe extern "C" fn(*mut usize, *mut H) -> u32;
type CreateFn = unsafe extern "C" fn(*mut usize, *const H, usize) -> u32;
type Destroy = unsafe extern "C" fn(*mut usize, usize) -> u32;
struct Module(isize);
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
struct Context {
    _dll: Module,
    ctx: usize,
    dispatch: Call,
    destroy: Destroy,
}
impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(&mut self.ctx, 0);
        }
    }
}
impl Context {
    unsafe fn open(
        instance: &ash::Instance,
        dev: vk::PhysicalDevice,
        d: &Device,
        major: u32,
        inner: [u32; 2],
        outer: [u32; 2],
        trace: bool,
    ) -> Result<Self, String> {
        let path = std::env::current_exe()
            .unwrap()
            .with_file_name("amd_fidelityfx_loader_vk.dll");
        if !path
            .with_file_name("amd_fidelityfx_upscaler_vk.dll")
            .is_file()
        {
            return Err("upscaler DLL missing".into());
        }
        let file: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let module = LoadLibraryExW(file.as_ptr(), 0, 0x1100);
        if module == 0 {
            return Err(format!("loader: {}", std::io::Error::last_os_error()));
        }
        let dll = Module(module);
        macro_rules! sym {
            ($s:literal,$ty:ty) => {{
                let p = GetProcAddress(module, $s.as_ptr());
                if p == 0 {
                    return Err(format!("missing {:?}", $s));
                }
                std::mem::transmute::<usize, $ty>(p)
            }};
        }
        let query = sym!(c"ffxQuery", Query);
        let create = sym!(c"ffxCreateContext", CreateFn);
        let dispatch = sym!(c"ffxDispatch", Call);
        let destroy = sym!(c"ffxDestroyContext", Destroy);
        let get = instance.fp_v1_0().get_device_proc_addr;
        let context = Vk(
            d.handle(),
            dev,
            if trace { fsr_trace::resolver(get) } else { get },
        );
        let mut ids = [0u64; 16];
        let mut names = [ptr::null(); 16];
        let mut count = 16;
        let mut versions = Versions(
            H(4, ptr::null()),
            0x10000,
            &context,
            &mut count,
            ids.as_mut_ptr(),
            names.as_mut_ptr(),
        );
        let rc = query(ptr::null_mut(), &mut versions.0);
        if rc != 0 {
            return Err(format!("versions {rc}"));
        }
        let mut id = None;
        for i in 0..(count as usize).min(ids.len()) {
            if names[i].is_null() {
                continue;
            }
            let name = CStr::from_ptr(names[i]).to_string_lossy();
            println!("AMD provider {} {:#x}", name, ids[i]);
            if name.contains(if major == 2 { "2.3." } else { "3.1." }) {
                id = Some(ids[i]);
            }
        }
        let id = id.ok_or_else(|| format!("no FSR {major} provider"))?;
        let ver = Version(H(0x1000b, ptr::null()), (4 << 22) | (1 << 12) | 2);
        let select = Provider(H(5, &ver.0), id, ptr::null());
        let backend = Backend(H(0x01000003, &select.0), context);
        let create_info = Create(H(0x10000, &backend.0), 32, inner, outer, 0);
        let mut ctx = 0;
        let rc = create(&mut ctx, &create_info.0, 0);
        if rc != 0 || ctx == 0 {
            return Err(format!("create {rc}"));
        }
        let mut api = Self {
            _dll: dll,
            ctx,
            dispatch,
            destroy,
        };
        let mut active = Provider(H(6, ptr::null()), 0, ptr::null());
        let rc = query(&mut api.ctx, &mut active.0);
        if rc != 0 || active.1 != id || active.2.is_null() {
            return Err(format!("provider mismatch {rc}"));
        }
        println!(
            "Active AMD {} {:?} -> {:?}",
            CStr::from_ptr(active.2).to_string_lossy(),
            inner,
            outer
        );
        Ok(api)
    }
}
pub(super) struct Fsr {
    api: Context,
    motion: Image,
    reactive: Image,
    out: Image,
    pass: Pass,
    phase: u32,
    last: Option<glam::DMat4>,
    pos: Vec3,
    dir: Vec3,
    jitter: [f32; 2],
    push: [f32; 20],
    reset: bool,
}
impl Fsr {
    pub unsafe fn new(
        instance: &ash::Instance,
        dev: vk::PhysicalDevice,
        g: &mut Gpu,
        major: u32,
        quality: u32,
        outer: (u32, u32),
        trace: bool,
    ) -> Result<Self, String> {
        let ratio = [1.5, 1.7, 2., 3.][quality.min(3) as usize];
        let (w, h) = (
            (outer.0 as f32 / ratio).round() as u32,
            (outer.1 as f32 / ratio).round() as u32,
        );
        let api = Context::open(instance, dev, &g.d, major, [w, h], outer.into(), trace)?;
        let motion = g.image(
            w,
            h,
            F::R16G16_SFLOAT,
            I::SAMPLED | I::STORAGE | I::COLOR_ATTACHMENT,
            1,
            1,
        );
        let reactive = g.image(w, h, F::R8_UNORM, I::SAMPLED | I::STORAGE, 1, 1);
        let out = g.image(
            outer.0,
            outer.1,
            F::R8G8B8A8_UNORM,
            I::TRANSFER_SRC | I::STORAGE | I::COLOR_ATTACHMENT | I::SAMPLED,
            1,
            1,
        );
        let pass = Pass::new(&g.d, None);
        Ok(Self {
            api,
            motion,
            reactive,
            out,
            pass,
            phase: 0,
            last: None,
            pos: Vec3::ZERO,
            dir: Vec3::ZERO,
            jitter: [0.; 2],
            push: [0.; 20],
            reset: true,
        })
    }
    pub fn size(&self) -> (u32, u32) {
        (self.motion.extent.width, self.motion.extent.height)
    }
    pub fn project(&mut self, proj: &mut Mat4, view: Mat4, pos: Vec3, dir: Vec3, cut: bool) {
        fn halton(mut i: u32, b: u32) -> f32 {
            let mut f = 1.;
            let mut v = 0.;
            while i > 0 {
                f /= b as f32;
                v += f * (i % b) as f32;
                i /= b;
            }
            v - 0.5
        }
        let (w, h) = self.size();
        self.reset =
            cut || self.last.is_none() || self.pos.distance(pos) > 5. || self.dir.dot(dir) < 0.8;
        let now = proj.as_dmat4() * view.as_dmat4();
        let m = if self.reset {
            self.phase = 0;
            Mat4::IDENTITY
        } else {
            (self.last.unwrap() * now.inverse()).as_mat4()
        };
        self.last = Some(now);
        self.pos = pos;
        self.dir = dir;
        self.jitter = [halton(self.phase + 1, 2), halton(self.phase + 1, 3)];
        self.phase = (self.phase + 1)
            % ((8. * (self.out.extent.width as f32 / w as f32).powi(2)) as u32).max(1);
        self.push[..16].copy_from_slice(&m.to_cols_array());
        self.push[16..].copy_from_slice(&[
            self.jitter[0],
            self.jitter[1],
            1. / w as f32,
            1. / h as f32,
        ]);
        proj.z_axis.x -= 2. * self.jitter[0] / w as f32;
        proj.z_axis.y -= 2. * self.jitter[1] / h as f32;
    }
    pub unsafe fn run(
        &mut self,
        g: &Gpu,
        color: Image,
        depth: Image,
        dt: f32,
        near: f32,
        far: f32,
        fov: f32,
        sharp: f32,
        scene: Image,
        actor: bool,
        mark_dispatch: impl FnOnce(),
        draw_motion: impl FnOnce(Image),
    ) -> Result<Image, u32> {
        let (w, h) = self.size();
        let (d, c) = (&g.d, g.c);
        self.pass.bind(d, depth, Some(self.motion), None);
        self.pass.bind_reactive(d, scene, self.reactive);
        g.barrier(self.reactive, L::UNDEFINED, L::GENERAL, 0, 1);
        g.barrier(
            color,
            L::TRANSFER_SRC_OPTIMAL,
            L::SHADER_READ_ONLY_OPTIMAL,
            0,
            1,
        );
        g.barrier(self.motion, L::UNDEFINED, L::GENERAL, 0, 1);
        self.pass.record(g, vk::PipelineBindPoint::COMPUTE);
        d.cmd_push_constants(
            c,
            self.pass.layout,
            Stage::COMPUTE,
            0,
            std::slice::from_raw_parts(self.push.as_ptr().cast(), 80),
        );
        d.cmd_dispatch(c, w.div_ceil(8), h.div_ceil(8), 1);
        g.barrier(self.reactive, L::GENERAL, L::SHADER_READ_ONLY_OPTIMAL, 0, 1);
        if actor && !self.reset {
            // Keep the reprojected world. Replace only visible characters, using
            // the same vertex deformation and depth as in the main pass.
            g.barrier(self.motion, L::GENERAL, L::COLOR_ATTACHMENT_OPTIMAL, 0, 1);
            g.barrier(
                depth,
                L::SHADER_READ_ONLY_OPTIMAL,
                L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                0,
                1,
            );
            draw_motion(self.motion);
            g.barrier(
                depth,
                L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                L::SHADER_READ_ONLY_OPTIMAL,
                0,
                1,
            );
            g.barrier(
                self.motion,
                L::COLOR_ATTACHMENT_OPTIMAL,
                L::SHADER_READ_ONLY_OPTIMAL,
                0,
                1,
            );
        } else {
            g.barrier(self.motion, L::GENERAL, L::SHADER_READ_ONLY_OPTIMAL, 0, 1);
        }
        g.barrier(self.out, L::UNDEFINED, L::GENERAL, 0, 1);
        let info = Dispatch {
            h: H(0x10001, ptr::null()),
            cmd: c,
            images: [
                Res::image(color, 10, 0),
                Res::image(depth, 28, 4),
                Res::image(self.motion, 18, 0),
                Res::default(),
                Res::image(self.reactive, 25, 0),
                Res::default(),
                Res::image(self.out, 10, 2),
            ],
            jitter: self.jitter,
            scale: [w as f32, h as f32],
            render: [w, h],
            display: [self.out.extent.width, self.out.extent.height],
            sharpen: sharp > 0.,
            sharpness: sharp,
            ms: (dt * 1000.).max(1.),
            exposure: 1.,
            reset: self.reset,
            near,
            far,
            fov,
            meters: 1.,
            flags: 0,
        };
        mark_dispatch();
        let rc = (self.api.dispatch)(&mut self.api.ctx, &info.h);
        if rc != 0 {
            g.barrier(
                color,
                L::SHADER_READ_ONLY_OPTIMAL,
                L::TRANSFER_SRC_OPTIMAL,
                0,
                1,
            );
            return Err(rc);
        }
        g.barrier(self.out, L::GENERAL, L::TRANSFER_SRC_OPTIMAL, 0, 1);
        Ok(self.out)
    }
    pub unsafe fn release(self, g: &mut Gpu) {
        drop(self.api);
        self.pass.release(&g.d);
        for old in [self.motion, self.reactive, self.out] {
            g.free_image(old)
        }
    }
}
