//! Multi-page locations. Planning reads only unmodified terrain, before scatter.
use crate::{
    world::{hash, smoothstep, Biome, World},
    Vec2, Vec3,
};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
};
pub(crate) mod geometry;
mod trails;
pub const VERSION: i32 = 1;
#[derive(Debug)]
pub struct Asset {
    pub name: String,
    pub role: String,
    pub min: Vec3,
    pub max: Vec3,
    pub door: Vec2,
    pub steps: f32,
    pub rise: f32,
    pub gap: f32,
    pub grade: f32,
    pub limit: usize,
    pub interior: String,
    pub walls: Vec<[f32; 4]>,
    pub sockets: Vec<(String, Vec3)>,
}
impl Asset {
    pub fn parse(line: &str) -> Option<Self> {
        let mut f = line.split_whitespace();
        let name = f.next()?.to_string();
        let role = f.next()?.to_string();
        if !name.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let mut v = || f.next()?.parse::<f32>().ok().filter(|x| x.is_finite());
        let min = Vec3::new(v()?, v()?, v()?);
        let max = Vec3::new(v()?, v()?, v()?);
        let door = Vec2::new(v()?, v()?);
        let steps = v()?;
        let rise = v()?;
        let gap = v()?;
        let grade = v()?;
        if (max - min).min_element() <= 0. || (max - min).max_element() > 100. || gap < 0. {
            return None;
        }
        let limit = f.next()?.parse().ok()?;
        let interior = f.next()?.to_string();
        let mut walls = vec![];
        let mut sockets = vec![];
        for w in f.next()?.split('|').filter(|w| *w != "-") {
            let mut a = w.split(',').map(|x| x.parse::<f32>().ok());
            walls.push([a.next()??, a.next()??, a.next()??, a.next()??])
        }
        for h in f.next()?.split('|') {
            let mut a = h.split(',');
            let k = a.next()?.to_string();
            let mut n = || a.next()?.parse::<f32>().ok();
            sockets.push((k, Vec3::new(n()?, n()?, n()?)))
        }
        Some(Self {
            name,
            role,
            min,
            max,
            door,
            steps,
            rise,
            gap,
            grade,
            limit,
            interior,
            walls,
            sockets,
        })
    }
}
#[derive(Clone, Debug)]
pub struct Lot {
    pub id: u64,
    pub model: usize,
    pub pos: Vec3,
    pub yaw: f32,
    pub rate: f32,
}
impl Lot {
    pub fn point(&self, local: Vec2) -> Vec2 {
        xz(self.pos) + Vec2::from_angle(-self.yaw).rotate(local)
    }
    pub fn local(&self, p: Vec2) -> Vec2 {
        Vec2::from_angle(self.yaw).rotate(p - xz(self.pos))
    }
    pub fn socket_id(&self, key: &str) -> u64 {
        stable(self.id, key)
    }
    pub fn distance(&self, a: &Asset, p: Vec2) -> f32 {
        let mut hi = xz(a.max);
        let mut lo = xz(a.min);
        if a.role == "flow" {
            hi.x = 4.38
        }
        if a.role == "wind" {
            lo.x = lo.x.max(-4.6);
            hi.x = hi.x.min(4.6)
        }
        let q = self.local(p);
        q.distance(q.clamp(lo, hi))
    }
}
fn stable(mut id: u64, key: &str) -> u64 {
    for b in key.bytes() {
        id = (id ^ b as u64).wrapping_mul(1099511628211)
    }
    id
}
pub fn xz(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}
fn at(p: Vec2, h: f32) -> Vec3 {
    Vec3::new(p.x, h, p.y)
}
#[derive(Clone, Debug)]
pub struct Road(pub Vec3, pub Vec3, pub f32);
impl Road {
    pub fn nearest(&self, p: Vec2) -> (f32, f32) {
        let ab = xz(self.1 - self.0);
        let t = ((p - xz(self.0)).dot(ab) / ab.length_squared().max(0.0001)).clamp(0., 1.);
        let a = self.0.lerp(self.1, t);
        (xz(a).distance(p), a.y)
    }
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub id: u64,
    pub center: Vec3,
    pub lots: Vec<Lot>,
    pub roads: Vec<Road>,
}
impl Plan {
    pub fn terrain(&self, c: &Kit, p: Vec2, mut y: f32) -> (f32, f32) {
        let mut trail = 0f32;
        let mut closest = 10.;
        for r in &self.roads {
            let (d, target) = r.nearest(p);
            let edge = d - r.2;
            if edge < closest {
                closest = edge;
                y = y + (target - y) * (1. - smoothstep(0., 1.9, edge));
            }
            trail = trail.max(1. - smoothstep(-0.45, 0.42, edge))
        }
        for lot in &self.lots {
            let a = &c.assets[lot.model];
            if matches!(a.role.as_str(), "dock" | "boat") {
                continue;
            }
            let d = lot.distance(a, p);
            let blend = if a.role == "flow" {
                if lot.local(p).x > 4.38 {
                    0.47
                } else {
                    8.
                }
            } else {
                2.65
            };
            if a.role == "flow" {
                let q = lot.local(p);
                if q.x > 4.38 && q.x < 7.5 && q.y.abs() < 3. {
                    let cut = smoothstep(4.38, 4.68, q.x)
                        * (1. - smoothstep(6.6, 7.5, q.x))
                        * (1. - smoothstep(1.7, 3., q.y.abs()));
                    y = y.min(lot.pos.y - 0.8 * cut);
                }
            }
            let terrace = if a.role == "flow" {
                let q = lot.local(p);
                1.32 * ((q.y - 4.85) / 6.15).clamp(0., 1.) * smoothstep(-1.51, -0.75, q.x)
            } else {
                0.
            };
            if d < blend {
                y += (lot.pos.y + terrace - y) * (1. - smoothstep(0., blend, d));
            }
        }
        (y, trail)
    }
    pub fn clears(&self, c: &Kit, p: Vec2, m: f32) -> bool {
        self.roads.iter().any(|r| r.nearest(p).0 < r.2 + m) || self.clears_lot(c, p, m)
    }
    fn clears_lot(&self, c: &Kit, p: Vec2, m: f32) -> bool {
        self.lots.iter().any(|l| {
            let a = &c.assets[l.model];
            let v = l.local(p);
            v.distance(v.clamp(xz(a.min), xz(a.max))) < m + 0.38
        })
    }
}
type Cell = Arc<OnceLock<Result<Arc<Plan>, &'static str>>>;
pub struct Kit {
    pub assets: Vec<Asset>,
    pub(crate) palettes:usize,
    pub density: u32,
    pub spacing: f32,
    pub capacity: usize,
    pub relief: f32,
    root: std::path::PathBuf,
    network: trails::Network,
    hulls: Vec<OnceLock<geometry::Hull>>,
    cache: Mutex<BTreeMap<(i32, i32, i32), Cell>>,
}
impl Kit {
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut text = std::fs::read_to_string(root.join("catalog.txt")).map_err(|e| e.to_string())?;
        // The optional landform kit uses a single shared texture pair.
        let base=text.lines().filter(|l| !l.is_empty()&&!l.starts_with('#')).count();
        let extra=root.join("landforms.txt");
        if extra.is_file(){text.push('\n');text.push_str(&std::fs::read_to_string(extra).map_err(|e|e.to_string())?);}
        let mut assets = vec![];
        for line in text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let a = Asset::parse(line).ok_or_else(|| format!("bad asset {line}"))?;
            // Trestles use a centred 4 m bay with the deck at y=0.
            if a.role == "bridge" && (a.min.z != -2. || a.max.z != 2.) {
                return Err(format!("invalid bridge bay length {}", a.name));
            }
            if !root.join(format!("{}.arqm", a.name)).is_file() {
                return Err(format!("missing model {}", a.name));
            }
            assets.push(a)
        }
        let cfg = std::fs::read_to_string(root.join("layout.txt")).map_err(|e| e.to_string())?;
        let mut opt = cfg.split_whitespace();
        let mut n = || {
            opt.next()
                .and_then(|v| v.parse::<u32>().ok())
                .ok_or("bad layout")
        };
        let density = n()?.min(100);
        let spacing = n()?.clamp(480, 1600) as f32;
        let capacity = n()?.clamp(3, 20) as usize;
        let relief = n()?.clamp(20, 180) as f32 / 100.;
        // Optional per-model count overrides, e.g. ID=0 disables just that asset.
        for rule in opt {
            let (id, value) = rule.split_once('=').ok_or("bad count override")?;
            let a = assets
                .iter_mut()
                .find(|a| a.name == id)
                .ok_or("unknown model")?;
            a.limit = value
                .parse::<usize>()
                .map_err(|_| "bad count")?
                .min(a.limit);
        }
        if assets.is_empty() || assets.len() > 64 {
            return Err("invalid static kit size".into());
        }
        Ok(Self {
            root: root.to_owned(),
            network: Default::default(),
            hulls: (0..assets.len()).map(|_| OnceLock::new()).collect(),
            palettes:assets.len().min(base+1),
            assets,
            density,
            spacing,
            capacity,
            relief,
            cache: Default::default(),
        })
    }
    pub fn probe<B: Biome>(&self, w: &World<B>, x: i32, z: i32) -> Result<Arc<Plan>, &'static str> {
        let cell = {
            let mut cache = self.cache.lock().unwrap();
            if cache.len() > 512 {
                cache.clear()
            }
            cache.entry((w.seed, x, z)).or_default().clone()
        };
        cell.get_or_init(|| self.plan(w, x, z).map(Arc::new))
            .clone()
    }
    pub fn nearby<B: Biome>(&self, w: &World<B>, p: Vec2, r: f32) -> Vec<Arc<Plan>> {
        let mut plans = vec![];
        let ext = self.spacing * 0.32 + 90. + r;
        let lo = ((p - Vec2::splat(ext)) / self.spacing).ceil().as_ivec2();
        let hi = ((p + Vec2::splat(ext)) / self.spacing).floor().as_ivec2();
        for z in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                if let Ok(s) = self.probe(w, x, z) {
                    if (p - xz(s.center)).abs().max_element() <= 90. + r {
                        plans.push(s)
                    }
                }
            }
        }
        plans
    }
    pub fn plan<B: Biome>(&self, w: &World<B>, x: i32, z: i32) -> Result<Plan, &'static str> {
        let salt = hash(x, w.seed ^ VERSION, z);
        if salt % 100 >= self.density {
            return Err("Density");
        }
        let id = ((salt as u64) << 32) | hash(z, w.seed ^ 0x5271, x) as u64;
        let base = Vec2::new(x as f32, z as f32) * self.spacing;
        let mut ranked = vec![];
        for i in 0..44 {
            let h = hash(i, salt as i32, 37);
            let p = base
                + Vec2::new((h & 65535) as f32, (h >> 16) as f32) * (self.spacing * 0.56 / 65536.)
                - Vec2::splat(self.spacing * 0.28);
            if p.length() < 116. || w.basin_near(p,110.).is_some() {
                continue;
            }
            let a = w.sample_at(p.x, p.y);
            if a.x - w.channel(p.x, p.y).x < 0.44 || a.z > 0.42 {
                continue;
            }
            let mut worst = 0f32;
            let mut room = 0;
            for j in 0..8 {
                let v = p + Vec2::from_angle(j as f32 * std::f32::consts::FRAC_PI_4) * 18.;
                let d = w.sample_at(v.x, v.y).x;
                if d - w.channel(v.x, v.y).x > 0.28 && (d - a.x).abs() < 2.4 {
                    room += 1
                }
                worst = worst.max((d - a.x).abs())
            }
            if room >= 5 {
                let shore = w
                    .sea(p.x, p.y)
                    .min(w.terminal_lake(p.x, p.y, ((p.x - 124.) / B::WATER.basin).round()))
                    .min(w.water_dist(p.x, p.y).x);
                let bonus = if (26.0..58.).contains(&shore) {
                    1.5
                } else {
                    0.
                };
                ranked.push((
                    worst.min(5.) - bonus + a.w.max(0.) * 2. - room as f32 * 0.48,
                    p,
                    a.x,
                    h,
                ))
            }
        }
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, p, y, h) in ranked.into_iter().take(6) {
            if B::outcrops(w.seed)
                .iter()
                .flatten()
                .any(|v| xz(*v).distance(p) < 100.)
            {
                continue;
            }
            if let Some(cat) = B::locations().filter(|t| !t.is_empty()) {
                let ix = (p / 128.).floor().as_ivec2();
                if (-1..=1).any(|a| {
                    (-1..=1).any(|b| {
                        cat.probe(w, ix.x + a, ix.y + b)
                            .site
                            .is_some_and(|s| xz(s.anchor).distance(p) < 89.)
                    })
                }) {
                    continue;
                }
            }
            let mut plan = Plan {
                id,
                center: at(p, y),
                lots: vec![],
                roads: vec![Road(at(p, y), at(p, y), 4.15)],
            };
            let ang = (h % 314) as f32 * 0.01;
            let dir = Vec2::from_angle(ang);
            let mut trunk = vec![(0., plan.center)];
            for s in [-1., 1.] {
                let mut prev = plan.center;
                for k in 1..=12 {
                    let u = s * k as f32 * 4.;
                    let q = p + dir.rotate(Vec2::new(u, 1.27 * (u * 0.105).sin()));
                    let hy = w.sample_at(q.x, q.y).x;
                    if (hy - prev.y).abs() > 1.02 || !dry(w, xz(prev), q, prev.y, hy) {
                        break;
                    }
                    let end = at(q, hy);
                    plan.roads.push(Road(prev, end, 1.57));
                    trunk.push((u, end));
                    prev = end
                }
            }
            let mut add = |role: &str, u: f32, side: f32, key: i32| {
                let Some((_, join)) = trunk
                    .iter()
                    .min_by(|a, b| (a.0 - u).abs().total_cmp(&(b.0 - u).abs()))
                else {
                    return;
                };
                if (join.distance(plan.center) - u.abs()).abs() > 3.5 {
                    return;
                }
                if role == "market" && !plan.lots.iter().any(|l| self.assets[l.model].role == "hub")
                {
                    return;
                }
                let choices: Vec<_> = self
                    .assets
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.role == role)
                    .collect();
                let k = hash(key, h as i32, 99) as usize;
                for (ix, a) in choices
                    .iter()
                    .cycle()
                    .skip(if choices.is_empty() {
                        0
                    } else {
                        k % choices.len()
                    })
                    .take(choices.len())
                {
                    if plan.lots.len() >= self.capacity
                        || plan.lots.iter().filter(|l| l.model == *ix).count() >= a.limit
                    {
                        continue;
                    }
                    let yaw = -ang
                        + if side > 0. { std::f32::consts::PI } else { 0. }
                        + ((k % 11) as f32 - 5.) * 0.015;
                    let forward = Vec2::from_angle(-yaw);
                    let dist = a.max.z
                        + a.gap
                        + if role == "market" {
                            4.12
                        } else {
                            4.25 + (k % 4) as f32 * 0.53
                        };
                    let origin = xz(*join) - forward.rotate(Vec2::new(a.door.x, dist));
                    let lot = Lot {
                        id: stable(id ^ key as u64, &a.name),
                        model: *ix,
                        pos: at(origin, join.y),
                        yaw,
                        rate: 0.,
                    };
                    if !fits(self, &plan, &lot) {
                        continue;
                    }
                    let Some(mut lot) = plot(w, self, lot) else {
                        continue;
                    };
                    let end = lot.point(Vec2::new(a.door.x, a.max.z + 0.35));
                    if (lot.pos.y - join.y).abs() > end.distance(xz(*join)) * 0.22
                        || !dry(w, xz(*join), end, join.y, lot.pos.y)
                    {
                        continue;
                    }
                    if role == "wind" {
                        lot.rate = 1.;
                    }
                    plan.roads.push(Road(*join, at(end, lot.pos.y), 1.12));
                    plan.lots.push(lot);
                    break;
                }
            };
            add("home", -12., 1., 1);
            add("home", 12., 1., 2);
            add("hub", 0., -1., 3);
            add("market", 0., 1., 4);
            add("work", -24., -1., 5);
            add("utility", 24., -1., 6);
            add("home", 28., 1., 7);
            add("farm", -36., 1., 8);
            add("wind", 40., -1., 9);
            if plan
                .lots
                .iter()
                .filter(|l| self.assets[l.model].role == "home")
                .count()
                >= 2
                && plan.lots.len() >= 3
            {
                self.waterside(w, &mut plan, &trunk);
                self.expand(w, &mut plan, &trunk, dir, h);
                // Continue across the courtyard when the footprint extends beyond the steps.
                for lot in &plan.lots {
                    let a = &self.assets[lot.model];
                    if a.rise <= 0. {
                        continue;
                    }
                    let front = if a.role == "flow" {
                        11.
                    } else {
                        a.max.z + 0.35
                    };
                    if front - a.steps < 0.45 {
                        continue;
                    }
                    let start = lot.point(Vec2::new(a.door.x, front));
                    let end = lot.point(Vec2::new(a.door.x, a.steps));
                    if let Some(join) = plan
                        .roads
                        .iter()
                        .map(|r| r.1)
                        .find(|v| xz(*v).distance(start) < 0.02)
                    {
                        plan.roads.push(Road(join, at(end, lot.pos.y), 0.84));
                    }
                }
                return Ok(plan);
            }
        }
        Err("Insufficient walkable parcels")
    }
}
fn dry<B: Biome>(w: &World<B>, a: Vec2, b: Vec2, y: f32, h: f32) -> bool {
    let n = a.distance(b).ceil().max(1.) as i32;
    let side = (b - a).normalize_or_zero().perp();
    (0..=n).all(|i| {
        let t = i as f32 / n as f32;
        [-1.4, 0., 1.4].into_iter().all(|off| {
            let p = a.lerp(b, t) + side * off;
            let z = w.sample_at(p.x, p.y).x;
            let target = y + t * (h - y);
            z.min(target) > w.channel(p.x, p.y).x + 0.18 && (z - target).abs() < 0.83
        })
    })
}
fn fits(c: &Kit, s: &Plan, l: &Lot) -> bool {
    let a = &c.assets[l.model];
    let center = l.point(xz(a.max + a.min) * 0.5);
    let r = xz(a.max - a.min) * 0.5;
    let half = |v: &Lot| {
        let r = xz(c.assets[v.model].max - c.assets[v.model].min) * 0.5;
        let d = Vec2::from_angle(v.yaw).abs();
        Vec2::new(r.dot(d), r.dot(Vec2::new(d.y, d.x)))
    };
    for v in &s.lots {
        let b = &c.assets[v.model];
        let q = v.point(xz(b.max + b.min) * 0.5);
        for yaw in [l.yaw, v.yaw] {
            let d = Vec2::from_angle(yaw).rotate(center - q).abs();
            let e = if yaw == l.yaw {
                r + half(&Lot {
                    yaw: v.yaw - yaw,
                    ..v.clone()
                })
            } else {
                xz(b.max - b.min) * 0.5
                    + half(&Lot {
                        yaw: l.yaw - yaw,
                        ..l.clone()
                    })
            };
            if (d - e).max_element() > a.gap.max(b.gap) {
                break;
            }
            if yaw == v.yaw {
                return false;
            }
        }
    }
    s.roads.iter().all(|road| {
        let steps = road.0.distance(road.1).ceil().max(1.) as usize;
        (0..=steps).all(|i| {
            l.distance(a, xz(road.0.lerp(road.1, i as f32 / steps as f32))) > road.2 + 0.65
        })
    })
}
fn plot<B: Biome>(w: &World<B>, c: &Kit, mut l: Lot) -> Option<Lot> {
    let a = &c.assets[l.model];
    let p = xz(l.pos);
    let climate = B::climate(w, p.x, p.y);
    let mid = w.sample_at(p.x, p.y);
    if mid.z > 0.45
        || (a.role == "farm" && (climate.z > 0.24 || mid.z > 0.08 || mid.w > 0.4))
        || (a.role == "wind" && (climate.z > 0.25 || mid.w > 0.39))
    {
        return None;
    }
    if a.role == "wind"
        && (0..12).any(|i| {
            let q = p + Vec2::from_angle(i as f32 * std::f32::consts::PI / 6.) * 12.;
            B::climate(w, q.x, q.y).z > 0.45 || w.sample_at(q.x, q.y).x > mid.x + 2.6
        })
    {
        return None;
    }
    let mut low = f32::MAX;
    let mut high = f32::MIN;
    let r = xz(a.max - a.min);
    let n = (r / 2.).ceil().as_ivec2();
    for i in 0..=n.x {
        for j in 0..=n.y {
            let q =
                l.point(xz(a.min) + r * Vec2::new(i as f32 / n.x as f32, j as f32 / n.y as f32));
            let h = w.sample_at(q.x, q.y).x;
            if h < w.channel(q.x, q.y).x + 0.27 {
                return None;
            }
            low = low.min(h);
            high = high.max(h);
            if high - low > (r.max_element() * a.grade).min(c.relief * 2.) {
                return None;
            }
        }
    }
    l.pos.y = (low + high) * 0.5;
    Some(l)
}

