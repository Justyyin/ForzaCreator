//! Textures from the shape of a model: a normal map with the details of a finer model, and the shadows in corners.

use crate::{Result, err, geometry::Geometry, texture::Image};
use glam::{Vec2, Vec3, Vec4};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub struct Settings {
    pub size: usize,
    /// Texture channel of the model the pictures are made for
    pub channel: usize,
    /// How far the finer model may lie away, in metres
    pub distance: f32,
    /// Things further away cast no shadow, in metres.
    pub reach: f32,
    pub samples: usize,
    /// Green points down in the texture, as DirectX has it.
    pub green_down: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { size: 1024, channel: 0, distance: 0.02, reach: 0.3, samples: 64, green_down: true }
    }
}

pub struct Baked {
    pub normals: Option<Image>,
    pub shadows: Image,
    /// Share of the texture the model uses, and share of that where the finer model was found
    pub used: f32,
    pub found: f32,
}

struct Triangle {
    points: [Vec3; 3],
    normals: [Vec3; 3],
}

struct Node {
    low: Vec3,
    high: Vec3,
    /// First triangle and count, or for a branch the second child and 0
    start: usize,
    count: usize,
}

/// Triangles sorted into boxes, to find the ones along a ray quickly
struct Tree {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}

struct Hit {
    distance: f32,
    normal: Vec3,
}

impl Tree {
    fn new<'a>(models: impl IntoIterator<Item = &'a Geometry>) -> Self {
        let mut triangles = Vec::new();
        for g in models {
            for t in g.indices.as_chunks::<3>().0 {
                let t = t.map(|i| i as usize);
                let Some(points) = t.map(|i| g.positions.get(i).copied()).into_iter().collect::<Option<Vec<_>>>() else { continue };
                let flat = (points[1] - points[0]).cross(points[2] - points[0]).normalize_or_zero();
                if flat == Vec3::ZERO || !flat.is_finite() {
                    continue;
                }
                triangles.push(Triangle { points: [points[0], points[1], points[2]], normals: t.map(|i| g.normals.get(i).copied().unwrap_or(flat)) });
            }
        }
        let mut tree = Self { triangles, nodes: Vec::new() };
        if !tree.triangles.is_empty() {
            tree.split(0, tree.triangles.len());
        }
        tree
    }

    fn split(&mut self, start: usize, end: usize) {
        let part = &mut self.triangles[start..end];
        let points = part.iter().flat_map(|t| t.points);
        let (low, high) = points.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), p| (l.min(p), h.max(p)));
        let at = self.nodes.len();
        self.nodes.push(Node { low, high, start, count: end - start });
        if end - start <= 4 {
            return;
        }
        let axis = (high - low).max_position();
        let middle = part.len() / 2;
        part.select_nth_unstable_by(middle, |a, b| {
            let center = |t: &Triangle| t.points.iter().map(|p| p[axis]).sum::<f32>();
            center(a).total_cmp(&center(b))
        });
        self.split(start, start + middle);
        self.nodes[at].start = self.nodes.len();
        self.nodes[at].count = 0;
        self.split(start + middle, end);
    }

    /// The first hit along the ray, or any one if only that matters
    fn hit(&self, from: Vec3, along: Vec3, reach: f32, any: bool) -> Option<Hit> {
        let inverse = along.recip();
        let (mut best, mut hit) = (reach, None);
        let mut stack = [0usize; 64];
        let mut depth = usize::from(!self.nodes.is_empty());
        while depth > 0 {
            depth -= 1;
            let at = stack[depth];
            let node = &self.nodes[at];
            let (a, b) = ((node.low - from) * inverse, (node.high - from) * inverse);
            if a.min(b).max_element().max(0.0) > a.max(b).min_element().min(best) {
                continue;
            }
            if node.count == 0 {
                if depth + 2 <= stack.len() {
                    (stack[depth], stack[depth + 1]) = (node.start, at + 1);
                    depth += 2;
                }
                continue;
            }
            for t in &self.triangles[node.start..node.start + node.count] {
                let (e1, e2) = (t.points[1] - t.points[0], t.points[2] - t.points[0]);
                let p = along.cross(e2);
                let det = e1.dot(p);
                if det.abs() < 1e-14 {
                    continue;
                }
                let s = from - t.points[0];
                let u = s.dot(p) / det;
                let q = s.cross(e1);
                let v = along.dot(q) / det;
                let d = e2.dot(q) / det;
                if u < -1e-5 || v < -1e-5 || u + v > 1.0 + 1e-5 || d <= 0.0 || d >= best {
                    continue;
                }
                best = d;
                hit = Some(Hit { distance: d, normal: t.normals[0] * (1.0 - u - v) + t.normals[1] * u + t.normals[2] * v });
                if any {
                    return hit;
                }
            }
        }
        hit
    }
}

