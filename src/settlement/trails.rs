//! Seed-local inter-site paths. Planning never reads a streamed or modified tile.
use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

const STEP: f32 = 17.; // includes the natural shallow strips every 102 metres
const DETOUR: f32 = 360.;
const FORD: f32 = 0.42;
const MAX_DECK: f32 = 64.;
const FREEBOARD: f32 = 1.12;
const PILE_REACH: f32 = 4.4;
type Key = (i32, u64, u64);
#[derive(Clone)]
pub(super) struct Link {
    pub road: Road,
    pub deck: bool,
}
type PathCell = Arc<OnceLock<Vec<Link>>>;
#[derive(Default)]
pub(super) struct Network {
    links: Mutex<BTreeMap<Key, PathCell>>,
    blocks: Mutex<BTreeMap<(i32, i32, i32), PathCell>>,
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
        self.links(w, p, half).into_iter().map(|l| l.road).collect()
    }
    /// Bank-to-bank spans with deck elevations. Also included in the trail graph.
    pub fn bridges<B: Biome>(&self, w: &World<B>, p: Vec2, half: f32) -> Vec<Road> {
        self.links(w, p, half)
            .into_iter()
            .filter(|l| l.deck)
            .map(|l| l.road)
            .collect()
    }
    pub(super) fn links<B: Biome>(&self, w: &World<B>, p: Vec2, half: f32) -> Vec<Link> {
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
                    if near(&r.road, p, half)
                        && !out
                            .iter()
                            .any(|q: &Link| q.road.0 == r.road.0 && q.road.1 == r.road.1)
                    {
                        out.push(r.clone());
                    }
                }
            }
        }
        out
    }
    fn block<B: Biome>(&self, w: &World<B>, center: Vec2, half: f32) -> Vec<Link> {
        let max = self.spacing * 3.65;
        let mut out = vec![];
        // Include neighbouring approaches even when a shared crossing is
        // centred on the other side of a block boundary. Stable site order
        // decides which alignment is kept; never consult resident tiles.
        let padded = half + 72.;
        let mut spans: Vec<Road> = vec![];
        // A Gabriel edge has an empty diameter disk. All possible blockers
        // are at most one edge length from any point of the chord.
        let mut plans = self.nearby(w, center, padded + DETOUR + max + 32.);
        plans.sort_by_key(|s| s.id);
        for (i, a) in plans.iter().enumerate() {
            let u = xz(a.center);
            for b in &plans[i + 1..] {
                let v = xz(b.center);
                let d = u.distance(v);
                let mid = (u + v) * 0.5;
                let t = ((center - u).dot(v - u) / (d * d)).clamp(0., 1.);
                if d > max || center.distance(u.lerp(v, t)) > padded * 1.415 + DETOUR + 13. {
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
                let mut local: Vec<_> = path
                    .iter()
                    .filter(|r| near(&r.road, center, padded))
                    .cloned()
                    .collect();
                for i in 0..local.len() {
                    if !local[i].deck {
                        continue;
                    }
                    let r = &local[i].road;
                    let shared = spans.iter().find_map(|s| {
                        [(s.0, s.1), (s.1, s.0)].into_iter().find(|&(a, b)| {
                            a.distance(r.0) < 9.
                                && b.distance(r.1) < 9.
                                && (b - a).normalize().dot((r.1 - r.0).normalize()) > 0.8
                        })
                    });
                    if let Some((a, b)) = shared {
                        if i > 0 {
                            local[i - 1].road.1 = a;
                        }
                        if i + 1 < local.len() {
                            local[i + 1].road.0 = b;
                        }
                        local[i].road.1 = local[i].road.0;
                    } else {
                        spans.push(r.clone());
                    }
                }
                out.extend(
                    local
                        .into_iter()
                        .filter(|l| l.road.0 != l.road.1 && near(&l.road, center, half)),
                );
            }
        }
        out
    }
    fn route<B: Biome>(&self, w: &World<B>, a: &Plan, b: &Plan) -> Vec<Link> {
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
        let mut deep = self.bay().is_some();
        let mut spans = HashMap::new();
        // Only sample every metre on the winning corridor. Reject and retry
        // shortcuts over ravines or water missed by the coarse lattice.
        // Fall back to the original ford search if no deep proposal fits.
        let proposals = if deep { 10 } else { 0 };
        for attempt in 0..proposals + 12 {
            deep &= attempt < proposals;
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
                let (y, start_depth) = *samples.entry(k).or_insert_with(|| sample(w, p));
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
                    let mut j = (k.0 + dx, k.1 + dz);
                    let mut q = point(j);
                    let (mut h, mut depth) = *samples.entry(j).or_insert_with(|| sample(w, q));
                    // A bridge is a single straight graph edge. Never let the
                    // search turn midstream or use the bed as a walking node.
                    let mut extra = 0.;
                    if depth > FORD {
                        if !deep || start_depth > -0.5 {
                            continue;
                        }
                        let water = h + depth;
                        let mut deepest = depth;
                        for step in 2..=5 {
                            j = (k.0 + dx * step, k.1 + dz * step);
                            q = point(j);
                            (h, depth) = *samples.entry(j).or_insert_with(|| sample(w, q));
                            deepest = deepest.max(depth);
                            if depth <= -0.5 || deepest > PILE_REACH - FREEBOARD {
                                break;
                            }
                        }
                        if depth > -0.5
                            || deepest > PILE_REACH - FREEBOARD
                            || p.distance(q) > MAX_DECK + 2. * STEP
                        {
                            continue;
                        }
                        // Prefer shorter spans and banks of similar elevation.
                        extra = 24.
                            + 0.84 * p.distance(q)
                            + 4. * deepest
                            + 3. * (y - h).abs()
                            + (y + h - 2. * water).abs();
                    }
                    let t = ((q - u).dot(v - u) / (v - u).length_squared()).clamp(0., 1.);
                    if q.distance(u.lerp(v, t)) > DETOUR || rejected.contains(&(k, j)) {
                        continue;
                    }
                    let len = p.distance(q);
                    let slope = (h - y).abs() / len;
                    if slope > 0.44 {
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
                            + bend
                            + extra)
                            * 100.) as i32;
                    if next >= *cost.get(&j).unwrap_or(&i32::MAX) {
                        continue;
                    }
                    parent.insert(j, k);
                    cost.insert(j, next);
                    queue.push(Reverse((next + (q.distance(v) * 115.) as i32, next, j)));
                }
            }
            let Some(mut k) = found else {
                if deep {
                    deep = false;
                    continue;
                }
                break;
            };
            let mut path = vec![ends.iter().find(|e| e.0 == k).unwrap().1, point(k)];
            let mut crossings = Vec::new();
            let mut ok = true;
            while let Some(&j) = parent.get(&k) {
                let long = (j.0 - k.0).abs().max((j.1 - k.1).abs()) > 1;
                let pass = if long {
                    let span = spans
                        .entry((j, k))
                        .or_insert_with(|| field.bridge(point(j), point(k)));
                    if let Some(deck) = span {
                        crossings.push((path.len(), deck.clone()));
                    }
                    span.is_some()
                } else {
                    *checked
                        .entry((j, k))
                        .or_insert_with(|| field.safe(point(j), point(k)))
                };
                if !pass {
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
            // Smooth dry runs separately so neither shore can drift off its
            // tested position or turn a straight bridge into a curved one.
            let mut links = vec![];
            let mut first = 0;
            for (index, mut crossing) in crossings.into_iter().rev() {
                let end = path.len() - index;
                // Cut the grid corner before the bend when a dry shortcut
                // exists. Don't move a shared anchor of consecutive bridges.
                if end > first + 1 {
                    while !crossing[1].deck
                        && field.passable(path[end - 2], xz(crossing[0].road.1), 0.)
                    {
                        path[end - 1] = xz(crossing.remove(0).road.1);
                    }
                }
                if end + 1 < path.len() && path[end].distance(path[end + 1]) < STEP * 1.5 {
                    while !crossing[crossing.len() - 2].deck
                        && field.passable(xz(crossing.last().unwrap().road.0), path[end + 1], 0.)
                    {
                        path[end] = xz(crossing.pop().unwrap().road.0);
                    }
                }
                links.extend(self.finish(&field, &mut path[first..end]));
                links.extend(crossing);
                first = end;
            }
            links.extend(self.finish(&field, &mut path[first..]));
            return links;
        }
        vec![]
    }
    fn finish<B: Biome>(&self, field: &Field<B>, path: &mut [Vec2]) -> Vec<Link> {
        if path.len() < 2 {
            return vec![];
        }
        let w = field.w;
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
        self.crossings(w, &line)
    }
    pub(super) fn bay(&self) -> Option<usize> {
        self.assets
            .iter()
            .position(|a| a.role == "bridge" && a.limit > 0)
    }

    // Follow the finished, rounded path, not the coarse A* lattice. Preserve
    // all dry vertices except those inside a crossing or its short approaches.
    fn crossings<B: Biome>(&self, w: &World<B>, line: &[Vec2]) -> Vec<Link> {
        let mut points = Vec::new();
        struct Crossing {
            start: f32,
            a: Vec2,
            finish: f32,
            b: Vec2,
            water: f32,
            depth: f32,
        }
        let mut shores: Vec<Crossing> = vec![];
        let mut distance = 0.;
        let bay = self.bay();
        let mut current = sample(w, line[0]);
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (h, d) = current;
            points.push((distance, at(a, h)));
            let len = a.distance(b);
            // Dry highlands are by far the most common case.
            current = sample(w, b);
            if bay.is_some() && d.max(current.1) > -len * 0.55 {
                let steps = (len / 0.75).ceil().max(1.) as usize;
                for i in 0..steps {
                    let t = i as f32 / steps as f32;
                    let p = a.lerp(b, t);
                    let (y, depth) = if i == 0 { (h, d) } else { sample(w, p) };
                    if depth < -0.07 {
                        continue;
                    }
                    let s = distance + len * t;
                    match shores.last_mut() {
                        Some(last) if s - last.finish < 8. => {
                            last.finish = s;
                            last.b = p;
                            last.water = last.water.max(y + depth);
                            last.depth = last.depth.max(depth);
                        }
                        _ => shores.push(Crossing {
                            start: s,
                            a: p,
                            finish: s,
                            b: p,
                            water: y + depth,
                            depth,
                        }),
                    }
                }
            }
            distance += len;
        }
        let end = *line.last().unwrap();
        points.push((distance, at(end, current.0)));
        let mut links = vec![];
        let road = |a: Vec3, b: Vec3| Link {
            road: Road(a, b, 1.25 + 0.14 * (a.x * 0.046 + a.z * 0.034).sin()),
            deck: false,
        };
        let mut prev = points[0].1;
        let mut next = 1;
        for Crossing {
            start,
            a,
            finish,
            b,
            water,
            depth,
        } in shores
        {
            // Leave tangent touches alone. A straight chord must have a
            // bed within pile reach and land on opposite banks.
            if depth < 0.08 || a.distance(b) < 1.5 || finish - start > 100. {
                continue;
            }
            let axis = (b - a).normalize();
            let mid = (a + b) * 0.5;
            let unit = self.assets[bay.unwrap()].max.z * 2.;
            let n = ((a.distance(b) + 4.) / unit).ceil();
            let half = unit * n * 0.5;
            let left = mid - axis * half;
            let right = mid + axis * half;
            let height = water + FREEBOARD;
            if start < half - a.distance(b) * 0.5
                || distance - finish < half - a.distance(b) * 0.5
                || [left, right].iter().any(|&p| sample(w, p).1 > 0.)
                || (0..=(half * 2.).ceil() as i32).any(|i| {
                    let p = left + axis * i as f32;
                    let (h, d) = sample(w, p);
                    h < height - PILE_REACH || h > height + 1.45 || h + d > height - 0.55
                })
            {
                continue;
            }
            let pad = half - a.distance(b) * 0.5 + 2.;
            while next < points.len() - 1 && points[next].0 < start - pad {
                links.push(road(prev, points[next].1));
                prev = points[next].1;
                next += 1;
            }
            let from = at(left, height);
            let to = at(right, height);
            links.push(road(prev, from));
            links.push(Link {
                road: Road(from, to, 1.6),
                deck: true,
            });
            prev = to;
            while next < points.len() - 1 && points[next].0 < finish + pad {
                next += 1;
            }
        }
        for &(_, p) in &points[next..] {
            links.push(road(prev, p));
            prev = p;
        }
        links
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
    fn occupied(&self, p: Vec2, margin: f32) -> bool {
        self.sites.iter().any(|s| {
            p.distance_squared(xz(s.center)) < 95. * 95.
                && s.lots
                    .iter()
                    .any(|l| l.distance(&self.kit.assets[l.model], p) < margin)
        })
    }

    // The grid picks a corridor, not the exact bridge axis. Compare nearby
    // parallel sections, including the cost of bending both trails on land.
    fn bridge(&self, a: Vec2, b: Vec2) -> Option<Vec<Link>> {
        let axis = (b - a).normalize();
        let mut best = None;
        let mut cost = f32::INFINITY;
        for offset in [0., 3., -3., 6., -6., 9., -9., 12., -12., 15., -15.] {
            let shift = axis.perp() * offset;
            let Some(deck) = self.span(a + shift, b + shift) else {
                continue;
            };
            let mut score = 3. * deck.0.distance(deck.1);
            // Avoid landing on a spit or in the mouth of a tributary.
            for bank in [xz(deck.0), xz(deck.1)] {
                for side in [-6., -3., 3., 6.] {
                    let (_, d) = sample(self.w, bank + axis.perp() * side);
                    score += 12. * (d + 0.35).clamp(0., 1.);
                }
            }
            let Some(mut links) = self.approach(a, deck.0, axis, offset) else {
                continue;
            };
            let Some(exit) = self.approach(b, deck.1, -axis, offset) else {
                continue;
            };
            score += links
                .iter()
                .chain(&exit)
                .map(|l| l.road.0.distance(l.road.1))
                .sum::<f32>();
            if score < cost {
                cost = score;
                links.push(Link {
                    road: deck,
                    deck: true,
                });
                for mut l in exit.into_iter().rev() {
                    std::mem::swap(&mut l.road.0, &mut l.road.1);
                    links.push(l);
                }
                best = Some(links);
            }
        }
        best
    }

    // A quadratic approach finishes tangent to the deck, on dry ground.
    fn approach(&self, a: Vec2, bank: Vec3, axis: Vec2, offset: f32) -> Option<Vec<Link>> {
        let reach = (xz(bank) - a).dot(axis);
        let ctrl = xz(bank) - axis * (reach * 0.7).min(7.);
        let steps = if offset == 0. { 1 } else { 4 };
        let mut links = Vec::with_capacity(steps);
        let mut prev = at(a, sample(self.w, a).0);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let p = a.lerp(ctrl, t).lerp(ctrl.lerp(xz(bank), t), t);
            let next = if i == steps {
                bank
            } else {
                at(p, sample(self.w, p).0)
            };
            if !self.passable(xz(prev), xz(next), 0.) {
                return None;
            }
            links.push(Link {
                road: Road(prev, next, 1.25),
                deck: false,
            });
            prev = next;
        }
        Some(links)
    }

    fn span(&self, a: Vec2, b: Vec2) -> Option<Road> {
        let length = a.distance(b);
        let dir = (b - a) / length;
        let mut first = length;
        let mut last = 0.;
        let mut water = f32::MIN;
        let mut deep = false;
        let n = (length / 0.75).ceil() as usize;
        for i in 0..=n {
            let s = length * i as f32 / n as f32;
            let p = a + dir * s;
            if self.occupied(p, 2.4) {
                return None;
            }
            let (h, d) = sample(self.w, p);
            if d <= 0. {
                continue;
            }
            // A lake, a winding reach with an island or a waterfall is not
            // a single river span. Only a flowing channel qualifies.
            if d > FORD {
                if self.w.water_dist(p.x, p.y).x > 0. && self.w.channel(p.x, p.y).y > 0. {
                    return None;
                }
                deep = true;
            }
            if first <= last && s - last > 2. {
                return None;
            }
            first = first.min(s);
            last = s;
            water = water.max(h + d);
        }
        let unit = self.kit.assets[self.kit.bay()?].max.z * 2.;
        let span = ((last - first + 5.) / unit).ceil() * unit;
        let start = (first + last - span) * 0.5;
        let end = start + span;
        if !deep || span > MAX_DECK || start < 0.5 || end > length - 0.5 {
            return None;
        }
        let left = a + dir * start;
        let right = a + dir * end;
        let y = water + FREEBOARD;
        // Check the whole width, including the actual pile axes, as an
        // oblique crossing can have one dry corner and one submerged corner.
        for i in 0..=span as usize {
            let p = left + dir * i as f32;
            for lateral in [-1.25, 0., 1.25] {
                let (h, d) = sample(self.w, p + dir.perp() * lateral);
                if h < y - PILE_REACH || h + d > y - 0.55 || h > y + 0.65 {
                    return None;
                }
                if i == 0 || i == span as usize {
                    if d > -0.18 || (h - y).abs() > 1.05 {
                        return None;
                    }
                } else if i > 2 && i + 2 < span as usize && h > y - 0.35 {
                    return None;
                }
            }
        }
        Some(Road(at(left, y), at(right, y), 1.6))
    }

    fn safe(&self, a: Vec2, b: Vec2) -> bool {
        self.passable(a, b, FORD)
    }

    fn passable(&self, a: Vec2, b: Vec2, max_depth: f32) -> bool {
        let count = (a.distance(b) / 1.35).ceil().max(1.) as i32;
        let mut prev = None;
        for i in 0..=count {
            let p = a.lerp(b, i as f32 / count as f32);
            if self.occupied(p, 1.9) {
                return false;
            }
            let (h, depth) = sample(self.w, p);
            if depth > max_depth || prev.is_some_and(|old| f32::abs(old - h) > 0.84) {
                return false;
            }
            prev = Some(h);
        }
        true
    }
}
