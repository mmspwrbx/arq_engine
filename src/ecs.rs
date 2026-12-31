//! Standalone CPU simulation. Clients supply the clock and the extraction boundary.
use crate::{Quat, Vec3};
#[path = "lifecycle.rs"]
mod lifecycle;
pub use bevy_ecs;
pub use bevy_ecs::prelude::*;
use bevy_ecs::schedule::ExecutorKind;
use bevy_tasks::{ComputeTaskPool, TaskPoolBuilder};
pub use lifecycle::*;
use std::{collections::HashMap, time::Instant};

#[derive(Component, Clone, Copy, Default, PartialEq, Debug)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Quat,
}
#[derive(Component, Clone, Copy, Default, PartialEq, Debug)]
pub struct PreviousTransform(pub Transform);
#[derive(Component, Clone, Copy, Default, PartialEq, Debug)]
pub struct MotionState {
    pub velocity: Vec3,
    pub grounded: bool,
}
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub struct ViewId(pub u32);
/// Attach at spawn and keep for the lifetime of a managed object.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub struct Active(pub bool);

/// Application-defined save key, unique within a World. Never persist Entity bits.
#[derive(Component, Clone, Copy, Debug, Hash, Eq, PartialEq)]
#[component(immutable)]
pub struct StableId(pub u64);

#[derive(Resource, Default)]
struct Registry {
    ids: HashMap<StableId, Entity>,
    created: u64,
    removed: u64,
    rejected: u64,
}

/// Fixed is the controller's existing tick loop. Physics, pose and contacts
/// stay adjacent per tick even if several ticks are due in one display frame.
#[derive(SystemSet, Debug, Clone, Copy, Hash, Eq, PartialEq)]
pub enum Stage {
    Input,
    Fixed,
    Interactions,
    Extract,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Execution {
    Serial,
    Parallel,
}

#[derive(Clone, Default)]
pub struct Diagnostics {
    pub active: usize,
    pub entities: u32,
    pub component_types: usize,
    pub archetypes: usize,
    pub created: u64,
    pub removed: u64,
    pub workers: usize,
    pub schedule_us: f64,
    pub actors: Vec<ActorInfo>,
    pub rejected: u64,
    pub systems: Vec<(&'static str, f64)>,
}

pub struct Simulation {
    pub world: World,
    pub schedule: Schedule,
    activity: QueryState<&'static Active>,
    workers: usize,
    last_us: f64,
}
impl Simulation {
    pub fn new(mode: Execution) -> Self {
        let mut world = World::new();
        world.init_resource::<Registry>();
        world
            .register_component_hooks::<Active>()
            .on_add(|mut w, _| w.resource_mut::<Registry>().created += 1)
            .on_remove(|mut w, _| w.resource_mut::<Registry>().removed += 1);
        world
            .register_component_hooks::<StableId>()
            .on_insert(|mut w, ctx| {
                let key = *w.get::<StableId>(ctx.entity).unwrap();
                let mut reg = w.resource_mut::<Registry>();
                assert!(!reg.ids.contains_key(&key), "duplicate stable ID {key:?}");
                reg.ids.insert(key, ctx.entity);
            })
            .on_replace(|mut w, ctx| {
                let key = *w.get::<StableId>(ctx.entity).unwrap();
                w.resource_mut::<Registry>().ids.remove(&key);
            });
        let activity = world.query::<&Active>();
        let mut schedule = Schedule::default();
        let workers = match mode {
            Execution::Serial => {
                schedule.set_executor_kind(ExecutorKind::SingleThreaded);
                0
            }
            Execution::Parallel => {
                schedule.set_executor_kind(ExecutorKind::MultiThreaded);
                ComputeTaskPool::get_or_init(|| {
                    TaskPoolBuilder::new()
                        .num_threads(2)
                        .thread_name("ARQ ECS".into())
                        .build()
                })
                .thread_num()
            }
        };
        schedule.configure_sets(
            (
                Stage::Input,
                Stage::Fixed,
                Stage::Interactions,
                Stage::Extract,
            )
                .chain(),
        );
        Self {
            world,
            schedule,
            activity,
            workers,
            last_us: 0.,
        }
    }
    pub fn resolve(&self, key: StableId) -> Option<Entity> {
        self.world.resource::<Registry>().ids.get(&key).copied()
    }
    pub fn elapsed_us(&self) -> f64 {
        self.last_us
    }
    pub fn run(&mut self) {
        let t = Instant::now();
        self.world.flush();
        self.schedule.run(&mut self.world);
        self.last_us = t.elapsed().as_secs_f64() * 1e6;
        self.world.clear_trackers();
    }
    /// Only requested by the diagnostics panel. Count component types actually in use.
    pub fn diagnostics(&mut self) -> Diagnostics {
        let reg = self.world.resource::<Registry>();
        let mut types = std::collections::HashSet::new();
        let mut archetypes = 0;
        for arch in self.world.archetypes().iter().filter(|a| !a.is_empty()) {
            types.extend(arch.iter_components());
            archetypes += 1;
        }
        Diagnostics {
            active: self.activity.iter(&self.world).filter(|a| a.0).count(),
            entities: self.world.entities().len(),
            created: reg.created,
            removed: reg.removed,
            component_types: types.len(),
            archetypes,
            workers: self.workers,
            schedule_us: self.last_us,
            actors: Vec::new(),
            rejected: reg.rejected,
            systems: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Resource, Default)]
    struct Observed(Vec<u32>);
    #[test]
    fn deferred_lifecycle_identity_and_order() {
        for mode in [Execution::Serial, Execution::Parallel] {
            let mut sim = Simulation::new(mode);
            sim.world.init_resource::<Observed>();
            let id = StableId(184);
            sim.schedule.add_systems((
                (move |mut cmd: Commands| {
                    cmd.spawn((id, Active(true), ViewId(3)));
                })
                .in_set(Stage::Input),
                (|q: Query<Entity, Added<ViewId>>, mut cmd: Commands| {
                    cmd.entity(q.single().unwrap()).insert(ViewId(7));
                })
                .in_set(Stage::Fixed),
                (|q: Query<&ViewId, Changed<ViewId>>, mut log: ResMut<Observed>| {
                    log.0.push(q.single().unwrap().0);
                })
                .in_set(Stage::Extract),
            ));
            sim.run();
            let first = sim.resolve(id).unwrap();
            assert_eq!(sim.diagnostics().active, 1);
            sim.world.commands().entity(first).despawn();
            sim.world.flush();
            assert!(sim.resolve(id).is_none());
            sim.run();
            assert_ne!(sim.resolve(id).unwrap(), first);
            let d = sim.diagnostics();
            assert_eq!((d.created, d.removed), (2, 1));
            assert_eq!(sim.world.resource::<Observed>().0, [7, 7]);
        }
    }
}
