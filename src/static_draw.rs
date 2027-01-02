//! Lazy static meshes. One resident allocation per catalog entry, shared by every instance.
use super::*;
use crate::settlement::geometry::{decode, Part, TEX};
use crate::settlement::{xz, Kit};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender};
type Job = (usize, Vec<u8>, Vec<Part>);
pub(super) struct Meshes {
    kit: &'static Kit,
    tx: Sender<usize>,
    rx: Receiver<Job>,
    staging: Vec<(vk::Buffer, *mut u8, usize)>,
    uploads: usize,
    requested: Vec<bool>,
    loaded: Vec<Option<(vk::Buffer, Vec<Part>)>>,
    tex: Image,
    ready: bool,
    sampler: vk::Sampler,
    shadow_sampler: vk::Sampler,
    set: vk::DescriptorSet,
    pool: vk::DescriptorPool,
    sl: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipe: vk::Pipeline,
    shadow: vk::Pipeline,
    card: Option<vk::Pipeline>,
    masked: Option<[vk::Pipeline; 2]>,
    instances: vk::Buffer,
    ptr: *mut [f32; 16],
    draws: Vec<(usize, usize, usize, u32, u32)>,
    lods: std::collections::BTreeMap<u64, usize>,
    time: [f32; 2],
    light: [Vec4; 2],
}
// Allow a little camera motion near a threshold without repeatedly
// removing small trim from both the colour and shadow passes.
fn detail_level(px: f32, previous: Option<usize>) -> usize {
    let threshold = |level, base| match previous {
        Some(old) if old <= level => base * 0.90,
        Some(_) => base * 1.10,
        None => base,
    };
    if px > threshold(0, 17.) {
        0
    } else if px > threshold(1, 7.) {
        1
    } else {
        2
    }
}

