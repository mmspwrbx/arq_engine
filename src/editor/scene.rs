//! Only these components cross the editor / file boundary.
use super::assets::NAMES;
use crate::{ecs::*, Mat4, Quat, Vec3};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
};

pub type Key = u64;
pub const LIMIT: usize = 512;
pub type Result<T = ()> = std::result::Result<T, String>;
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Label {
    pub name: String,
    pub group: String,
    pub parent: Key,
}
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Model(pub usize);
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Size(pub Vec3);
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Spin(pub f32);
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Tint(pub Vec3);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Position,
    Rotation,
    Scale,
    Tint,
    Spin,
}
pub struct Meta {
    pub kind: Field,
    pub title: &'static str,
    pub lo: f32,
    pub hi: f32,
    pub step: f32,
    pub count: usize,
}
pub const FIELDS: [Meta; 5] = [
    Meta {
        kind: Field::Position,
        title: "Position",
        lo: -500.,
        hi: 500.,
        step: 0.025,
        count: 3,
    },
    Meta {
        kind: Field::Rotation,
        title: "Rotation",
        lo: -3600.,
        hi: 3600.,
        step: 0.65,
        count: 3,
    },
    Meta {
        kind: Field::Scale,
        title: "Scale",
        lo: 0.05,
        hi: 15.,
        step: 0.01,
        count: 3,
    },
    Meta {
        kind: Field::Tint,
        title: "Tint",
        lo: 0.,
        hi: 2.,
        step: 0.01,
        count: 3,
    },
    Meta {
        kind: Field::Spin,
        title: "Spin  /  deg per sec",
        lo: -360.,
        hi: 360.,
        step: 1.,
        count: 1,
    },
];
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub label: Label,
    pub model: usize,
    pub pos: Vec3,
    pub angles: Vec3,
    pub size: Vec3,
    pub tint: Option<Vec3>,
    pub spin: Option<f32>,
}
impl Object {
    pub fn new(model: usize, pos: Vec3) -> Self {
        Self {
            label: Label {
                name: NAMES[model].into(),
                group: "Props".into(),
                parent: 0,
            },
            pos,
            model,
            angles: Vec3::ZERO,
            size: Vec3::ONE,
            tint: None,
            spin: None,
        }
    }
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.size, self.transform().rotation, self.pos)
    }
    fn transform(&self) -> Transform {
        let v = self.angles * std::f32::consts::PI / 180.;
        Transform {
            position: self.pos,
            rotation: Quat::from_euler(glam::EulerRot::YXZ, v.y, v.x, v.z),
        }
    }
    pub fn get(&self, f: Field) -> Option<Vec3> {
        Some(match f {
            Field::Position => self.pos,
            Field::Rotation => self.angles,
            Field::Scale => self.size,
            Field::Tint => self.tint?,
            Field::Spin => Vec3::splat(self.spin?),
        })
    }
    pub fn set(&mut self, idx: usize, axis: usize, n: f32) {
        let f = &FIELDS[idx];
        let mut v = self.get(f.kind).unwrap();
        v[axis] = n.clamp(f.lo, f.hi);
        match f.kind {
            Field::Position => self.pos = v,
            Field::Rotation => self.angles = v,
            Field::Scale => self.size = v,
            Field::Tint => self.tint = Some(v),
            Field::Spin => self.spin = Some(v.x),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub profile: Profile,
    pub seed: i32,
    pub relief: u32,
    pub next: Key,
    pub items: BTreeMap<Key, Object>,
}
/// A single root component, independent of streamed instances.
#[derive(Clone, Copy, PartialEq, Debug, Component)]
pub struct Profile(pub [i32; 7]); // kind, density %, far m, biome, hour x10, day, weather
impl Profile {
    pub const SAMPLE: Self = Self([2, 100, 3650, 0, 120, 104, 0]);
}
#[derive(Component)]
struct Generation(i32, u32);
const ROOT: StableId = StableId(u64::MAX);
impl Scene {
    pub fn demo() -> Self {
        let mut s = Scene {
            profile: Profile::SAMPLE,
            seed: 1070,
            relief: 72,
            next: 1,
            items: BTreeMap::new(),
        };
        for (model, name, group, x, z, scale, yaw) in [
            (0, "Ranger cabin", "Camp", 0., 0., 1., 14.),
            (3, "Trail marker", "Camp", 2.9, 2.1, 1., -20.),
            (4, "Supply crate", "Camp", -2.2, 2., 1., 12.),
            (4, "Spare tools", "Camp", -3.25, 1.8, 0.82, -10.),
            (5, "Survey beacon", "Camp", -2.2, 2., 0.72, 0.),
            (1, "White pine", "Woodland", -4.1, -1.7, 1.28, 12.),
            (1, "Young pine", "Woodland", -5.4, 1.2, 0.88, 23.),
            (1, "Lakeside pine", "Woodland", 4.4, -2., 1., 0.),
            (2, "Granite", "Woodland", 4.1, 1., 1., 0.),
            (2, "Outcrop", "Woodland", -4.5, 2.5, 0.75, 50.),
        ] {
            let mut o = Object::new(model, Vec3::new(x, 0., z));
            o.label.name = name.into();
            o.label.group = group.into();
            o.size = Vec3::splat(scale);
            o.angles.y = yaw;
            if model == 5 {
                o.label.parent = 3;
                o.pos.y = 0.9;
                o.spin = Some(55.)
            }
            if model == 0 {
                o.tint = Some(Vec3::ONE)
            }
            s.add(o);
        }
        s
    }
    pub fn add(&mut self, o: Object) -> Key {
        let k = self.next;
        self.items.insert(k, o);
        self.next = self.next.saturating_add(1);
        k
    }
    pub fn remove(&mut self, k: Key) {
        self.items.remove(&k);
        for v in self.items.values_mut() {
            if v.label.parent == k {
                v.label.parent = 0
            }
        }
    }
    pub fn branch(&self, k: Key) -> Self {
        let mut s = self.clone();
        s.items.retain(|&id, _| {
            let mut p = id;
            while p != 0 {
                if p == k {
                    return true;
                }
                p = self.items[&p].label.parent;
            }
            false
        });
        s.items.get_mut(&k).unwrap().label.parent = 0;
        s
    }
    pub fn instantiate(&mut self, p: &Scene, delta: Vec3) -> Key {
        let map: HashMap<_, _> = p
            .items
            .keys()
            .enumerate()
            .map(|(i, &k)| (k, self.next.saturating_add(i as u64)))
            .collect();
        let mut root = 0;
        for (&k, o) in &p.items {
            let mut o = o.clone();
            o.pos += delta;
            if o.label.parent != 0 {
                o.label.parent = map[&o.label.parent]
            } else {
                root = map[&k]
            }
            self.add(o);
        }
        root
    }
    fn validate(&self) -> Result {
        let [kind, density, far, biome, hour, day, weather] = self.profile.0;
        if !(0..=2).contains(&kind)
            || !(0..=100).contains(&density)
            || !(1000..=3650).contains(&far)
            || !(0..=3).contains(&biome)
            || !(0..=239).contains(&hour)
            || !(0..=365).contains(&day)
            || !(0..=14).contains(&weather)
        {
            return Err("World setting out of range".into());
        }
        if self.items.len() > LIMIT
            || self.relief > 150
            || self.next == 0
            || self.next > u64::MAX - 1024
            || self.seed.unsigned_abs() > 9999999
        {
            return Err("Scene limit exceeded".into());
        }
        for (&key, o) in &self.items {
            if key == 0 || key >= self.next || o.model >= NAMES.len() {
                return Err("Invalid ID or resource".into());
            }
            for s in [&o.label.name, &o.label.group] {
                if s.trim().is_empty() || s.chars().count() > 40 || s.chars().any(char::is_control)
                {
                    return Err("Invalid name or group".into());
                }
            }
            for f in &FIELDS {
                if let Some(v) = o.get(f.kind) {
                    if !v.is_finite() || v.min_element() < f.lo || v.max_element() > f.hi {
                        return Err(format!("Invalid {}", f.title));
                    }
                }
            }
            let mut k = key;
            for _ in 0..self.items.len() {
                k = self.items.get(&k).ok_or("Missing parent")?.label.parent;
                if k == 0 {
                    break;
                }
            }
            if k != 0 {
                return Err("Circular reference".into());
            }
        }
        Ok(())
    }
    pub fn encode(&self, prefab: bool) -> String {
        let mut t = if prefab {
            "ARQ-PREFAB\t1\n".into()
        } else {
            format!(
                "ARQ-SCENE\t2\t{}\t{}\t{}\t{}\n",
                self.seed,
                self.relief,
                self.next,
                self.profile.0.map(|x| x.to_string()).join(" ")
            )
        };
        for (k, o) in &self.items {
            t += &format!(
                "{}\t{}\t{}\t{}\t{}",
                k, o.label.parent, o.label.group, o.label.name, NAMES[o.model]
            );
            for f in &FIELDS {
                t.push('\t');
                if let Some(v) = o.get(f.kind) {
                    for i in 0..f.count {
                        if i != 0 {
                            t.push(' ')
                        }
                        t += &v[i].to_string()
                    }
                } else {
                    t.push('-')
                }
            }
            t.push('\n')
        }
        t
    }
    pub fn parse(t: &str, prefab: bool) -> Result<Self> {
        let bad = "Invalid or incompatible document";
        let mut lines = t.lines();
        let header: Vec<_> = lines.next().ok_or(bad)?.split('\t').collect();
        let mut profile = Profile::SAMPLE;
        let (seed, relief, next) = match &header[..] {
            ["ARQ-PREFAB", "1"] if prefab => (0, 0, 1),
            ["ARQ-SCENE", "2", a, b, c, config] if !prefab => {
                profile = Profile(
                    config
                        .split_whitespace()
                        .map(str::parse)
                        .collect::<std::result::Result<Vec<i32>, _>>()
                        .map_err(|_| bad)?
                        .try_into()
                        .map_err(|_| bad)?,
                );
                (
                    a.parse().map_err(|_| bad)?,
                    b.parse().map_err(|_| bad)?,
                    c.parse().map_err(|_| bad)?,
                )
            }
            ["ARQ-SCENE", "1", a, b, c] if !prefab => (
                a.parse().map_err(|_| bad)?,
                b.parse().map_err(|_| bad)?,
                c.parse().map_err(|_| bad)?,
            ),
            _ => return Err(bad.into()),
        };
        let mut s = Scene {
            profile,
            seed,
            relief,
            next,
            items: BTreeMap::new(),
        };
        for line in lines {
            let p: Vec<_> = line.split('\t').collect();
            if p.len() != 10 || s.items.len() >= LIMIT {
                return Err(bad.into());
            }
            let k: Key = p[0].parse().map_err(|_| bad)?;
            let model = NAMES
                .iter()
                .position(|&n| n == p[4])
                .ok_or("Unknown mesh reference")?;
            let vec = |i: usize| -> Result<Vec3> {
                let v = p[i]
                    .split_whitespace()
                    .map(str::parse::<f32>)
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|_| bad)?;
                if v.len() != 3 {
                    return Err(bad.into());
                }
                Ok(Vec3::from_slice(&v))
            };
            let o = Object {
                label: Label {
                    name: p[3].into(),
                    group: p[2].into(),
                    parent: p[1].parse().map_err(|_| bad)?,
                },
                model,
                pos: vec(5)?,
                angles: vec(6)?,
                size: vec(7)?,
                tint: if p[8] == "-" { None } else { Some(vec(8)?) },
                spin: if p[9] == "-" {
                    None
                } else {
                    Some(p[9].parse().map_err(|_| bad)?)
                },
            };
            if s.items.insert(k, o).is_some() {
                return Err("Repeated ID".into());
            }
            if prefab {
                s.next = s.next.max(k.saturating_add(1))
            }
        }
        s.validate()?;
        if prefab && s.items.values().filter(|o| o.label.parent == 0).count() != 1 {
            return Err("Prefab requires one root".into());
        }
        Ok(s)
    }
    pub fn load(path: &Path, prefab: bool) -> Result<Self> {
        if fs::metadata(path).map_err(|e| e.to_string())?.len() > 1024 * 1024 {
            return Err("File too large".into());
        }
        Self::parse(
            &fs::read_to_string(path).map_err(|e| e.to_string())?,
            prefab,
        )
    }
    pub fn save(&self, path: &Path, prefab: bool) -> Result {
        self.validate()?;
        let data = self.encode(prefab);
        if Self::parse(&data, prefab)?.items != self.items {
            return Err("Verification failed".into());
        }
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        let result = f.write_all(data.as_bytes()).and_then(|_| f.sync_all());
        drop(f);
        result.and_then(|_| fs::rename(&tmp, path)).map_err(|e| {
            let _ = fs::remove_file(tmp);
            e.to_string()
        })
    }
}

