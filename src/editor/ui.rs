use super::{
    assets::{self, Vertex, NAMES},
    canvas::Canvas,
    platform,
    scene::*,
    view::*,
};
use glam::{vec2, Vec2, Vec3};
use std::path::{Path, PathBuf};
const BG: Color = [0.066, 0.076, 0.094, 1.];
const PANEL: Color = [0.096, 0.109, 0.133, 1.];
const RAISED: Color = [0.145, 0.162, 0.196, 1.];
const LINE: Color = [0.194, 0.216, 0.25, 1.];
const TEXT: Color = [0.91, 0.928, 0.958, 1.];
const MUTED: Color = [0.604, 0.66, 0.733, 1.];
const GOLD: Color = [1., 0.684, 0.306, 1.];
const MINT: Color = [0.357, 0.856, 0.711, 1.];
const SEL: Color = [0.275, 0.211, 0.152, 1.];
fn label(c: &mut Canvas, x: f32, y: f32, t: &str, col: Color) {
    c.text(x, y, 12., t, col)
}
fn btn(c: &mut Canvas, i: &Input, r: Rect, t: &str, active: bool) -> bool {
    let hover = inside(r, i.p);
    let [x, y, w, h] = r;
    rounded(
        c,
        r,
        4.,
        if active {
            SEL
        } else if hover {
            LINE
        } else {
            RAISED
        },
    );
    let size = 12f32.min((w - 6.) / c.width_of(t, 1.).max(0.1));
    c.text(
        x + (w - c.width_of(t, size)) * 0.5,
        y + h * 0.5,
        size,
        t,
        if active { GOLD } else { TEXT },
    );
    hover && i.click
}
pub struct Input {
    p: Vec2,
    keys: [bool; 128],
    text: String,
    wheel: f32,
    click: bool,
    demo: bool,
}
pub const LAST: usize = 171;
impl Input {
    pub unsafe fn poll(hwnd: isize, text: String) -> Self {
        Self {
            p: Vec2::from_array(platform::client(hwnd)),
            keys: std::array::from_fn(|i| platform::key(hwnd, i as u8)),
            text,
            wheel: platform::wheel(),
            click: false,
            demo: false,
        }
    }
    // Deterministic clicks and keystrokes, handled through the normal controls.
    pub fn demo(f: usize, confirm: bool) -> Self {
        let stops = [
            (0, 480., 455.),
            (12, 444., 609.),
            (15, 444., 609.),
            (26, 1072., 214.),
            (38, 1122., 214.),
            (48, 1084., 379.),
            (60, 1070., 439.),
            (72, 218., 20.),
            (74, 218., 20.),
            (84, 635., 20.),
            (103, 635., 20.),
            (113, 1110., 500.),
            (115, 1110., 500.),
            (127, 651., 606.),
            (130, 651., 606.),
            (142, 216., 20.),
            (157, 165., 20.),
            (166, 687., 409.),
            (171, 746., 347.),
        ];
        let mut p = vec2(480., 455.);
        for w in stops.windows(2) {
            let (a, x, y) = w[0];
            let (b, u, v) = w[1];
            p = vec2(x, y).lerp(
                vec2(u, v),
                ((f as f32 - a as f32) / (b - a) as f32).clamp(0., 1.),
            );
            if f <= b {
                break;
            }
        }
        let mut keys = [false; 128];
        keys[1] = matches!(
            f,
            12 | 26..=38 | 48 | 60 | 72 | 84 | 103 | 113 | 127 | 142 | 157 | 166
        ) || confirm && matches!(f, 74 | 115);
        keys[b'E' as usize] = f == 168;
        Self {
            p,
            keys,
            text: String::new(),
            wheel: 0.,
            click: false,
            demo: true,
        }
    }
}
pub struct Panel {
    pub area: Rect,
    pub cards: Vec<(usize, Rect)>,
}
#[derive(Clone, Copy, PartialEq)]
enum Edit {
    Search,
    File,
    Name,
    Group,
    Parent,
    Seed,
    Relief,
    Number(usize, usize),
}
#[derive(Clone, Copy)]
enum Drag {
    Panel(usize),
    Value(usize, usize, f32, Vec2),
    Asset(usize),
}
pub struct App {
    pub doc: Document,
    pub cam: Camera,
    pub grid: bool,
    root: PathBuf,
    file: String,
    saved: String,
    log: Vec<String>,
    old: [bool; 128],
    last: Vec2,
    start: Vec2,
    drag: Option<Drag>,
    changed: bool,
    split: [f32; 4],
    tool: usize,
    field: Option<Edit>,
    buffer: String,
    search: String,
    scroll: i32,
    first: usize,
    fold: Vec<String>,
    prefabs: Vec<PathBuf>,
    confirm: String,
    menu: bool,
}
impl App {
    pub fn new(path: &Path, demo: bool, reopen: bool) -> Self {
        let file = if demo || reopen { "Cycle" } else { "Alpine" }.to_owned();
        let path_file = path.join(format!("{file}.arq"));
        let mut msg = "New procedural scene".to_string();
        let s = if !demo && path_file.exists() {
            match Scene::load(&path_file, false) {
                Ok(s) => {
                    msg = format!("Opened {file}.arq");
                    s
                }
                Err(e) => {
                    msg = e;
                    Scene::demo()
                }
            }
        } else {
            Scene::demo()
        };
        let mut app = Self {
            saved: s.encode(false),
            doc: Document::new(s),
            cam: Camera::default(),
            grid: false,
            root: path.into(),
            file,
            log: vec![
                "Vulkan 1.3   /   ARQ runtime ready".into(),
                "6 meshes loaded from assets.vk".into(),
                msg,
            ],
            old: [false; 128],
            last: Vec2::ZERO,
            start: Vec2::ZERO,
            drag: None,
            changed: false,
            split: [216., 259., 530., 320.],
            tool: 0,
            field: None,
            buffer: String::new(),
            search: String::new(),
            scroll: 0,
            first: 0,
            fold: vec![],
            prefabs: vec![],
            confirm: String::new(),
            menu: false,
        };
        app.refresh();
        app
    }
    pub fn discard_on_close(&mut self, hwnd: isize) -> bool {
        if self.doc.playing() {
            self.doc.play()
        }
        if self.doc.snapshot().encode(false) == self.saved {
            return true;
        }
        extern "system" {
            fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
        }
        let message: Vec<_> = "Discard unsaved scene changes?\0".encode_utf16().collect();
        let title: Vec<_> = "ARQ Editor\0".encode_utf16().collect();
        unsafe { MessageBoxW(hwnd, message.as_ptr(), title.as_ptr(), 0x134) == 6 }
    }
    pub fn confirming(&self) -> bool {
        !self.confirm.is_empty()
    }
    fn refresh(&mut self) {
        self.prefabs = std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|s| s == "prefab"))
            .collect();
        self.prefabs.sort()
    }
    fn note(&mut self, t: impl Into<String>) {
        let t = t.into();
        println!("{t}");
        self.log.push(t);
        if self.log.len() > 64 {
            self.log.remove(0);
        }
    }
    fn change(&mut self, s: Scene, k: Key, drag: bool) {
        if let Err(e) = self.doc.change(s, k, drag && self.changed) {
            self.note(e)
        } else {
            self.changed = drag;
            self.confirm.clear()
        }
    }
    fn focus(&mut self, e: Edit, text: String) {
        self.field = Some(e);
        self.buffer = text
    }
    fn edit(&mut self, i: &Input) {
        let Some(field) = self.field else { return };
        if i.keys[27] {
            if field == Edit::Search {
                self.search.clear()
            }
            self.field = None;
            return;
        }
        for ch in i.text.chars() {
            match ch {
                '\u{8}' => {
                    self.buffer.pop();
                }
                '\u{1}' => self.buffer.clear(),
                _ if !ch.is_control() && self.buffer.chars().count() < 40 => self.buffer.push(ch),
                _ => {}
            }
        }
        if i.keys[17] && i.keys[65] {
            self.buffer.clear()
        }
        if field == Edit::Search {
            self.search = self.buffer.clone();
            self.scroll = 0
        }
        if !i.keys[13] && !i.click {
            return;
        }
        self.field = None;
        let b = self.buffer.trim().to_owned();
        let mut s = self.doc.snapshot();
        let k = self.doc.selected;
        let invalid = || "Invalid field value".to_string();
        let result = (|| -> Result {
            match field {
                Edit::Search => return Ok(()),
                Edit::File => {
                    if b.is_empty() || !b.chars().all(|c| c.is_alphanumeric() || " _-".contains(c))
                    {
                        return Err("Use letters, numbers, - or _".into());
                    }
                    if b != self.file {
                        self.confirm.clear();
                        self.saved.clear();
                        self.file = b;
                    }
                    return Ok(());
                }
                Edit::Seed => s.seed = b.parse().map_err(|_| invalid())?,
                Edit::Relief => s.relief = b.parse().map_err(|_| invalid())?,
                _ => {
                    let Some(o) = s.items.get_mut(&k) else {
                        return Ok(());
                    };
                    match field {
                        Edit::Name => o.label.name = b,
                        Edit::Group => o.label.group = b,
                        Edit::Parent => o.label.parent = b.parse().map_err(|_| invalid())?,
                        Edit::Number(n, a) => o.set(n, a, b.parse().map_err(|_| invalid())?),
                        _ => {}
                    }
                }
            }
            self.change(s, k, false);
            Ok(())
        })();
        if let Err(e) = result {
            self.note(e)
        }
    }
    fn field(&mut self, c: &mut Canvas, i: &Input, e: Edit, r: Rect, t: &str) {
        let active = Some(e) == self.field;
        let [x, y, w, h] = r;
        rounded(
            c,
            r,
            4.,
            if active {
                SEL
            } else if inside(r, i.p) {
                LINE
            } else {
                BG
            },
        );
        let shown = if active {
            format!("{}|", self.buffer)
        } else {
            t.into()
        };
        c.fit(
            x + 7.,
            y + h * 0.5,
            w - 13.,
            12.,
            &shown,
            if active { GOLD } else { TEXT },
        );
        if i.click && inside(r, i.p) && (!self.doc.playing() || e == Edit::Search) {
            self.focus(e, t.into())
        }
    }
    fn files(&mut self, save: bool) {
        if self.doc.playing() {
            return;
        }
        let path = self.root.join(format!("{}.arq", self.file));
        let state = self.doc.snapshot();
        let need = if save {
            path.exists() && Scene::load(&path, false).is_ok_and(|s| s.encode(false) != self.saved)
        } else {
            state.encode(false) != self.saved
        };
        let action = if save { "Save" } else { "Open" };
        if need
            && self.confirm != action
            && !(save && Scene::load(&path, false).is_ok_and(|s| s == state))
        {
            self.confirm = action.into();
            self.note(format!("{action} again to replace changes"));
            return;
        }
        self.confirm.clear();
        if save {
            if path.exists() && Scene::load(&path, false).is_err() {
                self.note("Invalid existing file. Pick another name.");
                return;
            }
            match state.save(&path, false) {
                Ok(()) => {
                    self.saved = state.encode(false);
                    self.note(format!("Saved {}.arq", self.file))
                }
                Err(e) => self.note(e),
            }
        } else {
            match Scene::load(&path, false) {
                Ok(s) => {
                    self.saved = s.encode(false);
                    self.doc = Document::new(s);
                    self.scroll = 0;
                    self.fold.clear();
                    self.search.clear();
                    self.note(format!("Opened {}.arq", self.file))
                }
                Err(e) => self.note(e),
            }
        }
    }
    fn prefab(&mut self) {
        let k = self.doc.selected;
        if k == 0 || self.doc.playing() {
            return;
        }
        let branch = self.doc.snapshot().branch(k);
        let name = format!("{}_{}", NAMES[branch.items[&k].model], k);
        let path = self.root.join(format!("{name}.prefab"));
        if path.exists()
            && self.confirm != name
            && !Scene::load(&path, true).is_ok_and(|s| s.items == branch.items)
        {
            self.confirm = name;
            self.note("Click again to update prefab");
            return;
        }
        self.confirm.clear();
        match branch.save(&path, true) {
            Ok(()) => {
                self.refresh();
                self.first = NAMES.len();
                self.note(format!("Saved {name}.prefab"))
            }
            Err(e) => self.note(e),
        }
    }
    fn place(&mut self, i: usize, p: Vec3) {
        if self.doc.playing() {
            return;
        }
        let mut s = self.doc.snapshot();
        if s.items.len() >= LIMIT {
            self.note("Entity limit reached");
            return;
        }
        let k = if i < NAMES.len() {
            s.add(Object::new(i, p))
        } else {
            match Scene::load(&self.prefabs[i - NAMES.len()], true) {
                Ok(prefab) => {
                    let root = prefab.items.values().find(|o| o.label.parent == 0).unwrap();
                    s.instantiate(&prefab, p - root.pos)
                }
                Err(e) => {
                    self.note(e);
                    return;
                }
            }
        };
        self.note(format!("Placed {}    #{}", s.items[&k].label.name, k));
        self.search.clear();
        self.fold.clear();
        self.change(s, k, false)
    }
    pub fn draw(
        &mut self,
        c: &mut Canvas,
        mut input: Input,
        dt: f32,
        models: &[Vec<Vertex>],
        terrain: &[Vertex],
    ) -> Panel {
        let w = c.width;
        input.click = input.keys[1] && !self.old[1];
        let file_click = self.menu && input.click && inside([w - 211., 38., 202., 358.], input.p);
        if file_click {
            input.click = false;
        } else if input.click && !inside([w - 73., 8., 60., 24.], input.p) {
            self.menu = false;
        }
        let i = &input;
        let p = i.p;
        let delta = p - self.last;
        self.last = p;
        let prev = self.old;
        let key = |k: u8| i.keys[k as usize];
        let hit = |k: u8| key(k) && !prev[k as usize];
        self.old = i.keys;
        if i.click {
            self.start = p;
            self.changed = false;
            self.drag = None
        }
        let typing = self.field.is_some();
        self.edit(i);
        if w < 860. {
            c.rect([0., 0., w, 720.], BG);
            label(c, 25., 48., "Widen the window to edit this scene", TEXT);
            return Panel {
                area: [0., 0., w, 720.],
                cards: vec![],
            };
        }
        if i.keys[1] {
            if let Some(Drag::Panel(n)) = self.drag {
                self.split[n] = match n {
                    0 => p.x,
                    1 | 3 => w - p.x,
                    _ => p.y,
                }
            }
        }
        let left = self.split[0].clamp(185., w * 0.28);
        let right = self.split[1].clamp(244., (w - left - 345.).max(244.));
        let x = w - right;
        let bottom = self.split[2].clamp(518., 566.);
        let con = w - self.split[3].clamp(220., w * 0.47);
        let area = [left, 74., x - left, bottom - 74.];
        let over = inside(area, p);
        let ctrl = key(17) && !typing;
        if !typing {
            if ctrl && hit(b'Z') {
                self.doc.history(false)
            }
            if ctrl && hit(b'Y') {
                self.doc.history(true)
            }
            if ctrl && hit(b'S') {
                self.files(true)
            }
            if ctrl && hit(b'O') {
                self.files(false)
            }
            if hit(116) {
                self.drag = None;
                self.doc.play()
            }
            if !key(2) && !ctrl {
                for (j, k) in [b'W', b'E', b'R'].into_iter().enumerate() {
                    if hit(k) {
                        self.tool = j
                    }
                }
            }
            if key(2) && over {
                self.cam.yaw += delta.x * 0.004;
                self.cam.pitch = (self.cam.pitch - delta.y * 0.004).clamp(-1.535, 1.535);
                let dir = self.cam.dir();
                let side = dir.cross(Vec3::Y).normalize();
                let axis = |a, b| key(a) as i32 as f32 - key(b) as i32 as f32;
                self.cam.eye +=
                    (dir * axis(b'W', b'S') + side * axis(b'D', b'A') + Vec3::Y * axis(b'E', b'Q'))
                        * dt
                        * if key(16) { 20. } else { 6. }
            }
            if over {
                self.cam.eye += self.cam.dir() * i.wheel * 0.86
            }
        }
        let play = self.doc.playing();
        let mut state = self.doc.frame(dt);
        let mut k = self.doc.selected;
        if let Some(o) = state.items.get(&k) {
            if hit(b'F') && !typing {
                self.cam.eye =
                    o.pos + Vec3::Y * o.size.y - self.cam.dir() * 7. * o.size.max_element()
            }
            if hit(113) && !typing && !play {
                self.focus(Edit::Name, o.label.name.clone())
            }
        }
        if let Some(Drag::Value(n, a, v, d)) = self.drag {
            if key(1) {
                let shift = (p - self.start).dot(d);
                if (p - self.start).length() > 1. || self.changed {
                    if let Some(o) = state.items.get_mut(&k) {
                        let amp = if n == 0 && self.start.x < x {
                            1.
                        } else {
                            FIELDS[n].step
                        };
                        let old = o.get(FIELDS[n].kind);
                        o.set(n, a, v + shift * amp);
                        if old != o.get(FIELDS[n].kind) {
                            self.change(state.clone(), k, true)
                        }
                    }
                }
            } else if !self.changed && p.x > x {
                self.focus(Edit::Number(n, a), format!("{v}"))
            }
        }
        if !key(1) {
            if let Some(Drag::Asset(j)) = self.drag {
                if over {
                    if let Some(q) = self.cam.placement(area, p, terrain) {
                        self.place(j, q)
                    } else {
                        self.note("Drop on a surface")
                    }
                } else if (p - self.start).length() < 6. {
                    self.place(j, Vec3::new(1.95, 0., 3.55))
                }
                state = self.doc.snapshot();
                k = self.doc.selected
            }
            self.drag = None
        }
        let mut gizmo = None;
        if let Some(o) = state.items.get(&k) {
            let (lo, hi) = assets::bounds(&models[o.model]);
            let m = o.matrix();
            let center = m.transform_point3((lo + hi) * 0.5);
            let corner = |idx: usize| {
                m.transform_point3(Vec3::new(
                    if idx & 1 == 0 { lo.x } else { hi.x },
                    if idx & 2 == 0 { lo.y } else { hi.y },
                    if idx & 4 == 0 { lo.z } else { hi.z },
                ))
            };
            for j in 0..8 {
                for b in [1, 2, 4] {
                    if j & b != 0 {
                        continue;
                    }
                    if let (Some(a), Some(z)) = (
                        self.cam.project(area, corner(j)),
                        self.cam.project(area, corner(j | b)),
                    ) {
                        if inside(area, a) && inside(area, z) {
                            line(c, a, z, 1., [1., 0.71, 0.31, 0.76])
                        }
                    }
                }
            }
            if !play {
                gizmo = self.cam.gizmo(c, area, p, center, self.tool)
            }
        }
        if over && i.click && !self.menu {
            if let Some((a, d)) = gizmo {
                let n = self.tool;
                let v = state.items[&k].get(FIELDS[n].kind).unwrap()[a];
                self.drag = Some(Drag::Value(n, a, v, d))
            } else {
                k = self.cam.pick(area, p, &state, models, terrain);
                self.doc.selected = k
            }
        }
        let (l, y) = (left + 12., bottom - 31.);
        rounded(c, [l, y, 234., 21.], 4., [0.045, 0.06, 0.085, 0.82]);
        c.text(
            l + 9.,
            y + 10.,
            11.,
            "RMB + WASD   Fly      F   Focus      Wheel   Dolly",
            TEXT,
        );
        c.rect([0., 0., w, 42.], PANEL);
        c.rect([0., 42., left, bottom - 42.], PANEL);
        c.rect([x, 42., right, bottom - 42.], PANEL);
        c.rect([left, 42., x - left, 32.], BG);
        c.rect([0., bottom, w, 39.], PANEL);
        c.rect([con, bottom, w - con, 720. - bottom], PANEL);
        c.rect([0., 40., w, 2.], BG);
        for (j, r) in [
            [left - 3., 42., 6., bottom - 42.],
            [x - 3., 42., 6., bottom - 42.],
            [0., bottom - 3., w, 6.],
            [con - 3., bottom, 6., 168.],
        ]
        .into_iter()
        .enumerate()
        {
            let h = inside(r, p);
            let mut b = r;
            if j == 2 {
                b[1] += 2.;
                b[3] = 2.
            } else {
                b[0] += 2.;
                b[2] = 2.
            }
            c.rect(b, if h { GOLD } else { BG });
            if h && i.click {
                self.drag = Some(Drag::Panel(j))
            }
        }
        for (a, b) in [
            ((14., 29.), (24., 10.)),
            ((24., 10.), (34., 29.)),
            ((21., 25.), (30., 25.)),
        ] {
            line(c, a.into(), b.into(), 3., GOLD)
        }
        c.text(42., 20., 16., "ARQ", TEXT);
        label(c, 79., 21., "Editor", MUTED);
        if btn(c, i, [127., 8., 55., 24.], "Open", false) {
            self.files(false)
        }
        if btn(c, i, [188., 8., 55., 24.], "Save", false) {
            self.files(true)
        }
        if btn(c, i, [255., 8., 48., 24.], "Undo", false) {
            self.doc.history(false)
        }
        if btn(c, i, [308., 8., 48., 24.], "Redo", false) {
            self.doc.history(true)
        }
        if btn(
            c,
            i,
            [w * 0.5 - 40., 7., 80., 26.],
            if play { "Stop" } else { "Play" },
            play,
        ) {
            self.doc.play();
            self.note(if play {
                "Stopped   /   edits preserved"
            } else {
                "Play   /   isolated world"
            })
        }
        let dirty = state.encode(false) != self.saved && !play;
        label(
            c,
            w - 259.,
            20.,
            if dirty { "Scene *" } else { "Scene" },
            if dirty { GOLD } else { MUTED },
        );
        self.field(
            c,
            i,
            Edit::File,
            [w - 207., 8., 127., 24.],
            &self.file.clone(),
        );
        if btn(c, i, [w - 73., 8., 60., 24.], "Files  +", self.menu) {
            self.menu = !self.menu
        }
        label(c, left + 13., 58., "Viewport", TEXT);
        for (j, t) in ["Move", "Rotate", "Scale"].iter().enumerate() {
            if btn(
                c,
                i,
                [left + 86. + j as f32 * 58., 47., 54., 22.],
                t,
                self.tool == j,
            ) {
                self.tool = j
            }
        }
        if btn(c, i, [x - 71., 47., 58., 22.], "Grid", self.grid) {
            self.grid = !self.grid
        }
        if x - left > 530. {
            label(c, x - 176., 58., "Perspective", MUTED)
        }
        c.text(14., 61., 14., "Scene Hierarchy", TEXT);
        if btn(c, i, [left - 57., 49., 44., 23.], "+ Add", false) && !play {
            self.place(4, Vec3::new(1.95, 0., 3.55))
        }
        self.field(
            c,
            i,
            Edit::Search,
            [12., 84., left - 24., 25.],
            &self.search.clone(),
        );
        if self.search.is_empty() && self.field != Some(Edit::Search) {
            label(c, 21., 96., "Search entities...", MUTED)
        }
        let mut groups = std::collections::BTreeMap::new();
        for (&id, o) in &state.items {
            let l = &o.label;
            if format!("{} {} {id}", l.name, l.group)
                .to_lowercase()
                .contains(&self.search.to_lowercase())
            {
                groups.entry(&l.group).or_insert_with(Vec::new).push(id)
            }
        }
        let rows = ((bottom - 161.) / 23.) as i32;
        let count: i32 = groups
            .iter()
            .map(|(g, v)| {
                1 + if self.fold.contains(g) {
                    0
                } else {
                    v.len() as i32
                }
            })
            .sum();
        if p.x < left && p.y < bottom {
            self.scroll -= i.wheel as i32 * 3
        }
        self.scroll = self.scroll.clamp(0, (count - rows).max(0));
        let mut row = -self.scroll;
        for (group, ids) in groups {
            let y = 130. + row as f32 * 23.;
            row += 1;
            let folded = self.fold.contains(group);
            if (120.0..bottom - 39.).contains(&y) {
                c.fit(
                    16.,
                    y,
                    left - 42.,
                    12.,
                    &format!("{}   {}", if folded { "+" } else { "-" }, group),
                    MUTED,
                );
                label(c, left - 30., y, &ids.len().to_string(), MUTED);
                if i.click && inside([10., y - 10., left - 20., 20.], p) {
                    if folded {
                        self.fold.retain(|v| v != group)
                    } else {
                        self.fold.push(group.clone())
                    }
                }
            }
            if folded {
                continue;
            }
            for id in ids {
                let y = 130. + row as f32 * 23.;
                row += 1;
                if !(120.0..bottom - 39.).contains(&y) {
                    continue;
                }
                let r = [9., y - 11., left - 18., 22.];
                let hover = inside(r, p);
                let o = &state.items[&id];
                if hover && i.click {
                    k = id;
                    self.doc.selected = k
                }
                if k == id || hover {
                    rounded(c, r, 4., if k == id { SEL } else { RAISED })
                }
                let col = if k == id { GOLD } else { MUTED };
                let a = if o.label.parent != 0 { 46. } else { 33. };
                let v = vec2(a, y);
                for j in 0..6 {
                    let q = |j: i32| {
                        v + Vec2::from_angle((j as f32 + 0.5) * std::f32::consts::PI / 3.) * 5.7
                    };
                    line(c, q(j), q(j + 1), 1., col);
                    if j % 2 == 0 {
                        line(c, v, q(j), 1., col)
                    }
                }
                c.fit(
                    a + 14.,
                    y,
                    left - a - 30.,
                    12.,
                    &o.label.name,
                    if k == id { GOLD } else { TEXT },
                )
            }
        }
        let half = (left - 28.) * 0.5;
        let dup =
            btn(c, i, [11., bottom - 33., half, 23.], "Duplicate", false) || ctrl && hit(b'D');
        let del =
            btn(c, i, [17. + half, bottom - 33., half, 23.], "Delete", false) || !typing && hit(46);
        if !play && state.items.contains_key(&k) {
            if del {
                state.remove(k);
                self.change(state.clone(), 0, false);
                k = 0
            } else if dup {
                let branch = state.branch(k);
                k = state.instantiate(&branch, Vec3::new(1.3, 0., 0.));
                self.change(state.clone(), k, false)
            }
        }
        self.inspector(c, i, x, right, k, &mut state);
        let cards = self.browser(c, i, bottom, con);
        c.rect([0., 696., w, 24.], BG);
        rounded(c, [13., 705., 6., 6.], 3., MINT);
        label(
            c,
            27.,
            708.,
            if play { "Play mode" } else { "Edit mode" },
            MINT,
        );
        label(
            c,
            117.,
            708.,
            &format!(
                "{} entities    /    Seed {}    /    Relief {}",
                state.items.len(),
                state.seed,
                state.relief
            ),
            MUTED,
        );
        c.fit(
            410.,
            708.,
            w - 595.,
            12.,
            self.log.last().unwrap(),
            if self.confirm.is_empty() { MUTED } else { GOLD },
        );
        label(c, w - 154., 708., "Vulkan 1.3    /    Native", MUTED);
        if self.menu {
            input.click = file_click;
            let i = &input;
            let mut files: Vec<_> = std::fs::read_dir(&self.root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|f| f.path())
                .filter(|p| p.extension().is_some_and(|s| s == "arq"))
                .collect();
            files.sort();
            rounded(
                c,
                [w - 211., 38., 202., 46. + files.len().min(12) as f32 * 26.],
                5.,
                BG,
            );
            label(c, w - 197., 57., "Select name, then Open", MUTED);
            for (j, path) in files.into_iter().take(12).enumerate() {
                let t = path.file_stem().unwrap().to_string_lossy();
                if btn(c, i, [w - 201., 74. + 26. * j as f32, 182., 23.], &t, false) {
                    if self.file != t {
                        self.file = t.into_owned();
                        self.confirm.clear();
                        self.saved.clear()
                    }
                    self.menu = false;
                    self.field = None
                }
            }
        }
        if input.demo {
            rounded(
                c,
                [p.x - 8., p.y - 8., 16., 16.],
                8.,
                if input.keys[1] {
                    GOLD
                } else {
                    [0.05, 0.05, 0.05, 0.62]
                },
            );
            rounded(c, [p.x - 3., p.y - 3., 6., 6.], 3., TEXT)
        }
        Panel { area, cards }
    }
    fn inspector(&mut self, c: &mut Canvas, i: &Input, x: f32, w: f32, k: Key, s: &mut Scene) {
        let a = x + 14.;
        let width = w - 28.;
        c.text(a, 61., 14., "Inspector", TEXT);
        if self.doc.playing() {
            label(c, x + w - 78., 61., "Read only", GOLD)
        }
        let Some(o) = s.items.get_mut(&k) else {
            label(c, a, 108., "Procedural world", TEXT);
            label(c, a, 150., "Seed", MUTED);
            self.field(
                c,
                i,
                Edit::Seed,
                [a + 71., 137., width - 71., 26.],
                &s.seed.to_string(),
            );
            label(c, a, 188., "Relief", MUTED);
            self.field(
                c,
                i,
                Edit::Relief,
                [a + 71., 175., width - 71., 26.],
                &s.relief.to_string(),
            );
            label(c, a, 232., "Click a model to inspect it.", MUTED);
            return;
        };
        self.field(c, i, Edit::Name, [a, 84., width - 57., 26.], &o.label.name);
        label(c, x + w - 60., 97., &format!("#{k}"), GOLD);
        label(c, a, 130., "Group", MUTED);
        self.field(
            c,
            i,
            Edit::Group,
            [a + 43., 119., width - 143., 22.],
            &o.label.group,
        );
        label(c, a + width - 93., 130., "Parent", MUTED);
        self.field(
            c,
            i,
            Edit::Parent,
            [a + width - 46., 119., 46., 22.],
            &o.label.parent.to_string(),
        );
        c.rect([a, 154., width, 1.], LINE);
        label(c, a, 173., "Transform", TEXT);
        let mut y = 204.;
        let b = (width - 12.) / 3.;
        let mut toggle = None;
        for (n, f) in FIELDS.iter().enumerate() {
            if n == 3 {
                c.rect([a, y - 9., width, 1.], LINE);
                label(c, a, y + 10., "Mesh", TEXT);
                label(
                    c,
                    a + 61.,
                    y + 10.,
                    &format!("assets.vk  /  {}", NAMES[o.model]),
                    MUTED,
                );
                y += 43.
            }
            let val = o.get(f.kind);
            if n >= 3 {
                if btn(
                    c,
                    i,
                    [a, y - 12., width, 24.],
                    &format!(
                        "{}   {}",
                        if val.is_none() { "+" } else { "Remove" },
                        f.title
                    ),
                    false,
                ) {
                    toggle = Some(n)
                }
                y += 30.;
            } else {
                label(c, a, y - 10., f.title, MUTED);
                y += 10.
            }
            if let Some(v) = val {
                for j in 0..f.count {
                    let l = a + (b + 6.) * j as f32;
                    let r = [l, y - 11., if f.count == 1 { width } else { b }, 23.];
                    let active = self.field == Some(Edit::Number(n, j));
                    rounded(
                        c,
                        r,
                        4.,
                        if active {
                            SEL
                        } else if inside(r, i.p) {
                            LINE
                        } else {
                            BG
                        },
                    );
                    let text = if active {
                        format!("{}|", self.buffer)
                    } else {
                        format!("{:0.2}", v[j])
                    };
                    c.text(
                        l + 6.,
                        y,
                        11.,
                        if f.count == 1 {
                            "°"
                        } else {
                            ["X", "Y", "Z"][j]
                        },
                        XYZ[j],
                    );
                    c.fit(l + 20., y, r[2] - 25., 12., &text, TEXT);
                    if i.click && inside(r, i.p) && !self.doc.playing() {
                        self.drag = Some(Drag::Value(n, j, v[j], Vec2::X))
                    }
                }
                y += if n < 3 { 34. } else { 30. }
            }
        }
        if !self.doc.playing() {
            if let Some(n) = toggle {
                if n == 3 {
                    o.tint = o.tint.is_none().then_some(Vec3::ONE)
                } else {
                    o.spin = o.spin.is_none().then_some(45.)
                }
                self.change(s.clone(), k, false)
            }
            if btn(c, i, [a, y - 10., width, 24.], "Create prefab", true) {
                self.prefab()
            }
        }
    }
    fn browser(&mut self, c: &mut Canvas, i: &Input, b: f32, con: f32) -> Vec<(usize, Rect)> {
        c.text(14., b + 19., 14., "Asset Browser", TEXT);
        label(c, 132., b + 19., "ARQ   /   Models + Prefabs", MUTED);
        let num = NAMES.len() + self.prefabs.len();
        let slots = (((con - 18.) / 99.) as usize).min(24);
        if btn(c, i, [con - 69., b + 8., 23., 21.], "‹", false) {
            self.first = self.first.saturating_sub(1)
        }
        if btn(c, i, [con - 42., b + 8., 23., 21.], "›", false) {
            self.first += 1
        }
        self.first = self.first.min(num.saturating_sub(slots));
        let mut cards = vec![];
        let h = (696. - b - 72.).clamp(34., 76.);
        c.rect([0., b + 39. + h, con, 696. - b - 39. - h], PANEL);
        let mut edge = 0.;
        for j in self.first..num.min(self.first + slots) {
            let (name, model) = if j < NAMES.len() {
                (NAMES[j].to_owned(), Some(j))
            } else {
                let path = &self.prefabs[j - NAMES.len()];
                let name = path.file_stem().unwrap().to_string_lossy().to_string();
                let model = NAMES.iter().position(|t| name.starts_with(t));
                (name, model)
            };
            let x = 14. + 99. * (j - self.first) as f32;
            let y = b + 38.;
            let r = [x, y, 91., h + 24.];
            let hover = inside(r, i.p);
            if hover && i.click && !self.doc.playing() {
                self.drag = Some(Drag::Asset(j))
            }
            if let Some(m) = model {
                c.rect([edge, y + 1., x + 1. - edge, h], PANEL);
                edge = x + 90.;
                cards.push((m, [x + 1., y + 1., 89., h]))
            }
            rounded(
                c,
                [x, y + h, 91., 24.],
                3.,
                if hover { SEL } else { RAISED },
            );
            c.fit(
                x + 7.,
                y + h + 12.,
                78.,
                12.,
                &name,
                if hover {
                    GOLD
                } else if j >= NAMES.len() {
                    MINT
                } else {
                    TEXT
                },
            );
            if hover {
                line(c, vec2(x, y), vec2(x + 90., y), 2., GOLD)
            }
        }
        c.rect([edge, b + 39., con - edge, h], PANEL);
        if b < 545. {
            c.text(
                14.,
                682.,
                11.,
                "Click to add   /   Drag to place   /   ARQ packed meshes only",
                MUTED,
            )
        }
        c.text(con + 14., b + 19., 14., "Console", TEXT);
        for (j, t) in self
            .log
            .iter()
            .rev()
            .take(((696. - b - 36.) / 23.) as usize)
            .enumerate()
        {
            let y = b + 48. + j as f32 * 23.;
            label(c, con + 14., y, "›", if j == 0 { MINT } else { MUTED });
            c.fit(
                con + 32.,
                y,
                c.width - con - 46.,
                12.,
                t,
                if j == 0 { TEXT } else { MUTED },
            )
        }
        cards
    }
}
