//! Versioned, line-oriented local pipe. Commands and snapshots only, never pointers.
use super::{assets, canvas::Canvas, platform, scene::*, view::*};
use crate::{Vec2, Vec3};
use std::{
    io::{self, BufRead},
    path::Path,
    sync::mpsc::{self, Receiver},
};
fn number<T: std::str::FromStr>(p: &[&str], i: usize) -> Result<T> {
    p.get(i)
        .ok_or("Missing argument")?
        .parse()
        .map_err(|_| "Invalid value".into())
}
fn execute(d: &mut Document, line: &str) -> Result {
    let p: Vec<_> = line.split('\t').collect();
    let mut k = d.selected;
    let mut s = d.snapshot();
    let path = || p.get(1).map(Path::new).ok_or("Missing path".to_string());
    match p[0] {
        "new" => {
            let mut empty = Scene::demo();
            empty.items.clear();
            empty.next = 1;
            empty.profile.0[0] = 0;
            empty.relief = 100;
            *d = Document::new(empty);
            return Ok(());
        }
        "sample" => {
            *d = Document::new(Scene::demo());
            return Ok(());
        }
        "open_location" => {
            let f = path()?;
            crate::location::Template::read(f)?;
            let raw = std::fs::read_to_string(f).map_err(|e| e.to_string())?;
            *d = Document::new(Scene::parse(
                raw.split_once('\n').ok_or("Missing scene")?.1,
                false,
            )?);
            d.selected = 0;
            return Ok(());
        }
        "save_location" if !d.playing() => {
            let data = format!(
                "{}\n{}",
                p.get(2).ok_or("Missing placement rules")?,
                s.encode(false)
            );
            crate::location::Template::parse(&data)?;
            return Scene::write(path()?, &data);
        }
        "open" => {
            *d = Document::new(Scene::load(path()?, false)?);
            return Ok(());
        }
        "play" => {
            d.play();
            return Ok(());
        }
        "tick" if d.playing() => {
            d.frame(1. / 30.);
            return Ok(());
        }
        "select" => {
            let id = number(&p, 1)?;
            if id == 0 || s.items.contains_key(&id) {
                d.selected = id
            }
            return Ok(());
        }
        "undo" | "redo" => {
            d.history(p[0] == "redo");
            return Ok(());
        }
        _ if d.playing() => return Err("Stop simulation first".into()),
        "save" => return s.save(path()?, false),
        "prefab" if k != 0 => return s.branch(k).save(path()?, true),
        "instance" => {
            let b = Scene::load(path()?, true)?;
            k = s.instantiate(&b, Vec3::X * 1.6)
        }
        "duplicate" if k != 0 => {
            let b = s.branch(k);
            k = s.instantiate(&b, Vec3::X * 1.4)
        }
        "delete" if k != 0 => {
            s.remove(k);
            k = 0
        }
        "world" => {
            s.seed = number(&p, 1)?;
            s.relief = number(&p, 2)?;
            for j in 0..7 {
                s.profile.0[j] = number(&p, 3 + j)?
            }
            k = 0
        }
        "create" => {
            let id: usize = number(&p, 1)?;
            if id >= assets::NAMES.len() {
                return Err("Unknown mesh".into());
            }
            k = s.add(Object::new(
                id,
                Vec3::new(number(&p, 2)?, number(&p, 3)?, number(&p, 4)?),
            ))
        }
        cmd => {
            let o = s.items.get_mut(&k).ok_or("Select an object")?;
            let arg = *p.get(1).ok_or("Missing argument")?;
            match cmd {
                "name" => o.label.name = arg.into(),
                "group" => o.label.group = arg.into(),
                "parent" => o.label.parent = number(&p, 1)?,
                "toggle" if arg == "3" => o.tint = o.tint.is_none().then_some(Vec3::ONE),
                "toggle" if arg == "4" => o.spin = o.spin.is_none().then_some(45.),
                "field" | "drag" => {
                    let n: usize = number(&p, 1)?;
                    let a: usize = number(&p, 2)?;
                    let f = FIELDS.get(n).ok_or("Field is not registered")?;
                    if a >= f.count || o.get(f.kind).is_none() {
                        return Err("Field is not available".into());
                    }
                    o.set(n, a, number(&p, 3)?)
                }
                _ => return Err("Unknown editor action".into()),
            }
        }
    }
    d.change(s, k, p[0] == "drag")
}
pub(super) fn service() {
    let mut d = Document::new(Scene::demo());
    for line in io::stdin().lock().lines().map_while(|l| l.ok()) {
        match execute(&mut d, &line) {
            Ok(()) => {
                let k = d.selected;
                if line.starts_with("open_location\t")
                    || line.starts_with("save_location\t")
                    || line.starts_with("save\t")
                    || line.starts_with("open\t")
                    || line == "sample"
                {
                    println!("saved");
                } else if line.starts_with("prefab\t") {
                    println!("assets");
                }
                println!(
                    "state\t{k}\t{}",
                    d.snapshot().encode(false).replace('\n', "\u{1e}")
                )
            }
            Err(err) => println!("error\t{err}"),
        }
    }
}

