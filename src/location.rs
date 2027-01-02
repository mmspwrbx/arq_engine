//! Rigid compositions on a deterministic, guarded lattice. Never consume a biome RNG.
use crate::{
    composition::Scene,
    kit,
    physics::Obstacle,
    world::{hash, Biome, World},
    Mat4, Quat, Vec2, Vec3,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::RwLock,
};
type Result<T> = std::result::Result<T, String>;
pub(crate) type Cache = RefCell<HashMap<(i32, i32), Option<Site>>>;
const CELL: i32 = 128;
pub const MAX_PROPS: usize = 64;
#[derive(Clone, Debug)]
struct Rules {
    biomes: u32,
    low: f32,
    high: f32,
    slope: f32,
    radius: f32,
    water: f32,
    spacing: f32,
    chance: u32,
    density: u32,
    turns: u32,
    spread: f32,
}
#[derive(Clone, Debug)]
struct Prop {
    key: u64,
    mesh: usize,
    local: Mat4,
    tint: Vec3,
    shape: Option<Obstacle>,
}
pub struct Template {
    pub uid: u64,
    rules: Rules,
    props: Vec<Prop>,
}
impl Template {
    pub fn parse(text: &str) -> Result<Self> {
        let (line, body) = text.split_once('\n').ok_or("Missing composition")?;
        let p: Vec<_> = line.split_whitespace().collect();
        if p.len() != 15 || p[0] != "ARQ-LOCATION" || p[1] != "1" {
            return Err("Expected ARQ-LOCATION 1 and 13 parameters".into());
        }
        let real = |i: usize, lo: f32, hi: f32| {
            p[i].parse::<f32>()
                .ok()
                .filter(|n| (lo..=hi).contains(n))
                .ok_or_else(|| format!("Invalid parameter {} ({}..{})", i, lo, hi))
        };
        let int = |i: usize, lo: u32, hi: u32| {
            p[i].parse::<u32>()
                .ok()
                .filter(|n| (lo..=hi).contains(n))
                .ok_or_else(|| format!("Invalid integer {} ({}..{})", i, lo, hi))
        };
        let uid = p[2]
            .parse::<u64>()
            .ok()
            .filter(|&v| v > 0)
            .ok_or("Invalid location ID")?;
        let rules = Rules {
            biomes: int(3, 1, 15)?,
            low: real(4, -1000., 5000.)?,
            high: real(5, -1000., 5000.)?,
            slope: real(6, 0., 45.)?,
            radius: real(7, 1., 12.)?,
            water: real(8, 0., 500.)?,
            spacing: real(9, 0., 96.)?,
            chance: int(10, 0, 100)?,
            density: int(11, 0, 64)?,
            turns: int(12, 1, 15)?,
            spread: real(13, 0., 2.)?,
        };
        if rules.low > rules.high {
            return Err("Minimum elevation exceeds maximum".into());
        }
        let scene = Scene::parse(body, false)?;
        if scene.profile.0[0] != 0 || scene.items.len() > MAX_PROPS {
            return Err("Expected local scene with at most 64 props".into());
        }
        if !matches!(p[14], "all" | "none") && !p[14].split(',').all(|id| id.parse::<u64>().is_ok())
        {
            return Err("Invalid collision mask".into());
        }
        let mut props = vec![];
        for (&key, obj) in &scene.items {
            let local = obj.matrix();
            let mut lo = Vec3::INFINITY;
            let mut hi = Vec3::NEG_INFINITY;
            for vertex in kit::Mesh::model(obj.model).0 {
                let v = local.transform_point3(kit::pos(&vertex));
                if v.x.hypot(v.z) > rules.radius || v.y.abs() > 40. {
                    return Err(format!("{} exceeds location bounds", obj.label.name));
                }
                lo = lo.min(v);
                hi = hi.max(v);
            }
            let solid = match p[14] {
                "all" => true,
                "none" => false,
                ids => ids.split(',').any(|v| v.parse::<u64>() == Ok(key)),
            };
            let mut half = (hi - lo) * 0.5;
            if obj.model == 1 || obj.model == 3 {
                half.x = 0.16 * obj.size.x;
                half.z = 0.16 * obj.size.z;
            }
            let center = if obj.model == 1 || obj.model == 3 {
                Vec3::new(obj.pos.x, (lo.y + hi.y) * 0.5, obj.pos.z)
            } else {
                (lo + hi) * 0.5
            };
            props.push(Prop {
                key,
                mesh: obj.model,
                local,
                tint: obj.tint.unwrap_or(Vec3::ONE),
                shape: solid.then_some(Obstacle {
                    center,
                    half,
                    yaw: 0.,
                    solid_top: obj.model == 2,
                }),
            });
        }
        Ok(Self { uid, rules, props })
    }
    pub fn read(path: &Path) -> Result<Self> {
        if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 1048576 {
            return Err("Location too large".into());
        }
        Self::parse(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct SiteId {
    pub template: u64,
    pub seed: i32,
    pub x: i32,
    pub z: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct ObjectId(pub SiteId, pub u64);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub id: SiteId,
    pub anchor: Vec3,
    pub yaw: f32,
    pub radius: f32,
}
impl Site {
    pub fn frame(&self) -> Mat4 {
        Mat4::from_rotation_translation(Quat::from_rotation_y(self.yaw), self.anchor)
    }
    pub fn camera(&self) -> (Vec3, Vec3) {
        let offset = Quat::from_rotation_y(self.yaw) * Vec3::new(0., 3.8, self.radius + 4.);
        (self.anchor + offset, Vec3::new(-0.31, self.yaw, 0.))
    }
    pub(crate) fn clears(&self, p: Vec3, margin: f32) -> bool {
        let d = p - self.anchor;
        d.x * d.x + d.z * d.z <= (self.radius + margin).powi(2)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub point: Vec3,
    pub reason: &'static str,
    pub site: Option<Site>,
}
/// A watershed template owns multiple tiles rather than a single scatter cell.
/// Only its eligibility and stable identity are authored. Geometry follows the river.
#[derive(Clone,Copy,Debug)]
pub struct WatershedRule {
    pub uid:u64, pub heat:f32, pub moisture:f32, pub min_drop:f32,
}
impl WatershedRule {
    fn parse(s:&str)->Result<Self>{
        let mut words=s.split_whitespace();
        let uid=words.next().and_then(|v|u64::from_str_radix(v,16).ok()).filter(|v|*v!=0).ok_or("invalid watershed UID")?;
        let mut number=|high|words.next().and_then(|v|v.parse::<f32>().ok()).filter(|v|(0.0..=high).contains(v)).ok_or("invalid watershed threshold");
        let rule=Self{uid,heat:number(1.)?,moisture:number(1.)?,min_drop:number(100.)?};
        if words.next().is_some(){return Err("unexpected watershed fields".into())}
        Ok(rule)
    }
}
#[derive(Default)]
pub struct Catalog {
    pub watershed:Option<WatershedRule>,
    entries: BTreeMap<u64, Template>,
    // Persistent project-owned values, independent of temporary render and collision pages.
    state: RwLock<BTreeMap<ObjectId, u64>>,
    dirty: std::sync::atomic::AtomicBool,
}
impl Catalog {
    pub fn insert(&mut self, t: Template) -> Result<()> {
        if self.entries.contains_key(&t.uid) {
            return Err("Duplicate location ID".into());
        }
        if !t.props.is_empty() {
            self.entries.insert(t.uid, t);
        }
        Ok(())
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn load(dir: &Path, override_template: Option<Template>) -> Result<Self> {
        let mut out = Self::default();
        if dir.is_dir() {
            for f in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
                let path = f.map_err(|e| e.to_string())?.path();
                if path.extension().and_then(|s| s.to_str()) != Some("location") {
                    continue;
                }
                let t = Template::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                if override_template.as_ref().is_some_and(|o| o.uid == t.uid) {
                    continue;
                }
                out.insert(t)?;
            }
        }
        if let Some(t) = override_template {
            out.insert(t)?
        }
        let path=dir.join("watershed.landmark");
        if path.is_file(){
            let rule=WatershedRule::parse(&std::fs::read_to_string(path).map_err(|e|e.to_string())?)?;
            if out.entries.contains_key(&rule.uid){return Err("Duplicate location ID".into())}
            out.watershed=Some(rule);
        }
        Ok(out)
    }
    pub fn set_state(&self, id: ObjectId, value: u64) {
        let mut map = self.state.write().unwrap();
        self.dirty.store(true, std::sync::atomic::Ordering::Release);
        if value == 0 {
            map.remove(&id);
        } else {
            map.insert(id, value);
        }
    }
    pub fn state(&self, id: ObjectId) -> u64 {
        self.state
            .read()
            .unwrap()
            .get(&id)
            .copied()
            .unwrap_or_default()
    }
    pub fn objects(&self, s: Site) -> impl Iterator<Item = (ObjectId, usize, Mat4, Vec3)> + '_ {
        let frame = s.frame();
        self.entries
            .get(&s.id.template)
            .into_iter()
            .flat_map(|t| t.props.iter())
            .map(move |p| (ObjectId(s.id, p.key), p.mesh, frame * p.local, p.tint))
    }
    pub fn obstacles(&self, s: Site) -> impl Iterator<Item = Obstacle> + '_ {
        self.entries[&s.id.template]
            .props
            .iter()
            .filter_map(move |p| {
                let mut o = p.shape?;
                o.center = s.frame().transform_point3(o.center);
                o.yaw += s.yaw;
                Some(o)
            })
    }
}

fn check<B: Biome>(w: &World<B>, p: Vec2, r: &Rules) -> std::result::Result<f32, &'static str> {
    let sample = w.sample_at(p.x, p.y);
    if B::location_biome(sample) & r.biomes == 0 {
        return Err("Biome");
    }
    if w.water_dist(p.x, p.y).min_element().min(w.sea(p.x, p.y)) < r.water + r.radius {
        return Err("Shore distance");
    }
    if B::outcrops(w.seed)
        .into_iter()
        .flatten()
        .any(|q| Vec2::new(q.x, q.z).distance(p) < r.radius + 22.)
    {
        return Err("Outcrop");
    }
    let n = r.radius.ceil() as i32;
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    let slope = r.slope.to_radians().tan();
    let mut row = [0.; 25];
    for j in -n..=n {
        let mut prev = 0.;
        for i in -n..=n {
            let x = p.x + i as f32;
            let z = p.y + j as f32;
            let c = w.channel(x, z);
            let y = w.sample_channel(x, z, c).x;
            if !y.is_finite() || y <= c.x + 0.12 {
                return Err("Water");
            }
            if y < r.low || y > r.high {
                return Err("Elevation");
            }
            let k = (i + n) as usize;
            let dx = if i > -n { y - prev } else { 0. };
            let dz = if j > -n { y - row[k] } else { 0. };
            if dx.hypot(dz) > slope {
                return Err("Slope");
            }
            prev = y;
            row[k] = y;
            lo = lo.min(y);
            hi = hi.max(y);
            if hi - lo > r.spread {
                return Err("Uneven ground");
            }
        }
    }
    let origin = [
        (p.x as i32).div_euclid(32) * 32,
        (p.y as i32).div_euclid(32) * 32,
    ];
    for rock in B::near_patch(w, origin, 32)
        .into_iter()
        .filter(|v| v.id >= 10)
    {
        if Vec2::new(rock.pos.x, rock.pos.z).distance(p) < r.radius + rock.scale.max_element() * 1.7
        {
            return Err("Rock");
        }
    }
    // One foundation for the whole instance. Seat the base a little into the ground.
    Ok(lo + (hi - lo) * 0.25)
}
impl Catalog {
    pub fn probe<B: Biome>(&self, w: &World<B>, x: i32, z: i32) -> Probe {
        let origin = Vec2::new(x as f32, z as f32) * CELL as f32;
        let mut result = Probe {
            point: Vec3::new(origin.x + 64., 0., origin.y + 64.),
            reason: "Density",
            site: None,
        };
        // One owner per cell. Rotate template priority without relying on directory order.
        if self.entries.is_empty() {
            return result;
        }
        let skip = hash(x, w.seed, z) as usize % self.entries.len();
        for t in self
            .entries
            .values()
            .cycle()
            .skip(skip)
            .take(self.entries.len())
        {
            let r = &t.rules;
            let salt = (t.uid ^ (t.uid >> 32)) as i32 ^ w.seed;
            // An odd multiplier is a permutation modulo 64. The quota is a hard upper bound.
            let shuffle = hash(x.div_euclid(8), salt, z.div_euclid(8));
            let index = (x.rem_euclid(8) + 8 * z.rem_euclid(8)) as u32;
            if ((index.wrapping_mul(shuffle | 1).wrapping_add(shuffle >> 16)) & 63) >= r.density {
                continue;
            }
            let random = hash(x, salt, z);
            if random % 100 >= r.chance {
                result.reason = "Probability";
                continue;
            }
            let mut dice = crate::world::Dice::new(random ^ 0x2382f1e7);
            result.reason = "Spacing";
            for _ in 0..24 {
                // Fit the complete clearing in one 32 m resident page, even at negative coordinates.
                let mut axis = || {
                    let k = dice.i(4) as i32;
                    let margin = r.radius.ceil() as i32 + 3;
                    let inner = (r.spacing * 0.5).ceil() as i32;
                    (32 * k + margin + dice.i((33 - 2 * margin) as u32) as i32)
                        .clamp(inner, 128 - inner)
                };
                let p = origin + Vec2::new(axis() as f32, axis() as f32);
                if w.basin_near(p,68.+r.radius).is_some(){result.reason="Watershed";continue;}
                let edge = |v: f32| ((v as i32).rem_euclid(32) - 16).abs();
                if edge(p.x).max(edge(p.y)) > 13 - r.radius.ceil() as i32 {
                    continue;
                }
                result.point = Vec3::new(p.x, w.sample_at(p.x, p.y).x, p.y);
                match check(w, p, r) {
                    Err(reason) => result.reason = reason,
                    Ok(y) => {
                        let choices: Vec<_> = (0..4).filter(|k| r.turns & (1 << k) != 0).collect();
                        let yaw = choices[dice.i(choices.len() as u32) as usize] as f32
                            * std::f32::consts::FRAC_PI_2;
                        let site = Site {
                            id: SiteId {
                                template: t.uid,
                                seed: w.seed,
                                x,
                                z,
                            },
                            anchor: Vec3::new(p.x, y, p.y),
                            yaw,
                            radius: r.radius,
                        };
                        return Probe {
                            point: site.anchor,
                            reason: "Accepted",
                            site: Some(site),
                        };
                    }
                }
            }
        }
        result
    }
}
/// Half-open ownership. Render and collision workers can visit in any order.
pub fn tile<B: Biome>(w: &World<B>, origin: [i32; 2]) -> Option<Site> {
    let cat = B::locations()?;
    let key = (origin[0].div_euclid(CELL), origin[1].div_euclid(CELL));
    let mut cache = w.sites.borrow_mut();
    if cache.len() >= 256 {
        cache.clear()
    }
    let s = (*cache
        .entry(key)
        .or_insert_with(|| cat.probe(w, key.0, key.1).site))?;
    ((s.anchor.x as i32).div_euclid(32) == origin[0].div_euclid(32)
        && (s.anchor.z as i32).div_euclid(32) == origin[1].div_euclid(32))
    .then_some(s)
}

// Optional client sidecar. A bad record never replaces a live map.
impl Catalog {
    pub fn restore(&self, path: &Path) -> Result<()> {
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(());
        }
        let data = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        self.apply_snapshot(&data)
    }
    pub fn apply_snapshot(&self, data: &str) -> Result<()> {
        let mut lines = data.lines();
        if lines.next() != Some("ARQ-SITE-STATE 1") {
            return Err("Unknown state file".into());
        }
        let mut map = BTreeMap::new();
        for line in lines {
            let words: Vec<_> = line.split_whitespace().collect();
            let bad = "Invalid object state";
            let [uid, seed, x, z, key, value] = words.as_slice() else {
                return Err(bad.into());
            };
            let site = SiteId {
                template: uid.parse().map_err(|_| bad)?,
                seed: seed.parse().map_err(|_| bad)?,
                x: x.parse().map_err(|_| bad)?,
                z: z.parse().map_err(|_| bad)?,
            };
            let id = ObjectId(site, key.parse().map_err(|_| bad)?);
            if map.insert(id, value.parse().map_err(|_| bad)?).is_some() {
                return Err(bad.into());
            }
        }
        *self.state.write().unwrap() = map;
        Ok(())
    }
    pub fn snapshot(&self) -> String {
        Self::encode_state(&self.state.read().unwrap())
    }
    fn encode_state(map: &BTreeMap<ObjectId, u64>) -> String {
        use std::fmt::Write;
        let mut text = "ARQ-SITE-STATE 1\n".to_string();
        for (ObjectId(s, k), v) in map.iter() {
            writeln!(text, "{} {} {} {} {k} {v}", s.template, s.seed, s.x, s.z).unwrap();
        }
        text
    }
    pub fn flush(&self, path: &Path) -> Result<()> {
        use std::sync::atomic::Ordering;
        let map = self.state.read().unwrap();
        if !self.dirty.load(Ordering::Acquire) {
            return Ok(());
        }
        let text = Self::encode_state(&map);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?
        }
        Scene::write(path, &text)?;
        self.dirty.store(false, Ordering::Release);
        Ok(())
    }
}
