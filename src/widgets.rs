//! Immediate controls. Pointer and keyboard share focus. Only the open list receives clicks.
use super::{canvas::*, platform};
#[derive(Default)]
pub struct Widgets {
    pub x: f32,
    pub y: f32,
    pub click: bool,
    held: bool,
    drag: usize,
    pub focus: usize,
    ids: Vec<usize>,
    pub dt: f32,
    pub keys: Vec<u8>,
    down: Vec<bool>,
    moved: bool,
    hot: Hot,
    popup: usize,
    choice: usize,
    selected: Option<(usize, usize)>,
    drop_box: Color,
    options: Vec<&'static str>,
    progress: f32,
    pub edit: usize,
    buffer: String,
}
impl Default for Hot {
    fn default() -> Self {
        Self([0.; 64])
    }
}
pub struct Hot([f32; 64]);
impl Widgets {
    pub fn tap(&self, k: u8) -> bool {
        self.keys.contains(&k)
    }
    pub fn reset(&mut self) {
        self.focus = 0;
        self.ids.clear();
        self.popup = 0;
        self.selected = None;
        self.edit = 0;
        self.drag = 0;
        self.click = false;
        self.keys.clear();
        self.hot.0.fill(0.)
    }
    pub fn cancel(&mut self) -> bool {
        if self.popup != 0 {
            self.popup = 0;
            true
        } else if self.edit != 0 {
            self.edit = 0;
            true
        } else {
            false
        }
    }
    pub unsafe fn begin(&mut self, h: isize, dt: f32) {
        self.dt = dt;
        self.down.resize(256, false);
        self.keys.clear();
        let pad = platform::pad(h);
        for k in [
            1, 8, 9, 13, 27, 37, 38, 39, 40, 114, 116, 189, 109, 190, 110, 188, 32, 115, 51, 52,
            53, 54, 55, 78, 82, 84, 119, 187, 107, 72, 123,
        ]
        .into_iter()
        .chain(48..=50)
        .chain(56..=57)
        .chain(96..=105)
        {
            let b = platform::key(h, k)
                || pad
                    & match k {
                        13 => 4096,
                        27 => 8192 | 16,
                        38 => 1,
                        40 => 2,
                        37 => 4,
                        39 => 8,
                        _ => 0,
                    }
                    != 0;
            if b && !self.down[k as usize] {
                self.keys.push(k)
            }
            self.down[k as usize] = b
        }
        let [x, y] = platform::client(h);
        self.moved = [self.x, self.y] != [x, y];
        self.x = x;
        self.y = y;
        self.click = self.tap(1);
        self.held = self.down[1];
        if !self.held {
            self.drag = 0
        }
        if self.click {
            self.edit = 0
        }
        let up = self.tap(38);
        let down = self.tap(40) || self.tap(9);
        if up || down {
            let n = if self.popup == 0 {
                self.ids.len()
            } else {
                self.options.len()
            };
            if n > 0 {
                let cur = if self.popup == 0 {
                    self.ids.iter().position(|&i| i == self.focus).unwrap_or(0)
                } else {
                    self.choice
                };
                let j = (cur + if up { n - 1 } else { 1 }) % n;
                if self.popup == 0 {
                    self.focus = self.ids[j];
                    self.edit = 0
                } else {
                    self.choice = j
                }
            }
        }
        self.ids.clear();
    }
    fn inside(&self, [x, y, w, h]: Color) -> bool {
        self.x >= x && self.x < x + w && self.y >= y && self.y < y + h
    }
    fn hit(&mut self, c: &Canvas, id: usize, mut r: Color) -> bool {
        r[0] += c.shift;
        self.ids.push(id);
        let hover = self.inside(r) && self.popup == 0;
        if self.focus == 0 || (hover && (self.moved || self.click)) {
            self.focus = id
        }
        self.hot.0[id] +=
            ((self.focus == id) as u8 as f32 - self.hot.0[id]) * (1. - (-self.dt * 22.).exp());
        self.popup == 0 && ((hover && self.click) || (self.focus == id && self.tap(13)))
    }
    pub fn tool_tabs(&mut self, c: &mut Canvas, x: f32, span: f32, active: &mut usize) -> bool {
        const NAMES: [&str; 7] = ["Мир", "Среда", "Камера", "Графика", "Сезоны", "Свет", "ECS"];
        const FONT: f32 = -16.;
        const ARROW: f32 = 24.;
        const GAP: f32 = 16.;
        const FIRST: usize = 34;
        let old = *active;
        let n = NAMES.len();
        // Keep left/right available to focused sliders and lists below the header.
        let header = self.focus == 1 || (32..FIRST + n).contains(&self.focus);
        let keys = header && self.popup == 0 && self.edit == 0;
        for (id, center, dir, key) in [
            (32, x + ARROW / 2., -1., 37),
            (33, x + span - ARROW / 2., 1., 39),
        ] {
            let hit = self.hit(c, id, [center - ARROW / 2., 89., ARROW, 38.]);
            if hit || (keys && self.tap(key)) {
                *active = (*active + if dir < 0. { n - 1 } else { 1 }) % n;
                if !hit {
                    self.focus = FIRST + *active;
                }
            }
            let hot = self.hot.0[id];
            for i in -6i32..=6 {
                let v = i as f32;
                c.diamond(
                    center + dir * (2.7 + hot - v.abs() * 0.9),
                    108. + v,
                    2.5 + hot,
                    GOLD,
                );
            }
        }
        let widths = NAMES.map(|t| c.width_of(t, FONT) + GAP);
        let available = span - 2. * ARROW;
        let range = tab_range(&widths, *active, available);
        let extra = (available - widths[range.clone()].iter().sum::<f32>()) / range.len() as f32;
        let mut left = x + ARROW;
        // Resolve clicks before painting so only one tab carries the selection marker.
        let mut centers = [0.; NAMES.len()];
        for i in range.clone() {
            let width = widths[i] + extra;
            if self.hit(c, FIRST + i, [left, 89., width, 38.]) {
                *active = i;
            }
            centers[i] = left + width / 2.;
            left += width;
        }
        for i in range {
            let id = FIRST + i;
            let color = if *active == i || self.focus == id {
                GOLD
            } else {
                TEXT
            };
            let start = centers[i] - (widths[i] - GAP) / 2.;
            c.text(start, 108., FONT, NAMES[i], color);
        }
        c.diamond(centers[*active], 130., 6., GOLD);
        old != *active
    }
    pub fn action(
        &mut self,
        c: &mut Canvas,
        id: usize,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        t: &str,
        marked: bool,
    ) -> bool {
        let click = self.hit(c, id, [x - 9., y - 19., w + 10., 38.]);
        let a = self.hot.0[id];
        c.fit(
            x + 3. * a,
            y,
            w,
            size,
            t,
            if marked || self.focus == id {
                GOLD
            } else {
                TEXT
            },
        );
        click
    }
    pub fn nav(
        &mut self,
        c: &mut Canvas,
        id: usize,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        t: &str,
        marked: bool,
    ) -> bool {
        let hit = self.hit(c, id, [x - 20., y - 23., w + 20., 46.]);
        let a = if marked { 1. } else { self.hot.0[id] };
        if a > 0.01 {
            c.rect([x - 27., y - 0.7, 15., 1.4], fade(GOLD, a));
            c.diamond(x - 5., y, 12., fade(GOLD, a));
        }
        c.fit(
            x + 16. * a,
            y,
            w - 16.,
            -size,
            t,
            if marked || self.focus == id {
                GOLD
            } else {
                TEXT
            },
        );
        hit
    }
    fn field(&mut self, c: &mut Canvas, id: usize, r: Color, t: &str, arrow: bool) -> bool {
        let [x, y, w, h] = r;
        let hit = self.hit(c, id, r);
        let a = self.hot.0[id];
        let active = self.focus == id || self.popup == id;

        c.rect(
            [x, y + h - 1., w, 1.],
            if active {
                fade(GOLD, 0.6 + 0.4 * a)
            } else {
                fade(MUTED, 0.32)
            },
        );
        c.fit(
            x + 10.,
            y + h * 0.49,
            w - if arrow { 34. } else { 18. },
            h * 0.414,
            t,
            if active { GOLD } else { TEXT },
        );
        if arrow {
            let y = y + h * 0.49;
            for i in -5i32..=5 {
                let v = i as f32;
                c.diamond(
                    x + w - 16. + v * 0.86,
                    y + (v.abs() - 2.5) * if self.popup == id { 0.78 } else { -0.78 },
                    2.4,
                    if active { GOLD } else { MUTED },
                )
            }
        }
        hit
    }
    pub fn list(
        &mut self,
        c: &mut Canvas,
        id: usize,
        r: Color,
        items: &[&'static str],
        v: &mut u32,
    ) -> bool {
        let old = *v;
        if let Some((i, j)) = self.selected {
            if i == id {
                *v = j as u32;
                self.selected = None;
            }
        }
        if self.field(c, id, r, items[*v as usize], true) {
            self.popup = id;
            self.choice = *v as usize;
            self.options = items.to_vec();
            self.progress = 0.;
            self.click = false;
            self.keys.clear()
        }
        if self.popup == id {
            self.drop_box = r;
        } else if self.focus == id && self.popup == 0 {
            let n = items.len() as u32;
            *v = (*v + n + self.tap(39) as u32 - self.tap(37) as u32) % n;
        }
        old != *v
    }
    pub fn finish(&mut self, c: &mut Canvas) {
        if self.popup == 0 {
            return;
        }
        let [x, y, w, h] = self.drop_box;
        let step = h.min(35.).min(690. / self.options.len().max(1) as f32);
        let length = step * self.options.len() as f32;
        let top = if y + h + length < 716. {
            y + h
        } else {
            (y - length).max(10.)
        };
        self.progress = (self.progress + 7.5 * self.dt).min(1.);
        let visible = length * (1. - (1. - self.progress).powi(3));
        c.rect([x, top, w, visible], [0.043, 0.145, 0.15, 0.993]);
        let mut chosen = self.tap(13);
        for (i, t) in self.options.iter().enumerate() {
            let dy = step * i as f32;
            let y = top + dy;
            let show = ((visible - dy) / step).clamp(0., 1.);
            if show <= 0. {
                continue;
            }
            if self.inside([x + c.shift, y, w, step * show]) && (self.moved || self.click) {
                self.choice = i;
                chosen |= self.click
            }
            let active = i == self.choice;
            if active {
                c.rect([x, y, w, step * show], fade(MUTED, 0.125))
            }
            c.fit(
                x + 10.,
                y + step * show * 0.5,
                w - 20.,
                step * 0.45 * show,
                t,
                if active { GOLD } else { TEXT },
            );
            c.rect(
                [x, y + step * show - 1., w, 1.],
                fade(
                    if active { GOLD } else { MUTED },
                    if active { 0.95 } else { 0.2 },
                ),
            );
        }
        if chosen {
            self.selected = Some((self.popup, self.choice))
        }
        if chosen || self.click {
            self.popup = 0;
            self.click = false
        }
    }
    pub fn slider(
        &mut self,
        c: &mut Canvas,
        id: usize,
        r: Color,
        v: &mut u32,
        min: u32,
        max: u32,
        suffix: &str,
    ) {
        self.formatted_slider(c, id, r, v, min, max, |value| {
            if suffix == "day" {
                format!("{:.1}", value as f32 / 10.)
            } else if suffix == "°C" {
                format!("{:+}°", value as i32 - 40)
            } else {
                format!("{value}{suffix}")
            }
        });
    }
    pub fn formatted_slider(
        &mut self, c: &mut Canvas, id: usize, r: Color, v: &mut u32,
        min: u32, max: u32, format: impl FnOnce(u32) -> String,
    ) {
        let [x, y, w, h] = r;
        let left = x + w * 0.32;
        let track = w * 0.64;
        if self.hit(c, id, r) && self.click {
            self.drag = id
        }
        if self.drag == id {
            *v = min
                + (((self.x - c.shift - left) / track).clamp(0., 1.) * (max - min) as f32).round()
                    as u32
        }
        if self.focus == id && self.popup == 0 {
            *v = (*v as i32 + self.tap(39) as i32 - self.tap(37) as i32)
                .clamp(min as i32, max as i32) as u32
        }
        let u = (*v - min) as f32 / (max - min) as f32;
        c.fit(
            x + 4.,
            y + h / 2.,
            w * 0.26,
            h * 0.4,
            &format(*v),
            if self.focus == id { GOLD } else { TEXT },
        );
        c.rect([left, y + h / 2. - 1.5, track, 3.], fade(MUTED, 0.41));
        c.rect([left, y + h / 2. - 1.5, u * track, 3.], GOLD);
        c.diamond(
            left + u * track,
            y + h / 2.,
            11. + 3. * self.hot.0[id],
            GOLD,
        );
    }
    pub fn number(&mut self, c: &mut Canvas, id: usize, r: Color, value: &mut String) {
        let mut text = value.clone();
        if self.edit == id {
            text = format!("{}|", self.buffer)
        }
        if self.field(c, id, r, &text, false) {
            self.edit = if self.edit == id { 0 } else { id };
            self.buffer.clear()
        }
        if self.edit == id {
            if self.tap(8) {
                self.buffer.pop();
            }
            for &k in &self.keys {
                if self.buffer.len() < 11 {
                    match k {
                        48..=57 => self.buffer.push(k as char),
                        96..=105 => self.buffer.push((k - 48) as char),
                        109 | 189 if self.buffer.is_empty() => self.buffer.push('-'),
                        188 | 190 | 110 if !self.buffer.contains('.') => self.buffer.push('.'),
                        _ => {}
                    }
                }
            }
            if !self.buffer.is_empty() {
                *value = self.buffer.clone()
            }
        }
    }
}

// Grow outwards from the selected tab. Only whole labels enter the strip.
fn tab_range(widths: &[f32], active: usize, available: f32) -> std::ops::Range<usize> {
    let mut range = active..active + 1;
    let mut room = available - widths[active];
    loop {
        let left = range.start > 0 && widths[range.start - 1] <= room;
        let right = range.end < widths.len() && widths[range.end] <= room;
        if left && (!right || active - range.start < range.end - active) {
            range.start -= 1;
            room -= widths[range.start];
        } else if right {
            room -= widths[range.end];
            range.end += 1;
        } else {
            return range;
        }
    }
}

#[test]
fn tab_strip_keeps_selection_visible() {
    let widths = [44., 60., 72., 80., 70., 48., 66.];
    assert_eq!(tab_range(&widths, 0, 220.), 0..3);
    assert_eq!(tab_range(&widths, 6, 220.), 4..7);
    for span in [80., 150., 220., 300., 500.] {
        for active in 0..widths.len() {
            let range = tab_range(&widths, active, span);
            assert!(range.contains(&active));
            assert!(widths[range].iter().sum::<f32>() <= span);
        }
    }
}
