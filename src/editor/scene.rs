pub(crate) use crate::composition::*;
use crate::{ecs::*, Quat, Vec3};
pub(crate) use crate::composition::Result;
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
