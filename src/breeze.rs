//! Pooled world-space trajectories. The strip and local pressure share the same samples.
use crate::{
    world::{hash, smoothstep, Biome, Dice, World},
    Vec2, Vec3, Vec4,
};

pub type Profiles = [[f32; 12]; crate::sky::weather::COUNT];
#[derive(Clone, Copy, Default)]
struct Life {
    age: f32,
    duration: f32,
    peak: f32,
    scale: f32,
    half: f32,
}
pub struct Air {
    seed: i32,
    last: Vec3,
    random: Dice,
    profile: [f32; 12],
    wait: f32,
    roll: f32,
    left: u32,
    next: f32,
    surge: bool,
    power: f32,
    life: [Life; 5],
    // std140 tail of Cam. Five push vectors, five cursors, 5x65 roots, impact, observer.
    pub data: [Vec4; 337],
}
impl Air {
    pub fn new(seed: i32, observer: Vec3) -> Self {
        let mut random = Dice::new(hash(931, seed, 827));
        Self {
            seed,
            last: observer,
            wait: random.r(0.27, 0.93),
            roll: random.f(),
            random,
            profile: [0.; 12],
            left: 0,
            next: 0.,
            surge: false,
            power: 0.,
            life: [Life::default(); 5],
            data: [Vec4::ZERO; 337],
        }
    }
    fn emit<B: Biome>(&mut self, w: &World<B>, eye: Vec3, lead: Vec3, axis: Vec2) {
        let Some(slot) = self.life.iter().position(|v| v.duration == 0.) else {
            return;
        };
        let r = &mut self.random;
        let radial = Vec2::from_angle(r.f() * std::f32::consts::TAU) * r.r(1.95, 15.);
        let mut range = |n: usize| {
            self.profile[n]
                + (self.profile[n + 1] - self.profile[n]) * (self.power * 0.46 + r.f() * 0.54)
        };
        let surge = self.surge as u8 as f32;
        let duration = (range(2) * (1. + 0.24 * surge)).clamp(1., 6.);
        let span = duration * (range(4) * (1. + 0.08 * surge)).clamp(1., 13.);
        let half = (range(6) * (1. + 0.18 * surge) * 0.5 / span).clamp(0.06, 0.4);
        let peak = (range(8) * (1. + 0.14 * surge)).min(1.45);
        self.life[slot] = Life {
            duration,
            age: 0.,
            half,
            peak,
            scale: r.r(0.8, 1.03) * (0.8 + 0.29 * peak),
        };
        let origin = Vec2::new(eye.x, eye.z)
            + (radial + Vec2::new(lead.x, lead.z) * 0.44 * duration).clamp_length_max(15.);
        let phase = r.r(-std::f32::consts::PI, std::f32::consts::PI);
        let lift = r.r(0.59, 0.87);
        let roots = &mut self.data[10 + 65 * slot..10 + 65 * (slot + 1)];
        roots[32] = Vec4::new(origin.x, 0., origin.y, 0.);
        for side in [-1, 1] {
            let mut p = origin;
            for k in 1..=32 {
                let turn = 0.39 * w.detail.get_noise_2d(p.x, p.y)
                    + 0.115 * (phase + (side * k) as f32 * 0.14).sin();
                p += axis.rotate(Vec2::from_angle(turn)) * (side as f32 * span / 64.);
                roots[(32 + side * k) as usize] = Vec4::new(p.x, 0., p.y, 0.);
            }
        }
        let heights: [f32; 65] = std::array::from_fn(|i| {
            let p = roots[i];
            let h = w.sample_at(p.x, p.z);
            h.x.max(w.channel(p.x, p.z).x) + 0.44 * smoothstep(0.1, 0.9, -h.w)
        });
        let radius = (1.15 * 64. / span).round().clamp(2., 8.) as i32;
        for (i, p) in roots.iter_mut().enumerate() {
            let mut floor = heights[i];
            let mut sum = 0.;
            for j in -radius..=radius {
                let h = heights[(i as i32 + j).clamp(0, 64) as usize];
                floor = floor.max(h - j.abs() as f32 * span * 0.56 / 64.);
                sum += h * (radius + 1 - j.abs()) as f32;
            }
            let u = i as f32 / 64.;
            let curl =
                0.215 * (phase + u * (6. + span * 0.51)).sin() + 0.28 * smoothstep(0.48, 0.83, u);
            p.y = (floor - 0.14).max(sum / (radius + 1).pow(2) as f32) + lift + curl;
        }
    }
    pub fn advance<B: Biome>(
        &mut self,
        w: &World<B>,
        eye: Vec3,
        observer: Vec3,
        lead: Vec3,
        dt: f32,
        axis: Vec2,
        strength: f32,
        wind: f32,
        profile: Option<[f32; 12]>,
    ) {
        if self.seed != w.seed || self.last.distance_squared(observer) > 64. * 64. {
            *self = Self::new(w.seed, observer);
        }
        self.last = observer;
        let basin = B::WATER;
        let col = ((eye.x - basin.lip) / basin.basin).round();
        let row = ((eye.z + 685.) / basin.period).round();
        let impact = Vec3::new(
            col * basin.basin + basin.lip + basin.throw,
            w.level(basin.lip + basin.throw),
            w.feeder_axis(basin.lip, col, row),
        );
        self.data[335] = impact.extend(eye.distance(impact));
        self.data[336] = observer.extend(1.);
        let Some(target) = profile else { return };
        let mix = if self.profile[0] == 0. {
            1.
        } else {
            1. - (-dt * 1.35).exp()
        };
        for (actual, goal) in self.profile.iter_mut().zip(target) {
            *actual += (goal - *actual) * mix
        }
        if strength > 0. && dt > 0. {
            if self.left == 0 {
                let p = self.profile;
                self.wait -= dt * strength.sqrt() / (p[0] + self.roll * (p[1] - p[0])).max(0.5);
                if self.wait <= 0. {
                    let r = &mut self.random;
                    self.roll = r.f();
                    self.wait = if r.f() < 0.18 { r.r(1.45, 2.25) } else { 1. };
                    self.surge = r.f() < p[11];
                    self.power = if self.surge { r.r(0.72, 1.) } else { r.f() };
                    self.left = (p[10] + 0.85 * self.surge as u8 as f32 + r.r(-0.24, 1.24))
                        .clamp(0., 5.) as u32;
                    self.next = 0.;
                }
            }
            self.next -= dt;
            if self.left > 0 && self.next <= 0. {
                self.left -= 1;
                self.next = self.random.r(0.24, 0.81);
                self.emit(w, observer, lead, axis.normalize_or_zero());
            }
        }
        for (i, l) in self.life.iter_mut().enumerate() {
            l.age += dt;
            if l.age >= l.duration {
                l.duration = 0.;
                self.data[i] = Vec4::ZERO;
                self.data[5 + i] = Vec4::ZERO;
                continue;
            }
            let t = l.age / l.duration;
            let force = (l.peak * strength).min(1.45)
                * (0.91 + 0.2 * wind)
                * smoothstep(0., 0.23, t)
                * (1. - smoothstep(0.71, 1., t));
            self.data[5 + i] = Vec4::new(t, l.half, force, l.scale);
            let u = (t - 0.035).max(0.) * 64.;
            let k = u as usize;
            let p = &self.data[10 + i * 65..10 + (i + 1) * 65];
            let root = p[k].lerp(p[k + 1], u.fract());
            let tangent =
                (p[k + 1] - p[k.saturating_sub(1)]).lerp(p[(k + 2).min(64)] - p[k], u.fract());
            let push = Vec2::new(tangent.x, tangent.z).normalize_or_zero() * force;
            self.data[i] = Vec4::new(root.x, root.z, push.x, push.y);
        }
    }
}
