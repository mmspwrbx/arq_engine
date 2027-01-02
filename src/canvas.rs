//! Windows glyphs and project artwork share a single Vulkan atlas and instanced draw.
use super::*;
type H = isize;
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(src: H) -> H;
    fn CreateDIBSection(
        dc: H,
        info: *const i32,
        usage: u32,
        bits: *mut *mut u8,
        section: H,
        offset: u32,
    ) -> H;
    fn CreateFontW(
        height: i32,
        w: i32,
        angle: i32,
        orient: i32,
        weight: i32,
        i: u32,
        u: u32,
        s: u32,
        charset: u32,
        prec: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        name: *const u16,
    ) -> H;
    fn SelectObject(dc: H, obj: H) -> H;
    fn DeleteObject(obj: H) -> i32;
    fn DeleteDC(dc: H) -> i32;
    fn SetTextColor(dc: H, color: u32) -> u32;
    fn SetBkMode(dc: H, mode: i32) -> i32;
    fn TextOutW(dc: H, x: i32, y: i32, text: *const u16, n: i32) -> i32;
    fn GetTextExtentPoint32W(dc: H, text: *const u16, n: i32, sz: *mut i32) -> i32;
    fn GdiFlush() -> i32;
}
const N: i32 = 2048;
const CAP: usize = 8192;
const EM: f32 = 52.;
pub type Color = [f32; 4];
pub const TEXT: Color = [0.99, 0.957, 0.866, 1.];
pub const GOLD: Color = [1., 0.856, 0.54, 1.];
pub const MUTED: Color = [0.74, 0.82, 0.77, 1.];
pub const TEAL: Color = [0.025, 0.112, 0.124, 0.966];
pub fn fade(mut c: Color, a: f32) -> Color {
    c[3] *= a;
    c
}
#[derive(Clone, Copy, Default)]
struct Glyph {
    uv: Color,
    advance: f32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Quad {
    rect: Color,
    uv: Color,
    left: Color,
    right: Color,
}
fn uv(x: i32, y: i32, w: i32, h: i32) -> Color {
    [x, y, w, h].map(|x| x as f32 / N as f32)
}
unsafe fn atlas(logo: &[u8], pixels: *mut u8) -> [HashMap<char, Glyph>; 2] {
    let mut fonts = [HashMap::new(), HashMap::new()];
    let mut info = [0i32; 11];
    info[..4].copy_from_slice(&[40, N, -N, 1 | (32 << 16)]);
    let dc = CreateCompatibleDC(0);
    let mut data = ptr::null_mut();
    let bitmap = CreateDIBSection(dc, info.as_ptr(), 0, &mut data, 0, 0);
    assert!(dc != 0 && bitmap != 0 && !data.is_null());
    let old = SelectObject(dc, bitmap);
    ptr::write_bytes(data, 0, (N * N * 4) as usize);
    SetBkMode(dc, 1);
    SetTextColor(dc, 0xffffff);
    let (mut x, mut y) = (8, 904);
    for (idx, name) in ["Segoe UI\0", "Constantia\0"].iter().enumerate() {
        let font = CreateFontW(
            -(EM as i32),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            4,
            0,
            name.encode_utf16().collect::<Vec<_>>().as_ptr(),
        );
        let original = SelectObject(dc, font);
        for ch in (' '..='~').chain('А'..='я').chain("ёЁ×−·—°…‹›↑↓←→".chars())
        {
            let mut sz = [0; 2];
            let c = ch as u16;
            GetTextExtentPoint32W(dc, &c, 1, sz.as_mut_ptr());
            if x + sz[0] + 14 >= N {
                x = 8;
                y += 84
            }
            assert!(y + 81 < N);
            TextOutW(dc, x, y, &c, 1);
            fonts[idx].insert(
                ch,
                Glyph {
                    uv: uv(x - 5, y - 3, sz[0] + 10, sz[1] + 6),
                    advance: sz[0] as f32,
                },
            );
            x += sz[0] + 14;
        }
        SelectObject(dc, original);
        DeleteObject(font);
    }
    GdiFlush();
    for i in 0..(N * N) as usize {
        let a = *data.add(i * 4);
        pixels
            .cast::<u32>()
            .add(i)
            .write(u32::from_le_bytes([a; 4]))
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    if logo.len() == 1774 * 887 * 4 {
        for row in 0..887 {
            // Premultiply before filtering so RGB in transparent texels cannot bleed into the edges.
            let line = std::slice::from_raw_parts_mut(pixels.add(row * N as usize * 4), 1774 * 4);
            for (dst, src) in line
                .chunks_exact_mut(4)
                .zip(logo[row * 1774 * 4..].chunks_exact(4))
            {
                let a = src[3];
                dst[3] = a;
                for i in 0..3 {
                    dst[i] = ((src[i] as u16 * a as u16 + 127) / 255) as u8
                }
            }
        }
    }
    for y in 0..64 {
        for x in 0..64 {
            let d = ((x as f32 - 31.5).abs() + (y as f32 - 31.5).abs() - 31.).clamp(0., 1.);
            let i = (y * 2048 + x + 1800) as usize;
            pixels
                .cast::<u32>()
                .add(i)
                .write(u32::from_le_bytes([((1. - d) * 255.) as u8; 4]));
            pixels.cast::<u32>().add(i + 70).write(0xffffffff);
        }
    }
    fonts
}
pub struct Canvas {
    pass: Pass,
    fonts: [HashMap<char, Glyph>; 2],
    ptr: *mut Quad,
    count: usize,
    pub width: f32,
    pub alpha: f32,
    pub shift: f32,
}
impl Canvas {
    pub unsafe fn new(g: &mut Gpu, dir: &std::path::Path, stage: vk::Buffer, p: *mut u8) -> Self {
        let fonts = atlas(&fs::read(dir.join("logo.rgba")).unwrap_or_default(), p);
        let img = g.image(
            N as u32,
            N as u32,
            F::R8G8B8A8_UNORM,
            I::TRANSFER_DST | I::SAMPLED,
            1,
            1,
        );
        g.begin();
        g.barrier(img, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, 1);
        g.d.cmd_copy_buffer_to_image(
            g.c,
            stage,
            img.im,
            L::TRANSFER_DST_OPTIMAL,
            &[vk::BufferImageCopy::default()
                .image_subresource(sub(Aspect::COLOR, 0, 1))
                .image_extent(img.extent)],
        );
        g.barrier(
            img,
            L::TRANSFER_DST_OPTIMAL,
            L::SHADER_READ_ONLY_OPTIMAL,
            0,
            1,
        );
        g.end(&[], &[], vk::Fence::null());
        g.d.queue_wait_idle(g.q).unwrap();
        let pass = Pass::new(&g.d, Some(&dir.join("spv")));
        let b = g.buffer(
            (CAP * std::mem::size_of::<Quad>()) as u64,
            B::STORAGE_BUFFER,
            true,
        );
        pass.bind(&g.d, img, None, Some(b));
        Self {
            pass,
            fonts,
            ptr: g.map(b).cast(),
            count: 0,
            width: 1280.,
            alpha: 1.,
            shift: 0.,
        }
    }
    pub fn start(&mut self, sz: (u32, u32)) {
        self.width = 720. * sz.0 as f32 / sz.1.max(1) as f32;
        self.count = 0;
        self.alpha = 1.;
        self.shift = 0.;
    }
    pub(super) fn quad(&mut self, [x, y, w, h]: Color, uv: Color, l: Color, r: Color) {
        if self.count >= CAP || self.alpha <= 0. || w <= 0. || h <= 0. {
            return;
        }
        let rect = [
            (x + self.shift) / self.width,
            y / 720.,
            w / self.width,
            h / 720.,
        ];
        unsafe {
            self.ptr.add(self.count).write(Quad {
                rect,
                uv,
                left: fade(l, self.alpha),
                right: fade(r, self.alpha),
            })
        };
        self.count += 1;
    }
    // A negative atlas U selects a distance field primitive with a two-unit AA margin.
    pub fn symbol(&mut self, [x, y, w, h]: Color, kind: f32, color: Color) {
        self.quad(
            [x - w * 0.5 - 2., y - h * 0.5 - 2., w + 4., h + 4.],
            [-kind, 0., w, h],
            color,
            color,
        )
    }
    pub fn grad(&mut self, r: Color, l: Color, b: Color) {
        self.quad(r, uv(1880, 5, 10, 10), l, b)
    }
    pub fn rect(&mut self, r: Color, c: Color) {
        self.grad(r, c, c)
    }
    pub fn diamond(&mut self, x: f32, y: f32, w: f32, c: Color) {
        self.quad([x - w / 2., y - w / 2., w, w], uv(1800, 0, 64, 64), c, c)
    }
    pub fn logo(&mut self, x: f32, y: f32, w: f32) {
        self.quad([x, y, w, w * 0.5], uv(0, 0, 1774, 887), [1.; 4], [1.; 4])
    }
    pub fn width_of(&self, t: &str, size: f32) -> f32 {
        let m = &self.fonts[(size < 0.) as usize];
        t.chars()
            .map(|ch| m.get(&ch).unwrap_or(&m[&'?']).advance * size.abs() / EM)
            .sum()
    }
    // Negative size selects the display serif. Coordinates refer to the line centre.
    pub fn text(&mut self, mut x: f32, y: f32, size: f32, t: &str, c: Color) {
        let font = (size < 0.) as usize;
        let k = size.abs() / EM;
        for ch in t.chars() {
            let m = &self.fonts[font];
            let glyph = *m.get(&ch).unwrap_or(&m[&'?']);
            let h = glyph.uv[3] * N as f32 * k;
            if ch != ' ' {
                self.quad(
                    [x - 5. * k, y - h * 0.5, glyph.uv[2] * N as f32 * k, h],
                    glyph.uv,
                    c,
                    c,
                )
            }
            x += glyph.advance * k;
        }
    }
    pub fn fit(&mut self, x: f32, y: f32, w: f32, size: f32, t: &str, c: Color) {
        self.text(
            x,
            y,
            size * (w / self.width_of(t, size).max(1.)).min(1.),
            t,
            c,
        )
    }
    pub unsafe fn draw(&self, g: &Gpu, im: Image) {
        if self.count == 0 {
            return;
        }
        draw_layer(&self.pass, self.count as u32, g, im);
    }
    pub unsafe fn release(self, d: &Device) {
        self.pass.release(d)
    }
}

// One frozen background only while the title reel is needed. The UI is always
// composited afterwards so text and pointer feedback never ghost between shots.
pub(super) struct Dissolve {
    pub image: Image,
    pass: Pass,
    quad: *mut Quad,
}
impl Dissolve {
    pub unsafe fn new(g: &mut Gpu, dir: &std::path::Path) -> Self {
        let image = g.image(
            1920,
            1080,
            F::R8G8B8A8_UNORM,
            I::TRANSFER_DST | I::SAMPLED,
            1,
            1,
        );

        let pass = Pass::new(&g.d, Some(dir));
        let b = g.buffer(std::mem::size_of::<Quad>() as u64, B::STORAGE_BUFFER, true);
        pass.bind(&g.d, image, None, Some(b));
        Self {
            image,
            pass,
            quad: g.map(b).cast(),
        }
    }
    pub unsafe fn blend(&self, g: &Gpu, target: Image, alpha: f32, elapsed: f32) {
        let margin = 0.052 * (1. - (-elapsed * 0.34).exp());
        let span = 1. - 2. * margin;
        let tint = [1., 1., 1., alpha];
        self.quad.write(Quad {
            rect: [0., 0., 1., 1.],
            uv: [margin * 1.35, margin, span, span],
            left: tint,
            right: tint,
        });
        draw_layer(&self.pass, 1, g, target);
    }
    pub unsafe fn release(self, d: &Device) {
        self.pass.release(d)
    }
}
unsafe fn draw_layer(pass: &Pass, count: u32, g: &Gpu, im: Image) {
    let (w, h) = (im.extent.width, im.extent.height);
    let (d, c) = (&g.d, g.c);
    g.barrier(
        im,
        L::TRANSFER_SRC_OPTIMAL,
        L::COLOR_ATTACHMENT_OPTIMAL,
        0,
        1,
    );
    let att = vk::RenderingAttachmentInfo::default()
        .image_view(im.view)
        .image_layout(L::COLOR_ATTACHMENT_OPTIMAL)
        .load_op(vk::AttachmentLoadOp::LOAD)
        .store_op(vk::AttachmentStoreOp::STORE);
    d.cmd_begin_rendering(
        c,
        &vk::RenderingInfo::default()
            .render_area(rect(w, h))
            .layer_count(1)
            .color_attachments(&[att]),
    );
    pass.record(g, vk::PipelineBindPoint::GRAPHICS);
    d.cmd_set_viewport(c, 0, &[viewport(0., 0., w as f32, h as f32)]);
    d.cmd_set_scissor(c, 0, &[rect(w, h)]);
    d.cmd_draw(c, 6, count, 0, 0);
    d.cmd_end_rendering(c);
    g.barrier(
        im,
        L::COLOR_ATTACHMENT_OPTIMAL,
        L::TRANSFER_SRC_OPTIMAL,
        0,
        1,
    );
}
