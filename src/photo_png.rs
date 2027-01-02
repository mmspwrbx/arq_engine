//! Lossless output on the capture worker. GDI+ owns the encoder, not the pixels.
use std::{
    io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};

#[repr(C)]
struct Startup {
    version: u32,
    callback: usize,
    no_thread: i32,
    no_codecs: i32,
}
#[link(name = "gdiplus", kind = "raw-dylib")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const Startup, output: usize) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateBitmapFromScan0(
        w: i32,
        h: i32,
        stride: i32,
        format: i32,
        pixels: *mut u8,
        image: *mut usize,
    ) -> i32;
    fn GdipSaveImageToFile(
        image: usize,
        file: *const u16,
        encoder: *const u32,
        params: usize,
    ) -> i32;
    fn GdipDisposeImage(image: usize) -> i32;
}
fn encode(path: &Path, width: u32, height: u32, pixels: &mut [u8]) -> io::Result<()> {
    // CLSID of the system PNG codec, in little endian Windows GUID layout.
    const PNG: [u32; 4] = [0x557cf406, 0x11d31a04, 0x0000739a, 0x2ef31ef8];
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut image = 0;
    let mut token = 0;
    let input = Startup {
        version: 1,
        callback: 0,
        no_thread: 0,
        no_codecs: 1,
    };
    let status = unsafe {
        let mut code = GdiplusStartup(&mut token, &input, 0);
        if code == 0 {
            code = GdipCreateBitmapFromScan0(
                width as i32,
                height as i32,
                width as i32 * 4,
                0x22009,
                pixels.as_mut_ptr(),
                &mut image,
            );
            if code == 0 {
                code = GdipSaveImageToFile(image, file.as_ptr(), PNG.as_ptr(), 0);
                GdipDisposeImage(image);
            }
            GdiplusShutdown(token);
        }
        code
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("PNG encoder status {status}")))
    }
}
pub(super) fn save(
    dir: PathBuf,
    mut data: Vec<u8>,
    (w, h): (u32, u32),
    crop: (u32, u32),
) -> io::Result<String> {
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };
    let (cw, ch) = crop;
    if w == 0
        || h == 0
        || cw == 0
        || ch == 0
        || cw > w
        || ch > h
        || data.len() != w as usize * h as usize * 4
    {
        return Err(io::Error::other("invalid capture dimensions"));
    }
    for y in 0..ch {
        let start = (((h - ch) / 2 + y) * w + (w - cw) / 2) as usize * 4;
        data.copy_within(start..start + cw as usize * 4, (y * cw) as usize * 4);
    }
    data.truncate((cw * ch) as usize * 4);
    for px in data.chunks_exact_mut(4) {
        px.swap(0, 2)
    }
    fs::create_dir_all(&dir)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    for i in 0..100 {
        let name = format!("Photo-{stamp}-{i:02}.png");
        let file = dir.join(&name);
        // Reserve a new path even if two processes capture in the same millisecond.
        match fs::File::create_new(&file) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
            Ok(f) => drop(f),
        }
        if let Err(e) = encode(&file, cw, ch, &mut data) {
            let _ = fs::remove_file(file);
            return Err(e);
        }
        return Ok(name);
    }
    Err(io::Error::other("photo filename collision"))
}