#[derive(Clone, Copy)]
struct Texel {
    position: Vec3,
    normal: Vec3,
    tangent: Vec4,
}

/// The point of the surface every pixel shows. Rows count from the top.
fn texels(models: &[Geometry], channel: usize, size: usize) -> Vec<Option<Texel>> {
    let mut out = vec![None; size * size];
    for g in models {
        let Some(uvs) = g.uvs.get(channel).filter(|u| u.len() == g.positions.len()) else { continue };
        let tangents = crate::geometry::tangents(&g.positions, &g.normals, uvs, &g.indices);
        for t in g.indices.as_chunks::<3>().0 {
            let t = t.map(|i| i as usize);
            let first = uvs[t[0]].floor();
            // Textures repeat, so a part may lie in another square.
            let at = t.map(|i| Vec2::new(uvs[i].x - first.x, 1.0 - (uvs[i].y - first.y)) * size as f32);
            let area = (at[1] - at[0]).perp_dot(at[2] - at[0]);
            if area.abs() < 1e-9 || !area.is_finite() {
                continue;
            }
            let last = size as f32 - 1.0;
            let low = at[0].min(at[1]).min(at[2]).floor().clamp(Vec2::ZERO, Vec2::splat(last));
            let high = at[0].max(at[1]).max(at[2]).ceil().clamp(Vec2::ZERO, Vec2::splat(last));
            for y in low.y as usize..=high.y as usize {
                for x in low.x as usize..=high.x as usize {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = (at[1] - p).perp_dot(at[2] - p) / area;
                    let w1 = (at[2] - p).perp_dot(at[0] - p) / area;
                    let w = [w0, w1, 1.0 - w0 - w1];
                    if w.iter().any(|w| *w < -1e-4) {
                        continue;
                    }
                    let mix = |list: &[Vec3]| (0..3).map(|k| list[t[k]] * w[k]).sum::<Vec3>();
                    let tangent = (0..3).map(|k| tangents[t[k]].truncate() * w[k]).sum::<Vec3>().extend(tangents[t[0]].w);
                    out[y * size + x] = Some(Texel { position: mix(&g.positions), normal: mix(&g.normals).normalize_or(Vec3::Y), tangent });
                }
            }
        }
    }
    out
}