// Preserve authored Euler values (including complete revolutions) independently of simulation.
#[derive(Component, Clone, Copy)]
struct Angles(Vec3);
#[derive(Resource)]
struct Delta(f32);
fn animate(mut q: Query<(&mut Transform, &Spin)>, dt: Res<Delta>) {
    for (mut t, s) in &mut q {
        t.rotation = (Quat::from_rotation_y(s.0.to_radians() * dt.0) * t.rotation).normalize()
    }
}
fn apply(sim: &mut Simulation, before: &Scene, after: &Scene) {
    if let Some(e) = sim.resolve(ROOT) {
        sim.world
            .commands()
            .entity(e)
            .insert((after.profile, Generation(after.seed, after.relief)));
    } else {
        let bundle = (after.profile, Generation(after.seed, after.relief));
        queue_spawn(
            &mut sim.world.commands(),
            ROOT,
            Lifetime::Persistent,
            None,
            move || bundle,
        );
    }
    for k in before.items.keys() {
        if !after.items.contains_key(k) {
            let e = sim.resolve(StableId(*k)).unwrap();
            queue_despawn(&mut sim.world.commands(), e);
        }
    }
    for (&k, o) in &after.items {
        if before.items.get(&k) == Some(o) {
            continue;
        }
        let id = StableId(k);
        let bundle = (
            o.transform(),
            Angles(o.angles),
            Size(o.size),
            o.label.clone(),
            Model(o.model),
        );
        if let Some(e) = sim.resolve(id) {
            sim.world.commands().entity(e).insert(bundle);
        } else {
            queue_spawn(
                &mut sim.world.commands(),
                id,
                Lifetime::Persistent,
                None,
                move || bundle,
            );
        }
    }
    sim.world.flush();
    for (&k, o) in &after.items {
        if before.items.get(&k) == Some(o) {
            continue;
        }
        let e = sim.resolve(StableId(k)).unwrap();
        let mut cmd = sim.world.commands();
        let mut c = cmd.entity(e);
        if let Some(v) = o.tint {
            c.insert(Tint(v));
        } else {
            c.remove::<Tint>();
        }
        if let Some(v) = o.spin {
            c.insert(Spin(v));
        } else {
            c.remove::<Spin>();
        }
    }
    sim.world.flush()
}
fn world(s: &Scene) -> Simulation {
    let mut sim = Simulation::new(Execution::Serial);
    let mut empty = s.clone();
    empty.items.clear();
    apply(&mut sim, &empty, s);
    sim.world.insert_resource(Delta(0.));
    sim.schedule.add_systems(animate.in_set(Stage::Fixed));
    sim
}
pub struct Document {
    sim: Simulation,
    play: Option<Simulation>,
    settings: (i32, u32, Key),
    pub selected: Key,
    undo: Vec<(Scene, Key)>,
    redo: Vec<(Scene, Key)>,
}
impl Document {
    pub fn new(s: Scene) -> Self {
        Self {
            sim: world(&s),
            play: None,
            settings: (s.seed, s.relief, s.next),
            selected: s.items.keys().next().copied().unwrap_or(0),
            undo: vec![],
            redo: vec![],
        }
    }
    pub fn playing(&self) -> bool {
        self.play.is_some()
    }
    pub fn play(&mut self) {
        self.play = if self.playing() {
            None
        } else {
            Some(world(&self.snapshot()))
        }
    }
    pub fn frame(&mut self, dt: f32) -> Scene {
        if let Some(sim) = &mut self.play {
            sim.world.resource_mut::<Delta>().0 = dt;
            sim.run()
        }
        self.snapshot()
    }
    pub fn snapshot(&mut self) -> Scene {
        let playing = self.play.is_some();
        let sim = self.play.as_mut().unwrap_or(&mut self.sim);
        let root = sim.resolve(ROOT).unwrap();
        let w = &mut sim.world;
        let profile = *w.get::<Profile>(root).unwrap();
        let &Generation(seed, relief) = w.get(root).unwrap();
        let mut q = w.query::<(
            &StableId,
            &Transform,
            &Angles,
            &Size,
            &Label,
            &Model,
            Option<&Tint>,
            Option<&Spin>,
        )>();
        let items = q
            .iter(w)
            .map(|(id, t, a, size, label, model, tint, spin)| {
                let angles = if playing {
                    let (y, x, z) = t.rotation.to_euler(glam::EulerRot::YXZ);
                    Vec3::new(x, y, z) * (180. / std::f32::consts::PI)
                } else {
                    a.0
                };
                (
                    id.0,
                    Object {
                        label: label.clone(),
                        model: model.0,
                        pos: t.position,
                        angles,
                        size: size.0,
                        tint: tint.map(|t| t.0),
                        spin: spin.map(|s| s.0),
                    },
                )
            })
            .collect();
        let next = self.settings.2;
        Scene {
            profile,
            seed,
            relief,
            next,
            items,
        }
    }
    fn install(&mut self, old: &Scene, new: &Scene, k: Key) {
        apply(&mut self.sim, old, new);
        self.settings = (new.seed, new.relief, new.next.max(old.next));
        self.selected = k;
    }
    pub fn change(&mut self, new: Scene, key: Key, continuation: bool) -> Result {
        if self.playing() {
            return Err("Stop Play first".into());
        }
        new.validate()?;
        let old = self.snapshot();
        if new != old {
            let sel = self.selected;
            self.install(&old, &new, key);
            if !continuation {
                if self.undo.len() >= 96 {
                    self.undo.remove(0);
                }
                self.undo.push((old, sel));
            }
            self.redo.clear()
        }
        Ok(())
    }
    pub fn history(&mut self, redo: bool) {
        if self.playing() {
            return;
        }
        if let Some((new, k)) = if redo {
            self.redo.pop()
        } else {
            self.undo.pop()
        } {
            let old = self.snapshot();
            let sel = self.selected;
            self.install(&old, &new, k);
            if redo {
                self.undo.push((old, sel))
            } else {
                self.redo.push((old, sel))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifecycle_tracks_ids_and_removes_only_the_target() {
        let mut d = Document::new(Scene::demo());
        let survivor = d.sim.resolve(StableId(1));
        let old = d.sim.resolve(StableId(3)).unwrap();
        let mut s = d.snapshot();
        s.remove(3);
        d.change(s, 0, false).unwrap();
        assert!(d.sim.resolve(StableId(3)).is_none());
        assert_eq!(d.snapshot().items[&5].label.parent, 0);
        d.history(false);
        assert_eq!(d.snapshot(), Scene::demo());
        assert_ne!(old, d.sim.resolve(StableId(3)).unwrap());
        assert_eq!(survivor, d.sim.resolve(StableId(1)));
        d.history(true);
        assert_eq!(d.sim.diagnostics().entities, 10)
    }
    #[test]
    fn component_edits_and_drag_are_reversible() {
        let mut d = Document::new(Scene::demo());
        let e = d.sim.resolve(StableId(1)).unwrap();
        for n in 1..=4 {
            let mut s = d.snapshot();
            let o = s.items.get_mut(&1).unwrap();
            o.label.name = "House".into();
            o.set(0, 0, n as f32);
            o.tint = None;
            o.spin = Some(34.);
            d.change(s, 1, n > 1).unwrap();
        }
        assert_eq!(d.sim.world.get::<Transform>(e).unwrap().position.x, 4.);
        assert!(d.sim.world.get::<Tint>(e).is_none());
        assert_eq!(d.sim.world.get::<Spin>(e), Some(&Spin(34.)));
        d.history(false);
        assert_eq!(d.snapshot(), Scene::demo());
        d.history(true);
        assert_eq!(d.snapshot().items[&1].label.name, "House");
    }
    #[test]
    fn prefab_remaps_links_and_high_water_mark() {
        let mut d = Document::new(Scene::demo());
        let mut s = d.snapshot();
        let source = s.branch(3);
        let p = Scene::parse(&source.encode(true), true).unwrap();
        let a = s.instantiate(&p, Vec3::X);
        let b = s.instantiate(&p, Vec3::Z);
        assert_ne!(a, b);
        assert_eq!(s.items[&(a + 1)].label.parent, a);
        assert_eq!(s.items[&(b + 1)].label.parent, b);
        s.items.get_mut(&a).unwrap().spin = Some(30.);
        assert_eq!(s.items[&b].spin, None);
        let text = s.encode(false);
        assert_eq!(Scene::parse(&text, false).unwrap(), s);
        d.change(s, a, false).unwrap();
        d.history(false);
        assert!(d.snapshot().next > b + 1);
    }
    #[test]
    fn invalid_scene_cannot_modify_world() {
        let mut d = Document::new(Scene::demo());
        let s = d.snapshot();
        for parent in [5, 99] {
            let mut o = s.clone();
            o.items.get_mut(&3).unwrap().label.parent = parent;
            assert!(d.change(o, 3, false).is_err())
        }
        let text = s.encode(false);
        for bad in [
            text.replace("ARQ-SCENE\t2", "ARQ-SCENE\t99"),
            text.replace("Cabin", "missing"),
            text.replace("0 0 0", "NaN 0 0"),
            text.replace("0 0 0", "0 -inf 0"),
            format!("{}{}\n", text, text.lines().nth(1).unwrap()),
        ] {
            assert!(Scene::parse(&bad, false).is_err())
        }
        assert_eq!(d.snapshot(), s);
    }
    #[test]
    fn play_uses_disposable_simulation() {
        let mut d = Document::new(Scene::demo());
        let s = d.snapshot();
        d.play();
        assert_ne!(d.frame(0.2).items[&5].angles, s.items[&5].angles);
        assert!(d.change(s.clone(), 5, false).is_err());
        d.play();
        assert_eq!(s, d.snapshot());
    }
}