impl Meshes {
    pub unsafe fn new(
        g: &mut Gpu,
        root: &std::path::Path,
        kit: &'static Kit,
        depth: Image,
        camera: vk::Buffer,
    ) -> Self {
        let shader_dir = root.join("spv");
        let root = root.join("settlements");
        let (tx, req) = channel::<usize>();
        let (send, rx) = sync_channel(2);
        std::thread::spawn(move || {
            while let Ok(i) = req.recv() {
                let file = root.join(format!("{}.arqm", kit.assets[i].name));
                let data = fs::read(&file).unwrap_or_default();
                let parts = decode(&data).unwrap_or_else(|| {
                    eprintln!("Invalid static model {}", file.display());
                    vec![]
                });
                if send.send((i, data, parts)).is_err() {
                    break;
                }
            }
        });
        let count = kit.assets.len();
        let tex = g.image(
            1024,
            1024,
            F::BC1_RGB_UNORM_BLOCK,
            I::SAMPLED | I::TRANSFER_DST,
            11,
            kit.palettes as u32 * 2,
        );
        let instances = g.buffer(32768 * 64, B::VERTEX_BUFFER, true);
        let d = &g.d;
        let ty = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let sampler = d
            .create_sampler(
                &vk::SamplerCreateInfo::default()
                    .min_filter(vk::Filter::LINEAR)
                    .mag_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .max_lod(10.),
                None,
            )
            .unwrap();
        let shadow_sampler = d
            .create_sampler(
                &vk::SamplerCreateInfo::default()
                    .min_filter(vk::Filter::LINEAR)
                    .mag_filter(vk::Filter::LINEAR)
                    .compare_enable(true)
                    .compare_op(vk::CompareOp::LESS_OR_EQUAL),
                None,
            )
            .unwrap();
        let uniform = vk::DescriptorType::UNIFORM_BUFFER;
        let sl = d
            .create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&[
                    vk::DescriptorSetLayoutBinding::default()
                        .descriptor_type(ty)
                        .descriptor_count(1)
                        .stage_flags(Stage::FRAGMENT),
                    vk::DescriptorSetLayoutBinding::default()
                        .binding(1)
                        .descriptor_type(ty)
                        .descriptor_count(1)
                        .stage_flags(Stage::FRAGMENT),
                    vk::DescriptorSetLayoutBinding::default()
                        .binding(2)
                        .descriptor_type(uniform)
                        .descriptor_count(1)
                        .stage_flags(Stage::VERTEX | Stage::FRAGMENT),
                ]),
                None,
            )
            .unwrap();
        let pool = d
            .create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(1)
                    .pool_sizes(&[
                        vk::DescriptorPoolSize {
                            ty,
                            descriptor_count: 2,
                        },
                        vk::DescriptorPoolSize {
                            ty: uniform,
                            descriptor_count: 1,
                        },
                    ]),
                None,
            )
            .unwrap();
        let set = d
            .allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(pool)
                    .set_layouts(&[sl]),
            )
            .unwrap()[0];
        d.update_descriptor_sets(
            &[
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .descriptor_type(ty)
                    .image_info(&[vk::DescriptorImageInfo::default()
                        .image_view(tex.view)
                        .image_layout(L::SHADER_READ_ONLY_OPTIMAL)
                        .sampler(sampler)]),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(1)
                    .descriptor_type(ty)
                    .image_info(&[vk::DescriptorImageInfo::default()
                        .image_view(depth.view)
                        .image_layout(L::SHADER_READ_ONLY_OPTIMAL)
                        .sampler(shadow_sampler)]),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(2)
                    .descriptor_type(uniform)
                    .buffer_info(&[vk::DescriptorBufferInfo::default()
                        .buffer(camera)
                        .range(crate::lighting::CAM_BYTES)]),
            ],
            &[],
        );
        let layout = d
            .create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&[sl])
                    .push_constant_ranges(&[vk::PushConstantRange::default()
                        .stage_flags(Stage::VERTEX | Stage::FRAGMENT)
                        .size(112)]),
                None,
            )
            .unwrap();
        let make = |shadow| make_pipeline(&shader_dir, d, layout, "static_mesh", shadow, false);
        Self {
            kit,
            tx,
            rx,
            staging: Vec::new(),
            uploads: 0,
            requested: vec![false; count],
            loaded: (0..count).map(|_| None).collect(),
            tex,
            ready: false,
            sampler,
            shadow_sampler,
            set,
            pool,
            sl,
            layout,
            pipe: make(false),
            shadow: make(true),
            // Enable cutout geometry only with its matching shadow mask.
            masked: (shader_dir.join("static_leaf.f.spv").is_file()
                && shader_dir.join("static_cut.f.spv").is_file())
            .then(|| {
                [
                    make_pipeline(&shader_dir, d, layout, "static_leaf", false, false),
                    make_pipeline(&shader_dir, d, layout, "static_cut", true, false),
                ]
            }),
            card: shader_dir
                .join("static_card.f.spv")
                .is_file()
                .then(|| make_pipeline(&shader_dir, d, layout, "static_card", false, false)),
            instances,
            ptr: g.map(instances).cast(),
            draws: vec![],
            lods: Default::default(),
            time: [0.; 2],
            light: [Vec4::ZERO; 2],
        }
    }
    unsafe fn upload(&mut self, g: &mut Gpu, (id, data, parts): Job) {
        if parts.is_empty() {
            return;
        }
        // The previous frame fence has signalled. Reuse staging across uploads.
        let len = data.len() - 12;
        if let Some(idx) = self
            .staging
            .iter()
            .enumerate()
            .skip(self.uploads)
            .find_map(|(i, b)| (b.2 >= len).then_some(i))
        {
            self.staging.swap(self.uploads, idx);
        } else {
            let size = len.next_power_of_two();
            let b = g.buffer(size as u64, B::TRANSFER_SRC, true);
            self.staging.insert(self.uploads, (b, g.map(b), size));
        }
        let (source, map, _) = self.staging[self.uploads];
        self.uploads += 1;
        ptr::copy_nonoverlapping(data[12..].as_ptr(), map, len);
        let buf = g.buffer(
            (len - 2 * TEX) as u64,
            B::TRANSFER_DST | B::VERTEX_BUFFER | B::INDEX_BUFFER,
            false,
        );
        g.d.cmd_copy_buffer(
            g.c,
            source,
            buf,
            &[vk::BufferCopy::default()
                .src_offset((2 * TEX) as u64)
                .size((len - 2 * TEX) as u64)],
        );
        g.d.cmd_pipeline_barrier(
            g.c,
            P::TRANSFER,
            P::VERTEX_INPUT,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default()
                .src_access_mask(A::TRANSFER_WRITE)
                .dst_access_mask(A::INDEX_READ | A::VERTEX_ATTRIBUTE_READ)],
            &[],
            &[],
        );
        let mut offset = 0;
        let mut copies = vec![];
        for layer in 0..2 {
            for m in 0..11 {
                let n = 1024u32 >> m;
                copies.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(offset)
                        .image_subresource(
                            sub(Aspect::COLOR, m, 1)
                                .base_array_layer(id.min(self.kit.palettes - 1) as u32 * 2 + layer),
                        )
                        .image_extent(vk::Extent3D {
                            width: n,
                            height: n,
                            depth: 1,
                        }),
                );
                offset += (n.max(4) / 4).pow(2) as u64 * 8;
            }
        }
        debug_assert_eq!(offset, 2 * TEX as u64);
        g.barrier(
            self.tex,
            if self.ready {
                L::SHADER_READ_ONLY_OPTIMAL
            } else {
                L::UNDEFINED
            },
            L::TRANSFER_DST_OPTIMAL,
            0,
            11,
        );
        g.d.cmd_copy_buffer_to_image(g.c, source, self.tex.im, L::TRANSFER_DST_OPTIMAL, &copies);
        g.barrier(
            self.tex,
            L::TRANSFER_DST_OPTIMAL,
            L::SHADER_READ_ONLY_OPTIMAL,
            0,
            11,
        );
        self.loaded[id] = Some((buf, parts));
        self.ready = true;
    }
    pub unsafe fn prepare<G: Biome>(
        &mut self,
        g: &mut Gpu,
        w: &world::World<G>,
        stream: &stream::Stream,
        pos: Vec3,
        vp: Mat4,
        dt: f32,
        env: &[Vec4],
        pixels: f32,
        wait: bool,
    ) {
        self.uploads = 0;
        self.light = [
            env[0].truncate().extend(env[1].y),
            Vec4::new(env[5].x, env[7].x, env[1].z, env[3].y),
        ];
        self.time[0] += dt;
        self.time[1] += dt * (env[3].z * 6.).clamp(0., 0.9);
        let plans = self.kit.nearby(w, xz(pos), 400.);
        let mut pending = 0;
        let instances = plans.iter().flat_map(|s| &s.lots).chain(stream.bridges());
        for l in instances.clone() {
            if !self.requested[l.model]
                && l.pos.distance(pos)
                    < if self.kit.assets[l.model].role == "canopy" {
                        825.
                    } else {
                        390.
                    }
            {
                self.tx.send(l.model).unwrap();
                self.requested[l.model] = true;
                pending += 1
            }
        }
        if wait {
            for _ in 0..pending {
                if let Ok(job) = self.rx.recv() {
                    self.upload(g, job)
                }
            }
        } else if let Ok(job) = self.rx.try_recv() {
            self.upload(g, job)
        }
        let mut previous = std::mem::take(&mut self.lods);
        let planes = vp.transpose();
        let mut batches = std::collections::BTreeMap::new();
        for l in instances {
            let id = l.model;
            let Some((_, parts)) = &self.loaded[id] else {
                continue;
            };
            let a = &self.kit.assets[id];
            let dist = pos.distance(l.pos);
            if dist > if a.role == "canopy" { 800. } else { 360. } {
                continue;
            }
            // Cull individual scatter instances before batching. Keep off-camera
            // shadow casters for the complete 82 metre shadow range.
            if dist > 100. {
                let v = vp * l.pos.extend(1.);
                let radius = a.max.abs().max(a.min.abs()).length()
                    * if a.role == "canopy" { 1.16 } else { 1. };
                if (0..3).any(|axis| {
                    v[axis].abs()
                        > v.w
                            + radius
                                * (planes.col(axis).truncate().length()
                                    + planes.w_axis.truncate().length())
                }) {
                    continue;
                }
            }
            let px = pixels / dist.max(1.);
            let foliage = matches!(a.role.as_str(), "foliage" | "canopy");
            // Distant canopy has one silhouette. Avoid churning the hysteresis map
            // for the hundreds of instances that cannot cross a threshold.
            let lod = if a.role == "canopy" && dist < 107. {
                if dist < 34. {
                    0
                } else {
                    1
                }
            } else if foliage && px < 10. {
                2
            } else {
                let lod =
                    detail_level(if foliage { px * 0.52 } else { px }, previous.remove(&l.id));
                self.lods.insert(l.id, lod);
                lod
            };
            let base = Mat4::from_translation(l.pos) * Mat4::from_rotation_y(l.yaw);
            for (j, p) in parts.iter().enumerate() {
                if p.n[lod] == 0 {
                    continue;
                }
                let mut mat = base;
                if p.spin {
                    let rot = if a.role == "wind" {
                        Mat4::from_rotation_z(self.time[1])
                    } else {
                        Mat4::from_rotation_x(self.time[0] * l.rate)
                    };
                    mat *= Mat4::from_translation(p.pivot) * rot * Mat4::from_translation(-p.pivot)
                }
                if a.role == "canopy" && lod == 2 && p.n[2] == 6 {
                    mat.z_axis.w = 1.;
                }
                mat.x_axis.w = (id.min(self.kit.palettes - 1) * 2) as f32;
                mat.y_axis.w = if a.role == "dock" { 3. } else { 0. };
                batches
                    .entry((id, j, if p.n[lod] == p.n[0] { 0 } else { lod }))
                    .or_insert_with(Vec::new)
                    .push(mat.to_cols_array());
            }
        }
        self.draws.clear();
        let mut first = 0;
        for ((id, j, lod), batch) in batches {
            if first + batch.len() > 32768 {
                break;
            }
            ptr::copy_nonoverlapping(batch.as_ptr(), self.ptr.add(first), batch.len());
            self.draws
                .push((id, j, lod, first as u32, batch.len() as u32));
            first += batch.len()
        }
    }
    pub unsafe fn draw(&self, g: &Gpu, vp: Mat4, eye: Vec3, shadow: bool) -> i32 {
        let mut submitted = 0;
        if self.draws.is_empty() {
            return 0;
        }
        let (d, c) = (&g.d, g.c);
        let bind = vk::PipelineBindPoint::GRAPHICS;
        d.cmd_bind_pipeline(c, bind, if shadow { self.shadow } else { self.pipe });
        d.cmd_bind_descriptor_sets(c, bind, self.layout, 0, &[self.set], &[]);
        let data = [
            vp.x_axis,
            vp.y_axis,
            vp.z_axis,
            vp.w_axis,
            eye.extend(if shadow { 1. } else { 0. }),
            self.light[0],
            self.light[1],
        ];
        d.cmd_push_constants(
            c,
            self.layout,
            Stage::VERTEX | Stage::FRAGMENT,
            0,
            std::slice::from_raw_parts(data.as_ptr().cast(), 112),
        );
        let opaque = if shadow { self.shadow } else { self.pipe };
        let mut active = opaque;
        for &(id, j, lod, first, count) in &self.draws {
            let (b, parts) = self.loaded[id].as_ref().unwrap();
            let p = &parts[j];
            let a = &self.kit.assets[id];
            if shadow && lod == 2 && a.role == "canopy" && p.n[2] == 6 {
                continue;
            }
            let radius =
                a.max.abs().max(a.min.abs()).length() * if a.role == "canopy" { 1.16 } else { 1. };
            if (first..first + count).all(|i| {
                let m = &*self.ptr.add(i as usize);
                let v = vp * Vec4::new(m[12], m[13], m[14], 1.);
                let t = vp.transpose();
                (0..3).any(|axis| {
                    v[axis].abs()
                        > v.w
                            + radius
                                * (t.col(axis).truncate().length() + t.w_axis.truncate().length())
                })
            }) {
                continue;
            }
            let card = !shadow && a.role == "canopy" && lod == 2 && p.n[2] == 6;
            let pipeline = if card {
                self.card.unwrap_or(opaque)
            } else if matches!(a.role.as_str(), "foliage" | "canopy") {
                self.masked.map_or(opaque, |pair| pair[shadow as usize])
            } else {
                opaque
            };
            if pipeline != active {
                d.cmd_bind_pipeline(c, bind, pipeline);
                active = pipeline;
            }
            d.cmd_bind_vertex_buffers(c, 0, &[*b, self.instances], &[p.v - (2 * TEX) as u64, 0]);
            d.cmd_bind_index_buffer(c, *b, p.i - (2 * TEX) as u64, vk::IndexType::UINT32);
            let n = if shadow && matches!(a.role.as_str(), "foliage" | "canopy" | "outcrop") {
                p.n[lod.max(1)]
            } else {
                p.n[lod]
            };
            d.cmd_draw_indexed(c, n, count, 0, 0, first);
            submitted += 1;
        }
        submitted
    }
    pub unsafe fn release(self, d: &Device) {
        d.destroy_pipeline(self.pipe, None);
        if let Some(pair) = self.masked {
            for p in pair {
                d.destroy_pipeline(p, None);
            }
        }
        if let Some(card) = self.card {
            d.destroy_pipeline(card, None);
        }
        d.destroy_pipeline(self.shadow, None);
        d.destroy_pipeline_layout(self.layout, None);
        d.destroy_descriptor_pool(self.pool, None);
        d.destroy_descriptor_set_layout(self.sl, None);
        d.destroy_sampler(self.sampler, None);
        d.destroy_sampler(self.shadow_sampler, None);
    }
}

#[cfg(test)]
mod tests {
    use super::detail_level;

    #[test]
    fn small_camera_motion_keeps_trim_stable() {
        for (limit, near) in [(17., 0), (7., 1)] {
            assert_eq!(detail_level(limit * 1.01, None), near);
            assert_eq!(detail_level(limit * 0.99, None), near + 1);
            assert_eq!(detail_level(limit * 0.95, Some(near)), near);
            assert_eq!(detail_level(limit * 1.05, Some(near + 1)), near + 1);
            assert_eq!(detail_level(limit * 0.85, Some(near)), near + 1);
            assert_eq!(detail_level(limit * 1.15, Some(near + 1)), near);
        }
        assert_eq!(detail_level(60., Some(2)), 0);
        assert_eq!(detail_level(2., Some(0)), 2);
    }
}
