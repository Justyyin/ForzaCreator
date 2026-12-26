//! Makes models with fewer triangles for the distance. Edges are merged one by one, the least visible first; borders,
//! seams of the texture and hard edges stay where they are as long as possible.

use crate::geometry::Geometry;
use glam::{DVec3, Vec3};
use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, HashSet},
};

/// Share of the triangles for each level of detail that looks right at its usual distance
pub const SHARES: [f32; 6] = [1.0, 0.5, 0.25, 0.12, 0.06, 0.03];

/// Sum of the squared distances to planes
#[derive(Clone, Copy, Default)]
struct Planes([f64; 10]);

impl Planes {
    fn new(n: DVec3, d: f64, weight: f64) -> Self {
        Self([n.x * n.x, n.x * n.y, n.x * n.z, n.x * d, n.y * n.y, n.y * n.z, n.y * d, n.z * n.z, n.z * d, d * d].map(|v| v * weight))
    }
    fn add(&mut self, other: &Self) {
        self.0.iter_mut().zip(other.0).for_each(|(a, b)| *a += b);
    }
    fn at(&self, p: DVec3) -> f64 {
        let q = &self.0;
        let square = q[0] * p.x * p.x + q[4] * p.y * p.y + q[7] * p.z * p.z + 2.0 * (q[1] * p.x * p.y + q[2] * p.x * p.z + q[5] * p.y * p.z);
        (square + 2.0 * (q[3] * p.x + q[6] * p.y + q[8] * p.z) + q[9]).max(0.0)
    }
}

/// The point `from` could move onto `to`. The cheapest comes first.
struct Step {
    cost: f64,
    from: u32,
    to: u32,
    /// State of both points when the cost was calculated
    age: (u32, u32),
}
impl PartialEq for Step {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Step {
    fn cmp(&self, other: &Self) -> Ordering {
        other.cost.total_cmp(&self.cost).then_with(|| (other.from, other.to).cmp(&(self.from, self.to)))
    }
}

struct Work<'a> {
    normals: &'a [Vec3],
    /// Point of every vertex; vertices at the same place share one
    point: Vec<u32>,
    place: Vec<DVec3>,
    planes: Vec<Planes>,
    age: Vec<u32>,
    /// Triangles around every point
    around: Vec<Vec<u32>>,
    triangles: Vec<[u32; 3]>,
    alive: Vec<bool>,
}

impl Work<'_> {
    fn corners(&self, t: u32) -> [u32; 3] {
        self.triangles[t as usize].map(|v| self.point[v as usize])
    }

    fn neighbours(&self, p: u32) -> HashMap<u32, u32> {
        let mut out = HashMap::new();
        for t in self.around[p as usize].iter().filter(|t| self.alive[**t as usize]) {
            self.corners(*t).into_iter().filter(|q| *q != p).for_each(|q| *out.entry(q).or_default() += 1);
        }
        out
    }

    /// For each vertex at `from` the one at `to` that takes its place, if the step keeps the surface whole.
    fn partners(&self, from: u32, to: u32) -> Option<HashMap<u32, u32>> {
        let neighbours = self.neighbours(from);
        let shared = *neighbours.get(&to)?;
        let border = neighbours.values().any(|n| *n == 1);
        if neighbours.values().any(|n| *n > 2) || border && shared != 1 {
            return None;
        }
        // Points both know must belong to the triangles that disappear, or the surface would fold together.
        let others = self.neighbours(to);
        if neighbours.keys().filter(|n| others.contains_key(n)).count() != shared as usize {
            return None;
        }
        let mut partner = HashMap::new();
        let mut used = HashSet::new();
        for t in self.around[from as usize].iter().filter(|t| self.alive[**t as usize]) {
            let vertices = self.triangles[*t as usize];
            let find = |p: u32| vertices.into_iter().find(|v| self.point[*v as usize] == p);
            let own = find(from)?;
            used.insert(own);
            if let Some(new) = find(to)
                && *partner.entry(own).or_insert(new) != new
            {
                return None;
            }
        }
        if used.iter().any(|v| !partner.contains_key(v)) {
            return None;
        }
        // No triangle may turn over.
        for t in self.around[from as usize].iter().filter(|t| self.alive[**t as usize]) {
            let corners = self.corners(*t);
            if corners.contains(&to) {
                continue;
            }
            let normal = |c: [u32; 3]| {
                let [a, b, c] = c.map(|p| self.place[p as usize]);
                (b - a).cross(c - a)
            };
            let (old, new) = (normal(corners), normal(corners.map(|p| if p == from { to } else { p })));
            if old.dot(new) <= 0.25 * old.length() * new.length() {
                return None;
            }
            // Many small turns could add up, so the shading of the original has a say too.
            let shading = |vertex: &dyn Fn(u32) -> u32| -> DVec3 {
                self.triangles[*t as usize].iter().filter_map(|v| self.normals.get(vertex(*v) as usize)).map(|n| n.as_dvec3()).sum()
            };
            let before = old.dot(shading(&|v| v));
            if before > 0.0 && new.dot(shading(&|v| partner.get(&v).copied().unwrap_or(v))) <= 0.0 {
                return None;
            }
        }
        Some(partner)
    }

    fn step(&self, from: u32, to: u32) -> Step {
        let mut planes = self.planes[from as usize];
        planes.add(&self.planes[to as usize]);
        let place = self.place[to as usize];
        // Short edges first where everything is flat
        let length = (self.place[from as usize] - place).length_squared();
        Step { cost: planes.at(place) + length * 1e-6, from, to, age: (self.age[from as usize], self.age[to as usize]) }
    }
}

