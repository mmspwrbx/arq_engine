use crate::{sky::Sky, Mat4, Vec3};
pub struct Input {
    pub keys: [bool; 128],
    pub wheel: f32,
    pub dt: f32,
    pub frame: i32,
    pub auto: bool,
    pub focus: bool,
    pub debug: bool,
    pub manual: bool,
    pub seed: i32,
}
/// Optional RG8 material layer in the actor's terrain space. The client
/// retains world history and only repaints when the field changes.
pub const FIELD_SIZE: usize = 768;
#[derive(Default)]
pub struct SurfaceField {
    pub center: [f32; 2],
    pub pixels: Vec<u8>,
    pub dirty: bool,
    pub visible: bool,
}
/// Slot zero is the local view. All other slots reuse its meshes and materials.
pub const MAX_VIEWS: usize = 64;
pub struct ActorView {
    pub id: crate::ecs::ViewId,
    /// Generation-aware source for motion history and transient audio.
    pub source: crate::ecs::Entity,
    pub palette: [Mat4; 64],
    pub fabric: [crate::Vec4; 429],
    pub props: [Vec<[[f32; 4]; 4]>; 5],
    pub sounds: Vec<(String, f32, f32, f32)>,
}
pub struct Frame {
    pub views: Vec<ActorView>,
    pub surface: SurfaceField,
    pub palette: [Mat4; 64],
    /// Optional per-actor batches. Each instance uses the renderer's four vec4 attributes.
    pub props: [Vec<[[f32; 4]; 4]>; 5],
    pub fabric: [crate::Vec4; 429],
    pub feet: Vec3,
    pub light: Vec3,
    pub active: bool,
    pub sounds: Vec<(String, f32, f32, f32)>,
    pub ripples: [[f32; 4]; 16],
    pub velocity: Vec3,
    pub brush: [[f32; 4]; 5],
    pub stride: [f32; 2],
    pub contacts: Vec<Vec3>,
    pub targets: Vec<Vec3>,
    pub bones: Vec<[Vec3; 2]>,
    /// Optional debug segments for reachable poses and obstructed contacts.
    pub guides: Vec<[Vec3; 2]>,
    pub blocked: Vec<[Vec3; 2]>,
    pub bounds: Vec<Vec3>,
    pub label: String,
    pub compass: bool,
    pub heading: f32,
    pub prompt: Option<(Vec3, &'static str, &'static str)>,
    pub route: String,
}
impl Default for Frame {
    fn default() -> Self {
        Self {
            views: Vec::new(),
            surface: Default::default(),
            palette: [Mat4::IDENTITY; 64],
            props: Default::default(),
            fabric: [crate::Vec4::ZERO; 429],
            feet: Vec3::ZERO,
            light: Vec3::ZERO,
            active: false,
            sounds: vec![],
            ripples: [[0.; 4]; 16],
            velocity: Vec3::ZERO,
            brush: [[0.; 4]; 5],
            stride: [0.; 2],
            contacts: Vec::new(),
            targets: Vec::new(),
            bones: Vec::new(),
            guides: Vec::new(),
            blocked: Vec::new(),
            bounds: Vec::new(),
            label: String::new(),
            compass: false,
            heading: 0.,
            prompt: None,
            route: String::new(),
        }
    }
}
pub trait Actor {
    fn debug_command(&mut self, _command: crate::ecs::DebugCommand) {}
    fn ecs_diagnostics(&mut self) -> Option<crate::ecs::Diagnostics> {
        None
    }
    /// Prepare a stationary pose and camera once on entry to the title menu.
    /// The first call precedes streaming, so a client can resume at a saved site.
    fn title_view(&mut self, _sky: &mut Sky, _pos: &mut Vec3, _angles: &mut Vec3, out: &mut Frame) {
        out.active = false;
    }
    /// Advance just the title camera while the actor pose stays frozen.
    fn title_camera(&mut self, _dt: f32, _feet: Vec3, _pos: &mut Vec3, _angles: &mut Vec3) {}
    fn relocate(&mut self, _angles: Vec3) {}
    fn save_game(&self, _sky: &Sky) {}
    fn save_named(&mut self, _sky: &Sky, _name: &str) -> Result<(), String> {
        Err("Сохранение недоступно".into())
    }
    fn support(&mut self, _index: usize, _triangles: &[[Vec3; 3]]) {}
    fn update(
        &mut self,
        input: Input,
        sky: &mut Sky,
        pos: &mut Vec3,
        angles: &mut Vec3,
        out: &mut Frame,
    );
}
pub struct Clip {
    pub frames: Vec<(f32, Vec<Mat4>)>,
}
pub fn blend(a: Mat4, b: Mat4, t: f32) -> Mat4 {
    let (sa, qa, pa) = a.to_scale_rotation_translation();
    let (sb, qb, pb) = b.to_scale_rotation_translation();
    Mat4::from_scale_rotation_translation(
        sa.lerp(sb, t),
        qa.normalize().slerp(qb.normalize(), t),
        pa.lerp(pb, t),
    )
}
impl Clip {
    pub fn open(path: &std::path::Path) -> Self {
        let data = std::fs::read(path).unwrap();
        let n = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
        assert!((1..=64).contains(&n));
        let mut frames = vec![];
        for frame in data[4..].chunks_exact(4 + 48 * n) {
            let mut numbers = frame
                .chunks_exact(4)
                .map(|s| f32::from_le_bytes(s.try_into().unwrap()));
            let phase = numbers.next().unwrap();
            let mut bone = || {
                let mut v = || {
                    Vec3::new(
                        numbers.next().unwrap(),
                        numbers.next().unwrap(),
                        numbers.next().unwrap(),
                    )
                };
                Mat4::from_cols(
                    v().extend(0.),
                    v().extend(0.),
                    v().extend(0.),
                    v().extend(1.),
                )
            };
            frames.push((phase, (0..n).map(|_| bone()).collect()));
        }
        Self { frames }
    }
    pub fn sample(&self, f: f32, joints: &mut [Mat4], weight: f32) {
        let a = f.floor() as usize;
        let b = (a + 1).min(self.frames.len() - 1);
        for ((j, x), y) in joints
            .iter_mut()
            .zip(&self.frames[a].1)
            .zip(&self.frames[b].1)
        {
            let m = blend(*x, *y, f.fract());
            *j = if weight >= 1. {
                m
            } else {
                blend(*j, m, weight)
            };
        }
    }
    /// Close a recorded cycle against the following repetition at matching phase.
    /// Only the leading overlap changes. No per-frame work or extra palette is needed.
    pub fn close_cycle(&mut self, first: usize, overlap: f32) {
        assert!(overlap > 0. && overlap < 0.5);
        let start = self.frames[first].0;
        for i in first..first + 44 {
            let phase = self.frames[i].0;
            let u = (phase - start).rem_euclid(1.) / overlap;
            if u >= 1. {
                break;
            }
            let end = self.cycle(i + 1, phase);
            let j = end.floor() as usize;
            if j <= i + 1 || j + 1 >= self.frames.len() {
                break;
            }
            let (left, right) = self.frames.split_at_mut(j);
            for ((dst, a), b) in left[i].1.iter_mut().zip(&right[0].1).zip(&right[1].1) {
                let next = blend(*a, *b, end.fract());
                *dst = blend(next, *dst, u * u * (3. - 2. * u));
            }
        }
    }
    pub fn cycle(&self, first: usize, phase: f32) -> f32 {
        for i in first..first + 44 {
            let a = self.frames[i].0;
            let b = (self.frames[i + 1].0 - a).rem_euclid(1.);
            let t = (phase - a).rem_euclid(1.);
            if b > 0. && t <= b {
                return i as f32 + t / b;
            }
        }
        first as f32
    }
}

