#[path = "weather.rs"]
pub mod weather;
use glam::{Vec3, Vec4};
use std::f32::consts::TAU;
#[derive(Copy, Clone)]
pub struct Environment {
    pub day: f64,
    pub elapsed: f32,
    pub rate: f64,
    pub wind: f32,
    pub latitude: f32,
    pub weather: [(f32, f32); 4],
    pub wind_direction: [f32; 2],
    pub temperature: [f32; 3],
    pub lunar_epoch: f32,
}
#[derive(Clone)]
pub struct Sky {
    /// Astronomical direction, independent of the shadow caster handoff at dusk.
    pub sun: Vec3,
    pub weather_fx: weather::Front,
    pub cycle: crate::climate::Cycle,
    config: Environment,
    pub day: f64,
    pub elapsed: f32,
    pub weather: i32,
    pub wind: f32,
    pub rate: f64,
    pub aa: bool,
    pub dof: bool,
    pub temperature_bias: f32,
    pub evergreen: f32,
    pub regional_heat: f32,
    pub temperature: f32,
    pub view: i32,
    front: f32,
    fog: f32,
    drift: f32,
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
impl Sky {
    pub fn new(config: Environment) -> Self {
        let mut cycle = crate::climate::Cycle::default();
        cycle.auto = false;
        cycle.rebuild(0, Default::default(), config.temperature);
        Self {
            config,
            sun: Vec3::Y,
            weather_fx: Default::default(),
            cycle,
            day: config.day,
            elapsed: config.elapsed,
            rate: config.rate,
            wind: config.wind,
            weather: 0,
            aa: true,
            dof: true,
            temperature_bias: 0.,
            evergreen: 0.,
            regional_heat: 0.,
            temperature: config.temperature[0],
            view: 0,
            front: 0.,
            fog: 0.,
            drift: config.elapsed,
        }
    }
}
impl Sky {
    pub fn season(&self) -> f64 {
        (self.day + self.cycle.offset).rem_euclid(crate::climate::YEAR)
    }
    pub fn advance(&mut self, dt: f32) -> [Vec4; 30] {
        self.sample_frame(dt, false, false)
    }
    // Settle a newly selected front without advancing the calendar or snow pack.
    pub(crate) fn sample_frame(&mut self, dt: f32, settle: bool, preview: bool) -> [Vec4; 30] {
        if self.cycle.speed > 0. {
            self.cycle.offset += self.cycle.speed * dt as f64;
        }
        self.day += self.rate * dt as f64;
        self.elapsed += dt;
        let hist = self.cycle.normal(self.season());
        let year = self.season() as f32;
        let turn = self.day.rem_euclid(1.) as f32;
        let longitude = TAU * year / 365.2422;
        let body = |l: f32, b: f32| {
            glam::Mat3::from_rotation_x(23.44f32.to_radians())
                * Vec3::new(l.cos() * b.cos(), l.sin() * b.cos(), b.sin())
        };
        let solar = body(longitude, 0.);
        let sid = solar.y.atan2(solar.x) + TAU * (turn - 0.5);
        let belt = self.evergreen;
        let phi = (self.config.latitude * (1. - belt * 0.63)).to_radians();
        let horizontal = |v: Vec3| {
            let a = v.x * sid.cos() + v.y * sid.sin();
            Vec3::new(
                v.y * sid.cos() - v.x * sid.sin(),
                phi.sin() * v.z + phi.cos() * a,
                phi.sin() * a - phi.cos() * v.z,
            )
        };
        let sun = horizontal(solar);
        self.sun = sun;
        // Use the unwrapped calendar so changing date via the environment panel
        // or a time-lapse advances the same lunar orbit as normal play.
        let orbit_day = (self.day + self.cycle.offset) as f32;
        let moon = horizontal(body(
            longitude + TAU * (0.43 + (orbit_day - self.config.lunar_epoch) / 29.530589),
            0.0898 * (TAU * orbit_day / 27.21222).sin(),
        ));
        let elevation = sun.y.asin().to_degrees();
        let night = 1. - smooth(-11., 1., elevation);
        let dusk =
            (1. - smooth(3., 21., elevation)) * (1. - night) * if turn < 0.5 { 0.71 } else { 1. };
        let change = smooth(0.04, 0.91, night);
        let key = (sun
            .max(Vec3::new(-1., 0.035, -1.))
            .normalize()
            .lerp(moon.max(Vec3::new(-1., 0.065, -1.)).normalize(), change)
            + Vec3::Y * change * (1. - change))
            .normalize();
        let power = smooth(0., 0.21, moon.y) * (0.5 - 0.5 * sun.dot(moon)).clamp(0., 1.).powf(1.45);
        let direct = smooth(-0.4, 5., elevation);
        let raw = self.temperature_bias + hist.temp + self.regional_heat;
        let temperature = raw + belt * (raw.clamp(21., 32.) - raw);
        let mut hist = hist;
        if self.regional_heat > 0. {
            for j in 0..4 {
                let lapse = self.cycle.config.lapse * j as f32 * 60.;
                let thaw = smooth(-1., 4., temperature - lapse)
                    * smooth(0., 7., self.regional_heat)
                    * (1. - smooth(1., 3., j as f32));
                hist.snow[j] *= 1. - thaw;
                hist.ice[j] *= 1. - thaw;
            }
        }
        // Keep the astronomical calendar; only the foliage phase is compressed.
        hist.rain = (hist.rain * (1. + belt * (0.25 + 0.23 * longitude.cos()))).min(1.);
        self.temperature = temperature + 4. * sun.y;

        self.weather_fx.sample(
            dt,
            &self.config,
            &self.cycle,
            hist,
            self.weather,
            self.temperature,
            year,
            night,
            self.elapsed,
            self.wind,
            settle,
        );
        // A paused preview must not convert the same particles on every frame.
        // Explicit precipitation overrides the warm belt only in the preview.
        if !preview || settle && (self.cycle.auto || self.weather == weather::FALL as i32) {
            let fall = &mut self.weather_fx.fall;
            fall.x += belt * fall.y;
            fall.y *= 1. - belt;
        }
        let fx = &self.weather_fx;
        self.front = fx.air.x.max(0.);
        self.fog = fx.air.y;
        let precip = fx.precipitation();
        let mut state =
            self.cycle
                .update(hist, self.temperature, self.temperature_bias, precip, dt);
        if belt > 0. {
            state.snow = state.snow.min(Vec4::splat(1. - belt));
            state.ice = state.ice.min(Vec4::splat(1. - belt));
            self.cycle.cover = state.snow;
        }
        self.cycle.daylight =
            24. / std::f32::consts::PI * (-phi.tan() * solar.z.asin().tan()).clamp(-1., 1.).acos();
        let wind = self.wind * 0.42 + fx.wind * 3.1;
        self.drift += dt * wind;
        let mut env = [Vec4::ZERO; 30];
        env[0] = key.extend(1.);
        env[1] = Vec4::new(
            dusk,
            night,
            direct + smooth(0.72, 1., night) * power * (1. - direct),
            power,
        );
        env[2] = Vec4::new(
            year + belt * (93. + 9. * longitude.sin() - year),
            temperature,
            self.temperature,
            self.config.temperature[0]
                + self.config.temperature[1]
                    * (longitude - TAU * self.config.temperature[2] / 365.2422).cos(),
        );
        env[3] = Vec4::new(
            self.front,
            self.fog,
            0.0302 * wind + fx.squall * 0.05,
            fx.bolt.z,
        );
        env[4] = Vec4::new(
            self.config.wind_direction[0],
            self.config.wind_direction[1],
            self.drift * 0.978,
            self.drift,
        );
        env[5] = state.snow;
        env[6] = state.ice;
        env[7] = state.wet;
        env[16] = Vec4::new(
            (self.cycle.seed as u32 % 65521) as f32 / 65521.,
            self.cycle.humidity,
            self.cycle.config.lapse,
            self.cycle.line,
        );
        for i in 0..9 {
            env[17 + i] = Vec4::from_array(self.cycle.config.trees[i])
        }
        env[8] = Vec4::new(
            env[7].x,
            env[5].x,
            fx.fall.x + 0.5 * fx.fall.z,
            self.elapsed,
        );
        env[9] = Vec4::new(
            -0.000994 * self.drift,
            -0.000258 * self.drift,
            self.front,
            0.,
        );
        env[10] = Vec4::new(
            self.view as f32,
            self.aa as u8 as f32,
            self.dof as u8 as f32,
            0.,
        );
        env[11] = fx.air;
        env[15].w = belt;
        env[26] = fx.fall;
        env[27] = Vec4::new(fx.travel, fx.wind, fx.squall, fx.rain_time);
        env[28] = fx.bolt;
        env[12] = moon.extend(if turn < 0.5 { 1. } else { 0. });
        env
    }
}