/// Pictures for `models`. With `fine`, their details come from there. `None` when `cancel` was set.
pub fn bake(models: &[Geometry], fine: Option<&[Geometry]>, s: &Settings, progress: &(dyn Fn(f32) + Sync), cancel: &AtomicBool) -> Result<Option<Baked>> {
    if !(16..=8192).contains(&s.size) {
        return err("The texture needs between 16 and 8192 pixels on each side");
    }
    let size = s.size;
    let texels = texels(models, s.channel, size);
    let used = texels.iter().flatten().count();
    if used == 0 {
        return err("The model has no usable texture coordinates in this channel");
    }
    let tree = Tree::new(fine.unwrap_or(models));
    if tree.nodes.is_empty() {
        return err("The finer model has no triangles");
    }
    let directions: Vec<Vec3> = (0..s.samples.max(1))
        .map(|i| {
            let u = (i as f32 + 0.5) / s.samples.max(1) as f32;
            let angle = (i as u32).reverse_bits() as f32 * 2.328_306_4e-10 * std::f32::consts::TAU;
            Vec3::new(u.sqrt() * angle.cos(), u.sqrt() * angle.sin(), (1.0 - u).max(0.0).sqrt())
        })
        .collect();
    let found = AtomicUsize::new(0);
    let shade = |i: usize| -> [u8; 4] {
        let Some(t) = &texels[i] else { return [0; 4] };
        let (mut place, mut normal) = (t.position, t.normal);
        if fine.is_some() {
            let from = t.position + t.normal * s.distance;
            if let Some(hit) = tree.hit(from, -t.normal, s.distance * 2.0, false).filter(|h| h.normal.dot(t.normal) > 0.0) {
                (place, normal) = (from - t.normal * hit.distance, hit.normal.normalize_or(t.normal));
                found.fetch_add(1, Ordering::Relaxed);
            }
        }
        let across = crate::geometry::orthonormal_tangent(t.normal, t.tangent);
        // The second tangent of the game points down in the texture.
        let down = t.normal.cross(across.truncate()) * across.w;
        let local = Vec3::new(normal.dot(across.truncate()), normal.dot(down), normal.dot(t.normal)).normalize_or(Vec3::Z);
        let green = if s.green_down { local.y } else { -local.y };
        let byte = |v: f32| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        // The pattern of rays turns from pixel to pixel, so no stripes appear.
        let turn = (i as u32).wrapping_mul(0x9E37_79B9) as f32 * 2.328_306_4e-10 * std::f32::consts::TAU;
        let side = crate::geometry::any_perpendicular(normal);
        let other = normal.cross(side);
        let (sin, cos) = turn.sin_cos();
        let start = place + normal * (s.reach * 1e-3).max(1e-5);
        let blocked: f32 = directions
            .iter()
            .filter_map(|d| {
                let along = side * (d.x * cos - d.y * sin) + other * (d.x * sin + d.y * cos) + normal * d.z;
                tree.hit(start, along, s.reach, true).map(|h| 1.0 - h.distance / s.reach)
            })
            .sum();
        let open = 1.0 - blocked / directions.len() as f32;
        [byte(local.x), byte(green), byte(local.z), (open.clamp(0.0, 1.0) * 255.0).round() as u8]
    };
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(vec![Vec::new(); size]);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(1).max(1));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let y = next.fetch_add(1, Ordering::Relaxed);
                    if y >= size || cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let row: Vec<[u8; 4]> = (y * size..(y + 1) * size).map(shade).collect();
                    rows.lock().expect("no panics while locked")[y] = row;
                    if y.is_multiple_of(16) {
                        progress(y as f32 / size as f32);
                    }
                }
            });
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let mut pixels = rows.into_inner().expect("no panics while locked").concat();
    let covered: Vec<bool> = texels.iter().map(Option::is_some).collect();
    // The average with the neighbours removes the noise of the shadows.
    let smooth: Vec<u8> = (0..size * size)
        .map(|i| {
            let near = around(i, size).filter(|j| covered[*j]).map(|j| (u32::from(pixels[j][3]), if j == i { 4 } else { 1 }));
            let (sum, count) = near.fold((0, 0), |(s, n), (v, w)| (s + v * w, n + w));
            sum.checked_div(count).unwrap_or(255) as u8
        })
        .collect();
    pixels.iter_mut().zip(smooth).for_each(|(p, s)| p[3] = s);
    extend(&mut pixels, covered, size);
    let picture = |f: &dyn Fn(&[u8; 4]) -> [u8; 4]| Image { width: size as u32, height: size as u32, rgba: pixels.iter().flat_map(f).collect() };
    Ok(Some(Baked {
        normals: fine.is_some().then(|| picture(&|p| [p[0], p[1], p[2], 255])),
        shadows: picture(&|p| [p[3], p[3], p[3], 255]),
        used: used as f32 / (size * size) as f32,
        found: found.into_inner() as f32 / used as f32,
    }))
}

fn around(i: usize, size: usize) -> impl Iterator<Item = usize> {
    let (x, y) = ((i % size) as i32, (i / size) as i32);
    let cells = (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| (x + dx, y + dy)));
    let inside = move |p: &(i32, i32)| (0..size as i32).contains(&p.0) && (0..size as i32).contains(&p.1);
    cells.filter(inside).map(move |(x, y)| y as usize * size + x as usize)
}