/// Borrowed 33 × 33 near grid. Material, surface and normal use the same
/// vertex order. Scatter is still grouped by template, before final culling.
pub struct DetailPage<'a> {
    pub patch: &'a Patch,
    pub origin: Vec2,
    pub surface: &'a [crate::Vec4],
    pub normal: &'a [crate::Vec4],
    pub material: &'a mut [crate::Vec4],
    pub(crate) groups: &'a mut [Vec<[f32; 16]>],
}

#[derive(Default)]
pub struct Patch {
    kit: Option<&'static Kit>,
    plans: Vec<Arc<Plan>>,
    links: Vec<Road>,
    decks: Vec<Road>,
    bays: Vec<Lot>,
}
impl Patch {
    pub fn routes(&self) -> &[Road] {
        &self.links
    }
    pub fn spans(&self) -> &[Road] {
        &self.decks
    }
    pub fn sites(&self) -> &[Arc<Plan>] {
        &self.plans
    }
    pub fn new<B: Biome>(w: &World<B>, p: Vec2, r: f32) -> Self {
        let kit = B::settlements();
        let mut links = vec![];
        let mut decks = vec![];
        let mut bays = vec![];
        if let Some(c) = kit.filter(|_| r <= 136.) {
            for link in c.links(w, p, r) {
                let road = link.road;
                if !link.deck {
                    links.push(road);
                    continue;
                }
                let model = c.bay().unwrap();
                let axis = xz(road.1 - road.0);
                let count = (axis.length() / (2. * c.assets[model].max.z)).round() as usize;
                let start = ((road.0.x.to_bits() as u64) << 32) | road.0.z.to_bits() as u64;
                for i in 0..count {
                    bays.push(Lot {
                        id: stable(start, &format!("bridge/{i}")),
                        model,
                        pos: road.0.lerp(road.1, (i as f32 + 0.5) / count as f32),
                        yaw: axis.x.atan2(axis.y),
                        rate: 0.,
                    });
                }
                decks.push(road);
            }
        }
        let mut patch = Self {
            kit,
            links,
            decks,
            bays,
            plans: kit.map_or_else(Vec::new, |c| c.nearby(w, p, r)),
        };
        if kit.is_some() && r <= 136. {
            let extra = B::fixtures(w, &patch, p, r);
            patch.bays.extend(extra);
        }
        patch
    }
    pub(crate) fn add_instance(&mut self,lot:Lot){self.bays.push(lot)}
    pub fn bridge_lots(self, origin: Vec2) -> Vec<Lot> {
        self.bays
            .into_iter()
            .filter(|l| {
                let d = xz(l.pos) - origin;
                d.min_element() >= 0. && d.max_element() < 256.
            })
            .collect()
    }
    pub fn sample(&self, p: Vec2, mut y: f32) -> (f32, f32) {
        // Blend the shoulders only on land. The deck is a physics floor,
        // never a raised riverbed or a strip of ground painted underwater.
        for deck in &self.decks {
            let axis = xz(deck.1 - deck.0);
            let q = p - xz(deck.0);
            let dir = axis.normalize();
            let t = q.dot(dir);
            let lateral = q.perp_dot(dir).abs();
            let end = t.min(axis.length() - t);
            let blend = (1. - smoothstep(1.65, 3.4, lateral)) * smoothstep(-4.5, -0.5, end);
            let landing = deck.0.y - 0.04;
            let shoulder =
                y.min(landing) + (landing - y).max(0.) * (1. - smoothstep(0., 1.65, end));
            y += blend * (shoulder - y);
        }
        let wear = self.links.iter().fold(0f32, |acc, r| {
            let d = r.nearest(p).0;
            acc.max(1. - smoothstep(r.2 - 0.6, r.2 + 0.6, d))
        });
        for s in &self.plans {
            if (xz(s.center) - p).abs().max_element() < 88. {
                let (h, m) = s.terrain(self.kit.unwrap(), p, y);
                return (h, m.max(wear));
            }
        }
        (y, wear)
    }
    // Grass cells cover 2 x 2 m. The per-blade trail mask follows the dirt
    // shader; dropping whole cells here left stepped, asymmetric verges.
    pub fn clear_grass(&self, center: Vec2) -> bool {
        self.decks.iter().any(|r| {
            // Project the whole cell onto the deck axes. Stop at the
            // abutment rather than clearing a circle beyond the bridge.
            let axis = xz(r.1 - r.0);
            let dir = axis.normalize();
            let radius = dir.x.abs() + dir.y.abs();
            let q = center - xz(r.0);
            let along = q.dot(dir);
            along > -radius
                && along < axis.length() + radius
                && q.perp_dot(dir).abs() < r.2 + radius
        }) || self.plans.iter().any(|s| {
            (xz(s.center) - center).abs().max_element() < 88.
                && s.clears_lot(self.kit.unwrap(), center, 1.4)
        })
    }
    pub fn clear(&self, p: Vec2, r: f32) -> bool {
        self.links
            .iter()
            .chain(&self.decks)
            .any(|road| road.nearest(p).0 < road.2 + r)
            || self.plans.iter().any(|s| {
                (xz(s.center) - p).abs().max_element() < 88. && s.clears(self.kit.unwrap(), p, r)
            })
    }
    // The lower 16 rows of layer 2 are free on 8 m pages. Pack 129²
    // shared samples (2 m spacing), eight 3-bit values per exact float.
    pub fn pack_trails(&self, origin: Vec2, dst: &mut [crate::Vec4]) {
        if self.kit.is_none() {
            return;
        }
        let mut mask = [0u8; 129 * 129];
        let roads = self
            .links
            .iter()
            .chain(self.plans.iter().flat_map(|s| &s.roads));
        for r in roads {
            let pad = Vec2::splat(r.2 + 1.6);
            let low = ((xz(r.0).min(xz(r.1)) - pad - origin) * 0.5)
                .ceil()
                .max(Vec2::ZERO)
                .as_ivec2();
            let high = ((xz(r.0).max(xz(r.1)) + pad - origin) * 0.5)
                .floor()
                .min(Vec2::splat(128.))
                .as_ivec2();
            for z in low.y..=high.y {
                for x in low.x..=high.x {
                    let p = origin + Vec2::new(x as f32, z as f32) * 2.;
                    let weight = 1. - smoothstep(-0.95, 1.58, r.nearest(p).0 - r.2);
                    let k = (z * 129 + x) as usize;
                    mask[k] = mask[k].max((7. * weight).round() as u8);
                }
            }
        }
        for (i, chunk) in mask.chunks(8).enumerate() {
            let packed = chunk
                .iter()
                .enumerate()
                .fold(0u32, |v, (j, &q)| v | ((q as u32) << (3 * j)));
            dst[17 * 33 + i / 4][i % 4] = packed as f32;
        }
    }

