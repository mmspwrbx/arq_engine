use super::*;
use glam::Vec2;
use std::{
    collections::{BTreeMap, HashSet},
    sync::{mpsc, Arc, Mutex},
};
use world::{hash, smoothstep, Dice, World};
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> isize;
    fn SetThreadPriority(thread: isize, priority: i32) -> i32;
}
pub const CELLS: usize = 1089;
// A near tile uploads one extra layer of obstacle relief. Keep the 5x5
// parent normals after all full tiles. Only the near shader uses stride 4.
const NEAR_LAYERS: usize = 4;
const fn page_start(slot: usize) -> usize {
    if slot < SLOTS[0] {
        slot * NEAR_LAYERS
    } else {
        SLOTS[0] * NEAR_LAYERS + (slot - SLOTS[0]) * 3
    }
}
const PARENT_BASE: usize = page_start(COUNT);
const GRID: usize = 3 * CELLS * 16;
pub const MAX_UPLOAD: usize = 12;
const SLOTS: [usize; 4] = [156, 86, 86, 220];
const CAP: [usize; 4] = [2304 + crate::ledges::BUDGET, 2112, 8256, 1];
pub const COUNT: usize = 548;
pub const TOTAL: usize = 156 * CAP[0] + 86 * 2112 + 86 * 8256 + 220;
// Each near page has a 5 x 5 patch of parent normals. Pack 36 patches
// per array layer. Their lifetime is exactly that of the corresponding slot.
const PARENT_BYTES: usize = 25 * 16;
pub const GRID_LAYERS: usize = PARENT_BASE + SLOTS[0].div_ceil(36);
pub const STAGE: usize = GRID + 8256 * 64 + PARENT_BYTES;
type Pose = [f32; 16];
#[derive(Clone, Copy, Hash, Eq, PartialEq, Ord, PartialOrd, Debug)]
pub struct Key(pub u8, pub i32, pub i32);
impl Key {
    fn alternate(self) -> Option<Self> {
        match self.0 {
            2 | 3 => Some(Self(5 - self.0, self.1, self.2)),
            _ => None,
        }
    }
    fn step(self) -> i32 {
        [1, 8, 16, 16][self.0 as usize]
    }
    fn size(self) -> i32 {
        self.step() * 32
    }
    fn distance(self, p: Vec2) -> f32 {
        let half = self.size() as f32 * 0.5;
        let c = Vec2::new(self.1 as f32 + half, self.2 as f32 + half);
        ((p - c).abs() - Vec2::splat(half)).max(Vec2::ZERO).length()
    }
}
struct Part {
    model: usize,
    end: f32,
    start: u32,
    n: u32,
    center: Vec3,
    extent: Vec3,
}
struct Chunk {
    bridges: Vec<crate::settlement::Lot>,
    site: Option<crate::location::Site>,
    key: Key,
    grid: Vec<Vec4>,
    poses: Vec<Pose>,
    parts: Vec<Part>,
    ms: f32,
}
fn pose(pos: Vec3, size: Vec3, yaw: f32, extra: [f32; 4]) -> Pose {
    let (s, c) = yaw.sin_cos();
    [
        c * size.x,
        0.,
        s * size.z,
        pos.x,
        0.,
        size.y,
        0.,
        pos.y,
        -s * size.x,
        0.,
        c * size.z,
        pos.z,
        extra[0],
        extra[1],
        extra[2],
        extra[3],
    ]
}
fn coarse(grid: &[Vec4], q: Vec2, stride: usize) -> f32 {
    let cell = (q / stride as f32).clamp(Vec2::ZERO, Vec2::splat((32 / stride) as f32 - 0.0001));
    let f = cell.fract();
    let k = (cell.x as usize + 33 * cell.y as usize) * stride;
    let (a, b, c, d) = (
        grid[k].x,
        grid[k + stride].x,
        grid[k + 33 * stride].x,
        grid[k + 34 * stride].x,
    );
    a + (b - a) * f.x + (c - a) * f.y + (f.x + f.y - 1.).max(0.) * (d + a - b - c)
}
impl crate::settlement::DetailPage<'_> {
    /// Thin existing scatter groups on the owning page before publication.
    pub fn thin(&mut self, model:usize, keep:impl Fn(Vec3)->bool){
        self.groups[model].retain(|v|keep(Vec3::new(v[3],v[7],v[11])));
    }
    pub fn count(&self, range: std::ops::Range<usize>) -> usize {
        self.groups[range].iter().map(Vec::len).sum()
    }
    /// Move one instance within a compatible template family, retaining the
    /// page's original instance count and the supplied seasonal metadata.
    pub fn relocate(
        &mut self,
        from: usize,
        to: usize,
        point: Vec2,
        scale: Vec3,
        yaw: f32,
        data: [f32; 4],
    ) -> bool {
        let q = point - self.origin;
        if q.min_element() < 0. || q.max_element() >= 32. || self.groups[from].pop().is_none() {
            return false;
        }
        let y = coarse(self.surface, q, 1);
        let v = pose(Vec3::new(point.x,y,point.y),scale,yaw,data);
        self.groups[to].insert(0,v);
        true
    }
}
// Retention from the one-metre terrain stencil. Opposing samples cancel
// linear slopes. A hollow closed in both directions retains more water than a rut.
fn retention(center: f32, l: f32, r: f32, u: f32, d: f32) -> f32 {
    let x = (l - center) + (r - center);
    let z = (u - center) + (d - center);
    ((x + z) * 1.6 + x.min(z) * 2.8).clamp(-1., 1.)
}
// A compact elliptical height field and its analytic X/Z derivatives.
// Strongest lobe wins, so a group of stones can't sum into a snow hill.
fn stamp(patch: &mut [Vec4], origin: Vec2, v: &world::Item, axes: Vec2, peak: f32) {
    let centre = Vec2::new(v.pos.x, v.pos.z);
    let at = centre - origin;
    let r = axes.max_element();
    let (sn, cs) = v.angle.sin_cos();
    let axis = Vec2::new(cs, -sn);
    let side = Vec2::new(sn, cs);
    for j in ((at.y - r).ceil() as i32).max(0)..=((at.y + r).floor() as i32).min(32) {
        for i in ((at.x - r).ceil() as i32).max(0)..=((at.x + r).floor() as i32).min(32) {
            let q = (origin + Vec2::new(i as f32, j as f32)) - centre;
            let uv = Vec2::new(q.dot(axis), q.dot(side)) / axes;
            let f = 1. - uv.length_squared();
            if f <= 0. {
                continue;
            }
            let h = peak * f * f;
            let cell = &mut patch[(j * 33 + i) as usize];
            if h > cell.x {
                let grad = (-4. * peak * f) * (axis * (uv.x / axes.x) + side * (uv.y / axes.y));
                *cell = Vec4::new(h, grad.x, grad.y, 0.);
            }
        }
    }
}
// Terrain and water poses are page origins, never scatter roots.
fn scatter_margin(model: usize) -> Option<f32> {
    match model {
        0 | 41 | 42 => None,
        33..=40 => Some(0.24),
        _ => Some(1.7),
    }
}
fn build<Bm: Biome>(w: &World<Bm>, key: Key) -> Chunk {
    let begin = Instant::now();
    let Key(band, x0, z0) = key;
    let near = band == 0;
    let site = if near {
        crate::location::tile(w, [x0, z0])
    } else {
        None
    };
    let origin = Vec2::new(x0 as f32, z0 as f32);
    let step = key.step() as f32;
    let mut town=if band<3 {crate::settlement::Patch::new(w,origin+Vec2::splat(16.*step),17.*step)}else{Default::default()};
    if near { town.prepare_faces(origin+Vec2::splat(16.)); }
    let mut grid = vec![Vec4::ZERO; CELLS * if near { NEAR_LAYERS } else { 3 }];
    let (mut lo, mut hi, mut wet) = (f32::MAX, f32::MIN, false);
    let mut undergrowth=Vec::new();
    let mut groups: [Vec<Pose>; 70] = std::array::from_fn(|_| vec![]);
    let meta = [origin.x, origin.y, 0., step];
    let base = Vec3::new(origin.x, 0., origin.y);
    let transform = pose(base, Vec3::new(step, 1., step), 0., meta);
    groups[if near { 0 } else { 42 }].push(transform);
    if near {
        for (i, point) in Bm::outcrops(w.seed).into_iter().enumerate() {
            if let Some(p) = point {
                let q = Vec2::new(p.x, p.z) - origin;
                if q.min_element() >= 0. && q.max_element() < step * 32. {
                    groups[67 + i].push(pose(p, Vec3::ONE, 0., meta));
                }
            }
        }
    }
    for j in 0..33 {
        for i in 0..33 {
            let k = i + 33 * j;
            let x = origin.x + i as f32 * step;
            let z = origin.y + j as f32 * step;
            let ch = w.channel(x, z);
            let mut data = w.sample_channel(x, z, ch);
            data.x=town.sample(Vec2::new(x,z),data.x).0;
            grid[k] = data;
            grid[CELLS + k].w = ch.x;
            wet |= data.x <= ch.x + 0.08;
            lo = lo.min(data.x);
            hi = hi.max(data.x.max(ch.x));
        }
    }
    for j in 0usize..33 {
        for i in 0usize..33 {
            let k = i + 33 * j;
            let dx = grid[j * 33 + i.saturating_sub(1)].x - grid[j * 33 + (i + 1).min(32)].x;
            let dz = grid[j.saturating_sub(1) * 33 + i].x - grid[(j + 1).min(32) * 33 + i].x;
            let normal = Vec3::new(dx, step * 2., dz).normalize();
            grid[CELLS + k] = normal.extend(grid[CELLS + k].w);
            if near {
                let x = origin.x + i as f32;
                let z = origin.y + j as f32;
                let trail = Bm::wear(w, x, z).max(town.sample(Vec2::new(x,z),grid[k].x).1);
                let a = grid[k];
                grid[2 * CELLS + k] = Vec4::new(
                    w.rockiness(a.z, normal.y),
                    trail,
                    // Relative shore elevation already lives in layers 0.x minus 1.w.
                    if i > 0 && i < 32 && j > 0 && j < 32 {
                        retention(
                            a.x,
                            grid[k - 1].x,
                            grid[k + 1].x,
                            grid[k - 33].x,
                            grid[k + 33].x,
                        )
                    } else {
                        0.
                    },
                    town.openness(Vec2::new(x, z)),
                );
            }
        }
    }
    if near && wet {
        groups[41].push(transform)
    }
    if band != 3 {
        let objects = if near {
            Bm::near_patch(w, [x0, z0], key.size())
        } else {
            w.stands([x0, z0], key.size(), false)
        };
        for v in objects {
            let item = v.id;
            let p = v.pos;
            #[cfg(feature = "editor")]
            if let Some(&[_, density, _, _]) = crate::editor::PROFILE.get() {
                if item < 10
                    && hash((p.x * 32.) as i32, w.seed, (p.z * 32.) as i32) % 100 >= density as u32
                {
                    continue;
                }
            }
            let local = Vec2::new(p.x, p.z) - origin;
            if town.clear(Vec2::new(p.x,p.z),2.6) || !Bm::keep_item(w, &town, &v) {continue}
            if near {
                if let Some((axes, peak)) = Bm::drift_shape(&v) {
                    stamp(&mut grid[3 * CELLS..], origin, &v, axes, peak);
                }
                if local.min_element() < 0. || local.max_element() >= 32. {
                    continue;
                }
            }
            if let Some(lot)=(item <= 9 && band<=1).then(|| Bm::alternative(w,&v)).flatten() {
                // Shrubs only occur on near pages. Their parent tree owns a medium page.
                if item==9 && near { undergrowth.push(lot); } else if item<9 && band==1 { town.add_instance(lot); }
            } else if item < 9 {
                let extra = [p.y, item as f32 * 0.125, 0., 1.];
                if near {
                    groups[2 + item].push(pose(p, v.scale, v.angle, meta));
                    for model in [11 + item, 20 + item] {
                        groups[model].push(pose(p, v.scale, v.angle, extra))
                    }
                } else if band == 1 {
                    let mid = coarse(&grid, local / step, 1);
                    let far = coarse(&grid, local / step, 2);
                    groups[43 + item].push(pose(
                        p,
                        v.scale,
                        v.angle,
                        [p.y, extra[1], mid - p.y, far - mid],
                    ))
                } else {
                    let (model, scale) = Bm::proxy(item);
                    let s = v.scale * scale;
                    groups[model].push(pose(
                        Vec3::new(p.x, coarse(&grid, local / step, 1), p.z),
                        s,
                        v.angle,
                        extra,
                    ))
                }
            } else {
                groups[if item == 9 { 29 } else { Bm::rock_model(p) }].push(pose(
                    p,
                    v.scale,
                    v.angle,
                    [0., 0., 0., 1.],
                ))
            }
            if near {
                let rr = if item == 10 { 2 } else { 4 };
                for j in -rr..=rr {
                    for i in -rr..=rr {
                        let x = local.x.round() as i32 + i;
                        let z = local.y.round() as i32 + j;
                        if !(0..33).contains(&x) || !(0..33).contains(&z) {
                            continue;
                        }
                        let offset = Vec2::new(x as f32, z as f32).distance(local);
                        let g = &mut grid[2 * CELLS + (x + z * 33) as usize];
                        g.w = g.w.min(0.54 + 0.46 * smoothstep(0.3, rr as f32, offset));
                        g.y = g.y.max(1. - smoothstep(0.32, 1.7, offset));
                    }
                }
            }
        }
    }
    if near {
        let mut rng = Dice::new(hash(x0, w.seed + 791, z0));
        for j in 0..16 {
            for i in 0..16 {
                let k = 2 * (i + j * 33);
                let a = grid[k];
                let n = grid[CELLS + k];
                if a.x < n.w - 1. || n.y < 0.51 {
                    continue;
                }
                let p = Vec3::new(origin.x + (i * 2) as f32, 0., origin.y + (j * 2) as f32);
                // The static mesh bounds do not include the elevation fetched by the vertex shader.
                // Supply its vertical envelope for the compute frustum test, including the coarse morph.
                let (mut bottom, mut top) = (a.x, a.x);
                for dz in 0..3 {
                    for dx in 0..3 {
                        let q = Vec2::new((i * 2 + dx) as f32, (j * 2 + dz) as f32);
                        let y = grid[k + dx + dz * 33].x;
                        let z = coarse(&grid, q, 8);
                        bottom = bottom.min(y.min(z));
                        top = top.max(y.max(z));
                    }
                }
                let mut v = pose(p, Vec3::ONE, 0., meta);
                v[7] = (top + bottom) * 0.5;
                v[15] = (top - bottom) * 0.5;
                for m in [1, 31, 32] {
                    groups[m].push(v)
                }
                if a.w < -0.5
                    || a.x < n.w + 0.1
                    || grid[2 * CELLS + k].x > 0.29
                    || grid[2 * CELLS + k].y > 0.38
                {
                    continue;
                }
                let q = Vec2::new(p.x + rng.r(0.1, 1.9), p.z + rng.r(0.1, 1.9));
                if let Some((id, d)) = Bm::flower(w, q, &mut rng) {
                    let count = if d > 0.34 { 1 + rng.i(4) } else { 1 };
                    for _ in 0..count {
                        let q = q + Vec2::from_angle(rng.f() * 6.283185) * rng.r(0., 0.79);
                        let pt = q - origin;
                        if pt.min_element() < 0. || pt.max_element() >= 32. {
                            continue;
                        }
                        let f = 33 + 2 * id + rng.i(2) as usize;
                        let span = Bm::FLOWERS[id];
                        groups[f].push(pose(
                            Vec3::new(q.x, coarse(&grid, pt, 1), q.y),
                            Vec3::new(1., rng.r(0.91, 1.31), 1.),
                            rng.f() * 6.283185,
                            span,
                        ))
                    }
                } else if rng.f() < 0.045 {
                    groups[39 + rng.i(2) as usize].push(pose(
                        Vec3::new(q.x, coarse(&grid, q - origin, 1), q.y),
                        Vec3::ONE,
                        rng.f() * 6.283185,
                        [4., 11., 0., 0.],
                    ))
                }
            }
        }
    }
    // Independent RNG, same triangle interpolation as the visible one-metre grid.
    // Append after the authored layers so optional scatter cannot evict other instances.
    if near && wet && Bm::RIVERBED {
        let mut remaining =
            (CAP[0] - crate::ledges::BUDGET).saturating_sub(groups.iter().map(Vec::len).sum());
        let mut rng = Dice::new(hash(x0, w.seed + 1197, z0));
        let level = |q: Vec2| {
            let k = q.x as usize + 33 * q.y as usize + CELLS;
            let f = q.fract();
            let [a, b, c, d] = [k, k + 1, k + 33, k + 34].map(|i| grid[i].w);
            a + (b - a) * f.x + (c - a) * f.y + (f.x + f.y - 1.).max(0.) * (d + a - b - c)
        };
        // Populate only the shallow, slow side of a shore. Never share RNG
        // with pondweed or with the on-land flower/rock scatter.
        let mut shore = Dice::new(hash(x0, w.seed + 1829, z0));
        for j in 0..16 {
            for i in 0..16 {
                let cell = Vec2::new(2. * i as f32, 2. * j as f32);
                let centre = origin + cell + Vec2::ONE;
                let patch = w.noise.get_noise_2d(centre.x + 170., centre.y - 92.);
                let drift = smoothstep(
                    -0.23,
                    0.33,
                    patch + 0.48 * w.detail.get_noise_2d(centre.x, centre.y),
                );
                let fen = w.fen_weight(centre.x, centre.y);
                if shore.f() > 0.19 + 0.64 * drift + 0.21 * fen {
                    continue;
                }
                let kind = if patch < 0.04 { 66 } else { 65 };
                for _ in 0..1 + shore.i(3) {
                    if remaining == 0 {
                        break;
                    }
                    let q = cell + Vec2::new(shore.r(0.01, 1.99), shore.r(0.01, 1.99));
                    let y = coarse(&grid, q, 1);
                    let surface = level(q);
                    if surface > 38. || !(-0.57..=0.32).contains(&(y - surface)) {
                        continue;
                    }
                    let p = origin + q;
                    let k = q.x.round() as usize + 33 * q.y.round() as usize;
                    if grid[CELLS + k].y < 0.77
                        || grid[2 * CELLS + k].y > 0.37
                        || w.sea(p.x, p.y) < 0.
                        || w.current(p.x, p.y).0.length() > 0.57
                    {
                        continue;
                    }
                    let size = shore.r(0.78, 1.19);
                    groups[kind].push(pose(
                        Vec3::new(p.x, y, p.y),
                        Vec3::new(size, size * shore.r(0.87, 1.17), size),
                        shore.f() * std::f32::consts::TAU,
                        [3., 11., 4., 11.],
                    ));
                    remaining -= 1;
                }
            }
        }
        for patch in 0..166 {
            let center = Vec2::new(rng.f(), rng.f()) * 32.;
            let depth = level(center) - coarse(&grid, center, 1);
            if !(-0.15..=3.85).contains(&depth) {
                continue;
            }
            let loc = origin + center;
            let weed = rng.f() < 0.31 + 0.31 * w.detail.get_noise_2d(loc.x * 2., loc.y * 2.);
            let size = rng.r(0.12, 0.48);
            let variety = (hash(x0, patch, z0) % 101) as f32 * 0.01;
            for j in 0..3 + rng.i(7) {
                if remaining == 0 {
                    break;
                }
                let delta = Vec2::from_angle(rng.f() * std::f32::consts::TAU)
                    * (-2. * rng.f().max(1e-6).ln()).sqrt();
                let q = center + delta * Vec2::new(0.55, 0.35);
                if q.min_element() < 0. || q.max_element() >= 32. {
                    continue;
                }
                let p = origin + q;
                let y = coarse(&grid, q, 1);
                let depth = level(q) - y;
                let yaw = rng.f() * std::f32::consts::TAU;
                if weed {
                    if !(0.14..=2.65).contains(&depth) {
                        continue;
                    }
                    let (flow, foam) = w.current(p.x, p.y);
                    if foam > 0.48 {
                        continue;
                    }
                    let h = (depth * 0.87).min(rng.r(0.19, 0.89));
                    let width = rng.r(0.57, 1.14) * (h * 3.4).min(1.);
                    groups[63].push(pose(
                        Vec3::new(p.x, y - 0.025, p.y),
                        Vec3::new(width, h, width),
                        yaw,
                        [flow.x, flow.y, variety, -1.],
                    ));
                } else {
                    if depth < -0.09 {
                        continue;
                    }
                    let r = size * if j == 0 { 1. } else { rng.r(0.16, 0.58) };
                    groups[64].push(pose(
                        Vec3::new(p.x, y - r * 0.11, p.y),
                        Vec3::new(1., rng.r(0.38, 0.72), rng.r(0.53, 0.96)) * r,
                        yaw,
                        [0., 0., 0., 1.],
                    ));
                }
                remaining -= 1;
            }
        }
    }
    if near && Bm::LEDGES {
        for f in crate::ledges::bake(w.seed, [x0, z0], |k| grid[k].x, |k| grid[CELLS + k].w) {
            let [x, y, z] = f.axes();
            groups[69].push([
                x.x, y.x, z.x, f.root.x, x.y, y.y, z.y, f.root.y, x.z, y.z, z.z, f.root.z,
                origin.x, origin.y, 0., 0.,
            ]);
        }
    }
    // Sample one extra point outside each edge only for shading. Placement
    // and its RNG must use the historical field, even at the boundary.
    let height = |i: i32, j: i32| {
        if (0..=32).contains(&i) && (0..=32).contains(&j) {
            grid[(j * 33 + i) as usize].x
        } else {
            let p=origin+Vec2::new(i as f32,j as f32)*step;
            town.sample(p,w.sample_at(p.x,p.y).x).0
        }
    };
    let mut border = Vec::with_capacity(128);
    for j in 0..=32 {
        for i in 0..=32 {
            if i == 0 || j == 0 || i == 32 || j == 32 {
                let (l, r, u, d) = (
                    height(i - 1, j),
                    height(i + 1, j),
                    height(i, j - 1),
                    height(i, j + 1),
                );
                let n = Vec3::new(l - r, 2. * step, u - d).normalize();
                let k = (j * 33 + i) as usize;
                border.push((k, n, retention(grid[k].x, l, r, u, d)));
            }
        }
    }
    // Match the parent grid's central differences, including at the tile border.
    // Keep placement and all RNG upstream. The third layer is free on 8 m pages.
    let mut parent = Vec::new();
    if band <= 1 {
        let stride = if near { 8 } else { 2 };
        for j in (0..=32).step_by(stride as usize) {
            for i in (0..=32).step_by(stride as usize) {
                let n = Vec3::new(
                    height(i - stride, j) - height(i + stride, j),
                    2. * step * stride as f32,
                    height(i, j - stride) - height(i, j + stride),
                )
                .normalize();
                let k = (j * 33 + i) as usize;
                parent.push(n.extend(grid[CELLS + k].w));
            }
        }
    }
    if near {
        grid.extend(parent);
    } else if band == 1 {
        town.pack_trails(origin, &mut grid[2 * CELLS..]);
        for (index, n) in parent.into_iter().enumerate() {
            grid[2 * CELLS + (index / 17) * 33 + index % 17] = n;
        }
    }
    for (idx, n, basin) in border {
        if near {
            grid[2 * CELLS + idx].z = basin;
        }
        let k = CELLS + idx;
        grid[k] = n.extend(grid[k].w);
    }
    // The alpha channel of obstacle relief is unused. 9+9 bits of signed
    // flow plus 6 bits of whitewater are exact integers in an R32 float.
    // Write after all drift stamps. Water vertices fetch without filtering.
    if near && wet {
        for k in 0..CELLS {
            let p = origin + Vec2::new((k % 33) as f32, (k / 33) as f32);
            let (v, foam) = w.current(p.x, p.y);
            let sn = |x: f32| ((x * 60.).round().clamp(-255., 255.) as i32 + 256) as u32;
            grid[3 * CELLS + k].w =
                (sn(v.x) | (sn(v.y) << 9) | (((foam.clamp(0., 1.) * 63.).round() as u32) << 18))
                    as f32;
        }
    }
    if near {
        let (surface, rest) = grid.split_at_mut(CELLS);
        let (normal, rest) = rest.split_at_mut(CELLS);
        Bm::dress(w, &mut crate::settlement::DetailPage {
            patch: &town, origin, surface, normal, material: &mut rest[..CELLS], groups: &mut groups,
        });
    }
    let mut poses = vec![];
    let mut parts = vec![];
    let half = step * 16.;
    let center = base + Vec3::new(half, (lo + hi) * 0.5, half);
    let extent = Vec3::new(
        half + 10.,
        (hi - lo) * 0.5 + if near { 38. } else { 65. },
        half + 10.,
    );
    for (m, mut group) in groups.into_iter().enumerate() {
        // Cull only after scatter, keeping all subsequent draws of the RNG intact.
        if let Some(s) = site {
            let margin = match m {
                1 | 31 | 32 => 2.8,
                2..=29 => 2.,
                33..=40 => 0.5,
                _ => -1.,
            };
            if margin >= 0. {
                group.retain(|v| !s.clears(Vec3::new(v[3], v[7], v[11]), margin));
            }
        }
        if matches!(m, 1 | 31 | 32) {
            group.retain(|v| !town.clear_grass(Vec2::new(v[3], v[11]) + Vec2::ONE));
        } else if let Some(margin) = scatter_margin(m) {
            group.retain(|v| !town.clear(Vec2::new(v[3], v[11]), margin));
        }
        if group.is_empty() {
            continue;
        }
        parts.push(Part {
            model: m,
            end: 0.,
            start: poses.len() as u32,
            n: group.len() as u32,
            center,
            extent,
        });
        poses.extend(group);
    }
    // The 8 m ring overlaps near pages. Only this ring owns these cells.
    // Append after normal placement, without consuming any random numbers.
    if let Some(detail) = Bm::CELL_DETAIL.filter(|_| band == 1) {
        let start = poses.len();
        'cells: for j in 0..32 {
            for i in 0..32 {
                if poses.len() >= CAP[1] {
                    break 'cells;
                }
                let k = i + j * 33;
                let corners = [grid[k], grid[k + 1], grid[k + 33], grid[k + 34]];
                let density = (detail.density)(corners);
                if density <= 0. {
                    continue;
                }
                let [a, b, c, d] = corners.map(|v| v.x);
                let root = base + Vec3::new(i as f32 * step, a, j as f32 * step);
                if town.clear(Vec2::new(root.x+4.,root.z+4.),5.7){continue}
                // The affine basis fits triangle ABC. The vertex shader adds
                // the fourth corner correction across the B-C diagonal.
                let delta = d + a - b - c;
                let mut v = pose(root, Vec3::ONE, 0., [delta, density, 0., delta.abs()]);
                v[4] = (b - a) / step;
                v[6] = (c - a) / step;
                poses.push(v);
            }
        }
        if poses.len() > start {
            parts.push(Part {
                model: detail.model,
                end: detail.range.1 + half * std::f32::consts::SQRT_2,
                start: start as u32,
                n: (poses.len() - start) as u32,
                center,
                extent,
            });
        }
    }
    Chunk {
        // The 8 m ring owns each complete crossing once, including its near pages.
        bridges: if band == 1 { town.bridge_lots(origin) } else { undergrowth },
        site,
        key,
        grid,
        parts,
        poses,
        ms: begin.elapsed().as_secs_f32() * 1000.,
    }
}
struct Resident {
    bridges: Vec<crate::settlement::Lot>,
    site: Option<crate::location::Site>,
    slot: usize,
    batches: Vec<Draw>,
}
pub struct Stream {
    tx: mpsc::SyncSender<(u64, i32, Key)>,
    rx: mpsc::Receiver<(u64, Chunk)>,
    pub seed: i32,
    active: HashSet<Key>,
    live: BTreeMap<Key, Resident>,
    free: [Vec<usize>; 4],
    pub waiting: usize,
    pub generation: f32,
    pub total_ms: f32,
    pub bytes: usize,
    pub stale: usize,
    epoch: Arc<std::sync::atomic::AtomicU64>,
    pub counts: [usize; 4],
    pub uploads: usize,
    pub dropped: usize,
    last: (i32, i32),
    wanted: Vec<Key>,
    dirty: bool,
    pub changed: bool,
}
fn start(slot: usize) -> usize {
    let mut m = slot;
    let mut pos = 0;
    for b in 0..4 {
        let n = m.min(SLOTS[b]);
        pos += n * CAP[b];
        m -= n
    }
    pos
}
impl Stream {
    pub(super) fn bridges(&self) -> impl Iterator<Item = &crate::settlement::Lot> + Clone {
        self.live.values().flat_map(|v| &v.bridges)
    }
    pub(super) fn sites(&self) -> impl Iterator<Item = crate::location::Site> + '_ {
        self.live.values().filter_map(|v| v.site)
    }
    pub fn new<Bm: Biome>(seed: i32) -> Self {
        let epoch = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let (tx, jobs) = mpsc::sync_channel::<(u64, i32, Key)>(12);
        let jobs = Arc::new(Mutex::new(jobs));
        let (done, rx) = mpsc::sync_channel(24);
        for _ in 0..std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(2).clamp(2, 6))
            .unwrap_or(3)
        {
            let done = done.clone();
            let rx = jobs.clone();
            let epoch = epoch.clone();
            std::thread::spawn(move || {
                // Streaming must yield to the render and presentation threads.
                unsafe {
                    SetThreadPriority(GetCurrentThread(), -1);
                }
                let mut world = World::<Bm>::new(seed);
                loop {
                    let job = rx.lock().unwrap().recv();
                    let Ok((serial, s, k)) = job else { break };
                    if serial != epoch.load(std::sync::atomic::Ordering::Acquire) {
                        continue;
                    }
                    if s != world.seed {
                        world = World::<Bm>::new(s)
                    }
                    if done.send((serial, build(&world, k))).is_err() {
                        break;
                    }
                }
            });
        }
        Self {
            tx,
            rx,
            seed,
            active: Default::default(),
            live: Default::default(),
            free: std::array::from_fn(|i| {
                let a = SLOTS[..i].iter().sum::<usize>();
                (a..a + SLOTS[i]).rev().collect()
            }),
            waiting: 0,
            generation: 0.,
            total_ms: 0.,
            bytes: 0,
            stale: 0,
            epoch,
            counts: [0; 4],
            uploads: 0,
            dropped: 0,
            last: (i32::MIN, 0),
            wanted: vec![],
            dirty: true,
            changed: false,
        }
    }
    fn cancel(&mut self) {
        self.epoch.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        self.active.clear();
    }
    pub fn reset(&mut self, seed: i32) {
        for (k, v) in std::mem::take(&mut self.live) {
            self.free[k.0 as usize].push(v.slot)
        }
        self.cancel();
        self.seed = seed;
        self.last = (i32::MIN, 0);
        self.dirty = true;
    }
    pub fn inflight(&self) -> usize {
        self.active.len()
    }
    fn schedule(&mut self, p: Vec2) {
        let cell = ((p.x / 8.).floor() as i32, (p.y / 8.).floor() as i32);
        let rescheduled = self.last != cell;
        if rescheduled {
            if self.last.0 != i32::MIN
                && (cell.0.abs_diff(self.last.0) > 8 || cell.1.abs_diff(self.last.1) > 8)
            {
                self.cancel();
            }
            self.last = cell;
            let mut order = Vec::with_capacity(COUNT);
            for (level, side, reach) in [(0u8, 32, 165.), (1, 256, 968.), (2, 512, 3650.)] {
                #[cfg(feature = "editor")]
                let reach = crate::editor::PROFILE
                    .get()
                    .map_or(reach, |p| f32::min(reach, p[2] as f32));
                let n = (reach / side as f32) as i32 + 1;
                let x = (p.x / side as f32).floor() as i32;
                let z = (p.y / side as f32).floor() as i32;
                for j in -n..=n {
                    for i in -n..=n {
                        let mut k = Key(level, (x + i) * side, (z + j) * side);
                        let d = k.distance(p);
                        if d > reach {
                            continue;
                        }
                        // Hysteresis lies fully outside the last visible crown (1840 m).
                        // Promote on approach, delay demotion by 40 m to avoid page churn.
                        if level == 2 && d > 1960. && (d > 2000. || !self.live.contains_key(&k)) {
                            k.0 = 3
                        }
                        order.push((
                            (d + if level == 1 {
                                62.
                            } else if level == 2 {
                                140.
                            } else {
                                0.
                            }) as u32,
                            k,
                        ))
                    }
                }
            }
            order.sort_unstable();
            self.wanted = order.iter().map(|v| v.1).collect();
            let required: HashSet<_> = self.wanted.iter().copied().collect();
            self.live.retain(|k, v| {
                // Retain the old terrain tile until its replacement can be submitted.
                if required.contains(k)
                    || k.alternate().is_some_and(|other| required.contains(&other))
                {
                    true
                } else {
                    self.free[k.0 as usize].push(v.slot);
                    self.dirty = true;
                    false
                }
            });
        }
        if self.waiting == 0
            && !self.dirty
            && self.wanted.len() == self.live.len()
            && self.active.is_empty()
            && !self.wanted.is_empty()
            && !rescheduled
        {
            return;
        }
        self.waiting = 0;
        for &k in &self.wanted {
            if self.live.contains_key(&k) {
                continue;
            }
            self.waiting += 1;
            if !self.active.contains(&k)
                && self.active.len() < 24
                && self
                    .tx
                    .try_send((
                        self.epoch.load(std::sync::atomic::Ordering::Relaxed),
                        self.seed,
                        k,
                    ))
                    .is_ok()
            {
                self.active.insert(k);
            }
        }
    }
    pub unsafe fn update(
        &mut self,
        d: &Device,
        c: vk::CommandBuffer,
        pos: Vec3,
        library: &[Draw],
        draws: &mut Vec<Draw>,
        pages: Image,
        instances: vk::Buffer,
        st: vk::Buffer,
        ptr: *mut u8,
    ) {
        self.uploads = 0;
        self.generation = 0.;
        self.total_ms = 0.;
        self.bytes = 0;
        self.stale = 0;
        self.schedule(Vec2::new(pos.x, pos.z));
        let mut images = vec![];
        let mut buffers = vec![];
        while buffers.len() < MAX_UPLOAD {
            let Ok((seed, chunk)) = self.rx.try_recv() else {
                break;
            };
            self.total_ms += chunk.ms;
            self.generation = self.generation.max(chunk.ms);
            if seed != self.epoch.load(std::sync::atomic::Ordering::Relaxed) {
                self.stale += 1;
                continue;
            }
            let k = chunk.key;
            self.active.remove(&k);
            if !self.wanted.contains(&k) || self.live.contains_key(&k) {
                self.stale += 1;
                continue;
            }
            let b = k.0 as usize;
            let Some(slot) = self.free[b].pop() else {
                self.dropped += 1;
                continue;
            };
            if let Some(other) = k.alternate() {
                if let Some(old) = self.live.remove(&other) {
                    self.free[other.0 as usize].push(old.slot)
                }
            }
            let base = start(slot);
            let src = buffers.len() * STAGE;
            let page = page_start(slot);
            let layers = page_start(slot + 1) - page;
            let page_bytes = layers * CELLS * 16;
            self.bytes += page_bytes + chunk.poses.len() * 64;
            let mut poses = chunk.poses;
            assert!(poses.len() <= CAP[b], "instance page overflow");
            let mut batches = vec![];
            for part in chunk.parts {
                let id = part.model;
                let mut draw = library[id];
                if matches!(id, 0..=10 | 31 | 32 | 41 | 42 | 67..=69) {
                    for p in &mut poses[part.start as usize..(part.start + part.n) as usize] {
                        p[14] = page as f32;
                        if matches!(id, 0 | 67..=69) {
                            // Negative parent layer identifies a rigid outcrop with local mesh heights.
                            let layer = (PARENT_BASE + slot / 36) as f32;
                            p[15] = if id == 0 { layer } else { -layer };
                        }
                    }
                }
                draw.slot = slot;
                draw.n = part.n;
                draw.base = base as u32 + part.start;
                draw.center = part.center;
                draw.extent = part.extent;
                draw.cast = match id {
                    0 | 30 | 61 | 62 | 67..=69 => 1,
                    20..=28 => 3,
                    _ => 0,
                };
                draw.end = match id {
                    1 => 134.,
                    2..=19 | 29 => 135.,
                    30 | 61 | 62 => 124.,
                    31 => 70.,
                    32 => 45.,
                    33..=40 | 63 | 65 | 66 => 78.,
                    64 => 94.,
                    69 => 56.,
                    _ => part.end,
                };
                batches.push(draw)
            }
            if b == 0 {
                let offset = src + STAGE - PARENT_BYTES;
                self.bytes += PARENT_BYTES;
                ptr::copy_nonoverlapping(
                    chunk.grid[NEAR_LAYERS * CELLS..].as_ptr().cast::<u8>(),
                    ptr.add(offset),
                    PARENT_BYTES,
                );
                images.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(offset as u64)
                        .image_subresource(
                            sub(Aspect::COLOR, 0, 1)
                                .base_array_layer((PARENT_BASE + slot / 36) as u32),
                        )
                        .image_offset(vk::Offset3D {
                            x: (slot % 6 * 5) as i32,
                            y: (slot / 6 % 6 * 5) as i32,
                            z: 0,
                        })
                        .image_extent(vk::Extent3D {
                            width: 5,
                            height: 5,
                            depth: 1,
                        }),
                );
            }
            ptr::copy_nonoverlapping(chunk.grid.as_ptr().cast::<u8>(), ptr.add(src), page_bytes);
            ptr::copy_nonoverlapping(
                poses.as_ptr().cast::<u8>(),
                ptr.add(src + page_bytes),
                poses.len() * 64,
            );
            images.push(
                vk::BufferImageCopy::default()
                    .buffer_offset(src as u64)
                    .image_subresource(
                        sub(Aspect::COLOR, 0, layers as u32).base_array_layer(page as u32),
                    )
                    .image_extent(pages.extent),
            );
            buffers.push(
                vk::BufferCopy::default()
                    .src_offset((src + page_bytes) as u64)
                    .dst_offset((base * 64) as u64)
                    .size((poses.len() * 64) as u64),
            );
            self.live.insert(
                k,
                Resident {
                    bridges: chunk.bridges,
                    site: chunk.site,
                    slot,
                    batches,
                },
            );
            self.dirty = true;
            self.uploads += 1;
        }
        if !buffers.is_empty() {
            let transition = |before, after, access| {
                d.cmd_pipeline_barrier(
                    c,
                    P::ALL_COMMANDS,
                    P::ALL_COMMANDS,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[vk::ImageMemoryBarrier::default()
                        .image(pages.im)
                        .old_layout(before)
                        .new_layout(after)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .subresource_range(range(Aspect::COLOR, 0, 1, pages.layers))
                        .src_access_mask(A::MEMORY_WRITE | A::MEMORY_READ)
                        .dst_access_mask(access)],
                )
            };
            transition(
                L::SHADER_READ_ONLY_OPTIMAL,
                L::TRANSFER_DST_OPTIMAL,
                A::TRANSFER_WRITE,
            );
            d.cmd_copy_buffer_to_image(c, st, pages.im, L::TRANSFER_DST_OPTIMAL, &images);
            transition(
                L::TRANSFER_DST_OPTIMAL,
                L::SHADER_READ_ONLY_OPTIMAL,
                A::SHADER_READ,
            );
            d.cmd_copy_buffer(c, st, instances, &buffers);
            d.cmd_pipeline_barrier(
                c,
                P::TRANSFER,
                P::COMPUTE_SHADER | P::VERTEX_INPUT,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(A::TRANSFER_WRITE)
                    .dst_access_mask(A::SHADER_READ | A::VERTEX_ATTRIBUTE_READ)],
                &[],
                &[],
            );
        }
        self.waiting = self.waiting.saturating_sub(self.uploads);
        self.changed = self.dirty;
        if self.dirty {
            self.dirty = false;
            draws.clear();
            self.counts = [0; 4];
            for (k, v) in &self.live {
                self.counts[k.0 as usize] += 1;
                draws.extend_from_slice(&v.batches)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detail_moves_stay_in_tile_and_preserve_budget() {
        let patch = crate::settlement::Patch::default();
        let grid = vec![Vec4::splat(2.); CELLS];
        let mut material = grid.clone();
        let mut groups = [vec![], vec![[0.; 16]], vec![]];
        let mut page = crate::settlement::DetailPage {
            patch: &patch,
            origin: Vec2::splat(-32.),
            surface: &grid,
            normal: &grid,
            material: &mut material,
            groups: &mut groups,
        };
        assert!(!page.relocate(1, 2, Vec2::ZERO, Vec3::ONE, 0., [0.; 4]));
        assert_eq!(page.count(1..2), 1);
        let p = Vec2::new(-32., -0.5);
        assert!(page.relocate(1, 2, p, Vec3::ONE, 0., [0.; 4]));
        assert!(!page.relocate(1, 2, p, Vec3::ONE, 0., [0.; 4]));
        assert_eq!(page.count(0..3), 1);
        let v = groups[2][0];
        assert_eq!([v[3], v[7], v[11]], [-32., 2., -0.5]);
    }

    #[test]
    fn guarded_sites_are_owned_once_in_reverse_tile_order() {
        use crate::location::{Catalog, Template};
        struct Patch;
        impl Biome for Patch {
            const NOISE: [f32; 4] = Plain::NOISE;
            fn new(_: i32) -> Self {
                Self
            }
            fn climate(_: &World<Self>, _: f32, _: f32) -> Vec3 {
                Vec3::ZERO
            }
            fn finish_surface(_: &World<Self>, _: f32, _: f32, _: f32) -> f32 {
                7.
            }
            fn locations() -> Option<&'static Catalog> {
                static CAT: std::sync::OnceLock<Catalog> = std::sync::OnceLock::new();
                Some(CAT.get_or_init(||{
                    let mut c=Catalog::default();
                    c.insert(Template::parse("ARQ-LOCATION 1 98 15 0 50 15 5 0 48 100 64 15 0.4 all\nARQ-SCENE\t2\t0\t100\t2\t0 100 3650 0 120 104 0\n1\t0\tTest\tProp\tCrate\t0 0 0\t0 0 0\t1 1 1\t-\t-\n").unwrap()).unwrap();
                    c
                }))
            }
        }
        let world = World::<Patch>::new(17);
        let cat = Patch::locations().unwrap();
        let site = (-4..=4).find_map(|x| cat.probe(&world, x, 0).site).unwrap();
        let mut keys = vec![];
        for i in 0..4 {
            for j in 0..4 {
                keys.push(Key(0, site.id.x * 128 + i * 32, j * 32));
            }
        }
        for _ in 0..2 {
            keys.reverse();
            let world = World::<Patch>::new(17);
            let mut found = vec![];
            for &k in &keys {
                let chunk = build(&world, k);
                if let Some(s) = chunk.site {
                    found.push(s);
                    for part in chunk
                        .parts
                        .iter()
                        .filter(|part| matches!(part.model, 1 | 31 | 32))
                    {
                        for m in &chunk.poses[part.start as usize..(part.start + part.n) as usize] {
                            assert!(!site.clears(Vec3::new(m[3], m[7], m[11]), 2.8));
                        }
                    }
                }
            }
            assert_eq!(found, vec![site]);
        }
        assert!(build(&world, Key(1, 0, 0)).site.is_none());
    }
    struct Plain;
    impl Biome for Plain {
        const NOISE: [f32; 4] = [0.016, 0.008, 0.05, 0.09];
        fn new(_: i32) -> Self {
            Self
        }
        fn climate(_: &World<Self>, _: f32, _: f32) -> Vec3 {
            Vec3::new(0.35, 0.23, 0.71)
        }
    }
    #[test]
    fn surface_cells_follow_both_triangles_and_have_one_owner() {
        struct Detail;
        impl Biome for Detail {
            const NOISE: [f32; 4] = Plain::NOISE;
            const CELL_DETAIL: Option<world::CellDetail> = Some(world::CellDetail {
                model: 71,
                range: (25., 180.),
                density: |_| 0.75,
            });
            fn new(_: i32) -> Self {
                Self
            }
            fn climate(_: &World<Self>, _: f32, _: f32) -> Vec3 {
                Vec3::ZERO
            }
        }
        let w = World::<Detail>::new(42);
        let mut roots = HashSet::new();
        for x in [-256, 0] {
            let key = Key(1, x, -256);
            let tile = build(&w, key);
            let part = tile.parts.last().unwrap();
            assert_eq!((part.model, part.n), (71, 1024));
            assert!(tile.poses.len() <= CAP[1]);
            assert_eq!(tile.poses, build(&w, key).poses);
            for v in &tile.poses[part.start as usize..] {
                assert!(roots.insert((v[3] as i32, v[11] as i32)));
                assert_eq!(v[13], 0.75);
                let root = Vec2::new(v[3] - x as f32, v[11] + 256.);
                for (u, z) in [(0., 0.), (2., 3.), (6., 6.), (7.5, 7.5)] {
                    let p = (root + Vec2::new(u, z)) / 8.;
                    let h = v[7] + u * v[4] + z * v[6] + v[12] * ((u + z) / 8. - 1.).max(0.);
                    assert!((h - coarse(&tile.grid, p, 1)).abs() < 0.0001);
                }
            }
        }
        for band in [0, 2, 3] {
            assert!(!build(&w, Key(band, 0, 0))
                .parts
                .iter()
                .any(|p| p.model == 71));
        }
    }

    #[test]
    fn riverbed_is_stable_and_anchored() {
        struct Pool<const CM: i32>;
        impl<const CM: i32> Biome for Pool<CM> {
            const NOISE: [f32; 4] = Plain::NOISE;
            const RIVERBED: bool = true;
            fn new(_: i32) -> Self {
                Self
            }
            fn climate(_: &World<Self>, _: f32, _: f32) -> Vec3 {
                Vec3::ZERO
            }
            fn finish_surface(w: &World<Self>, x: f32, z: f32, _: f32) -> f32 {
                w.channel(x, z).x - CM as f32 * 0.01
            }
        }
        for seed in [1070, 42, 98765] {
            let w = World::<Pool<80>>::new(seed);
            let tile = build(&w, Key(0, 32, -32));
            assert_eq!(tile.poses, build(&w, Key(0, 32, -32)).poses);
            assert!(tile.poses.len() <= CAP[0]);
            assert!(!tile.parts.iter().any(|p| matches!(p.model, 65 | 66)));
            let bank = World::<Pool<28>>::new(seed);
            let mut found = [false; 2];
            for x in [-32, 0, 32, 64] {
                let key = Key(0, x, -32);
                let shore = build(&bank, key);
                assert_eq!(shore.poses, build(&bank, key).poses);
                assert!(shore.poses.len() <= CAP[0]);
                for p in shore.parts.iter().filter(|p| matches!(p.model, 65 | 66)) {
                    found[p.model as usize - 65] = true;
                    for pose in &shore.poses[p.start as usize..(p.start + p.n) as usize] {
                        let q = Vec2::new(pose[3] - x as f32, pose[11] + 32.);
                        assert!((pose[7] - coarse(&shore.grid, q, 1)).abs() < 0.001);
                        assert!(bank.current(pose[3], pose[11]).0.length() <= 0.57);
                    }
                }
            }
            assert_eq!(found, [true; 2], "shore seed {seed}");
            for model in [63, 64] {
                let part = tile.parts.iter().find(|p| p.model == model).unwrap();
                for pose in &tile.poses[part.start as usize..(part.start + part.n) as usize] {
                    let q = Vec2::new(pose[3] - 32., pose[11] + 32.);
                    assert!(q.min_element() >= 0. && q.max_element() < 32.);
                    let base = coarse(&tile.grid, q, 1);
                    assert!(pose[7] < base && pose[7] > base - 0.06);
                    if model == 63 {
                        assert!(pose[5] < 0.8 && pose[15] == -1.)
                    }
                }
            }
        }
    }
    #[test]
    fn snow_banks_share_edges_and_do_not_stack() {
        let mut a = vec![Vec4::ZERO; CELLS];
        let mut b = a.clone();
        let tree = world::Item {
            id: 1,
            pos: Vec3::new(-0.4, 8., 14.1),
            scale: Vec3::ONE,
            angle: 0.72,
        };
        let shape = Vec2::new(2.2, 1.8);
        stamp(&mut a, Vec2::new(-32., 0.), &tree, shape, 0.28);
        stamp(&mut b, Vec2::ZERO, &tree, shape, 0.28);
        for j in 0..33 {
            assert_eq!(a[32 + j * 33], b[j * 33]);
        }
        let before = b.clone();
        stamp(&mut b, Vec2::ZERO, &tree, shape, 0.21);
        assert_eq!(before, b);
        assert!(b[14 * 33].x > 0.20 && b[14 * 33].x <= 0.28);
        assert_eq!(b[14 * 33 + 3], Vec4::ZERO);
    }
    #[test]
    fn water_retention() {
        assert_eq!(retention(3., 2., 4., 3., 3.), 0.);
        assert!(retention(0., 0.1, 0.1, 0.1, 0.1) > retention(0., 0., 0., 0.1, 0.1));
        assert!(retention(1., 0.9, 0.9, 0.9, 0.9) < 0.);
    }
    #[test]
    fn clearing_a_trail_at_the_page_origin_keeps_water_and_terrain() {
        for id in [0, 41, 42] {
            assert_eq!(scatter_margin(id), None);
        }
        assert_eq!(scatter_margin(2), Some(1.7));
        assert_eq!(scatter_margin(40), Some(0.24));
    }
    #[test]
    fn shared_edges_and_coarse_samples() {
        let w = World::<Plain>::new(72);
        let a = build(&w, Key(0, -32, 0));
        let b = build(&w, Key(0, 0, 0));
        let c = build(&w, Key(1, 0, 0));
        let d = build(&w, Key(2, 0, 0));
        for j in 0..17 {
            for i in 0..17 {
                assert_eq!(c.grid[2 * CELLS + i + j * 33], d.grid[CELLS + i + j * 33]);
            }
        }
        for i in 0..33 {
            assert_eq!(
                a.grid[2 * CELLS + i * 33 + 32].z,
                b.grid[2 * CELLS + i * 33].z
            );
            assert_eq!(a.grid[i * 33 + 32], b.grid[i * 33]);
            assert_eq!(a.grid[CELLS + i * 33 + 32], b.grid[CELLS + i * 33])
        }
        for i in 0..=4 {
            for j in 0..=4 {
                assert_eq!(b.grid[(i + j * 33) * 8], c.grid[i + j * 33]);
                assert_eq!(
                    b.grid[NEAR_LAYERS * CELLS + i + j * 5],
                    c.grid[CELLS + i + j * 33]
                );
            }
        }
    }
    #[test]
    fn hold_old_tile_while_changing_detail() {
        let mut s = Stream::new::<Plain>(23);
        let old = Key(3, 0, 0);
        let slot = s.free[3].pop().unwrap();
        s.live.insert(
            old,
            Resident {
                bridges: vec![],
                site: None,
                slot,
                batches: vec![],
            },
        );
        s.schedule(Vec2::ZERO);
        assert!(s.live.contains_key(&old));
        assert!(s.wanted.contains(&old.alternate().unwrap()));
        let epoch = s.epoch.load(std::sync::atomic::Ordering::Acquire);
        s.schedule(Vec2::new(7000., 6000.));
        assert!(!s.live.contains_key(&old));
        assert!(s.free[3].contains(&slot));
        assert_ne!(s.epoch.load(std::sync::atomic::Ordering::Acquire), epoch);
    }
    #[test]
    fn skyline_keeps_warm_page_at_boundary() {
        let mut s = Stream::new::<Plain>(23);
        let k = Key(2, 0, 0);
        let slot = s.free[2].pop().unwrap();
        s.live.insert(
            k,
            Resident {
                bridges: vec![],
                site: None,
                slot,
                batches: vec![],
            },
        );
        s.schedule(Vec2::new(-1976., 0.));
        assert!(s.wanted.contains(&k));
        s.schedule(Vec2::new(-2016., 0.));
        assert!(s.wanted.contains(&k.alternate().unwrap()));
        assert!(s.live.contains_key(&k));
    }
    #[test]
    fn resident_ranges_partition_the_buffer() {
        assert_eq!(SLOTS.iter().sum::<usize>(), COUNT);
        assert_eq!(start(COUNT), TOTAL);
        for i in 0..COUNT {
            assert!(start(i + 1) > start(i));
            let n = page_start(i + 1) - page_start(i);
            assert_eq!(n, if i < SLOTS[0] { 4 } else { 3 });
            assert!(n * CELLS * 16 + 64 * (start(i + 1) - start(i)) + PARENT_BYTES <= STAGE);
        }
    }
    #[test]
    fn worker_reset_discards_previous_residents() {
        let mut s = Stream::new::<Plain>(23);
        s.schedule(Vec2::ZERO);
        assert!(s.waiting > 0 && s.active.len() <= 24);
        s.reset(24);
        assert!(s.active.is_empty());
        s.schedule(Vec2::new(3400., -860.));
        let mut n = [0; 4];
        for k in &s.wanted {
            n[k.0 as usize] += 1;
        }
        for i in 0..4 {
            assert!(n[i] <= SLOTS[i]);
        }
        assert_eq!(s.seed, 24);
    }
}
