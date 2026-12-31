//! Run explicitly with tools/cargo.ps1 -root . -command @('run','--example','ecs_scale').
//! No window, renderer, real-time clock or client data.
use arq_engine::{ecs::*, physics::STEP, Vec3};
use std::{hint::black_box, time::Instant};

#[derive(Component)]
struct Selected;
#[derive(Component, Default)]
struct Age(u32);

fn integrate(mut query: Query<(&mut Transform, &MotionState)>) {
    for (mut t, m) in &mut query {
        t.position += m.velocity * STEP;
    }
}
fn update(mut query: Query<&mut Age, With<Selected>>) {
    for mut age in &mut query {
        age.0 = age.0.wrapping_add(1);
    }
}
fn time(mut run: impl FnMut()) -> (f64, f64) {
    for _ in 0..12 {
        run();
    }
    let mut samples = [0.; 101];
    for us in &mut samples {
        let start = Instant::now();
        run();
        *us = start.elapsed().as_secs_f64() * 1e6;
    }
    samples.sort_by(f64::total_cmp);
    (samples[50], samples[95])
}
fn main() {
    println!("n,mode,step_us,p95_us,spawn_us,despawn_us");
    for n in [100, 1000, 10000, 100000] {
        let item = |i: usize| {
            (
                Transform::default(),
                MotionState {
                    velocity: Vec3::new(i as f32, 0., 1.),
                    grounded: true,
                },
                Age(0),
                Active(true),
            )
        };
        let mut dense = Vec::with_capacity(n);
        let start = Instant::now();
        dense.extend((0..n).map(item));
        let spawn = start.elapsed().as_secs_f64() * 1e6;
        let (step, p95) = time(|| {
            for (p, v, _, _) in &mut dense {
                p.position += v.velocity * STEP;
            }
            for (i, (_, _, counter, _)) in dense.iter_mut().enumerate() {
                if i % 2 == 0 {
                    counter.0 += 1;
                }
            }
            black_box(&dense);
        });
        let expected = dense
            .iter()
            .map(|(p, _, a, _)| (p.position.x as f64, a.0 as u64))
            .fold((0., 0), |(x, y), (a, b)| (x + a, y + b));
        let start = Instant::now();
        while let Some(v) = dense.pop() {
            black_box(v);
        }
        let remove = start.elapsed().as_secs_f64() * 1e6;
        println!("{n},Vec,{step:.3},{p95:.3},{spawn:.3},{remove:.3}");
        for mode in [Execution::Serial, Execution::Parallel] {
            let mut sim = Simulation::new(mode);
            sim.schedule
                .add_systems((integrate, update).in_set(Stage::Fixed));
            let mut ids = Vec::with_capacity(n);
            let start = Instant::now();
            let mut commands = sim.world.commands();
            for i in 0..n {
                ids.push(if i % 2 == 0 {
                    commands.spawn((item(i), Selected)).id()
                } else {
                    commands.spawn(item(i)).id()
                });
            }
            sim.world.flush();
            let spawn = start.elapsed().as_secs_f64() * 1e6;
            let (step, p95) = time(|| sim.run());
            let actual = sim
                .world
                .query::<(&Transform, &Age)>()
                .iter(&sim.world)
                .fold((0., 0), |(x, y), (p, a)| {
                    (x + p.position.x as f64, y + a.0 as u64)
                });
            assert_eq!(expected, actual);
            let start = Instant::now();
            let mut commands = sim.world.commands();
            for id in ids {
                commands.entity(id).despawn();
            }
            sim.world.flush();
            let remove = start.elapsed().as_secs_f64() * 1e6;
            let stats = sim.diagnostics();
            assert_eq!(
                (stats.created, stats.removed, stats.entities),
                (n as u64, n as u64, 0)
            );
            println!("{n},{mode:?},{step:.3},{p95:.3},{spawn:.3},{remove:.3}");
        }
    }
}