    // Called on the physics and near-terrain workers before publishing a tile.
    pub fn prepare_faces(&self, center: Vec2) {
        let Some(kit) = self.kit else { return };
        for lot in self
            .plans
            .iter()
            .flat_map(|plan| &plan.lots)
            .chain(&self.bays)
        {
            let asset = &kit.assets[lot.model];
            if matches!(asset.role.as_str(),"foliage"|"canopy") || lot.distance(asset, center) > 48. {
                continue;
            }
            kit.hulls[lot.model].get_or_init(|| {
                let path = kit.root.join(format!("{}.arqm", asset.name));
                std::fs::read(path)
                    .ok()
                    .and_then(|b| geometry::Hull::from_bytes(&b))
                    .unwrap_or_default()
            });
        }
    }

    pub fn faces(&self, lo: Vec3, hi: Vec3, mut emit: impl FnMut([Vec3; 3])) {
        let Some(kit) = self.kit else { return };
        for lot in self
            .plans
            .iter()
            .flat_map(|plan| &plan.lots)
            .chain(&self.bays)
        {
            let asset = &kit.assets[lot.model];
            let rot = crate::Mat4::from_rotation_y(lot.yaw);
            let inv = rot.transpose();
            let c = inv.transform_vector3((lo + hi) * 0.5 - lot.pos);
            let h = (hi - lo) * 0.5;
            let extent = inv.x_axis.truncate().abs() * h.x
                + Vec3::Y * h.y
                + inv.z_axis.truncate().abs() * h.z;
            if (c + extent).cmplt(asset.min).any() || (c - extent).cmpgt(asset.max).any() {
                continue;
            }
            let world = |v: Vec3| lot.pos + rot.transform_vector3(v);
            // Seal joints and openings of closed rooms at walking height.
            // Keep market counters, farm fences and open sheds mesh-only.
            if asset.interior != "-" && c.y - extent.y < 2.8 {
                for &[x, z, u, v] in &asset.walls {
                    if (u - x).min(v - z) < 0.85 {
                        continue;
                    }
                    let corners = [(x, z), (u, z), (u, v), (x, v)];
                    let up = Vec3::Y * 2.9;
                    for i in 0..4 {
                        let corner = |j: usize| world(Vec3::new(corners[j].0, -0.1, corners[j].1));
                        let a = corner(i);
                        let b = corner((i + 1) % 4);
                        emit([a, b, a + up]);
                        emit([b, a + up, b + up]);
                    }
                }
            }
            if let Some(hull) = kit.hulls[lot.model].get() {
                hull.visit(c - extent, c + extent, |tri| emit(tri.map(world)));
            }
        }
    }