pub struct Studio {
    rx: Receiver<String>,
    pub scene: Scene,
    pub selected: u64,
    mode: usize,
    grid: bool,
    radius: Option<f32>,
    marker: Option<(Vec3, f32, bool)>,
    prev: Vec2,
    down: bool,
    drag: Option<(usize, usize, f32, Vec2, Vec2, bool)>,
    mouse: Vec2,
    pub camera: Camera,
    pub focus: bool,
    pub reset: bool,
}
impl Studio {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in io::stdin().lock().lines().map_while(|l| l.ok()) {
                if tx.send(line).is_err() {
                    return;
                }
            }
            let _ = tx.send("quit".into());
        });
        let mut scene = Scene::demo();
        scene.items.clear();
        scene.profile.0[0] = 0;
        Self {
            rx,
            scene,
            selected: 0,
            mode: 0,
            grid: true,
            radius: None,
            marker: None,
            prev: Vec2::ZERO,
            down: false,
            drag: None,
            mouse: Vec2::ZERO,
            camera: Camera::default(),
            focus: false,
            reset: false,
        }
    }
    pub fn read(&mut self) -> bool {
        for line in self.rx.try_iter() {
            let p: Vec<_> = line.split('\t').collect();
            match p[0] {
                "quit" => return false,
                "state" if p.len() > 4 => {
                    if let Ok(s) = Scene::parse(&p[2..].join("\t").replace('\u{1e}', "\n"), false) {
                        self.scene = s;
                        self.selected = p[1].parse().unwrap_or(0)
                    }
                }
                "tool" => self.mode = number::<usize>(&p, 1).unwrap_or(0).min(2),
                "grid" => self.grid = p.get(1) == Some(&"1"),
                "focus" => self.focus = true,
                "bounds" => {
                    self.radius = number::<f32>(&p, 1)
                        .ok()
                        .filter(|v| (1.0..=12.0).contains(v))
                }
                "marker" => {
                    self.marker = (|| {
                        let pos = Vec3::new(
                            number(&p, 1).ok()?,
                            number(&p, 2).ok()?,
                            number(&p, 3).ok()?,
                        );
                        let r = number::<f32>(&p, 4).ok()?;
                        (pos.is_finite() && (1.0..=12.0).contains(&r)).then_some((
                            pos,
                            r,
                            p.get(5) == Some(&"1"),
                        ))
                    })();
                }
                "goto" => {
                    if let Some(raw) = p.get(1) {
                        let q: Vec<_> = raw
                            .split(',')
                            .filter_map(|s| s.parse::<f32>().ok().filter(|v| v.is_finite()))
                            .collect();
                        if q.len() == 5 {
                            self.camera.eye = Vec3::new(q[0], q[1], q[2]);
                            self.camera.pitch = q[3];
                            self.camera.yaw = -q[4];
                        }
                    }
                }
                "home" => self.reset = true,
                "fly" => self.camera.eye += self.camera.dir() * 2.,
                "wheel" => {
                    self.camera.eye += self.camera.dir() * number::<f32>(&p, 1).unwrap_or(0.)
                }
                "spawn" => {
                    let mut v = self.camera.eye + self.camera.dir() * 6.;
                    if let Some(r) = self.radius {
                        v.y = 0.;
                        v = v.clamp_length_max((r - 2.).max(0.));
                    }
                    println!("@create\t{}\t{}\t{}\t{}", p[1], v.x, v.y, v.z)
                }
                _ => {}
            }
        }
        true
    }
    pub unsafe fn paint(
        &mut self,
        c: &mut Canvas,
        h: isize,
        dt: f32,
        models: &[Vec<assets::Vertex>],
        ground: &[assets::Vertex],
        world: bool,
    ) {
        let cam = &mut self.camera;
        let r = [0., 0., c.width, 720.];
        let p = Vec2::from_array(platform::client(h));
        let delta = p - self.prev;
        self.prev = p;
        let over = inside(r, p) && active(h);
        let key = |i: i32| over && GetAsyncKeyState(i) < 0;
        if key(2) {
            cam.yaw += delta.x * 0.004;
            cam.pitch = (cam.pitch - delta.y * 0.004).clamp(-1.54, 1.54);
            let axis = |a, b| key(a) as i32 as f32 - key(b) as i32 as f32;
            cam.eye += (cam.dir() * axis(87, 83)
                + cam.dir().cross(Vec3::Y).normalize() * axis(68, 65)
                + Vec3::Y * axis(69, 81))
                * dt
                * if key(16) { 35. } else { 7. };
        }
        let wheel = platform::wheel();
        if over {
            cam.eye += cam.dir() * wheel
        }
        if self.focus {
            if let Some(o) = self.scene.items.get(&self.selected) {
                cam.eye = o.pos + Vec3::Y - cam.dir() * 6.
            }
            self.focus = false
        }
        let l = |c: &mut Canvas, a, b, col| {
            if let (Some(a), Some(b)) = (cam.project(r, a), cam.project(r, b)) {
                if a.length() < 6000. && b.length() < 6000. {
                    line(c, a, b, 1.15, col)
                }
            }
        };
        if let Some((pos, radius, accepted)) = self.marker {
            let col = if accepted {
                [0.35, 1., 0.62, 1.]
            } else {
                [1., 0.39, 0.27, 1.]
            };
            let point = |i: usize| {
                let a = i as f32 * std::f32::consts::TAU / 128.;
                pos + Vec3::new(radius * a.sin(), 0.05, radius * a.cos())
            };
            for i in (0..128).step_by(2) {
                l(c, point(i), point(i + 1), col);
            }
        }
        if let Some(radius) = self.radius {
            let point = |i: usize| {
                let a = i as f32 * std::f32::consts::TAU / 96.;
                Vec3::new(radius * a.sin(), 0.05, radius * a.cos())
            };
            for i in 0..96 {
                l(c, point(i), point(i + 1), [0.35, 0.77, 1., 1.]);
            }
            for axis in [Vec3::X, Vec3::Z] {
                l(c, -axis, axis, [1., 0.7, 0.3, 1.]);
            }
        }
        if self.grid {
            let y = if world { cam.eye.y.floor() - 3. } else { 0. };
            let base = Vec3::new(cam.eye.x.round(), y, cam.eye.z.round());
            for n in -23..24 {
                for (j, (u, v)) in [(Vec3::X, Vec3::Z), (Vec3::Z, Vec3::X)]
                    .into_iter()
                    .enumerate()
                {
                    let a = base + u * n as f32;
                    let col = if a.dot(u) == 0. {
                        XYZ[2 - 2 * j]
                    } else if a.dot(u) % 5. == 0. {
                        [0.55, 0.61, 0.69, 0.48]
                    } else {
                        [0.44, 0.51, 0.6, 0.25]
                    };
                    for i in -23..23 {
                        l(c, a + v * i as f32, a + v * (i + 1) as f32, col)
                    }
                }
            }
        }
        let mut hit = None;
        if let Some(o) = self.scene.items.get(&self.selected) {
            let (a, b) = assets::bounds(&models[o.model]);
            let m = o.matrix();
            let corner = |idx: usize| {
                m.transform_point3(Vec3::new(
                    if idx & 1 == 0 { a.x } else { b.x },
                    if idx & 2 == 0 { a.y } else { b.y },
                    if idx & 4 == 0 { a.z } else { b.z },
                ))
            };
            for i in 0..8 {
                for d in [1, 2, 4] {
                    if i & d == 0 {
                        l(c, corner(i), corner(i | d), [1., 0.69, 0.21, 0.9])
                    }
                }
            }
            hit = cam.gizmo(c, r, p, m.transform_point3((a + b) * 0.5), self.mode)
        }
        let anchor = Vec2::new(c.width - 55., 53.);
        for (j, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
            let right = cam.dir().cross(Vec3::Y).normalize();
            let q = anchor + Vec2::new(right.dot(axis), -right.cross(cam.dir()).dot(axis)) * 29.;
            line(c, anchor, q, 2., XYZ[j]);
            c.text(q.x + 2., q.y - 3., 12., ["X", "Y", "Z"][j], XYZ[j])
        }
        if key(1) && !self.down {
            if let Some((a, d)) = hit {
                let n = self.mode;
                let val = self.scene.items[&self.selected]
                    .get(FIELDS[n].kind)
                    .unwrap()[a];
                self.drag = Some((n, a, val, p, d, false))
            } else {
                println!("@select\t{}", cam.pick(r, p, &self.scene, models, ground))
            }
        }
        if key(1) {
            if let Some((n, a, v, start, d, changed)) = self.drag {
                if self.mouse != p && start.distance(p) > 1. {
                    let val = v + (p - start).dot(d) * if n == 0 { 1. } else { FIELDS[n].step };
                    println!(
                        "@{}\t{n}\t{a}\t{val}",
                        if changed { "drag" } else { "field" }
                    );
                    self.drag = Some((n, a, v, start, d, true));
                }
            }
        } else {
            self.drag = None
        }
        self.down = key(1);
        self.mouse = p;
    }
}
#[link(name = "user32")]
extern "system" {
    fn GetAncestor(h: isize, flag: u32) -> isize;
    fn GetForegroundWindow() -> isize;
    fn GetAsyncKeyState(k: i32) -> i16;
    fn SetParent(h: isize, p: isize) -> isize;
    fn SetWindowLongW(h: isize, i: i32, v: i32) -> i32;
    fn GetClientRect(h: isize, r: *mut i32) -> i32;
    fn MoveWindow(h: isize, x: i32, y: i32, w: i32, b: i32, repaint: i32) -> i32;
    fn ShowWindow(h: isize, i: i32) -> i32;
    fn IsWindow(h: isize) -> i32;
}
unsafe fn active(h: isize) -> bool {
    GetAncestor(h, 2) == GetForegroundWindow()
}
pub fn parent() -> Option<isize> {
    std::env::var("ARQ_STUDIO_PARENT").ok()?.parse().ok()
}
pub unsafe fn attach(h: isize, p: isize) {
    SetWindowLongW(h, -16, 0x46000000);
    SetParent(h, p);
    fit(h, p);
    ShowWindow(h, 4);
    println!("#child {h}");
}
pub unsafe fn fit(h: isize, p: isize) -> bool {
    if IsWindow(p) == 0 {
        return false;
    }
    let mut r = [0; 4];
    GetClientRect(p, r.as_mut_ptr());
    if r[2] > 10 && r[3] > 10 && platform::extent(h) != (r[2] as u32, r[3] as u32) {
        MoveWindow(h, 0, 0, r[2], r[3], 1);
    }
    true
}
