use std::{ffi::c_void, ptr::null_mut};
type H = isize;
#[repr(C)]
struct Class {
    style: u32,
    proc: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    extra: i32,
    extra2: i32,
    h: H,
    icon: H,
    cursor: H,
    bg: H,
    menu: *const u8,
    name: *const u8,
}
#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: H,
    id: u32,
    w: usize,
    l: isize,
    time: u32,
    x: i32,
    y: i32,
    priv_: u32,
}
#[link(name = "user32")]
extern "system" {
    fn RegisterClassA(c: *const Class) -> u16;
    fn CreateWindowExA(
        ex: u32,
        n: *const u8,
        t: *const u8,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        m: H,
        inst: H,
        p: *mut c_void,
    ) -> H;
    fn DefWindowProcA(h: H, m: u32, w: usize, l: isize) -> isize;
    fn PeekMessageA(m: *mut Msg, h: H, a: u32, b: u32, r: u32) -> i32;
    fn DispatchMessageA(m: *const Msg) -> isize;
    fn GetAsyncKeyState(k: i32) -> i16;
    fn GetClientRect(h: H, r: *mut i32) -> i32;
    fn IsIconic(h: H) -> i32;
    fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, height: i32, flags: u32) -> i32;
    fn GetForegroundWindow() -> H;
    fn GetCursorPos(p: *mut i32) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn PostQuitMessage(n: i32);
    fn LoadCursorA(h: H, id: usize) -> H;
    fn AdjustWindowRect(r: *mut i32, style: u32, menu: i32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn QueryThreadCycleTime(thread: H, cycles: *mut u64) -> i32;
    fn GetCurrentThread() -> H;
    fn GetModuleHandleA(n: *const u8) -> H;
}
unsafe extern "system" fn proc(h: H, m: u32, w: usize, l: isize) -> isize {
    // A decorated window can exceed desktop height by the caption and border.
    // Avoid Windows silently shrinking a 1440p client area to 1421 pixels.
    if m == 0x24 {
        let v = l as *mut i32;
        *v.add(8) = 8192;
        *v.add(9) = 8192;
        return 0;
    }
    if m == 16 || m == 2 {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcA(h, m, w, l)
}
pub unsafe fn open(title: &std::ffi::CStr, w: u32, h: u32, hidden: bool) -> (H, H) {
    SetProcessDPIAware();
    let inst = GetModuleHandleA(std::ptr::null());
    let n = b"ARQWindow\0".as_ptr();
    let c = Class {
        style: 0,
        proc,
        extra: 0,
        extra2: 0,
        h: inst,
        icon: 0,
        cursor: LoadCursorA(0, 32512),
        bg: 0,
        menu: std::ptr::null(),
        name: n,
    };
    RegisterClassA(&c);
    let style = if hidden { 0xcf0000 } else { 0x10cf0000 };
    let mut r = [0, 0, w as i32, h as i32];
    AdjustWindowRect(r.as_mut_ptr(), style, 0);
    let hwnd = CreateWindowExA(
        0,
        n,
        title.as_ptr().cast(),
        style,
        0,
        0,
        r[2] - r[0],
        r[3] - r[1],
        0,
        0,
        inst,
        null_mut(),
    );
    assert_ne!(hwnd, 0);
    (inst, hwnd)
}
static WHEEL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
pub fn wheel() -> f32 {
    WHEEL.swap(0, std::sync::atomic::Ordering::Relaxed) as f32 / 120.
}
#[cfg(feature = "editor")]
pub unsafe fn editor_input() -> Option<String> {
    extern "system" {
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn PeekMessageW(msg: *mut Msg, h: H, a: u32, b: u32, r: u32) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
    }
    let mut msg = Msg::default();
    let mut text = String::new();
    while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
        match msg.id {
            18 => return None,
            522 => {
                WHEEL.fetch_add((msg.w >> 16) as i16 as i32, std::sync::atomic::Ordering::Relaxed);
            }
            0x100 => { TranslateMessage(&msg); }
            0x102 => {
                if let Some(ch) = char::from_u32(msg.w as u32) { text.push(ch); }
                continue;
            }
            _ => {}
        }
        DispatchMessageW(&msg);
    }
    Some(text)
}

