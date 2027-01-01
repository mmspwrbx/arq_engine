use crate::Vec3;
pub(crate) const TEX: usize = 699064;
pub(crate) struct Part {
    pub(crate) spin: bool,
    pub(crate) pivot: Vec3,
    pub(crate) v: u64,
    pub(crate) i: u64,
    pub(crate) n: [u32; 3],
}
pub(crate) fn decode(data: &[u8]) -> Option<Vec<Part>> {
    if data.get(..8)? != b"ARQSTAT1" {
        return None;
    }
    let u = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
    let count = u(8)?;
    if !(1..=128).contains(&count) {
        return None;
    }
    let mut p = 12 + 2 * TEX;
    let mut parts = vec![];
    for _ in 0..count {
        let spin = u(p + 8)? != 0;
        let nv = u(p + 12)?;
        let n = [u(p + 16)?, u(p + 20)?, u(p + 24)?];
        if n.iter().any(|k| *k > n[0] || k % 3 != 0) {
            return None;
        }
        let pivot = Vec3::new(
            f32::from_bits(u(p + 28)?),
            f32::from_bits(u(p + 32)?),
            f32::from_bits(u(p + 36)?),
        );
        p += 40;
        let v = (p - 12) as u64;
        p += nv as usize * 64;
        let i = (p - 12) as u64;
        let end = p + n[0] as usize * 4;
        if data
            .get(p..end)?
            .chunks_exact(4)
            .any(|s| u32::from_le_bytes(s.try_into().unwrap()) >= nv)
        {
            return None;
        }
        parts.push(Part {
            spin,
            pivot,
            v,
            i,
            n,
        });
        p = end;
    }
    (p == data.len()).then_some(parts)
}

type Face = [Vec3; 3];
struct Node {
    lo: Vec3,
    hi: Vec3,
    range: std::ops::Range<usize>,
    skip: usize,
}

// Depth-first AABB tree. Empty ranges are branches. A rejected node skips
// its entire subtree. No heap allocation or model IO during an orbit.
#[derive(Default)]
pub(super) struct Hull {
    faces: Vec<Face>,
    nodes: Vec<Node>,
}
impl Hull {
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        let mut hull = Self::default();
        for part in decode(data)? {
            if part.spin {
                continue;
            }
            let point = |index: &[u8]| {
                let p = 12
                    + part.v as usize
                    + 64 * u32::from_le_bytes(index.try_into().unwrap()) as usize;
                let read = |j: usize| f32::from_le_bytes(data[j..j + 4].try_into().unwrap());
                Vec3::new(read(p), read(p + 4), read(p + 8))
            };
            let start = 12 + part.i as usize;
            // Keep the structural detail level regardless of the visual LOD.
            for f in data[start..start + part.n[1] as usize * 4].chunks_exact(12) {
                hull.faces
                    .push([point(&f[..4]), point(&f[4..8]), point(&f[8..])]);
            }
        }
        if !hull.faces.is_empty() {
            hull.split(0, hull.faces.len());
        }
        Some(hull)
    }
    fn split(&mut self, a: usize, b: usize) {
        let faces = &mut self.faces[a..b];
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut lo = -hi;
        for &v in faces.iter().flatten() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            lo,
            hi,
            range: a..b,
            skip: id + 1,
        });
        if b - a > 12 {
            let span = hi - lo;
            let axis = (0..3).max_by(|&i, &j| span[i].total_cmp(&span[j])).unwrap();
            let center = |p: &Face| p[0][axis] + p[1][axis] + p[2][axis];
            let m = (a + b) / 2;
            faces.select_nth_unstable_by(m - a, |x, y| center(x).total_cmp(&center(y)));
            self.split(a, m);
            self.split(m, b);
            self.nodes[id].range = 0..0;
            self.nodes[id].skip = self.nodes.len();
        }
    }
    // Ground contact of posts and overhanging stairs that are smaller than
    // the navigation rectangles. Distance to the plinth edges in plan view.
    pub fn openness(&self, p: crate::Vec2) -> f32 {
        let center = super::at(p, 0.);
        let range = Vec3::new(1.35, 0.36, 1.35);
        let mut d = 1.35f32;
        self.visit(center - range, center + range, |face| {
            for j in 0..3 {
                let a = face[j];
                let b = face[(j + 1) % 3];
                if a.y.min(b.y) > 0.36 || a.y.max(b.y) < -0.15 {
                    continue;
                }
                let edge = super::xz(b - a);
                let v = p - super::xz(a);
                let t = (v.dot(edge) / edge.length_squared().max(0.00001)).clamp(0., 1.);
                d = d.min((v - edge * t).length());
            }
        });
        0.26 + 0.74 * crate::world::smoothstep(0.05, 1.35, d)
    }

    pub fn visit(&self, lo: Vec3, hi: Vec3, mut emit: impl FnMut(Face)) {
        let mut id = 0;
        while let Some(node) = self.nodes.get(id) {
            if node.hi.cmplt(lo).any() || node.lo.cmpgt(hi).any() {
                id = node.skip;
                continue;
            }
            for &f in &self.faces[node.range.clone()] {
                emit(f);
            }
            id += 1;
        }
    }
}
