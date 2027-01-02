use super::{canvas::*, menu::*, widgets::Widgets, *};
const WEATHER: [&str; 16] = crate::sky::weather::NAMES;
const VIEWS: [&str; 8] = [
    "Обычный вид",
    "Уровни LOD",
    "Границы чанков",
    "Растительность",
    "Mip-уровни",
    "Снеговая линия",
    "Снег",
    "Рост",
];

// Angles are unwrapped here. Wrapping only the label index keeps north continuous.
fn outlined(c: &mut Canvas, x: f32, y: f32, size: f32, t: &str, color: Color) {
    let ink = [0.043, 0.125, 0.122, color[3] * 0.89];
    let x = x - c.width_of(t, size) * 0.5;
    for (dx, dy) in [
        (1., 0.),
        (-1., 0.),
        (0., 1.),
        (0., -1.),
        (0.77, 0.77),
        (-0.77, 0.77),
        (0.77, -0.77),
        (-0.77, -0.77),
    ] {
        c.text(x + dx, y + dy, size, t, ink);
    }
    c.text(x, y, size, t, color)
}
fn dial(c: &mut Canvas, heading: f32) {
    let mid = c.width * 0.5;
    let bearing = (-heading.to_degrees()).rem_euclid(360.);
    let ink = [0.043, 0.125, 0.122, 0.91];
    let gold = [0.957, 0.827, 0.545, 0.95];
    // Compass is in its own local space. Keep the menu and F5 hit targets unchanged.
    let scale = 0.82;
    let x = |u: f32| mid + scale * u;
    let y = |v: f32| 43. + v * scale;
    let shape = |c: &mut Canvas, kind: f32, u: f32, v: f32, w: f32, h: f32, color: Color| {
        c.symbol([x(u), y(v), w * scale, h * scale], kind, color);
    };
    shape(c, 1., 0., -9., 538., 58., [0.063, 0.145, 0.133, 0.67]);
    let line = |c: &mut Canvas, u: f32, v: f32, w: f32, h: f32, a: f32| {
        shape(c, 2., u, v, w + 1.85, h + 1.85, fade(ink, a));
        shape(c, 2., u, v, w, h, fade(gold, a));
    };
    let gem = |c: &mut Canvas, u: f32, v: f32, w: f32, h: f32, tint: Color| {
        shape(c, 3., u, v, w + 2.5, h + 2.5, fade(ink, tint[3]));
        shape(c, 3., u, v, w, h, tint);
    };
    for s in [-1., 1.] {
        line(c, s * 112., 0., 210., 1.45, 1.);
        gem(c, s * 223., 0., 8., 6., gold);
        line(c, s * 235., 0., 12., 1.45, 0.79);
    }
    for i in -15..=15 {
        let mark = (bearing / 5.).round() as i32 + i;
        let d = (mark as f32 * 5. - bearing) * 3.;
        let u = ((217. - d.abs()) / 50.).clamp(0., 1.);
        let a = u * u * (3. - 2. * u);
        if a < 0.01 {
            continue;
        }
        if mark % 9 == 0 {
            let id = (mark / 9).rem_euclid(8) as usize;
            let major = id % 2 == 0;
            let label = ["С", "СВ", "В", "ЮВ", "Ю", "ЮЗ", "З", "СЗ"][id];
            let tint = fade(
                if id == 0 { gold } else { TEXT },
                a * if major { 1. } else { 0.84 },
            );
            outlined(
                c,
                x(d),
                y(-18.),
                -scale * if major { 23. } else { 17. },
                label,
                tint,
            );
            let w = if major { 7.6 } else { 5.2 };
            gem(c, d, 0., w, w * 1.21, tint);
        } else {
            let h = if mark % 3 == 0 { 7. } else { 3. };
            line(c, d, -h * 0.5, h.min(1.45), h, a * 0.84);
        }
    }
    shape(c, 4., 0., 2., 18., 8., ink);
    shape(c, 5., 0., 2., 18., 8., gold);
    gem(c, 0., 9., 7.4, 12., gold);
}
fn ribbon(c: &mut Canvas, [x, y]: [f32; 2], side: f32, key: &str, text: &str) {
    let ink = [0.067, 0.133, 0.122, 0.94];
    let dy = if y > 52. { -18. } else { 22. };
    let cy = (y + dy).clamp(21., 698.);
    let w = c.width_of(text, 18.) + 70.;
    let side = if x < w + 38. {
        1.
    } else if x > c.width - w - 38. {
        -1.
    } else {
        side
    };
    let edge = x + 29. * side;
    let left = if side > 0. { edge } else { edge - w };
    for dark in [true, false] {
        let (size, color) = if dark { (3., ink) } else { (1.45, GOLD) };
        for j in 0..=22 {
            let t = j as f32 / 22.;
            c.rect(
                [
                    x + side * 22. * t - size / 2.,
                    y + (cy - y) * t - size / 2.,
                    size,
                    size,
                ],
                color,
            );
        }
        c.rect([x + side * 25.5 - 3.5, cy - size / 2., 7., size], color);
        c.diamond(x, y, size + 5., color);
    }
    for j in 0..36 {
        let inset = (j as f32 - 17.5).abs() * 0.5;
        c.rect([left + inset, cy - 18. + j as f32, w - 2. * inset, 1.], ink);
    }
    for sign in [-1., 1.] {
        c.rect([left + 10., cy + sign * 18., w - 20., 1.], fade(GOLD, 0.6));
    }
    c.rect([left + 13., cy - 9., 24., 18.], GOLD);
    c.rect([left + 16., cy - 12., 18., 24.], GOLD);
    c.rect([left + 17., cy + 10., 16., 1.5], [0.68, 0.47, 0.22, 1.]);
    c.text(left + 25. - c.width_of(key, 17.) / 2., cy, 17., key, ink);
    c.text(left + 47., cy, 18., text, TEXT);
}

