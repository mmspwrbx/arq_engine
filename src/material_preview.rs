//! Editor-only offscreen session. Commands are handled after the previous submission fence.
//! Input files are compiled by the trusted editor in this session's private work directory.
use super::*;
use std::io::{self, Write};

pub(super) struct Lab {
    base: Vec<vk::Pipeline>,
    active: vk::Pipeline,
    pub slot: usize,
    version: u64,
    count: u32,
    vb: vk::Buffer,
    instance: vk::Buffer,
    data: *mut u8,
    transform: *mut f32,
    background: f32,
    direct: f32,
    fog: f32,
}
const MAX: usize = 300_000;

fn stage(file: &str) -> Result<Vec<u32>, String> {
    let mut f = fs::File::open(file).map_err(|e| e.to_string())?;
    if f.metadata().map_err(|e| e.to_string())?.len() > 8_388_608 {
        return Err("Stage too large".into());
    }
    ash::util::read_spv(&mut f).map_err(|e| e.to_string())
}
impl Lab {
    pub unsafe fn new(g: &mut Gpu, pipes: &[vk::Pipeline]) -> Self {
        let vb = g.buffer((MAX * 64) as u64, B::VERTEX_BUFFER, true);
        let instance = g.buffer(64, B::VERTEX_BUFFER, true);
        Self {
            base: pipes.to_vec(),
            active: vk::Pipeline::null(),
            slot: 0,
            version: 0,
            count: 0,
            vb,
            instance,
            data: g.map(vb),
            transform: g.map(instance).cast(),
            background: 0.,
            direct: 1.,
            fog: 0.,
        }
    }
    pub unsafe fn next(
        &mut self,
        d: &Device,
        layout: vk::PipelineLayout,
        names: &[String],
        pipes: &mut [vk::Pipeline],
        sets: &[vk::DescriptorSet],
        textures: &[Image],
        samplers: &[vk::Sampler],
        materials: *mut u8,
        wood_depth: bool,
        indirect: bool,
    ) -> bool {
        loop {
            let mut line = String::new();
            if io::stdin().read_line(&mut line).unwrap_or(0) == 0 || line.trim() == "quit" {
                return false;
            }
            let mut apply = || -> Result<(), String> {
                let mut words = line.split_whitespace();
                let ver = words
                    .next()
                    .and_then(|v| v.parse::<u64>().ok())
                    .filter(|v| *v != 0)
                    .ok_or("Missing revision")?;
                let i = words
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|i| *i < names.len())
                    .ok_or("Invalid slot")?;
                if words.next() != Some(names[i].as_str()) {
                    return Err("Material profile does not match the active shader".into());
                }
                if self.version != 0 && i != self.slot {
                    return Err("Change material by starting a new session".into());
                }
                let mut value = |lo: f32, hi: f32| {
                    words
                        .next()
                        .and_then(|v| v.parse::<f32>().ok())
                        .filter(|v| (lo..=hi).contains(v))
                        .ok_or("Invalid view setting")
                };
                let yaw = value(-100000., 100000.)?;
                let pitch = value(-1.6, 1.6)?;
                let bg = value(0., 1.)?;
                let sun = value(0., 2.)?;
                let haze = value(0., 1.)?;
                // Optional for older editor clients. Validate before mutating live state.
                let params = if line.split_whitespace().count() == 8 {
                    None
                } else {
                    Some([value(0., 1.)?, value(0., 1.)?, value(0., 1.)?, value(0., 2.)?])
                };
                if ver != self.version {
                    let path = format!("v{ver}");
                    let mesh = fs::read(format!("{path}/mesh.bin")).map_err(|e| e.to_string())?;
                    if mesh.len() > MAX * 64 || mesh.len() % 192 != 0 {
                        return Err("Invalid swatch geometry".into());
                    }
                    let code = [
                        stage(&format!("{path}/surface.v.spv"))?,
                        stage(&format!("{path}/surface.f.spv"))?,
                    ];
                    let mut maps = vec![];
                    for row in fs::read_to_string(format!("{path}/maps.txt"))
                        .map_err(|e| e.to_string())?
                        .lines()
                    {
                        let fields: Vec<_> = row
                            .split_whitespace()
                            .map(str::parse::<usize>)
                            .collect::<Result<_, _>>()
                            .map_err(|_| "Invalid sampler")?;
                        let [binding, id, sampler] = fields[..] else {
                            return Err("Invalid map".into());
                        };
                        if !(3..=14).contains(&binding)
                            || id >= textures.len()
                            || textures[id].layers != 1
                            || sampler >= 8
                        {
                            return Err("Invalid texture binding".into());
                        }
                        maps.push((binding, id, sampler))
                    }
                    let name = if !mesh.is_empty() {
                        "swatch"
                    } else if names[i] == "wood" && wood_depth {
                        "wood_equal"
                    } else {
                        &names[i]
                    };
                    let candidate = build_pipeline(
                        std::path::Path::new(""),
                        d,
                        layout,
                        name,
                        false,
                        indirect,
                        Some(&code),
                    )
                    .map_err(|e| format!("Vulkan {e:?}"))?;
                    // No mutation until the complete pair and all descriptors are available.
                    for (j, id, sampler) in maps {
                        let info = [vk::DescriptorImageInfo::default()
                            .sampler(samplers[sampler])
                            .image_view(textures[id].view)
                            .image_layout(L::SHADER_READ_ONLY_OPTIMAL)];
                        d.update_descriptor_sets(
                            &[vk::WriteDescriptorSet::default()
                                .dst_set(sets[i])
                                .dst_binding(j as u32)
                                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                                .image_info(&info)],
                            &[],
                        );
                    }
                    ptr::copy_nonoverlapping(mesh.as_ptr(), self.data, mesh.len());
                    self.count = (mesh.len() / 64) as u32;
                    pipes[i] = if self.count == 0 {
                        candidate
                    } else {
                        self.base[i]
                    };
                    d.destroy_pipeline(self.active, None);
                    self.active = candidate;
                    self.slot = i;
                    self.version = ver;
                }
                if let Some(params) = params {
                    ptr::copy_nonoverlapping(params.as_ptr(), materials.add(i * 2048 + 16).cast(), 4);
                }
                let rot = Mat4::from_rotation_x(pitch) * Mat4::from_rotation_y(yaw);
                ptr::copy_nonoverlapping(rot.to_cols_array().as_ptr(), self.transform, 16);
                self.background = bg;
                self.direct = sun;
                self.fog = haze;
                Ok(())
            };
            match apply() {
                Ok(()) => return true,
                Err(e) => {
                    println!("#failed {e}");
                    let _ = io::stdout().flush();
                }
            }
        }
    }
    pub fn light(&self, env: &mut [Vec4; 30]) {
        env[1].z = (env[1].z * self.direct).clamp(0., 1.);
        env[3].y = (env[3].y + self.fog).min(1.);
    }
    pub fn isolated(&self) -> bool {
        self.count != 0
    }
    pub unsafe fn draw(&self, g: &Gpu, w: u32, h: u32) {
        let (d, c) = (&g.d, g.c);
        let x = self.background;
        d.cmd_clear_attachments(
            c,
            &[vk::ClearAttachment::default()
                .aspect_mask(Aspect::COLOR)
                .color_attachment(0)
                .clear_value(vk::ClearValue {
                    color: vk::ClearColorValue {
                        float32: [x, x * 1.05, x * 1.14, 1.],
                    },
                })],
            &[vk::ClearRect::default().rect(rect(w, h)).layer_count(1)],
        );
        d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, self.active);
        d.cmd_bind_vertex_buffers(c, 0, &[self.vb, self.instance], &[0, 0]);
        d.cmd_draw(c, self.count, 1, 0, 0);
    }
    pub fn finish(&self, pixels: &[u8], cpu: f64, gpu: f64, ms: f64) {
        match fs::write("frame.rgba", pixels) {
            Ok(()) => println!("#frame {} {cpu:.4} {gpu:.4} {ms:.4} params1", self.version),
            Err(e) => println!("#failed {e}"),
        }
        let _ = io::stdout().flush();
    }
    pub unsafe fn release(self, d: &Device) {
        d.destroy_pipeline(self.active, None)
    }
}
