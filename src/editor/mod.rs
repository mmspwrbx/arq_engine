//! Feature-only project profile. Reuses run's Vulkan context, swapchain, command
//! recorder, vertex layout, asset uploader, graphics pipelines and Canvas.
use super::*;
use std::path::Path;
mod assets;
pub(super) mod bridge;
pub(super) mod runtime;
mod scene;
mod ui;
mod view;

struct Highlands;
impl Biome for Highlands {
    const NOISE: [f32; 4] = [0.017, 0.004, 0.068, 0.08];
    fn new(_: i32) -> Self {
        Self
    }
    fn climate(_: &world::World<Self>, _: f32, _: f32) -> Vec3 {
        Vec3::new(0., 0.6, 0.2)
    }
}
impl Project for Highlands {
    const EDITOR: bool = true;
    const TITLE: &'static str = "ARQ Editor";
    const ENVIRONMENT: sky::Environment = sky::Environment {
        day: 104.,
        elapsed: 0.,
        rate: 1.,
        wind: 0.,
        latitude: 45.,
        weather: [(0., 0.); 4],
        wind_direction: [1., 0.],
        temperature: [0.; 3],
        lunar_epoch: 0.,
    };
    const SITES: usize = 1;
    const TEST_SEED: i32 = 1070;
    const FRAMES: i32 = 1;
    fn start(_: &world::World<Self>, _: &str) -> (Vec3, Vec3) {
        (Vec3::new(6., 4.8, 12.), Vec3::new(-0.26, -0.46, 0.))
    }
    fn visit(w: &world::World<Self>, _: usize) -> (Vec3, Vec3) {
        Self::start(w, "")
    }
    fn flight(_: i32, w: &world::World<Self>, _: Vec3) -> (Vec3, Vec3) {
        Self::start(w, "")
    }
}
pub(crate) use runtime::PROFILE;
/// Called by a trusted project's optional preview-target main. Only an
/// explicit project adapter may supply a matching Vulkan package.
pub unsafe fn preview<G: Project>() {
    let values = std::env::var("ARQ_STUDIO_WORLD").unwrap();
    let s = scene::Scene::parse(&(values + "\n"), false).unwrap();
    let [_, density, far, biome, hour, day, weather] = s.profile.0;
    PROFILE.set([s.relief as i32, density, far, biome]).unwrap();
    let content = std::path::PathBuf::from(std::env::var_os("ARQ_STUDIO_ASSETS").unwrap());
    let tag = match std::env::args().nth(1).as_deref() {
        Some("lake") => "lake",
        Some("ridge") => "ridge",
        _ => "forest",
    };
    let mut args = vec![
        "play".into(),
        "flightcam".into(),
        "silent".into(),
        "normal_priority".into(),
        format!("day={day}"),
        format!("hour={}", hour as f32 / 10.),
        format!("weather={weather}"),
    ];
    if let Ok(p) = std::env::var("ARQ_LOCATION_POSE") {
        args.push(format!("pose={p}"));
    }
    run::<G>(Launch {
        content,
        output: std::env::current_dir().unwrap(),
        args,
        tag,
        seed: std::env::var("ARQ_LOCATION_SEED")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(s.seed),
    })
}
pub fn launch() {
    if std::env::args().any(|a| a == "--document") {
        bridge::service();
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let root = exe.parent().unwrap();
    let content = root.join("content");
    let args: Vec<_> = std::env::args().skip(1).chain(["play".into()]).collect();
    if args.iter().any(|a| a == "--build-assets") {
        fs::create_dir_all(&content).unwrap();
        fs::write(content.join("assets.vk"), assets::bake()).unwrap();
        return;
    }
    let mut args = args;
    args.retain(|a| matches!(a.as_str(), "play" | "--demo" | "--reopen"));
    let capture = args.iter().any(|a| a == "--demo" || a == "--reopen");
    if capture {
        args.push("smoke".into())
    }
    // The Studio child works in its editor data directory, never in the installed kit.
    let output = if bridge::parent().is_some() {
        std::env::current_dir().unwrap().join("scenes")
    } else {
        root.join(if capture { "capture" } else { "scenes" })
    };
    fs::create_dir_all(&output).unwrap();
    unsafe {
        run::<Highlands>(Launch {
            content,
            output,
            args,
            tag: "editor",
            seed: Highlands::TEST_SEED,
        })
    }
}
pub(super) unsafe fn session(
    g: &mut Gpu,
    r: &mut Reader,
    dir: &Path,
    out: &Path,
    args: &[String],
    hwnd: isize,
    sw: &khr::swapchain::Device,
    chain: &mut vk::SwapchainKHR,
    back: &mut Vec<Image>,
    signals: &mut Vec<vk::Semaphore>,
    ready: vk::Semaphore,
    recreate: impl Fn(
        vk::SwapchainKHR,
        &mut Vec<vk::Semaphore>,
        &mut Vec<Image>,
        bool,
    ) -> vk::SwapchainKHR,
) {
    let demo = args.iter().any(|a| a == "--demo");
    let reopen = args.iter().any(|a| a == "--reopen");
    let capture = demo || reopen;
    let d = g.d.clone();
    let stage = g.buffer(2048 * 2048 * 4, B::TRANSFER_SRC | B::TRANSFER_DST, true);
    let p = g.map(stage);
    let mut canvas = canvas::Canvas::new(g, dir, stage, p);
    let models = assets::catalogue(r);
    g.begin();
    let mut offset = 0;
    let vb = g.upload(r, stage, p, &mut offset, 64, B::VERTEX_BUFFER);
    let ib = g.upload(r, stage, p, &mut offset, 4, B::INDEX_BUFFER);
    g.end(&[], &[], vk::Fence::null());
    d.queue_wait_idle(g.q).unwrap();
    let inst = g.buffer(64 * (scene::LIMIT * 2 + 32) as u64, B::VERTEX_BUFFER, true);
    let matrices = g.map(inst).cast::<[f32; 16]>();
    let terrain = g.buffer(64 * 240000, B::VERTEX_BUFFER, true);
    let ground = g.map(terrain).cast::<assets::Vertex>();
    let mut settings = None;
    let mut landscape = assets::Mesh::default();
    let flags = Stage::VERTEX | Stage::FRAGMENT;
    let layout = d
        .create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&[
                vk::PushConstantRange::default().stage_flags(flags).size(80),
            ]),
            None,
        )
        .unwrap();
    let pipeline = make_pipeline(&dir.join("spv"), &d, layout, "preview", false, false);
    let mut app = ui::App::new(out, demo, reopen);
    let mut embedded = bridge::parent().map(|p| (p, bridge::Studio::new()));
    let mut last = Instant::now();
    let mut targets: Option<[Image; 3]> = None;
    let mut frame = 0;
    let mut resized = !capture; // FIFO for interactive editing.
    loop {
        let text = match platform::editor_input() {
            Some(t) => t,
            None if embedded.is_some() || capture || app.discard_on_close(hwnd) => break,
            None => continue,
        };
        if let Some((parent, studio)) = &mut embedded {
            if !bridge::fit(hwnd, *parent) || !studio.read() {
                break;
            }
        }
        let size = platform::extent(hwnd);
        if size.0 == 0 || size.1 == 0 {
            std::thread::sleep(std::time::Duration::from_millis(40));
            continue;
        }
        if resized || size != (back[0].extent.width, back[0].extent.height) {
            *chain = recreate(*chain, signals, back, true);
            resized = false;
        }
        let slot = match sw.acquire_next_image(*chain, u64::MAX, ready, vk::Fence::null()) {
            Ok((i, _)) => i as usize,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                resized = true;
                continue;
            }
            Err(e) => panic!("{e:?}"),
        };
        let dest = back[slot];
        let (w, h) = if capture {
            (1600, 900)
        } else {
            (dest.extent.width, dest.extent.height)
        };
        if targets.is_none_or(|t| t[0].extent.width != w || t[0].extent.height != h) {
            if let Some(t) = targets.take() {
                for image in t {
                    g.free_image(image)
                }
            }
            let usage = I::COLOR_ATTACHMENT | I::TRANSFER_SRC;
            targets = Some([
                g.image(w, h, F::R8G8B8A8_SRGB, usage, 1, 1),
                g.image(w, h, F::D32_SFLOAT, I::DEPTH_STENCIL_ATTACHMENT, 1, 1),
                g.image(w, h, F::R8G8B8A8_UNORM, usage | I::TRANSFER_DST, 1, 1),
            ])
        }
        let [color, depth, target] = targets.unwrap();
        canvas.start((w, h));
        let dt = if capture {
            1. / 12.
        } else {
            last.elapsed().as_secs_f32().min(0.08)
        };
        last = Instant::now();
        let input = if capture {
            ui::Input::demo(if reopen { 0 } else { frame }, app.confirming())
        } else {
            ui::Input::poll(hwnd, text)
        };
        let (panel, state) = if let Some((_, studio)) = &mut embedded {
            if studio.reset {
                studio.camera = Default::default();
                studio.reset = false;
            }
            studio.paint(&mut canvas, hwnd, dt, &models, &landscape.0, false);
            app.cam = studio.camera;
            app.grid = false;
            app.doc.selected = studio.selected;
            (
                ui::Panel {
                    area: [0., 0., canvas.width, 720.],
                    cards: vec![],
                },
                studio.scene.clone(),
            )
        } else {
            (
                app.draw(&mut canvas, input, dt, &models, &landscape.0),
                app.doc.snapshot(),
            )
        };
        let empty = state.profile.0[0] != 2;
        if empty {
            landscape.0.clear();
            settings = None;
        } else if settings != Some((state.seed, state.relief)) {
            settings = Some((state.seed, state.relief));
            landscape = assets::landscape(state.seed, state.relief);
            let len = landscape.0.len();
            assert!(len <= 240000);
            ptr::copy_nonoverlapping(landscape.0.as_ptr(), ground, len)
        }
        let c = g.c;
        g.begin();
        g.barrier(color, L::UNDEFINED, L::COLOR_ATTACHMENT_OPTIMAL, 0, 1);
        g.barrier(
            depth,
            L::UNDEFINED,
            L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            0,
            1,
        );
        let att = |im: Image, l, clear| {
            vk::RenderingAttachmentInfo::default()
                .image_view(im.view)
                .image_layout(l)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .clear_value(clear)
        };
        let ca = att(
            color,
            L::COLOR_ATTACHMENT_OPTIMAL,
            vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: if empty {
                        [0.028, 0.034, 0.044, 1.]
                    } else {
                        [0.53, 0.79, 0.96, 1.]
                    },
                },
            },
        );
        let da = att(
            depth,
            L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.,
                    stencil: 0,
                },
            },
        );
        d.cmd_begin_rendering(
            c,
            &vk::RenderingInfo::default()
                .render_area(rect(w, h))
                .layer_count(1)
                .color_attachments(&[ca])
                .depth_attachment(&da),
        );
        d.cmd_bind_pipeline(c, vk::PipelineBindPoint::GRAPHICS, pipeline);
        d.cmd_set_scissor(c, 0, &[rect(w, h)]);
        let mut index = 0;
        let mut instance = |m: Mat4, tint: Vec3, mode: f32| {
            let mut a = m.to_cols_array();
            a[3] = tint.x;
            a[7] = tint.y;
            a[11] = tint.z;
            a[15] = mode;
            assert!(index < scene::LIMIT * 2 + 32);
            matrices.add(index).write(a);
            index += 1;
            (index - 1) as u32
        };
        let factor = h as f32 / 720.;
        let set_view = |[x, y, width, height]: [f32; 4], matrix: Mat4, eye: Vec3, grid: bool| {
            d.cmd_set_viewport(
                c,
                0,
                &[viewport(
                    x * factor,
                    y * factor,
                    width * factor,
                    height * factor,
                )],
            );
            let mut data = [0f32; 20];
            data[..16].copy_from_slice(&matrix.to_cols_array());
            data[16..].copy_from_slice(&eye.extend(grid as i32 as f32).to_array());
            d.cmd_push_constants(
                c,
                layout,
                flags,
                0,
                std::slice::from_raw_parts(data.as_ptr().cast(), 80),
            )
        };
        set_view(panel.area, app.cam.vp(panel.area), app.cam.eye, app.grid);
        d.cmd_bind_vertex_buffers(c, 0, &[terrain, inst], &[0, 0]);
        d.cmd_draw(
            c,
            landscape.0.len() as u32,
            1,
            0,
            instance(Mat4::IDENTITY, Vec3::ONE, 3.),
        );
        d.cmd_bind_vertex_buffers(c, 0, &[vb], &[0]);
        d.cmd_bind_index_buffer(c, ib, 0, vk::IndexType::UINT32);
        let draw = |i: usize, base: u32| {
            d.cmd_draw_indexed(
                c,
                models[i].len() as u32,
                1,
                models[..i].iter().map(Vec::len).sum::<usize>() as u32,
                0,
                base,
            )
        };
        for (&k, o) in &state.items {
            if !empty && o.pos.y.abs() < 0.015 && o.pos.length() < 5.5 {
                draw(o.model, instance(o.matrix(), Vec3::ONE, 2.))
            }
            draw(
                o.model,
                instance(
                    o.matrix(),
                    o.tint.unwrap_or(Vec3::ONE),
                    (k == app.doc.selected) as u8 as f32,
                ),
            )
        }
        for (i, area) in panel.cards {
            let [x, y, b, h] = area;
            let clip = rect(
                (b * factor).ceil() as u32 + 1,
                (h * factor).ceil() as u32 + 1,
            )
            .offset(vk::Offset2D {
                x: (x * factor) as i32,
                y: (y * factor) as i32,
            });
            let clear = |aspect, value| {
                vk::ClearAttachment::default()
                    .aspect_mask(aspect)
                    .clear_value(value)
            };
            d.cmd_clear_attachments(
                c,
                &[
                    clear(
                        Aspect::COLOR,
                        vk::ClearValue {
                            color: vk::ClearColorValue {
                                float32: [0.025, 0.032, 0.045, 1.],
                            },
                        },
                    ),
                    clear(Aspect::DEPTH, da.clear_value),
                ],
                &[vk::ClearRect::default().rect(clip).layer_count(1)],
            );
            d.cmd_set_scissor(c, 0, &[clip]);
            let (lo, hi) = assets::bounds(&models[i]);
            let extent = (hi - lo).max_element() * 0.81;
            let center = (hi + lo) * 0.5;
            let eye = center + Vec3::new(4., 3., 7.);
            let m =
                Mat4::orthographic_rh(-extent * b / h, extent * b / h, extent, -extent, 0.01, 30.)
                    * Mat4::look_at_rh(eye, center, Vec3::Y);
            set_view(area, m, eye, false);
            draw(i, instance(Mat4::IDENTITY, Vec3::ONE, 0.));
        }
        d.cmd_end_rendering(c);
        g.barrier(
            color,
            L::COLOR_ATTACHMENT_OPTIMAL,
            L::TRANSFER_SRC_OPTIMAL,
            0,
            1,
        );
        g.barrier(target, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, 1);
        let layer = sub(Aspect::COLOR, 0, 1);
        d.cmd_copy_image(
            c,
            color.im,
            L::TRANSFER_SRC_OPTIMAL,
            target.im,
            L::TRANSFER_DST_OPTIMAL,
            &[vk::ImageCopy::default()
                .src_subresource(layer)
                .dst_subresource(layer)
                .extent(target.extent)],
        );
        g.barrier(
            target,
            L::TRANSFER_DST_OPTIMAL,
            L::TRANSFER_SRC_OPTIMAL,
            0,
            1,
        );
        canvas.draw(g, target);
        if capture {
            d.cmd_copy_image_to_buffer(
                c,
                target.im,
                L::TRANSFER_SRC_OPTIMAL,
                stage,
                &[vk::BufferImageCopy::default()
                    .image_subresource(layer)
                    .image_extent(target.extent)],
            )
        }
        g.barrier(dest, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, 0, 1);
        let offsets = |im: Image| {
            [
                vk::Offset3D::default(),
                vk::Offset3D {
                    x: im.extent.width as i32,
                    y: im.extent.height as i32,
                    z: 1,
                },
            ]
        };
        d.cmd_blit_image(
            c,
            target.im,
            L::TRANSFER_SRC_OPTIMAL,
            dest.im,
            L::TRANSFER_DST_OPTIMAL,
            &[vk::ImageBlit::default()
                .src_subresource(layer)
                .dst_subresource(layer)
                .src_offsets(offsets(target))
                .dst_offsets(offsets(dest))],
            vk::Filter::LINEAR,
        );
        g.barrier(dest, L::TRANSFER_DST_OPTIMAL, L::PRESENT_SRC_KHR, 0, 1);
        g.end(&[ready], &[signals[slot]], vk::Fence::null());
        match sw.queue_present(
            g.q,
            &vk::PresentInfoKHR::default()
                .wait_semaphores(&[signals[slot]])
                .swapchains(&[*chain])
                .image_indices(&[slot as u32]),
        ) {
            Ok(_) => {}
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => resized = true,
            Err(e) => panic!("{e:?}"),
        }
        d.queue_wait_idle(g.q).unwrap();
        if capture {
            let file = if reopen {
                "reopen".to_string()
            } else {
                format!("{frame:03}")
            };
            fs::write(
                out.join(format!("{file}.rgba")),
                std::slice::from_raw_parts(p, 4 * w as usize * h as usize),
            )
            .unwrap();
            if reopen || frame == ui::LAST {
                assert_eq!(
                    state,
                    scene::Scene::load(&out.join("Cycle.arq"), false).unwrap()
                );
                assert_eq!(state.items.len(), 12);
                assert_eq!(state.items[&11].spin, Some(45.));
                assert_eq!(state.items[&12].tint, Some(Vec3::ONE));
                assert_ne!(state.items[&11].pos, state.items[&12].pos);
                if !reopen {
                    assert_eq!(app.doc.selected, 11, "viewport picking");
                }
                fs::write(out.join(format!("{file}.check")), state.encode(false)).unwrap();
                break;
            }
            frame += 1;
        }
    }
    canvas.release(&d);
    d.destroy_pipeline(pipeline, None);
    d.destroy_pipeline_layout(layout, None)
}

/// Offscreen asset inspector. The caller supplies the same trusted project as preview().
/// # Safety
/// Requires matching Vulkan assets and locally compiled, ABI-checked stages.
pub unsafe fn material<G: Project>() {
    let content = std::env::var_os("ARQ_STUDIO_ASSETS").unwrap().into();
    let seed = std::env::args()
        .nth(2)
        .unwrap()
        .parse::<i32>()
        .unwrap()
        .clamp(0, 2000000000);
    let mut args = vec![
        "material_studio",
        "shot",
        "silent",
        "native",
        "normal_priority",
        "nodof",
        "day=150",
        "hour=12",
        "weather=0",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    if let Some(p) = std::env::args().nth(3) {
        args.push(format!("pose={p}"))
    }
    run::<G>(Launch {
        content,
        output: std::env::current_dir().unwrap(),
        args,
        tag: "forest",
        seed,
    })
}