pub struct Debug {
    pub(super) photo: photo::Photo,
    pub lighting: crate::lighting::Style,
    pub controlled: bool,
    pub detached: Option<(Vec3, Vec3)>,
    pub relocate: bool,
    site_page: usize,
    pub ecs_command: Option<crate::ecs::DebugCommand>,
    ecs_row: usize,
    pub ecs: Option<crate::ecs::Diagnostics>,
    pub status: String,
    pub compass: bool,
    pub heading: f32,
    pub anchor: Option<([f32; 2], f32, &'static str, &'static str)>,
    pub route: String,
    bearing_alpha: f32,
    prompt_alpha: f32,
    prompt: ([f32; 2], f32, &'static str, &'static str),
    pub replay: Option<i32>,
    pub world_replay: Option<i32>,
    pub tour: Option<i32>,
    pub focus_m: u32,
    pub focus_strength: u32,
    clean: Option<(bool, bool)>,
    pub transition: bool,
    pub panel: bool,
    pub menu: Menu,
    pub(super) input: Widgets,
    pub visible: bool,
    pub markers: Vec<[f32; 3]>,
    tab: usize,
    slide: f32,
    site: usize,
    samples: [f32; 128],
    cpu: f32,
    gpu: f32,
    dc: i32,
    pub(super) fields: [String; 3],
    groups: [u32; 4],
    message: String,
}
impl Debug {
    pub fn new(args: &[String], manual: bool, cfg: Config, seed: i32, p: Vec3) -> Self {
        let has = |s: &str| args.iter().any(|a| a == s);
        let page = if has("settings") {
            Page::Settings
        } else if has("pause") {
            Page::Pause
        } else if has("menu")
            || manual
                && !["smoke", "play", "travel_test", "resize_test", "debug"]
                    .iter()
                    .any(|s| has(s))
        {
            Page::Home
        } else {
            Page::Play
        };
        let mut menu = Menu::new(page, cfg);
        if has("shot") {
            menu.fade = 1.
        }
        Self {
            menu,
            photo: photo::Photo::default(),
            controlled: false,
            detached: None,
            relocate: false,
            site_page: 0,
            ecs_command: None,
            ecs_row: 0,
            ecs: None,
            status: String::new(),
            compass: false,
            heading: 0.,
            anchor: None,
            route: String::new(),
            bearing_alpha: 1.,
            prompt_alpha: 0.,
            prompt: ([0.; 2], 1., "", ""),
            input: Widgets::default(),
            transition: false,
            panel: has("debug"),
            replay: None,
            world_replay: None,
            tour: None,
            focus_m: 0,
            focus_strength: 100,
            clean: None,
            visible: has("hud"),
            markers: vec![],
            slide: if has("debug") { 1. } else { 0. },
            tab: if has("ecs_panel") {
                6
            } else if has("light_panel") {
                5
            } else if has("seasons") {
                4
            } else {
                0
            },
            site: 0,
            samples: [0.; 128],
            cpu: 0.,
            gpu: 0.,
            dc: 0,
            fields: [
                seed.to_string(),
                format!("{:.1}", p.x),
                format!("{:.1}", p.z),
            ],
            groups: [1; 4],
            lighting: crate::lighting::Style::CLASSIC,
            message: String::new(),
        }
    }
    pub fn push(&mut self, wall: f64, cpu: f64, gpu: f64, dc: i32) {
        self.samples.rotate_left(1);
        self.samples[127] = wall as f32;
        self.cpu = cpu as f32;
        self.gpu = gpu as f32;
        self.dc = dc;
    }
    pub fn inspecting_ecs(&self) -> bool {
        self.panel && self.tab == 6
    }
    pub fn flying(&self) -> bool {
        self.menu.page == Page::Play && !self.panel && !self.transition && !self.photo.active()
    }
    fn monitor(
        &self,
        c: &mut Canvas,
        stream: &stream::Stream,
        p: Vec3,
        sky: &sky::Sky,
        bytes: u64,
        sz: (u32, u32),
        cfg: &Config,
    ) {
        let count = self.groups.iter().sum::<u32>();
        let height = 49. + count as f32 * 51. + self.groups[0] as f32 * 43.;
        c.grad([12., 12., 338., height], TEAL, fade(TEAL, 0.87));
        c.grad([12., 12., 338., 1.4], GOLD, fade(GOLD, 0.25));
        c.diamond(31., 34., 9., GOLD);
        c.text(45., 33., -18., "Монитор", GOLD);
        let avg = self.samples[111..].iter().sum::<f32>() / 17.;
        c.text(
            218.,
            33.,
            15.,
            &format!(
                "{:.0} FPS    ·    F3",
                if avg > 0. { 1000. / avg } else { 0. }
            ),
            TEXT,
        );
        let mut y = 62.;
        if self.groups[0] != 0 {
            c.text(
                26.,
                y,
                13.5,
                &format!(
                    "Кадр  {:.2} мс      CPU  {:.2}      GPU  {:.2}",
                    self.samples[127], self.cpu, self.gpu
                ),
                TEXT,
            );
            c.fit(
                26.,
                y + 20.,
                307.,
                13.,
                &format!(
                    "{} выз.   ·   ARQ {} МиБ   ·   {} × {}",
                    self.dc,
                    bytes >> 20,
                    sz.0,
                    sz.1
                ),
                MUTED,
            );
            for (i, &ms) in self.samples.iter().enumerate() {
                let h = ms.min(36.);
                c.rect(
                    [26. + i as f32 * 2.39, y + 67. - h, 2.4, h],
                    if ms > 16.67 {
                        GOLD
                    } else {
                        [0.48, 0.86, 0.75, 1.]
                    },
                )
            }
            c.rect([26., y + 50., 306., 0.8], fade(TEXT, 0.57));
            y += 94.;
        }
        if self.groups[1] != 0 {
            let [a, b, d, e] = stream.counts;
            c.fit(
                26.,
                y,
                310.,
                13.5,
                &format!("Чанки  {a}     Vista  {b}     Skyline  {d} + {e}"),
                TEXT,
            );
            c.fit(
                26.,
                y + 20.,
                310.,
                13.,
                &format!(
                    "Очередь  {}     В работе  {}     Сборка  {:.1} мс",
                    stream.waiting,
                    stream.inflight(),
                    stream.generation
                ),
                MUTED,
            );
            y += 51.;
        }
        if self.groups[2] != 0 {
            c.fit(
                26.,
                y,
                310.,
                13.5,
                &format!("Мир  {}    ·    {}", stream.seed, VIEWS[sky.view as usize]),
                TEXT,
            );
            c.text(
                26.,
                y + 20.,
                13.,
                &format!("X  {:.1}       Y  {:.1}       Z  {:.1}", p.x, p.y, p.z),
                MUTED,
            );
            y += 51.;
        }
        if self.groups[3] != 0 {
            let m = (sky.day.rem_euclid(1.) * 1440.) as i32;
            c.fit(
                26.,
                y,
                310.,
                13.5,
                &format!(
                    "День {}    {:02}:{:02}     {}     Ветер ×{:.1}    {:.1} °C",
                    sky.season().floor(),
                    m / 60,
                    m % 60,
                    if sky.cycle.auto {
                        WEATHER[sky.weather_fx.mode]
                    } else {
                        WEATHER[sky.weather as usize]
                    },
                    sky.wind,
                    sky.temperature
                ),
                TEXT,
            );
            c.fit(
                26.,
                y + 20.,
                310.,
                13.,
                &format!(
                    "{}    ·    DOF {}    ·    F5 Инструменты",
                    SCALING[cfg[3] as usize], ON[sky.dof as usize]
                ),
                MUTED,
            );
        }
    }
    pub unsafe fn update<G: Project>(
        &mut self,
        c: &mut Canvas,
        tag: &str,
        h: isize,
        sky: &mut sky::Sky,
        pos: &mut Vec3,
        ang: &mut Vec3,
        home: &mut Vec3,
        ori: Vec3,
        world: &mut world::World<G>,
        s: &mut stream::Stream,
        dt: f32,
        cfg: &mut Config,
        bytes: u64,
        sz: (u32, u32),
        failed: bool,
        fov: f32,
    ) -> bool {
        let w = &mut self.input;
        if h != 0 {
            w.begin(h, dt)
        } else {
            w.dt = 1.
        }
        if let Some(f) = self.world_replay {
            w.keys.clear();
            w.dt = 1. / 15.;
            self.menu.worlds.input.clear();
            let point = match f {
                // Second run: resume the last world, load a named slot and
                // create another independent world with that same seed.
                310 => {
                    assert_eq!(s.seed, 98765);
                    Some((145., 337.))
                }
                348 | 408 => {
                    w.keys.push(27);
                    None
                }
                352 | 412 => Some((140., 453.)),
                370 => Some((145., 449.)),
                390 => Some((138., 318.)),
                398 => {
                    assert_eq!(self.menu.worlds.active.as_ref().unwrap().name, "У камня");
                    None
                }
                435 => Some((145., 393.)),
                440 => {
                    self.menu.worlds.input = "Остров".into();
                    None
                }
                442 => {
                    w.keys.push(9);
                    None
                }
                444 => {
                    self.menu.worlds.input = "98765".into();
                    None
                }
                450 => {
                    w.keys.push(13);
                    None
                }
                534 => {
                    assert_eq!(self.menu.worlds.active.as_ref().unwrap().world, "Остров");
                    None
                }
                66 => Some((155., 367.)),
                68 => {
                    self.menu.worlds.input = "Тихая долина".into();
                    None
                }
                70 => {
                    w.keys.push(9);
                    None
                }
                72 => {
                    self.menu.worlds.input = "98765".into();
                    None
                }
                89 | 178 => {
                    w.keys.push(13);
                    None
                }
                152 => {
                    w.keys.push(27);
                    None
                }
                156 => Some((148., 341.)),
                159 => {
                    self.menu.worlds.input = "У камня".into();
                    None
                }
                187 => Some((136., 453.)),
                205 => Some((136., 337.)),
                235 => {
                    assert!(self.menu.page == Page::Play && s.seed == 98765);
                    assert!(self
                        .menu
                        .worlds
                        .slots
                        .as_ref()
                        .unwrap()
                        .iter()
                        .any(|a| a.name == "У камня"));
                    None
                }
                _ => None,
            };
            w.click = point.is_some();
            (w.x, w.y) = point.unwrap_or((0., 0.));
        }
        // Deterministic offscreen input for the F5 regression reel (16:9).
        if let Some(f) = self.tour {
            w.dt = 1. / 30.;
            w.keys.clear();
            w.click = false;
            match f {
                18 | 84 | 235 => w.keys.push(116),
                70 => w.keys.push(27),
                25 | 27 | 29 | 43 | 91 | 95 | 104 | 107 | 110 | 125 | 252 | 255 | 263 => {
                    let (x, y) = match f {
                        29 => (1190., 108.),
                        43 => (1018., 553.),
                        25 | 91 | 95 => (996., 108.),
                        27 => (1244., 108.),
                        125 => (1010., 486.),
                        252 | 255 => (1150., 445.),
                        263 => (1160., 526.),
                        _ => (1215., 445.),
                    };
                    w.x = x;
                    w.y = y;
                    w.click = true;
                }
                26 => assert_eq!(self.tab, 6),
                28 => assert_eq!(self.tab, 0),
                31 => w.keys.push(39),
                33 => assert_eq!(self.tab, 3),
                35 => w.keys.push(37),
                48 => assert!(self.detached.is_some() && !self.panel),
                71 => assert!(self.detached.is_none() && self.menu.page == Page::Play),
                98 => assert_eq!(self.tab, 0),
                112 => assert!(self.panel && self.site_page == 3),
                126 => assert!(self.site == 18 && !self.panel),
                264 => assert!(self.site == 9 && !self.panel),
                _ => {}
            }
        }
        if let Some(f) = self.replay {
            w.dt = 1. / 60.;
            w.click = false;
            w.keys.clear();
            let point = match f {
                18 => Some((157., 433.)),
                50 => Some((902., 349.)),
                65 => Some((902., 455.)),
                69 => Some((150., 341.)), // Graphics with FSR selected
                71 => Some((902., 441.)), // Bloom
                77 => Some((902., 478.)), // Off
                82 => Some((960., 640.)), // Apply (16:9 settings layout)
                101 => Some((150., 367.)),
                133 | 136 | 139 => Some((996., 108.)),
                144 => Some((1198., 260.)),
                158 => Some((1198., 363.)),
                _ => None,
            };
            if let Some((x, y)) = point {
                w.x = x;
                w.y = y;
                w.click = true
            }
            if f == 105 {
                w.keys.push(114)
            }
            if f == 108 || f == 169 {
                w.keys.push(116)
            }
            if f == 172 {
                w.keys.push(27)
            }
            if f == 75 {
                assert_eq!(self.menu.draft[3], 2)
            }
            if f == 80 {
                assert_eq!((self.menu.draft[7], self.menu.draft[15]), (1, 0));
            }
            if f == 104 {
                assert_eq!((cfg[7], cfg[15]), (1, 0));
                assert!(self.menu.page == Page::Play)
            }
            if f == 167 {
                assert!(self.visible && self.panel && cfg[3] == 2 && !failed)
            }
            if f == 178 {
                assert!(self.menu.paused())
            }
        }
        if self.replay == Some(137) {
            assert!(self.visible && self.panel)
        }
        if cfg[17] == 0 {
            w.dt = 1.
        }
        let can_shoot = h != 0 && self.menu.page == Page::Play && !self.panel && !self.transition;
        if self.photo.update(c, w, sky, pos, ang, cfg, fov, can_shoot) {
            return false;
        }
        if w.tap(27) && w.cancel() {
            w.keys.clear()
        }
        if w.tap(114) && self.menu.page == Page::Play {
            self.clean = None;
            self.visible = !self.visible
        }
        if w.tap(116) && self.menu.page == Page::Play {
            self.clean = None;
            self.panel = !self.panel;
            w.reset()
        }
        if self.menu.page == Page::Play
            && ((w.tap(119) && !platform::key(h, 16)) || (w.tap(27) && self.clean.is_some()))
        {
            if let Some((hud, panel)) = self.clean.take() {
                self.visible = hud;
                self.panel = panel
            } else {
                self.clean = Some((self.visible, self.panel));
                self.panel = false;
                self.visible = false
            }
            w.reset()
        }
        if w.tap(27) && self.menu.page == Page::Play {
            if self.panel {
                self.panel = false;
                w.reset()
            } else if let Some(saved) = self.detached.take() {
                (*pos, *ang) = saved;
                self.transition = true;
                w.reset()
            } else {
                self.menu.change(w, Page::Pause)
            }
        }
        let mut visit = None;
        let mut new_seed = None;
        if self.menu.page != Page::Play {
            self.slide = 0.;
            let place = match tag {
                "ridge" => "Горный склон",
                "lake" => "У озера",
                _ => "Лиственный лес",
            };
            if self.menu.paint(c, w, h, cfg, s.seed, place) {
                return true;
            }
            w.finish(c);
        } else {
            if w.tap(115) {
                sky.view = (sky.view + 1) % 8
            }
            if !self.panel {
                if !self.controlled && w.tap(32) {
                    let running = sky.cycle.speed > 0.;
                    sky.cycle.speed = 0.;
                    sky.rate = if sky.rate == 0. && !running {
                        G::ENVIRONMENT.rate
                    } else {
                        0.
                    }
                }
                sky.day += (platform::key(h, 50) as i32 - platform::key(h, 49) as i32) as f64
                    * dt as f64
                    * 0.22;
                if w.tap(51) {
                    sky.cycle.auto = false;
                    sky.weather = (sky.weather + 1) % 15
                }
                if w.tap(52) {
                    sky.cycle.seek(sky.day, sky.season() + 91.)
                }
                if w.tap(53) {
                    sky.wind = (sky.wind + 0.5) % 3.
                }
                if w.tap(54) && cfg[3] == 0 {
                    cfg[6] ^= 1
                }
                if w.tap(55) {
                    cfg[7] ^= 1
                }
                if w.tap(78) {
                    new_seed = Some((s.seed + 1) % 2000000001)
                }
                if w.tap(82) {
                    visit = Some(0)
                }
                if w.tap(84) {
                    visit = Some((self.site + 1) % G::SITES.max(1))
                }
            }
            self.slide =
                (self.slide + if self.panel { w.dt * 4.8 } else { -w.dt * 5.6 }).clamp(0., 1.);
            if self.slide > 0. {
                let width = c.width * 0.25;
                let panel = c.width - width;
                let x = panel + width * 0.075;
                let span = width * 0.85;
                let ease = self.slide * self.slide * (3. - 2. * self.slide);
                c.shift = width * (1. - ease);
                c.grad(
                    [panel - 23., 0., 23., 720.],
                    fade(TEAL, 0.),
                    fade(TEAL, 0.42),
                );
                c.grad([panel, 0., width, 720.], fade(TEAL, 0.93), TEAL);
                c.rect([panel, 0., 1., 720.], fade(GOLD, 0.42));
                c.fit(x, 49., span - 55., -27., "Инструменты", GOLD);
                if !self.panel {
                    w.reset()
                }
                if w.action(c, 1, x + span - 35., 49., 35., 16., "F5  ×", false) {
                    self.panel = false
                }
                c.rect([x, 82., span, 1.], fade(GOLD, 0.34));
                if w.tool_tabs(c, x, span, &mut self.tab) {
                    self.message.clear();
                }
                let label = |c: &mut Canvas, y, t: &str| c.fit(x, y, span, 12., t, GOLD);
                let info = |c: &mut Canvas, y, t: &str| c.fit(x, y, span, 13.5, t, MUTED);
                macro_rules! field {
                    ($id:expr,$y:expr,$t:expr,$list:expr,$val:expr) => {{
                        c.fit(x, $y, span * 0.42, 14., $t, TEXT);
                        w.list(
                            c,
                            $id,
                            [x + span * 0.45, $y - 17., span * 0.55, 34.],
                            $list,
                            $val,
                        )
                    }};
                }
                macro_rules! slider {
                    ($id:expr,$y:expr,$t:expr,$v:expr,$min:expr,$max:expr,$suffix:expr) => {{
                        c.fit(x, $y, span * 0.38, 14., $t, TEXT);
                        w.slider(
                            c,
                            $id,
                            [x + span * 0.40, $y - 18., span * 0.60, 36.],
                            $v,
                            $min,
                            $max,
                            $suffix,
                        )
                    }};
                }
                match self.tab {
                    6 => {
                        use crate::ecs::DebugCommand::*;
                        if let Some(stats) = &self.ecs {
                            label(
                                c,
                                160.,
                                &format!(
                                    "ECS   /   {}    {:.1} мкс",
                                    if stats.workers == 0 {
                                        "Serial"
                                    } else {
                                        "Parallel"
                                    },
                                    stats.schedule_us
                                ),
                            );
                            info(
                                c,
                                185.,
                                &format!(
                                    "Активно {}    Спят {}    Всего {}",
                                    stats.active,
                                    stats.entities as usize - stats.active,
                                    stats.entities
                                ),
                            );
                            info(
                                c,
                                207.,
                                &format!(
                                    "Создано {}   Удалено {}   Отказы {}",
                                    stats.created, stats.removed, stats.rejected
                                ),
                            );
                            info(
                                c,
                                229.,
                                &format!(
                                    "Типы {}   Архетипы {}   Потоки {}",
                                    stats.component_types, stats.archetypes, stats.workers
                                ),
                            );
                            for (i, (name, time)) in stats.systems.iter().take(6).enumerate() {
                                info(
                                    c,
                                    254. + i as f32 * 20.,
                                    &format!("{name}    {time:.1} мкс"),
                                );
                            }
                            let n = stats.actors.len();
                            self.ecs_row = self.ecs_row.min(n.saturating_sub(1));
                            if w.action(c, 31, x, 393., 32., 18., "<", false) {
                                self.ecs_row = self.ecs_row.saturating_sub(1);
                            }
                            if w.action(c, 32, x + span - 24., 393., 24., 18., ">", false)
                                && self.ecs_row + 1 < n
                            {
                                self.ecs_row += 1;
                            }
                            c.fit(
                                x + 40.,
                                393.,
                                span - 80.,
                                14.,
                                &format!("Актёр   {} / {}", (self.ecs_row + 1).min(n), n),
                                GOLD,
                            );
                            for (i, r) in stats.actors.iter().skip(self.ecs_row).take(4).enumerate()
                            {
                                let p = r.position;
                                c.fit(
                                    x,
                                    427. + 21. * i as f32,
                                    span,
                                    13.,
                                    &format!(
                                        "#{}  {}  {:.1}  {:.1}  {:.1}",
                                        r.id.0, r.state, p.x, p.y, p.z
                                    ),
                                    if i == 0 { GOLD } else { TEXT },
                                );
                            }
                            if let Some(r) = stats.actors.get(self.ecs_row) {
                                for (i, group) in r.components.chunks(4).enumerate() {
                                    info(c, 519. + 19. * i as f32, &group.join("  "));
                                }
                                if !r.local {
                                    if w.action(
                                        c,
                                        33,
                                        x,
                                        595.,
                                        span * 0.49,
                                        15.,
                                        if r.active {
                                            "Отключить"
                                        } else {
                                            "Включить"
                                        },
                                        false,
                                    ) {
                                        self.ecs_command = Some(Toggle(r.id));
                                    }
                                    if w.action(
                                        c,
                                        34,
                                        x + span * 0.54,
                                        595.,
                                        span * 0.46,
                                        15.,
                                        "Удалить",
                                        false,
                                    ) {
                                        self.ecs_command = Some(Remove(r.id));
                                    }
                                }
                            }
                            if w.action(c, 35, x, 640., span * 0.49, 15., "+ Актёр", true) {
                                self.ecs_command = Some(Spawn);
                                self.ecs_row = n;
                            }
                            if w.action(
                                c,
                                36,
                                x + span * 0.54,
                                640.,
                                span * 0.46,
                                15.,
                                "Очистить",
                                false,
                            ) {
                                self.ecs_command = Some(Clear);
                                self.ecs_row = 0;
                            }
                        } else {
                            info(c, 198., "ECS отключена или нет актора");
                        }
                    }
                    5 => {
                        let style = &mut self.lighting;
                        field!(
                            8,
                            166.,
                            "Освещение",
                            &["Исходное", "Мягкое", "Детальное"],
                            &mut style.preset
                        );
                        for (i, title) in [
                            "Солнце",
                            "Небо",
                            "Отражение",
                            "Облачность",
                            "Тени облаков",
                            "Туман",
                            "Насыщенность",
                            "Экспозиция",
                        ]
                        .iter()
                        .enumerate()
                        {
                            slider!(
                                9 + i,
                                210. + i as f32 * 43.,
                                title,
                                &mut style.controls[i],
                                0,
                                200,
                                "%"
                            );
                        }
                        let path = menu::path().with_file_name("light-v1.cfg");
                        if w.action(c, 17, x, 555., span, -17., "Сохранить профиль", true)
                        {
                            self.message = if style.save(&path).is_ok() {
                                "Профиль сохранён"
                            } else {
                                "Ошибка записи"
                            }
                            .into();
                        }
                        if w.action(
                            c,
                            18,
                            x,
                            602.,
                            span,
                            -17.,
                            "Вернуть настройки проекта",
                            false,
                        ) {
                            *style = G::LIGHTING;
                            self.message.clear();
                        }
                        info(c, 645., &self.message);
                    }
                    4 => {
                        let date = sky.season();
                        let mut index =
                            ((date * 365. / crate::climate::YEAR).floor() as usize + 78) % 365;
                        let mut month = 0;
                        for len in [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
                            if index < len {
                                break;
                            }
                            index -= len;
                            month += 1;
                        }
                        label(
                            c,
                            156.,
                            &format!(
                                "{:02}.{:02}   ·   СВЕТОВОЙ ДЕНЬ {:.1} Ч",
                                index + 1,
                                month + 1,
                                sky.cycle.daylight
                            ),
                        );
                        let mut day = (date * 10.).round() as u32;
                        let old = day;
                        slider!(8, 190., "День года", &mut day, 0, 3652, "day");
                        if day != old {
                            sky.cycle.seek(sky.day, day as f64 / 10.);
                        }
                        for (i, title) in ["Весна", "Лето", "Осень", "Зима"].iter().enumerate()
                        {
                            if w.action(
                                c,
                                9 + i,
                                x + i as f32 * span * 0.25,
                                226.,
                                span * 0.24,
                                -15.,
                                title,
                                false,
                            ) {
                                sky.cycle.seek(sky.day, [25., 104., 202., 287.][i])
                            }
                        }
                        let mut speed = sky.cycle.speed as u32;
                        slider!(13, 265., "Дней в сек.", &mut speed, 0, 45, "");
                        if speed != sky.cycle.speed as u32 {
                            sky.cycle.speed = speed as f64;
                            sky.rate = 0.;
                        }
                        let stopped = sky.rate == 0. && sky.cycle.speed == 0.;
                        if w.action(
                            c,
                            14,
                            x,
                            301.,
                            span,
                            -16.,
                            if stopped {
                                "Запустить часы"
                            } else {
                                "Остановить время"
                            },
                            true,
                        ) {
                            sky.cycle.speed = 0.;
                            sky.rate = if stopped { G::ENVIRONMENT.rate } else { 0. };
                        }
                        let mut weather = if sky.cycle.auto {
                            15
                        } else {
                            sky.weather as u32
                        };
                        field!(15, 347., "Погода", &WEATHER, &mut weather);
                        sky.weather = weather.min(14) as i32;
                        sky.cycle.auto = weather == 15;
                        let mut strength = (sky.cycle.intensity * 100.).round() as u32;
                        slider!(16, 390., "Осадки", &mut strength, 0, 100, "%");
                        sky.cycle.intensity = strength as f32 / 100.;
                        let mut bias = (sky.temperature_bias + 40.) as u32;
                        slider!(17, 432., "Поправка °C", &mut bias, 0, 80, "°C");
                        sky.temperature_bias = bias as f32 - 40.;
                        info(
                            c,
                            474.,
                            &format!(
                                "Долина {:+.1} °C    Влажность {:.0}%",
                                sky.temperature,
                                sky.cycle.humidity * 100.
                            ),
                        );
                        info(
                            c,
                            502.,
                            &format!(
                                "Снег   {:.0}% внизу   ·   {:.0}% на 180 м",
                                sky.cycle.cover.x * 100.,
                                sky.cycle.cover.w * 100.
                            ),
                        );
                        info(
                            c,
                            530.,
                            &format!(
                                "Снеговая линия   {}{:.0} м",
                                if sky.cycle.line >= 180. { "> " } else { "" },
                                sky.cycle.line
                            ),
                        );
                        let mut view = sky.view as u32;
                        field!(18, 574., "Режим F4", &VIEWS, &mut view);
                        sky.view = view as i32;
                        if w.action(c, 19, x, 623., span, -17., "Естественный климат", true)
                        {
                            sky.cycle.auto = true;
                            sky.cycle.intensity = 1.;
                            sky.temperature_bias = 0.;
                            sky.cycle.clear();
                            sky.cycle.speed = 0.;
                            sky.view = 0;
                            sky.wind = G::ENVIRONMENT.wind;
                            sky.rate = G::ENVIRONMENT.rate;
                        }
                    }

                    0 => {
                        label(c, 164., "ГЕНЕРАЦИЯ МИРА");
                        w.number(c, 8, [x, 184., span * 0.51, 36.], &mut self.fields[0]);
                        for (i, sign) in ["−1", "+1"].iter().enumerate() {
                            if w.action(
                                c,
                                9 + i,
                                x + span * (0.555 + 0.21 * i as f32),
                                202.,
                                span * 0.16,
                                17.,
                                sign,
                                false,
                            ) {
                                self.fields[0] = (self.fields[0]
                                    .parse::<i64>()
                                    .unwrap_or(s.seed as i64)
                                    .clamp(0, 2000000000)
                                    + 2 * i as i64
                                    - 1)
                                .clamp(0, 2000000000)
                                .to_string()
                            }
                        }
                        if w.action(c, 11, x, 251., span, -19., "Создать мир", true) {
                            new_seed = self.fields[0]
                                .parse::<i32>()
                                .ok()
                                .filter(|n| (0..=2000000000).contains(n));
                            if new_seed.is_none() {
                                self.message = "Seed от 0 до 2 000 000 000".into()
                            }
                        }
                        label(c, 302., "КООРДИНАТЫ НА ПОВЕРХНОСТИ");
                        for i in 0..2 {
                            let left = x + i as f32 * span * 0.52;
                            c.text(left, 342., 14., ["X", "Z"][i], MUTED);
                            w.number(
                                c,
                                12 + i,
                                [left + 16., 324., span * 0.47 - 16., 36.],
                                &mut self.fields[i + 1],
                            );
                        }
                        if w.action(c, 14, x, 391., span * 0.43, -17., "Перейти", true) {
                            let get = |i: usize| {
                                self.fields[i]
                                    .parse::<f32>()
                                    .ok()
                                    .filter(|v| v.abs() <= 50000.)
                            };
                            if let (Some(a), Some(b)) = (get(1), get(2)) {
                                *pos = Vec3::new(a, world.sample_at(a, b).x.max(0.) + 4., b);
                                self.detached = None;
                                self.relocate = true;
                                self.panel = false;
                                self.transition = true;
                                self.message.clear()
                            } else {
                                self.message = "Введите координаты от −50000 до 50000".into()
                            }
                        }
                        if w.action(
                            c,
                            15,
                            x + span * 0.48,
                            391.,
                            span * 0.51,
                            -17.,
                            "От камеры",
                            false,
                        ) {
                            self.fields[1] = format!("{:.1}", pos.x);
                            self.fields[2] = format!("{:.1}", pos.z)
                        }
                        let pages = G::SITES.div_ceil(6).max(1);
                        label(
                            c,
                            447.,
                            &format!("ТОЧКИ   {}/{}", self.site_page + 1, pages),
                        );
                        for j in 0..2 {
                            if w.action(
                                c,
                                23 + j,
                                x + span * (0.54 + j as f32 * 0.25),
                                445.,
                                span * 0.20,
                                -15.,
                                ["Назад", "Далее"][j],
                                false,
                            ) {
                                self.site_page =
                                    (self.site_page + if j == 0 { pages - 1 } else { 1 }) % pages;
                            }
                        }
                        for (slot, t) in G::SITE_NAMES
                            .iter()
                            .take(G::SITES)
                            .skip(self.site_page * 6)
                            .take(6)
                            .enumerate()
                        {
                            let i = self.site_page * 6 + slot;
                            if w.action(
                                c,
                                16 + slot,
                                x + (slot % 2) as f32 * span * 0.52,
                                486. + (slot / 2) as f32 * 40.,
                                span * 0.46,
                                -16.,
                                t,
                                i == self.site,
                            ) {
                                visit = Some(i)
                            }
                        }
                        info(c, 613., &self.message);
                    }
                    1 => {
                        label(c, 165., "СОЛНЦЕ И ЛУНА");
                        let m = (sky.day.rem_euclid(1.) * 1440.) as u32;
                        let mut v = m;
                        slider!(
                            8,
                            206.,
                            &format!("{:02}:{:02}", m / 60, m % 60),
                            &mut v,
                            0,
                            1439,
                            ""
                        );
                        if v != m {
                            sky.day = sky.day.floor() + v as f64 / 1440.
                        }
                        for (i, hour) in [6, 12, 18, 23].iter().enumerate() {
                            if w.action(
                                c,
                                9 + i,
                                x + span * 0.255 * i as f32,
                                252.,
                                span * 0.21,
                                15.,
                                &format!("{hour:02}:00"),
                                false,
                            ) {
                                sky.day = sky.day.floor() + *hour as f64 / 24.
                            }
                        }
                        let mut day = sky.season().floor().min(364.) as u32;
                        let old = day;
                        slider!(13, 302., "День года", &mut day, 0, 364, "");
                        if old != day {
                            sky.cycle.seek(sky.day, day as f64 + sky.day.rem_euclid(1.))
                        }
                        let mut rate = (sky.rate / G::ENVIRONMENT.rate.max(1e-10)).round() as u32;
                        slider!(14, 354., "Время", &mut rate, 0, 120, "×");
                        sky.rate = G::ENVIRONMENT.rate * rate as f64;
                        if w.action(c, 15, x, 408., span, -18., "Следующий сезон", true)
                        {
                            sky.cycle.seek(sky.day, sky.season() + 91.)
                        }
                        label(c, 456., "ПОГОДА");
                        let mut weather = if sky.cycle.auto {
                            15
                        } else {
                            sky.weather as u32
                        };
                        field!(16, 492., "Состояние", &WEATHER, &mut weather);
                        sky.weather = weather.min(14) as i32;
                        sky.cycle.auto = weather == 15;
                        let mut wind = (sky.wind * 100.).round() as u32;
                        slider!(17, 535., "Ветер", &mut wind, 0, 300, "%");
                        sky.wind = wind as f32 * 0.01;
                        let mut offset = (sky.temperature_bias + 40.) as u32;
                        slider!(19, 579., "Поправка °C", &mut offset, 0, 80, "°C");
                        sky.temperature_bias = offset as f32 - 40.;
                        if w.action(c, 18, x, 618., span, -17., "Вернуть исходное время", false)
                        {
                            sky.day = G::ENVIRONMENT.day;
                            sky.cycle.offset = 0.;
                            sky.cycle.clear();
                            sky.cycle.speed = 0.;
                            sky.temperature_bias = 0.;
                            sky.rate = G::ENVIRONMENT.rate
                        }
                    }
                    2 => {
                        label(c, 165., "СВОБОДНЫЙ ПОЛЁТ");
                        slider!(8, 211., "Скорость", &mut cfg[11], 1, 120, "");
                        slider!(9, 262., "Мышь", &mut cfg[8], 10, 300, "%");
                        slider!(10, 313., "Угол обзора", &mut cfg[10], 50, 150, "%");
                        field!(11, 365., "Инверсия", &ON, &mut cfg[9]);
                        field!(12, 418., "Глубина резкости", &ON, &mut cfg[7]);
                        slider!(16, 464., "Фокус, м", &mut self.focus_m, 0, 400, "");
                        slider!(17, 507., "Сила DOF", &mut self.focus_strength, 0, 175, "%");
                        if self.controlled
                            && w.action(
                                c,
                                13,
                                x,
                                553.,
                                span * 0.43,
                                -18.,
                                if self.detached.is_some() {
                                    "К игроку"
                                } else {
                                    "В полёт"
                                },
                                true,
                            )
                        {
                            if let Some(saved) = self.detached.take() {
                                (*pos, *ang) = saved;
                                self.transition = true;
                            } else {
                                self.detached = Some((*pos, *ang));
                            }
                            self.panel = false;
                            w.reset();
                        }
                        if self.detached.is_some() {
                            if w.action(
                                c,
                                18,
                                x + span * 0.48,
                                553.,
                                span * 0.51,
                                -17.,
                                "Высадиться",
                                false,
                            ) {
                                self.detached = None;
                                self.relocate = true;
                                self.transition = true;
                                self.panel = false;
                                w.reset();
                            }
                        } else if w.action(
                            c,
                            18,
                            x + span * 0.48,
                            553.,
                            span * 0.51,
                            -17.,
                            "К точке старта",
                            false,
                        ) {
                            visit = Some(0)
                        }
                        if w.action(c, 14, x, 598., span, -18., "Чистый кадр    F8", false)
                        {
                            self.clean = Some((self.visible, true));
                            self.panel = false;
                            self.visible = false
                        }

                        info(c, 633., "WASD · Q/E высота · Esc к игроку");
                    }
                    _ => {
                        label(c, 165., "ВИЗУАЛИЗАЦИЯ");
                        let mut view = sky.view as u32;
                        field!(8, 211., "Режим F4", &VIEWS, &mut view);
                        sky.view = view as i32;
                        field!(9, 259., "Масштаб", &SCALING, &mut cfg[3]);
                        if cfg[3] == 0 {
                            field!(10, 307., "SMAA", &ON, &mut cfg[6]);
                        } else {
                            field!(
                                11,
                                307.,
                                "Режим FSR",
                                &["Качество", "Баланс", "Скорость", "Ультраскорость"],
                                &mut cfg[4]
                            );
                        }
                        field!(12, 355., "DOF", &ON, &mut cfg[7]);
                        field!(18, 398., "Bloom", &ON, &mut cfg[15]);
                        label(c, 438., "МОНИТОР    /    F3");
                        let mut hud = self.visible as u32;
                        field!(13, 473., "Показать", &ON, &mut hud);
                        self.visible = hud != 0;
                        for (i, t) in [
                            "Кадр и память",
                            "Стриминг и LOD",
                            "Мир и позиция",
                            "Погода и время",
                        ]
                        .iter()
                        .enumerate()
                        {
                            field!(14 + i, 513. + i as f32 * 40., t, &ON, &mut self.groups[i]);
                        }
                    }
                }
                c.rect([x, 655., span, 1.], fade(GOLD, 0.32));
                info(
                    c,
                    685.,
                    &format!(
                        "Мир {}    ·    X {:.0}    Y {:.0}    Z {:.0}",
                        s.seed, pos.x, pos.y, pos.z
                    ),
                );
                w.finish(c);
            }
        }
        c.shift = 0.;
        c.alpha = 1.;
        if self.menu.worlds.slots.is_some() {
            if let Some(seed) = new_seed.take() {
                self.menu.worlds.request = Some(world_menu::Request::Open(crate::SaveSlot {
                    seed,
                    world: format!("Мир {seed}"),
                    ..Default::default()
                }));
            }
        }
        if let Some(seed) = new_seed {
            *world = world::World::new(seed);
            s.reset(seed);
            *home = G::start(world, tag).0;
            self.fields[0] = seed.to_string();
            self.message.clear();
            visit = Some(0);
        }
        if let Some(i) = visit {
            self.site = i;
            self.site_page = i / 6;
            self.detached = None;
            self.relocate = true;
            self.panel = false;
            (*pos, *ang) = if i == 0 {
                (*home, ori)
            } else {
                G::visit(world, i)
            };
            self.transition = true;
        }
        if self.controlled && self.detached.is_none() && self.flying() && self.clean.is_none() {
            self.bearing_alpha =
                (self.bearing_alpha + dt * if self.compass { 4. } else { -4. }).clamp(0., 1.);
            c.alpha = self.bearing_alpha * self.bearing_alpha * (3. - 2. * self.bearing_alpha);
            if c.alpha > 0. {
                dial(c, self.heading);
            }
            if let Some((point, dx, key, text)) = self.anchor {
                let side = if dx.abs() * c.width * 0.5 > 10. || self.prompt_alpha <= 0. {
                    if dx < 0. {
                        -1.
                    } else {
                        1.
                    }
                } else {
                    self.prompt.1
                };
                self.prompt = (point, side, key, text);
            }
            self.prompt_alpha = (self.prompt_alpha
                + dt * if self.anchor.is_some() { 7. } else { -7. })
            .clamp(0., 1.);
            c.alpha = self.prompt_alpha * self.prompt_alpha * (3. - 2. * self.prompt_alpha);
            if c.alpha > 0. {
                let (xy, side, key, text) = self.prompt;
                ribbon(c, xy, side, key, text);
            }
            c.alpha = 1.;
            if !self.route.is_empty() {
                outlined(c, c.width * 0.5, 643., 17., &self.route, GOLD);
            }
            if self.visible {
                c.fit(30., 674., 820., -18., &self.status, TEXT);
            }
        } else {
            self.prompt_alpha = 0.;
        }
        if self.visible && self.menu.page == Page::Play {
            for &[x, y, d] in &self.markers {
                c.rect(
                    [c.width * x - d / 2., 720. * y - d / 2., d, d],
                    if d == 3.5 {
                        [1., 0.26, 0.16, 1.]
                    } else if d == 3. {
                        [0.36, 0.94, 0.36, 0.95]
                    } else if d == 4. {
                        [0.19, 0.96, 0.82, 1.]
                    } else if d > 3. {
                        GOLD
                    } else {
                        TEXT
                    },
                );
            }
            self.monitor(c, s, *pos, sky, bytes, sz, cfg)
        }
        if (self.transition && !self.menu.worlds.empty()) || failed {
            let t = if self.transition {
                "Загрузка мира…"
            } else {
                "FSR недоступен. Включено нативное разрешение."
            };
            let len = c.width_of(t, 16.);
            c.rect([(c.width - len) * 0.5 - 16., 650., len + 32., 44.], TEAL);
            c.text((c.width - len) * 0.5, 672., 16., t, GOLD)
        }
        false
    }
}
