//! Periodic climate normal and a small, global transient reservoir per elevation band.
//! No tile owns a clock. The same date and exposure always sample the same field.
use crate::Vec4;
use std::f64::consts::TAU;
pub const YEAR: f64 = 365.2422;
#[derive(Clone, Copy)]
pub struct Climate {
    pub lapse: f32,
    pub warm_front: f32,
    pub swing: f32,
    pub snowfall: f32,
    pub melt: f32,
    pub rain: f32,
    /// Bud break, colour onset, shedding centre, per-crown time spread.
    pub trees: [[f32; 4]; 9],
}
impl Default for Climate {
    fn default() -> Self {
        Self {
            lapse: 0.088,
            warm_front: 5.4,
            swing: 4.1,
            snowfall: 0.115,
            melt: 0.026,
            rain: 0.4,
            trees: [[8., 165., 217., 23.]; 9],
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct Sample {
    pub snow: Vec4,
    pub wet: Vec4,
    pub ice: Vec4,
    pub cloud: f32,
    pub temp: f32,
    pub rain: f32,
}
impl Sample {
    fn mix(self, b: Self, t: f32) -> Self {
        Self {
            snow: self.snow.lerp(b.snow, t),
            wet: self.wet.lerp(b.wet, t),
            ice: self.ice.lerp(b.ice, t),
            temp: self.temp + (b.temp - self.temp) * t,
            cloud: self.cloud + (b.cloud - self.cloud) * t,
            rain: self.rain + (b.rain - self.rain) * t,
        }
    }
}
#[derive(Clone)]
pub struct Cycle {
    pub config: Climate,
    pub seed: i32,
    table: [Sample; 366],
    previous: Option<Vec4>,
    water: Vec4,
    pub cover: Vec4,
    pub damp: Vec4,
    pub frozen: Vec4,
    pub humidity: f32,
    pub precipitation: f32,
    pub line: f32,
    pub daylight: f32,
    pub intensity: f32,
    pub auto: bool,
    pub speed: f64,
    pub offset: f64,
}
impl Default for Cycle {
    fn default() -> Self {
        Self {
            config: Climate::default(),
            seed: i32::MIN,
            table: [Sample::default(); 366],
            previous: None,
            water: Vec4::ZERO,
            cover: Vec4::ZERO,
            damp: Vec4::ZERO,
            frozen: Vec4::ZERO,
            humidity: 0.,
            precipitation: 0.,
            line: 0.,
            daylight: 0.,
            intensity: 1.,
            auto: true,
            speed: 0.,
            offset: 0.,
        }
    }
}
fn unit(x: f32) -> f32 {
    x.clamp(0., 1.)
}
impl Cycle {
    pub fn rebuild(&mut self, seed: i32, c: Climate, temp: [f32; 3]) {
        self.config = c;
        self.seed = seed;
        self.clear();
        self.precipitation = 0.;
        let mut state = Sample::default();
        // Spin up to the periodic solution, including any pack that spans the equinox.
        for i in 0..1095 {
            let k = i % 365;
            let t = TAU * k as f64 / 365.;
            let hash = crate::world::hash(k as i32, seed, 713);
            let rain = unit(((hash % 1000) as f32 * 0.001 - 0.60) * 2.5);
            let storm = unit((hash / 1000 % 1000) as f32 * 0.001);
            let base = temp[0]
                + temp[1] * (t - TAU * temp[2] as f64 / YEAR).cos() as f32
                + c.swing * (t * 13.).sin() as f32
                + 2.7 * (storm - 0.5)
                + c.warm_front
                    * ((t * 7. + seed.rem_euclid(19) as f64).cos().max(0.).powi(8) as f32);
            let prior = state;
            state.temp = base;
            state.rain = rain * rain;
            state.cloud = (0.07 + 0.38 * storm + 0.52 * rain).min(1.);
            for j in 0..4 {
                let x = base - c.lapse * j as f32 * 60.;
                let snow = state.rain * c.snowfall * unit(-x / 1.5);
                // Positive degree days. Even a cold daily mean can include a warm afternoon.
                let warmth = 0.25 * ((x + 1.6).max(0.) + 2. * x.max(0.) + (x - 1.6).max(0.));
                let melt = state.snow[j].min(c.melt * warmth);
                state.snow[j] = unit(state.snow[j] + snow - melt);
                state.ice[j] =
                    unit(state.ice[j] + 0.04 * (-x - 1.).max(0.) - 0.055 * (x + 0.2).max(0.));
                state.wet[j] = unit(
                    state.wet[j] * 0.79 + melt * 2.7 + state.rain * c.rain * unit((x + 1.) / 3.),
                );
            }
            self.table[k] = Sample {
                temp: base,
                cloud: state.cloud,
                rain: state.rain,
                ..prior
            };
        }
        self.table[365] = self.table[0];
    }
    pub fn runoff(&self) -> Vec4 {
        self.water
    }
    pub fn resume(&mut self, day: f64, snow: Vec4, water: Vec4) {
        self.previous = Some(self.normal(day).snow);
        self.cover = snow.clamp(Vec4::ZERO, Vec4::ONE);
        self.water = water.clamp(Vec4::ZERO, Vec4::ONE);
    }
    pub fn clear(&mut self) {
        self.previous = None;
        self.water = Vec4::ZERO;
    }
    pub fn seek(&mut self, clock: f64, day: f64) {
        self.offset = day.rem_euclid(YEAR) - clock;
        self.clear()
    }
    pub fn normal(&self, day: f64) -> Sample {
        let x = (day.rem_euclid(YEAR) * 365. / YEAR).min(365. - 1e-10);
        self.table[x as usize].mix(self.table[x as usize + 1], x.fract() as f32)
    }
    pub fn update(&mut self, normal: Sample, temp: f32, bias: f32, precip: f32, dt: f32) -> Sample {
        let mut value = normal;
        let days = dt * (self.speed as f32).max(1. / 10.);

        self.precipitation = precip;
        for j in 0..4 {
            let cold = temp - self.config.lapse * j as f32 * 60.;
            // A storm can deposit fresh powder even with the calendar held in preview.
            let fresh = precip * unit(-cold / 1.5);
            let thaw = unit((cold + 0.5) * 0.20);
            // Manual perturbations persist. A cold dry spell cannot replace melted snow.
            let last = self.previous.unwrap_or(normal.snow);
            let controlled = !self.auto || bias != 0. || self.intensity != 1.;
            let (pack, runoff) = if controlled || self.previous.is_some() {
                let start = if self.previous.is_some() {
                    self.cover[j]
                } else {
                    last[j]
                };
                let change = if controlled {
                    (self.config.snowfall * fresh
                        - self.config.melt * cold.max(0.) * (1. + 0.32 * precip))
                        * days
                } else {
                    normal.snow[j] - last[j]
                };
                let end = unit(start + change);
                (end, (start - end).max(0.) / days.max(0.001))
            } else {
                (normal.snow[j], 0.)
            };
            // Fast filling under a downpour, slow drainage once the rain ends.
            let input = unit(precip * thaw + runoff * 4.);
            let tau = if input > self.water[j] {
                13. - 6. * input
            } else {
                38. - 0.65 * cold.clamp(0., 28.)
            };
            self.water[j] += (input - self.water[j]) * (1. - (-dt / tau).exp());
            value.snow[j] = pack;
            value.wet[j] = normal.wet[j] + (1. - normal.wet[j]) * self.water[j];
            value.ice[j] = unit(normal.ice[j] - unit(bias * 0.13) * thaw);
        }
        if !self.auto || bias != 0. || self.intensity != 1. || self.previous.is_some() {
            self.previous = Some(normal.snow)
        }
        self.cover = value.snow;
        self.damp = value.wet;
        self.frozen = value.ice;
        self.humidity = unit(0.24 + value.wet.x * 0.37 + precip * 0.39);
        self.line = 180.;
        for i in 0..3 {
            let a = value.snow[i];
            let b = value.snow[i + 1];
            if a >= 0.5 {
                self.line = 60. * i as f32;
                break;
            }
            if b >= 0.5 {
                self.line = 60. * (i as f32 + (0.5 - a) / (b - a));
                break;
            }
        }
        value
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn pool_fills_then_drains() {
        let mut c = super::Cycle::default();
        let day = super::Sample::default();
        let rain = |c: &mut super::Cycle, p, dt| c.update(day, 12., 0., p, dt).wet.x;
        let a = rain(&mut c, 1., 2.);
        let b = rain(&mut c, 1., 14.);
        let d = rain(&mut c, 0., 5.);
        assert!(a < b && b > 0.85 && d < b && d > a);
        assert_eq!(rain(&mut c, 0., 0.), d);
        assert!(rain(&mut c, 0., 180.) < 0.01);
        c.clear();
        assert_eq!(c.update(day, -8., 0., 1., 25.).wet.x, 0.);
    }

    use super::*;
    fn cycle(seed: i32) -> Cycle {
        let mut c = Cycle::default();
        c.rebuild(seed, Climate::default(), [6.5, 14.8, 111.]);
        c
    }
    #[test]
    fn history() {
        for seed in [1070, 42, 98765] {
            let c = cycle(seed);
            assert_eq!(c.normal(0.).snow, c.normal(YEAR).snow);
            assert!(c.normal(285.).snow.x > c.normal(105.).snow.x);
            assert!(c.normal(24.).snow.z >= c.normal(24.).snow.x);
        }
    }
    #[test]
    fn thaw_in_midwinter() {
        for seed in [1070, 42, 98765] {
            let mut c = cycle(seed);
            let normal = c.normal(287.);
            c.auto = false;
            c.update(normal, 7., 16., 0., 12.);
            let left = c.cover;
            assert!(left.x < normal.snow.x);
            assert_eq!(left.w, normal.snow.w);
            c.update(normal, -6., 0., 0., 9.);
            assert_eq!(c.cover, left);
            c.update(normal, -6., 0., 1., 5.);
            assert!(c.cover.x > left.x);
            c.seek(0., 287.);
            c.update(normal, -6., 0., 0., 0.);
            assert_eq!(c.cover, normal.snow)
        }
    }
    #[test]
    fn rates() {
        let run = |fps| {
            let mut c = cycle(42);
            c.auto = false;
            for _ in 0..fps * 21 {
                c.update(Sample::default(), -4., 0., 1., 1. / fps as f32);
            }
            let a = c.cover.x;
            for _ in 0..fps * 20 {
                c.update(Sample::default(), 6., 0., 0., 1. / fps as f32);
            }
            assert!(c.cover.x < a);
            c.cover.x
        };
        assert!((run(24) - run(144)).abs() < 0.0001)
    }
}
