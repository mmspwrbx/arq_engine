use super::*;
use crate::motion::MAX_VIEWS;
use std::cell::Cell;
// std140 current/previous pose + VP. Uniform offsets align to 256 bytes.
const SIZE: u64 = 2 * (4096 + 429 * 16) + 64;
const STRIDE: u64 = (SIZE + 255) & !255;
const CAPACITY: usize = 136;
struct Extras {
    pipeline: vk::Pipeline,
    mesh: [(vk::Buffer, u32); 5],
    instances: vk::Buffer,
    data: *mut [[f32; 4]; 4],
    sizes: Box<[Cell<[u32; 5]>]>,
}
pub(super) struct Skin {
    extras: Option<Extras>,
    vertex: vk::Buffer,
    index: vk::Buffer,
    count: u32,
    sets: Vec<vk::DescriptorSet>,
    active: Cell<u64>,
    previous: Box<[Cell<Option<crate::ecs::Entity>>]>,
    vp: Cell<Mat4>,
    palette: *mut Mat4,
    lantern: vk::Pipeline,
    lamp_count: u32,
    highlight: vk::Pipeline,
    pack_start: u32,
    pack_count: u32,
    motion: vk::Pipeline,
    ink: vk::Pipeline,
    ink_count: u32,
    color: vk::Pipeline,
    depth: vk::Pipeline,
}
impl Skin {
    pub unsafe fn load(
        g: &mut Gpu,
        root: &std::path::Path,
        stage: vk::Buffer,
        p: *mut u8,
        off: &mut usize,
        layout: vk::PipelineLayout,
        sets: &[vk::DescriptorSet],
        camera: vk::Buffer,
        shadow: Image,
        samplers: &[vk::Sampler],
    ) -> Self {
        let dir = root.join("walker");
        let mut mesh = Reader {
            data: fs::read(dir.join("skin.bin")).unwrap(),
            p: 0,
        };
        let vertex = g.upload(&mut mesh, stage, p, off, 64, B::VERTEX_BUFFER);
        let count = mesh.u();
        mesh.p -= 4;
        let index = g.upload(&mut mesh, stage, p, off, 4, B::INDEX_BUFFER);
        let ink_count = mesh.u().min(count);
        let lamp_count = mesh.u();
        let pack_start = mesh.u();
        let pack_count = mesh.u();
        let count = count.checked_sub(lamp_count).expect("invalid glass range");
        let size = STRIDE * sets.len() as u64;
        let buffer = g.buffer(size, B::UNIFORM_BUFFER, true);
        let palette = g.map(buffer).cast();
        for (slot, &set) in sets.iter().enumerate() {
            for (i, b) in [camera, buffer].into_iter().enumerate() {
                let info = [vk::DescriptorBufferInfo::default()
                    .buffer(b)
                    .offset(if i == 0 { 0 } else { STRIDE * slot as u64 })
                    .range(if i == 0 { 2048 } else { SIZE })];
                g.d.update_descriptor_sets(
                    &[vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(i as u32)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                        .buffer_info(&info)],
                    &[],
                );
            }
        }
        for j in 0..7 {
            let tex = if j == 0 {
                shadow
            } else {
                let mut r = Reader {
                    data: fs::read(dir.join(format!("tex{j}"))).unwrap(),
                    p: 0,
                };
                let (w, h, levels) = (r.u(), r.u(), r.u());
                let im = g.image(
                    w,
                    h,
                    if j == 5 {
                        F::R32G32B32A32_SFLOAT
                    } else {
                        F::R8G8B8A8_SRGB
                    },
                    I::TRANSFER_DST | I::SAMPLED,
                    levels,
                    1,
                );
                *off = (*off + 15) & !15;
                let n = r.data.len() - 12;
                ptr::copy_nonoverlapping(r.take(n).as_ptr(), p.add(*off), n);
                let mut cp = vec![];
                for m in 0..levels {
                    let width = (w >> m).max(1);
                    let height = (h >> m).max(1);
                    cp.push(
                        vk::BufferImageCopy::default()
                            .buffer_offset(*off as u64)
                            .image_subresource(sub(Aspect::COLOR, m, 1))
                            .image_extent(vk::Extent3D {
                                width,
                                height,
                                depth: 1,
                            }),
                    );
                    *off += (width * height * if j == 5 { 16 } else { 4 }) as usize;
                }
                g.barrier(im, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, levels);
                g.d.cmd_copy_buffer_to_image(g.c, stage, im.im, L::TRANSFER_DST_OPTIMAL, &cp);
                g.barrier(
                    im,
                    L::TRANSFER_DST_OPTIMAL,
                    L::SHADER_READ_ONLY_OPTIMAL,
                    0,
                    levels,
                );
                im
            };
            for &set in sets {
                let info = [vk::DescriptorImageInfo::default()
                    .sampler(samplers[if j == 0 { 8 } else { 0 }])
                    .image_view(tex.view)
                    .image_layout(L::SHADER_READ_ONLY_OPTIMAL)];
                g.d.update_descriptor_sets(
                    &[vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(2 + j)
                        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                        .image_info(&info)],
                    &[],
                );
            }
        }
        let extras = dir.join("props.bin").is_file().then(|| {
            let mut r = Reader {
                data: fs::read(dir.join("props.bin")).unwrap(),
                p: 0,
            };
            assert!(r.data.len() <= 1024 * 1024, "oversized accessory meshes");
            let mesh = std::array::from_fn(|_| {
                let n = r.u();
                r.p -= 4;
                (g.upload(&mut r, stage, p, off, 64, B::VERTEX_BUFFER), n)
            });
            let instances = g.buffer(
                CAPACITY as u64 * 64 * sets.len() as u64,
                B::VERTEX_BUFFER,
                true,
            );
            Extras {
                mesh,
                instances,
                data: g.map(instances).cast(),
                sizes: (0..sets.len()).map(|_| Cell::default()).collect(),
                pipeline: make_pipeline(
                    &root.join("spv"),
                    &g.d,
                    layout,
                    "companions",
                    false,
                    false,
                ),
            }
        });
        let pipe = |depth| make_pipeline(&root.join("spv"), &g.d, layout, "skinned", depth, false);
        Self {
            extras,
            vertex,
            index,
            count,
            sets: sets.to_vec(),
            active: Cell::new(0),
            vp: Cell::new(Mat4::IDENTITY),
            previous: (0..sets.len()).map(|_| Cell::new(None)).collect(),
            palette,
            ink_count,
            lamp_count,
            pack_start,
            pack_count,
            highlight: make_pipeline(&root.join("spv"), &g.d, layout, "highlight", false, false),
            lantern: make_pipeline(&root.join("spv"), &g.d, layout, "lantern", false, false),
            motion: make_pipeline(
                &root.join("spv"),
                &g.d,
                layout,
                "skinned_motion",
                false,
                false,
            ),
            ink: make_pipeline(&root.join("spv"), &g.d, layout, "ink", false, false),
            color: pipe(false),
            depth: pipe(true),
        }
    }
    // std140: two (64 mat4 + 429 vec4) snapshots, then the previous unjittered VP.
    pub unsafe fn save_previous(&self, frame: &crate::motion::Frame, matrix: Mat4) {
        self.vp.set(matrix);
        self.save_slot(0, &frame.palette, &frame.fabric);
        for view in &frame.views {
            let slot = view.id.0 as usize;
            self.save_slot(slot, &view.palette, &view.fabric);
            self.previous[slot].set(Some(view.source));
        }
    }
    unsafe fn save_slot(&self, slot: usize, palette: &[Mat4; 64], fabric: &[Vec4; 429]) {
        let old = self.slot(slot).cast::<Vec4>().add(256 + 429);
        ptr::copy_nonoverlapping(palette.as_ptr(), old.cast(), 64);
        ptr::copy_nonoverlapping(fabric.as_ptr(), old.add(256).cast(), 429);
        old.add(256 + 429).cast::<Mat4>().write(self.vp.get());
    }
    unsafe fn slot(&self, slot: usize) -> *mut Mat4 {
        assert!(slot < self.sets.len());
        self.palette.byte_add(slot * STRIDE as usize)
    }
    pub unsafe fn upload(&self, frame: &crate::motion::Frame) {
        self.upload_slot(0, &frame.palette, &frame.fabric, &frame.props);
        let mut mask = 1u64;
        for v in &frame.views {
            let slot = v.id.0 as usize;
            assert!(slot < MAX_VIEWS && mask & (1 << slot) == 0);
            mask |= 1 << slot;
            if self.previous[slot].get() != Some(v.source) {
                self.save_slot(slot, &v.palette, &v.fabric);
            }
            self.upload_slot(slot, &v.palette, &v.fabric, &v.props);
        }
        let mut gone = self.active.replace(mask) & !mask;
        while gone != 0 {
            self.previous[gone.trailing_zeros() as usize].set(None);
            gone &= gone - 1;
        }
    }
    unsafe fn upload_slot(
        &self,
        slot: usize,
        palette: &[Mat4; 64],
        fabric: &[Vec4; 429],
        props: &[Vec<[[f32; 4]; 4]>; 5],
    ) {
        let dest = self.slot(slot);
        if let Some(batch) = &self.extras {
            let mut base = 0;
            batch.sizes[slot].set(std::array::from_fn(|i| {
                let group = &props[i];
                assert!(base + group.len() <= CAPACITY);
                ptr::copy_nonoverlapping(
                    group.as_ptr(),
                    batch.data.add(slot * CAPACITY + base),
                    group.len(),
                );
                base += group.len();
                group.len() as u32
            }));
        }
        ptr::copy_nonoverlapping(palette.as_ptr(), dest, 64);
        ptr::copy_nonoverlapping(fabric.as_ptr(), dest.add(64).cast(), 429);
    }
    pub fn extra_draws(&self) -> u32 {
        self.extras.as_ref().map_or(0, |x| {
            self.slots()
                .map(|i| x.sizes[i].get().iter().filter(|n| **n > 0).count() as u32)
                .sum()
        })
    }
    fn slots(&self) -> impl Iterator<Item = usize> {
        let mut mask = self.active.get();
        std::iter::from_fn(move || {
            if mask == 0 {
                return None;
            }
            let i = mask.trailing_zeros();
            mask &= mask - 1;
            Some(i as usize)
        })
    }
    pub unsafe fn draw(
        &self,
        d: &Device,
        c: vk::CommandBuffer,
        layout: vk::PipelineLayout,
        k: i32,
        highlight: bool,
        hide_player: bool,
    ) {
        for slot in self.slots() {
            if slot == 0 && hide_player {
                continue;
            }
            d.cmd_bind_pipeline(
                c,
                vk::PipelineBindPoint::GRAPHICS,
                if k == -4 {
                    self.motion
                } else if k < 0 {
                    self.color
                } else {
                    self.depth
                },
            );
            d.cmd_bind_descriptor_sets(
                c,
                vk::PipelineBindPoint::GRAPHICS,
                layout,
                0,
                &[self.sets[slot]],
                &[],
            );
            d.cmd_push_constants(c, layout, Stage::VERTEX, 0, &k.to_le_bytes());
            d.cmd_bind_vertex_buffers(c, 0, &[self.vertex], &[0]);
            d.cmd_bind_index_buffer(c, self.index, 0, vk::IndexType::UINT32);
            d.cmd_draw_indexed(c, self.count, 1, 0, 0, 0);
            if k == -1 {
                d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, self.ink);
                d.cmd_push_constants(c, layout, Stage::VERTEX, 0, &(-2i32).to_le_bytes());
                d.cmd_draw_indexed(c, self.ink_count, 1, 0, 0, 0);
                if highlight && slot == 0 {
                    d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, self.highlight);
                    d.cmd_push_constants(c, layout, Stage::VERTEX, 0, &(-3i32).to_le_bytes());
                    d.cmd_draw_indexed(c, self.pack_count, 8, self.pack_start, 0, 0);
                }
                d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, self.lantern);
                d.cmd_draw_indexed(c, self.lamp_count, 1, self.count, 0, 0);
                if let Some(extra) = &self.extras {
                    let mut first = 0;
                    for ((mesh, n), count) in extra.mesh.into_iter().zip(extra.sizes[slot].get()) {
                        if count == 0 {
                            continue;
                        }
                        if first == 0 {
                            d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, extra.pipeline);
                        }
                        d.cmd_bind_vertex_buffers(
                            c,
                            0,
                            &[mesh, extra.instances],
                            &[0, (slot * CAPACITY * 64) as u64],
                        );
                        d.cmd_draw(c, n, count, 0, first);
                        first += count;
                    }
                }
                d.cmd_push_constants(c, layout, Stage::VERTEX, 0, &k.to_le_bytes());
            }
        }
    }
    pub unsafe fn destroy(&self, d: &Device) {
        if let Some(extra) = &self.extras {
            d.destroy_pipeline(extra.pipeline, None);
        }
        d.destroy_pipeline(self.motion, None);
        d.destroy_pipeline(self.ink, None);
        d.destroy_pipeline(self.highlight, None);
        d.destroy_pipeline(self.lantern, None);
        d.destroy_pipeline(self.color, None);
        d.destroy_pipeline(self.depth, None);
    }
}
