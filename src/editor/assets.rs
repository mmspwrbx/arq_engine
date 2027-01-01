//! Original low-poly kit, baked once into an ARQ draw catalogue.
use super::{Highlands, Reader};
pub(crate) use crate::kit::*;
use crate::{
    world::{hash, World},
    Vec3,
};
use glam::vec3 as v;
fn words(out: &mut Vec<u8>, data: &[u32]) {
    for n in data {
        out.extend(n.to_le_bytes())
    }
}
pub fn bake() -> Vec<u8> {
    let mut out = vec![];
    words(&mut out, &[0x1257, 0, 0]);
    words(&mut out, &[0; 9]);
    words(
        &mut out,
        &[50f32.to_bits(), 0.06f32.to_bits(), 350f32.to_bits()],
    );
    words(
        &mut out,
        &[1, 1, 1, 5, 1, 1, 4, u32::MAX, NAMES.len() as u32],
    );
    for name in NAMES {
        let mut slot = [0; 32];
        slot[..name.len()].copy_from_slice(name.as_bytes());
        out.extend(slot);
        out.extend([0; 2048 + 96]);
    }
    let mut draws = vec![NAMES.len() as u32];
    let mut vertices = vec![];
    for i in 0..NAMES.len() {
        let m = Mesh::model(i).0;
        let (a, b) = bounds(&m);
        let n = m.len() as u32;
        draws.extend([i as u32, 0, 1, 1, 0, vertices.len() as u32, n, 0, 0, 0]);
        for v in [(a + b) * 0.5, (b - a) * 0.5] {
            draws.extend(v.to_array().map(f32::to_bits))
        }
        draws.extend([350f32.to_bits(), 0, 0]);
        vertices.extend(m)
    }
    let n = vertices.len() as u32;
    words(&mut out, &[n]);
    for v in vertices {
        words(&mut out, &v.map(f32::to_bits))
    }
    words(&mut out, &[n]);
    for i in 0..n {
        words(&mut out, &[i])
    }
    words(&mut out, &draws);
    out
}
// This preview profile accepts flat, vertex-coloured triangle lists only.
pub fn catalogue(r: &mut Reader) -> Vec<Vec<Vertex>> {
    assert_eq!(r.u(), 1);
    for value in [1, 1, 5, 1, 1, 4] {
        assert_eq!(r.u(), value)
    }
    r.take(4);
    assert_eq!(r.u() as usize, NAMES.len());
    for name in NAMES {
        let slot = r.take(32);
        assert_eq!(slot.split(|b| *b == 0).next(), Some(name.as_bytes()));
        r.take(2048 + 96);
    }
    let start = r.p;
    let n = r.u();
    // Bound the combined upload to the shared Canvas staging buffer.
    assert!(n > 0 && n as usize <= 2048 * 2048 * 4 / 68);
    let mut vertices = Vec::new();
    for _ in 0..n {
        let vertex: Vertex = std::array::from_fn(|_| r.f());
        assert!(vertex[..6].iter().all(|n| n.is_finite()));
        vertices.push(vertex)
    }
    assert_eq!(r.u(), n);
    for i in 0..n {
        assert_eq!(r.u(), i)
    }
    assert_eq!(r.u() as usize, NAMES.len());
    let mut meshes = vec![];
    let mut next = 0;
    for i in 0..NAMES.len() {
        assert_eq!(r.u(), i as u32);
        r.take(12);
        assert_eq!(r.u(), 0);
        let a = r.u() as usize;
        let count = r.u() as usize;
        assert_eq!(a, next);
        assert!(count > 0);
        assert_eq!(count % 3, 0);
        next += count;
        meshes.push(vertices[a..a + count].to_vec());
        r.take(48);
    }
    assert_eq!(next, n as usize);
    assert_eq!(r.p, r.data.len());
    r.p = start;
    meshes
}

pub fn landscape(seed: i32, relief: u32) -> Mesh {
    use crate::world::{smoothstep, Dice};
    let world = World::<Highlands>::new(seed);
    let center = world.sample_at(0., 0.).x;
    let mut m = Mesh::default();
    let mut rng = Dice::new(hash(7, seed, 91));
    let height = |x: f32, z: f32| {
        let r = x.hypot(z);
        let ridge = smoothstep(28., 93., r);
        let arq = (world.sample_at(x * 4., z * 4.).x - center).clamp(-25., 40.);
        let h = arq.abs() * 0.43 + 14. + (x * 0.17 + z * 0.08).sin() * 7. + (z * 0.19).cos() * 6.;
        smoothstep(6.6, 13., r) * (-2.2 + (x * 0.3).sin() * 0.77 + arq * 0.052)
            + ridge * h * relief as f32 / 114.
    };
    let point = |i: i32, j: i32| {
        let coord = |k: i32| {
            let a = k.abs() as f32;
            k.signum() as f32 * (a.min(22.) * 0.57 + (a - 22.).max(0.) * 2.35)
        };
        let (x, z) = (coord(i), coord(j));
        let r = x.hypot(z);
        v(
            x,
            height(x, z) + smoothstep(20., 88., r) * (hash(i, seed, j) % 100) as f32 * 0.05,
            z,
        )
    };
    let grid: Vec<_> = (-68..=68)
        .flat_map(|i| (-68..=68).map(move |j| point(i, j)))
        .collect();
    for i in 0..136 {
        for j in 0..136 {
            let a = i * 137 + j;
            let p = grid[a];
            let col = if p.y > 20. + rng.r(-2., 2.) {
                0xe2f3ff
            } else if p.y > 7. {
                [0x60657a, 0x69728a, 0x748299][rng.i(3) as usize % 3]
            } else if p.z > 1.5 && (p.x - (p.z * 0.9).sin() * 0.7).abs() < 1.1 {
                0xcfa665
            } else {
                [0x91aa52, 0x9faf55, 0x8da553, 0xa7b25c][rng.i(4) as usize % 4]
            };
            m.quad(p, grid[a + 1], grid[a + 138], grid[a + 137], col)
        }
    }
    m.quad(
        v(-180., -1.42, -180.),
        v(-180., -1.42, 180.),
        v(180., -1.42, 180.),
        v(180., -1.42, -180.),
        0x299eab,
    );
    for _ in 0..1450 {
        let x = rng.r(-55., 55.);
        let z = rng.r(-55., 55.);
        let y = height(x, z);
        if x.hypot(z) < 9. || (z > 0. && z < 17. && x.abs() < 15.) || y < -1.35 || y > 10. {
            continue;
        }
        let p = v(x, y - 0.6, z);
        let s = rng.r(0.55, 1.3);
        m.cone(p, 1.43 * s, 4.6 * s, 0x204940);
        m.cone(p + Vec3::Y * 1.7 * s, 1.15 * s, 3.8 * s, 0x316950)
    }
    for _ in 0..4500 {
        let x = rng.r(-7., 7.);
        let z = rng.r(-7., 7.);
        if x.hypot(z) > 6.5 || z > 1.4 && (x - (z * 0.9).sin() * 0.7).abs() < 1.35 {
            continue;
        }
        let p = v(x, 0., z);
        let color = if rng.f() < 0.05 { 0xffce42 } else { 0xb6c450 };
        m.tri(
            p,
            p + v(0.05, rng.r(0.05, 0.26), 0.),
            p + Vec3::X * 0.06,
            color,
        )
    }
    m
}
