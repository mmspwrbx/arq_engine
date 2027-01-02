#[path="location_draw.rs"]
mod location_draw;
#[path="static_draw.rs"]
mod static_draw;
#[cfg(feature="editor")]
#[path="material_preview.rs"]
mod material_preview;
#[path = "material_runtime.rs"]
mod material_runtime;
#[path = "skin.rs"]
mod skin;
#[path = "weather_audio.rs"]
mod weather_audio;
use crate::{sky, world, world::Biome, Launch, Project};
use ash::{khr, vk, Device, Entry};
use glam::{EulerRot, Mat4, Vec2, Vec3, Vec4};
use std::{collections::HashMap, ffi::CStr, fs, ptr, time::Instant};
#[path = "canvas.rs"]
mod canvas;
#[cfg(feature = "editor")]
#[path = "editor/mod.rs"]
pub mod editor;
#[path = "debug.rs"]
mod debug;
#[path = "fsr.rs"]
mod fsr;
#[path = "fsr_trace.rs"]
mod fsr_trace;
#[path = "menu.rs"]
mod menu;
#[path = "photo.rs"]
mod photo;
#[path = "world_menu.rs"]
mod world_menu;
#[path = "pass.rs"]
mod pass;
#[path = "widgets.rs"]
mod widgets;
use pass::Pass;
#[path = "platform.rs"]
mod platform;
#[path = "samples.rs"]
mod samples;
#[path = "stream.rs"]
mod stream;
use vk::{
    AccessFlags as A, BufferUsageFlags as B, Format as F, ImageAspectFlags as Aspect,
    ImageLayout as L, ImageUsageFlags as I, MemoryPropertyFlags as M, PipelineStageFlags as P,
    ShaderStageFlags as Stage,
};
#[link(name = "vulkan-1")]
extern "system" {
    fn vkGetInstanceProcAddr(inst: vk::Instance, name: *const i8) -> vk::PFN_vkVoidFunction;
}
struct Reader {
    data: Vec<u8>,
    p: usize,
}
impl Reader {
    fn take(&mut self, n: usize) -> &[u8] {
        let a = self.p;
        self.p += n;
        &self.data[a..self.p]
    }
    fn u(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn f(&mut self) -> f32 {
        f32::from_bits(self.u())
    }
    fn v(&mut self) -> Vec3 {
        Vec3::new(self.f(), self.f(), self.f())
    }
}
struct Buffer {
    b: vk::Buffer,
    mem: vk::DeviceMemory,
    size: u64,
}
#[derive(Clone, Copy)]
struct Image {
    im: vk::Image,
    view: vk::ImageView,
    fmt: F,
    extent: vk::Extent3D,
    layers: u32,
}
fn rect(w: u32, h: u32) -> vk::Rect2D {
    vk::Rect2D::default().extent(vk::Extent2D {
        width: w,
        height: h,
    })
}
fn sub(a: Aspect, m: u32, n: u32) -> vk::ImageSubresourceLayers {
    vk::ImageSubresourceLayers::default()
        .aspect_mask(a)
        .mip_level(m)
        .layer_count(n)
}
fn range(a: Aspect, base: u32, m: u32, l: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(a)
        .base_mip_level(base)
        .level_count(m)
        .layer_count(l)
}
struct Gpu {
    d: Device,
    props: vk::PhysicalDeviceMemoryProperties,
    q: vk::Queue,
    c: vk::CommandBuffer,
    buf: Vec<Buffer>,
    images: Vec<(Image, vk::DeviceMemory)>,
    allocated: u64,
}
impl Gpu {
    unsafe fn alloc(&mut self, r: vk::MemoryRequirements, host: bool) -> vk::DeviceMemory {
        let flags = if host {
            M::HOST_VISIBLE | M::HOST_COHERENT
        } else {
            M::DEVICE_LOCAL
        };
        let ty = (0..self.props.memory_type_count)
            .find(|&i| {
                (r.memory_type_bits >> i) & 1 != 0
                    && self.props.memory_types[i as usize]
                        .property_flags
                        .contains(flags)
            })
            .unwrap();
        if !host {
            self.allocated += r.size
        }
        self.d
            .allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(r.size)
                    .memory_type_index(ty),
                None,
            )
            .unwrap()
    }
    unsafe fn buffer(&mut self, size: u64, usage: B, host: bool) -> vk::Buffer {
        let b = self
            .d
            .create_buffer(
                &vk::BufferCreateInfo::default().size(size).usage(usage),
                None,
            )
            .unwrap();
        let mem = self.alloc(self.d.get_buffer_memory_requirements(b), host);
        self.d.bind_buffer_memory(b, mem, 0).unwrap();
        self.buf.push(Buffer { b, mem, size });
        b
    }
    unsafe fn map(&self, b: vk::Buffer) -> *mut u8 {
        let m = self.buf.iter().find(|x| x.b == b).unwrap();
        self.d
            .map_memory(m.mem, 0, m.size, vk::MemoryMapFlags::empty())
            .unwrap()
            .cast()
    }
    unsafe fn image(&mut self, w: u32, h: u32, fmt: F, usage: I, mips: u32, layers: u32) -> Image {
        self.image_mapped(
            w,
            h,
            fmt,
            usage,
            mips,
            layers,
            vk::ComponentMapping::default(),
        )
    }
    unsafe fn image_mapped(
        &mut self,
        w: u32,
        h: u32,
        fmt: F,
        usage: I,
        mips: u32,
        layers: u32,
        mapping: vk::ComponentMapping,
    ) -> Image {
        let extent = vk::Extent3D {
            width: w,
            height: h,
            depth: 1,
        };
        let im = self
            .d
            .create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(fmt)
                    .extent(extent)
                    .mip_levels(mips)
                    .array_layers(layers)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(usage),
                None,
            )
            .unwrap();
        let mem = self.alloc(self.d.get_image_memory_requirements(im), false);
        self.d.bind_image_memory(im, mem, 0).unwrap();
        let mut i = Image {
            im,
            extent,
            fmt,
            view: vk::ImageView::null(),
            layers,
        };
        i.view = self.mapped_view(i, mips, mapping);
        self.images.push((i, mem));
        i
    }
    unsafe fn mapped_view(&self, i: Image, m: u32, mapping: vk::ComponentMapping) -> vk::ImageView {
        self.d
            .create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(i.im)
                    .components(mapping)
                    .view_type(if i.layers > 1 {
                        vk::ImageViewType::TYPE_2D_ARRAY
                    } else {
                        vk::ImageViewType::TYPE_2D
                    })
                    .format(i.fmt)
                    .subresource_range(range(
                        if i.fmt == F::D32_SFLOAT {
                            Aspect::DEPTH
                        } else {
                            Aspect::COLOR
                        },
                        0,
                        m,
                        i.layers,
                    )),
                None,
            )
            .unwrap()
    }
    unsafe fn begin(&self) {
        self.d
            .reset_command_buffer(self.c, vk::CommandBufferResetFlags::empty())
            .unwrap();
        self.d
            .begin_command_buffer(self.c, &vk::CommandBufferBeginInfo::default())
            .unwrap()
    }
    unsafe fn end(&self, wait: &[vk::Semaphore], signal: &[vk::Semaphore], fence: vk::Fence) {
        self.d.end_command_buffer(self.c).unwrap();
        let stages = [P::TRANSFER];
        let cs = [self.c];
        let si = vk::SubmitInfo::default()
            .command_buffers(&cs)
            .wait_semaphores(wait)
            .wait_dst_stage_mask(&stages[..wait.len()])
            .signal_semaphores(signal);
        self.d.queue_submit(self.q, &[si], fence).unwrap()
    }
    unsafe fn barrier(&self, i: Image, from: L, to: L, base: u32, mips: u32) {
        let aspect = if i.fmt == F::D32_SFLOAT {
            Aspect::DEPTH
        } else {
            Aspect::COLOR
        };
        let b = vk::ImageMemoryBarrier::default()
            .image(i.im)
            .old_layout(from)
            .new_layout(to)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(range(aspect, base, mips, i.layers))
            .src_access_mask(if from == L::UNDEFINED {
                A::empty()
            } else {
                A::MEMORY_WRITE | A::MEMORY_READ
            })
            .dst_access_mask(A::MEMORY_READ | A::MEMORY_WRITE);
        self.d.cmd_pipeline_barrier(
            self.c,
            P::ALL_COMMANDS,
            P::ALL_COMMANDS,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[b],
        )
    }
    unsafe fn upload(
        &mut self,
        r: &mut Reader,
        stage: vk::Buffer,
        p: *mut u8,
        off: &mut usize,
        stride: usize,
        usage: B,
    ) -> vk::Buffer {
        let n = r.u() as usize * stride;
        let b = self.buffer(n as u64, usage | B::TRANSFER_DST, false);
        ptr::copy_nonoverlapping(r.take(n).as_ptr(), p.add(*off), n);
        self.d.cmd_copy_buffer(
            self.c,
            stage,
            b,
            &[vk::BufferCopy::default()
                .src_offset(*off as u64)
                .size(n as u64)],
        );
        *off += n;
        b
    }
}
fn viewport(x: f32, y: f32, w: f32, h: f32) -> vk::Viewport {
    vk::Viewport {
        x,
        y,
        width: w,
        height: h,
        min_depth: 0.,
        max_depth: 1.,
    }
}
unsafe fn make_pipeline(
    dir: &std::path::Path,
    d: &Device,
    layout: vk::PipelineLayout,
    name: &str,
    shadow: bool,
    packed_trees: bool,
) -> vk::Pipeline {
    build_pipeline(dir, d, layout, name, shadow, packed_trees, None).unwrap()
}
unsafe fn build_pipeline(
    dir: &std::path::Path,
    d: &Device,
    layout: vk::PipelineLayout,
    name: &str,
    shadow: bool,
    packed_trees: bool,
    replacement: Option<&[Vec<u32>; 2]>,
) -> Result<vk::Pipeline, vk::Result> {
    let full = matches!(
        name,
        "beams" | "grade" | "edges" | "weights" | "ui" | "precipitation"
    ) || name == "clouds";
    let mut stages: Vec<vk::PipelineShaderStageCreateInfo> = vec![];
    let depth_flag = matches!(name, "wood_depth" | "horizon_depth") as u32;
    let depth_data = depth_flag.to_ne_bytes();
    let depth_entry = [vk::SpecializationMapEntry {
        constant_id: 32,
        offset: 0,
        size: 4,
    }];
    let depth_spec = vk::SpecializationInfo::default()
        .map_entries(&depth_entry)
        .data(&depth_data);
    let entries = [vk::SpecializationMapEntry {
        constant_id: 31,
        offset: 0,
        size: 4,
    }];
    let flag = (packed_trees as u32).to_ne_bytes();
    let specialization = vk::SpecializationInfo::default()
        .map_entries(&entries)
        .data(&flag);
    for (suffix, kind) in [("v", Stage::VERTEX), ("f", Stage::FRAGMENT)] {
        if shadow && suffix == "f" && name != "static_cut" {
            break;
        }
        let shader = if matches!(name, "static_card" | "static_leaf" | "static_cut") && suffix=="v" {
            "static_mesh"
        } else if matches!(name, "horizon_depth" | "horizon_equal") {
            "horizon"
        } else if matches!(name, "wood_depth" | "wood_equal") {
            "wood"
        } else if suffix == "v" && name == "beams" {
            "grade"
        } else if suffix == "v" && matches!(name, "ink" | "highlight" | "skinned_motion") {
            "skinned"
        } else if suffix == "v" && matches!(name, "coverage" | "leaves") {
            "canopy"
        } else if suffix == "v" && matches!(name, "stand_depth" | "stand_color") {
            "woodland"
        } else {
            name
        };
        let original;
        let code = if let Some(pair) = replacement {
            &pair[stages.len()]
        } else {
            let data = if shader == "static_mesh" {
                let custom=dir.join(format!("static_mesh.{suffix}.spv"));
                if dir.join("static_mesh.v.spv").is_file() && dir.join("static_mesh.f.spv").is_file() {fs::read(custom).unwrap()}
                else if suffix=="v"{include_bytes!("../shaders/static_mesh.v.spv").to_vec()}
                else{include_bytes!("../shaders/static_mesh.f.spv").to_vec()}
            } else if shader == "preview" {
                if suffix == "v" {
                    include_bytes!("../shaders/editor/preview.v.spv").to_vec()
                } else {
                    include_bytes!("../shaders/editor/preview.f.spv").to_vec()
                }
            } else if shader == "beams" {
                include_bytes!("../shaders/beams.f.spv").to_vec()
            } else {
                fs::read(dir.join(format!("{shader}.{suffix}.spv"))).unwrap()
            };
            original = ash::util::read_spv(&mut std::io::Cursor::new(data)).unwrap();
            &original
        };
        let m =
            match d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(code), None) {
                Ok(m) => m,
                Err(e) => {
                    for s in stages {
                        d.destroy_shader_module(s.module, None);
                    }
                    return Err(e);
                }
            };
        stages.push(
            vk::PipelineShaderStageCreateInfo::default()
                .stage(kind)
                .module(m)
                .name(c"main"),
        );
        if suffix == "f" && depth_flag != 0 {
            let stage = stages.last_mut().unwrap();
            *stage = stage.specialization_info(&depth_spec);
        }
        if suffix == "v" && matches!(shader, "canopy" | "woodland" | "masses" | "shadow_tree") {
            let stage = stages.last_mut().unwrap();
            *stage = stage.specialization_info(&specialization);
        }
    }
    let bindings = [
        vk::VertexInputBindingDescription {
            binding: 0,
            stride: 64,
            input_rate: vk::VertexInputRate::VERTEX,
        },
        vk::VertexInputBindingDescription {
            binding: 1,
            stride: 64,
            input_rate: vk::VertexInputRate::INSTANCE,
        },
    ];
    let mut attrs: Vec<_> = [0, 12, 24, 40, 48, 56, 0, 16, 32, 48]
        .into_iter()
        .enumerate()
        .map(|(i, offset)| vk::VertexInputAttributeDescription {
            location: i as u32,
            binding: (i >= 6) as u32,
            format: match i {
                0 | 1 => F::R32G32B32_SFLOAT,
                3 | 4 => F::R32G32_SFLOAT,
                5 => F::R8G8B8A8_UNORM,
                _ => F::R32G32B32A32_SFLOAT,
            },
            offset,
        })
        .collect();
    if matches!(
        name,
        "skinned" | "ink" | "lantern" | "highlight" | "skinned_motion"
    ) {
        attrs.truncate(6);
        attrs.push(vk::VertexInputAttributeDescription {
            location: 6,
            binding: 0,
            format: F::R32_UINT,
            offset: 60,
        });
    }
    if matches!(name,"static_mesh"|"static_card"|"static_leaf"|"static_cut") {
        attrs.push(vk::VertexInputAttributeDescription {
            location: 10,
            binding: 0,
            format: F::R8G8B8A8_UNORM,
            offset: 60,
        });
    }
    let mut vi = vk::PipelineVertexInputStateCreateInfo::default();
    if !full {
        vi = vi
            .vertex_binding_descriptions(
                if matches!(
                    name,
                    "skinned" | "ink" | "lantern" | "highlight" | "skinned_motion"
                ) {
                    &bindings[..1]
                } else {
                    &bindings
                },
            )
            .vertex_attribute_descriptions(&attrs)
    }
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let view = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .line_width(1.)
        .cull_mode(if name == "ink" {
            vk::CullModeFlags::FRONT
        } else {
            vk::CullModeFlags::NONE
        })
        .front_face(vk::FrontFace::CLOCKWISE)
        .depth_bias_enable(shadow)
        .depth_bias_constant_factor(1.0)
        .depth_bias_slope_factor(1.3);
    let ms = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let ds = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(!matches!(
            name,
            "beams" | "grade" | "edges" | "weights" | "ui" | "precipitation"
        ))
        .depth_write_enable(
            !full
                && !matches!(
                    name,
                    "water"
                        | "leaves"
                        | "stand_color"
                        | "wood_equal"
                        | "horizon_equal"
                        | "skinned_motion"
                        | "ink"
                        | "lantern"
                        | "highlight"
                ),
        )
        .depth_compare_op(
            if matches!(
                name,
                "leaves" | "stand_color" | "wood_equal" | "horizon_equal" | "skinned_motion"
            ) {
                vk::CompareOp::EQUAL
            } else {
                vk::CompareOp::LESS_OR_EQUAL
            },
        );
    let blend = [vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(
            if matches!(
                name,
                "coverage" | "stand_depth" | "wood_depth" | "horizon_depth"
            ) {
                vk::ColorComponentFlags::empty()
            } else {
                vk::ColorComponentFlags::RGBA
            },
        )
        .blend_enable(matches!(
            name,
            "water" | "ui" | "precipitation" | "lantern" | "highlight"
        ))
        .src_color_blend_factor(if matches!(name, "ui" | "lantern") {
            vk::BlendFactor::ONE
        } else {
            vk::BlendFactor::SRC_ALPHA
        })
        .dst_alpha_blend_factor(
            if matches!(name, "ui" | "precipitation" | "lantern" | "water") {
                vk::BlendFactor::ONE_MINUS_SRC_ALPHA
            } else {
                vk::BlendFactor::ZERO
            },
        )
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .src_alpha_blend_factor(if name == "water" {
            vk::BlendFactor::ZERO
        } else {
            vk::BlendFactor::ONE
        })];
    let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(if shadow {
        &[]
    } else {
        &blend
    });
    let dyns = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynstate = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyns);
    let fmts = [if name == "skinned_motion" {
        F::R16G16_SFLOAT
    } else if matches!(
        name,
        "beams" | "grade" | "edges" | "weights" | "ui" | "precipitation"
    ) {
        F::R8G8B8A8_UNORM
    } else {
        F::R8G8B8A8_SRGB
    }];
    let mut render = vk::PipelineRenderingCreateInfo::default()
        .color_attachment_formats(if shadow { &[] } else { &fmts })
        .depth_attachment_format(
            if matches!(
                name,
                "beams" | "grade" | "edges" | "weights" | "ui" | "precipitation"
            ) {
                F::UNDEFINED
            } else {
                F::D32_SFLOAT
            },
        );
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .layout(layout)
        .vertex_input_state(&vi)
        .input_assembly_state(&ia)
        .viewport_state(&view)
        .rasterization_state(&raster)
        .multisample_state(&ms)
        .depth_stencil_state(&ds)
        .color_blend_state(&cb)
        .dynamic_state(&dynstate)
        .push_next(&mut render);
    let pipe = d.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None);
    for s in stages {
        d.destroy_shader_module(s.module, None)
    }
    match pipe {
        Ok(p) => Ok(p[0]),
        Err((partial, e)) => {
            for p in partial {
                d.destroy_pipeline(p, None);
            }
            Err(e)
        }
    }
}