/// A copy with about `share` of the triangles. Stops earlier when only visible edges are left.
pub fn simplify(g: &Geometry, share: f32) -> Geometry {
    let count = g.indices.len() / 3;
    let wanted = ((count as f32 * share).ceil() as usize).max(4);
    if count <= wanted {
        return g.clone();
    }
    let mut known = HashMap::new();
    let mut place = Vec::new();
    let point: Vec<u32> = g
        .positions
        .iter()
        .map(|p| {
            *known.entry(p.to_array().map(|v| (v + 0.0).to_bits())).or_insert_with(|| {
                place.push(p.as_dvec3());
                place.len() as u32 - 1
            })
        })
        .collect();
    let triangles = g.indices.as_chunks::<3>().0.to_vec();
    let mut w = Work {
        normals: &g.normals,
        point,
        planes: vec![Planes::default(); place.len()],
        age: vec![0; place.len()],
        around: vec![Vec::new(); place.len()],
        place,
        alive: vec![true; triangles.len()],
        triangles,
    };
    let mut left = 0;
    let mut edges: HashMap<(u32, u32), (u32, DVec3)> = HashMap::new();
    for t in 0..w.triangles.len() as u32 {
        let c = w.corners(t);
        if c[0] == c[1] || c[1] == c[2] || c[0] == c[2] {
            w.alive[t as usize] = false;
            continue;
        }
        left += 1;
        let [a, b, d] = c.map(|p| w.place[p as usize]);
        let area = (b - a).cross(d - a);
        let normal = area.normalize_or_zero();
        let planes = Planes::new(normal, -normal.dot(a), area.length());
        for i in 0..3 {
            w.planes[c[i] as usize].add(&planes);
            w.around[c[i] as usize].push(t);
            let (p, q) = (c[i], c[(i + 1) % 3]);
            edges.entry((p.min(q), p.max(q))).or_insert((0, normal)).0 += 1;
        }
    }
    // Borders get a wall that keeps them in place.
    for ((p, q), (_, normal)) in edges.iter().filter(|e| e.1.0 == 1) {
        let (a, b) = (w.place[*p as usize], w.place[*q as usize]);
        let wall = (b - a).cross(*normal).normalize_or_zero();
        let planes = Planes::new(wall, -wall.dot(a), (b - a).length_squared() * 10.0);
        w.planes[*p as usize].add(&planes);
        w.planes[*q as usize].add(&planes);
    }
    let mut heap: BinaryHeap<Step> = edges.keys().flat_map(|(p, q)| [(*p, *q), (*q, *p)]).map(|(p, q)| w.step(p, q)).collect();
    while left > wanted {
        let Some(step) = heap.pop() else { break };
        let (from, to) = (step.from, step.to);
        if step.age != (w.age[from as usize], w.age[to as usize]) {
            continue;
        }
        let Some(partners) = w.partners(from, to) else { continue };
        for t in std::mem::take(&mut w.around[from as usize]) {
            if !w.alive[t as usize] {
                continue;
            }
            if w.corners(t).contains(&to) {
                w.alive[t as usize] = false;
                left -= 1;
                continue;
            }
            for v in &mut w.triangles[t as usize] {
                if let Some(new) = partners.get(v) {
                    *v = *new;
                }
            }
            w.around[to as usize].push(t);
        }
        let planes = w.planes[from as usize];
        w.planes[to as usize].add(&planes);
        w.age[from as usize] += 1;
        w.age[to as usize] += 1;
        let alive = &w.alive;
        w.around[to as usize].retain(|t| alive[*t as usize]);
        // Steps around the new neighbours may have become possible.
        let near: Vec<u32> = w.neighbours(to).into_keys().collect();
        for n in &near {
            heap.push(w.step(to, *n));
            heap.push(w.step(*n, to));
        }
    }
    let kept = w.triangles.iter().zip(&w.alive).filter(|t| *t.1).flat_map(|t| *t.0);
    pick(g, kept)
}

