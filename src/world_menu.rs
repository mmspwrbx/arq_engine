use super::{canvas::*, widgets::Widgets};
use crate::SaveSlot;

#[derive(Default, PartialEq, Clone, Copy)]
enum Form {
    #[default]
    Closed,
    New,
    Save,
    Load,
}
pub(super) enum Request {
    Open(SaveSlot),
    Save(String),
    Home,
}
#[derive(Default)]
pub(super) struct Worlds {
    pub slots: Option<Vec<SaveSlot>>,
    pub active: Option<SaveSlot>,
    pub request: Option<Request>,
    pub input: String,
    pub message: String,
    form: Form,
    name: String,
    seed: String,
    editing_seed: bool,
    page: usize,
}
impl Worlds {
    pub fn empty(&self) -> bool {
        self.slots.is_some() && self.active.is_none()
    }
    pub fn modal(&self) -> bool {
        self.form != Form::Closed
    }
    pub fn close(&mut self) {
        self.form = Form::Closed;
        self.message.clear();
    }
    pub fn summary(&self) -> String {
        self.active.as_ref().map_or_else(
            || "Создайте первый мир".into(),
            |s| format!("{}   ·   Сид {}", s.world, s.seed),
        )
    }
    pub fn begin(&mut self, w: &mut Widgets, action: &str) {
        self.message.clear();
        self.editing_seed = false;
        self.page = 0;
        self.name.clear();
        self.seed.clear();
        self.form = match action {
            "Новая игра" => Form::New,
            "Сохранить игру" => Form::Save,
            "Загрузить игру" => Form::Load,
            _ => Form::Closed,
        };
        w.reset();
    }
    pub fn paint(&mut self, c: &mut Canvas, w: &mut Widgets) {
        c.logo(74., 38., 226.);
        let loading = self.form == Form::Load;
        let new = self.form == Form::New;
        c.text(
            78.,
            196.,
            -38.,
            if loading {
                "Загрузить игру"
            } else if new {
                "Новая игра"
            } else {
                "Сохранить игру"
            },
            TEXT,
        );
        let mut cancel = w.tap(27);
        if loading {
            let slots = self.slots.as_deref().unwrap_or_default();
            let pages = slots.len().div_ceil(5).max(1);
            for (i, s) in slots.iter().skip(5 * self.page).take(5).enumerate() {
                let y = 255. + 63. * i as f32;
                if w.action(c, 10 + i, 92., y, 414., -23., &s.name, false) {
                    self.request = Some(Request::Open(s.clone()));
                }
                c.fit(
                    93.,
                    y + 23.,
                    398.,
                    14.,
                    &format!("{}    ·    Сид {}", s.world, s.seed),
                    MUTED,
                );
            }
            if pages > 1 {
                if w.action(c, 19, 92., 574., 109., 16., "Раньше", false) || w.tap(39) {
                    self.page = (self.page + 1) % pages;
                }
                c.text(
                    224.,
                    574.,
                    16.,
                    &format!("{} / {}", self.page + 1, pages),
                    GOLD,
                );
                if w.action(c, 20, 325., 574., 125., 16., "Позже", false) || w.tap(37) {
                    self.page = (self.page + pages - 1) % pages;
                }
            }
            cancel |= w.action(c, 23, 92., 653., 144., -22., "Назад", false);
        } else {
            if new && (w.tap(9) || w.tap(38) || w.tap(40)) {
                self.editing_seed = !self.editing_seed;
                w.focus = 0;
            }
            for (i, label) in [
                if new {
                    "Название мира"
                } else {
                    "Название сохранения"
                },
                "Сид мира",
            ]
            .iter()
            .take(if new { 2 } else { 1 })
            .enumerate()
            {
                let y = 282. + 95. * i as f32;
                if w.click
                    && (80.0..504.).contains(&(w.x - c.shift))
                    && (y - 24.0..y + 24.).contains(&w.y)
                {
                    self.editing_seed = i == 1;
                    w.focus = 0;
                }
                let active = self.editing_seed == (i == 1);
                c.text(82., y - 36., 15., label, if active { GOLD } else { MUTED });
                c.rect([80., y - 22., 424., 46.], fade(TEAL, 0.68));
                c.rect(
                    [80., y + 23., 424., 1.],
                    if active { GOLD } else { fade(TEXT, 0.35) },
                );
                let value = if i == 0 {
                    &mut self.name
                } else {
                    &mut self.seed
                };
                if active {
                    for ch in self.input.chars() {
                        if ch == '\u{8}' {
                            value.pop();
                        } else if i == 1 && ch.is_ascii_digit() && value.len() < 10 {
                            value.push(ch)
                        } else if i == 0
                            && value.chars().count() < 32
                            && (ch.is_ascii_graphic()
                                || ch == ' '
                                || ('А'..='я').contains(&ch)
                                || matches!(ch, 'ё' | 'Ё'))
                        {
                            value.push(ch)
                        }
                    }
                }
                let hint = if i == 1 {
                    "Случайный, если оставить пустым"
                } else if new {
                    "Введите название мира"
                } else {
                    "Введите название сохранения"
                };
                let display = if value.is_empty() {
                    hint.to_string()
                } else {
                    format!("{value}{}", if active { "|" } else { "" })
                };
                c.fit(
                    94.,
                    y,
                    394.,
                    18.,
                    &display,
                    if value.is_empty() { MUTED } else { TEXT },
                );
                if active && value.is_empty() {
                    c.rect([88., y - 10., 1.4, 21.], GOLD)
                }
            }
            if !new {
                c.fit(82., 355., 410., 16., &self.summary(), MUTED);
            } else {
                c.text(
                    82.,
                    429.,
                    14.,
                    "От 0 до 2 000 000 000    ·    Tab   Сменить поле",
                    MUTED,
                );
            }
            let enter = w.tap(13);
            let submit = w.action(
                c,
                21,
                92.,
                501.,
                217.,
                -25.,
                if new {
                    "Начать игру"
                } else {
                    "Сохранить"
                },
                true,
            );
            cancel |= w.action(c, 22, 341., 501., 152., -22., "Отмена", false) && !enter;
            if !cancel && (submit || enter) {
                let name = self.name.trim().to_owned();
                if name.is_empty() {
                    self.message = "Введите название".into();
                    self.editing_seed = false;
                } else if new {
                    let seed = if self.seed.is_empty() {
                        let stamp = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default();
                        Some((stamp.as_nanos() % 2_000_000_001) as i32)
                    } else {
                        self.seed
                            .parse::<i32>()
                            .ok()
                            .filter(|s| (0..=2_000_000_000).contains(s))
                    };
                    if let Some(seed) = seed {
                        self.request = Some(Request::Open(SaveSlot {
                            world: name,
                            seed,
                            ..Default::default()
                        }))
                    } else {
                        self.message = "Сид вне допустимого диапазона".into();
                        self.editing_seed = true;
                    }
                } else {
                    self.request = Some(Request::Save(name))
                }
            }
        }
        c.fit(
            82.,
            if loading { 613. } else { 565. },
            435.,
            16.,
            &self.message,
            GOLD,
        );
        if cancel {
            self.close();
            w.reset();
        }
    }
}
