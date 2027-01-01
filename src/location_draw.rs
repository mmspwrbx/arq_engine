//! Small static-kit batches in the existing opaque pass. Frame fence guards mapped data.
use super::*;
use crate::{
    kit,
    location::{Catalog, MAX_PROPS},
};
pub(super) struct Pass {
    catalog: &'static Catalog,
    vertex: vk::Buffer,
    instances: vk::Buffer,
    ptr: *mut [f32; 16],
    ranges: Vec<(u32, u32)>,
    pipe: vk::Pipeline,
    shadow: vk::Pipeline,
    draws: Vec<usize>,
    layout: vk::PipelineLayout,
}
impl Pass {
    pub unsafe fn new(g: &mut Gpu, catalog: &'static Catalog) -> Self {
        let mut data = vec![];
        let mut ranges = vec![];
        for i in 0..kit::NAMES.len() {
            let mesh = kit::Mesh::model(i);
            ranges.push((data.len() as u32, mesh.0.len() as u32));
            data.extend(mesh.0)
        }
        let vertex = g.buffer(64 * data.len() as u64, B::VERTEX_BUFFER, true);
        std::ptr::copy_nonoverlapping(data.as_ptr(), g.map(vertex).cast(), data.len());
        let instances = g.buffer(
            (64 * stream::COUNT * MAX_PROPS) as u64,
            B::VERTEX_BUFFER,
            true,
        );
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
        let pipe = make_pipeline(
            std::path::Path::new(""),
            &g.d,
            layout,
            "preview",
            false,
            false,
        );
        let shadow = make_pipeline(
            std::path::Path::new(""),
            &g.d,
            layout,
            "preview",
            true,
            false,
        );
        Self {
            shadow,
            draws: Vec::new(),
            catalog,
            vertex,
            instances,
            ptr: g.map(instances).cast(),
            ranges,
            pipe,
            layout,
        }
    }
    pub unsafe fn prepare(&mut self, stream: &stream::Stream) {
        self.draws.clear();
        for site in stream.sites() {
            for (id, mesh, m, tint) in self.catalog.objects(site) {
                let mut matrix = m.to_cols_array();
                let tint = if self.catalog.state(id) & 1 != 0 {
                    tint * 0.55
                } else {
                    tint
                };
                matrix[3] = tint.x;
                matrix[7] = tint.y;
                matrix[11] = tint.z;
                matrix[15] = 0.;
                self.ptr.add(self.draws.len()).write(matrix);
                self.draws.push(mesh);
            }
        }
    }
    // Viewport and scissor already belong to this cascade or the opaque pass.
    pub unsafe fn draw(&self, g: &Gpu, vp: Mat4, eye: Vec3, shadow: bool) {
        if self.draws.is_empty() {
            return;
        }
        let (d, c) = (&g.d, g.c);
        d.cmd_bind_pipeline(
            c,
            vk::PipelineBindPoint::GRAPHICS,
            if shadow { self.shadow } else { self.pipe },
        );
        d.cmd_bind_vertex_buffers(c, 0, &[self.vertex, self.instances], &[0, 0]);
        let mut data = [0f32; 20];
        data[..16].copy_from_slice(&vp.to_cols_array());
        data[16..].copy_from_slice(&eye.extend(0.).to_array());
        d.cmd_push_constants(
            c,
            self.layout,
            Stage::VERTEX | Stage::FRAGMENT,
            0,
            std::slice::from_raw_parts(data.as_ptr().cast(), 80),
        );
        for (index, &mesh) in self.draws.iter().enumerate() {
            let (first, n) = self.ranges[mesh];
            d.cmd_draw(c, n, 1, first, index as u32);
        }
    }
    pub unsafe fn release(self, d: &Device) {
        d.destroy_pipeline(self.pipe, None);
        d.destroy_pipeline(self.shadow, None);
        d.destroy_pipeline_layout(self.layout, None);
    }
}
