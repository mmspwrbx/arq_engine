use super::*;
use vk::DescriptorType as T;
pub(super) struct Pass {
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    sl: vk::DescriptorSetLayout,
    pub layout: vk::PipelineLayout,
    pipe: vk::Pipeline,
    sampler: vk::Sampler,
}
impl Pass {
    pub unsafe fn new(d: &Device, ui: Option<&std::path::Path>) -> Self {
        let mut types = vec![
            T::COMBINED_IMAGE_SAMPLER,
            if ui.is_some() {
                T::STORAGE_BUFFER
            } else {
                T::STORAGE_IMAGE
            },
        ];
        if ui.is_none() {
            types.extend([T::COMBINED_IMAGE_SAMPLER, T::STORAGE_IMAGE]);
        }
        let sizes: Vec<_> = types
            .iter()
            .map(|&ty| vk::DescriptorPoolSize {
                ty,
                descriptor_count: 1,
            })
            .collect();
        let pool = d
            .create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .pool_sizes(&sizes)
                    .max_sets(1),
                None,
            )
            .unwrap();
        let b: Vec<_> = types
            .iter()
            .enumerate()
            .map(|(i, &t)| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(i as u32)
                    .descriptor_count(1)
                    .descriptor_type(t)
                    .stage_flags(if ui.is_some() {
                        if i == 0 {
                            Stage::FRAGMENT
                        } else {
                            Stage::VERTEX
                        }
                    } else {
                        Stage::COMPUTE
                    })
            })
            .collect();
        let sl = d
            .create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&b),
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
        let ranges = [vk::PushConstantRange {
            stage_flags: Stage::COMPUTE,
            offset: 0,
            size: 80,
        }];
        let layout = d
            .create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&[sl])
                    .push_constant_ranges(if ui.is_some() { &[] } else { &ranges }),
                None,
            )
            .unwrap();
        let pipe = if let Some(dir) = ui {
            make_pipeline(dir, d, layout, "ui", false, false)
        } else {
            let code = ash::util::read_spv(&mut std::io::Cursor::new(include_bytes!(
                "../shaders/motion.c.spv"
            )))
            .unwrap();
            let m = d
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)
                .unwrap();
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(Stage::COMPUTE)
                .module(m)
                .name(c"main");
            let p = d
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[vk::ComputePipelineCreateInfo::default()
                        .layout(layout)
                        .stage(stage)],
                    None,
                )
                .unwrap()[0];
            d.destroy_shader_module(m, None);
            p
        };
        let filter = if ui.is_some() {
            vk::Filter::LINEAR
        } else {
            vk::Filter::NEAREST
        };
        let sampler = d
            .create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(filter)
                    .min_filter(filter),
                None,
            )
            .unwrap();
        Self {
            pool,
            set,
            sl,
            layout,
            pipe,
            sampler,
        }
    }
    pub unsafe fn bind(&self, d: &Device, im: Image, out: Option<Image>, buf: Option<vk::Buffer>) {
        let src = [vk::DescriptorImageInfo::default()
            .image_view(im.view)
            .image_layout(L::SHADER_READ_ONLY_OPTIMAL)
            .sampler(self.sampler)];
        let dst = [vk::DescriptorImageInfo::default()
            .image_view(out.map(|i| i.view).unwrap_or_default())
            .image_layout(L::GENERAL)];
        let b = [vk::DescriptorBufferInfo::default()
            .buffer(buf.unwrap_or_default())
            .range(vk::WHOLE_SIZE)];
        let update = vk::WriteDescriptorSet::default()
            .dst_set(self.set)
            .dst_binding(1);
        d.update_descriptor_sets(
            &[
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(0)
                    .descriptor_type(T::COMBINED_IMAGE_SAMPLER)
                    .image_info(&src),
                if buf.is_some() {
                    update.descriptor_type(T::STORAGE_BUFFER).buffer_info(&b)
                } else {
                    update.descriptor_type(T::STORAGE_IMAGE).image_info(&dst)
                },
            ],
            &[],
        )
    }
    pub unsafe fn bind_reactive(&self, d: &Device, source: Image, mask: Image) {
        let scene = [vk::DescriptorImageInfo::default()
            .sampler(self.sampler)
            .image_view(source.view)
            .image_layout(L::SHADER_READ_ONLY_OPTIMAL)];
        let dst = [vk::DescriptorImageInfo::default()
            .image_view(mask.view)
            .image_layout(L::GENERAL)];
        let update = vk::WriteDescriptorSet::default().dst_set(self.set);
        d.update_descriptor_sets(
            &[
                update
                    .dst_binding(2)
                    .descriptor_type(T::COMBINED_IMAGE_SAMPLER)
                    .image_info(&scene),
                update
                    .dst_binding(3)
                    .descriptor_type(T::STORAGE_IMAGE)
                    .image_info(&dst),
            ],
            &[],
        );
    }
    pub unsafe fn record(&self, g: &Gpu, bp: vk::PipelineBindPoint) {
        g.d.cmd_bind_pipeline(g.c, bp, self.pipe);
        g.d.cmd_bind_descriptor_sets(g.c, bp, self.layout, 0, &[self.set], &[])
    }
    pub unsafe fn release(self, d: &Device) {
        d.destroy_pipeline(self.pipe, None);
        d.destroy_descriptor_pool(self.pool, None);
        d.destroy_pipeline_layout(self.layout, None);
        d.destroy_descriptor_set_layout(self.sl, None);
        d.destroy_sampler(self.sampler, None)
    }
}
impl Gpu {
    pub(super) unsafe fn free_image(&mut self, old: Image) {
        let idx = self
            .images
            .iter()
            .position(|pair| pair.0.im == old.im)
            .unwrap();
        let (_, mem) = self.images.swap_remove(idx);
        self.allocated -= self.d.get_image_memory_requirements(old.im).size;
        self.d.destroy_image_view(old.view, None);
        self.d.destroy_image(old.im, None);
        self.d.free_memory(mem, None)
    }
}
