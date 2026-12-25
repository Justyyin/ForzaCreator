//! Ambient occlusion of a rim: one grey picture, front on the left and back on the right, as the stock rims have it.

use super::build::RimMesh;
use glam::{Vec2, Vec3};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const SIZE: usize = 512;
/// Grey of an open surface in the stock pictures
const OPEN: f32 = 154.0;
/// Things further away cast no shadow, in metres of the normalized wheel.
const REACH: f32 = 0.05;

struct Texel {
    position: Vec3,
    normal: Vec3,
}

/// The point of the surface that each texel shows. Rows count from the top, as the game reads them.
fn texels(meshes: &[RimMesh]) -> Vec<Option<Texel>> {
    let mut out: Vec<Option<Texel>> = std::iter::repeat_with(|| None).take(SIZE * SIZE).collect();
    for mesh in meshes {
        for t in mesh.indices.as_chunks::<3>().0 {
            let t = t.map(|i| i as usize);
            let at = t.map(|i| Vec2::new(mesh.atlas[i].x, 1.0 - mesh.atlas[i].y) * SIZE as f32);
            let area = (at[1] - at[0]).perp_dot(at[2] - at[0]);
            if area.abs() < 1e-9 {
                continue;
            }
            let last = SIZE as f32 - 1.0;
            let low = at[0].min(at[1]).min(at[2]).floor().clamp(Vec2::ZERO, Vec2::splat(last));
            let high = at[0].max(at[1]).max(at[2]).ceil().clamp(Vec2::ZERO, Vec2::splat(last));
            for y in low.y as usize..=high.y as usize {
                for x in low.x as usize..=high.x as usize {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = (at[1] - p).perp_dot(at[2] - p) / area;
                    let w1 = (at[2] - p).perp_dot(at[0] - p) / area;
                    let w = [w0, w1, 1.0 - w0 - w1];
                    if w.iter().any(|w| *w < -0.02) {
                        continue;
                    }
                    let mix = |list: &[Vec3]| (0..3).map(|k| list[t[k]] * w[k]).sum::<Vec3>();
                    let normal = mix(&mesh.normals).normalize_or(Vec3::X);
                    out[y * SIZE + x] = Some(Texel { position: mix(&mesh.positions), normal });
                }
            }
        }
    }
    out
}

/// Without shadows, for rims that skip the calculation.
pub fn flat(meshes: &[RimMesh]) -> Vec<u8> {
    let texels = texels(meshes);
    let covered: Vec<bool> = texels.iter().map(Option::is_some).collect();
    let picture = covered.iter().map(|c| if *c { OPEN as u8 } else { 0 }).collect();
    extend(picture, covered)
}

/// `None` when `cancel` was set.
pub fn bake(meshes: &[RimMesh], samples: usize, progress: &(dyn Fn(f32) + Sync), cancel: &AtomicBool) -> Option<Vec<u8>> {
    let triangles = meshes.iter().flat_map(|m| m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| m.positions[i as usize])));
    let tree = Tree::new(triangles.collect());
    let texels = texels(meshes);
    let directions: Vec<Vec3> = (0..samples)
        .map(|i| {
            let u = (i as f32 + 0.5) / samples as f32;
            let angle = (i as u32).reverse_bits() as f32 * 2.328_306_4e-10 * std::f32::consts::TAU;
            Vec3::new(u.sqrt() * angle.cos(), u.sqrt() * angle.sin(), (1.0 - u).max(0.0).sqrt())
        })
        .collect();
    let next = AtomicUsize::new(0);
    let rows = std::sync::Mutex::new(vec![Vec::new(); SIZE]);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(1).max(1));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let y = next.fetch_add(1, Ordering::Relaxed);
                    if y >= SIZE || cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let shade = |x: usize| {
                        let i = y * SIZE + x;
                        let open = texels[i].as_ref().map_or(0.0, |t| visible(&tree, t, &directions, i as u32));
                        (open * OPEN).round() as u8
                    };
                    let row: Vec<u8> = (0..SIZE).map(shade).collect();
                    rows.lock().expect("no panics while locked")[y] = row;
                    if y.is_multiple_of(16) {
                        progress(y as f32 / SIZE as f32);
                    }
                }
            });
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let picture = rows.into_inner().expect("no panics while locked").concat();
    let covered: Vec<bool> = texels.iter().map(Option::is_some).collect();
    // The average with the neighbours removes the noise.
    let smooth = |i: usize| {
        if !covered[i] {
            return 0;
        }
        let (mut sum, mut count) = (0u32, 0u32);
        for j in around(i).filter(|j| covered[*j]) {
            let w = if j == i { 4 } else { 1 };
            sum += u32::from(picture[j]) * w;
            count += w;
        }
        (sum / count) as u8
    };
    Some(extend((0..SIZE * SIZE).map(smooth).collect(), covered))
}

