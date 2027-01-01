use super::{
    assets::{self, Vertex},
    canvas::Canvas,
    scene::{Key, Scene},
};
use glam::{vec2, Mat4, Vec2, Vec3};
pub type Rect = [f32; 4];
pub type Color = [f32; 4];
pub const XYZ: [Color; 3] = [
    [1., 0.31, 0.27, 1.],
    [0.28, 0.92, 0.57, 1.],
    [0.22, 0.63, 1., 1.],
];
pub fn line(c: &mut Canvas, a: Vec2, b: Vec2, w: f32, col: Color) {
    let v = b - a;
    let r = v.length();
    let p = (a + b) * 0.5 - Vec2::splat(r * 0.5 + 2.);
    c.quad(
        [p.x, p.y, r + 4., r + 4.],
        [-10., v.to_angle(), r, w],
        col,
        col,
    )
}
pub fn rounded(c: &mut Canvas, [x, y, w, h]: Rect, r: f32, col: Color) {
    c.quad([x - 2., y - 2., w + 4., h + 4.], [-1., r, w, h], col, col)
}
pub fn inside([x, y, w, h]: Rect, p: Vec2) -> bool {
    p.x >= x && p.x < x + w && p.y >= y && p.y < y + h
}
#[derive(Clone, Copy)]
pub struct Camera {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            eye: Vec3::new(6., 4.8, 12.),
            yaw: -0.464,
            pitch: -0.25,
        }
    }
}
// Moller-Trumbore in mesh space. Do not normalize the transformed ray:
// t must remain comparable across different object scales.
fn nearest(triangles: &[Vertex], a: Vec3, d: Vec3, mut best: f32) -> f32 {
    for t in triangles.chunks_exact(3) {
        let v = assets::pos(&t[0]);
        let e = assets::pos(&t[1]) - v;
        let f = assets::pos(&t[2]) - v;
        let h = d.cross(f);
        let det = e.dot(h);
        if det.abs() < 1e-8 {
            continue;
        }
        let b = a - v;
        let u = b.dot(h) / det;
        let q = b.cross(e);
        let y = d.dot(q) / det;
        let dist = f.dot(q) / det;
        if u >= 0. && y >= 0. && u + y <= 1. && dist > 0.06 && dist < best {
            best = dist;
        }
    }
    best
}
impl Camera {
    pub fn dir(&self) -> Vec3 {
        let (s, c) = self.pitch.sin_cos();
        Vec3::new(self.yaw.sin() * c, s, -self.yaw.cos() * c)
    }
    pub fn vp(&self, r: Rect) -> Mat4 {
        let mut m = Mat4::perspective_rh(48f32.to_radians(), r[2] / r[3], 0.06, 350.);
        m.y_axis.y *= -1.;
        m * Mat4::look_at_rh(self.eye, self.eye + self.dir(), Vec3::Y)
    }
    pub fn project(&self, r: Rect, p: Vec3) -> Option<Vec2> {
        let v = self.vp(r) * p.extend(1.);
        (v.w > 0.06).then(|| {
            vec2(r[0], r[1]) + (v.truncate().truncate() / v.w + Vec2::ONE) * 0.5 * vec2(r[2], r[3])
        })
    }
    pub fn ray(&self, r: Rect, p: Vec2) -> Vec3 {
        let q = (p - vec2(r[0], r[1])) / vec2(r[2], r[3]) * 2. - Vec2::ONE;
        (self.vp(r).inverse().project_point3(q.extend(0.5)) - self.eye).normalize()
    }
    pub fn pick(
        &self,
        r: Rect,
        p: Vec2,
        s: &Scene,
        models: &[Vec<Vertex>],
        terrain: &[Vertex],
    ) -> Key {
        let ray = self.ray(r, p);
        let mut best = nearest(terrain, self.eye, ray, 350.);
        let mut id = 0;
        for (&k, o) in &s.items {
            let inv = o.matrix().inverse();
            let a = inv.transform_point3(self.eye);
            let d = inv.transform_vector3(ray);
            let t = nearest(&models[o.model], a, d, best);
            if t < best {
                best = t;
                id = k;
            }
        }
        id
    }
    pub fn placement(&self, r: Rect, p: Vec2, terrain: &[Vertex]) -> Option<Vec3> {
        let ray = self.ray(r, p);
        let t = nearest(terrain, self.eye, ray, 350.);
        (t < 350.).then(|| self.eye + ray * t)
    }
    pub fn gizmo(
        &self,
        c: &mut Canvas,
        r: Rect,
        p: Vec2,
        center: Vec3,
        tool: usize,
    ) -> Option<(usize, Vec2)> {
        let start = self.project(r, center)?;
        if !inside(r, start) {
            return None;
        }
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let mut hit = None;
        let mut best = 8.;
        let scale = (center - self.eye).length() * 0.13;
        for (i, &axis) in axes.iter().enumerate() {
            let mut segment = |a: Vec2, b: Vec2| {
                if !inside(r, a) || !inside(r, b) {
                    return;
                }
                let ab = b - a;
                let distance =
                    (p - a - ab * ((p - a).dot(ab) / ab.length_squared()).clamp(0., 1.)).length();
                if distance < best {
                    best = distance;
                    hit = Some((
                        i,
                        if tool == 0 {
                            ab * scale / ab.length_squared()
                        } else {
                            ab.normalize_or_zero()
                        },
                    ))
                }
                line(c, a, b, 3.8, [0.025, 0.035, 0.05, 0.79]);
                line(c, a, b, 2.1, XYZ[i])
            };
            if tool == 1 {
                let mut prev = None;
                for n in 0..=48 {
                    let (s, co) = (n as f32 * std::f32::consts::TAU / 48.).sin_cos();
                    let b = self.project(
                        r,
                        center + (axes[(i + 1) % 3] * co + axes[(i + 2) % 3] * s) * scale,
                    )?;
                    if let Some(a) = prev {
                        segment(a, b)
                    }
                    prev = Some(b)
                }
            } else {
                let end = self.project(r, center + axis * scale)?;
                segment(start, end);
                if inside(r, end) {
                    let v = (end - start).normalize_or_zero();
                    if tool == 2 {
                        rounded(c, [end.x - 4., end.y - 4., 8., 8.], 1., XYZ[i])
                    } else {
                        for k in [-1., 1.] {
                            line(c, end, end - v * 9. + v.perp() * k * 4., 3., XYZ[i])
                        }
                    }
                }
            }
        }
        rounded(c, [start.x - 4., start.y - 4., 8., 8.], 4., [1.; 4]);
        hit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pick_nearest_transformed_triangle_and_reject_empty_sky() {
        let mut r = super::super::Reader {
            data: assets::bake(),
            p: 60,
        };
        let meshes = assets::catalogue(&mut r);
        assert_eq!(meshes.len(), assets::NAMES.len());
        let mut s = Scene::demo();
        let c = Camera::default();
        let area = [216., 74., 805., 456.];
        for k in [1, 2, 3, 9, 4] {
            let o = &s.items[&k];
            let (a, b) = assets::bounds(&meshes[o.model]);
            let center = o.matrix().transform_point3((a + b) * 0.5);
            let p = c.project(area, center).unwrap();
            if k == 4 {
                // From the initial viewpoint crate 3 covers the center of crate 4.
                assert_eq!(c.pick(area, p, &s, &meshes, &[]), 3);
                s.remove(3);
            }
            assert_eq!(c.pick(area, p, &s, &meshes, &[]), k)
        }
        assert_eq!(c.pick(area, vec2(217., 75.), &s, &meshes, &[]), 0);
    }
    #[test]
    fn procedural_mesh_is_bounded_and_seeded() {
        let a = assets::landscape(123, 75);
        let b = assets::landscape(123, 75);
        let c = assets::landscape(124, 75);
        assert!(a.0.len() < 240000);
        let signature = |m: &assets::Mesh| m.0.iter().map(|t| t[1].to_bits()).collect::<Vec<_>>();
        assert!(signature(&a) == signature(&b));
        assert!(signature(&a) != signature(&c))
    }
}