/// Only the vertices these triangles need
fn pick(g: &Geometry, indices: impl Iterator<Item = u32>) -> Geometry {
    let mut new = HashMap::new();
    let mut order: Vec<usize> = Vec::new();
    let indices = indices
        .map(|v| {
            *new.entry(v).or_insert_with(|| {
                order.push(v as usize);
                order.len() as u32 - 1
            })
        })
        .collect();
    fn take<T: Copy>(list: &[T], order: &[usize]) -> Vec<T> {
        order.iter().filter_map(|i| list.get(*i).copied()).collect()
    }
    Geometry {
        bone: None,
        name: g.name.clone(),
        material: g.material.clone(),
        positions: take(&g.positions, &order),
        normals: take(&g.normals, &order),
        uvs: g.uvs.iter().map(|l| take(l, &order)).collect(),
        tangents: take(&g.tangents, &order),
        tangent_sets: g.tangent_sets.iter().map(|l| take(l, &order)).collect(),
        colors: g.colors.as_ref().map(|l| take(l, &order)),
        indices,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use glam::Vec2;

    /// A ball with a seam where the texture meets itself
    pub fn ball(rings: u32, slices: u32) -> Geometry {
        let mut g = Geometry { name: "ball".into(), uvs: vec![Vec::new()], ..Geometry::default() };
        for r in 0..=rings {
            for s in 0..=slices {
                let (u, v) = (s as f32 / slices as f32, r as f32 / rings as f32);
                let (a, b) = ((s % slices) as f32 / slices as f32 * std::f32::consts::TAU, v * std::f32::consts::PI);
                let ring = if r == 0 || r == rings { 0.0 } else { b.sin() };
                let n = Vec3::new(ring * a.cos(), b.cos(), ring * a.sin());
                g.positions.push(n);
                g.normals.push(n);
                g.uvs[0].push(Vec2::new(u, 1.0 - v));
            }
        }
        for r in 0..rings {
            for s in 0..slices {
                let a = r * (slices + 1) + s;
                let b = a + slices + 1;
                if r > 0 {
                    g.indices.extend([a, a + 1, b]);
                }
                if r + 1 < rings {
                    g.indices.extend([a + 1, b + 1, b]);
                }
            }
        }
        g
    }

    #[test]
    fn a_ball_stays_round_and_closed() {
        let ball = ball(32, 64);
        for share in &SHARES[1..] {
            let small = simplify(&ball, *share);
            let (old, new) = (ball.indices.len() / 3, small.indices.len() / 3);
            assert!(new as f32 <= old as f32 * share + 2.0, "{share}: {new} of {old}");
            assert_eq!((small.positions.len(), small.positions.len()), (small.normals.len(), small.uvs[0].len()));
            // Every edge has two sides, and all triangles look outwards.
            let mut edges: HashMap<[[u32; 3]; 2], i32> = HashMap::new();
            for t in small.indices.as_chunks::<3>().0 {
                let p = t.map(|i| small.positions[i as usize]);
                let middle = (p[0] + p[1] + p[2]) / 3.0;
                assert!((p[1] - p[0]).cross(p[2] - p[0]).dot(middle) > 0.0);
                assert!(middle.length() > if *share > 0.1 { 0.93 } else { 0.6 }, "{share}: {}", middle.length());
                let key = p.map(|p| p.to_array().map(|v| (v + 0.0).to_bits()));
                for i in 0..3 {
                    let (a, b) = (key[i], key[(i + 1) % 3]);
                    *edges.entry([a.min(b), a.max(b)]).or_default() += 1;
                }
            }
            assert!(edges.values().all(|n| *n == 2), "{share}");
        }
        assert_eq!(simplify(&ball, 1.0).indices, ball.indices);
    }

    #[test]
    fn a_flat_sheet_keeps_its_outline() {
        let mut g = Geometry::default();
        for y in 0..=20 {
            for x in 0..=20 {
                g.positions.push(Vec3::new(x as f32, y as f32, 0.0));
                g.normals.push(Vec3::Z);
            }
        }
        for y in 0..20u32 {
            for x in 0..20u32 {
                let a = y * 21 + x;
                g.indices.extend([a, a + 1, a + 22, a, a + 22, a + 21]);
            }
        }
        let small = simplify(&g, 0.05);
        assert!(small.indices.len() / 3 <= 40);
        let area: f32 = small.indices.as_chunks::<3>().0.iter().map(|t| { let p = t.map(|i| small.positions[i as usize]); (p[1] - p[0]).cross(p[2] - p[0]).z / 2.0 }).sum();
        assert!((area - 400.0).abs() < 0.01, "{area}");
        // Broken input is no problem either.
        g.indices.extend([0, 0, 1, 5, 5, 5]);
        g.positions[3] = Vec3::NAN;
        let _ = simplify(&g, 0.3);
    }
}