    pub fn openness(&self, p: Vec2) -> f32 {
        let Some(kit) = self.kit else { return 1. };
        let mut sky = 1f32;
        for l in self.plans.iter().flat_map(|s| &s.lots) {
            let a = &kit.assets[l.model];
            if l.distance(a, p) > 2. {
                continue;
            }
            let q = l.local(p);
            if !matches!(a.role.as_str(), "dock" | "boat") {
                if let Some(hull) = kit.hulls[l.model].get() {
                    sky = sky.min(hull.openness(q));
                }
            }
            if a.rise > 0. {
                let half = if a.role == "hub" { 1.85 } else { 1.05 };
                let delta = Vec2::new(
                    ((q.x - a.door.x).abs() - half).max(0.),
                    (q.y - q.y.clamp(a.door.y.min(a.steps), a.steps)).abs(),
                );
                sky = sky.min(0.39 + 0.61 * smoothstep(0.0, 1.25, delta.length()));
            }
            for &[x, z, u, v] in &a.walls {
                // Retain a signed ramp inside the wall so filtering across
                // the one-metre terrain grid stays straight on diagonal lots.
                let lo = Vec2::new(x, z);
                let hi = Vec2::new(u, v);
                let edge = (q - (lo + hi) * 0.5).abs() - (hi - lo) * 0.5;
                let d = edge.max(Vec2::ZERO).length() + edge.max_element().min(0.);
                let value = if (u - x).min(v - z) < 0.6 {
                    0.78 + 0.22 * smoothstep(0.06, 1.52, d)
                } else {
                    (0.265 + 0.49 * d).clamp(0.01, 1.)
                };
                sky = sky.min(value);
            }
        }
        sky
    }
    pub fn floor(&self, p: Vec2, mut y: f32) -> f32 {
        for road in &self.decks {
            let axis = xz(road.1 - road.0);
            let q = p - xz(road.0);
            let dir = axis.normalize();
            let t = q.dot(dir);
            if (-0.12..=axis.length() + 0.12).contains(&t) && q.perp_dot(dir).abs() <= 1.59 {
                y = y.max(road.0.y);
            }
        }
        for s in &self.plans {
            for l in &s.lots {
                let a = &self.kit.unwrap().assets[l.model];
                let v = l.local(p);
                if a.role == "dock"
                    && ((v.x.abs() < 1.18 && (-4.0..4.).contains(&v.y))
                        || (v.x.abs() < 3.6 && (4.0..6.3).contains(&v.y)))
                {
                    y = y.max(l.pos.y)
                }
                if a.rise > 0.
                    && (v.x - a.door.x).abs() < if a.role == "hub" { 1.8 } else { 0.98 }
                    && v.y <= a.steps
                    && v.y >= a.door.y - 0.1
                {
                    let depth = if a.role == "hub" { 0.61 } else { 0.31 };
                    y = y.max(
                        l.pos.y
                            + a.rise
                                * ((a.steps - v.y) / depth)
                                    .floor()
                                    .clamp(0., 2.)
                                    .mul_add(1., 1.)
                                / 3.,
                    )
                }
            }
        }
        y
    }
    pub fn push(&self, mut p: Vec3, r: f32) -> Vec3 {
        for deck in &self.decks {
            if p.y > deck.0.y + 1.12 {
                continue;
            }
            let axis = xz(deck.1 - deck.0);
            let dir = axis.normalize();
            for side in [-1.41, 1.41] {
                let a = xz(deck.0) + dir.perp() * side;
                let q = xz(p) - a;
                let d = q - dir * q.dot(dir).clamp(0., axis.length());
                if d.length_squared() < (r + 0.1).powi(2) {
                    let offset = d.try_normalize().unwrap_or(dir.perp()) * (r + 0.1 - d.length());
                    p.x += offset.x;
                    p.z += offset.y;
                }
            }
        }
        for l in self.plans.iter().flat_map(|s| &s.lots).chain(&self.bays) {
            if (xz(p - l.pos)).abs().max_element() > 20. {
                continue;
            }
            let a = &self.kit.unwrap().assets[l.model];
            if p.y > l.pos.y + a.max.y {
                continue;
            }
            let mut v = l.local(xz(p));
            for &[x, z, u, w] in &a.walls {
                let d = [v.x - x + r, u + r - v.x, v.y - z + r, w + r - v.y];
                if d.iter().any(|t| *t <= 0.) {
                    continue;
                }
                let i = (0..4).min_by(|&a, &b| d[a].total_cmp(&d[b])).unwrap();
                v += [-Vec2::X, Vec2::X, -Vec2::Y, Vec2::Y][i] * d[i];
                let q = l.point(v);
                p.x = q.x;
                p.z = q.y;
            }
        }
        p
    }
}

