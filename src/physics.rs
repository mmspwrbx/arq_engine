//! Fixed step kinematic queries. The worker samples the full resolution field independently of visual LOD.
use crate::{
    world::{Biome, Item, World},
    Vec2, Vec3,
};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
};
pub const STEP: f32 = 1. / 60.;
#[derive(Default)]
pub struct Clock {
    debt: f64,
}
impl Clock {
    pub fn advance(&mut self, elapsed: f64) -> (usize, f32) {
        self.debt += elapsed.clamp(0., 0.25) * 60.;
        let ticks = (self.debt + 1e-9).floor();
        self.debt = (self.debt - ticks).max(0.);
        (ticks as usize, self.debt as f32)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub center: Vec3,
    pub half: Vec3,
    pub yaw: f32,
    pub solid_top: bool,
}
impl Obstacle {
    fn local(&self, p: Vec3) -> Vec2 {
        let v = p - self.center;
        Vec2::from_angle(self.yaw).rotate(Vec2::new(v.x, v.z))
    }
    pub fn top(&self, p: Vec3) -> f32 {
        let d = self.local(p) / Vec2::new(self.half.x, self.half.z);
        if !self.solid_top || d.length_squared() > 1. {
            return f32::NEG_INFINITY;
        }
        self.center.y + self.half.y * (1. - d.length_squared()).sqrt()
    }
    fn contact(&self, p: Vec3, r: f32, h: f32) -> Vec2 {
        let gap = (self.center.y - p.y).max(p.y - self.center.y - h).max(0.);
        if gap >= self.half.y {
            return Vec2::ZERO;
        }
        let scale = if self.solid_top {
            (1. - (gap / self.half.y).powi(2)).sqrt()
        } else {
            1.
        };
        let axis = Vec2::new(self.half.x, self.half.z) * scale + Vec2::splat(r);
        let d = self.local(p) / axis;
        if d.length_squared() >= 1. {
            return Vec2::ZERO;
        }
        Vec2::from_angle(-self.yaw).rotate((d.try_normalize().unwrap_or(Vec2::X) - d) * axis)
    }
}
type Key = (i32, i32);
fn key(p: Vec3) -> Key {
    (
        (p.x.floor() as i32).div_euclid(32),
        (p.z.floor() as i32).div_euclid(32),
    )
}
struct Tile {
    town:crate::settlement::Patch,
    grid: Vec<Vec2>,
    obs: Vec<Obstacle>,
    ledges: HashMap<Key, Vec<crate::ledges::Flake>>,
}
fn tile<G: Biome>(w: &World<G>, (x, z): Key, shape: fn(&Item) -> Option<Obstacle>) -> Tile {
    let origin = [x * 32, z * 32];
    let town=crate::settlement::Patch::new(w,Vec2::new(origin[0] as f32+16.,origin[1] as f32+16.),18.);
    town.prepare_faces(Vec2::new(origin[0] as f32+16.,origin[1] as f32+16.));
    let mut grid = Vec::with_capacity(1089);
    for j in 0..33 {
        for i in 0..33 {
            let a = (origin[0] + i) as f32;
            let b = (origin[1] + j) as f32;
            let c = w.channel(a, b);
            grid.push(Vec2::new(town.sample(Vec2::new(a,b),w.sample_channel(a,b,c).x).0,c.x));
        }
    }
    let site = crate::location::tile(w, origin);
    let mut obs: Vec<_> = G::near_patch(w, origin, 32)
        .iter()
        .filter(|v| key(v.pos) == (x, z))
        .filter(|v| v.id >= 10 || !site.is_some_and(|s| s.clears(v.pos, 2.)))
        .filter(|v|!town.clear(crate::settlement::xz(v.pos),2.6))
        .filter(|v| G::keep_item(w, &town, v))
        .filter_map(shape)
        .collect();
    if let Some(s) = site {
        obs.extend(G::locations().unwrap().obstacles(s));
    }
    let mut ledges = HashMap::<Key, Vec<_>>::new();
    if G::LEDGES {
        for lip in crate::ledges::bake(w.seed, origin, |k| grid[k].x, |k| grid[k].y) {
            let at = (
                (lip.root.x * 0.5).floor() as i32,
                (lip.root.z * 0.5).floor() as i32,
            );
            ledges.entry(at).or_default().push(lip);
        }
    }
    Tile { town,grid, obs, ledges }
}
pub struct Neighborhood {
    tiles: HashMap<Key, std::sync::Arc<Tile>>,
    pending: HashSet<Key>,
    worker: Option<(mpsc::SyncSender<Key>, mpsc::Receiver<(Key, Tile)>)>,
}
impl Neighborhood {
    pub fn new<G: Biome>(seed: i32, shape: fn(&Item) -> Option<Obstacle>) -> Self {
        let (request, rx) = mpsc::sync_channel(9);
        let (out, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let world = World::<G>::new(seed);
            while let Ok(k) = rx.recv() {
                if out.send((k, tile(&world, k, shape))).is_err() {
                    break;
                }
            }
        });
        Self {
            tiles: HashMap::new(),
            pending: HashSet::new(),
            worker: Some((request, receive)),
        }
    }
    /// An independent body can borrow the resident immutable tiles without a worker.
    pub fn snapshot() -> Self {
        Self {
            tiles: HashMap::new(),
            pending: HashSet::new(),
            worker: None,
        }
    }
    pub fn share_from(&mut self, source: Option<&Self>) {
        assert!(self.worker.is_none());
        if let Some(source) = source {
            self.tiles.clone_from(&source.tiles)
        } else {
            self.tiles.clear()
        }
    }
    /// Keep a full square of support around a body near a streaming edge.
    pub fn covers(&self, p: Vec3, radius: f32) -> bool {
        let (x, z) = key(p - Vec3::splat(radius));
        let (end_x, end_z) = key(p + Vec3::splat(radius));
        (x..=end_x).all(|i| (z..=end_z).all(|j| self.resident(i, j)))
    }
    pub fn resident(&self, x: i32, z: i32) -> bool {
        self.tiles.contains_key(&(x, z))
    }
    pub fn update(&mut self, p: Vec3) -> bool {
        let Some((request, receive)) = &self.worker else {
            return self.tiles.contains_key(&key(p));
        };
        let (x, z) = key(p);
        while let Ok((k, tile)) = receive.try_recv() {
            self.pending.remove(&k);
            self.tiles.insert(k, tile.into());
        }
        self.tiles
            .retain(|&(i, j), _| (i - x).abs() <= 1 && (j - z).abs() <= 1);
        let mut ready = true;
        for j in -1..=1 {
            for i in -1..=1 {
                let k = (x + i, z + j);
                if !self.tiles.contains_key(&k) {
                    if !self.pending.contains(&k) && request.try_send(k).is_ok() {
                        self.pending.insert(k);
                    }
                    let a = (k.0 * 32) as f32;
                    let b = (k.1 * 32) as f32;
                    if p.x > a - 14. && p.x < a + 46. && p.z > b - 14. && p.z < b + 46. {
                        ready = false;
                    }
                }
            }
        }
        ready
    }
    pub fn count(&self) -> usize {
        self.tiles.len()
    }
    /// Visit nearby static triangles for a short camera sweep in resident tiles.
    pub fn settlement_faces(&self, lo: Vec3, hi: Vec3, emit: impl FnMut([Vec3; 3])) {
        if let Some(tile) = self.tiles.get(&key((lo + hi) * 0.5)) {
            tile.town.faces(lo, hi, emit);
        }
    }
    pub fn obstacles(&self) -> impl Iterator<Item = &Obstacle> {
        self.tiles.values().flat_map(|t| t.obs.iter())
    }
    pub fn lip(&self, p: Vec3, out: Vec3) -> Option<(Vec3, Vec3)> {
        let mut best = None;
        let mut cost = f32::INFINITY;
        let side = Vec3::Y.cross(out);
        let cells = |v: f32| ((v - 0.72) * 0.5).floor() as i32..=((v + 0.72) * 0.5).floor() as i32;
        for j in cells(p.z) {
            for i in cells(p.x) {
                let Some(tile) = self.tiles.get(&(i.div_euclid(16), j.div_euclid(16))) else {
                    continue;
                };
                let Some(group) = tile.ledges.get(&(i, j)) else {
                    continue;
                };
                for lip in group {
                    if (lip.root - p).abs().max_element() > 0.72 || lip.out.dot(out) < 0.59 {
                        continue;
                    }
                    let q = lip.seat(p);
                    let d = q - p;
                    let across = d.dot(side);
                    let depth = d.dot(out);
                    if d.y.abs() > 0.173
                        || across.abs() > 0.137
                        || !(-0.109..0.228).contains(&depth)
                    {
                        continue;
                    }
                    let score = d.y * d.y + 1.15 * across * across + 0.38 * (depth - 0.048).powi(2);
                    if score < cost && self.surface(q).x < q.y - 0.006 {
                        let [a, _, b] = lip.axes();
                        best = Some((q, b.cross(a).normalize()));
                        cost = score;
                    }
                }
            }
        }
        best
    }
    pub fn surface(&self, p: Vec3) -> Vec2 {
        let (x, z) = key(p);
        let Some(tile) = self.tiles.get(&(x, z)) else {
            return Vec2::splat(f32::NEG_INFINITY);
        };
        let q = Vec2::new(p.x - (x * 32) as f32, p.z - (z * 32) as f32);
        let i = (q.x as usize).min(31) + 33 * (q.y as usize).min(31);
        let f = q.fract();
        let g = &tile.grid;
        let mut result=g[i] + (g[i + 1] - g[i]) * f.x
            + (g[i + 33] - g[i]) * f.y
            + (g[i + 34] + g[i] - g[i + 1] - g[i + 33]) * (f.x + f.y - 1.).max(0.);
        result.x=tile.town.floor(crate::settlement::xz(p),result.x);result
    }
    pub fn floor(&self, p: Vec3) -> f32 {
        self.obstacles()
            .fold(self.surface(p).x, |y, o| y.max(o.top(p)))
    }
    pub fn resolve(&self, mut p: Vec3, r: f32, h: f32) -> Vec3 {
        for _ in 0..2 {
            for o in self.obstacles() {
                if (p.x - o.center.x).abs() > o.half.x.max(o.half.z) + r {
                    continue;
                }
                if o.solid_top {
                    continue;
                }
                let d = o.contact(p, r, h);
                p.x += d.x;
                p.z += d.y;
            }
        }
        self.tiles.get(&key(p)).map_or(p,|t|t.town.push(p,r))
    }
    pub fn sweep(&self, start: Vec3, end: Vec3, r: f32) -> f32 {
        let n = (start.distance(end) / r.max(0.05)).ceil() as usize;
        let blocked = |f| {
            let q = start.lerp(end, f);
            self.tiles.get(&key(q)).is_some_and(|t|t.town.push(q,r)!=q) || q.y - r < self.surface(q).x
                || self.obstacles().any(|o| {
                    (q - o.center).abs().x < o.half.x.max(o.half.z) + r
                        && o.contact(q - Vec3::Y * r, r, 2. * r) != Vec2::ZERO
                })
        };
        for i in 1..=n {
            let mut hi = i as f32 / n as f32;
            if blocked(hi) {
                let mut lo = (i - 1) as f32 / n as f32;
                // Refine only the hit interval. Quantizing to the previous sample
                // caused a full lens radius of camera movement at a grazing contact.
                for _ in 0..8 {
                    let mid = (lo + hi) * 0.5;
                    if blocked(mid) {
                        hi = mid
                    } else {
                        lo = mid
                    }
                }
                return lo;
            }
        }
        1.
    }
    pub fn ray(&self, start: Vec3, end: Vec3) -> Option<Vec3> {
        let t = self.sweep(start, end, 0.001);
        (t < 1.).then(|| start.lerp(end, t))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed() {
        for fps in [30, 60, 144] {
            let mut c = Clock::default();
            let n: usize = (0..fps * 10).map(|_| c.advance(1. / fps as f64).0).sum();
            assert_eq!(n, 600);
        }
    }
    #[test]
    fn lens_sweep_finds_first_contact() {
        let (request, _jobs) = mpsc::sync_channel(1);
        let (_worker, receive) = mpsc::channel();
        let tile = Tile {
            town: Default::default(),
            ledges: HashMap::new(),
            grid: vec![Vec2::ZERO; 1089],
            obs: vec![Obstacle {
                center: Vec3::new(4., 1., 2.),
                half: Vec3::new(0.35, 2., 0.35),
                yaw: 0.,
                solid_top: false,
            }],
        };
        let scene = Neighborhood {
            tiles: HashMap::from([((0, 0), tile.into())]),
            pending: HashSet::new(),
            worker: Some((request, receive)),
        };
        let start = Vec3::new(1., 1., 2.);
        for d in [3., 3.51, 5.9, 8.2, 12.76] {
            let hit = scene.sweep(start, start + Vec3::X * d, 0.18) * d;
            assert!((hit - 2.47).abs() < 0.001, "{hit}");
        }
        assert_eq!(scene.sweep(start, start + Vec3::Z, 0.18), 1.);
        assert!((scene.sweep(start, start - Vec3::Y, 0.18) - 0.82).abs() < 0.001);
    }
    #[test]
    fn sweep_between_spokes() {
        let a = Vec3::new(0.13, 0., 0.35);
        let mesh = Support::new(&[[a, a + Vec3::Y, a + Vec3::X * 0.02]]);
        let o = Obstacle {
            center: Vec3::ZERO,
            half: Vec3::ONE,
            yaw: 0.,
            solid_top: true,
        };
        let b = Vec3::Z * 0.07;
        assert!(mesh.blocks_step(&o, Vec3::Y * 0.215, b, 0.335, 1.555));
        assert!(!mesh.blocks_step(&o, Vec3::Y * 1.01, b, 0.335, 1.555));
        assert!(!mesh.blocks_step(&o, b, Vec3::ZERO, 0.335, 1.555));
    }
    #[test]
    fn collision() {
        let o = Obstacle {
            center: Vec3::ZERO,
            half: Vec3::ONE,
            yaw: 0.,
            solid_top: true,
        };
        assert!((o.top(Vec3::ZERO) - 1.).abs() < 1e-5);
        assert!(o.contact(Vec3::X, 0.3, 1.).x > 0.29);
        assert_eq!(o.contact(Vec3::Y * 2., 0.3, 1.), Vec2::ZERO);
    }
}

// Local XZ index for exact upward contact on repeated scenery meshes.
pub struct Support {
    faces: Vec<[Vec3; 3]>,
    cells: Vec<Vec<[Vec3; 3]>>,
    min: Vec2,
    scale: Vec2,
}
impl Support {
    pub fn new(tris: &[[Vec3; 3]]) -> Self {
        let mut lo = Vec2::splat(f32::MAX);
        let mut hi = -lo;
        for v in tris.iter().flatten() {
            let p = Vec2::new(v.x, v.z);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let scale = Vec2::splat(32.) / (hi - lo).max(Vec2::splat(0.001));
        let mut cells = vec![vec![]; 1024];
        for &t in tris {
            let p = t.map(|v| (Vec2::new(v.x, v.z) - lo) * scale);
            let a = p[0].min(p[1]).min(p[2]);
            let b = p[0].max(p[1]).max(p[2]);
            for y in a.y as usize..=(b.y as usize).min(31) {
                for x in a.x as usize..=(b.x as usize).min(31) {
                    cells[y * 32 + x].push(t);
                }
            }
        }
        Self {
            faces: tris.to_vec(),
            cells,
            min: lo,
            scale,
        }
    }
    /// Horizontal sweep of the body above the step. Clip each triangle to
    /// the cylinder height, then intersect its projected edges with the path.
    /// Existing overlaps must not lock a traveller against the wall.
    pub fn blocks_step(
        &self,
        o: &Obstacle,
        start: Vec3,
        end: Vec3,
        radius: f32,
        height: f32,
    ) -> bool {
        let scale = Vec2::new(o.half.x, o.half.z);
        let a = o.local(start);
        let b = o.local(end);
        let bottom = (start.y - o.center.y) / o.half.y;
        let ceiling = bottom + height / o.half.y;
        let r2 = radius * radius;
        let distance = |x: Vec2, p: Vec2, q: Vec2| {
            let e = q - p;
            let t = ((x - p).dot(e) / e.length_squared().max(1e-14)).clamp(0., 1.);
            x.distance_squared(p + e * t)
        };
        let mut hit = false;
        for tri in &self.faces {
            let mut verts = [Vec2::ZERO; 6];
            let mut n = 0;
            let mut p = tri[2];
            for &q in tri {
                let mut add = |v: Vec3| {
                    verts[n] = Vec2::new(v.x, v.z) * scale;
                    n += 1;
                };
                for plane in if q.y > p.y {
                    [bottom, ceiling]
                } else {
                    [ceiling, bottom]
                } {
                    if (p.y < plane && q.y > plane) || (p.y > plane && q.y < plane) {
                        add(p.lerp(q, (plane - p.y) / (q.y - p.y)));
                    }
                }
                if q.y >= bottom && q.y <= ceiling {
                    add(q);
                }
                p = q;
            }
            if n == 0 {
                continue;
            }
            let mut prev = verts[n - 1];
            for &v in &verts[..n] {
                if distance(a, prev, v) < r2 {
                    return false;
                }
                hit |= distance(b, prev, v) < r2 || distance(v, a, b) < r2;
                prev = v;
            }
        }
        hit
    }
    pub fn height(&self, p: Vec2) -> f32 {
        let c = (p - self.min) * self.scale;
        if c.min_element() < 0. || c.max_element() >= 32. {
            return f32::NEG_INFINITY;
        }
        let mut best = f32::NEG_INFINITY;
        for &[a, b, d] in &self.cells[c.y as usize * 32 + c.x as usize] {
            let proj = |v: Vec3| Vec2::new(v.x, v.z);
            let v = proj(b - a);
            let w = proj(d - a);
            let r = p - proj(a);
            let det = v.perp_dot(w);
            if det.abs() < 1e-8 {
                continue;
            }
            let u = r.perp_dot(w) / det;
            let t = v.perp_dot(r) / det;
            if u >= 0. && t >= 0. && t + u <= 1. {
                best = best.max(a.y + u * (b.y - a.y) + t * (d.y - a.y));
            }
        }
        best
    }
}
impl Neighborhood {
    pub fn ground(&self, p: Vec3, support: Option<&Support>) -> f32 {
        self.ground_with(p, |_| support)
    }
    pub fn ground_with<'a>(&self, p: Vec3, support: impl Fn(Vec3) -> Option<&'a Support>) -> f32 {
        let mut y = self.surface(p).x;
        for o in self.obstacles() {
            if !o.solid_top || (p.x - o.center.x).abs() > o.half.x.max(o.half.z) * 2. {
                continue;
            }
            if (p.z - o.center.z).abs() > o.half.x.max(o.half.z) * 2. {
                continue;
            }
            let Some(mesh) = support(o.center) else {
                y = y.max(o.top(p));
                continue;
            };
            let v = o.local(p) / Vec2::new(o.half.x, o.half.z);
            y = y.max(o.center.y + o.half.y * mesh.height(v));
        }
        y
    }
}
