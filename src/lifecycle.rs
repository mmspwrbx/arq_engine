//! Commands are checked at application time. A stale handle cannot affect
//! the next incarnation of the same stable key.
use super::*;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lifetime {
    Persistent,
    Temporary,
}

/// Scene extensions persist only these fields plus a versioned client payload.
/// Neither Entity, ViewId nor residency is a save key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveKey {
    pub id: StableId,
    pub region: Option<RegionKey>,
}

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct RegionKey {
    pub seed: i32,
    pub x: i32,
    pub z: i32,
}
impl RegionKey {
    pub fn at(seed: i32, point: Vec3) -> Self {
        Self {
            seed,
            x: (point.x / 32.).floor() as i32,
            z: (point.z / 32.).floor() as i32,
        }
    }
}
#[derive(Clone, Debug)]
pub struct ActorInfo {
    pub id: StableId,
    pub position: Vec3,
    pub active: bool,
    pub local: bool,
    pub state: &'static str,
    pub components: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugCommand {
    Spawn,
    Remove(StableId),
    Clear,
    Toggle(StableId),
}

/// Supply payload components only. Construct expensive resources after validation.
pub fn queue_spawn<B: Bundle>(
    commands: &mut Commands,
    id: StableId,
    life: Lifetime,
    region: Option<RegionKey>,
    make: impl FnOnce() -> B + Send + 'static,
) {
    commands.queue(move |world: &mut World| {
        if world.resource::<Registry>().ids.contains_key(&id) {
            world.resource_mut::<Registry>().rejected += 1;
            return;
        }
        let mut entity = world.spawn((id, life, Active(region.is_none()), make()));
        if let Some(key) = region {
            entity.insert(key);
        }
    });
}

pub fn queue_despawn(commands: &mut Commands, target: Entity) {
    commands.queue(move |world: &mut World| {
        if world.get::<Lifetime>(target).is_some() {
            world.despawn(target);
        }
    });
}

impl Simulation {
    pub fn save_keys(&mut self) -> Vec<SaveKey> {
        let mut q = self
            .world
            .query::<(&StableId, &Lifetime, Option<&RegionKey>)>();
        let mut keys: Vec<_> = q
            .iter(&self.world)
            .filter(|(_, l, _)| **l == Lifetime::Persistent)
            .map(|(id, _, region)| SaveKey {
                id: *id,
                region: region.copied(),
            })
            .collect();
        keys.sort_unstable_by_key(|k| k.id.0);
        keys
    }
    pub fn retire(&mut self, id: StableId) -> bool {
        let Some(entity) = self.resolve(id) else {
            return false;
        };
        queue_despawn(&mut self.world.commands(), entity);
        true
    }
}

/// A change of residency does not invalidate logical identity. Clients use
/// the return value to release or rebuild their transient bindings.
pub fn set_residency(
    active: &mut Mut<Active>,
    key: RegionKey,
    loaded: impl FnOnce(RegionKey) -> bool,
) -> bool {
    active.set_if_neq(Active(loaded(key)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycles_and_stale_commands() {
        let mut sim = Simulation::new(Execution::Serial);
        let id = StableId(2);
        let key = RegionKey::at(7, Vec3::new(-0.2, 0., 64.));
        assert_eq!((key.x, key.z), (-1, 2));
        for _ in 0..128 {
            let spawn = |s: &mut Simulation| {
                queue_spawn(
                    &mut s.world.commands(),
                    id,
                    Lifetime::Persistent,
                    Some(key),
                    || ViewId(2),
                )
            };
            spawn(&mut sim);
            spawn(&mut sim);
            assert!(sim.resolve(id).is_none());
            sim.run();
            let e = sim.resolve(id).unwrap();
            assert_eq!(
                sim.save_keys(),
                [SaveKey {
                    id,
                    region: Some(key)
                }]
            );
            let mut active = sim.world.get_mut::<Active>(e).unwrap();
            for loaded in [true, false, true] {
                assert!(set_residency(&mut active, key, |_| loaded));
            }
            assert!(sim.retire(id));
            spawn(&mut sim);
            queue_despawn(&mut sim.world.commands(), e);
            sim.run();
            assert_ne!(sim.resolve(id).unwrap(), e);
            sim.retire(id);
            sim.run();
            assert_eq!(sim.world.entities().len(), 0);
            assert!(sim.resolve(id).is_none());
        }
        let d = sim.diagnostics();
        assert_eq!((d.created, d.removed, d.rejected), (256, 256, 128));
    }
}