#[test]
fn trail_verges_use_the_wear_mask_instead_of_removing_grass_cells() {
    let mut patch = Patch::default();
    let road = Road(Vec3::ZERO, Vec3::Z * 10., 1.25);
    patch.links.push(road.clone());
    let edge = Vec2::new(1.25, 5.);
    assert!(patch.clear(edge, 1.7)); // tree clearance stays independent
    assert!(!patch.clear_grass(edge));
    assert_eq!(patch.sample(Vec2::Y * 5., 2.), (2., 1.));
    assert!((patch.sample(edge, 2.).1 - 0.5).abs() < 0.001);
    assert_eq!(patch.sample(edge + Vec2::X, 2.).1, 0.);
    patch.decks.push(road);
    assert!(patch.clear_grass(Vec2::Y * 5.));
    assert!(patch.clear_grass(Vec2::new(1.9, 0.5)));
    assert!(!patch.clear_grass(Vec2::new(0., -1.1)));
}

// Evaluate extensions independently. Never backtrack or discard a valid dry core.
impl Kit {
    fn extra(&self, s: &Plan, role: &str, p: Vec2, y: f32, yaw: f32) -> Option<Lot> {
        let (model, a) = self
            .assets
            .iter()
            .enumerate()
            .find(|(_, a)| a.role == role && a.limit > 0)?;
        let l = Lot {
            id: stable(s.id, &a.name),
            model,
            pos: at(p, y),
            yaw,
            rate: 0.,
        };
        (p.distance(xz(s.center)) < 68. && fits(self, s, &l)).then_some(l)
    }
    fn link<B: Biome>(
        &self,
        w: &World<B>,
        s: &Plan,
        t: &[(f32, Vec3)],
        goal: Vec3,
    ) -> Option<Road> {
        let mut joins = t.to_vec();
        joins.sort_by(|a, b| {
            a.1.distance_squared(goal)
                .total_cmp(&b.1.distance_squared(goal))
        });
        for (_, j) in joins {
            let d = xz(j - goal).length();
            if d > 70. || (goal.y - j.y).abs() > d * 0.23 {
                continue;
            }
            if (0..=d.ceil() as usize).any(|i| {
                let p = xz(j.lerp(goal, i as f32 / d.ceil().max(1.)));
                s.lots
                    .iter()
                    .any(|l| l.distance(&self.assets[l.model], p) < 1.55)
            }) {
                continue;
            }
            let steps = d.ceil() as usize;
            if steps > 0
                && (0..=steps).all(|i| {
                    let a = j.lerp(goal, i as f32 / steps as f32);
                    [-1.1, 0., 1.1].into_iter().all(|off| {
                        let q = xz(a) + xz(j - goal).normalize().perp() * off;
                        let y = w.sample_at(q.x, q.y).x;
                        y.min(a.y) > w.channel(q.x, q.y).x + 0.12
                            && (y - a.y).abs() <= self.relief * 2.
                    })
                })
            {
                return Some(Road(j, goal, 1.05));
            }
        }
        None
    }
    fn waterside<B: Biome>(&self, w: &World<B>, s: &mut Plan, t: &[(f32, Vec3)]) {
        let p = xz(s.center);
        let col = ((p.x - 124.) / B::WATER.basin).round();
        let water = |q: Vec2| w.channel(q.x, q.y).x - w.sample_at(q.x, q.y).x;
        let lake = |q: Vec2| {
            w.sea(q.x, q.y)
                .min(w.terminal_lake(q.x, q.y, col))
                .min(B::local_lake(w, q.x, q.y))
        };
        if s.lots.len() + 3 <= self.capacity && lake(p) < 135. {
            'coast: for i in 0..96 {
                let dir = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 96.);
                let Some(k) = (4..=22).find(|j| water(p + dir * (*j as f32 * 3.)) > 0.) else {
                    continue;
                };
                let mut q = p + dir * (k as f32 * 3.);
                for _ in 0..12 {
                    if water(q) <= 0. {
                        break;
                    }
                    q -= dir * 0.25
                }
                if lake(q) > 3. {
                    continue;
                }
                for angle in [0., 0.35, -0.35, 0.65, -0.65] {
                    let out = Vec2::from_angle(angle).rotate(dir);
                    let right = -out.perp();
                    let yaw = -right.to_angle();
                    let start = q - out * 2.15;
                    let origin = start + out * 4.;
                    if [8., 16., 26., 36.].iter().any(|&u| {
                        [-7., 0., 7.].iter().any(|&v| {
                            let r = q + out * u + right * v;
                            lake(r) > 0. || water(r) < 0.42
                        })
                    }) {
                        continue;
                    }
                    let level = w.channel(q.x, q.y).x;
                    let Some(dock) = self.extra(s, "dock", origin, level + 0.55, yaw) else {
                        continue;
                    };
                    if [-3.71, -1.18, 1.34, 3.79, 4.33, 5.96, 6.08]
                        .into_iter()
                        .any(|z| {
                            let span = if z > 3.7 { 3.35 } else { 1.1 };
                            [-span, 0., span].into_iter().any(|x| {
                                let v = dock.point(Vec2::new(x, z));
                                let depth = water(v);
                                depth > 4.35
                                    || depth < if z > 1. { 0.1 } else { -0.8 }
                                    || (w.channel(v.x, v.y).x - level).abs() > 0.05
                            })
                        })
                    {
                        continue;
                    }
                    let Some(boat) =
                        self.extra(s, "boat", origin + out * 7.65 + right * 2.2, level, yaw)
                    else {
                        continue;
                    };
                    if [-2.3, 0., 2.3].into_iter().any(|x| {
                        [-0.91, 0., 0.91]
                            .into_iter()
                            .any(|z| water(boat.point(Vec2::new(x, z))) < 0.44)
                    }) {
                        continue;
                    }
                    let Some(path) = self.link(w, s, t, at(start, level + 0.55)) else {
                        continue;
                    };
                    for (side, back) in [
                        (-11., 14.),
                        (11., 14.),
                        (-12., 20.),
                        (12., 20.),
                        (-13., 26.),
                        (13., 26.),
                    ] {
                        let Some(house) =
                            self.extra(s, "shore", start - out * back + right * side, level, yaw)
                        else {
                            continue;
                        };
                        let Some(house) = plot(w, self, house) else {
                            continue;
                        };
                        if (0..=32).any(|j| {
                            house.distance(
                                &self.assets[house.model],
                                xz(path.0.lerp(path.1, j as f32 / 32.)),
                            ) < 1.6
                        }) {
                            continue;
                        }
                        let a = &self.assets[house.model];
                        let end = house.point(Vec2::new(a.door.x, a.max.z + 0.4));
                        let Some(branch) = self.link(w, s, t, at(end, house.pos.y)) else {
                            continue;
                        };
                        if (0..=32).any(|j| {
                            house.distance(a, xz(branch.0.lerp(branch.1, j as f32 / 32.))) < 0.15
                        }) {
                            continue;
                        }
                        s.lots.extend([house, dock, boat]);
                        s.roads.extend([path, branch]);
                        break 'coast;
                    }
                }
            }
        }
        if s.lots.len() >= self.capacity || w.water_dist(p.x, p.y).x > 140. {
            return;
        }
        for i in 0..128 {
            let z = p.y + (i % 2 * 2 - 1) as f32 * (i / 2) as f32;
            let axis = w.axis(z, col);
            let sign = (p.x - axis).signum();
            let width = w.width(z, col);
            if width < 5. {
                continue;
            }
            let bank = Vec2::new(axis + sign * width, z);
            if bank.distance(p) > 70. || lake(bank) < 6. {
                continue;
            }
            let current = w.current(bank.x, bank.y).0;
            if current.length() < 0.055 {
                continue;
            }
            let normal = current.normalize().perp() * current.y.signum() * sign;
            for delta in [0., 0.15, -0.15, 0.3, -0.3] {
                let right = Vec2::from_angle(delta).rotate(normal);
                let wheel = bank + right * 0.56;
                let level = w.channel(wheel.x, wheel.y).x;
                let flow = w.current(wheel.x, wheel.y).0.dot(right.perp());
                if flow.abs() < 0.065 || water(wheel) < 0.1 || water(wheel + right * 3.) < 0.46 {
                    continue;
                }
                let Some(mut l) = self.extra(
                    s,
                    "flow",
                    wheel - right * 5.348,
                    level + 0.21,
                    -right.to_angle(),
                ) else {
                    continue;
                };
                let good = |x, z| {
                    let q = l.point(Vec2::new(x, z));
                    let y = w.sample_at(q.x, q.y).x;
                    y > level + 0.01 && (y - l.pos.y).abs() < self.relief * 4.
                };
                if !(-3..=3).all(|j| good(4.3, j as f32))
                    || !(-12..=4).all(|x| {
                        (-4..=if x < 0 { 10 } else { 4 }).all(|j| good(x as f32, j as f32))
                    })
                {
                    continue;
                }
                let end = l.point(Vec2::new(0., 11.));
                let Some(path) = self.link(w, s, t, at(end, l.pos.y + 1.32)) else {
                    continue;
                };
                if (0..=32).any(|j| {
                    l.distance(
                        &self.assets[l.model],
                        xz(path.0.lerp(path.1, j as f32 / 32.)),
                    ) < 0.2
                }) {
                    continue;
                }
                l.rate = -flow / 2.36;
                s.lots.push(l);
                s.roads.push(path);
                return;
            }
        }
    }
}
// Grow side streets only where a clear corridor reaches buildable ground.
// A failed trial cannot leave a dead road, flatten a yard or consume IDs.
impl Kit {
    fn expand<B: Biome>(
        &self,
        w: &World<B>,
        s: &mut Plan,
        trunk: &[(f32, Vec3)],
        dir: Vec2,
        h: u32,
    ) {
        let occupied = |plan: &Plan, q: Vec2, margin: f32| {
            plan.lots.iter().any(|l| {
                let a = &self.assets[l.model];
                let v = l.local(q);
                v.distance(v.clamp(xz(a.min), xz(a.max)))
                    < margin + if a.role == "wind" { 3. } else { 0. }
            })
        };
        // Widen the busiest approaches into an asymmetric market square.
        for &(u, v) in trunk {
            if u.abs() != 4. {
                continue;
            }
            let width = 3.25 + (hash(u as i32, h as i32, 65) % 10) as f32 * 0.095;
            if !occupied(s, xz(v), width + 0.65)
                && (0..10).all(|j| {
                    let q = xz(v) + Vec2::from_angle(j as f32 * 0.62832) * width;
                    let y = w.sample_at(q.x, q.y).x;
                    y > w.channel(q.x, q.y).x + 0.3 && (y - v.y).abs() < 0.57
                })
            {
                s.roads.push(Road(s.center, v, width));
            }
        }
        // Use the unoccupied edges of the square, leaving the through route open.
        let inn = s.lots.iter().any(|l| self.assets[l.model].role == "hub");
        let first = if h & 1 == 0 { 1. } else { -1. };
        let mut edges = if inn {
            vec![(4. * first, 1., "market"), (-4. * first, 1., "market")]
        } else {
            vec![(0., -1., "work"), (0., -1., "home"), (0., 1., "home")]
        };
        if inn && h % 3 != 0 {
            edges.truncate(1)
        }
        for (u, side, role) in edges {
            if s.lots.len() >= self.capacity {
                break;
            }
            let Some(&(_, join)) = trunk.iter().find(|t| t.0 == u) else {
                continue;
            };
            let mut candidates: Vec<_> = self
                .assets
                .iter()
                .enumerate()
                .filter(|(i, a)| {
                    a.role == role && s.lots.iter().filter(|l| l.model == *i).count() < a.limit
                })
                .collect();
            candidates.sort_by_key(|(i, _)| hash(*i as i32, h as i32, u as i32));
            'edge: for (model, a) in candidates {
                for tilt in [0.36, 0.22, 0.48] {
                    let outward = if inn {
                        Vec2::from_angle(-tilt * u.signum()).rotate(dir.perp())
                    } else {
                        Vec2::from_angle(tilt * first * 0.42).rotate(dir.perp() * side)
                    };
                    let pos = xz(join)
                        + outward * (a.max.z + if inn { 5.05 } else { 5.25 + a.gap })
                        - outward.perp() * a.door.x;
                    let lot = Lot {
                        id: stable(
                            s.id ^ ((u as i32 + 12) as u64 + 100 + if side < 0. { 20 } else { 0 }),
                            &a.name,
                        ),
                        model,
                        pos: at(pos, join.y),
                        yaw: -outward.perp().to_angle(),
                        rate: 0.,
                    };
                    if !fits(self, s, &lot) {
                        continue;
                    }
                    let Some(lot) = plot(w, self, lot) else {
                        continue;
                    };
                    let end = lot.point(Vec2::new(a.door.x, a.max.z + 0.35));
                    if (lot.pos.y - join.y).abs() > 0.2 * end.distance(xz(join))
                        || !dry(w, xz(join), end, join.y, lot.pos.y)
                        || (1..=8).any(|i| occupied(s, xz(join).lerp(end, i as f32 / 8.), 1.2))
                    {
                        continue;
                    }
                    s.roads.push(Road(
                        join,
                        at(end, lot.pos.y),
                        if inn { 1.68 } else { 1.08 },
                    ));
                    s.lots.push(lot);
                    break 'edge;
                }
            }
        }
        let mut forks = Vec::new();
        for &(u, join) in trunk {
            if u.abs() > 36. {
                continue;
            }
            for side in [-1, 1] {
                let k = hash(u as i32, h as i32, side);
                let heading = dir.perp() * side as f32;
                // Prefer a gap close to the square, then try junctions further out.
                let rank = k % 32 + u.abs() as u32;
                forks.push((rank, k, join, heading));
            }
        }
        forks.sort_by_key(|r| r.0);
        let mut starts: Vec<Vec2> = vec![];
        let budget = 1 + ((h >> 16) % 2) as usize;
        for (_, k, join, heading) in forks {
            if s.lots.len() + 2 > self.capacity || starts.len() == budget {
                break;
            }
            if starts.iter().any(|p| p.distance(xz(join)) < 16.) {
                continue;
            }
            let veer = ((k >> 8) % 9) as f32 * 0.09 - 0.36;
            let turn = if k & 1 == 0 { 1. } else { -1. };
            let mut best = None;
            let mut score = 0.;
            for angle in [veer, 0., 0.46 * turn, -0.46 * turn] {
                let mut lane = Vec::new();
                let mut prev = join;
                let mut cost = 0.;
                for j in 1..=7 + (k >> 12) % 5 {
                    let axis = Vec2::from_angle(angle + turn * (j as f32 - 3.).max(0.) * 0.069)
                        .rotate(heading);
                    let q = xz(prev) + axis * 4.;
                    if q.distance(xz(s.center)) > 51.
                        || (1..=4).any(|i| {
                            let v = xz(prev) + axis * i as f32;
                            occupied(s, v, 2.1)
                                || (j >= 3 && s.roads.iter().any(|r| r.nearest(v).0 < r.2 + 2.))
                        })
                    {
                        break;
                    }
                    let y = w.sample_at(q.x, q.y).x;
                    if (y - prev.y).abs() > 0.86 || !dry(w, xz(prev), q, prev.y, y) {
                        break;
                    }
                    cost += (y - prev.y).abs();
                    let end = at(q, y);
                    lane.push(Road(prev, end, 1.26));
                    prev = end;
                    if j < 5 || (j % 2 == 0 && j < 7) {
                        continue;
                    }
                    let radius = 2.75 + ((k >> 4) % 6) as f32 * 0.16;
                    if occupied(s, q, radius + 1.)
                        || !(0..12).all(|i| {
                            let v =
                                q + Vec2::from_angle(i as f32 * std::f32::consts::PI / 6.) * radius;
                            let z = w.sample_at(v.x, v.y).x;
                            z > w.channel(v.x, v.y).x + 0.3 && (z - y).abs() < 0.6
                        })
                    {
                        continue;
                    }
                    let mut trial = s.clone();
                    trial.roads.extend_from_slice(&lane);
                    trial.roads.push(Road(end, end, radius));
                    let mut homes = 0;
                    let aims = [0., 1.78 * turn, -1.78 * turn];
                    for (n, az) in aims.into_iter().enumerate() {
                        if trial.lots.len() >= self.capacity {
                            break;
                        }
                        let key = hash(n as i32, k as i32, 58);
                        let outward =
                            Vec2::from_angle(az + ((key % 9) as f32 - 4.) * 0.045).rotate(axis);
                        let yaw = -outward.perp().to_angle();
                        let roles = if n == 0 {
                            ["home", "work", "utility"]
                        } else if n == 1 && homes > 0 {
                            ["work", "utility", "home"]
                        } else {
                            ["home", "utility", "work"]
                        };
                        'parcel: for role in roles {
                            let mut choices: Vec<_> = self
                                .assets
                                .iter()
                                .enumerate()
                                .filter(|(i, a)| {
                                    a.role == role
                                        && trial.lots.iter().filter(|v| v.model == *i).count()
                                            < a.limit
                                })
                                .collect();
                            choices.sort_by_key(|(i, _)| {
                                (
                                    trial.lots.iter().filter(|v| v.model == *i).count(),
                                    hash(*i as i32, key as i32, 12),
                                )
                            });
                            for (model, a) in choices {
                                let distance =
                                    a.max.z + radius + a.gap + 0.23 * (1 + key % 7) as f32;
                                let center = q + outward * distance - outward.perp() * a.door.x;
                                if center.distance(xz(s.center)) > 66. {
                                    continue;
                                }
                                let lot = Lot {
                                    id: stable(s.id ^ ((key as u64) << 16), &a.name),
                                    model,
                                    pos: at(center, y),
                                    yaw,
                                    rate: 0.,
                                };
                                if !fits(self, &trial, &lot) {
                                    continue;
                                }
                                let Some(lot) = plot(w, self, lot) else {
                                    continue;
                                };
                                let step = lot.point(Vec2::new(a.door.x, a.max.z + 0.35));
                                if (lot.pos.y - y).abs() > 0.19 * step.distance(q)
                                    || !dry(w, q, step, y, lot.pos.y)
                                    || (1..=8).any(|v| {
                                        occupied(&trial, q.lerp(step, v as f32 / 8.), 1.33)
                                    })
                                {
                                    continue;
                                }
                                trial.roads.push(Road(end, at(step, lot.pos.y), 0.94));
                                trial.lots.push(lot);
                                homes += usize::from(role == "home");
                                break 'parcel;
                            }
                        }
                    }
                    let count = trial.lots.len() - s.lots.len();
                    if count < 2 || homes == 0 {
                        continue;
                    }
                    let value = count as f32 * 6. - cost - j as f32 * 0.17;
                    if value > score {
                        score = value;
                        best = Some(trial)
                    }
                    if count == 3 {
                        break;
                    }
                }
                if best.is_some() {
                    break;
                }
            }
            if let Some(trial) = best {
                *s = trial;
                starts.push(xz(join))
            }
        }
    }
}