#[derive(Clone, Copy)]
struct Draw {
    slot: usize,
    m: usize,
    base: u32,
    n: u32,
    cast: u32,
    v: i32,
    first: u32,
    count: u32,
    lo: u32,
    lc: u32,
    err: f32,
    center: Vec3,
    extent: Vec3,
    end: f32,
    bias: f32,
    start: f32,
}
fn visible(vp: Mat4, b: &Draw) -> bool {
    let x = vp.transpose();
    let w = x.w_axis;
    for p in [
        w + x.x_axis,
        w - x.x_axis,
        w + x.y_axis,
        w - x.y_axis,
        x.z_axis,
        w - x.z_axis,
    ] {
        if p.dot(b.center.extend(1.)) + p.truncate().abs().dot(b.extent) < 0. {
            return false;
        }
    }
    true
}
unsafe fn preferred(instance: &ash::Instance) -> Result<vk::PhysicalDevice, vk::Result> {
    let devices = instance.enumerate_physical_devices()?;
    if devices.is_empty() {
        return Err(vk::Result::ERROR_INITIALIZATION_FAILED);
    }
    let dev = *devices
        .iter()
        .find(|&&x| {
            instance.get_physical_device_properties(x).device_type
                == vk::PhysicalDeviceType::DISCRETE_GPU
        })
        .unwrap_or(&devices[0]);
    Ok(dev)
}
/// Query the Vulkan device without a project, window, shader library or world.
pub fn adapter() -> Result<String, vk::Result> {
    unsafe {
        let entry = Entry::from_static_fn(ash::StaticFn {
            get_instance_proc_addr: vkGetInstanceProcAddr,
        });
        let app = vk::ApplicationInfo::default()
            .application_name(c"ARQ")
            .api_version(vk::API_VERSION_1_3);
        let instance = entry.create_instance(
            &vk::InstanceCreateInfo::default().application_info(&app),
            None,
        )?;
        let choice = match preferred(&instance) {
            Ok(d) => d,
            Err(e) => {
                instance.destroy_instance(None);
                return Err(e);
            }
        };
        let props = instance.get_physical_device_properties(choice);
        let name = CStr::from_ptr(props.device_name.as_ptr())
            .to_string_lossy()
            .into_owned();
        instance.destroy_instance(None);
        Ok(name)
    }
}
/// Opens the platform window and runs the render loop.
///
/// # Safety
/// Supply a trusted asset library and SPIR-V built to the matching vertex, descriptor
/// and page layout. Indices, strides and material offsets in the binary are unchecked.
pub unsafe fn run<G: Project>(config: Launch) {
    let Launch {
        seed,
        tag,
        content,
        output,
        args,
    } = config;
    let shader_dir = content.join("spv");
    let title = std::ffi::CString::new(G::TITLE).unwrap();
    let indirect = !args.iter().any(|a| a == "direct" || a == "base");
    let args_no_band = args.iter().any(|a| a == "no_band");
    let shell = indirect && args.iter().any(|a| a == "shell");
    let trees =
        G::TREE_BOUNDS && !shell && !args_no_band && !args.iter().any(|a| a == "wide_bounds");
    let specialize = !args.iter().any(|a| a == "base");
    let prepass = indirect && !args.iter().any(|a| a == "indirect");
    let _mode = if prepass {
        "depth"
    } else if indirect {
        "indirect"
    } else if specialize {
        "direct"
    } else {
        "base"
    };
    let flight = args.iter().any(|a| a == "flight");
    let suite = args.iter().any(|a| a == "suite");
    let traverse = args.iter().any(|a| a == "traverse");
    let fixed = args.iter().any(|a| a == "fixed");
    let param = |prefix: &str| {
        args.iter()
            .find_map(|s| s.strip_prefix(prefix)?.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let date = param("day=");
    let hour = param("hour=").unwrap_or(11.5) / 24.;
    let weather_id = param("weather=").unwrap_or(0.).clamp(0., 14.) as i32;
    let total = param("frames=").unwrap_or(if suite {
        1200.
    } else if flight {
        G::FRAMES as f64
    } else {
        360.
    }) as i32;
    let present = suite || flight || args.iter().any(|a| a == "present");
    let ui_test = args.iter().any(|a| a == "ui_test")
        && args
            .iter()
            .all(|a| matches!(a.as_str(), "menu" | "ui_test"));
    let photo_test =
        args.iter().any(|a| a == "photo_test") && std::env::var_os("ARQ_TEST_OUTPUT").is_some();
    let world_test = args.iter().any(|a| a == "world_test")
        && std::env::var_os("ARQ_TEST_OUTPUT").is_some()
        && std::env::var_os("ARQ_TEST_OUTPUT") == std::env::var_os("LOCALAPPDATA");
    let smoke = ui_test || photo_test || world_test || args.iter().any(|a| a == "smoke");
    let manual = !present
        && !args
            .iter()
            .any(|a| a == "movie" || a == "bench" || a == "shot");
    let shot = args.iter().any(|a| a == "shot");
    let (mut w, mut h) = if args.iter().any(|a| a == "1440") {
        (2560, 1440)
    } else {
        (1920, 1080)
    };
    let starting = Instant::now();
    let mut r = Reader {
        data: fs::read(content.join("assets.vk")).unwrap(),
        p: 0,
    };
    assert_eq!(r.u(), 0x1257);
    let load_ms = starting.elapsed().as_secs_f64() * 1000.;
    let sky = r.u() as usize;
    let grade = r.u() as usize;
    let _ = r.v();
    let _ = r.v();
    #[cfg(feature = "editor")]
    let dock = editor::bridge::parent();
    let mut save_slots = (manual
        && (!smoke || world_test)
        && !args.iter().any(|a| {
            matches!(
                a.as_str(),
                "flightcam"
                    | "play"
                    | "debug"
                    | "pause"
                    | "settings"
                    | "travel_test"
                    | "resize_test"
            )
        }))
    .then(G::saves)
    .flatten();
    let current = save_slots.as_mut().and_then(|list| {
        while let Some(slot) = list.first() {
            if G::select_world(slot).is_ok() {
                break;
            }
            list.remove(0);
        }
        list.first().cloned()
    });
    let seed = current.as_ref().map_or(seed, |slot| slot.seed);
    let resume_test = world_test && current.is_some();
    let mut terrain = world::World::<G>::new(seed);
    let (mut home, mut ori) = G::start(&terrain, tag);
    if let Some(site) = param("site=").filter(|i| (0.0..G::SITES as f64).contains(i)) {
        (home, ori) = G::visit(&terrain, site as usize);
    }
    let pose = args.iter().find_map(|s| s.strip_prefix("pose="));
    if let Some(p) = pose {
        let v: Vec<f32> = p
            .split(',')
            .map(|x| x.parse().expect("pose=x,y,z,pitch,yaw (radians)"))
            .collect();
        assert!(v.len() == 5 && v.iter().all(|x| x.is_finite()));
        home = Vec3::new(v[0], v[1], v[2]);
        ori = Vec3::new(v[3], v[4], 0.);
    }
    let approach = args.iter().any(|s| s == "approach");
    let mut stream = stream::Stream::new::<G>(seed);
    let directory = output.join(tag);
    if !manual || ui_test || photo_test || world_test {
        fs::create_dir_all(&directory).unwrap()
    }
    let _reference_sun = r.v();
    let base_fov = r.f().to_radians();
    let near = r.f();
    let far = r.f();
    let entry = Entry::from_static_fn(ash::StaticFn {
        get_instance_proc_addr: vkGetInstanceProcAddr,
    });
    let ext = [
        khr::surface::NAME.as_ptr(),
        khr::win32_surface::NAME.as_ptr(),
    ];
    let app = vk::ApplicationInfo::default()
        .application_name(&title)
        .api_version(vk::API_VERSION_1_3);
    let instance = entry
        .create_instance(
            &vk::InstanceCreateInfo::default()
                .application_info(&app)
                .enabled_extension_names(&ext),
            None,
        )
        .unwrap();
    let dev = preferred(&instance).expect("No Vulkan GPU available");
    let props = instance.get_physical_device_properties(dev);
    let fam = instance
        .get_physical_device_queue_family_properties(dev)
        .iter()
        .position(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        .unwrap() as u32;
    let qs = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(fam)
        .queue_priorities(&[1.])];
    let mut extensions = vec![khr::swapchain::NAME.as_ptr()];
    let budget = !manual
        && instance
            .enumerate_device_extension_properties(dev)
            .unwrap_or_default()
            .iter()
            .any(|e| CStr::from_ptr(e.extension_name.as_ptr()) == ash::ext::memory_budget::NAME);
    if budget {
        extensions.push(ash::ext::memory_budget::NAME.as_ptr());
    }
    let mut dynamic = vk::PhysicalDeviceDynamicRenderingFeatures::default().dynamic_rendering(true);
    let detail = args.iter().any(|a| a == "profile");
    let dynamic_weather = args.iter().any(|a| a == "weather");
    let stats = detail
        && instance
            .get_physical_device_features(dev)
            .pipeline_statistics_query
            != 0;
    let bc = instance.get_physical_device_features(dev).texture_compression_bc != 0;
    let features = vk::PhysicalDeviceFeatures::default().texture_compression_bc(bc)
        .shader_storage_image_extended_formats(
            instance
                .get_physical_device_features(dev)
                .shader_storage_image_extended_formats
                != 0,
        )
        .shader_storage_image_write_without_format(
            instance
                .get_physical_device_features(dev)
                .shader_storage_image_write_without_format
                != 0,
        )
        .sampler_anisotropy(true)
        .pipeline_statistics_query(stats)
        .multi_draw_indirect(true)
        .draw_indirect_first_instance(true);
    let d = instance
        .create_device(
            dev,
            &vk::DeviceCreateInfo::default()
                .queue_create_infos(&qs)
                .enabled_extension_names(&extensions)
                .enabled_features(&features)
                .push_next(&mut dynamic),
            None,
        )
        .unwrap();
    let q = d.get_device_queue(fam, 0);
    let pool = d
        .create_command_pool(
            &vk::CommandPoolCreateInfo::default()
                .queue_family_index(fam)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
            None,
        )
        .unwrap();
    let c = d
        .allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(pool)
                .command_buffer_count(1),
        )
        .unwrap()[0];
    let mut g = Gpu {
        d: d.clone(),
        props: instance.get_physical_device_memory_properties(dev),
        q,
        c,
        buf: vec![],
        images: vec![],
        allocated: 0,
    };
    let surface_api = khr::surface::Instance::new(&entry, &instance);
    let sw = khr::swapchain::Device::new(&instance, &d);
    let mut chain = vk::SwapchainKHR::null();
    let mut surface = vk::SurfaceKHR::null();
    let mut hwnd = 0;
    let mut back = vec![];
    let ready = d
        .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
        .unwrap();
    let mut signals = vec![];
    let tools_preview = !manual
        && args.iter().any(|a| a == "game")
        && args.iter().any(|a| a == "movie")
        && args.iter().any(|a| a == "tools_preview");
    let show_ui = tools_preview
        || manual
        || args
            .iter()
            .any(|a| matches!(a.as_str(), "hud" | "settings" | "pause" | "menu" | "debug"));
    let restore = manual
        && !smoke
        && !args.iter().any(|a| {
            matches!(
                a.as_str(),
                "resize_test" | "travel_test" | "1080" | "1440" | "play"
            )
        });
    let mut settings = if restore { menu::load() } else { menu::DEFAULT };
    if restore {
        (w, h) = menu::SIZES[settings[1] as usize]
    } else if h == 1440 {
        settings[1] = 2
    }
    if args.iter().any(|s| s == "noaa") {
        settings[6] = 0
    }
    if args.iter().any(|s| s == "nodof") {
        settings[7] = 0
    }
    if args.iter().any(|s| s == "nobloom") {
        settings[15] = 0
    }
    #[cfg(feature = "editor")]
    if G::EDITOR || dock.is_some() {
        (w, h) = (1600, 900);
        settings[0] = 0;
    }
    if manual || present {
        #[cfg(feature="editor")]
        let smoke=smoke||dock.is_some();
        let (inst, window) = platform::open(
            &title,
            w,
            h,
            smoke
                || (present && !args.iter().any(|a| a == "visible"))
                || args.iter().any(|a| a == "resize_test")
                || args.iter().any(|a| a == "travel_test"),
        );
        hwnd = window;
        #[cfg(feature="editor")]
        if let Some(parent)=dock {editor::bridge::attach(hwnd,parent);(w,h)=platform::extent(hwnd);}
        if settings[0] != 0 {
            platform::window(hwnd, true, (w, h));
            (w, h) = platform::extent(hwnd)
        }
        surface = khr::win32_surface::Instance::new(&entry, &instance)
            .create_win32_surface(
                &vk::Win32SurfaceCreateInfoKHR::default()
                    .hinstance(inst)
                    .hwnd(hwnd),
                None,
            )
            .unwrap();
    }

    if args.iter().any(|a| a == "fsr2") {
        settings[3] = 1
    } else if args.iter().any(|a| a == "fsr3") {
        settings[3] = 2
    }
    let recreate = |old: vk::SwapchainKHR,
                    signals: &mut Vec<vk::Semaphore>,
                    back: &mut Vec<Image>,
                    sync: bool| {
        d.device_wait_idle().unwrap();
        for sem in signals.drain(..) {
            d.destroy_semaphore(sem, None)
        }
        back.clear();
        let caps = surface_api
            .get_physical_device_surface_capabilities(dev, surface)
            .unwrap();
        let extent = caps.current_extent;
        let fmt = F::B8G8R8A8_UNORM;
        let chain = sw
            .create_swapchain(
                &vk::SwapchainCreateInfoKHR::default()
                    .surface(surface)
                    .old_swapchain(old)
                    .min_image_count(caps.min_image_count.max(2))
                    .image_extent(extent)
                    .image_array_layers(1)
                    .image_format(fmt)
                    .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
                    .image_usage(I::TRANSFER_DST)
                    .pre_transform(caps.current_transform)
                    .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                    .present_mode({
                        let pm = if !sync
                            && surface_api
                                .get_physical_device_surface_present_modes(dev, surface)
                                .unwrap()
                                .contains(&vk::PresentModeKHR::IMMEDIATE)
                        {
                            vk::PresentModeKHR::IMMEDIATE
                        } else {
                            vk::PresentModeKHR::FIFO
                        };
                        println!("Present mode {}", pm.as_raw());
                        pm
                    }),
                None,
            )
            .unwrap();
        for im in sw.get_swapchain_images(chain).unwrap() {
            signals.push(
                d.create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                    .unwrap(),
            );
            back.push(Image {
                im,
                view: vk::ImageView::null(),
                fmt,
                extent: vk::Extent3D {
                    width: extent.width,
                    height: extent.height,
                    depth: 1,
                },
                layers: 1,
            })
        }
        if old != vk::SwapchainKHR::null() {
            sw.destroy_swapchain(old, None)
        }
        chain
    };
    if hwnd != 0 {
        chain = recreate(chain, &mut signals, &mut back, settings[2] != 0);
    }
    #[cfg(feature = "editor")]
    if G::EDITOR {
        drop(stream);
        editor::session(
            &mut g, &mut r, &content, &output, &args, hwnd, &sw,
            &mut chain, &mut back, &mut signals, ready, recreate,
        );
        sw.destroy_swapchain(chain, None);
        surface_api.destroy_surface(surface, None);
        for (i, m) in g.images {
            d.destroy_image_view(i.view, None);
            d.destroy_image(i.im, None);
            d.free_memory(m, None);
        }
        for b in g.buf {
            d.destroy_buffer(b.b, None);
            d.free_memory(b.mem, None);
        }
        d.destroy_semaphore(ready, None);
        for done in signals {
            d.destroy_semaphore(done, None);
        }
        d.destroy_command_pool(pool, None);
        d.destroy_device(None);
        instance.destroy_instance(None);
        return;
    }
    let shadow = g.image(
        4096,
        4096,
        F::D32_SFLOAT,
        I::DEPTH_STENCIL_ATTACHMENT | I::SAMPLED,
        1,
        1,
    );
    let targets = |g: &mut Gpu, w, h| {
        let color = g.image(
            w,
            h,
            F::R8G8B8A8_SRGB,
            I::COLOR_ATTACHMENT | I::TRANSFER_SRC | I::SAMPLED,
            1,
            1,
        );
        let mips = g.image(
            w,
            h,
            F::R8G8B8A8_UNORM,
            I::TRANSFER_SRC | I::TRANSFER_DST | I::SAMPLED,
            4,
            1,
        );
        let target = g.image(
            w,
            h,
            F::R8G8B8A8_UNORM,
            I::TRANSFER_SRC | I::COLOR_ATTACHMENT | I::SAMPLED,
            1,
            1,
        );
        let depth = g.image(
            w,
            h,
            F::D32_SFLOAT,
            I::DEPTH_STENCIL_ATTACHMENT | I::TRANSFER_SRC | I::SAMPLED,
            1,
            1,
        );
        let zd = g.image(w, h, F::D32_SFLOAT, I::TRANSFER_DST | I::SAMPLED, 1, 1);
        let edge = g.image(
            w,
            h,
            F::R8G8B8A8_UNORM,
            I::SAMPLED | I::COLOR_ATTACHMENT,
            1,
            1,
        );
        let weights = g.image(
            w,
            h,
            F::R8G8B8A8_UNORM,
            I::SAMPLED | I::COLOR_ATTACHMENT,
            1,
            1,
        );
        [color, mips, target, depth, zd, edge, weights]
    };
    let mut display = (w, h);
    let mut error_fsr = false;
    let mut dispatch_trace =
        (!manual && args.iter().any(|a| a == "fsr_trace")).then(|| fsr_trace::Trace::new(&d));
    let tracing = dispatch_trace.is_some();
    let configure =
        |g: &mut Gpu, settings: &mut menu::Config, sz: (u32, u32), failed: &mut bool| {
            if settings[3] == 0 {
                return None;
            }
            match fsr::Fsr::new(&instance, dev, g, settings[3] + 1, settings[4], sz, tracing) {
                Ok(f) => {
                    *failed = false;
                    Some(f)
                }
                Err(e) => {
                    eprintln!("AMD FSR: {e}");
                    *failed = true;
                    settings[3] = 0;
                    None
                }
            }
        };
    let mut upscaler = configure(&mut g, &mut settings, display, &mut error_fsr);
    let mut active = settings;
    (w, h) = upscaler.as_ref().map_or(display, fsr::Fsr::size);
    let [mut color, mut mips, mut target, mut depth, mut zd, mut edge, mut weights] =
        targets(&mut g, w, h);
    let mut bindings = Vec::new();
    let camera = g.buffer(crate::lighting::CAM_BYTES, B::UNIFORM_BUFFER, true);
    let cam_ptr = g.map(camera).cast::<f32>();
    let capture = !manual && args.iter().any(|a| a == "capture");
    let read = if shot
        || capture
        || ui_test
        || photo_test
        || world_test
        || args.iter().any(|s| s == "movie")
    {
        g.buffer((display.0 * display.1 * 4) as u64, B::TRANSFER_DST, true)
    } else {
        vk::Buffer::null()
    };
    let scripted = args.iter().any(|a| a == "game");
    let mut playable = (scripted
        || photo_test
        || world_test
        || ui_test && std::env::var_os("ARQ_TEST_OUTPUT").is_some()
        || manual
            && !smoke
            && !args
                .iter()
                .any(|a| matches!(a.as_str(), "flightcam" | "resize_test" | "travel_test")))
    .then(|| G::actor(&content, seed, &args))
    .flatten();
    let has_actor = playable.is_some();
    let mut actor_frame = crate::motion::Frame::default();
    let stage = g.buffer(
        (r.data.len() as u64 + 1048576 + if has_actor { 64 * 1024 * 1024 } else { 0 })
            .max(2048 * 2048 * 4),
        B::TRANSFER_SRC,
        true,
    );
    let p = g.map(stage);
    #[cfg(feature="editor")]
    let mut studio=dock.map(|p0|editor::runtime::Preview::new(&mut g,stage,p,p0));
    #[cfg(feature="editor")]
    let show_ui=show_ui && studio.is_none();
    let mut meshes=G::settlements().filter(|_|bc).map(|kit|static_draw::Meshes::new(&mut g,&content,kit,shadow,camera));
    let mut locations=G::locations().filter(|c|!c.is_empty()).map(|cat|location_draw::Pass::new(&mut g,cat));
    let mut canvas = show_ui.then(|| canvas::Canvas::new(&mut g, &content, stage, p));
    let mut off = 0;
    g.begin();
    let upload_start = Instant::now();
    let mut textures = vec![];
    let small_textures = !args.iter().any(|a| a == "rgba_textures");
    let filterable = |fmt| {
        instance
            .get_physical_device_format_properties(dev, fmt)
            .optimal_tiling_features
            .contains(
                vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR
                    | vk::FormatFeatureFlags::TRANSFER_DST
                    | vk::FormatFeatureFlags::SAMPLED_IMAGE,
            )
    };
    for _ in 0..r.u() {
        let tw = r.u();
        let th = r.u();
        let fmt = match r.u() {
            5 => F::R8G8B8A8_UNORM,
            8 => F::R32_SFLOAT,
            9 => F::R32G32_SFLOAT,
            11 => F::R32G32B32A32_SFLOAT,
            2 => F::R8_UNORM,
            x => panic!("format {x}"),
        };
        let levels = r.u();
        let layers = r.u();
        let len = r.u() as usize;
        let source = r.take(len);
        let mut mapping = vk::ComponentMapping::default();
        let fmt = if small_textures
            && fmt == F::R8G8B8A8_UNORM
            && source.chunks_exact(4).all(|c| c[0] == c[1] && c[1] == c[2])
            && filterable(F::R8G8_UNORM)
            && filterable(F::R8_UNORM)
        {
            mapping.g = vk::ComponentSwizzle::R;
            mapping.b = vk::ComponentSwizzle::R;
            if source.chunks_exact(4).all(|c| c[3] == 255) {
                mapping.a = vk::ComponentSwizzle::ONE;
                F::R8_UNORM
            } else {
                mapping.a = vk::ComponentSwizzle::G;
                F::R8G8_UNORM
            }
        } else {
            fmt
        };
        let t = g.image_mapped(
            tw,
            th,
            fmt,
            I::SAMPLED | I::TRANSFER_DST,
            levels,
            layers,
            mapping,
        );
        off = (off + 15) & !15;
        let len = if mapping.g == vk::ComponentSwizzle::R {
            let stride = if fmt == F::R8_UNORM { 1 } else { 2 };
            for (i, c) in source.chunks_exact(4).enumerate() {
                *p.add(off + i * stride) = c[0];
                if stride == 2 {
                    *p.add(off + i * stride + 1) = c[3];
                }
            }
            len / 4 * stride
        } else {
            ptr::copy_nonoverlapping(source.as_ptr(), p.add(off), len);
            len
        };
        g.barrier(t, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, levels);
        let mut cp = vec![];
        let mut idx = off;
        for layer in 0..layers {
            for m in 0..levels {
                let width = (tw >> m).max(1);
                let height = (th >> m).max(1);
                cp.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(idx as u64)
                        .image_subresource(sub(Aspect::COLOR, m, 1).base_array_layer(layer))
                        .image_extent(vk::Extent3D {
                            width,
                            height,
                            depth: 1,
                        }),
                );
                idx += (width * height) as usize
                    * match fmt {
                        F::R32G32B32A32_SFLOAT => 16,
                        F::R32G32_SFLOAT => 8,
                        F::R8G8_UNORM => 2,
                        F::R8_UNORM => 1,
                        _ => 4,
                    };
            }
        }
        assert_eq!(idx, off + len);
        off = (idx + 3) & !3;
        d.cmd_copy_buffer_to_image(c, stage, t.im, L::TRANSFER_DST_OPTIMAL, &cp);
        g.barrier(
            t,
            L::TRANSFER_DST_OPTIMAL,
            L::SHADER_READ_ONLY_OPTIMAL,
            0,
            levels,
        );
        textures.push(t);
    }
    let texture_bytes = off;
    let texture_time = upload_start.elapsed();
    let mut samplers = vec![];
    for i in 0..9 {
        let mode = if i & 1 != 0 || i == 8 {
            vk::SamplerAddressMode::CLAMP_TO_EDGE
        } else {
            vk::SamplerAddressMode::REPEAT
        };
        let f = if i & 2 != 0 {
            vk::Filter::NEAREST
        } else {
            vk::Filter::LINEAR
        };
        samplers.push(
            d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(f)
                    .min_filter(f)
                    .address_mode_u(mode)
                    .address_mode_v(mode)
                    .address_mode_w(mode)
                    .mipmap_mode(if i & 2 == 0 {
                        vk::SamplerMipmapMode::LINEAR
                    } else {
                        vk::SamplerMipmapMode::NEAREST
                    })
                    .max_lod(16.)
                    .anisotropy_enable(i & 4 != 0)
                    .max_anisotropy(4.)
                    .compare_enable(i == 8)
                    .compare_op(vk::CompareOp::LESS_OR_EQUAL),
                None,
            )
            .unwrap(),
        )
    }
    let pages = g.image(
        33,
        33,
        F::R32G32B32A32_SFLOAT,
        I::TRANSFER_DST | I::SAMPLED,
        1,
        stream::GRID_LAYERS as u32,
    );
    g.barrier(pages, L::UNDEFINED, L::SHADER_READ_ONLY_OPTIMAL, 0, 1);
    const SIDE: u32 = crate::motion::FIELD_SIZE as u32;
    const FIELD_BYTES: usize = (SIDE * SIDE * 2) as usize;
    let footprint_field = has_actor.then(|| {
        let target = g.image(
            SIDE,
            SIDE,
            F::R8G8_UNORM,
            I::TRANSFER_DST | I::SAMPLED,
            1,
            1,
        );
        g.barrier(target, L::UNDEFINED, L::SHADER_READ_ONLY_OPTIMAL, 0, 1);
        let upload = g.buffer(FIELD_BYTES as u64, B::TRANSFER_SRC, true);
        (target, upload, g.map(upload))
    });
    let staging = g.buffer(
        (stream::MAX_UPLOAD * stream::STAGE) as u64,
        B::TRANSFER_SRC,
        true,
    );
    let staging_ptr = g.map(staging);
    let ub = vk::DescriptorType::UNIFORM_BUFFER;
    let combined = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let binds: Vec<_> = (0..16)
        .map(|i| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(i)
                .descriptor_type(if i < 2 { ub } else { combined })
                .descriptor_count(1)
                .stage_flags(Stage::VERTEX | Stage::FRAGMENT)
        })
        .collect();
    let sl = d
        .create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&binds),
            None,
        )
        .unwrap();
    let layout = d
        .create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default()
                .set_layouts(&[sl])
                .push_constant_ranges(&[vk::PushConstantRange {
                    stage_flags: Stage::VERTEX,
                    offset: 0,
                    size: 4,
                }]),
            None,
        )
        .unwrap();
    let nm = r.u();
    let mats = g.buffer(2048 * nm as u64, B::UNIFORM_BUFFER, true);
    let mp = g.map(mats);
    let slots = if has_actor {
        crate::motion::MAX_VIEWS as u32
    } else {
        1
    };
    let dp = d
        .create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(nm + slots)
                .pool_sizes(&[
                    vk::DescriptorPoolSize {
                        ty: ub,
                        descriptor_count: (nm + slots) * 2,
                    },
                    vk::DescriptorPoolSize {
                        ty: combined,
                        descriptor_count: (nm + slots) * 14,
                    },
                ]),
            None,
        )
        .unwrap();
    let sets = d
        .allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(dp)
                .set_layouts(&vec![sl; (nm + slots) as usize]),
        )
        .unwrap();
    let pipe_start = Instant::now();
    let mut ranges = vec![];
    let mut names = vec![];
    let stand_depth = if prepass
        && !args.iter().any(|a| a == "legacy")
        && shader_dir.join("stand_depth.f.spv").is_file()
        && shader_dir.join("stand_color.f.spv").is_file()
    {
        Some(make_pipeline(
            &shader_dir,
            &d,
            layout,
            "stand_depth",
            false,
            indirect,
        ))
    } else {
        None
    };
    let coverage = if prepass {
        make_pipeline(&shader_dir, &d, layout, "coverage", false, indirect)
    } else {
        vk::Pipeline::null()
    };
    let hz = prepass && G::HORIZON_PREPASS && !args.iter().any(|a| a == "no_horizon_z");
    let horizon_depth =
        hz.then(|| make_pipeline(&shader_dir, &d, layout, "horizon_depth", false, indirect));
    let wood_depth = (prepass && G::WOOD_PREPASS && !args.iter().any(|a| a == "no_wood_z"))
        .then(|| make_pipeline(&shader_dir, &d, layout, "wood_depth", false, indirect));
    let mut pipes = HashMap::new();
    let mut main_pipes = vec![];
    let mut cooked = material_runtime::load(&content);
    let mut custom_pipes = Vec::new();
    let mut shade_pipes = vec![];
    for i in 0..nm as usize {
        let mut name = String::from_utf8_lossy(r.take(32))
            .trim_end_matches('\0')
            .to_string();
        ptr::copy_nonoverlapping(r.take(2048).as_ptr(), mp.add(i * 2048), 2048);
        let flag = |a: usize| *mp.add(i * 2048 + a) != 0;
        if specialize && name == "meadow" && !flag(576) {
            name = if !flag(544) {
                "ground"
            } else if flag(704) {
                "finegrass"
            } else if flag(768) {
                "fargrass"
            } else {
                "lawn"
            }
            .into()
        }
        // Keep the original descriptor and pipeline together on any failure.
        let override_slot = cooked.remove(&i).and_then(|material| {
            let record = &r.data[r.p - 2080..r.p + 96];
            match material.pipeline(&shader_dir, &d, layout, &name, wood_depth.is_some(), indirect, record, &textures) {
                Some(pipe) => {
                    custom_pipes.push(pipe);
                    // std140 Material._gapyear_state, unused by stock passes.
                    ptr::copy_nonoverlapping(material.params.as_ptr(), mp.add(i * 2048 + 16).cast(), 4);
                    eprintln!("Material slot {i}: {name} override");
                    Some((pipe, material.maps))
                }
                None => { eprintln!("Incompatible material slot {i}: using {name}"); None }
            }
        });
        ranges.push(*(mp.add(i * 2048 + 1024) as *const f32));
        let bi = [
            vk::DescriptorBufferInfo::default()
                .buffer(camera)
                .range(crate::lighting::CAM_BYTES),
            vk::DescriptorBufferInfo::default()
                .buffer(mats)
                .offset(i as u64 * 2048)
                .range(2048),
        ];
        let ii: Vec<_> = (0..14)
            .map(|j| {
                let (im, si) = if j == 13 {
                    (pages, 1)
                } else if j == 0 {
                    (shadow, 8)
                } else {
                    let id = r.u() as usize;
                    let code = r.u() as usize;
                    let id = override_slot.as_ref().and_then(|(_, maps)| maps[j - 1]).unwrap_or(id);
                    if name == "ground" && j == 4 && footprint_field.is_some() {
                        (footprint_field.unwrap().0, 1)
                    } else {
                        if id >= 65530 {
                            bindings.push((sets[i], j as u32 + 2, code, id));
                        }
                        (
                            match id {
                                65534 => mips,
                                65533 => zd,
                                65532 => edge,
                                65531 => weights,
                                65530 => depth,
                                _ => textures[id],
                            },
                            code,
                        )
                    }
                };
                vk::DescriptorImageInfo::default()
                    .sampler(samplers[si])
                    .image_view(im.view)
                    .image_layout(L::SHADER_READ_ONLY_OPTIMAL)
            })
            .collect();
        let writes: Vec<_> = (0..16)
            .map(|j| {
                let a = vk::WriteDescriptorSet::default()
                    .dst_set(sets[i])
                    .dst_binding(j as u32);
                if j < 2 {
                    a.descriptor_type(ub).buffer_info(&bi[j..j + 1])
                } else {
                    a.descriptor_type(combined).image_info(&ii[j - 2..j - 1])
                }
            })
            .collect();
        d.update_descriptor_sets(&writes, &[]);
        let pair = *pipes.entry(name.clone()).or_insert_with(|| {
            let a = make_pipeline(
                &shader_dir,
                &d,
                layout,
                if hz && name == "horizon" {
                    "horizon_equal"
                } else if wood_depth.is_some() && name == "wood" {
                    "wood_equal"
                } else if stand_depth.is_some() && name == "woodland" {
                    "stand_color"
                } else if prepass && name == "canopy" {
                    "leaves"
                } else {
                    &name
                },
                false,
                indirect,
            );
            let b = if matches!(
                name.as_str(),
                "beams" | "grade" | "edges" | "weights" | "ui" | "precipitation"
            ) || name == "clouds"
            {
                vk::Pipeline::null()
            } else {
                make_pipeline(&shader_dir, &d, layout, &name, true, indirect)
            };
            (a, b)
        });
        main_pipes.push(override_slot.map_or(pair.0, |(pipe, _)| pipe));
        shade_pipes.push(pair.1);
        names.push(name)
    }
    // Grade samples the sky material's cloud field through its spare texture slot.
    let beams = (G::LIGHTING.preset != 0).then(|| {
        let im = g.image(
            480,
            270,
            F::R8G8B8A8_UNORM,
            I::SAMPLED | I::COLOR_ATTACHMENT,
            1,
            1,
        );
        let info = [vk::DescriptorImageInfo::default()
            .sampler(samplers[1])
            .image_view(im.view)
            .image_layout(L::SHADER_READ_ONLY_OPTIMAL)];
        d.update_descriptor_sets(
            &[vk::WriteDescriptorSet::default()
                .dst_set(sets[grade])
                .dst_binding(13)
                .descriptor_type(combined)
                .image_info(&info)],
            &[],
        );
        d.update_descriptor_sets(
            &[],
            &[vk::CopyDescriptorSet::default()
                .src_set(sets[sky])
                .src_binding(3)
                .dst_set(sets[grade])
                .dst_binding(14)
                .descriptor_count(1)],
        );
        (
            im,
            make_pipeline(&shader_dir, &d, layout, "beams", false, indirect),
        )
    });
    let mut beams_ready = false;
    let skin = has_actor.then(|| {
        skin::Skin::load(
            &mut g,
            &content,
            stage,
            p,
            &mut off,
            layout,
            &sets[nm as usize..],
            camera,
            shadow,
            &samplers,
        )
    });
    if !manual {
        println!(
            "Texture staging {:.3} ms, {} bytes. Scene pipeline setup {:.3} ms / {} materials",
            texture_time.as_secs_f64() * 1000.,
            texture_bytes,
            pipe_start.elapsed().as_secs_f64() * 1000.,
            pipes.len()
        );
    }
    let vtx_ptr = p.add(off) as *const f32;
    let verts = g.upload(&mut r, stage, p, &mut off, 64, B::VERTEX_BUFFER);
    let idx_ptr = p.add(off) as *const u32;
    let indices = g.upload(&mut r, stage, p, &mut off, 4, B::INDEX_BUFFER);
    let instances = g.buffer(
        stream::TOTAL as u64 * 64,
        B::STORAGE_BUFFER | B::VERTEX_BUFFER | B::TRANSFER_DST,
        false,
    );
    let mut draws = vec![];
    for _ in 0..r.u() {
        draws.push(Draw {
            slot: 0,
            m: r.u() as usize,
            base: r.u(),
            n: r.u(),
            cast: r.u(),
            v: r.u() as i32,
            first: r.u(),
            count: r.u(),
            lo: r.u(),
            lc: r.u(),
            err: r.f(),
            center: r.v(),
            extent: r.v(),
            end: r.f(),
            bias: r.f(),
            start: r.f(),
        })
    }
    assert_eq!(r.p, r.data.len());
    drop(r);
    let transfer_start = Instant::now();
    g.end(&[], &[], vk::Fence::null());
    d.queue_wait_idle(q).unwrap();
    if !manual {
        println!(
            "Initial upload submit+idle {:.3} ms",
            transfer_start.elapsed().as_secs_f64() * 1000.
        );
    }
    let maxjobs = 48000usize;
    let jobs = g.buffer(maxjobs as u64 * 64, B::STORAGE_BUFFER, true);
    let jobptr = g.map(jobs) as *mut [u32; 16];
    let output = g.buffer(
        (stream::TOTAL + 500000) as u64 * 64,
        B::VERTEX_BUFFER | B::STORAGE_BUFFER,
        false,
    );
    let indirect_buf = g.buffer(
        maxjobs as u64 * 20,
        B::INDIRECT_BUFFER | B::STORAGE_BUFFER,
        false,
    );
    let sb = vk::DescriptorType::STORAGE_BUFFER;
    let cbinds: Vec<_> = (0..5)
        .map(|i| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(i)
                .descriptor_type(if i == 0 { ub } else { sb })
                .descriptor_count(1)
                .stage_flags(Stage::COMPUTE)
        })
        .collect();
    let csl = d
        .create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&cbinds),
            None,
        )
        .unwrap();
    let cl = d
        .create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().set_layouts(&[csl]),
            None,
        )
        .unwrap();
    let cdp = d
        .create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(1)
                .pool_sizes(&[
                    vk::DescriptorPoolSize {
                        ty: ub,
                        descriptor_count: 1,
                    },
                    vk::DescriptorPoolSize {
                        ty: sb,
                        descriptor_count: 4,
                    },
                ]),
            None,
        )
        .unwrap();
    let cs = d
        .allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(cdp)
                .set_layouts(&[csl]),
        )
        .unwrap()[0];
    for (j, b) in [camera, jobs, instances, output, indirect_buf]
        .into_iter()
        .enumerate()
    {
        let info = [vk::DescriptorBufferInfo::default()
            .buffer(b)
            .range(vk::WHOLE_SIZE)];
        d.update_descriptor_sets(
            &[vk::WriteDescriptorSet::default()
                .dst_set(cs)
                .dst_binding(j as u32)
                .descriptor_type(if j == 0 { ub } else { sb })
                .buffer_info(&info)],
            &[],
        );
    }
    let cc = ash::util::read_spv(&mut std::io::Cursor::new(
        include_bytes!("../shaders/compact.c.spv").as_slice(),
    ))
    .unwrap();
    let module = d
        .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&cc), None)
        .unwrap();
    let cp = d
        .create_compute_pipelines(
            vk::PipelineCache::null(),
            &[vk::ComputePipelineCreateInfo::default().layout(cl).stage(
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(Stage::COMPUTE)
                    .module(module)
                    .name(c"main"),
            )],
            None,
        )
        .unwrap()[0];
    d.destroy_shader_module(module, None);
    let mut limits = HashMap::new();
    for b in &draws {
        if limits.contains_key(&b.v) {
            continue;
        }
        let mut min = Vec3::splat(f32::MAX);
        let mut max = -min;
        let morph = trees && names[b.m] == "woodland";
        for j in (b.first..b.first + b.count).chain(
            b.lo..b.lo
                + if morph || trees && names[b.m] == "masses" {
                    b.lc
                } else {
                    0
                },
        ) {
            let idx = *idx_ptr.add(j as usize) as usize + b.v as usize;
            let v = Vec3::from_slice(std::slice::from_raw_parts(vtx_ptr.add(idx * 16), 3));
            min = min.min(v);
            max = max.max(v);
            if morph {
                let a = vtx_ptr.add(idx * 16);
                let endpoint = Vec3::new(*a.add(12), *a.add(13), *a.add(8));
                min = min.min(endpoint);
                max = max.max(endpoint);
            }
        }
        limits.insert(b.v, ((min + max) * 0.5, (max - min).length() * 0.5));
    }
    let mut supports = Vec::new();
    if let Some(ctrl) = playable.as_mut() {
        for (index, b) in draws.iter().enumerate() {
            if !G::is_support(index) {
                continue;
            }
            let mut mesh = Vec::new();
            for j in (b.first..b.first + b.count).step_by(3) {
                mesh.push(std::array::from_fn(|i| {
                    let idx = *idx_ptr.add(j as usize + i) as usize + b.v as usize;
                    Vec3::from_slice(std::slice::from_raw_parts(vtx_ptr.add(idx * 16), 3))
                }));
            }
            ctrl.support(index, &mesh);
            if save_slots.is_some() {
                supports.push((index, mesh));
            }
        }
    }
    let st = g
        .buf
        .remove(g.buf.iter().position(|x| x.b == stage).unwrap());
    d.unmap_memory(st.mem);
    d.destroy_buffer(st.b, None);
    d.free_memory(st.mem, None);
    let library = std::mem::take(&mut draws);
    let cell_detail = G::CELL_DETAIL.map(|spec| {
        let model = library
            .get(spec.model)
            .expect("missing cell detail template");
        (model.v, spec.range)
    });
    // Numeric material rank avoids thousands of string comparisons while streaming.
    let rank: Vec<u8> = names
        .iter()
        .map(|name| match name.as_str() {
            "wood" => 0,
            "finegrass" => 1,
            "lawn" => 2,
            "fargrass" => 3,
            "ground" | "meadow" => 4,
            "canopy" => 5,
            "herbs" => 6,
            "woodland" => 8,
            "horizon" => 9,
            "masses" => 10,
            "water" => 11,
            _ => 7,
        })
        .collect();
    let refresh = |stream: &mut stream::Stream, pos: Vec3, draws: &mut Vec<Draw>| {
        stream.update(
            &d,
            c,
            pos,
            &library,
            draws,
            pages,
            instances,
            staging,
            staging_ptr,
        );
        if stream.changed {
            // Maintain stable front layers first, then distant proxies. Pipeline handles vary between runs.
            draws.sort_unstable_by_key(|x| (rank[x.m], x.m, x.base));
        }
    };
    println!(
        "Archive {:.2} ms {} templates, initialization incl. Vulkan and static uploads {:.2} ms",
        load_ms,
        library.len(),
        starting.elapsed().as_secs_f64() * 1000. - load_ms
    );
    #[cfg(feature="editor")]
    if let Some(host)=studio.as_mut(){host.start(home,ori);println!("#materials {}",names.join("\t"));}
    let mut pos = home;
    let mut ang = ori;
    let mut sky_state = sky::Sky::new(G::ENVIRONMENT);
    sky_state.weather_fx.profiles = G::WEATHER;
    sky_state.weather_fx.altitude = pos.y;
    sky_state.evergreen = G::evergreen(&terrain, pos);
    sky_state.regional_heat=terrain.zone(Vec2::new(pos.x,pos.z),pos.y).heat*G::WARMING;
    sky_state.weather = weather_id;
    sky_state
        .cycle
        .rebuild(seed, G::climate_config(), G::ENVIRONMENT.temperature);
    sky_state.cycle.auto = !(suite || dynamic_weather || param("weather=").is_some());
    sky_state.dof = settings[7] != 0;
    sky_state.aa = !args.iter().any(|s| s == "noaa");
    sky_state.view = args
        .iter()
        .find_map(|s| s.strip_prefix("view=")?.parse::<i32>().ok())
        .unwrap_or(0)
        .clamp(0, 7);
    let mut ui = debug::Debug::new(&args, manual, settings, seed, pos);
    ui.menu.worlds.slots = save_slots;
    ui.menu.worlds.active = current;
    let mut dissolve = ui
        .menu
        .worlds
        .empty()
        .then(|| canvas::Dissolve::new(&mut g, &shader_dir));
    let (mut shot_index, mut shot_time, mut next_shot) = (0usize, 0f32, false);
    let mut dissolve_time = 0.;
    if ui_test {
        ui.menu.page = menu::Page::Home
    }
    if let Some(date) = date {
        sky_state.temperature_bias = param("bias=").unwrap_or(0.).clamp(-40., 40.) as f32;
        sky_state.day = date.floor() + hour;
        sky_state.rate = 0.;
        sky_state.weather = weather_id;
        sky_state.advance(20.);
        sky_state.elapsed = G::ENVIRONMENT.elapsed;
        sky_state.rate = G::ENVIRONMENT.rate;
    }
    // Prepare the actual title view before filling the initial resident pages.
    let mut was_title = manual && ui.menu.title();
    if was_title && ui.menu.worlds.empty() {
        // This preview has no clock or weather state to resume.
        sky_state.day = 104. + 10.5 / 24.;
        sky_state.rate = 0.;
        sky_state.cycle.auto = false;
        sky_state.weather = 0;
        sky_state.sample_frame(0., true, false);
        (pos, ang) = G::title_flight(&terrain, 0, 0.);
    } else if was_title {
        if let Some(ctrl) = playable.as_mut() {
            ctrl.title_view(&mut sky_state, &mut pos, &mut ang, &mut actor_frame);
            if actor_frame.active {
                skin.as_ref().unwrap().upload(&actor_frame);
            }
        }
    }
    let boot = Instant::now();
    loop {
        g.begin();
        refresh(&mut stream, pos, &mut draws);
        g.end(&[], &[], vk::Fence::null());
        d.queue_wait_idle(q).unwrap();
        if stream.waiting == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        if (manual || present) && !platform::pump() {
            return;
        }
    }
    println!(
        "Resident {:?} pending {} dropped {} boot {:?}",
        stream.counts,
        stream.waiting,
        stream.dropped,
        boot.elapsed()
    );
    println!(
        "{} Vulkan {}.{} driver {} {}x{} {tag} device local {} MiB",
        CStr::from_ptr(props.device_name.as_ptr()).to_string_lossy(),
        vk::api_version_major(props.api_version),
        vk::api_version_minor(props.api_version),
        props.driver_version,
        w,
        h,
        g.allocated >> 20
    );
    let query = d
        .create_query_pool(
            &vk::QueryPoolCreateInfo::default()
                .query_type(vk::QueryType::TIMESTAMP)
                .query_count(if detail { 260 } else { 20 }),
            None,
        )
        .unwrap();
    let counters = if stats {
        d.create_query_pool(
            &vk::QueryPoolCreateInfo::default()
                .query_type(vk::QueryType::PIPELINE_STATISTICS)
                .query_count(120)
                .pipeline_statistics(
                    vk::QueryPipelineStatisticFlags::VERTEX_SHADER_INVOCATIONS
                        | vk::QueryPipelineStatisticFlags::FRAGMENT_SHADER_INVOCATIONS,
                ),
            None,
        )
        .unwrap()
    } else {
        vk::QueryPool::null()
    };
    let mut groups = String::from("frame,material,ms,vs,fs\n");
    let mut prev = platform::mouse();
    let mut look = platform::MouseLook::default();
    let fence = d
        .create_fence(&vk::FenceCreateInfo::default(), None)
        .unwrap();
    let weather_pipe = make_pipeline(&shader_dir, &d, layout, "precipitation", false, indirect);
    let aa_pipes =
        ["edges", "weights"].map(|n| make_pipeline(&shader_dir, &d, layout, n, false, indirect));
    let audio = if (manual || scripted && present)
        && !smoke
        && !args
            .iter()
            .any(|a| matches!(a.as_str(), "silent" | "resize_test" | "travel_test"))
    {
        weather_audio::Player::start(&content)
    } else {
        None
    };
    let movie = args.iter().any(|a| a == "movie");
    let start_day = date.unwrap_or(0.);
    let end_day = param("end=").unwrap_or(start_day + crate::climate::YEAR);
    let thaw = movie && args.iter().any(|a| a == "thaw");
    let surface_reel = movie && args.iter().any(|a| a == "surface_reel");
    let reel = surface_reel || movie && args.iter().any(|a| a == "weather_reel");
    let mut soundtrack = if reel || movie && scripted {
        Some((
            weather_audio::Mixer::open(&content).expect("weather bank"),
            std::io::BufWriter::new(fs::File::create(directory.join("weather.pcm")).unwrap()),
        ))
    } else {
        None
    };
    let mut encoder = if movie && !manual {
        let name = if reel {
            "weather"
        } else if thaw {
            "january"
        } else if args.iter().any(|a| a == "story") {
            "transition"
        } else {
            tag
        };
        Some(
            std::process::Command::new("ffmpeg")
                .args([
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-s",
                    &format!("{}x{}", display.0, display.1),
                    "-framerate",
                    "30",
                    "-i",
                    "pipe:0",
                    "-c:v",
                    "libx264",
                    "-threads",
                    "5",
                    "-preset",
                    "veryfast",
                    "-crf",
                    "16",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                ])
                .arg(directory.join(format!("{name}.mp4")))
                .stdin(std::process::Stdio::piped())
                .spawn()
                .expect("ffmpeg"),
        )
    } else {
        None
    };
    let mut air = crate::breeze::Air::new(seed, pos);
    ui.controlled = has_actor;
    ui.lighting = G::LIGHTING;
    if manual && !smoke {
        ui.lighting
            .load(&menu::path().with_file_name("light-v1.cfg"));
    }
    if let Some(id) = param("light=") {
        ui.lighting.preset = id.clamp(0., 2.) as u32;
    }
    let mut previous_light = ui.lighting;
    let effects = param("effects=").unwrap_or(511.).clamp(0., 511.) as u32;
    // Native-only interleaved comparison. No temporal history crosses a switch.
    let alternate = (!manual && !capture && settings[3] == 0)
        .then(|| param("ab="))
        .flatten()
        .map(|m| m.clamp(0., 511.) as u32);
    let sequence = capture && args.iter().any(|a| a == "sequence");
    let mut atmosphere = crate::lighting::Atmosphere::default();
    let mut last = Instant::now();
    let mut csv = String::from(

        "i,wall,gpu,cpu,draws,primitives,video,shadow,opaque,water,post,copy,cull,depth,queue,status,uploads,refused,worker_ms,x,y,z,prepare,acquire,stream_cpu,record,submit,present,fence,queries,worker_total,bytes,active,stale,transfer,compute,jobs,weather,day,interval,shadow0,shadow1,shadow2,shadow3,canopy_z,stand_z,tiles,cycles_pre,cycles_fence,cycles_acquire,start_us,audio_us,voices,mips,smaa,beams,grade,motion,fsr,overlay\n",
    );
    let resize_test = args.iter().any(|a| a == "resize_test");
    csv.reserve(if flight {
        G::FRAMES as usize * 360
    } else {
        150000
    });
    let mut dirty = false;
    let mut previous_view = sky_state.view;
    let mut valid_history = false;
    let mut previous_actor = None;
    let mut last_view = pos;
    let mut pause_started = None;
    let guard = manual || args.iter().any(|a| a == "guard");
    let mut visible_lists: [Vec<(usize, u32, u32, u32)>; 6] = Default::default();
    // A stream refresh rebuilds the draw list. LOD history belongs to pages,
    // keyed by the slot and its current AABB, never by the draw's sort index.
    let mut woodland_lod = vec![(Vec3::NAN, false); stream::COUNT];
    let _thread_priority =
        platform::RenderPriority::enter(!args.iter().any(|a| a == "normal_priority"));
    let origin = Instant::now();
    let trace =
        (!manual && args.iter().any(|s| s == "trace")).then(|| samples::Samples::start(origin));
    let mut returned = 0;
    let mut original_cover = Vec4::ZERO;
    let lifecycle = scripted && present && args.iter().any(|a| a == "lifecycle");
    let seasons = scripted && args.iter().any(|a| a == "annual");
    #[cfg(feature = "editor")]
    let mut lab = (shot && args.iter().any(|a| a == "material_studio"))
        .then(|| material_preview::Lab::new(&mut g, &main_pipes));
    let mut frame = if manual || shot { 0 } else { -48 };
    loop {
        #[cfg(feature = "editor")]
        if let Some(lab) = lab.as_mut() {
            if !lab.next(
                &d,
                layout,
                &names,
                &mut main_pipes,
                &sets,
                &textures,
                &samplers,
                mp,
                wood_depth.is_some(),
                indirect,
            ) {
                break;
            }
        }
        let begin = Instant::now();
        let start_cycles = platform::cycles();
        let elapsed = || begin.elapsed().as_secs_f64() * 1000.;
        let interval = (begin - last).as_secs_f64() * 1000.;
        let dt = (begin - last).as_secs_f32().min(0.06);
        last = begin;
        if present && !platform::pump() {
            break;
        }
        if lifecycle {
            match frame {
                20 => platform::resize(hwnd, 1280, 720),
                40 => {
                    platform::cycle_minimize(hwnd);
                    println!("Minimized and restored");
                    dirty = true;
                }
                65 => platform::resize(hwnd, 2560, 1440),
                90 => platform::resize(hwnd, 1920, 1080),
                _ => {}
            }
        }
        if manual {
            if ui.menu.worlds.modal() {
                let Some(text) = platform::editor_input() else {
                    break;
                };
                ui.menu.worlds.input = text;
            } else if !platform::pump() {
                break;
            }
        }
        if let Some(c) = canvas.as_mut() {
            if world_test {
                ui.world_replay = Some(if resume_test { frame + 300 } else { frame });
            }
            if photo_test {
                ui.photo.replay = Some(frame);
            }
            if ui_test {
                ui.replay = Some(frame)
            }
            if tools_preview {
                ui.tour = Some(frame);
            }
            c.start(display);
            if !manual && !tools_preview && ui.inspecting_ecs() {
                ui.ecs = playable.as_mut().and_then(|actor| actor.ecs_diagnostics());
            }
            ui.status.clone_from(&actor_frame.label);
            ui.route.clone_from(&actor_frame.route);
            ui.anchor = None;
            if actor_frame.active && (ui.visible || actor_frame.prompt.is_some()) {
                let voices = weather_audio::VOICES.load(std::sync::atomic::Ordering::Relaxed);
                let mix = weather_audio::MIX_US.load(std::sync::atomic::Ordering::Relaxed);
                ui.status.push_str(&format!("  ♪ {voices} / {mix} μs"));
                let mut projection = Mat4::perspective_rh(
                    base_fov * settings[10] as f32 / 100.,
                    w as f32 / h as f32,
                    near,
                    far,
                );
                projection.y_axis.y *= -1.;
                let world_to_clip = projection
                    * (Mat4::from_translation(pos)
                        * Mat4::from_euler(EulerRot::YXZ, ang.y, ang.x, 0.))
                    .inverse();
                ui.markers.clear();
                if let Some((point, key, caption)) = actor_frame.prompt {
                    let q = world_to_clip * point.extend(1.);
                    let f = world_to_clip * (actor_frame.feet + Vec3::Y * 0.9).extend(1.);
                    if q.w > 0.1 && q.x.abs() < q.w && q.y.abs() < q.w {
                        let nx = q.x / q.w;
                        ui.anchor = Some((
                            [(1. + nx) * 0.5 * c.width, (1. + q.y / q.w) * 360.],
                            nx - f.x / f.w.max(0.1),
                            key,
                            caption,
                        ));
                    }
                }
                // Reserve canvas space for the monitor and menus even against a wall.
                for (pair, size) in actor_frame
                    .bones
                    .iter()
                    .map(|p| (p, 2.))
                    .chain(actor_frame.guides.iter().map(|p| (p, 3.)))
                    .chain(actor_frame.blocked.iter().map(|p| (p, 3.5)))
                {
                    if ui.markers.len() >= 2800 {
                        break;
                    }
                    let [a, b] = pair.map(|p| world_to_clip * p.extend(1.));
                    if a.w <= 0.1 || b.w <= 0.1 {
                        continue;
                    }
                    let (x, y) = (a.x / a.w, a.y / a.w);
                    let (dx, dy) = (b.x / b.w - x, b.y / b.w - y);
                    let n = ((dx.abs() * c.width).max(dy.abs() * 720.) / 8.)
                        .ceil()
                        .clamp(1., 90.) as usize;
                    for i in 0..=n {
                        let f = i as f32 / n as f32;
                        let (u, v) = (x + dx * f, y + dy * f);
                        if u.abs() < 1. && v.abs() < 1. {
                            ui.markers.push([(u + 1.) * 0.5, (v + 1.) * 0.5, size]);
                        }
                    }
                }
                for (points, size) in [
                    (&actor_frame.contacts, 6.),
                    (&actor_frame.bounds, 2.5),
                    (&actor_frame.targets, 4.),
                ] {
                    for p in points {
                        let q = world_to_clip * p.extend(1.);
                        if q.w > 0.1 && q.x.abs() < q.w && q.y.abs() < q.w {
                            ui.markers
                                .push([(q.x / q.w + 1.) * 0.5, (q.y / q.w + 1.) * 0.5, size]);
                        }
                    }
                }
            }
            ui.heading = actor_frame.heading;
            ui.compass = actor_frame.compass;
            let panel_was_open = ui.panel;
            let game_fov = base_fov * settings[10] as f32 / 100.;
            if ui.update(
                c,
                tag,
                hwnd,
                &mut sky_state,
                &mut pos,
                &mut ang,
                &mut home,
                ori,
                &mut terrain,
                &mut stream,
                dt,
                &mut settings,
                g.allocated,
                (w, h),
                error_fsr,
                game_fov,
            ) {
                break;
            }
            if let Some(request) = ui.menu.worlds.request.take() {
                use world_menu::Request;
                match request {
                    Request::Save(label) => {
                        let result = playable.as_mut().unwrap().save_named(&sky_state, &label);
                        match result {
                            Ok(()) => {
                                ui.menu.worlds.close();
                                ui.menu.worlds.message = format!("Сохранено  ·  {label}");
                                ui.menu.worlds.slots = G::saves();
                                ui.input.reset();
                            }
                            Err(e) => ui.menu.worlds.message = e,
                        }
                    }
                    Request::Home => {
                        playable.as_ref().unwrap().save_game(&sky_state);
                        ui.menu.worlds.slots = G::saves();
                    }
                    Request::Open(slot) => {
                        if let Err(e) = G::select_world(&slot) {
                            ui.menu.worlds.message = e;
                        } else {
                            if let Some(layer) = dissolve.take() {
                                g.free_image(layer.image);
                                layer.release(&d);
                            }
                            let id = slot.seed;
                            stream.reset(id);
                            // Recreate workers even for equal seeds: the pinned preset can differ.
                            stream = stream::Stream::new::<G>(id);
                            terrain = world::World::new(id);
                            (home, ori) = G::start(&terrain, tag);
                            (pos, ang) = (home, ori);
                            sky_state = sky::Sky::new(G::ENVIRONMENT);
                            sky_state.weather_fx.profiles = G::WEATHER;
                            sky_state.cycle.rebuild(
                                id,
                                G::climate_config(),
                                G::ENVIRONMENT.temperature,
                            );
                            sky_state.cycle.auto = true;
                            sky_state.dof = settings[7] != 0;
                            sky_state.aa = settings[6] != 0;
                            air = crate::breeze::Air::new(id, pos);
                            actor_frame = Default::default();
                            previous_actor = None;
                            playable = G::actor(&content, id, &args);
                            let ctrl = playable.as_mut().unwrap();
                            for (index, mesh) in &supports {
                                ctrl.support(*index, mesh);
                            }
                            ctrl.title_view(&mut sky_state, &mut pos, &mut ang, &mut actor_frame);
                            if actor_frame.active {
                                skin.as_ref().unwrap().upload(&actor_frame);
                            }
                            ui.menu.worlds.active = Some(slot);
                            ui.panel = false;
                            ui.detached = None;
                            ui.relocate = false;
                            ui.menu.worlds.close();
                            ui.menu.change(&mut ui.input, menu::Page::Play);
                            ui.fields[0] = id.to_string();
                            ui.transition = true;
                            ui.photo.reset_history = true;
                        }
                    }
                }
            }
            // F5 takes focus before the actor update below. Keep the last gameplay
            // measurement when browsing tabs instead of profiling zero-dt poses.
            if let Some(cmd) = ui.ecs_command.take() {
                if let Some(actor) = playable.as_mut() {
                    actor.debug_command(cmd);
                }
            }
            if ui.inspecting_ecs() || ui.panel && !panel_was_open {
                let mut current = playable.as_mut().and_then(|actor| actor.ecs_diagnostics());
                if panel_was_open && manual {
                    if let (Some(last), Some(now)) = (&mut ui.ecs, &mut current) {
                        now.schedule_us = last.schedule_us;
                        now.systems = std::mem::take(&mut last.systems);
                    }
                }
                ui.ecs = current;
            }
        }
        sky_state.aa = settings[6] != 0;
        sky_state.dof = settings[7] != 0;
        if manual {
            if args.iter().any(|a| a == "travel_test") {
                let roundtrip = args.iter().any(|a| a == "roundtrip");
                if roundtrip {
                    sky_state.rate = 0.;
                    if frame == 2 {
                        original_cover = sky_state.cycle.cover;
                    }
                    if frame >= 2 && !ui.transition {
                        if returned == 2 {
                            assert_eq!(sky_state.cycle.cover, original_cover);
                            println!(
                                "Roundtrip seed {} OK {:?} {:?}",
                                seed, stream.counts, original_cover
                            );
                            break;
                        }
                        pos = if returned == 0 {
                            home + Vec3::new(2400., 100., -2600.)
                        } else {
                            home
                        };
                        stream.reset(seed);
                        ui.transition = true;
                        returned += 1;
                    }
                } else if frame == 2 {
                    let next = G::TEST_SEED;
                    terrain = world::World::new(next);
                    stream.reset(next);
                    pos = G::start(&terrain, tag).0;
                    ui.transition = true;
                }
                if !roundtrip && frame > 2 && !ui.transition {
                    println!(
                        "Travel settled after {} frames. {:?}",
                        frame - 2,
                        stream.counts
                    );
                    break;
                }
                assert!(boot.elapsed().as_secs() < 90, "stream transition timeout");
            }
            if smoke {
                if frame
                    >= if ui_test {
                        180
                    } else if photo_test {
                        132
                    } else if world_test {
                        240
                    } else {
                        8
                    }
                {
                    println!("{frame} frames presented");
                    break;
                }
                if !photo_test && !world_test {
                    ang.y += 0.02;
                    pos.z -= 0.02;
                }
            }
            let now = platform::mouse();
            let delta = look.update(hwnd, has_actor && ui.flying()
                || ui.photo.active() && platform::key(hwnd, 2), now);
            if ui.photo.active() {
                ui.photo.motion(hwnd, dt, &mut pos, &mut ang, delta, &settings);
            } else if ui.flying() {
                if has_actor || platform::key(hwnd, 2) {
                    let [dx, dy] = if has_actor {
                        delta
                    } else {
                        [now[0] - prev[0], now[1] - prev[1]]
                    };
                    let sens = settings[8] as f32 * 0.00003;
                    ang.y -= dx as f32 * sens;
                    ang.x = (ang.x - dy as f32 * sens * if settings[9] == 0 { 1. } else { -1. })
                        .clamp(-1.54, 1.54)
                }
                let key = |a| platform::key(hwnd, a) as i32 as f32;
                let rot = Mat4::from_euler(EulerRot::YXZ, ang.y, ang.x, 0.);
                let dir = rot.transform_vector3(Vec3::new(
                    key(b'D') - key(b'A'),
                    0.,
                    key(b'S') - key(b'W'),
                )) + Vec3::Y * (key(b'E') - key(b'Q'));
                if !has_actor || ui.detached.is_some() {
                    if ui.detached.is_some() {
                        let wheel = platform::wheel();
                        if wheel != 0. {
                            let old = settings[11] as f32;
                            let delta = old * (1.22f32.powf(wheel) - 1.);
                            settings[11] = (old + wheel.signum() * delta.abs().round().max(1.))
                                .clamp(1., 120.) as u32;
                        }
                    }
                    pos += dir.normalize_or_zero()
                        * dt
                        * settings[11] as f32
                        * if platform::key(hwnd, 16) {
                            5.2
                        } else if platform::key(hwnd, 17) {
                            0.2
                        } else {
                            1.
                        };
                }
            }
            prev = now;
        } else {
            if tools_preview {
                if ui.detached.is_some() {
                    pos += Vec3::new(0.07, 0.12, 0.07);
                    ang.x -= 0.011;
                }
            } else if suite {
                let t = frame.max(0) % 240;
                let index = (frame.max(0) / 240).min(4) as usize;
                let phase = std::f32::consts::TAU * t as f32 / 240.;
                sky_state.day = [104., 205., 287., 271., 347.][index] + hour;
                sky_state.weather = if index == 3 { 2 } else { 0 };
                sky_state.rate = 0.;
                if t == 0 || frame == -48 {
                    sky_state.cycle.clear();
                    sky_state.advance(16.);
                    sky_state.elapsed = G::ENVIRONMENT.elapsed;
                }
                if traverse {
                    pos = home + Vec3::new(72. * phase.sin(), 0., 26. * (phase * 2.).sin());
                    pos.y = terrain.sample_at(pos.x, pos.z).x.max(0.) + 9.;
                    ang = Vec3::new(-0.19, ori.y + phase, 0.)
                } else {
                    ang.y = ori.y + 0.28 * phase.sin()
                }
            } else if fixed && !scripted {
                pos = home;
                ang = ori;
            } else if flight {
                (pos, ang) = G::flight(frame, &terrain, home)
            } else if approach {
                pos = home
                    - Mat4::from_euler(EulerRot::YXZ, ori.y, ori.x, 0.)
                        .z_axis
                        .truncate()
                        * (frame.max(0) as f32 * 0.075);
            } else {
                ang.y = ori.y + 0.28 * (std::f32::consts::TAU * frame as f32 / 180.).sin()
            }
        }
        if manual {
            if resize_test {
                match frame {
                    2 => platform::resize(hwnd, 1280, 720),
                    4 => platform::resize(hwnd, 2560, 1440),
                    6 => platform::resize(hwnd, 1920, 1080),
                    8 => dirty = true,
                    10 => break,
                    _ => {}
                }
            }
            if !has_actor && ui.flying() && settings[0] == 0 && platform::key(hwnd, 0x76) {
                settings[1] = 1;
                platform::resize(hwnd, 1920, 1080)
            }
            if ui.flying()
                && settings[0] == 0
                && platform::key(hwnd, 0x77)
                && platform::key(hwnd, 16)
            {
                settings[1] = 2;
                platform::resize(hwnd, 2560, 1440)
            }
        }
        if hwnd != 0 {
            let size = platform::extent(hwnd);
            if size.0 < 8 || size.1 < 8 {
                std::thread::sleep(std::time::Duration::from_millis(32));
                continue;
            }
            if dirty || size != display || settings[2..5] != active[2..5] {
                chain = recreate(chain, &mut signals, &mut back, settings[2] != 0);
                dirty = false;
                let extent = back[0].extent;
                if (extent.width, extent.height) != display || settings[3..5] != active[3..5] {
                    display = (extent.width, extent.height);
                    if let Some(f) = upscaler.take() {
                        f.release(&mut g)
                    }
                    upscaler = configure(&mut g, &mut settings, display, &mut error_fsr);
                    (w, h) = upscaler.as_ref().map_or(display, fsr::Fsr::size);
                    for old in [color, mips, target, depth, zd, edge, weights] {
                        g.free_image(old);
                    }
                    [color, mips, target, depth, zd, edge, weights] = targets(&mut g, w, h);
                    for &(set, j, code, id) in &bindings {
                        let im = match id {
                            65534 => mips,
                            65533 => zd,
                            65532 => edge,
                            65531 => weights,
                            65530 => depth,
                            _ => unreachable!(),
                        };
                        let ii = [vk::DescriptorImageInfo::default()
                            .sampler(samplers[code])
                            .image_view(im.view)
                            .image_layout(L::SHADER_READ_ONLY_OPTIMAL)];
                        d.update_descriptor_sets(
                            &[vk::WriteDescriptorSet::default()
                                .dst_set(set)
                                .dst_binding(j)
                                .descriptor_type(combined)
                                .image_info(&ii)],
                            &[],
                        );
                    }

                    valid_history = false;
                }
                active = settings;
                println!("Restored swapchain {w}x{h} bytes {}", g.allocated);
            }
        }
        let in_title = manual && ui.menu.title();
        let touring = in_title && ui.menu.worlds.empty();
        let mut capture_background = false;
        if touring {
            if next_shot {
                shot_index += 1;
                dissolve_time = 0.;
                shot_time = 0.;
                next_shot = false;
                ui.transition = true;
                ui.photo.reset_history = true;
            }
            if !ui.transition {
                shot_time += if world_test { 0.96 } else { dt };
                capture_background = shot_time >= 12.;
            }
            (pos, ang) = G::title_flight(&terrain, shot_index, shot_time);
        }
        let entering_title = in_title && !was_title;
        was_title = in_title;
        let had_actor = previous_actor.is_some();
        if let Some(ctrl) = playable.as_mut() {
            // The last frame's fence has signalled. Save the actual interpolated
            // pose before the gameplay controller overwrites it.
            if let Some(matrix) = previous_actor.take() {
                if upscaler.is_some() {
                    skin.as_ref().unwrap().save_previous(&actor_frame, matrix);
                }
            }
            let keys =
                std::array::from_fn(|i| manual && ui.flying() && platform::key(hwnd, i as u8));
            if std::mem::take(&mut ui.relocate) {
                ctrl.relocate(ang);
            }
            let focus =
                ui.detached.is_none() && (ui.flying() || scripted && !manual && !tools_preview);
            let active = focus || ui.menu.paused() || ui.panel || ui.transition;
            if in_title || ui.detached.is_some() || ui.photo.active() {
                // Hold the pose without gameplay input, saves or warps.
                if entering_title && !touring {
                    ctrl.title_view(&mut sky_state, &mut pos, &mut ang, &mut actor_frame);
                    if actor_frame.active {
                        skin.as_ref().unwrap().upload(&actor_frame);
                    }
                }
                if in_title && actor_frame.active {
                    ctrl.title_camera(dt, actor_frame.feet, &mut pos, &mut ang);
                }
                for view in &mut actor_frame.views {
                    view.sounds.clear();
                }
                actor_frame.sounds.clear();
                actor_frame.velocity = Vec3::ZERO;
                platform::wheel();
            } else if active {
                ctrl.update(
                    crate::motion::Input {
                        keys,
                        wheel: platform::wheel(),
                        dt: if !focus {
                            0.
                        } else if !manual {
                            if frame < 0 {
                                0.
                            } else {
                                1. / 30.
                            }
                        } else {
                            dt
                        },
                        frame,
                        manual,
                        auto: scripted && !tools_preview,
                        focus,
                        debug: ui.visible,
                        seed: stream.seed,
                    },
                    &mut sky_state,
                    &mut pos,
                    &mut ang,
                    &mut actor_frame,
                );
                if actor_frame.active {
                    skin.as_ref().unwrap().upload(&actor_frame);
                }
            } else {
                actor_frame.active = false;
                actor_frame.views.clear();
            }
            let show_player = actor_frame.active && !ui.photo.hide_player();
            for (i, name) in names.iter().enumerate() {
                if name == "water" {
                    // std140 water block. Each property is followed by a vec4 spacer.
                    let base = mp.add(i * 2048);
                    let speed = if show_player {
                        actor_frame.velocity.length()
                    } else {
                        0.
                    };
                    let v = actor_frame.velocity.normalize_or_zero();
                    let p = actor_frame.feet;
                    ptr::copy_nonoverlapping(
                        actor_frame.ripples.as_ptr(),
                        base.add(608).cast(),
                        16,
                    );
                    *base.add(880).cast::<i32>() =
                        if show_player && actor_frame.ripples.iter().any(|r| r[3] > 0.) {
                            16
                        } else {
                            0
                        };
                    ptr::copy_nonoverlapping([p.x, p.z, speed].as_ptr(), base.add(912).cast(), 3);
                    ptr::copy_nonoverlapping([v.x, v.z].as_ptr(), base.add(944).cast(), 2);
                }
                if matches!(
                    name.as_str(),
                    "ground" | "lawn" | "meadow" | "finegrass" | "fargrass" | "herbs"
                ) {
                    let base = mp.add(i * 2048);
                    let foot = if show_player {
                        actor_frame.feet
                    } else {
                        Vec3::splat(-10000.)
                    };
                    if name == "ground" {
                        let field = &actor_frame.surface;
                        ptr::copy_nonoverlapping(field.center.as_ptr(), base.add(640).cast(), 2);
                        *base.add(656).cast::<f32>() = (show_player
                            && field.visible
                            && field.pixels.len() == FIELD_BYTES)
                            as u8 as f32;
                    }
                    // The herb block places brush[4] where ground materials keep trail_feet.
                    if name == "herbs" {
                        ptr::copy_nonoverlapping(foot.to_array().as_ptr(), base.add(736).cast(), 3);
                        ptr::copy_nonoverlapping(
                            actor_frame.brush.as_ptr(),
                            base.add(768).cast(),
                            5,
                        );
                        ptr::copy_nonoverlapping(
                            actor_frame.stride.as_ptr(),
                            base.add(864).cast(),
                            2,
                        );
                    } else {
                        ptr::copy_nonoverlapping(foot.to_array().as_ptr(), base.add(832).cast(), 3);
                    }
                    let light = actor_frame.light.extend(if show_player {
                        actor_frame.palette[63].x_axis.w
                    } else {
                        0.
                    });
                    ptr::copy_nonoverlapping(light.to_array().as_ptr(), base.add(224).cast(), 4);
                }
            }
        }
        #[cfg(feature="editor")]
        if let Some(host)=studio.as_mut(){
            if !host.frame(hwnd,dt,display,&mut sky_state,&mut pos,&mut ang,home,ori){break}
        }
        let (fov, roll) = ui.photo.lens(w as f32 / h as f32, base_fov * settings[10] as f32 / 100.);
        let inv = Mat4::from_translation(pos) * Mat4::from_euler(EulerRot::YXZ, ang.y, ang.x, roll);
        let view = inv.inverse();
        let photo_cut = std::mem::take(&mut ui.photo.reset_history);
        let mut proj = Mat4::perspective_rh(fov, w as f32 / h as f32, near, far);
        proj.y_axis.y *= -1.;
        if let Some(f) = upscaler.as_mut() {
            if actor_frame.active {
                previous_actor = Some(proj * view);
            }
            f.project(
                &mut proj,
                view,
                pos,
                inv.z_axis.truncate(),
                !valid_history || photo_cut
                    || ui.transition
                    || pause_started.is_some()
                    || actor_frame.active != had_actor
                    || previous_light != ui.lighting
                    || sky_state.view != previous_view,
            );
        }
        previous_light = ui.lighting;
        previous_view = sky_state.view;
        if stream.seed != sky_state.cycle.seed {
            sky_state
                .cycle
                .rebuild(stream.seed, G::climate_config(), G::ENVIRONMENT.temperature);
        }
        if movie {
            let t = frame.max(0) as f64 / total.max(1) as f64;
            // Date sweeps sample history. A held date must retain rain and meltwater.
            if !thaw && !surface_reel && start_day != end_day {
                sky_state.cycle.clear();
            }
            sky_state.day = hour;
            sky_state.rate = 0.;
            sky_state.cycle.offset = start_day + (end_day - start_day) * t - hour;
            if surface_reel {
                // Capture a single patch through one snowfall, thaw and rain event.
                // Keep the solar angle and growth date fixed, retaining both reservoirs.
                sky_state.cycle.auto = false;
                sky_state.cycle.speed = 0.30;
                sky_state.cycle.offset = start_day - hour - sky_state.cycle.speed / 30.;
                sky_state.temperature_bias = -16. + 25. * ((t as f32 - 0.35) / 0.10).clamp(0., 1.);
                sky_state.weather = if (0.025..0.34).contains(&t) {
                    12
                } else if (0.63..0.94).contains(&t) {
                    8
                } else {
                    0
                };
            } else if reel {
                let segment = frame.max(0) / 150;
                sky_state.cycle.auto = false;
                sky_state.weather = [6, 7, 8, 9, 10, 11, 12, 13, 3, 14][segment.min(9) as usize];
                sky_state.cycle.offset = if segment < 4 {
                    104.
                } else if segment < 6 {
                    104. + 197. * ((frame - 600) as f64 / 300.).clamp(0., 1.)
                } else if segment < 8 {
                    301.
                } else {
                    301. + 168. * ((frame - 1200) as f64 / 150.).clamp(0., 1.)
                };
                ang.y = ori.y + (frame.max(0) as f32 * 0.012).sin() * 0.22;
            } else if thaw {
                sky_state.cycle.offset = start_day - hour;
                sky_state.cycle.auto = false;
                sky_state.weather = 0;
                sky_state.temperature_bias = 25. * ((t as f32 - 0.04) / 0.11).clamp(0., 1.);
            } else if args.iter().any(|a| a == "story") {
                sky_state.cycle.auto = false;
                sky_state.weather = if (0.40..0.61).contains(&t) {
                    2
                } else if (0.25..0.64).contains(&t) {
                    1
                } else {
                    0
                };
            }
        }
        if seasons && frame >= 0 {
            sky_state.cycle.speed = crate::climate::YEAR * 30. / total as f64;
        }
        if dynamic_weather {
            sky_state.weather = (frame.max(0) / 400) % 4;
            sky_state.rate = 1. / 180.;
        }
        sky_state.weather_fx.altitude = pos.y;
        sky_state.evergreen = G::evergreen(&terrain, pos);
        sky_state.regional_heat=terrain.zone(Vec2::new(pos.x,pos.z),pos.y).heat*G::WARMING;
        sky_state.weather_fx.forward =
            glam::Vec2::new(-inv.z_axis.x, -inv.z_axis.z).normalize_or_zero();
        let env_dt = if ui.menu.paused() || ui.photo.active() {
            0.
        } else if movie || scripted && !manual {
            1. / 30.
        } else if manual {
            interval as f32 * 0.001
        } else if shot {
            0.
        } else {
            1. / 60.
        };
        let mut env = sky_state.sample_frame(
            env_dt, std::mem::take(&mut ui.photo.settle), ui.photo.active(),
        );
        // Optional hydrology anchor in two reserved weather components.
        if let Some(b)=terrain.basin_near(Vec2::new(pos.x,pos.z),125.) {
            env[9].w=b.lip.x;
            env[10].w=b.lip.z;
        }
        #[cfg(feature = "editor")]
        if let Some(lab) = &lab {
            lab.light(&mut env);
        }
        let walking = actor_frame.active && ui.detached.is_none() && !ui.photo.active();
        let observer = if walking { actor_frame.feet } else { pos };
        let velocity = if walking {
            actor_frame.velocity
        } else {
            Vec3::ZERO
        };
        let weather = &sky_state.weather_fx;
        let mode = if weather.mode == sky::weather::FALL && weather.fall.y > weather.fall.x {
            12
        } else {
            weather.mode
        };
        air.advance(
            &terrain,
            pos,
            observer,
            velocity,
            env_dt.clamp(0., 0.25),
            glam::Vec2::from_array(G::ENVIRONMENT.wind_direction),
            sky_state.wind,
            weather.wind,
            G::BREEZES.map(|p| p[mode]),
        );
        ptr::copy_nonoverlapping(air.data.as_ptr().cast::<f32>(), cam_ptr.add(224), 337 * 4);
        if has_actor {
            if !actor_frame.active {
                actor_frame.sounds.clear();
            }
            actor_frame
                .sounds
                .push(("@day".into(), 0.62 * (1. - env[1].y), 0., 1.));
            actor_frame
                .sounds
                .push(("@night".into(), 0.62 * env[1].y, 0., 1.));
        }
        if let Some(player) = &audio {
            let volume = if platform::active(hwnd) && !ui.menu.paused() {
                settings[19] as f32 * 0.01
            } else {
                0.
            };
            let mut state = weather_audio::State::from_front(&sky_state.weather_fx, volume);
            if platform::active(hwnd) && !ui.menu.paused() {
                state.bus = [
                    settings[20] as f32 * 0.01,
                    settings[21] as f32 * 0.01,
                    settings[22] as f32 * 0.01,
                ];
            }
            player.update(state, &actor_frame.sounds, &actor_frame.views);
        }
        if frame >= 0 {
            if let Some((mixer, writer)) = &mut soundtrack {
                use std::io::Write;
                let mut pcm = [0i16; 1600];
                let mut state = weather_audio::State::from_front(&sky_state.weather_fx, 0.6);
                if scripted {
                    state.bus = [0.85, 0.4, 0.65];
                    mixer.bank.enqueue(&actor_frame.sounds);
                    mixer
                        .bank
                        .actors(&weather_audio::bank::sources(&actor_frame.views));
                }
                mixer.render(state, &mut pcm);
                writer
                    .write_all(std::slice::from_raw_parts(pcm.as_ptr() as *const u8, 3200))
                    .unwrap();
            }
        }
        if thaw && (frame == 0 || frame == total / 2 || frame == total - 1) {
            println!(
                "January day {:.2} ambient {:+.2}C cover {:?}",
                sky_state.season(),
                sky_state.temperature,
                sky_state.cycle.cover
            );
        }
        env[29] = Vec4::new(1. / display.0 as f32, 1. / display.1 as f32, near, far);
        if upscaler.is_some() {
            env[10].y = 0.;
        }
        env[14].x = settings[13] as f32 / 100.;
        env[14].y = upscaler.is_some() as u32 as f32;
        // Positive distances are manual. Negative distances protect the subject
        // in follow mode, including when a wall pushes the camera forward.
        env[14].z = if walking && ui.focus_m == 0 {
            -pos.distance(actor_frame.feet + Vec3::Y).max(0.1)
        } else {
            ui.focus_m as f32
        };
        // Match surface texture footprints to the display, independent of DOF.
        env[14].w = (w as f32 / display.0 as f32).log2().clamp(-1.5, 0.);
        env[15] = Vec4::new(
            settings[14] as f32,
            settings[15] as f32,
            settings[16] as f32,
            sky_state.evergreen,
        );
        env[10].z *= ui.focus_strength as f32 / 100.;
        let subject = if ui.photo.active() && actor_frame.active && !ui.photo.hide_player() {
            let clip = proj * view * (actor_frame.feet + Vec3::Y).extend(1.);
            (clip.x.abs().max(clip.y.abs()) < clip.w).then_some(clip.w.max(0.1))
        } else {
            None
        };
        let tone = ui.photo.grade(&mut env, subject);
        ptr::copy_nonoverlapping(tone.to_array().as_ptr(),
            cam_ptr.add(crate::lighting::PHOTO_OFFSET as usize / 4), 4);
        let sun = env[0].truncate();
        // Cam solar direction follows the 337 vec4 weather records (std140 offset 6288).
        let solar = sky_state.sun;
        ptr::copy_nonoverlapping(solar.extend(0.).to_array().as_ptr(), cam_ptr.add(1572), 4);
        let mask = if frame.rem_euclid(8) >= 4 {
            alternate.unwrap_or(effects)
        } else {
            effects
        };
        let lighting = atmosphere.update(ui.lighting, mask, &env, pos.y, solar);
        ptr::copy_nonoverlapping(
            lighting.as_ptr().cast::<f32>(),
            cam_ptr.add(1576),
            lighting.len() * 4,
        );
        let uv = proj * view * solar.extend(0.);
        let ndc_scale = if lighting[2].w as u32 & 256 != 0 {
            0.5
        } else {
            1.
        };
        env[13] = Vec4::new(
            0.5 + ndc_scale * uv.x / uv.w.max(0.001),
            0.5 + ndc_scale * uv.y / uv.w.max(0.001),
            if uv.w > 0.25 && solar.y > 0. {
                (uv.w - 0.25) * 0.22 * env[1].z
            } else {
                0.
            },
            // Regional blend independent of observer altitude (including fly mode).
            if terrain.geography.preset.revision >= 4 {
                terrain.geography.preset.latitude(pos.z)
            } else { 0. },
        );
        ptr::copy_nonoverlapping(env.as_ptr().cast::<f32>(), cam_ptr.add(104), 120);
        let mut matrices = [
            view,
            proj,
            Mat4::IDENTITY,
            Mat4::IDENTITY,
            Mat4::IDENTITY,
            Mat4::IDENTITY,
        ];
        for (k, size) in [10.74, 26.73, 50.84, 82.].into_iter().enumerate() {
            let target = pos - inv.z_axis.truncate() * size * 0.8;
            let radius = size * 1.11;
            // Snap the light-space XY origin to the shadow texel grid while flying.
            let mut lv = Mat4::look_at_rh(target + sun * 160., target, Vec3::Y);
            let texel = 2. * radius / 2048.;
            lv.w_axis.x = (lv.w_axis.x / texel).round() * texel;
            lv.w_axis.y = (lv.w_axis.y / texel).round() * texel;
            matrices[k + 2] =
                Mat4::orthographic_rh(-radius, radius, -radius, radius, 0.1, 330.) * lv;
        }
        ptr::copy_nonoverlapping(matrices.as_ptr().cast::<f32>(), cam_ptr, 96);
        ptr::copy_nonoverlapping(
            [
                pos.x,
                pos.y,
                pos.z,
                1.,
                1. / w as f32,
                1. / h as f32,
                sky_state.elapsed,
                0.,
            ]
            .as_ptr(),
            cam_ptr.add(96),
            8,
        );
        let prepare = elapsed();
        let pre_cycles = platform::cycles();
        let slot = if manual || present {
            match sw.acquire_next_image(chain, u64::MAX, ready, vk::Fence::null()) {
                Ok((slot, suboptimal)) => {
                    dirty = suboptimal;
                    slot
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    dirty = true;
                    continue;
                }
                Err(err) => panic!("Acquire {err:?}"),
            }
        } else {
            0
        };
        g.begin();
        if let Some(pass)=&mut meshes{pass.prepare(&mut g,&terrain,&stream,pos,proj*view,env_dt,&env,h as f32*proj.y_axis.y.abs()*0.5,shot);}
        let photo_read = ui.photo.request.then(|| {
            g.buffer(display.0 as u64 * display.1 as u64 * 4, B::TRANSFER_DST, true)
        });
        let acquired = elapsed();
        let acq_cycles = platform::cycles();
        if let Some(t) = &dispatch_trace {
            t.reset(&d, c);
        }
        d.cmd_reset_query_pool(c, query, 0, if detail { 260 } else { 20 });
        if stats {
            d.cmd_reset_query_pool(c, counters, 0, 120)
        }
        let mut samples = Vec::new();
        let stamp = |i| d.cmd_write_timestamp(c, P::BOTTOM_OF_PIPE, query, i);
        d.cmd_write_timestamp(c, P::TOP_OF_PIPE, query, 0);
        if guard && last_view.distance(pos) > 64. {
            ui.transition = true;
        }
        last_view = pos;
        if ui.transition && pause_started.is_none() {
            pause_started = Some(Instant::now());
        }
        refresh(&mut stream, pos, &mut draws);
        // Preserve pending data across skipped frames (e.g. swapchain recreation).
        if let Some((image, upload, mapped)) = footprint_field {
            let field = &mut actor_frame.surface;
            if field.dirty && field.pixels.len() == FIELD_BYTES {
                ptr::copy_nonoverlapping(field.pixels.as_ptr(), mapped, FIELD_BYTES);
                g.barrier(
                    image,
                    L::SHADER_READ_ONLY_OPTIMAL,
                    L::TRANSFER_DST_OPTIMAL,
                    0,
                    1,
                );
                d.cmd_copy_buffer_to_image(
                    c,
                    upload,
                    image.im,
                    L::TRANSFER_DST_OPTIMAL,
                    &[vk::BufferImageCopy::default()
                        .image_subresource(
                            vk::ImageSubresourceLayers::default()
                                .aspect_mask(Aspect::COLOR)
                                .layer_count(1),
                        )
                        .image_extent(vk::Extent3D {
                            width: SIDE,
                            height: SIDE,
                            depth: 1,
                        })],
                );
                g.barrier(
                    image,
                    L::TRANSFER_DST_OPTIMAL,
                    L::SHADER_READ_ONLY_OPTIMAL,
                    0,
                    1,
                );
                field.dirty = false;
            }
        }
        stamp(8);
        let streamed = elapsed();
        if stream.waiting == 0 {
            if let Some(t) = pause_started.take() {
                println!("Travel {:.2} ms", t.elapsed().as_secs_f64() * 1000.);
            }
            ui.transition = false
        }

        let bind_world = || {
            d.cmd_bind_vertex_buffers(c, 0, &[verts, if indirect { output } else { instances }], &[0, 0]);
            d.cmd_bind_index_buffer(c, indices, 0, vk::IndexType::UINT32);
        };
        bind_world();
        d.cmd_bind_index_buffer(c, indices, 0, vk::IndexType::UINT32);
        let bind = |m: usize| {
            d.cmd_bind_descriptor_sets(
                c,
                vk::PipelineBindPoint::GRAPHICS,
                layout,
                0,
                &[sets[m]],
                &[],
            )
        };
        let full = |m: usize| {
            d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, main_pipes[m]);
            bind(m);
            d.cmd_draw(c, 3, 1, 0, 0)
        };
        let pass = |k: i32| d.cmd_push_constants(c, layout, Stage::VERTEX, 0, &k.to_le_bytes());
        let highlight = actor_frame.palette[61].x_axis.x > 0.001;
        let draw_skin = |k| {
            if let Some(skin) = &skin {
                if actor_frame.active {
                    skin.draw(&d, c, layout, k, highlight && !ui.photo.active(), ui.photo.hide_player());
                    // Accessory groups replace both bindings, including instance data.
                    // Restore both before any terrain or water draw.
                    d.cmd_bind_vertex_buffers(
                        c,
                        0,
                        &[verts, if indirect { output } else { instances }],
                        &[0, 0],
                    );
                    d.cmd_bind_index_buffer(c, indices, 0, vk::IndexType::UINT32);
                }
            }
        };
        let mut dc = if actor_frame.active {
            if highlight {
                10
            } else {
                9
            }
        } else {
            2
        };
        if actor_frame.active {
            dc += actor_frame.views.len() as i32 * 7;
            dc += skin.as_ref().map_or(0, |s| s.extra_draws() as i32);
        }
        let mut static_calls = 0;
        let mut prim = 2u64;
        for list in &mut visible_lists {
            list.clear();
        }
        let mut index = 0;
        let mut packed = 0u32;
        // Every material batch of a page shares the same world-space enclosure.
        // Never reuse a camera test for a cascade or vice versa.
        let mut pages_seen = [[0i8; stream::COUNT]; 5];
        for j in 0..6 {
            let matrix = if j < 4 { matrices[j + 2] } else { proj * view };
            for (di, b) in draws.iter().enumerate() {
                let name = names[b.m].as_str();
                if (j < 4 && b.cast == 0)
                    || (j >= 4 && b.cast == 3)
                    || (name == "water") != (j == 5)
                {
                    continue;
                }
                let dist = (b.center - pos).length();
                if (b.end > 0. && (b.center - pos).with_y(0.).length() > b.end) || dist < b.start {
                    continue;
                }
                let entry = &mut pages_seen[j.min(4)][b.slot];
                if *entry == 0 {
                    *entry = if visible(matrix, b) { 1 } else { -1 };
                }
                if *entry < 0 {
                    continue;
                }
                let lod = if b.lc == 0 {
                    false
                } else {
                    let nearest = ((pos - b.center).abs() - b.extent).max(Vec3::ZERO).length();
                    let cutoff = b.err * display.1 as f32 * 0.5 * b.bias / (fov * 0.5).tan();
                    // The woodland vertex morph is complete at 95% of the threshold.
                    if name == "woodland" {
                        let entry = &mut woodland_lod[b.slot];
                        let was_far = entry.0 == b.center && entry.1;
                        *entry = (
                            b.center,
                            nearest > cutoff * if was_far { 0.965 } else { 1.035 },
                        );
                        entry.1
                    } else {
                        nearest > cutoff
                    }
                };
                let (count, first) = if lod {
                    (b.lc, b.lo)
                } else {
                    (b.count, b.first)
                };
                if indirect {
                    let (center, radius) = limits[&b.v];
                    let cell = cell_detail.filter(|(vertex, _)| *vertex == b.v);
                    let (end, start, margin): (f32, f32, f32) = match name {
                        "canopy" => (105., 0., 2.),
                        "masses" if G::PROXY_RANGE.is_some() && !args_no_band => {
                            let (min, max) = G::PROXY_RANGE.unwrap();
                            (max, min, if shell { 20.5 } else { -1. })
                        }
                        "masses" if shell => (1e6, 0., 20.5),
                        "woodland" if trees => (866., 77., 3.),
                        "woodland" => (866., 77., 48.),
                        "shadow_tree" => (1e6, 0., 2.),
                        "wood" => (1e6, 0., 3.),
                        "finegrass" | "lawn" | "fargrass" => (ranges[b.m] + radius + 0.3, 0., 2.4),
                        _ => {
                            if let Some((_, (min, max))) = cell {
                                // GPU distance is measured from the corner, not the cell centre.
                                let pad = 8. * std::f32::consts::SQRT_2;
                                (max + pad, (min - pad).max(0.), 3.)
                            } else {
                                (1e6, 0., -1.)
                            }
                        }
                    };
                    assert!(index < maxjobs && packed + b.n <= (stream::TOTAL + 500000) as u32);
                    *jobptr.add(index) = [
                        count,
                        first,
                        b.v as u32,
                        b.n,
                        b.base,
                        // Water and opaque batches use disjoint ranges of the camera slice.
                        packed,
                        j as u32,
                        if trees && name == "woodland" {
                            3
                        } else if trees && name == "masses" {
                            4
                        } else if shell && name == "masses" {
                            2
                        } else if matches!(name, "woodland" | "canopy" | "shadow_tree" | "masses") {
                            1
                        } else {
                            0
                        },
                        center.x.to_bits(),
                        center.y.to_bits(),
                        center.z.to_bits(),
                        if trees && name == "masses" {
                            (radius + center.length()).to_bits()
                        } else if margin < 0. {
                            0
                        } else {
                            radius.to_bits()
                        },
                        end.to_bits(),
                        start.to_bits(),
                        margin.to_bits(),
                        if cell.is_some() || matches!(name, "finegrass" | "lawn" | "fargrass") {
                            1f32.to_bits()
                        } else {
                            0
                        },
                    ];
                }
                packed += b.n;
                visible_lists[j].push((di, index as u32, count, first));
                index += 1;
            }
        }
        if indirect {
            d.cmd_bind_pipeline(c, vk::PipelineBindPoint::COMPUTE, cp);
            d.cmd_bind_descriptor_sets(c, vk::PipelineBindPoint::COMPUTE, cl, 0, &[cs], &[]);
            d.cmd_dispatch(c, index as u32, 1, 1);
            d.cmd_pipeline_barrier(
                c,
                P::COMPUTE_SHADER,
                P::DRAW_INDIRECT | P::VERTEX_INPUT,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(A::SHADER_WRITE)
                    .dst_access_mask(A::INDIRECT_COMMAND_READ | A::VERTEX_ATTRIBUTE_READ)],
                &[],
                &[],
            );
        }
        stamp(6);
        let mut render = |k: i32, water: bool| {
            pass(k);
            let mut prev_m = usize::MAX;
            let mut prev_pipe = vk::Pipeline::null();
            let list = &visible_lists[if k >= 0 {
                k as usize
            } else if water {
                5
            } else {
                4
            }];
            let mut i = 0;
            while i < list.len() {
                let (di, idx, count, first) = list[i];
                let b = &draws[di];
                let pipe = match k {
                    -5 if names[b.m] == "horizon" => horizon_depth.unwrap(),
                    -4 if names[b.m] == "wood" => wood_depth.unwrap(),
                    -3 if names[b.m] == "woodland" => stand_depth.unwrap(),
                    -2 if names[b.m] == "canopy" => coverage,
                    -1 => main_pipes[b.m],
                    0..=3 => shade_pipes[b.m],
                    _ => {
                        i += 1;
                        continue;
                    }
                };
                if prev_pipe != pipe {
                    d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, pipe);
                    prev_pipe = pipe
                }
                if prev_m != b.m {
                    bind(b.m);
                    prev_m = b.m
                }
                let measure = detail && k < 0 && !water;
                let id = samples.len() as u32;
                if measure {
                    assert!(id < 120);
                    stamp(20 + 2 * id);
                    if stats {
                        d.cmd_begin_query(c, counters, id, vk::QueryControlFlags::empty())
                    }
                }
                let mut n = 1;
                if indirect {
                    while i + n < list.len() && draws[list[i + n].0].m == b.m {
                        n += 1;
                    }
                    d.cmd_draw_indexed_indirect(c, indirect_buf, idx as u64 * 20, n as u32, 20);
                } else {
                    d.cmd_draw_indexed(c, count, b.n, first, b.v, b.base)
                }
                if measure {
                    if stats {
                        d.cmd_end_query(c, counters, id)
                    }
                    stamp(21 + 2 * id);
                    samples.push(match k {
                        -5 => "horizon_depth",
                        -4 => "wood_depth",
                        -3 => "stand_depth",
                        -2 => "coverage",
                        _ => names[b.m].as_str(),
                    });
                }
                dc += 1;
                prim += count as u64 * b.n as u64 / 3;
                i += n;
            }
        };
        let attachment = |i: Image, depth: bool, load: bool| {
            vk::RenderingAttachmentInfo::default()
                .image_view(i.view)
                .image_layout(if depth {
                    L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL
                } else {
                    L::COLOR_ATTACHMENT_OPTIMAL
                })
                .load_op(if load {
                    vk::AttachmentLoadOp::LOAD
                } else {
                    vk::AttachmentLoadOp::CLEAR
                })
                .store_op(vk::AttachmentStoreOp::STORE)
                .clear_value(vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.,
                        stencil: 0,
                    },
                })
        };
        let blit = |src: Image, a: u32, dst: Image, b: u32| {
            let corners = |i: Image, m: u32| {
                [
                    vk::Offset3D::default(),
                    vk::Offset3D {
                        x: (i.extent.width >> m) as i32,
                        y: (i.extent.height >> m) as i32,
                        z: 1,
                    },
                ]
            };
            d.cmd_blit_image(
                c,
                src.im,
                L::TRANSFER_SRC_OPTIMAL,
                dst.im,
                L::TRANSFER_DST_OPTIMAL,
                &[vk::ImageBlit::default()
                    .src_subresource(sub(Aspect::COLOR, a, 1))
                    .dst_subresource(sub(Aspect::COLOR, b, 1))
                    .src_offsets(corners(src, a))
                    .dst_offsets(corners(dst, b))],
                vk::Filter::LINEAR,
            )
        };
        if ui.transition && valid_history {
            for i in [9, 10, 11, 12, 1, 7, 13, 2, 3, 14] {
                stamp(i)
            }
            d.cmd_set_viewport(c, 0, &[viewport(0., 0., w as f32, h as f32)]);
            d.cmd_set_scissor(c, 0, &[rect(w, h)]);
        } else {
            g.barrier(
                shadow,
                L::UNDEFINED,
                L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                0,
                1,
            );
            d.cmd_begin_rendering(
                c,
                &vk::RenderingInfo::default()
                    .render_area(rect(4096, 4096))
                    .layer_count(1)
                    .depth_attachment(&attachment(shadow, true, false)),
            );
            if let Some(pass)=&mut locations{pass.prepare(&stream);}
            for k in 0..4 {
                let x = k % 2 * 2048;
                let y = k / 2 * 2048;
                d.cmd_set_viewport(c, 0, &[viewport(x as f32, y as f32, 2048., 2048.)]);
                d.cmd_set_scissor(c, 0, &[rect(2048, 2048).offset(vk::Offset2D { x, y })]);
                render(k, false);
                draw_skin(k);
                if let Some(pass) = &locations {
                    pass.draw(&g, matrices[k as usize + 2], pos, true);
                    bind_world();
                }
                if let Some(pass)=&meshes{static_calls+=pass.draw(&g,matrices[k as usize+2],pos,true);bind_world();}
                stamp(9 + k as u32);
            }
            d.cmd_end_rendering(c);
            g.barrier(
                shadow,
                L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                L::SHADER_READ_ONLY_OPTIMAL,
                0,
                1,
            );
            stamp(1);
            g.barrier(color, L::UNDEFINED, L::COLOR_ATTACHMENT_OPTIMAL, 0, 1);
            g.barrier(
                depth,
                L::UNDEFINED,
                L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                0,
                1,
            );
            d.cmd_set_viewport(c, 0, &[viewport(0., 0., w as f32, h as f32)]);
            d.cmd_set_scissor(c, 0, &[rect(w, h)]);
            let scene = |load| {
                d.cmd_begin_rendering(
                    c,
                    &vk::RenderingInfo::default()
                        .render_area(rect(w, h))
                        .layer_count(1)
                        .color_attachments(&[attachment(color, false, load)])
                        .depth_attachment(&attachment(depth, true, load)),
                )
            };
            scene(false);
            if prepass {
                render(-2, false);
            }
            stamp(7);
            if stand_depth.is_some() {
                render(-3, false);
            }
            stamp(13);
            if hz {
                render(-5, false);
            }
            if wood_depth.is_some() {
                render(-4, false);
            }
            render(-1, false);
            full(sky);
            draw_skin(-1);
            if let Some(pass)=&meshes{static_calls+=pass.draw(&g,proj*view,pos,false);}
            if let Some(pass) = &locations { pass.draw(&g, proj*view, pos, false); }
            #[cfg(feature="editor")]
            if let Some(host)=&mut studio{host.draw(&g,proj*view,w,h);}
            // Kit instances and editor overlays replace both vertex bindings.
            bind_world();
            d.cmd_end_rendering(c);
            stamp(2);
            let copy = |a: Image, b: Image, aspect| {
                d.cmd_copy_image(
                    c,
                    a.im,
                    L::TRANSFER_SRC_OPTIMAL,
                    b.im,
                    L::TRANSFER_DST_OPTIMAL,
                    &[vk::ImageCopy::default()
                        .src_subresource(sub(aspect, 0, 1))
                        .dst_subresource(sub(aspect, 0, 1))
                        .extent(a.extent)],
                )
            };
            if !visible_lists[5].is_empty() {
                g.barrier(
                    depth,
                    L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                    L::TRANSFER_SRC_OPTIMAL,
                    0,
                    1,
                );
                g.barrier(zd, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, 1);
                copy(depth, zd, Aspect::DEPTH);
                g.barrier(
                    zd,
                    L::TRANSFER_DST_OPTIMAL,
                    L::SHADER_READ_ONLY_OPTIMAL,
                    0,
                    1,
                );
                g.barrier(
                    depth,
                    L::TRANSFER_SRC_OPTIMAL,
                    L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                    0,
                    1,
                );
                scene(true);
                render(-1, true);
                d.cmd_end_rendering(c);
            }
            #[cfg(feature = "editor")]
            if let Some(lab) = &lab {
                if lab.isolated() {
                    scene(false);
                    bind(lab.slot);
                    pass(-1);
                    lab.draw(&g, w, h);
                    d.cmd_end_rendering(c);
                    bind_world();
                }
            }
            valid_history = true;
            stamp(3);
            g.barrier(
                color,
                L::COLOR_ATTACHMENT_OPTIMAL,
                L::TRANSFER_SRC_OPTIMAL,
                0,
                1,
            );
            g.barrier(mips, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, 4);
            copy(color, mips, Aspect::COLOR);
            for m in 0..3 {
                g.barrier(mips, L::TRANSFER_DST_OPTIMAL, L::TRANSFER_SRC_OPTIMAL, m, 1);
                blit(mips, m, mips, m + 1)
            }
            g.barrier(
                mips,
                L::TRANSFER_SRC_OPTIMAL,
                L::SHADER_READ_ONLY_OPTIMAL,
                0,
                3,
            );
            g.barrier(
                mips,
                L::TRANSFER_DST_OPTIMAL,
                L::SHADER_READ_ONLY_OPTIMAL,
                3,
                1,
            );
            g.barrier(
                depth,
                L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                L::SHADER_READ_ONLY_OPTIMAL,
                0,
                1,
            );
            stamp(14);
            for (im, pipe) in [edge, weights].into_iter().zip(aa_pipes) {
                g.barrier(im, L::UNDEFINED, L::COLOR_ATTACHMENT_OPTIMAL, 0, 1);
                let att = attachment(im, false, false).clear_value(vk::ClearValue {
                    color: vk::ClearColorValue { float32: [0.; 4] },
                });
                d.cmd_begin_rendering(
                    c,
                    &vk::RenderingInfo::default()
                        .render_area(rect(w, h))
                        .layer_count(1)
                        .color_attachments(&[att]),
                );
                if sky_state.aa && upscaler.is_none() {
                    d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, pipe);
                    bind(grade);
                    d.cmd_draw(c, 3, 1, 0, 0);
                    dc += 1;
                }
                d.cmd_end_rendering(c);
                g.barrier(
                    im,
                    L::COLOR_ATTACHMENT_OPTIMAL,
                    L::SHADER_READ_ONLY_OPTIMAL,
                    0,
                    1,
                );
            }
        }
        stamp(15);
        if let Some((im, pipe)) = beams {
            if lighting[2].w as u32 & 256 != 0 && env[15].x > 0. && env[13].z > 0.001 {
                g.barrier(im, L::UNDEFINED, L::COLOR_ATTACHMENT_OPTIMAL, 0, 1);
                d.cmd_set_viewport(c, 0, &[viewport(0., 0., 480., 270.)]);
                d.cmd_set_scissor(c, 0, &[rect(480, 270)]);
                d.cmd_begin_rendering(
                    c,
                    &vk::RenderingInfo::default()
                        .render_area(rect(480, 270))
                        .layer_count(1)
                        .color_attachments(&[attachment(im, false, false)]),
                );
                d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, pipe);
                bind(grade);
                d.cmd_draw(c, 3, 1, 0, 0);
                dc += 1;
                d.cmd_end_rendering(c);
                g.barrier(
                    im,
                    L::COLOR_ATTACHMENT_OPTIMAL,
                    L::SHADER_READ_ONLY_OPTIMAL,
                    0,
                    1,
                );
                d.cmd_set_viewport(c, 0, &[viewport(0., 0., w as f32, h as f32)]);
                d.cmd_set_scissor(c, 0, &[rect(w, h)]);
            } else if !beams_ready {
                g.barrier(im, L::UNDEFINED, L::SHADER_READ_ONLY_OPTIMAL, 0, 1);
            }
            beams_ready = true;
        }
        stamp(16);
        g.barrier(target, L::UNDEFINED, L::COLOR_ATTACHMENT_OPTIMAL, 0, 1);
        d.cmd_begin_rendering(
            c,
            &vk::RenderingInfo::default()
                .render_area(rect(w, h))
                .layer_count(1)
                .color_attachments(&[attachment(target, false, false)]),
        );
        full(grade);
        // Draw directly into the native grade pass. For temporal scaling, composite
        // after reconstruction so drops never enter the terrain history.
        let impact_distance = air.data[335].w;
        let spray = G::RIVERBED && impact_distance < 104.;
        let gusts = air.data[5..10].iter().any(|a| a.z > 0.001);
        let precipitate = |width: u32, height: u32| {
            d.cmd_set_viewport(c, 0, &[viewport(0., 0., width as f32, height as f32)]);
            d.cmd_set_scissor(c, 0, &[rect(width, height)]);
            d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, weather_pipe);
            bind(grade);
            let mut calls = 0;
            if spray {
                d.cmd_draw(c, 6, 1, 0, 4 << 16);
                calls += 1;
                if impact_distance < 69. {
                    d.cmd_draw(c, 6, 256, 0, 5 << 16);
                    calls += 1;
                }
            }
            if gusts {
                for (i, p) in air.data[5..10].iter().enumerate() {
                    if p.z > 0.001 {
                        d.cmd_draw(c, 6 * 64 * 2, 1, 0, (3 << 16) + i as u32);
                        calls += 1;
                    }
                }
            }
            for (kind, max) in [44000., 23500., 10500.].into_iter().enumerate() {
                let density = env[26][kind].clamp(0., 1.);
                if density > 0.003 {
                    d.cmd_draw(c, 6, (max * density).ceil() as u32, 0, (kind as u32) << 16);
                    calls += 1;
                }
            }
            calls
        };
        let wet_view =
            env[10].x == 0. && (spray || gusts || env[26].truncate().max_element() > 0.003);
        if wet_view && upscaler.is_none() {
            dc += precipitate(w, h);
        }

        d.cmd_end_rendering(c);
        g.barrier(
            target,
            L::COLOR_ATTACHMENT_OPTIMAL,
            L::TRANSFER_SRC_OPTIMAL,
            0,
            1,
        );
        stamp(17);
        let target = if let Some(f) = upscaler.as_mut() {
            match f.run(
                &g,
                target,
                depth,
                dt,
                near,
                far,
                fov,
                settings[5] as f32 * 0.01,
                mips,
                actor_frame.active && had_actor && !ui.transition,
                || stamp(18),
                |motion| {
                    d.cmd_begin_rendering(
                        c,
                        &vk::RenderingInfo::default()
                            .render_area(rect(w, h))
                            .layer_count(1)
                            .color_attachments(&[attachment(motion, false, true)])
                            .depth_attachment(&attachment(depth, true, true)),
                    );
                    skin.as_ref().unwrap().draw(&d, c, layout, -4, false, ui.photo.hide_player());
                    d.cmd_end_rendering(c);
                    dc += 1;
                },
            ) {
                Ok(im) => im,
                Err(rc) => {
                    eprintln!("AMD dispatch {rc}");
                    error_fsr = true;
                    settings[3] = 0;
                    target
                }
            }
        } else {
            stamp(18);
            target
        };
        stamp(19);
        if wet_view && env[14].y > 0. {
            let (width, height) = (target.extent.width, target.extent.height);
            g.barrier(
                target,
                L::TRANSFER_SRC_OPTIMAL,
                L::COLOR_ATTACHMENT_OPTIMAL,
                0,
                1,
            );
            let att = attachment(target, false, false).load_op(vk::AttachmentLoadOp::LOAD);
            d.cmd_begin_rendering(
                c,
                &vk::RenderingInfo::default()
                    .render_area(rect(width, height))
                    .layer_count(1)
                    .color_attachments(&[att]),
            );
            dc += precipitate(width, height);
            d.cmd_end_rendering(c);
            g.barrier(
                target,
                L::COLOR_ATTACHMENT_OPTIMAL,
                L::TRANSFER_SRC_OPTIMAL,
                0,
                1,
            );
        }
        if touring {
            let layer = dissolve.as_ref().unwrap();
            if capture_background {
                g.barrier(layer.image, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, 1);
                blit(target, 0, layer.image, 0);
                g.barrier(
                    layer.image,
                    L::TRANSFER_DST_OPTIMAL,
                    L::SHADER_READ_ONLY_OPTIMAL,
                    0,
                    1,
                );
                next_shot = true;
            } else if shot_index > 0 && shot_time < 1.8 {
                let u = shot_time / 1.8;
                dissolve_time += dt;
                layer.blend(&g, target, 1. - u * u * (3. - 2. * u), dissolve_time);
            }
        }
        if let Some(buffer) = photo_read {
            // Capture the final display image without compositing HUD or guides.
            assert_eq!(display, (target.extent.width, target.extent.height));
            d.cmd_copy_image_to_buffer(
                c, target.im, L::TRANSFER_SRC_OPTIMAL, buffer,
                &[vk::BufferImageCopy::default()
                    .image_subresource(sub(Aspect::COLOR, 0, 1))
                    .image_extent(target.extent)],
            );
        } else if let Some(canvas) = &canvas {
            canvas.draw(&g, target)
        }
        #[cfg(feature="editor")]
        if let Some(host)=&studio{host.canvas.draw(&g,target)}
        stamp(4);
        let take = sequence && frame >= 0
            || world_test
                && matches!(
                    frame,
                    7 | 14 | 23 | 33 | 45 | 59 | 85 | 145 | 170 | 201 | 228
                )
            || photo_test && matches!(frame, 16 | 29 | 55 | 76 | 81 | 102 | 129)
            || ui_test && matches!(frame, 28 | 62 | 80 | 88 | 137 | 166 | 178)
            || capture
                && (matches!(frame, 0 | 1 | 2 | 22 | 23 | 45 | 90 | 135 | 180 | 270 | 359)
                    || (flight && (423..=470).contains(&frame))
                    || (approach && frame % 5 == 0));
        let encode = encoder.is_some() && frame >= 0;
        if shot || take || encode {
            assert!(
                g.buf.iter().find(|x| x.b == read).unwrap().size
                    >= target.extent.width as u64 * target.extent.height as u64 * 4
            );
            d.cmd_copy_image_to_buffer(
                c,
                target.im,
                L::TRANSFER_SRC_OPTIMAL,
                read,
                &[vk::BufferImageCopy::default()
                    .image_subresource(sub(Aspect::COLOR, 0, 1))
                    .image_extent(target.extent)],
            )
        }
        if manual || present {
            let im = back[slot as usize];
            g.barrier(im, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, 1);
            blit(target, 0, im, 0);
            g.barrier(im, L::TRANSFER_DST_OPTIMAL, L::PRESENT_SRC_KHR, 0, 1);
        }
        stamp(5);
        let recorded = elapsed();
        let submitted;
        if manual || present {
            let done = signals[slot as usize];
            g.end(&[ready], &[done], fence);
            submitted = elapsed();
            match sw.queue_present(
                q,
                &vk::PresentInfoKHR::default()
                    .wait_semaphores(&[done])
                    .swapchains(&[chain])
                    .image_indices(&[slot]),
            ) {
                Ok(suboptimal) => dirty |= suboptimal,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => dirty = true,
                Err(err) => panic!("Present {err:?}"),
            }
        } else {
            g.end(&[], &[], fence);
            submitted = elapsed();
        }
        let fence_cycles = platform::cycles();
        dc += static_calls;
        let cpu = begin.elapsed().as_secs_f64() * 1000.;
        {
            d.wait_for_fences(&[fence], true, u64::MAX).unwrap();
            d.reset_fences(&[fence]).unwrap();
        }
        let waited = elapsed();
        let end_cycles = platform::cycles();
        if let Some(b) = photo_read {
            let pixels = std::slice::from_raw_parts(g.map(b), (display.0 * display.1 * 4) as usize).to_vec();
            let i = g.buf.iter().position(|v| v.b == b).unwrap();
            let mem = g.buf.swap_remove(i).mem;
            d.unmap_memory(mem);
            d.destroy_buffer(b, None);
            d.free_memory(mem, None);
            ui.photo.save(pixels, display);
        }
        if encode {
            use std::io::Write;
            let px = g.map(read);
            let pixels = std::slice::from_raw_parts(px, (display.0 * display.1 * 4) as usize);
            encoder
                .as_mut()
                .unwrap()
                .stdin
                .as_mut()
                .unwrap()
                .write_all(pixels)
                .unwrap();
            if !reel
                && !thaw
                && !args.iter().any(|a| a == "story")
                && [25, 34, 104, 202, 280, 301, 350]
                    .contains(&((frame * 365 / total.max(1)) as i32))
            {
                fs::write(directory.join(format!("season-{frame}.rgba")), pixels).unwrap()
            }
            d.unmap_memory(g.buf.iter().find(|x| x.b == read).unwrap().mem);
        }
        if take {
            let px = g.map(read);
            fs::write(
                directory.join(format!("frame-{frame}.rgba")),
                std::slice::from_raw_parts(
                    px,
                    (target.extent.width * target.extent.height * 4) as usize,
                ),
            )
            .unwrap();
            d.unmap_memory(g.buf.iter().find(|x| x.b == read).unwrap().mem);
        }
        #[cfg(feature = "editor")]
        if let Some(lab) = &lab {
            let duration = begin.elapsed().as_secs_f64() * 1000.;
            let mut t = [0u64; 6];
            d.get_query_pool_results(
                query,
                0,
                &mut t,
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )
            .unwrap();
            let gpu = (t[5] - t[0]) as f64 * props.limits.timestamp_period as f64 / 1e6;
            let px = g.map(read);
            lab.finish(
                std::slice::from_raw_parts(px, (display.0 * display.1 * 4) as usize),
                cpu,
                gpu,
                duration,
            );
            d.unmap_memory(g.buf.iter().find(|x| x.b == read).unwrap().mem);
            continue;
        }
        if shot {
            let px = g.map(read);
            let rgba = std::slice::from_raw_parts(
                px,
                (target.extent.width * target.extent.height * 4) as usize,
            );
            fs::write(directory.join(format!("{mode}{}.rgba", display.1)), rgba).unwrap();
            println!("{dc} draw calls");
            break;
        }
        if frame >= 0 && !movie && !args.iter().any(|a| a == "travel_test") {
            let mut t = [0u64; 260];
            d.get_query_pool_results(
                query,
                0,
                &mut t[..20 + samples.len() * 2],
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )
            .unwrap();
            if let Some(tr) = &mut dispatch_trace {
                tr.read(&d, frame, t[18], t[19], props.limits.timestamp_period);
            }
            let ms = |a: usize, b: usize| {
                (t[b] - t[a]) as f64 * props.limits.timestamp_period as f64 / 1e6
            };
            let wall = begin.elapsed().as_secs_f64() * 1000.;
            if detail {
                use std::fmt::Write;
                let mut counts = [[0u64; 2]; 120];
                if stats && !samples.is_empty() {
                    d.get_query_pool_results(
                        counters,
                        0,
                        &mut counts[..samples.len()],
                        vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
                    )
                    .unwrap()
                }
                for (id, name) in samples.iter().enumerate() {
                    writeln!(
                        groups,
                        "{frame},{name},{:.5},{},{}",
                        ms(20 + 2 * id, 21 + 2 * id),
                        counts[id][0],
                        counts[id][1]
                    )
                    .unwrap();
                }
            }
            ui.push(if frame > 0 { interval } else { wall }, cpu, ms(0, 5), dc);
            if !manual {
                let reported = if indirect {
                    String::new()
                } else {
                    prim.to_string()
                };
                csv+=&format!("{frame},{wall:.4},{:.4},{cpu:.4},{dc},{reported},{},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}\n",ms(0,5),g.allocated,ms(6,1),ms(7,2),ms(2,3),ms(3,4),ms(4,5),ms(0,6),ms(1,7));
                csv.pop();
                csv += &format!(
                    ",{},{},{},{},{:.3},{:.2},{:.2},{:.2}\n",
                    stream.waiting,
                    stream.counts.iter().sum::<usize>(),
                    stream.uploads,
                    stream.dropped,
                    stream.generation,
                    pos.x,
                    pos.y,
                    pos.z
                );
                csv.pop();
                use std::fmt::Write;
                write!(csv,",{prepare:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.4},{},{},{},{:.5},{:.5},{index},{},{:.7},{interval:.5}",
                    acquired-prepare,streamed-acquired,recorded-streamed,submitted-recorded,cpu-submitted,waited-cpu,wall-waited,
                    stream.total_ms,stream.bytes,stream.inflight(),stream.stale,ms(0,8),ms(8,6),sky_state.weather,sky_state.day).unwrap();
                write!(
                    csv,
                    ",{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{},{},{},{},{},{},{}",
                    ms(6, 9),
                    ms(9, 10),
                    ms(10, 11),
                    ms(11, 12),
                    ms(1, 7),
                    ms(7, 13),
                    stream.counts[0],
                    pre_cycles.saturating_sub(start_cycles),
                    end_cycles.saturating_sub(fence_cycles),
                    acq_cycles.saturating_sub(pre_cycles),
                    begin.duration_since(origin).as_micros(),
                    weather_audio::MIX_US.load(std::sync::atomic::Ordering::Relaxed),
                    weather_audio::VOICES.load(std::sync::atomic::Ordering::Relaxed)
                )
                .unwrap();
                writeln!(
                    csv,
                    ",{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5}",
                    ms(3, 14),
                    ms(14, 15),
                    ms(15, 16),
                    ms(16, 17),
                    ms(17, 18),
                    ms(18, 19),
                    ms(19, 4)
                )
                .unwrap();
            }
        }
        // Keep dispatching uploads during travel without saturating Present with
        // thousands of identical loading frames. Report this time explicitly.
        if manual && settings[12] > 0 {
            let cap =
                std::time::Duration::from_secs_f64(1. / menu::CAPS[settings[12] as usize] as f64);
            if let Some(t) = cap.checked_sub(begin.elapsed()) {
                std::thread::sleep(t)
            }
        }
        if manual && ui.transition {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        if !world_test || !ui.transition {
            frame += 1;
        }
        if !manual && frame >= total {
            if budget {
                let mut usage = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
                let mut memory =
                    vk::PhysicalDeviceMemoryProperties2::default().push_next(&mut usage);
                instance.get_physical_device_memory_properties2(dev, &mut memory);
                let heaps = memory.memory_properties;
                let local: u64 = (0..heaps.memory_heap_count as usize)
                    .filter(|&i| {
                        heaps.memory_heaps[i]
                            .flags
                            .contains(vk::MemoryHeapFlags::DEVICE_LOCAL)
                    })
                    .map(|i| usage.heap_usage[i])
                    .sum();
                println!("Local heap usage {local} bytes");
            }
            if movie {
                break;
            }
            if detail {
                fs::write(directory.join("materials.csv"), &groups).unwrap();
            }
            let mode = if suite {
                if traverse {
                    "cross"
                } else {
                    "suite"
                }
            } else if flight {
                "flight"
            } else {
                "native"
            };
            if let Some(tr) = &dispatch_trace {
                fs::write(directory.join("dispatch.csv"), &tr.csv).unwrap();
            }
            fs::write(directory.join(format!("{mode}{h}.csv")), csv).unwrap();
            break;
        }
    }
    ui.photo.restore(&mut sky_state, &mut pos, &mut ang);
    ui.photo.complete();
    if let Some(ctrl) = playable.as_ref().filter(|_| !ui.menu.worlds.empty()) {
        ctrl.save_game(&sky_state);
    }
    if let Some(mut enc) = encoder {
        drop(enc.stdin.take());
        assert!(enc.wait().unwrap().success())
    }
    #[cfg(feature="editor")]
    if let Some(host)=studio{host.release(&d);}
    #[cfg(feature="editor")]
    if let Some(lab) = lab {
        lab.release(&d);
    }
    if let Some(pass) = meshes {
        pass.release(&d);
    }
    if let Some(pass) = locations {
        pass.release(&d);
    }
    if let Some(layer) = dissolve {
        layer.release(&d);
    }
    if let Some(c) = canvas {
        d.device_wait_idle().unwrap();
        c.release(&d)
    }
    if let Some(t) = trace {
        t.finish(&directory)
    }
    d.device_wait_idle().unwrap();
    if let Some(f) = upscaler.take() {
        f.release(&mut g)
    }
    if manual || present {
        sw.destroy_swapchain(chain, None);
        surface_api.destroy_surface(surface, None)
    }
    for pipe in custom_pipes {
        d.destroy_pipeline(pipe, None);
    }
    for (_, (a, b)) in pipes {
        d.destroy_pipeline(a, None);
        d.destroy_pipeline(b, None)
    }
    if let Some((_, pipe)) = beams {
        d.destroy_pipeline(pipe, None);
    }
    for pipe in aa_pipes {
        d.destroy_pipeline(pipe, None);
    }
    d.destroy_fence(fence, None);
    if let Some(pipe) = horizon_depth {
        d.destroy_pipeline(pipe, None);
    }
    if let Some(pipe) = wood_depth {
        d.destroy_pipeline(pipe, None);
    }
    if let Some(pipe) = stand_depth {
        d.destroy_pipeline(pipe, None)
    }
    if let Some(skin) = skin {
        skin.destroy(&d);
    }
    d.destroy_pipeline(weather_pipe, None);
    d.destroy_pipeline(coverage, None);
    d.destroy_pipeline(cp, None);

    d.destroy_descriptor_pool(cdp, None);
    d.destroy_pipeline_layout(cl, None);
    d.destroy_descriptor_set_layout(csl, None);
    d.destroy_descriptor_pool(dp, None);
    d.destroy_pipeline_layout(layout, None);
    d.destroy_descriptor_set_layout(sl, None);
    for s in samplers {
        d.destroy_sampler(s, None)
    }
    for (i, m) in g.images {
        d.destroy_image_view(i.view, None);
        d.destroy_image(i.im, None);
        d.free_memory(m, None)
    }
    for b in g.buf {
        d.destroy_buffer(b.b, None);
        d.free_memory(b.mem, None)
    }
    d.destroy_semaphore(ready, None);
    for done in signals {
        d.destroy_semaphore(done, None);
    }
    if stats {
        d.destroy_query_pool(counters, None);
    }
    if let Some(tr) = dispatch_trace {
        tr.release(&d);
    }
    d.destroy_query_pool(query, None);
    d.destroy_command_pool(pool, None);
    d.destroy_device(None);
    instance.destroy_instance(None);
}