/// Solve a two-link chain in model or world space. Keep the end effector and
/// its children rigid. The bind points give lengths independent of clip blending.
pub fn limb(
    b: &mut [Mat4],
    chain: std::ops::Range<usize>,
    bind: [Vec3; 3],
    goal: Vec3,
    bend: Vec3,
    rotation: Option<crate::Quat>,
) {
    use crate::Quat;
    let i = chain.start;
    let [base, mid, end] = bind;
    let start = b[i].transform_point3(base);
    let offset = goal - start;
    let len = offset.length();
    if len < 1e-5 || !len.is_finite() {
        return;
    }
    let a = base.distance(mid);
    let c = mid.distance(end);
    let d = len.clamp((a - c).abs() + 1e-4, a + c - 1e-4);
    let axis = offset / len;
    let along = (d * d + a * a - c * c) / (2. * d);
    let side = (bend - axis * axis.dot(bend))
        .try_normalize()
        .unwrap_or_else(|| axis.any_orthonormal_vector());
    let elbow = start + axis * along + side * (a * a - along * along).max(0.).sqrt();
    let target = start + axis * d;
    let align = |idx: usize, origin: Vec3, tip: Vec3, rest: Vec3, segment: Vec3| {
        let old = b[idx].to_scale_rotation_translation().1.normalize();
        let delta = Quat::from_rotation_arc(old * segment.normalize(), (tip - origin).normalize());
        let rot = (delta * old).normalize();
        Mat4::from_rotation_translation(rot, origin - rot * rest)
    };
    let upper = align(i, start, elbow, base, mid - base);
    let lower = align(i + 1, elbow, target, mid, end - mid);
    let old = b[i + 2];
    let spin = rotation.map_or(Quat::IDENTITY, |q| {
        q * old.to_scale_rotation_translation().1.normalize().inverse()
    });
    let correction =
        Mat4::from_rotation_translation(spin, target - spin * old.transform_point3(end));
    b[i] = upper;
    b[i + 1] = lower;
    for joint in &mut b[i + 2..chain.end] {
        *joint = correction * *joint;
    }
}

pub fn leg(b: &mut [Mat4], i: usize, bind: [Vec3; 3], goal: Vec3, pole: Vec3) {
    limb(b, i..i + 4, bind, goal, pole, None)
}