/// Grows the drawn areas, so smaller copies of the texture do not pull in the background. The rest becomes neutral.
fn extend(pixels: &mut [[u8; 4]], mut covered: Vec<bool>, size: usize) {
    for _ in 0..(size / 128).clamp(4, 16) {
        let (old, known) = (pixels.to_vec(), covered.clone());
        for i in (0..size * size).filter(|i| !known[*i]) {
            let near = around(i, size).filter(|j| known[*j]).map(|j| old[j].map(u32::from));
            let (sum, count) = near.fold(([0; 4], 0), |(s, n), p| (std::array::from_fn(|k| s[k] + p[k]), n + 1));
            if count > 0 {
                (pixels[i], covered[i]) = (sum.map(|v| (v / count) as u8), true);
            }
        }
    }
    pixels.iter_mut().zip(covered).filter(|p| !p.1).for_each(|p| *p.0 = [128, 128, 255, 255]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(cells: u32, height: impl Fn(f32, f32) -> f32) -> Geometry {
        let mut g = Geometry { uvs: vec![Vec::new()], ..Geometry::default() };
        for y in 0..=cells {
            for x in 0..=cells {
                let (u, v) = (x as f32 / cells as f32, y as f32 / cells as f32);
                g.positions.push(Vec3::new(u, v, height(u, v)));
                g.uvs[0].push(Vec2::new(u, v));
            }
        }
        for y in 0..cells {
            for x in 0..cells {
                let a = y * (cells + 1) + x;
                let b = a + cells + 1;
                g.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
            }
        }
        g.normals = crate::geometry::smooth_normals(&g.positions, &g.indices, 180.0);
        g
    }

    #[test]
    fn slopes_and_corners_show_in_the_pictures() {
        // The fine sheet rises to the right on its left half; there the normals lean to the left.
        let fine = sheet(64, |u, _| (u.min(0.5)) * 0.1);
        let low = sheet(1, |_, _| 0.02);
        let settings = Settings { size: 64, distance: 0.2, samples: 32, ..Settings::default() };
        let go = |low: &Geometry, fine: Option<&[Geometry]>, s: &Settings| bake(std::slice::from_ref(low), fine, s, &|_| {}, &AtomicBool::new(false));
        let baked = go(&low, Some(std::slice::from_ref(&fine)), &settings).unwrap().unwrap();
        assert!(baked.used > 0.99 && baked.found > 0.99, "{} {}", baked.used, baked.found);
        let normals = baked.normals.unwrap();
        let at = |i: &Image, x: usize, y: usize| [0, 1, 2].map(|c| i32::from(i.rgba[(y * 64 + x) * 4 + c]));
        let left = at(&normals, 12, 30);
        assert!((left[0] - 115).abs() <= 2 && (left[1] - 128).abs() <= 1 && left[2] > 250, "{left:?}");
        assert!((at(&normals, 50, 30)[0] - 128).abs() <= 1);
        assert!(at(&baked.shadows, 50, 30)[0] > 245);

        // Rising upwards: green tells it, turned around for DirectX.
        let up = [sheet(64, |_, v| v * 0.1)];
        let down = at(&go(&low, Some(&up), &settings).unwrap().unwrap().normals.unwrap(), 30, 30)[1];
        let plain = at(&go(&low, Some(&up), &Settings { green_down: false, ..settings }).unwrap().unwrap().normals.unwrap(), 30, 30)[1];
        assert!(down > 138 && plain < 118, "{down} {plain}");

        // A wall darkens the ground next to it.
        let mut corner = sheet(8, |_, _| 0.0);
        let first = corner.positions.len() as u32;
        corner.positions.extend([Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 1.0, 1.0), Vec3::new(0.0, 0.0, 1.0)]);
        corner.normals.extend([Vec3::X; 4]);
        corner.uvs[0].extend([Vec2::ZERO; 4]);
        corner.indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + first));
        let s = Settings { size: 64, reach: 0.5, samples: 64, ..Settings::default() };
        let shadows = go(&corner, None, &s).unwrap().unwrap();
        assert!(shadows.normals.is_none());
        assert!(at(&shadows.shadows, 2, 32)[0] + 40 < at(&shadows.shadows, 60, 32)[0]);
        assert!(bake(&[corner.clone()], None, &s, &|_| {}, &AtomicBool::new(true)).unwrap().is_none());
        corner.uvs.clear();
        assert!(go(&corner, None, &s).is_err());
    }
}
