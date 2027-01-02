//! Paused camera session. Keep all overrides out of persistent menu settings.
use super::{
    canvas::*,
    menu::{self, Config, ON},
    widgets::Widgets,
    *,
};
#[path = "photo_png.rs"]
mod png;
use std::{io, path::PathBuf, thread::JoinHandle};
const FILTERS: [&str; 7] = [
    "Оригинал",
    "Тёплая плёнка",
    "Прохлада",
    "Янтарь",
    "Пастель",
    "Монохром",
    "Сепия",
];
const FRAMES: [&str; 5] = [
    "Весь экран",
    "Кино  2.39:1",
    "Фото  3:2",
    "Квадрат  1:1",
    "Портрет  4:5",
];

fn gallery() -> PathBuf {
    menu::path().with_file_name("Photos")
}
fn crop((w, h): (u32, u32), aspect: u32) -> (u32, u32) {
    let ratio = match aspect {
        1 => 2.39,
        2 => 1.5,
        3 => 1.,
        4 => 0.8,
        _ => return (w, h),
    };
    (
        w.min((h as f32 * ratio).round() as u32),
        h.min((w as f32 / ratio).round() as u32),
    )
}
fn focus_m(value: u32) -> f32 {
    if value == 0 {
        0.
    } else {
        0.25 * 2f32.powf((value - 1) as f32 / 45.)
    }
}
fn season(day: f64) -> u32 {
    ((day / (crate::climate::YEAR / 4.)).floor() as u32).min(3)
}
#[derive(Clone, Copy)]
struct Controls {
    lens: u32,
    roll: u32,
    speed: u32,
    focus: u32,
    blur: u32,
    dof: u32,
    actor: u32,
    filter: u32,
    mix: u32,
    exposure: u32,
    saturation: u32,
    contrast: u32,
    bloom: u32,
    vignette: u32,
    aspect: u32,
    grid: u32,
    clock: u32,
    season: u32,
    weather: u32,
    intensity: u32,
}
impl Controls {
    fn new(sky: &sky::Sky, cfg: &Config, fov: f32, aspect: f32) -> Self {
        Self {
            lens: (18. / (aspect * (fov * 0.5).tan()))
                .round()
                .clamp(10., 200.) as u32,
            roll: 180,
            speed: 5,
            focus: 0,
            blur: 100,
            dof: cfg[7],
            actor: 1,
            filter: 0,
            mix: 100,
            exposure: 30,
            saturation: 100,
            contrast: 100,
            bloom: cfg[15],
            vignette: cfg[16] * 100,
            aspect: 0,
            grid: 0,
            clock: (sky.day.rem_euclid(1.) * 1440.).floor().min(1439.) as u32,
            season: season(sky.season()),
            weather: if sky.cycle.auto {
                15
            } else {
                sky.weather.clamp(0, 14) as u32
            },
            intensity: (sky.cycle.intensity * 100.).round().clamp(0., 200.) as u32,
        }
    }
}
struct Session {
    sky: Box<sky::Sky>,
    home: Vec3,
    angles: Vec3,
    initial: Controls,
    now: Controls,
    tab: usize,
    hidden: bool,
}
impl Session {
    fn lighting(&self, old: Controls, sky: &mut sky::Sky) -> bool {
        let v = self.now;
        let time = v.clock != old.clock;
        let date = v.season != old.season;
        if time || date {
            let day = if date {
                [25., 104., 202., 287.][v.season as usize]
            } else {
                sky.season()
            };
            if time {
                sky.day = sky.day.floor() + v.clock as f64 / 1440.;
            }
            if date {
                sky.cycle.seek(sky.day, day);
            } else {
                sky.cycle.offset = day - sky.day;
            }
        }
        let front = v.weather != old.weather || v.intensity != old.intensity;
        if front {
            sky.cycle.auto = v.weather == 15;
            sky.weather = v.weather.min(14) as i32;
            sky.cycle.intensity = v.intensity as f32 / 100.;
        }
        time || date || front
    }
}
#[derive(Default)]
pub(super) struct Photo {
    session: Option<Session>,
    pub request: bool,
    pub settle: bool,
    pub reset_history: bool,
    worker: Option<JoinHandle<io::Result<String>>>,
    message: String,
    pub replay: Option<i32>,
}
impl Photo {
    pub fn active(&self) -> bool {
        self.session.is_some()
    }
    pub fn hide_player(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.now.actor == 0)
    }
    pub fn lens(&self, aspect: f32, fov: f32) -> (f32, f32) {
        let Some(s) = &self.session else {
            return (fov, 0.);
        };
        let v = s.now;
        let angle = if v.lens == s.initial.lens {
            fov
        } else {
            2. * (18. / (aspect * v.lens as f32)).atan()
        };
        (angle, (v.roll as f32 - 180.).to_radians())
    }
    pub fn grade(&self, env: &mut [Vec4; 30], subject: Option<f32>) -> Vec4 {
        let Some(s) = &self.session else {
            return Vec4::ZERO;
        };
        let v = s.now;
        env[10].z = v.dof as f32 * v.blur as f32 / 100.;
        env[14].x *= 2f32.powf((v.exposure as f32 - 30.) / 10.);
        env[14].z = if v.focus > 0 {
            focus_m(v.focus)
        } else if v.actor != 0 {
            -subject.unwrap_or(0.)
        } else {
            0.
        };
        env[15].y = v.bloom as f32;
        env[15].z = v.vignette as f32 / 100.;
        Vec4::new(
            1. + v.filter as f32,
            v.mix as f32 / 100.,
            v.saturation as f32 / 100.,
            v.contrast as f32 / 100.,
        )
    }
    pub fn restore(&mut self, sky: &mut sky::Sky, p: &mut Vec3, a: &mut Vec3) {
        if let Some(s) = self.session.take() {
            *sky = *s.sky;
            *p = s.home;
            *a = s.angles;
            self.request = false;
            self.settle = false;
            self.reset_history = true;
        }
    }
    pub fn complete(&mut self) {
        if let Some(job) = self.worker.take() {
            match job.join() {
                Ok(Ok(name)) => self.message = format!("Сохранено в Photos  ·  {name}"),
                other => {
                    eprintln!("Photo save: {other:?}");
                    self.message = "Ошибка записи PNG. Проверьте папку Photos".into()
                }
            }
        }
    }
    pub fn save(&mut self, data: Vec<u8>, size: (u32, u32)) {
        let Some(s) = &self.session else { return };
        let area = crop(size, s.now.aspect);
        self.request = false;
        self.message = "Сохранение снимка…".into();
        match std::thread::Builder::new()
            .name("photo-png".into())
            .spawn(move || png::save(gallery(), data, size, area))
        {
            Ok(job) => self.worker = Some(job),
            Err(e) => self.message = format!("Ошибка записи  ·  {e}"),
        }
    }
    pub unsafe fn motion(
        &mut self,
        h: isize,
        dt: f32,
        p: &mut Vec3,
        a: &mut Vec3,
        delta: [i32; 2],
        cfg: &Config,
    ) {
        let Some(s) = &mut self.session else { return };
        let v = &mut s.now;
        let wheel = platform::wheel();
        if self.request || !platform::active(h) {
            return;
        }
        let zoom = (v.lens as f32 * 1.1f32.powf(wheel))
            .round()
            .clamp(10., 200.) as u32;
        self.reset_history |= v.lens != zoom;
        v.lens = zoom;
        let gain = cfg[8] as f32 * 0.00003 * (28. / v.lens as f32).min(1.);
        a.y -= delta[0] as f32 * gain;
        a.x = (a.x - delta[1] as f32 * gain * if cfg[9] == 0 { 1. } else { -1. })
            .clamp(-1.553, 1.553);
        let key = |k| platform::key(h, k) as i32 as f32;
        let rot = Mat4::from_euler(EulerRot::YXZ, a.y, a.x, (v.roll as f32 - 180.).to_radians());
        let dir =
            rot.transform_vector3(Vec3::new(key(b'D') - key(b'A'), 0., key(b'S') - key(b'W')))
                + Vec3::Y * (key(b'E') - key(b'Q'));
        let speed = v.speed as f32
            * if key(16) > 0. {
                4.
            } else if key(17) > 0. {
                0.15
            } else {
                1.
            };
        *p += dir.normalize_or_zero() * dt * speed;
    }
    pub fn update(
        &mut self,
        c: &mut Canvas,
        w: &mut Widgets,
        sky: &mut sky::Sky,
        pos: &mut Vec3,
        ang: &mut Vec3,
        cfg: &Config,
        fov: f32,
        allowed: bool,
    ) -> bool {
        if self.worker.as_ref().is_some_and(|job| job.is_finished()) {
            self.complete();
        }
        if let Some(frame) = self.replay {
            w.keys.clear();
            w.click = false;
            match frame {
                18 | 121 => w.keys.push(187),
                32 | 64 | 85 | 105 => {
                    self.complete();
                    w.keys.push(123);
                }
                40 | 76 => w.keys.push(72),
                46 => {
                    let s = self.session.as_mut().unwrap();
                    s.now.actor = 0;
                    s.now.filter = 5;
                    s.now.focus = 241;
                    s.now.blur = 135;
                    s.now.roll = 190;
                    s.now.lens = 45;
                    s.now.aspect = 3;
                    s.now.exposure = 32;
                    s.tab = 1;
                    self.reset_history = true;
                }
                77 => w.keys.push(82),
                80 => {
                    let s = self.session.as_ref().unwrap();
                    assert_eq!(*pos, s.home);
                    assert_eq!(s.now.actor, 1);
                }
                90 => {
                    let s = self.session.as_mut().unwrap();
                    s.tab = 2;
                    s.now.season = 3;
                    s.now.clock = 420;
                    s.now.weather = 12;
                    let _ = s.lighting(s.initial, sky);
                    self.settle = true;
                }
                115 => {
                    let s = self.session.as_ref().unwrap();
                    assert_eq!(sky.weather_fx.mode, 12);
                    assert_eq!(s.now.season, season(sky.season()));
                    assert_eq!(s.now.clock, (sky.day.rem_euclid(1.) * 1440.).round() as u32);
                }
                122 => assert!(!self.active()),
                _ => {}
            }
        }
        let toggle = w.tap(187) || w.tap(107);
        if !self.active() {
            if !allowed || !toggle {
                return false;
            }
            let initial = Controls::new(sky, cfg, fov, c.width / 720.);
            self.session = Some(Session {
                sky: Box::new(sky.clone()),
                home: *pos,
                angles: *ang,
                initial,
                now: initial,
                tab: 0,
                hidden: false,
            });
            sky.view = 0;
            self.message.clear();
            self.reset_history = true;
            w.reset();
        } else if toggle || w.tap(27) {
            if w.tap(27) && w.cancel() {
                return true;
            }
            self.restore(sky, pos, ang);
            w.reset();
            return true;
        }
        let s = self.session.as_mut().unwrap();
        if w.tap(72) || w.tap(119) {
            s.hidden = !s.hidden;
            w.reset()
        }
        let mut shoot = w.tap(123);
        let mut reset = w.tap(82);
        let old = s.now;
        let v = &mut s.now;
        let width = (c.width * 0.322).clamp(348., 420.).min(c.width);
        let edge = c.width - width;
        let x = edge + 24.;
        let span = width - 48.;
        let field = x + span * 0.405;
        let fw = span * 0.595;
        if !s.hidden {
            c.grad(
                [edge - 24., 0., 24., 720.],
                fade(TEAL, 0.),
                fade(TEAL, 0.75),
            );
            c.rect([edge, 0., width, 720.], TEAL);
            c.rect([edge, 0., 1., 720.], fade(GOLD, 0.48));
            c.diamond(x + 6., 42., 10., GOLD);
            c.text(x + 22., 42., -27., "Фоторежим", TEXT);
            if w.action(c, 1, x + span - 53., 42., 57., 15., "Esc  ×", false) {
                self.restore(sky, pos, ang);
                w.reset();
                return true;
            }
            c.rect([x, 75., span, 1.], fade(GOLD, 0.35));
            for (i, label) in ["Камера", "Цвет", "Мир"].iter().enumerate() {
                let left = x + span * i as f32 / 3.;
                if w.action(
                    c,
                    2 + i,
                    left + 7.,
                    102.,
                    span / 3. - 13.,
                    -18.,
                    label,
                    s.tab == i,
                ) {
                    s.tab = i;
                    w.cancel();
                }
                if s.tab == i {
                    c.rect([left, 125., span / 3. - 5., 2.], GOLD)
                }
            }
            macro_rules! field {
                ($id:expr,$name:expr,$opts:expr,$value:expr) => {{
                    let y = 162. + 42. * ($id - 10) as f32;
                    c.fit(x, y, field - x - 6., 15., $name, TEXT);
                    w.list(c, $id, [field, y - 16., fw, 32.], $opts, $value);
                }};
            }
            macro_rules! slider {
                ($id:expr,$name:expr,$value:expr,$lo:expr,$hi:expr,$fmt:expr) => {{
                    let y = 162. + 42. * ($id - 10) as f32;
                    c.fit(x, y, field - x - 6., 15., $name, TEXT);
                    w.formatted_slider(c, $id, [field, y - 17., fw, 34.], $value, $lo, $hi, $fmt);
                }};
            }
            let pct = |t: u32| format!("{t}%");
            match s.tab {
                0 => {
                    slider!(10, "Объектив", &mut v.lens, 10, 200, |n| format!(
                        "{n} мм"
                    ));
                    slider!(11, "Крен", &mut v.roll, 0, 360, |n| format!(
                        "{:+}°",
                        n as i32 - 180
                    ));
                    let mut pitch = (ang.x.to_degrees() + 89.).round() as u32;
                    let old_pitch = pitch;
                    slider!(12, "Наклон", &mut pitch, 0, 178, |n| format!(
                        "{:+}°",
                        n as i32 - 89
                    ));
                    if pitch != old_pitch {
                        ang.x = (pitch as f32 - 89.).to_radians();
                    }
                    field!(13, "Глубина резкости", &ON, &mut v.dof);
                    slider!(14, "Фокус", &mut v.focus, 0, 495, |t| if t == 0 {
                        "Авто".into()
                    } else {
                        format!("{:.1} м", focus_m(t))
                    });
                    slider!(15, "Размытие", &mut v.blur, 0, 200, pct);
                    if old.blur != v.blur || old.focus != v.focus {
                        v.dof = 1;
                    }
                    slider!(16, "Скорость", &mut v.speed, 1, 25, |n| format!(
                        "{n} м/с"
                    ));
                    field!(17, "Формат", &FRAMES, &mut v.aspect);
                    field!(18, "Сетка", &["Выкл.", "Трети", "Центр"], &mut v.grid);
                }
                1 => {
                    slider!(10, "Экспозиция", &mut v.exposure, 0, 60, |n| format!(
                        "{:+0.1} EV",
                        (n as f32 - 30.) / 10.
                    ));
                    field!(11, "Фильтр", &FILTERS, &mut v.filter);
                    slider!(12, "Сила фильтра", &mut v.mix, 0, 100, pct);
                    slider!(13, "Насыщенность", &mut v.saturation, 0, 200, pct);
                    slider!(14, "Контраст", &mut v.contrast, 50, 160, pct);
                    field!(15, "Bloom", &ON, &mut v.bloom);
                    slider!(16, "Виньетка", &mut v.vignette, 0, 300, pct);
                }
                _ => {
                    slider!(10, "Время", &mut v.clock, 0, 1439, |n| format!(
                        "{:02}:{:02}",
                        n / 60,
                        n % 60
                    ));
                    field!(
                        11,
                        "Сезон",
                        &["Весна", "Лето", "Осень", "Зима"],
                        &mut v.season
                    );
                    field!(12, "Погода", &sky::weather::NAMES, &mut v.weather);
                    slider!(13, "Интенсивность", &mut v.intensity, 0, 200, pct);
                    field!(14, "Персонаж", &["Скрыт", "В кадре"], &mut v.actor);
                    c.fit(
                        x,
                        410.,
                        span,
                        14.,
                        "После выхода восстановится игровой мир.",
                        MUTED,
                    );
                }
            }
            c.rect([x, 523., span, 1.], fade(GOLD, 0.36));
            c.fit(
                x,
                546.,
                span,
                14.,
                "ПКМ   Обзор     WASD   Полёт     Q / E   Высота",
                MUTED,
            );
            c.fit(
                x,
                568.,
                span,
                14.,
                "Колесо   Зум     Shift   Быстрее     Ctrl   Точнее",
                MUTED,
            );
            reset |= w.action(c, 22, x + 5., 602., span * 0.48, 15., "R   Сбросить", false);
            if w.action(
                c,
                23,
                x + span * 0.52,
                602.,
                span * 0.47,
                15.,
                "H   Скрыть UI",
                false,
            ) {
                s.hidden = true;
                w.reset();
            }
            c.rect([x, 625., span * 0.55, 41.], fade(GOLD, 0.13));
            shoot |= w.action(
                c,
                24,
                x + 12.,
                646.,
                span * 0.55 - 15.,
                -18.,
                "F12   Снять",
                true,
            );
            if w.action(
                c,
                25,
                x + span * 0.60,
                646.,
                span * 0.4,
                15.,
                "Папка Photos",
                false,
            ) {
                let dir = gallery();
                if fs::create_dir_all(&dir)
                    .and_then(|_| std::process::Command::new("explorer.exe").arg(dir).spawn())
                    .is_err()
                {
                    self.message = "Не удалось открыть папку".into();
                }
            }
            c.fit(
                x,
                691.,
                span,
                13.,
                if self.message.is_empty() {
                    "PNG   ·   Снимки без интерфейса"
                } else {
                    &self.message
                },
                GOLD,
            );
            w.finish(c);
        }
        self.reset_history |= old.lens != v.lens
            || old.actor != v.actor
            || old.roll != v.roll
            || old.filter != v.filter;
        if reset {
            *pos = s.home;
            *ang = s.angles;
            *sky = (*s.sky).clone();
            sky.view = 0;
            s.now = s.initial;
            self.reset_history = true;
            self.settle = false;
            w.reset();
        } else {
            self.settle |= s.lighting(old, sky);
            self.reset_history |= self.settle;
        }
        self.request |= shoot && self.worker.is_none();
        let (w, h) = crop(((c.width * 10.).round() as u32, 7200), s.now.aspect);
        let (cw, ch) = (w as f32 * 0.1, h as f32 * 0.1);
        let (dx, dy) = ((c.width - cw) * 0.5, (720. - ch) * 0.5);
        let limit = if s.hidden { c.width } else { edge };
        let black = [0., 0., 0., 1.];
        for left in [0., dx + cw] {
            c.rect([left, 0., dx.min(limit - left), 720.], black);
        }
        for top in [0., dy + ch] {
            c.rect([0., top, limit, dy], black);
        }
        if !s.hidden && s.now.grid != 0 {
            let lines: &[f32] = if s.now.grid == 1 {
                &[1. / 3., 2. / 3.]
            } else {
                &[0.5]
            };
            for &k in lines {
                let x = dx + cw * k;
                if x < limit {
                    c.rect([x, dy, 1., ch], fade(TEXT, 0.49));
                }
                c.rect([dx, dy + ch * k, cw.min(limit - dx), 1.], fade(TEXT, 0.49));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_crops() {
        assert_eq!(crop((1920, 1080), 0), (1920, 1080));
        assert_eq!(crop((1920, 1080), 1), (1920, 803));
        assert_eq!(crop((1920, 1080), 2), (1620, 1080));
        assert_eq!(crop((1920, 1080), 3), (1080, 1080));
        assert_eq!(crop((1920, 1080), 4), (864, 1080));
        assert_eq!(crop((900, 1600), 4), (900, 1125));
    }
    #[test]
    fn focus_and_restore() {
        let mut sky = sky::Sky::new(sky::Environment {
            day: 95.5,
            elapsed: 17.,
            rate: 0.1,
            wind: 1.,
            latitude: 48.,
            weather: [(0.3, 0.2); 4],
            wind_direction: [1., 0.],
            temperature: [12., 15., 104.],
            lunar_epoch: 0.,
        });
        let mut photo = Photo::default();
        let mut env = [Vec4::ONE; 30];
        assert_eq!(photo.grade(&mut env, None), Vec4::ZERO);
        assert_eq!(env, [Vec4::ONE; 30]);
        let initial = Controls::new(&sky, &menu::DEFAULT, 1., 16. / 9.);
        let original = sky.season();
        let mut session = Session {
            sky: Box::new(sky.clone()),
            home: Vec3::X,
            angles: Vec3::Y,
            initial,
            now: initial,
            tab: 0,
            hidden: false,
        };
        session.now.season = 3;
        session.now.weather = 12;
        session.now.clock = 420;
        assert!(session.lighting(initial, &mut sky));
        sky.sample_frame(0., true, true);
        assert_eq!(sky.weather_fx.travel, 0.);
        assert_eq!(sky.elapsed, 17.);
        assert_eq!(season(sky.season()), 3);
        photo.session = Some(session);
        photo.grade(&mut env, Some(3.));
        assert_eq!(env[14].z, -3.);
        let now = &mut photo.session.as_mut().unwrap().now;
        now.focus = 91;
        now.exposure = 40;
        now.actor = 0;
        photo.grade(&mut env, None);
        assert_eq!(env[14].z, 1.);
        assert_eq!(env[14].x, 2.);
        assert!(photo.hide_player());
        let (mut p, mut a) = (Vec3::ZERO, Vec3::ZERO);
        photo.restore(&mut sky, &mut p, &mut a);
        assert_eq!(
            (sky.day, sky.season(), p, a),
            (95.5, original, Vec3::X, Vec3::Y)
        );
        assert!(!photo.active() && !photo.hide_player());
    }
}
