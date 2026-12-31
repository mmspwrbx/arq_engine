//! Cross-sections of the very triangles uploaded by stream. The physics
//! neighbourhood bakes the same sections independently of renderer residency.
use crate::{
    world::{hash, Dice},
    Vec3,
};

pub const BUDGET: usize = 3072;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flake {
    pub root: Vec3,
    pub out: Vec3,
    pub half: f32,
    pub depth: f32,
    pub thickness: f32,
    pub lean: f32,
    pub tilt: f32,
}
impl Flake {
    pub fn axes(&self) -> [Vec3; 3] {
        let v = Vec3::Y - self.out * self.lean;
        [
            (Vec3::Y.cross(self.out) + v * self.tilt) * self.half,
            v * self.thickness,
            self.out * self.depth,
        ]
    }
    // Only the flat centre of the broken lip can bear weight.
    pub fn seat(&self, p: Vec3) -> Vec3 {
        let t = (p - self.root).dot(Vec3::Y.cross(self.out)) / self.half;
        let [x, _, z] = self.axes();
        self.root + x * t.clamp(-0.65, 0.65) + z * 0.56
    }
}

pub fn bake(
    seed: i32,
    origin: [i32; 2],
    height: impl Fn(usize) -> f32,
    water: impl Fn(usize) -> f32,
) -> Vec<Flake> {
    let mut flakes = Vec::new();
    for j in 0..32 {
        for i in 0..32 {
            let k = j * 33 + i;
            let x = origin[0] + i as i32;
            let z = origin[1] + j as i32;
            let a = Vec3::new(x as f32, height(k), z as f32);
            let b = Vec3::new(a.x + 1., height(k + 1), a.z);
            let c = Vec3::new(a.x, height(k + 33), a.z + 1.);
            let d = Vec3::new(b.x, height(k + 34), c.z);
            for (face, [p, q, r]) in [[a, c, b], [d, b, c]].into_iter().enumerate() {
                let n = (q - p).cross(r - p);
                let rise = n.with_y(0.).length();
                if rise < 1.12 {
                    continue;
                }
                let out = n.with_y(0.) / rise;
                let lo = p.y.min(q.y).min(r.y);
                let hi = p.y.max(q.y).max(r.y);
                let mut dice = Dice::new(hash(x, seed.wrapping_add(9271 + face as i32), z));
                let mut h = lo + dice.r(0.025, 0.27);
                while h < hi {
                    let y = h;
                    h += dice.r(0.203, 0.326);
                    let cut = |a: Vec3, b: Vec3| a.lerp(b, (y - a.y) / (b.y - a.y));
                    let (u, v) = if (p.y > y) == (q.y > y) {
                        (cut(r, p), cut(r, q))
                    } else if (p.y > y) == (r.y > y) {
                        (cut(q, r), cut(q, p))
                    } else {
                        (cut(p, q), cut(p, r))
                    };
                    let span = u.distance(v);
                    if span < 0.124 {
                        continue;
                    }
                    let width = (span * dice.r(0.48, 0.98)).clamp(0.12, 0.92);
                    let edge = 0.5 * width / span;
                    let root = u.lerp(v, edge + (1. - 2. * edge) * dice.f());
                    // Reject submerged bedding using the same two triangles
                    // as the water and collision surfaces, without consuming
                    // extra random numbers on the adjacent dry shore.
                    let f = root - a;
                    let level = water(k)
                        + (water(k + 1) - water(k)) * f.x
                        + (water(k + 33) - water(k)) * f.z
                        + (water(k + 34) + water(k) - water(k + 1) - water(k + 33))
                            * (f.x + f.z - 1.).max(0.);
                    // Wide seams can break into a deeper slab. Keep the small
                    // chips shallow enough to grow out of the parent face.
                    let relief = dice.f();
                    let depth = (0.042 + 0.085 * relief.powi(3)).min(0.025 + width * 0.21);
                    let lip = Flake {
                        root,
                        out,
                        half: width * 0.5,
                        depth,
                        thickness: dice.r(0.096, 0.213) + depth * 1.42,
                        lean: 1. / rise,
                        tilt: dice.r(-0.32, 0.32),
                    };
                    if root.y > level + 0.025 {
                        flakes.push(lip)
                    }
                }
            }
        }
    }
    // Retain whole columns of stone on heavily fractured tiles. Random
    // decimation of individual steps would make a vertical route unusable.
    if flakes.len() > BUDGET {
        let rank = |f: &Flake| {
            let x = f.root.x.floor() as i32;
            let z = f.root.z.floor() as i32;
            let (along, cross) = if f.out.x.abs() > f.out.z.abs() {
                (z, x)
            } else {
                (x, z)
            };
            let salt = hash(along.div_euclid(4), seed, cross.div_euclid(8));
            let stripe = (along as u32).wrapping_add(salt) % 4;
            (
                f.lean > 0.72,
                stripe,
                salt,
                hash(x, seed, z),
                f.root.y.to_bits(),
            )
        };
        flakes.select_nth_unstable_by_key(BUDGET, rank);
        flakes.truncate(BUDGET);
    }
    flakes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steep_contacts_match_mesh_and_budget() {
        assert!(bake(42, [0, 0], |_| 10., |_| 0.).is_empty());
        for seed in [1070, 42, 98765] {
            let ramp = |k: usize| 5. * (k % 33) as f32 - 2. * (k / 33) as f32;
            assert!(bake(seed, [-32, -32], ramp, |_| 200.).is_empty());
            let set = bake(seed, [-32, -32], ramp, |_| -100.);
            assert_eq!(set.len(), BUDGET);
            assert_eq!(set, bake(seed, [-32, -32], ramp, |_| -100.));
            // The same face population must provide both chips and broad shelves.
            assert!(set.iter().any(|f| f.half < 0.1 && f.depth < 0.05));
            assert!(set.iter().any(|f| f.half > 0.35 && f.depth > 0.09));
            for f in set {
                let [x, y, z] = f.axes();
                let gap = |p: Vec3| p.y - 5. * (p.x + 32.) + 2. * (p.z + 32.);
                assert!(gap(f.root + x - y).abs() < 0.001);
                assert!(gap(f.root - z) < 0.);
                for t in [-1., 0., 1.] {
                    let seat = f.seat(f.root + x * t);
                    assert!(gap(seat) > 0.);
                    let expected = f.root + x * (t * 0.65) + z * 0.56;
                    assert!(seat.distance(expected) < 0.0001);
                }
            }
        }
    }
}
