//! Optional in-process bridge, compiled into a client-owned preview executable.
//! Only rigid editor props use the small preview pipeline. The environment
//! goes through the client's regular streamed draws, depth, lighting and post.
use super::super::*;
use super::{assets, bridge::Studio};
use std::sync::OnceLock;
pub(crate) static PROFILE: OnceLock<[i32; 4]> = OnceLock::new();
pub struct Preview {
    parent: isize,
    studio: Studio,
    models: Vec<Vec<assets::Vertex>>,
    pub canvas: canvas::Canvas,
    pipe: vk::Pipeline,
    layout: vk::PipelineLayout,
    vb: vk::Buffer,
    inst: vk::Buffer,
    ptr: *mut [f32; 16],
    previous: [i32; 3],
    frames: u64,
}
impl Preview {
    pub unsafe fn new(g: &mut Gpu, stage: vk::Buffer, p: *mut u8, parent: isize) -> Self {
        let dir = std::path::PathBuf::from(std::env::var_os("ARQ_STUDIO_KIT").unwrap());
        let canvas = canvas::Canvas::new(g, &dir, stage, p);
        let mut r = Reader {
            data: assets::bake(),
            p: 60,
        };
        let models = assets::catalogue(&mut r);
        g.begin();
        let vb = g.upload(&mut r, stage, p, &mut 0, 64, B::VERTEX_BUFFER);
        g.end(&[], &[], vk::Fence::null());
        g.d.queue_wait_idle(g.q).unwrap();
        let inst = g.buffer(64 * super::scene::LIMIT as u64, B::VERTEX_BUFFER, true);
        let layout =
            g.d.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&[
                    vk::PushConstantRange::default()
                        .stage_flags(Stage::VERTEX | Stage::FRAGMENT)
                        .size(80),
                ]),
                None,
            )
            .unwrap();
        let pipe = make_pipeline(&dir.join("spv"), &g.d, layout, "preview", false, false);
        Self {
            parent,
            studio: Studio::new(),
            canvas,
            models,
            pipe,
            layout,
            vb,
            inst,
            ptr: g.map(inst).cast(),
            previous: [-1; 3],
            frames: 0,
        }
    }
    pub fn start(&mut self, home: Vec3, ori: Vec3) {
        self.studio.camera.eye = home;
        self.studio.camera.yaw = -ori.y;
        self.studio.camera.pitch = ori.x;
    }
    pub unsafe fn frame(
        &mut self,
        h: isize,
        dt: f32,
        size: (u32, u32),
        sky: &mut sky::Sky,
        pos: &mut Vec3,
        ang: &mut Vec3,
        home: Vec3,
        ori: Vec3,
    ) -> bool {
        if !super::bridge::fit(h, self.parent) || !self.studio.read() {
            return false;
        }
        if self.studio.reset {
            self.start(home, ori);
            self.studio.reset = false
        }
        self.canvas.start(size);
        self.studio
            .paint(&mut self.canvas, h, dt, &self.models, &[], true);
        let cam = self.studio.camera;
        *pos = cam.eye;
        *ang = Vec3::new(cam.pitch, -cam.yaw, 0.);
        let [_, _, _, _, hour, day, weather] = self.studio.scene.profile.0;
        sky.rate = 0.;
        sky.cycle.auto = false;
        sky.cycle.speed = 0.;
        sky.cycle.offset = 0.;
        sky.weather = weather;
        sky.day = day as f64 + hour as f64 / 240.;
        if self.previous != [hour, day, weather] {
            self.previous = [hour, day, weather];
            sky.advance(20.);
            println!("#sky {} {} {}", day, hour, weather)
        }
        self.frames += 1;
        if self.frames % 30 == 1 {
            println!("#camera {:.2} {:.2} {:.2}", pos.x, pos.y, pos.z)
        }
        true
    }
    pub unsafe fn draw(&mut self, g: &Gpu, vp: Mat4, w: u32, h: u32) {
        let (d, c) = (&g.d, g.c);
        if self.studio.scene.items.is_empty() {
            return;
        }
        d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, self.pipe);
        d.cmd_set_viewport(c, 0, &[viewport(0., 0., w as f32, h as f32)]);
        d.cmd_set_scissor(c, 0, &[rect(w, h)]);
        d.cmd_bind_vertex_buffers(c, 0, &[self.vb, self.inst], &[0, 0]);
        let mut data = [0f32; 20];
        data[..16].copy_from_slice(&vp.to_cols_array());
        data[16..].copy_from_slice(&self.studio.camera.eye.extend(0.).to_array());
        d.cmd_push_constants(
            c,
            self.layout,
            Stage::VERTEX | Stage::FRAGMENT,
            0,
            std::slice::from_raw_parts(data.as_ptr().cast(), 80),
        );
        for (idx, (&id, o)) in self.studio.scene.items.iter().enumerate() {
            let mut m = o.matrix().to_cols_array();
            let t = o.tint.unwrap_or(Vec3::ONE);
            m[3] = t.x;
            m[7] = t.y;
            m[11] = t.z;
            m[15] = (self.studio.selected == id) as u8 as f32;
            self.ptr.add(idx).write(m);
            d.cmd_draw(
                c,
                self.models[o.model].len() as u32,
                1,
                self.models[..o.model].iter().map(Vec::len).sum::<usize>() as u32,
                idx as u32,
            )
        }
    }
    pub unsafe fn release(self, d: &Device) {
        self.canvas.release(d);
        d.destroy_pipeline(self.pipe, None);
        d.destroy_pipeline_layout(self.layout, None)
    }
}
