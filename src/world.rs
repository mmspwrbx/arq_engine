use fastnoise_lite::{CellularReturnType, FastNoiseLite as Noise, FractalType, NoiseType};
use glam::{Vec2, Vec3, Vec4};
use std::{
    cell::RefCell,
    collections::HashMap,
    f32::consts::{PI, TAU},
};
#[path = "field.rs"]
mod field;
const DRY: Vec4 = Vec4::new(0., 10000., 0., 0.);
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
pub fn smoothstep(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn fposmod(x: f32, y: f32) -> f32 {
    x.rem_euclid(y)
}
fn wrapf(x: f32, l: f32, h: f32) -> f32 {
    l + fposmod(x - l, h - l)
}
pub fn hash(x: i32, seed: i32, z: i32) -> u32 {
    let mut h = 0x7f07c65u32;
    for v in [x, seed, z] {
        h ^= (v as u32)
            .wrapping_mul(0xcc9e2d51)
            .rotate_left(15)
            .wrapping_mul(0x1b873593);
        h = h.rotate_left(13).wrapping_mul(5).wrapping_add(0xe6546b64);
    }
    h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
    h ^ (h >> 16)
}
pub struct Dice(u64);
impl Dice {
    const INC: u64 = (1442695040888963407 << 1) | 1;
    pub fn new(seed: u32) -> Self {
        let mut d = Self(Self::INC.wrapping_add(seed as u64));
        d.next();
        d
    }
    pub fn raw(&mut self) -> u32 {
        self.next()
    }
    fn next(&mut self) -> u32 {
        let s = self.0;
        self.0 = s.wrapping_mul(6364136223846793005).wrapping_add(Self::INC);
        ((((s >> 18) ^ s) >> 27) as u32).rotate_right((s >> 59) as u32)
    }
    pub fn f(&mut self) -> f32 {
        let t = self.next();
        if t == 0 {
            return 0.;
        }
        let m = (self.next() | 0x80000001) as f32;
        m * f32::from_bits((95 - t.leading_zeros()) << 23)
    }
    pub fn r(&mut self, a: f32, b: f32) -> f32 {
        mix(a, b, self.f())
    }
    pub fn i(&mut self, n: u32) -> u32 {
        loop {
            let v = self.next();
            if v >= n.wrapping_neg() % n {
                return v % n;
            }
        }
    }
}
#[derive(Default)]
struct Divide {
    center: Vec2,
    axis: Vec2,
    ice: f32,
    skew: f32,
    knots: Vec<[Vec4; 3]>,
}
impl Divide {
    fn new<B: Biome>(x: i32, z: i32, seed: i32, back: bool) -> Self {
        let mut r = Dice::new(hash(x, seed + if back { 7491 } else { 4903 }, z));
        let main = x == 0 && z == 0;
        let mut d = Self::default();
        if !main && (back || x != 0 || z != -1) && r.f() >= if back { 0.51 } else { 0.66 } {
            return d;
        }
        let origin = Vec2::new(x as f32 * B::WATER.basin - 436., z as f32 * 1780. - 965.);
        d.center = origin + Vec2::new(r.r(-31., 31.), if main { -93. } else { r.r(-190., 190.) });
        let mut angle = if main {
            r.r(-0.23, 0.23)
        } else {
            r.r(-1.41, 1.41)
        };
        d.ice = r.r(0.75, 1.14);
        d.skew = r.r(-0.29, 0.29);
        let n = r.i(3) + 4;
        let dominant = r.i(n - 2) + 1;
        let phase = r.f() * TAU;
        let mut height = if main {
            r.r(308., 365.)
        } else {
            r.r(217., 389.)
        };
        let high = z.rem_euclid(4) == 3;
        if back {
            d.center = origin + Vec2::new(r.r(-39., 39.), r.r(-92., 92.));
            angle = r.r(-0.37, 0.37);
            height = r.r(350., 428.);
        } else if high {
            height = mix(height * 1.93, 603., 0.68);
            d.center.y = origin.y - 238. + (d.center.y - origin.y) * 0.28;
            angle *= 0.21
        } else {
            height *= if main { 0.69 } else { 0.87 }
        }
        d.axis = Vec2::from_angle(angle);
        for j in 0..n {
            let t = j as f32 / (n - 1) as f32;
            let u = mix(-354., 354., t) + r.r(-25., 25.);
            let mut v = (phase + t * 5.2).sin() * 53. + r.r(-24., 24.);
            let mut h = height * if j == dominant { 1. } else { r.r(0.69, 0.94) };
            if j == 0 || j == n - 1 {
                h *= 0.79
            }
            if back {
                h = height * (0.73 + 0.19 * (PI * t).sin() + 0.087 * (phase + t * 8.6).sin());
                v *= 0.64
            } else if main {
                h *= 1. + 0.085 * (PI * t).sin()
            }
            if high {
                h = mix(h, height, 0.42);
                v *= 0.66
            }
            let k = Vec4::new(u, h, v, r.r(-0.15, 0.15));
            let mut flank = || {
                Vec4::new(
                    r.r(245., 423.),
                    r.r(-0.24, 0.24),
                    r.r(0.15, 0.43),
                    r.r(0.41, 0.78),
                )
            };
            d.knots.push([k, flank(), flank()]);
        }
        d
    }
    fn profile(&self, across: f32, u: f32, bend: f32, gully: f32, scar: f32) -> f32 {
        let end = (self.knots[0][0].x - u)
            .max(u - self.knots.last().unwrap()[0].x)
            .max(0.);
        if end >= 192. {
            return 0.;
        }
        let i = self
            .knots
            .partition_point(|k| k[0].x < u)
            .clamp(1, self.knots.len() - 1);
        let (p, q) = (self.knots[i - 1], self.knots[i]);
        let (a, b) = (p[0], q[0]);
        let t = ((u - a.x) / (b.x - a.x)).clamp(0., 1.);
        let trough = 4. * t * (1. - t);
        let e = smoothstep(0., 1., t);
        let side = across - mix(a.z, b.z, e) - bend * 22.;
        let j = if side > 0. { 2 } else { 1 };
        let f = p[j].lerp(q[j], e);
        let s = (side * side + 324.).sqrt() - 18.;
        let d = s / f.x;
        if d >= 1.68 {
            return 0.;
        }
        let v = t + trough * (f.y * d).clamp(-0.23, 0.23);
        let valley = 4. * v * (1. - v);
        let bowl = valley * valley * smoothstep(0.04, 0.44, d) * (1. - smoothstep(0.42, 0.94, d));
        let pass = mix(p[1].z + p[2].z, q[1].z + q[2].z, t) * 0.5;
        let peak = mix(a.y, b.y, mix(t, e, 0.69))
            - trough.powf(1.48) * a.y.min(b.y) * (0.047 + 0.21 * pass);
        let wall = 1.
            - d * (0.72 + mix(a.w, b.w, t))
            - 0.189 * smoothstep(0.18, f.w + 0.1, d)
            - 0.17 * smoothstep(0.58, 1.08, d);
        let mut granite = peak * (wall - 0.68 * f.z * bowl * self.ice - 0.084 * d * valley).max(0.);
        let shoulder = (1.
            - (d - (0.287 + 0.078 * valley + 0.046 * bend + 0.051 * self.skew)).abs() / 0.28)
            .max(0.);
        granite +=
            peak * 0.117 * shoulder * shoulder * (1. - 0.75 * valley) * smoothstep(0.06, 0.26, d);
        granite += smoothstep(0., 0.32, d)
            * smoothstep(19., 169., granite)
            * (gully * 19. - scar.abs() * 18. + 5.);
        let rim = 1.
            - smoothstep(
                0.,
                147. + 31. * bend,
                (s - f.x * (0.88 + 0.12 * bend) - gully * 49.).abs(),
            );
        let apron = rim * (29. + 55. * f.z + 18. * bend) * (1. - 0.65 * valley)
            + (1. - (d - 0.77).abs() * 2.1).max(0.) * 34. * (1. - trough);
        let overlap = (22. - (apron - granite).abs()).max(0.);
        (granite.max(apron) + overlap * overlap / 88. - 5.5).max(0.)
            * (1. - smoothstep(0., 192., end))
            * (1. - smoothstep(1.38, 1.68, d))
    }
}
pub struct World<B: Biome> {
    pub seed: i32,
    pub noise: Noise,
    pub atlas: Noise,
    pub detail: Noise,
    joints: Noise,
    pub region: B,
    pub geography: crate::geography::Geography,
    pub(crate) sites: crate::location::Cache,
    cache: RefCell<HashMap<(i32, i32, bool), Divide>>,
}
impl<B: Biome> World<B> {
    pub fn new(seed: i32) -> Self {
        let noise = |s, f, n| {
            let mut a = Noise::with_seed(s);
            a.set_frequency(Some(f));
            a.set_noise_type(Some(NoiseType::OpenSimplex2S));
            a.set_fractal_type(Some(FractalType::FBm));
            a.set_fractal_octaves(Some(n));
            a
        };
        let mut joints = Noise::with_seed(seed + 133);
        joints.set_cellular_distance_function(Some(
            fastnoise_lite::CellularDistanceFunction::Euclidean,
        ));
        joints.set_frequency(Some(B::NOISE[3]));
        joints.set_noise_type(Some(NoiseType::Cellular));
        joints.set_cellular_return_type(Some(CellularReturnType::Distance2Sub));

        Self {
            seed,
            noise: noise(seed, B::NOISE[0], 3),
            atlas: noise(seed + 911, B::NOISE[1], 2),
            detail: noise(seed + 57, B::NOISE[2], 2),
            joints,
            region: B::new(seed),
            geography: crate::geography::Geography::new(B::geography(seed)),
            sites: Default::default(),
            cache: Default::default(),
        }
    }
    pub fn main_summit(&self) -> Vec2 {
        let d = Divide::new::<B>(0, 0, self.seed, false);
        let k = d
            .knots
            .iter()
            .map(|p| p[0])
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        d.center + d.axis * k.x + Vec2::new(-d.axis.y, d.axis.x) * k.z
    }
    pub fn backwater(&self, b: f32, row: f32, pond: bool) -> Vec2 {
        let mut z = row * B::WATER.period + if pond { -314. } else { 319. };
        z += self.atlas.get_noise_2d(b * B::WATER.basin + 358., z) * 92.;
        let s = if pond { 1. } else { -1. };
        let shore = self.axis(z, b) + s * self.width(z, b);
        Vec2::new(
            shore + s * (64. + self.atlas.get_noise_2d(shore, z) * 27.),
            z,
        )
    }
    pub(crate) fn massif(&self, x: f32, z: f32) -> f32 {
        let a = self.divide(x, z, false);
        let band = ((z + 1645.) / 1780.).round();
        if band % 2. != 0. || (z + 1645. - band * 1780.).abs() > 604. {
            return a;
        }
        let b = self.divide(x + 59., z + 680., true);
        let j = (1. - (a - b).abs() / 52.).max(0.);
        a.max(b) + a.min(b).min(13.) * j * j
    }
    fn divide(&self, x: f32, z: f32, back: bool) -> f32 {
        let cx = ((x + 436.) / B::WATER.basin).round() as i32;
        let cz = ((z + 965.) / 1780.).round() as i32;
        let dx = (x + 436. - cx as f32 * B::WATER.basin).abs();
        let dz = (z + 965. - cz as f32 * 1780.).abs();
        if dx >= 554. || dz >= 876. {
            return 0.;
        }
        let mut cache = self.cache.borrow_mut();
        if cache.len() > 128 {
            cache.clear()
        }
        let d = cache
            .entry((cx, cz, back))
            .or_insert_with(|| Divide::new::<B>(cx, cz, self.seed, back));
        let p = Vec2::new(x, z) - d.center;
        if d.knots.is_empty() || p.length_squared() > 868. * 868. {
            return 0.;
        }
        let mut edge = (1. - smoothstep(if back { 326. } else { 345. }, 554., dx))
            * (1. - smoothstep(665., 876., dz));
        if back {
            edge *= 1. - smoothstep(377., 604., dz)
        }
        edge *= 1. - smoothstep(758., 868., p.length());
        let across = p.dot(d.axis.perp());
        let flute = p.dot(d.axis) + across * d.skew;
        let bend = self.atlas.get_noise_2d(x * 1.14 + 390., z * 1.14);
        let gully = self.noise.get_noise_2d(
            (flute + 36. * bend) * 0.32,
            across * 0.113 + self.seed as f32,
        );
        let scar = self
            .noise
            .get_noise_2d((flute + 19. * gully) * 0.81, across * 0.29);
        d.profile(
            across,
            flute + bend * 32. + gully * 43f32.min(across.abs() * 0.21),
            bend,
            gully,
            scar,
        ) * edge
    }
}

#[path = "flora.rs"]
mod flora;
pub use flora::Item;
/// Dimensions of catchments and tributaries in world metres.
#[derive(Clone, Copy)]
pub struct Watershed {
    pub basin: f32,
    pub period: f32,
    pub lip: f32,
    pub throw: f32,
    pub source: f32,
    pub pond: f32,
}
impl Default for Watershed {
    fn default() -> Self {
        Self::STANDARD
    }
}
impl Watershed {
    pub const STANDARD: Self = Self {
        basin: 1200.,
        period: 3600.,
        lip: -250.,
        throw: 6.,
        source: -420.,
        pond: -180.,
    };
}
/// Optional, shadowless detail on the 8 m terrain grid. The model must have
/// its own vertex range. Its roots are local to [0,8)², with y = 0.
#[derive(Clone, Copy)]
pub struct CellDetail {
    pub model: usize,
    /// Horizontal fade limits in metres, before allowing for the cell diagonal.
    pub range: (f32, f32),
    /// Samples (origin, +X, +Z, +XZ). Non-positive density skips the cell.
    pub density: fn([Vec4; 4]) -> f32,
}

/// The game supplies deterministic rules. Each worker owns a separate World and cache.
pub trait Biome: Sized + 'static {
    fn evergreen(_w: &World<Self>, _p: Vec3) -> f32 { 0. }
    const WARMING:f32=0.;
    fn geography(_seed:i32)->crate::geography::Preset {Default::default()}
    const NOISE: [f32; 4];
    const WATER: Watershed = Watershed::STANDARD;
    fn species(
        _w: &World<Self>,
        _p: Vec2,
        rng: &mut Dice,
        _height: f32,
        _broadleaf: bool,
    ) -> usize {
        rng.i(4) as usize
    }
    /// Replace a scatter tree with an instanced kit model, retaining its physical trunk.
    fn alternative(_w:&World<Self>,_item:&Item)->Option<crate::settlement::Lot>{None}
    fn settlements() -> Option<&'static crate::settlement::Kit>{None}
    /// Optional static instances, planned on the same patch for streaming and physics.
    fn fixtures(_w: &World<Self>, _patch: &crate::settlement::Patch, _center: Vec2, _half: f32)
        -> Vec<crate::settlement::Lot> { vec![] }
    /// Finalize local material channels and redistribute existing scatter on a worker.
    fn dress(_w: &World<Self>, _page: &mut crate::settlement::DetailPage<'_>) {}
    /// Apply after planning. Site probes may themselves sample undecorated stands.
    fn keep_item(_w: &World<Self>, _patch: &crate::settlement::Patch, _item: &Item) -> bool { true }
    fn locations()->Option<&'static crate::location::Catalog>{None}
    fn location_biome(_sample:Vec4)->u32{1}
    const RIVERBED: bool = false;
    const CELL_DETAIL: Option<CellDetail> = None;
    /// Optional terrain lip template at slot 69, shared with climbing contacts.
    const LEDGES: bool = false;
    /// Optional rigid terrain templates (67, 68), each contained in one near tile.
    fn outcrops(_seed: i32) -> [Option<Vec3>; 2] {
        [None; 2]
    }
    const FLOWERS: [[f32; 4]; 3] = [[0.; 4]; 3];
    fn new(seed: i32) -> Self;
    fn lowland(&self) -> Vec2 {
        Vec2::splat(1e6)
    }
    fn finish_surface(_w: &World<Self>, _x: f32, _z: f32, y: f32) -> f32 {
        y
    }
    fn local_height(_w: &World<Self>, _x: f32, _z: f32, _radius: f32, y: f32) -> f32 {
        y
    }
    fn local_lake(_w: &World<Self>, _x: f32, _z: f32) -> f32 {
        10000.
    }
    fn climate(w: &World<Self>, x: f32, z: f32) -> Vec3;
    fn wear(_w: &World<Self>, _x: f32, _z: f32) -> f32 {
        0.
    }
    fn stands(_w: &World<Self>, _start: [i32; 2], _side: i32, _near: bool) -> Vec<Item> {
        vec![]
    }
    /// Near placement can include neighbours whose drift footprint crosses a tile edge.
    /// The streamer draws only objects owned by the original half-open tile.
    fn near_patch(w: &World<Self>, start: [i32; 2], side: i32) -> Vec<Item> {
        Self::stands(w, start, side, true)
    }
    /// Horizontal radii in local X/Z and peak depth, metres.
    /// Index into the project's archive. Simulation and streaming use the same choice.
    fn rock_model(_position: Vec3) -> usize {
        30
    }
    fn drift_shape(_object: &Item) -> Option<(Vec2, f32)> {
        None
    }
    fn flower(_w: &World<Self>, _p: Vec2, _rng: &mut Dice) -> Option<(usize, f32)> {
        None
    }
    // Optional interval where the material can emit non-degenerate geometry.
    const PROXY_RANGE: Option<(f32, f32)> = None;
    fn proxy(id: usize) -> (usize, Vec3) {
        (if id >= 5 { 53 } else { 52 }, Vec3::ONE)
    }
}
impl<B: Biome> World<B> {
    pub fn stands(&self, start: [i32; 2], side: i32, near: bool) -> Vec<Item> {
        B::stands(self, start, side, near)
    }
}
