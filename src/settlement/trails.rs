//! Seed-local inter-site paths. Planning never reads a streamed or modified tile.
use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

const STEP: f32 = 17.; // includes the natural shallow strips every 102 metres
const DETOUR: f32 = 360.;
type Key = (i32, u64, u64);
type PathCell = Arc<OnceLock<Vec<Road>>>;
#[derive(Default)]
pub(super) struct Network {
    links: Mutex<BTreeMap<Key, PathCell>>,
    blocks: Mutex<BTreeMap<(i32, i32, i32), Arc<OnceLock<Vec<Road>>>>>,
}
fn near(r: &Road, p: Vec2, half: f32) -> bool {
    let a = xz(r.0);
    let b = xz(r.1);
    (p - p.clamp(a.min(b), a.max(b))).abs().max_element() <= half + 9.
}
impl Kit {
    /// World-space trail fragments in a square. Each unordered edge has a
    /// canonical direction, including when requested from the opposite end.
    pub fn trails<B: Biome>(&self, w: &World<B>, p: Vec2, half: f32) -> Vec<Road> {
        let span = self.spacing * 0.5;
        let lo = ((p - Vec2::splat(half + 9.)) / span).floor().as_ivec2();
        let hi = ((p + Vec2::splat(half + 9.)) / span).floor().as_ivec2();
        let mut out = Vec::new();
        for z in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let cell = {
                    let mut map = self.network.blocks.lock().unwrap();
                    if map.len() > 256 {
                        map.clear();
                    }
                    map.entry((w.seed, x, z)).or_default().clone()
                };
                let center = (Vec2::new(x as f32, z as f32) + Vec2::splat(0.5)) * span;
                for r in cell.get_or_init(|| self.block(w, center, span * 0.5)) {
                    // A segment can occur in two padded blocks.
                    if near(r, p, half) && !out.iter().any(|q: &Road| q.0 == r.0 && q.1 == r.1) {
                        out.push(r.clone());
                    }
                }
            }
        }
        out
    }
    fn block<B: Biome>(&self, w: &World<B>, center: Vec2, half: f32) -> Vec<Road> {
        let max = self.spacing * 3.65;
        let mut out = vec![];
        // A Gabriel edge has an empty diameter disk. All possible blockers
        // are at most one edge length from any point of the chord.
        let mut plans = self.nearby(w, center, half + DETOUR + max + 32.);
        plans.sort_by_key(|s| s.id);
        for (i, a) in plans.iter().enumerate() {
            let u = xz(a.center);
            for b in &plans[i + 1..] {
                let v = xz(b.center);
                let d = u.distance(v);
                let mid = (u + v) * 0.5;
                let t = ((center - u).dot(v - u) / (d * d)).clamp(0., 1.);
                if d > max || center.distance(u.lerp(v, t)) > half * 1.415 + DETOUR + 13. {
                    continue;
                }
                if plans
                    .iter()
                    .any(|s| s.id != a.id && s.id != b.id && xz(s.center).distance(mid) < d * 0.5)
                {
                    continue;
                }
                let edge = {
                    let mut map = self.network.links.lock().unwrap();
                    if map.len() > 384 {
                        map.clear();
                    }
                    map.entry((w.seed, a.id, b.id)).or_default().clone()
                };
                let path = edge.get_or_init(|| self.route(w, a, b));
                out.extend(path.iter().filter(|r| near(r, center, half)).cloned());
            }
        }
        out
    }
    fn route<B: Biome>(&self, w: &World<B>, a: &Plan, b: &Plan) -> Vec<Road> {
        let u = xz(a.center);
        let v = xz(b.center);
        let sites = self.nearby(w, (u + v) * 0.5, u.distance(v) * 0.5 + DETOUR);
        let field = Field {
            kit: self,
            w,
            sites,
        };
        let starts = field.gates(a);
        let ends = field.gates(b);
        if starts.is_empty() || ends.is_empty() {
            return vec![];
        }
        let mut rejected = HashSet::new();
        let mut samples = HashMap::new();
        let mut checked = HashMap::new();
        // Only sample every metre on the winning corridor. Reject and retry
        // shortcuts over ravines or water missed by the coarse lattice.
        for _ in 0..12 {
            let mut queue = BinaryHeap::new();
            let mut cost = HashMap::new();
            let mut parent = HashMap::new();
            for &(k, _) in &starts {
                cost.insert(k, 0);
                queue.push(Reverse((0, 0, k)));
            }
            let mut found = None;
            while let Some(Reverse((_, g, k))) = queue.pop() {
                if cost[&k] != g {
                    continue;
                }
                if ends.iter().any(|e| e.0 == k) {
                    found = Some(k);
                    break;
                }
                if cost.len() > 5200 {
                    break;
                }
                let p = point(k);
                let (y, _) = *samples.entry(k).or_insert_with(|| sample(w, p));
                for (dx, dz) in [
                    (-1, 0),
                    (1, 0),
                    (0, 1),
                    (0, -1),
                    (-1, 1),
                    (1, 1),
                    (-1, -1),
                    (1, -1),
                ] {
                    let j = (k.0 + dx, k.1 + dz);
                    let q = point(j);
                    let t = ((q - u).dot(v - u) / (v - u).length_squared()).clamp(0., 1.);
                    if q.distance(u.lerp(v, t)) > DETOUR || rejected.contains(&(k, j)) {
                        continue;
                    }
                    let (h, depth) = *samples.entry(j).or_insert_with(|| sample(w, q));
                    let len = p.distance(q);
                    let slope = (h - y).abs() / len;
                    if depth > 0.42 || slope > 0.44 {
                        continue;
                    }
                    let bend = if parent
                        .get(&k)
                        .is_some_and(|&prev| prev != (k.0 - dx, k.1 - dz))
                    {
                        3.
                    } else {
                        0.
                    };
                    let next = g
                        + ((len * (1. + 9. * slope * slope + if depth > -0.25 { 1.6 } else { 0. })
                            + bend)
                            * 100.) as i32;
                    if next >= *cost.get(&j).unwrap_or(&i32::MAX) {
                        continue;
                    }
                    parent.insert(j, k);
                    cost.insert(j, next);
                    queue.push(Reverse((next + (q.distance(v) * 115.) as i32, next, j)));
                }
            }
            let Some(mut k) = found else { break };
            let mut path = vec![ends.iter().find(|e| e.0 == k).unwrap().1, point(k)];
            let mut ok = true;
            while let Some(&j) = parent.get(&k) {
                if !*checked
                    .entry((j, k))
                    .or_insert_with(|| field.safe(point(j), point(k)))
                {
                    rejected.insert((j, k));
                    rejected.insert((k, j));
                    ok = false;
                }
                path.push(point(j));
                k = j;
            }
            if !ok {
                continue;
            }
            path.push(starts.iter().find(|e| e.0 == k).unwrap().1);
            path.reverse();
            // Break up straight grid runs without introducing discontinuities
            // where two routes use the same valley. Leave street links fixed.
            for i in 2..path.len().saturating_sub(2) {
                let p = path[i];
                let phase = (w.seed & 1023) as f32;
                let q = p + Vec2::new(
                    3.8 * (p.y * 0.055 + p.x * 0.018 + phase).sin(),
                    3.8 * (p.x * 0.069 - p.y * 0.024 - phase).cos(),
                );
                if field.safe(path[i - 1], q) && field.safe(q, path[i + 1]) {
                    path[i] = q;
                }
            }
            // Round corners only if the cut is itself passable.
            let mut line = vec![path[0]];
            for trio in path.windows(3) {
                let p = trio[1].lerp(trio[0], 0.29);
                let q = trio[1].lerp(trio[2], 0.29);
                if field.safe(p, q) {
                    line.extend([p, q]);
                } else {
                    line.push(trio[1]);
                }
            }
            line.push(*path.last().unwrap());
            let points: Vec<_> = line.into_iter().map(|p| at(p, sample(w, p).0)).collect();
            return points
                .windows(2)
                .map(|p| {
                    Road(
                        p[0],
                        p[1],
                        1.25 + 0.14 * (p[0].x * 0.046 + p[0].z * 0.034).sin(),
                    )
                })
                .collect();
        }
        vec![]
    }
}
type Node = (i32, i32);
fn point(k: Node) -> Vec2 {
    Vec2::new(k.0 as f32, k.1 as f32) * STEP
}
fn sample<B: Biome>(w: &World<B>, p: Vec2) -> (f32, f32) {
    let ch = w.channel(p.x, p.y);
    let h = w.sample_channel(p.x, p.y, ch).x;
    (h, ch.x - h)
}
struct Field<'a, B: Biome> {
    kit: &'a Kit,
    w: &'a World<B>,
    sites: Vec<Arc<Plan>>,
}
impl<B: Biome> Field<'_, B> {
    fn gates(&self, s: &Plan) -> Vec<(Node, Vec2)> {
        let mut gates = Vec::new();
        // Prefer the ends of the high street, then work back toward the plaza.
        let mut street: Vec<_> = s
            .roads
            .iter()
            .filter(|r| r.2 >= 1.55)
            .map(|r| xz(r.1))
            .collect();
        street.sort_by(|p, q| {
            q.distance_squared(xz(s.center))
                .total_cmp(&p.distance_squared(xz(s.center)))
        });
        for p in street {
            let k = (p / STEP).floor().as_ivec2();
            for i in [0, 1] {
                for j in [0, 1] {
                    let node = (k.x + i, k.y + j);
                    let q = point(node);
                    if gates.iter().any(|&(n, _)| n == node)
                        || p.distance(q) > 19.
                        || q.distance(xz(s.center)) < p.distance(xz(s.center))
                    {
                        continue;
                    }
                    if self.safe(p, q) {
                        gates.push((node, p));
                    }
                }
            }
        }
        gates
    }
    fn safe(&self, a: Vec2, b: Vec2) -> bool {
        let count = (a.distance(b) / 1.35).ceil().max(1.) as i32;
        let mut prev = None;
        for i in 0..=count {
            let p = a.lerp(b, i as f32 / count as f32);
            for s in &self.sites {
                if p.distance_squared(xz(s.center)) < 95. * 95.
                    && s.lots
                        .iter()
                        .any(|l| l.distance(&self.kit.assets[l.model], p) < 1.9)
                {
                    return false;
                }
            }
            let (h, depth) = sample(self.w, p);
            if depth > 0.42 || prev.is_some_and(|old| f32::abs(old - h) > 0.84) {
                return false;
            }
            prev = Some(h);
        }
        true
    }
}
