//! Shared rigid geometry for the ARQ kit. No GUI or client assets.
use crate::{Quat, Vec3};
use glam::vec3 as v;
pub const NAMES: [&str; 6] = ["Cabin", "Pine", "Granite", "Signpost", "Crate", "Beacon"];
pub type Vertex = [f32; 16];
#[derive(Default)]
pub struct Mesh(pub Vec<Vertex>);
impl Mesh {
    pub(crate) fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, col: u32) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        for p in [a, b, c] {
            let mut t = [0.; 16];
            t[..3].copy_from_slice(&p.to_array());
            t[3..6].copy_from_slice(&n.to_array());
            t[14] = f32::from_bits(u32::from_le_bytes([
                (col >> 16) as u8,
                (col >> 8) as u8,
                col as u8,
                255,
            ]));
            self.0.push(t)
        }
    }
    pub(crate) fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, col: u32) {
        self.tri(a, b, c, col);
        self.tri(c, d, a, col)
    }
    pub(crate) fn block(&mut self, p: Vec3, s: Vec3, angle: f32, col: u32) {
        let r = Quat::from_rotation_z(angle);
        let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|d| r * (s * d * 0.5));
        for (a, b, c) in [(x, y, z), (y, z, x), (z, x, y)] {
            for k in [-1., 1.] {
                let o = p + a * k;
                let u = b * k;
                self.quad(o - u - c, o + u - c, o + u + c, o - u + c, col)
            }
        }
    }
    pub(crate) fn cone(&mut self, p: Vec3, r: f32, h: f32, col: u32) {
        let f = |i: f32| {
            let (s, c) = (i * 0.785398 + h).sin_cos();
            p + v(r * c, 0., r * s)
        };
        for i in 0..8 {
            let a = f(i as f32);
            let b = f(i as f32 + 1.);
            self.tri(b, a, p + Vec3::Y * h, col);
            self.tri(a, b, p, col)
        }
    }
    pub(crate) fn model(i: usize) -> Self {
        let mut m = Mesh::default();
        let wood = 0x8e5032;
        let pale = 0xffdb94;
        let dark = 0x43333a;
        let red = 0xb43d24;
        match i {
            0 => {
                m.block(v(0., 0.14, 0.), v(4., 0.28, 3.8), 0., dark);
                for i in 0..11 {
                    m.block(
                        v(0., 0.36 + 0.198 * i as f32, 0.),
                        v(3.66, 0.19, 2.95),
                        0.,
                        if i % 3 == 0 { 0xa35b32 } else { 0xb56939 },
                    )
                }
                for z in [-1.47, 1.47] {
                    m.tri(v(-1.85, 2.4, z), v(1.85, 2.4, z), v(0., 4., z), wood)
                }
                for k in [-1., 1.] {
                    for z in [-1.46, 1.46] {
                        m.block(v(1.77 * k, 1.32, z), v(0.16, 2.24, 0.15), 0., dark)
                    }
                    let a = -0.71 * k;
                    m.block(v(k * 1.08, 3.21, 0.), v(2.94, 0.18, 3.88), a, red);
                    for j in -5..=5 {
                        m.block(
                            v(k * 1.14, 3.3, j as f32 * 0.35),
                            v(2.94, 0.056, 0.046),
                            a,
                            0xe66a39,
                        )
                    }
                    m.block(v(k * 1.08, 3.21, 1.96), v(2.94, 0.16, 0.12), a, pale);
                    for z in [-0.7, 0.7] {
                        m.block(v(k * 1.84, 1.54, z), v(0.06, 1., 0.85), 0., dark);
                        m.block(v(k * 1.89, 1.54, z), v(0.04, 0.82, 0.67), 0., 0xffb039);
                        m.block(v(k * 1.93, 1.54, z), v(0.05, 0.87, 0.055), 0., dark)
                    }
                    let x = 1.13 * k;
                    m.block(v(x, 1.49, 1.5), v(0.92, 1., 0.12), 0., pale);
                    m.block(v(x, 1.49, 1.57), v(0.74, 0.82, 0.06), 0., 0xffb431);
                    m.block(v(x, 1.49, 1.61), v(0.06, 0.9, 0.05), 0., dark);
                    m.block(v(x, 1.49, 1.61), v(0.8, 0.06, 0.05), 0., dark);
                    m.block(v(x, 0.97, 1.6), v(1., 0.1, 0.24), 0., dark);
                }
                m.block(v(0., 1.29, 1.54), v(1., 2., 0.15), 0., dark);
                m.block(v(0., 1.24, 1.65), v(0.79, 1.87, 0.09), 0., 0x206065);
                m.block(v(0.28, 1.25, 1.74), v(0.09, 0.1, 0.09), 0., pale);
                m.block(v(0., 0.09, 2.), v(1.65, 0.18, 0.52), 0., wood);
                m.block(v(0., 3.05, 1.5), v(0.62, 0.62, 0.06), 0.785, pale);
                m.block(v(0., 3.05, 1.54), v(0.46, 0.46, 0.04), 0.785, 0x354858);
                m.block(v(-1.1, 3.72, -0.45), v(0.52, 1.74, 0.5), 0., 0x61565a);
                m.block(v(-1.1, 4.59, -0.45), v(0.66, 0.18, 0.64), 0., dark)
            }
            1 => {
                m.block(v(0., 1.6, 0.), v(0.27, 3.2, 0.27), 0., wood);
                for j in 0..5 {
                    let f = j as f32;
                    m.cone(
                        v(0., 0.7 + 0.76 * f, 0.),
                        1.44 - 0.207 * f,
                        2.24 - 0.19 * f,
                        [0x12443f, 0x165049, 0x1e6752, 0x2d795b, 0x499263][j],
                    )
                }
            }
            2 => {
                for j in 0..8 {
                    let point = |i: usize| {
                        let (s, c) = (i as f32 * 0.785398).sin_cos();
                        v(c * 1.14, 0.33 + (0.34 * c).abs(), s * 0.8)
                    };
                    let a = point(j);
                    let b = point(j + 1);
                    let top = v(0.3, 1.25, 0.04);
                    let col = 0x838991;
                    m.tri(b, a, top, col);
                    m.quad(
                        a,
                        b,
                        b * 0.81 - Vec3::Y * 0.67,
                        a * 0.81 - Vec3::Y * 0.67,
                        0x696d77,
                    )
                }
            }
            3 => {
                m.block(v(0., 1., 0.), v(0.17, 2., 0.16), 0., wood);
                for k in [-1., 1.] {
                    m.block(
                        v(0.21 * k, 1.48 + 0.21 * k, 0.135),
                        v(1.42, 0.34, 0.1),
                        0.065 * k,
                        if k > 0. { red } else { 0xd78d32 },
                    );
                    m.block(
                        v(0.24 * k, 1.48 + 0.21 * k, 0.196),
                        v(0.76, 0.06, 0.02),
                        0.065 * k,
                        pale,
                    )
                }
            }
            4 => {
                m.block(v(0., 0.45, 0.), v(0.94, 0.88, 0.86), 0., wood);
                for k in [-1., 1.] {
                    for y in [0.08, 0.82] {
                        m.block(v(0., y, 0.45 * k), v(0.96, 0.13, 0.08), 0., 0xd38c46)
                    }
                    m.block(
                        v(0., 0.45, 0.46 * k),
                        v(1.05, 0.11, 0.08),
                        0.67 * k,
                        0xd38c46,
                    );
                    m.block(v(0.42 * k, 0.45, 0.), v(0.11, 0.91, 0.93), 0., dark)
                }
            }
            _ => {
                m.block(v(0., 0.45, 0.), v(0.54, 0.77, 0.45), 0., 0xffad29);
                for y in [0.09, 0.84] {
                    m.block(v(0., y, 0.), v(0.76, 0.17, 0.64), 0., dark)
                }
                for x in [-0.27, 0.27] {
                    m.block(v(x, 0.46, 0.), v(0.08, 0.72, 0.51), 0., dark)
                }
                m.cone(v(0., 0.89, 0.), 0.5, 0.4, red)
            }
        }
        m
    }
}
pub fn pos(t: &Vertex) -> Vec3 {
    Vec3::from_slice(t)
}
#[cfg(feature="editor")]
pub fn bounds(m: &[Vertex]) -> (Vec3, Vec3) {
    m.iter()
        .map(pos)
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| {
            (a.min(p), b.max(p))
        })
}
