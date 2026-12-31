use super::*;
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub id: usize,
    pub pos: Vec3,
    pub scale: Vec3,
    pub angle: f32,
}
impl<B: Biome> World<B> {
    pub fn bare(&self, x: f32, z: f32) -> bool {
        let (i, j) = (x.round(), z.round());
        let a = self.sample_at(i, j).z;
        let dx = self.sample_at(i - 1., j).x - self.sample_at(i + 1., j).x;
        let dz = self.sample_at(i, j - 1.).x - self.sample_at(i, j + 1.).x;
        self.rockiness(a, 2. / (4. + dx * dx + dz * dz).sqrt()) * 255. >= 102.5
    }
    pub fn tree(
        &self,
        list: &mut Vec<Item>,
        rng: &mut Dice,
        p: Vec2,
        k: f32,
        oak: bool,
        near: bool,
    ) {
        let x = p.x;
        let z = p.y;
        let elevation = self.sample_at(x, z).x;
        let kind = B::species(self, p, rng, elevation, oak);
        let scale = Vec3::new(k, k * rng.r(0.88, 1.26), k);
        let angle = rng.f() * TAU;
        let c = self.channel(x, z);
        let valid =
            c.y > if (c.z - B::WATER.lip).abs() < 27. {
                6.
            } else {
                1.6
            } && !self.bare(x, z);
        if valid {
            list.push(Item {
                id: kind,
                pos: Vec3::new(x, elevation, z),
                scale,
                angle,
            })
        }
        if !oak && rng.f() < 0.49 {
            let scale = Vec3::splat(rng.r(0.51, 1.26));
            let angle = rng.f() * TAU;
            if near && valid {
                let (x, z) = (x + 1.6, z + 0.59);
                let y = self.sample_at(x, z).x;
                if y > self.channel(x, z).x + 0.62 && !self.bare(x, z) {
                    list.push(Item {
                        id: 9,
                        pos: Vec3::new(x, y, z),
                        scale,
                        angle,
                    })
                }
            }
        }
    }
    pub fn rocks(&self, list: &mut Vec<Item>, rng: &mut Dice, x: f32, z: f32, k: f32, near: bool) {
        for _ in 0..5 {
            let x = x + rng.r(-2., 2.);
            let z = z + rng.r(-1., 1.);
            let scale = Vec3::new(1.48, 0.57 * k, 0.97) * rng.r(0.44, 1.74) * k;
            let angle = rng.f() * TAU;
            if near {
                // Sit on the same one-metre triangle as the rendered ground and
                // the controller. Sampling the continuous field here floats rocks.
                let (u, v) = (x.floor(), z.floor());
                let (fx, fz) = (x - u, z - v);
                let b = self.sample_at(u + 1., v).x;
                let c = self.sample_at(u, v + 1.).x;
                let bed = if fx + fz <= 1. {
                    let a = self.sample_at(u, v).x;
                    a + fx * (b - a) + fz * (c - a)
                } else {
                    let d = self.sample_at(u + 1., v + 1.).x;
                    d + (1. - fx) * (c - d) + (1. - fz) * (b - d)
                };
                let y = bed - 0.13 - 0.47 * (k - 1.);
                list.push(Item {
                    id: 10,
                    pos: Vec3::new(x, y, z),
                    scale,
                    angle,
                })
            }
        }
    }
}
