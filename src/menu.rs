use super::{canvas::*, platform, widgets::Widgets, *};
pub type Config = [u32; 23];
// Display mode, resolution, sync, upscaler, quality, RCAS, SMAA, DOF,
// sensitivity, invert, FOV percentage, speed, FPS cap, brightness,
// sun shafts, bloom, vignette, UI motion, UI hints, weather volume.
pub const DEFAULT: Config = [
    0, 1, 0, 0, 0, 24, 1, 1, 100, 0, 100, 5, 0, 100, 1, 1, 1, 1, 1, 60, 85, 40, 65,
];
pub const CAPS: [u32; 10] = [0, 30, 45, 60, 75, 90, 120, 144, 165, 240];
pub const SIZES: [(u32, u32); 4] = [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];
pub const ON: [&str; 2] = ["Выкл.", "Вкл."];
pub const SCALING: [&str; 3] = ["Нативное", "AMD FSR 2.3.4", "AMD FSR 3.1.6"];
const TABS: [&str; 5] = ["Экран", "Графика", "Звук", "Управление", "Игровой процесс"];
pub(super) fn path() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join(std::env::current_exe().unwrap().file_stem().unwrap())
        .join("display-arq.cfg")
}
pub fn load() -> Config {
    let Ok(data) = fs::read_to_string(path()) else {
        return DEFAULT;
    };
    let mut s = DEFAULT;
    let max = [
        1, 3, 1, 2, 3, 100, 1, 1, 300, 1, 150, 120, 9, 150, 1, 1, 1, 1, 1, 100, 100, 100, 100,
    ];
    let min = [
        0, 0, 0, 0, 0, 0, 0, 0, 10, 0, 50, 1, 0, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    for (i, t) in data.split_whitespace().take(DEFAULT.len()).enumerate() {
        s[i] = t.parse().unwrap_or(s[i]).clamp(min[i], max[i])
    }
    s
}
fn save(s: Config) -> std::io::Result<()> {
    let path = path();
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, s.map(|v| v.to_string()).join(" "))
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Play,
    Home,
    Pause,
    Settings,
}
pub struct Menu {
    pub(super) worlds: world_menu::Worlds,
    pub page: Page,
    pub tab: usize,
    back: Page,
    pub draft: Config,
    pub fade: f32,
    profile: u32,
    confirm: Option<(Config, Instant)>,
    pub saved: bool,
}
impl Menu {
    pub fn new(page: Page, s: Config) -> Self {
        Self {
            page,
            worlds: Default::default(),
            back: Page::Home,
            tab: 0,
            draft: s,
            profile: if s == DEFAULT { 0 } else { 3 },
            fade: 0.,
            confirm: None,
            saved: true,
        }
    }
    pub fn title(&self) -> bool {
        self.page == Page::Home || self.page == Page::Settings && self.back == Page::Home
    }
    pub fn paused(&self) -> bool {
        self.page == Page::Pause || self.page == Page::Settings && self.back == Page::Pause
    }
    pub fn change(&mut self, w: &mut Widgets, p: Page) {
        if p == Page::Settings {
            self.back = self.page;
            self.tab = 0
        }
        self.page = p;
        self.fade = 0.;
        w.reset()
    }
    pub unsafe fn paint(
        &mut self,
        c: &mut Canvas,
        w: &mut Widgets,
        h: isize,
        s: &mut Config,
        seed: i32,
        place: &str,
    ) -> bool {
        let width = c.width;
        self.fade = if s[17] == 0 {
            1.
        } else {
            (self.fade + 4.4 * w.dt).min(1.)
        };
        let ease = 1. - (1. - self.fade).powi(3);
        let settings = self.page == Page::Settings;
        let points = [
            (0., 0.99),
            (0.2, 0.89),
            (0.34, 0.64),
            (0.59, 0.11),
            (1., 0.),
        ];
        for pair in points.windows(2) {
            let [(x, a), (end, b)] = [pair[0], pair[1]];
            c.grad(
                [x * width, 0., (end - x) * width, 720.],
                fade(TEAL, a),
                fade(TEAL, b),
            )
        }
        if settings {
            c.grad(
                [0., 0., width, 720.],
                fade(TEAL, 0.38 * ease),
                fade(TEAL, 0.88 * ease),
            )
        }
        c.alpha = ease;
        c.shift = (ease - 1.) * 56.;
        if let Some((old, start)) = self.confirm {
            c.rect([0., 0., width, 720.], TEAL);
            let x = width * 0.5 - 230.;
            let t = 15. - start.elapsed().as_secs_f32();
            c.text(x, 298., -28., "Сохранить настройки экрана?", GOLD);
            c.text(
                x,
                350.,
                17.,
                &format!("Возврат к прежним параметрам через {} с", t.ceil().max(0.)),
                TEXT,
            );
            let ok = w.action(c, 1, x, 415., 200., -23., "Сохранить", true);
            let cancel = w.action(c, 2, x + 260., 415., 200., -23., "Вернуть", false)
                || w.tap(27)
                || t <= 0.;
            if ok || cancel {
                if cancel {
                    *s = old;
                    self.draft = old;
                    platform::window(h, s[0] == 1, SIZES[s[1] as usize])
                } else {
                    self.saved = save(*s).is_ok()
                }
                self.confirm = None;
                w.reset()
            }
            return false;
        }
        if !settings && self.worlds.modal() {
            self.worlds.paint(c, w);
            return false;
        }
        if !settings {
            let paused = self.page == Page::Pause;
            if paused {
                c.logo(74., 49., 232.);
                c.text(78., 213., -51., "Пауза", TEXT)
            } else {
                c.logo(68., 79., 430.)
            }

            let managed = self.worlds.slots.is_some();
            let labels: &[&str] = match (paused, managed, self.worlds.empty()) {
                (true, true, _) => &[
                    "Продолжить",
                    "Сохранить игру",
                    "Настройки",
                    "В главное меню",
                    "На рабочий стол",
                ],
                (true, false, _) => &[
                    "Продолжить",
                    "Настройки",
                    "В главное меню",
                    "На рабочий стол",
                ],
                (false, true, true) => &["Новая игра", "Настройки", "Выйти из игры"],
                (false, true, false) => &[
                    "Продолжить",
                    "Новая игра",
                    "Загрузить игру",
                    "Настройки",
                    "Выйти из игры",
                ],
                _ => &["Играть", "Настройки", "Выйти из игры"],
            };
            for (i, &t) in labels.iter().enumerate() {
                let y = if labels.len() == 5 {
                    (if paused { 285. } else { 337. }) + 56. * i as f32
                } else {
                    (if paused { 297. } else { 367. }) + 66. * i as f32
                };
                if w.nav(c, 1 + i, 97., y, 377., 30., t, false) {
                    self.worlds.message.clear();
                    match t {
                        "Новая игра" | "Загрузить игру" | "Сохранить игру" => {
                            self.worlds.begin(w, t)
                        }
                        "Продолжить" | "Играть" => self.change(w, Page::Play),
                        "Настройки" => {
                            self.draft = *s;
                            self.profile = if *s == DEFAULT { 0 } else { 3 };
                            self.change(w, Page::Settings)
                        }
                        "В главное меню" => {
                            if managed {
                                self.worlds.request = Some(world_menu::Request::Home);
                            }
                            self.change(w, Page::Home);
                        }
                        _ => return true,
                    }
                    break;
                }
            }
            c.grad([78., 605., 384., 1.], fade(GOLD, 0.65), fade(GOLD, 0.04));
            c.diamond(90., 642., 12., GOLD);
            let label = if managed {
                self.worlds.summary()
            } else {
                format!("{place}    ·    Мир {seed}")
            };
            c.fit(115., 642., 400., 16., &label, TEXT);
            c.fit(81., 677., 435., 15., &self.worlds.message, GOLD);
            if paused && w.tap(27) {
                self.change(w, Page::Play)
            }
            return false;
        }
        c.logo(74., 49., 232.);
        c.text(75., 205., -35., "Настройки", GOLD);
        let rail = width * 0.26;
        for (i, t) in TABS.iter().enumerate() {
            if w.nav(
                c,
                i + 1,
                94.,
                285. + 56. * i as f32,
                rail - 103.,
                24.,
                t,
                i == self.tab,
            ) {
                self.tab = i;
            }
        }
        c.rect([75., 604., rail - 95., 1.], fade(GOLD, 0.32));
        if w.action(c, 6, 75., 640., rail - 80., -20., "По умолчанию", false) {
            self.draft = DEFAULT;
            self.profile = 0
        }
        let wide = (width - rail - 56.).min(488.);
        let x = (width + rail - wide) * 0.5;
        let fw = wide * 0.445;
        let field = x + wide - fw;
        c.fit(
            x,
            98.,
            if self.tab < 2 { wide - fw - 85. } else { wide },
            -32.,
            TABS[self.tab],
            TEXT,
        );
        if self.tab < 2 {
            c.text(field - 82., 100., 12.5, "ПРОФИЛЬ", MUTED);
            if w.list(
                c,
                7,
                [field, 79., fw, 41.],
                &[
                    "GTX 1070 / 1080p",
                    "Качество FSR",
                    "Быстрый FSR",
                    "Пользовательский",
                ],
                &mut self.profile,
            ) && self.profile < 3
            {
                let p = self.profile;
                self.draft[..8].copy_from_slice(&DEFAULT[..8]);
                self.draft[14..17].copy_from_slice(&DEFAULT[14..17]);
                if p != 0 {
                    self.draft[3] = 2;
                    self.draft[4] = if p == 1 { 0 } else { 2 }
                }
            }
        }
        let old = self.draft;
        let d = &mut self.draft;
        let mut row = 0;
        macro_rules! field {
            ($i:expr,$title:expr,$opts:expr) => {{
                let y = 165. + row as f32 * 46.;
                row += 1;
                c.fit(x, y, wide - fw - 12., 16., $title, TEXT);
                w.list(c, 10 + $i, [field, y - 19., fw, 39.], $opts, &mut d[$i]);
            }};
        }
        macro_rules! slide {
            ($i:expr,$title:expr,$lo:expr,$hi:expr,$u:expr) => {{
                let y = 165. + row as f32 * 46.;
                row += 1;
                c.fit(x, y, wide - fw - 12., 16., $title, TEXT);
                w.slider(
                    c,
                    10 + $i,
                    [field, y - 19., fw, 39.],
                    &mut d[$i],
                    $lo,
                    $hi,
                    $u,
                );
            }};
        }
        match self.tab {
            0 => {
                field!(0, "Режим окна", &["Оконный", "Полноэкранный"]);
                if d[0] == 0 {
                    field!(
                        1,
                        "Разрешение",
                        &["1280 × 720", "1920 × 1080", "2560 × 1440", "3840 × 2160"]
                    )
                } else {
                    c.text(x, 211., 16., "Разрешение", TEXT);
                    c.text(field + 10., 211., 16., "По размеру экрана", MUTED);
                    row += 1;
                }
                field!(2, "Вертикальная синхронизация", &ON);
                field!(
                    12,
                    "Лимит FPS",
                    &[
                        "Без ограничений",
                        "30",
                        "45",
                        "60",
                        "75",
                        "90",
                        "120",
                        "144",
                        "165",
                        "240"
                    ]
                );
                field!(3, "Масштабирование", &SCALING);
                if d[3] != 0 {
                    field!(
                        4,
                        "Режим FSR",
                        &[
                            "Качество",
                            "Баланс",
                            "Производительность",
                            "Ультрапроизводительность"
                        ]
                    );
                    slide!(5, "Резкость FSR", 0, 100, "%");
                }
                slide!(13, "Яркость", 50, 150, "%");
            }
            1 => {
                field!(3, "Масштабирование", &SCALING);
                if d[3] == 0 {
                    field!(6, "Сглаживание", &["Выкл.", "SMAA"])
                } else {
                    field!(
                        4,
                        "Режим FSR",
                        &[
                            "Качество",
                            "Баланс",
                            "Производительность",
                            "Ультрапроизводительность"
                        ]
                    );
                    slide!(5, "Резкость FSR", 0, 100, "%")
                }
                field!(7, "Глубина резкости", &ON);
                slide!(10, "Поле зрения", 50, 150, "%");
                field!(14, "Лучи солнца", &ON);
                field!(15, "Свечение (Bloom)", &ON);
                field!(16, "Виньетка", &ON);
            }
            2 => {
                slide!(19, "Громкость погоды", 0, 100, "%");
                slide!(20, "Шаги и снаряжение", 0, 100, "%");
                slide!(21, "Музыка", 0, 100, "%");
                slide!(22, "Звуки окружения", 0, 100, "%");
                c.fit(
                    x,
                    408.,
                    wide,
                    15.,
                    "Громкость меняется после применения настроек.",
                    MUTED,
                );
            }
            3 => {
                slide!(8, "Чувствительность мыши", 10, 300, "%");
                field!(9, "Инверсия по вертикали", &ON);
                slide!(11, "Скорость полёта", 1, 120, " м/с");
                for (i, t) in [
                    "WASD    Движение       Пробел    Прыжок",
                    "Мышь    Обзор       Колесо    Расстояние",
                    "Shift    Бег       Ctrl    Присесть",
                    "E    Опора / взять      B    Рюкзак",
                    "L    Фонарь     K    Компас     F3 / F5    Отладка",
                    "=    Фоторежим      H    Панель      F12    Снимок",
                ]
                .iter()
                .enumerate()
                {
                    c.fit(x, 330. + i as f32 * 33., wide, 16., t, MUTED)
                }
            }
            _ => {
                field!(17, "Анимация интерфейса", &ON);
                field!(18, "Подсказки", &ON);
                slide!(10, "Поле зрения", 50, 150, "%");
                slide!(11, "Скорость полёта", 1, 120, " м/с");
                field!(7, "Глубина резкости", &ON);
            }
        }
        let _ = row;
        if old != *d {
            self.profile = 3
        }
        c.rect([x, 516., wide, 1.], fade(GOLD, 0.38));
        let hint = if self.saved && s[18] == 0 {
            ""
        } else if !self.saved {
            "Не удалось записать настройки на диск."
        } else if d[3] != 0 && self.tab < 2 {
            "FSR заменяет SMAA. Интерфейс остаётся в полном разрешении."
        } else {
            [
                "Режим окна и разрешение меняются после применения.",
                "Выберите готовый профиль или настройте графику вручную.",
                "",
                "Стрелки и крестовина перемещают фокус. Enter или A выбирают.",
                "Настройте интерфейс и свободную камеру.",
            ][self.tab]
        };
        c.fit(x, 555., wide, 15., hint, MUTED);
        let cancel = w.action(
            c,
            30,
            x + wide * 0.32,
            640.,
            wide * 0.28,
            -22.,
            "Отмена",
            false,
        ) || w.tap(27);
        let apply = w.action(
            c,
            31,
            x + wide * 0.685,
            640.,
            wide * 0.31,
            -22.,
            "Применить",
            true,
        );
        if cancel {
            self.change(w, self.back)
        } else if apply {
            let old = *s;
            *s = self.draft;
            if old[..2] != s[..2] {
                platform::window(h, s[0] != 0, SIZES[s[1] as usize]);
                self.confirm = Some((old, Instant::now()));
                w.reset()
            } else {
                self.saved = save(*s).is_ok();
                if self.saved {
                    self.change(w, self.back)
                }
            }
        }
        false
    }
}

#[test]
fn settings_keep_the_originating_camera() {
    let mut menu = Menu::new(Page::Home, DEFAULT);
    let mut w = Widgets::default();
    assert!(menu.title());
    menu.change(&mut w, Page::Settings);
    assert!(menu.title() && !menu.paused());
    menu.change(&mut w, Page::Play);
    assert!(!menu.title() && !menu.paused());
    menu.change(&mut w, Page::Pause);
    assert!(!menu.title() && menu.paused());
    menu.change(&mut w, Page::Settings);
    assert!(!menu.title() && menu.paused());
}