fn around(i: usize) -> impl Iterator<Item = usize> {
    let (x, y) = ((i % SIZE) as i32, (i / SIZE) as i32);
    let cells = (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| (x + dx, y + dy)));
    let inside = |p: &(i32, i32)| (0..SIZE as i32).contains(&p.0) && (0..SIZE as i32).contains(&p.1);
    cells.filter(inside).map(|(x, y)| y as usize * SIZE + x as usize)
}

/// Grows the drawn areas a little, so filtering does not pull in the black around them.
fn extend(mut picture: Vec<u8>, mut covered: Vec<bool>) -> Vec<u8> {
    for _ in 0..3 {
        let (old, known) = (picture.clone(), covered.clone());
        for i in (0..SIZE * SIZE).filter(|i| !known[*i]) {
            let (sum, count) = around(i).filter(|j| known[*j]).fold((0u32, 0u32), |(s, n), j| (s + u32::from(old[j]), n + 1));
            if let Some(mean) = sum.checked_div(count) {
                (picture[i], covered[i]) = (mean as u8, true);
            }
        }
    }
    picture
}

fn visible(tree: &Tree, texel: &Texel, directions: &[Vec3], seed: u32) -> f32 {
    let n = texel.normal;
    let t = n.cross(if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }).normalize();
    let b = n.cross(t);
    // Every texel turns the pattern of directions differently.
    let mut h = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    h = ((h >> ((h >> 28) + 4)) ^ h).wrapping_mul(277_803_737);
    h ^= h >> 22;
    let (sin, cos) = ((h & 0xFF_FFFF) as f32 / 16_777_216.0 * std::f32::consts::TAU).sin_cos();
    let origin = texel.position + n * 0.0004;
    let open = directions.iter().filter(|d| {
        let (x, y) = (d.x * cos - d.y * sin, d.x * sin + d.y * cos);
        !tree.hit(origin, t * x + b * y + n * d.z)
    });
    open.count() as f32 / directions.len().max(1) as f32
}

struct Node {
    min: Vec3,
    max: Vec3,
    /// Children, or a range of triangles
    children: Option<(usize, usize)>,
    range: std::ops::Range<usize>,
}

/// Triangles sorted into boxes for fast ray tests
struct Tree {
    triangles: Vec<[Vec3; 3]>,
    nodes: Vec<Node>,
}

impl Tree {
    fn new(triangles: Vec<[Vec3; 3]>) -> Self {
        let mut tree = Self { nodes: Vec::new(), triangles };
        if !tree.triangles.is_empty() {
            tree.divide(0..tree.triangles.len());
        }
        tree
    }

    fn divide(&mut self, range: std::ops::Range<usize>) -> usize {
        let middle = |t: &[Vec3; 3]| (t[0] + t[1] + t[2]) / 3.0;
        let grow = |(lo, hi): (Vec3, Vec3), p: Vec3| (lo.min(p), hi.max(p));
        let start = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        let own = &mut self.triangles[range.clone()];
        let (min, max) = own.iter().flatten().copied().fold(start, grow);
        let (low, high) = own.iter().map(middle).fold(start, grow);
        let size = high - low;
        let index = self.nodes.len();
        self.nodes.push(Node { min, max, children: None, range: range.clone() });
        if own.len() <= 4 || size.element_sum() < 1e-12 {
            return index;
        }
        let axis = size.max_position();
        let border = low[axis] + size[axis] * 0.5;
        own.sort_unstable_by_key(|t| middle(t)[axis] >= border);
        let mut cut = own.partition_point(|t| middle(t)[axis] < border);
        if cut == 0 || cut == own.len() {
            cut = own.len() / 2;
        }
        let left = self.divide(range.start..range.start + cut);
        let right = self.divide(range.start + cut..range.end);
        self.nodes[index].children = Some((left, right));
        index
    }

    fn hit(&self, origin: Vec3, direction: Vec3) -> bool {
        let safe = |v: f32| if v.abs() < 1e-12 { 1e-12 } else { v };
        let inverse = Vec3::new(safe(direction.x), safe(direction.y), safe(direction.z)).recip();
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            let Some(node) = self.nodes.get(i) else { continue };
            let (a, b) = ((node.min - origin) * inverse, (node.max - origin) * inverse);
            let (near, far) = (a.min(b).max_element(), a.max(b).min_element());
            if far < near.max(0.0) || near > REACH {
                continue;
            }
            match node.children {
                Some((left, right)) => stack.extend([left, right]),
                None if self.triangles[node.range.clone()].iter().any(|t| crosses(t, origin, direction)) => return true,
                None => {}
            }
        }
        false
    }
}

fn crosses([a, b, c]: &[Vec3; 3], origin: Vec3, direction: Vec3) -> bool {
    let (e1, e2) = (*b - *a, *c - *a);
    let p = direction.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return false;
    }
    let s = origin - *a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = direction.dot(q) / det;
    let t = e2.dot(q) / det;
    (0.0..=1.0).contains(&u) && v >= 0.0 && u + v <= 1.0 && t > 1e-6 && t < REACH
}