pub unsafe fn pump() -> bool {
    let mut msg = Msg::default();
    while PeekMessageA(&mut msg, 0, 0, 0, 1) != 0 {
        if msg.id == 18 {
            return false;
        }
        if msg.id == 522 {
            WHEEL.fetch_add(
                (msg.w >> 16) as i16 as i32,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        DispatchMessageA(&msg);
    }
    true
}
pub unsafe fn extent(h: H) -> (u32, u32) {
    let mut r = [0; 4];
    if IsIconic(h) != 0 || GetClientRect(h, r.as_mut_ptr()) == 0 {
        return (0, 0);
    }
    (r[2] as u32, r[3] as u32)
}
pub unsafe fn cycle_minimize(h: H) {
    ShowWindow(h, 6);
    pump();
    assert!(IsIconic(h) != 0);
    std::thread::sleep(std::time::Duration::from_millis(250));
    ShowWindow(h, 9);
    pump();
    assert!(IsIconic(h) == 0);
}
pub unsafe fn resize(h: H, w: i32, height: i32) {
    let mut r = [0, 0, w, height];
    AdjustWindowRect(r.as_mut_ptr(), 0xcf0000, 0);
    SetWindowPos(h, 0, 0, 0, r[2] - r[0], r[3] - r[1], 2 | 4 | 16);
}
// Only the submitting thread moves one priority level. Workers stay below normal.
// Never modify the process class or global timer resolution.
#[link(name = "kernel32")]
extern "system" {
    fn GetThreadPriority(thread: H) -> i32;
    fn SetThreadPriority(thread: H, priority: i32) -> i32;
}
pub struct RenderPriority(Option<i32>, std::marker::PhantomData<std::rc::Rc<()>>);
impl RenderPriority {
    pub unsafe fn enter(enable: bool) -> Self {
        let old = GetThreadPriority(GetCurrentThread());
        let changed = enable && old == 0 && SetThreadPriority(GetCurrentThread(), 1) != 0;
        println!(
            "Render thread priority {} -> {}",
            old,
            GetThreadPriority(GetCurrentThread())
        );
        Self(changed.then_some(old), std::marker::PhantomData)
    }
}
impl Drop for RenderPriority {
    fn drop(&mut self) {
        if let Some(value) = self.0 {
            unsafe {
                SetThreadPriority(GetCurrentThread(), value);
            }
        }
    }
}
pub unsafe fn cycles() -> u64 {
    let mut value = 0;
    QueryThreadCycleTime(GetCurrentThread(), &mut value);
    value
}

#[link(name = "user32")]
extern "system" {
    fn ShowCursor(show: i32) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn ClientToScreen(h: H, point: *mut i32) -> i32;
}
/// Recenter only while the game owns focus. Menus and Alt-Tab regain an ordinary pointer.
#[derive(Default)]
pub struct MouseLook {
    center: Option<[i32; 2]>,
    saved: [i32; 2],
}
impl MouseLook {
    pub unsafe fn update(&mut self, h: H, enabled: bool, now: [i32; 2]) -> [i32; 2] {
        let (w, height) = extent(h);
        if !enabled || !active(h) || w == 0 || height == 0 {
            self.release(active(h));
            return [0; 2];
        }
        let mut center = [(w / 2) as i32, (height / 2) as i32];
        if ClientToScreen(h, center.as_mut_ptr()) == 0 || SetCursorPos(center[0], center[1]) == 0 {
            self.release(false);
            return [0; 2];
        }
        match self.center.replace(center) {
            None => {
                self.saved = now;
                ShowCursor(0);
                [0; 2]
            }
            Some(p) if p == center => [now[0] - p[0], now[1] - p[1]],
            _ => [0; 2],
        }
    }
    unsafe fn release(&mut self, restore: bool) {
        if self.center.take().is_some() {
            ShowCursor(1);
            if restore {
                SetCursorPos(self.saved[0], self.saved[1]);
            }
        }
    }
}
impl Drop for MouseLook {
    fn drop(&mut self) {
        unsafe {
            self.release(false);
        }
    }
}

pub unsafe fn mouse() -> [i32; 2] {
    let mut p = [0; 2];
    GetCursorPos(p.as_mut_ptr());
    p
}
pub unsafe fn key(h: H, k: u8) -> bool {
    GetForegroundWindow() == h && GetAsyncKeyState(k as i32) < 0
}

#[link(name = "user32")]
extern "system" {
    fn ScreenToClient(h: H, p: *mut i32) -> i32;
    fn SetWindowLongW(h: H, index: i32, value: i32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn ShowWindow(h: H, cmd: i32) -> i32;
}
pub unsafe fn client(h: H) -> [f32; 2] {
    let mut p = mouse();
    ScreenToClient(h, p.as_mut_ptr());
    let unit = 720. / extent(h).1.max(1) as f32;
    [p[0] as f32 * unit, p[1] as f32 * unit]
}
pub unsafe fn window(h: H, full: bool, (w, height): (u32, u32)) {
    ShowWindow(h, 9);
    let style = if full { 0x90000000u32 } else { 0x10cf0000 };
    SetWindowLongW(h, -16, style as i32);
    let (sw, sh) = (GetSystemMetrics(0), GetSystemMetrics(1));
    let mut r = [0, 0, w as i32, height as i32];
    AdjustWindowRect(r.as_mut_ptr(), style, 0);
    let (w, hg) = if full {
        (sw, sh)
    } else {
        (r[2] - r[0], r[3] - r[1])
    };
    SetWindowPos(
        h,
        0,
        ((sw - w) / 2).max(0),
        ((sh - hg) / 2).max(0),
        w,
        hg,
        0x24,
    );
}
pub unsafe fn pad(h: H) -> u16 {
    if GetForegroundWindow() != h {
        return 0;
    }
    type Get = unsafe extern "system" fn(u32, *mut [u32; 4]) -> u32;
    static API: std::sync::OnceLock<Option<Get>> = std::sync::OnceLock::new();
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(name: *const u16, file: H, flags: u32) -> H;
        fn GetProcAddress(lib: H, name: *const i8) -> usize;
    }
    let api = API.get_or_init(|| {
        let lib = LoadLibraryExW(
            "xinput1_4.dll\0"
                .encode_utf16()
                .collect::<Vec<_>>()
                .as_ptr(),
            0,
            0x800,
        );
        if lib == 0 {
            return None;
        }
        let f = GetProcAddress(lib, c"XInputGetState".as_ptr());
        if f == 0 {
            return None;
        }
        Some(std::mem::transmute::<usize, Get>(f))
    });
    let mut p = [0u32; 4];
    if let Some(get) = api {
        if get(0, &mut p) == 0 {
            return p[1] as u16;
        }
    }
    0
}

pub unsafe fn active(h: H) -> bool {
    GetForegroundWindow() == h
}
