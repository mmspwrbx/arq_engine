//! Continuous front weights. Slots 0..3 retain the original CLI mapping.
use glam::{Vec3, Vec4};
pub const FALL: usize = 2;
pub const COUNT: usize = 15;
pub const NAMES: [&str; 16] = [
    "Ясно",
    "Пасмурно",
    "По температуре",
    "Туман",
    "Переменная облачность",
    "Сильный ветер",
    "Морось",
    "Дождь",
    "Ливень",
    "Гроза",
    "Град",
    "Мокрый снег",
    "Снегопад",
    "Метель",
    "Грибной дождь",
    "Авто",
];
pub type Profiles = [[f32; 8]; COUNT];
#[derive(Clone)]
pub struct Front {
    pub profiles: Option<&'static Profiles>,
    pub mode: usize,
    pub altitude: f32,
    pub forward: glam::Vec2,
    pub air: Vec4,
    pub fall: Vec4,
    pub wind: f32,
    pub travel: f32,
    pub rain_time: f32,
    pub squall: f32,
    pub bolt: Vec4,
    pub flash_number: u32,
    cooldown: f32,
    age: f32,
}
impl Default for Front {
    fn default() -> Self {
        Self {
            profiles: None,
            mode: 0,
            altitude: 0.,
            forward: glam::Vec2::Y,
            air: Vec4::ZERO,
            fall: Vec4::ZERO,
            wind: 0.,
            travel: 0.,
            rain_time: 0.,
            squall: 0.,
            bolt: Vec4::ZERO,
            flash_number: 0,
            cooldown: 2.5,
            age: 10.,
        }
    }
}
fn blend(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
impl Front {
    pub fn step(
        &mut self,
        dt: f32,
        sky: &super::Environment,
        cycle: &crate::climate::Cycle,
        sample: crate::climate::Sample,
        manual: i32,
        temp: f32,
        day: f32,
        night: f32,
        time: f32,
        wind: f32,
    ) {
        self.sample(dt, sky, cycle, sample, manual, temp, day, night, time, wind, false);
    }
    pub(super) fn sample(
        &mut self,
        dt: f32,
        sky: &super::Environment,
        cycle: &crate::climate::Cycle,
        sample: crate::climate::Sample,
        manual: i32,
        temp: f32,
        day: f32,
        night: f32,
        time: f32,
        wind: f32,
        settle: bool,
    ) {
        let local = temp - cycle.config.lapse * self.altitude;
        let event = (day * 365. / crate::climate::YEAR as f32).floor() as i32;
        let chance = (crate::world::hash(event, cycle.seed, 449) % 1000) as f32 / 1000.;
        let wet = sample.rain;
        self.mode = if !cycle.auto {
            manual.clamp(0, COUNT as i32 - 1) as usize
        } else if wet > 0.025 {
            if local < -0.8 {
                if wet > 0.51 {
                    13
                } else {
                    12
                }
            } else if local < 1.6 {
                11
            } else if wet > 0.53 && chance < 0.17 {
                10
            } else if wet > 0.42 && chance < 0.5 {
                9
            } else if wet > 0.44 {
                8
            } else if chance > 0.78 && night < 0.25 {
                14
            } else if wet > 0.15 {
                7
            } else {
                6
            }
        } else if sample.wet.x > 0.21 && chance < 0.48 {
            3
        } else if chance < 0.13 {
            5
        } else if sample.cloud > 0.4 {
            1
        } else if sample.cloud > 0.23 {
            4
        } else {
            0
        };
        let (cloud, mist) = sky.weather[self.mode.min(3)];
        let mut f = self.profiles.map(|p| p[self.mode]).unwrap_or([
            cloud,
            mist,
            0.2 + 0.48 * cloud,
            0.,
            0.,
            0.,
            0.,
            0.,
        ]);
        if self.mode == FALL {
            let rain = blend(-1., 2., local);
            f[4] = rain;
            f[5] = 1. - rain;
        }
        let mut target = Vec4::new(f[4], f[5], f[6], f[7] * (1. - night));
        let strength = cycle.intensity;
        if cycle.auto {
            let amount = target.truncate().length();
            if amount > 0. {
                target = (target.truncate() * (wet.sqrt() / amount)).extend(target.w);
            }
        }
        target *= strength;
        let air = Vec4::new(f[0], f[1], f[2], f[3]);
        let k = if settle { 1. } else { 1. - (-dt * if cycle.auto { 0.65 } else { 1.35 }).exp() };
        self.air = self.air.lerp(air, k);
        self.fall = self.fall.lerp(target, k);
        self.squall += ((if self.mode == 13 { strength } else { 0. }) - self.squall) * k;
        let gust =
            (0.62 + 0.24 * (time * 0.91).sin() + 0.14 * (time * 1.77 + 1.3).sin()).clamp(0., 1.);
        self.wind = wind * self.air.z * (0.62 + 0.57 * gust);
        self.travel += dt * self.wind;
        self.rain_time += dt * (0.47 + 0.68 * blend(0.13, 0.84, self.fall.x));
        self.age += dt;
        if self.air.w > 0.64 {
            self.cooldown -= dt;
            if self.cooldown <= 0. {
                let r = (crate::world::hash(self.flash_number as i32, cycle.seed, 977) % 1000)
                    as f32
                    / 1000.;
                let dir = glam::Vec2::from_angle((r - 0.5) * 1.24).rotate(self.forward);
                self.bolt.x = dir.x;
                self.bolt.y = dir.y;
                self.flash_number = self.flash_number.wrapping_add(1);
                self.cooldown = 8. + 10. * r;
                self.age = 0.;
            }
        } else {
            self.cooldown = 2.2;
        }
        self.bolt.z = self.air.w * (1. - blend(0., 0.43, self.age)).powi(2) * 0.84;
        self.bolt.w = self.fall.w;
    }
    pub fn precipitation(&self) -> f32 {
        self.fall.truncate().dot(Vec3::new(1., 1., 0.62)).min(1.)
    }
}
