//! Brings a wheel of any size and direction into the space of the game's rims: the axis is X, the face lies at
//! X = 0, the barrel ends at X = 1 and the outer lip has a radius of 0.1397 m. The game stretches it for each car.

use super::{CENTER_CAP, DETAIL, HUB, INNER, LIP, LUG, Part, RIM, RIM2, VALVE_STEM};
use crate::{Result, err};
use glam::{Vec2, Vec3};
use std::collections::HashMap;

/// Outer lip of every stock rim, 5.5 inches
pub const STOCK_LIP: f32 = 0.1397;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Auto,
    X,
    Y,
    Z,
}

#[derive(Debug, Clone, Default)]
pub struct Fit {
    pub parts: Vec<Part>,
    /// Outer lip in the units of the model
    pub source_lip: f32,
    /// In the space of the game
    pub max_radius: f32,
    pub width_to_diameter: f32,
    pub guessed: bool,
}

fn usable(parts: &[Part]) -> Result<Vec<&Part>> {
    let list: Vec<&Part> = parts.iter().filter(|p| !p.positions.is_empty() && p.indices.len() >= 3).collect();
    if list.is_empty() { err("The model has no triangles") } else { Ok(list) }
}

/// A rim that already is in the space of the game.
pub fn normalized(parts: &[Part]) -> Result<Fit> {
    let parts: Vec<Part> = usable(parts)?.into_iter().cloned().collect();
    let max_radius = parts.iter().flat_map(|p| &p.positions).map(|p| p.y.hypot(p.z)).fold(0.0, f32::max);
    // Stored one metre wide; the check for flat wheels must not fire.
    Ok(Fit { parts, source_lip: STOCK_LIP, max_radius, width_to_diameter: 0.5, guessed: false })
}

pub fn fit(parts: &[Part], axis: Axis, flip: bool) -> Result<Fit> {
    let list = usable(parts)?;
    let points = weighted(&list)?;
    let total: f64 = points.iter().map(|p| f64::from(p.1)).sum();
    let mean = (points.iter().map(|p| p.0.as_dvec3() * f64::from(p.1)).sum::<glam::DVec3>() / total).as_vec3();
    let guessed = axis == Axis::Auto;
    let mut direction = match axis {
        Axis::Auto => thinnest(points.iter().map(|p| (p.0 - mean, p.1))),
        Axis::X => Vec3::X,
        Axis::Y => Vec3::Y,
        Axis::Z => Vec3::Z,
    };
    let mut center = refine_center(&list, direction, mean, false);
    if guessed {
        (direction, center) = cylinder(&list, direction, center);
        // The planes of the two lip rings show a tilt that the cylinder hardly feels when the barrel is short.
        for slab in [0.10, 0.05, 0.03] {
            direction = ring_planes(&list, direction, center, slab);
        }
    }
    center = refine_center(&list, direction, center, true);

    let mut radii: Vec<f32> = list.iter().flat_map(|p| p.positions.iter().map(|q| radius(*q - center, direction))).collect();
    radii.sort_by(f32::total_cmp);
    let near_lip = radii[((radii.len() - 1) as f32 * 0.98) as usize];
    let facing = face_side(&points, direction, center, near_lip) * if flip { -1.0 } else { 1.0 };
    // From the face into the barrel; up stays up.
    let e1 = direction * facing;
    let e2 = up(direction);
    let e3 = e1.cross(e2);
    let lip = lip_radius(&list, e1, center);
    let all = || list.iter().flat_map(|p| &p.positions).map(|p| *p - center);
    let (low, high) = all().map(|d| d.dot(e1)).fold((f32::MAX, f32::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
    let width = (high - low).max(1e-6);
    let scale = STOCK_LIP / lip.max(1e-6);
    let max_radius = all().map(|d| radius(d, e1)).fold(0.0, f32::max) * scale;
    let parts = list.iter().map(|part| {
        let mut part = (*part).clone();
        for p in &mut part.positions {
            let d = *p - center;
            *p = Vec3::new((d.dot(e1) - low) / width, d.dot(e2) * scale, d.dot(e3) * scale);
        }
        // Normals follow the inverse of the uneven scaling.
        for n in part.normals.iter_mut().flatten() {
            *n = Vec3::new(n.dot(e1) * width, n.dot(e2) / scale, n.dot(e3) / scale).normalize_or(Vec3::X);
        }
        part
    });
    let parts = parts.collect();
    Ok(Fit { parts, source_lip: lip, max_radius, width_to_diameter: width / (2.0 * lip), guessed })
}

fn radius(d: Vec3, axis: Vec3) -> f32 {
    (d - axis * d.dot(axis)).length()
}

/// The upward direction of the model, at a right angle to the axis.
fn up(axis: Vec3) -> Vec3 {
    let hint = if axis.y.abs() < 0.95 { Vec3::Y } else { Vec3::Z };
    (hint - axis * hint.dot(axis)).normalize()
}

/// Vertices with the area around them.
fn weighted(parts: &[&Part]) -> Result<Vec<(Vec3, f32)>> {
    let mut list = Vec::new();
    for part in parts {
        let mut weight = vec![0.0f32; part.positions.len()];
        for t in part.indices.as_chunks::<3>().0 {
            let t = t.map(|i| i as usize);
            if t.iter().any(|i| *i >= weight.len()) {
                continue;
            }
            let p = t.map(|i| part.positions[i]);
            let area = (p[1] - p[0]).cross(p[2] - p[0]).length() / 6.0;
            t.iter().for_each(|i| weight[*i] += area);
        }
        let step = (weight.len() / 60_000).max(1);
        let kept = (0..weight.len()).step_by(step).filter(|i| weight[*i] > 0.0 && weight[*i].is_finite());
        list.extend(kept.map(|i| (part.positions[i], weight[i] * step as f32)));
    }
    if list.is_empty() { err("The model has no usable triangles") } else { Ok(list) }
}

/// Direction in which weighted points spread least.
fn thinnest(points: impl Iterator<Item = (Vec3, f32)>) -> Vec3 {
    let mut a = [[0.0f64; 3]; 3];
    for (p, w) in points {
        let v = p.as_dvec3().to_array();
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += f64::from(w) * v[i] * v[j];
            }
        }
    }
    let size = (a[0][0] + a[1][1] + a[2][2]).max(1e-300);
    a.iter_mut().flatten().for_each(|v| *v /= size);
    // Jacobi rotations
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0f64]];
    for _ in 0..60 {
        if a[0][1].abs() + a[0][2].abs() + a[1][2].abs() < 1e-18 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-30 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = if theta < 0.0 { -1.0 } else { 1.0 } / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in &mut a {
                (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
            }
            for k in 0..3 {
                (a[p][k], a[q][k]) = (c * a[p][k] - s * a[q][k], s * a[p][k] + c * a[q][k]);
            }
            for row in &mut v {
                (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
            }
        }
    }
    let k = (0..3).min_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j])).unwrap_or(0);
    Vec3::new(v[0][k] as f32, v[1][k] as f32, v[2][k] as f32).normalize_or(Vec3::X)
}

/// Middle of the box around the wheel, on the second pass only of its outer ring.
fn refine_center(parts: &[&Part], axis: Vec3, center: Vec3, ring: bool) -> Vec3 {
    let e2 = up(axis);
    let e3 = axis.cross(e2);
    let range = if ring {
        let lip = lip_radius(parts, axis, center);
        lip * 0.92..=lip * 1.04
    } else {
        0.0..=f32::MAX
    };
    let points = parts.iter().flat_map(|p| &p.positions).map(|p| *p - center).filter(|d| range.contains(&radius(*d, axis)));
    let points = points.map(|d| Vec2::new(d.dot(e2), d.dot(e3)));
    let (low, high) = points.fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
    if !low.is_finite() {
        return center;
    }
    let middle = (low + high) * 0.5;
    center + e2 * middle.x + e3 * middle.y
}

/// Radius most of the edge has; single parts that stick out do not count.
fn lip_radius(parts: &[&Part], axis: Vec3, center: Vec3) -> f32 {
    const SECTORS: usize = 36;
    let u = up(axis);
    let v = axis.cross(u);
    let mut farthest = [0.0f32; SECTORS];
    for p in parts.iter().flat_map(|p| &p.positions) {
        let d = *p - center;
        let angle = d.dot(v).atan2(d.dot(u));
        let sector = ((angle / std::f32::consts::TAU + 0.5) * SECTORS as f32) as usize;
        let slot = &mut farthest[sector.min(SECTORS - 1)];
        *slot = slot.max(radius(d, axis));
    }
    farthest.sort_by(f32::total_cmp);
    if farthest[2] > farthest[SECTORS - 1] * 0.5 { farthest[2] } else { farthest[SECTORS - 1] }
}

/// 1 when the face lies towards the start of the axis: the spokes carry the most area.
fn face_side(points: &[(Vec3, f32)], axis: Vec3, center: Vec3, lip: f32) -> f32 {
    let (mut sum, mut weight, mut low, mut high) = (0.0f64, 0.0f64, f64::MAX, f64::MIN);
    for (p, w) in points {
        let d = *p - center;
        let t = f64::from(d.dot(axis));
        (low, high) = (low.min(t), high.max(t));
        if radius(d, axis) < lip * 0.6 {
            sum += t * f64::from(*w);
            weight += f64::from(*w);
        }
    }
    if weight <= 0.0 || sum / weight <= (low + high) * 0.5 { 1.0 } else { -1.0 }
}

/// Least-squares cylinder through the outer wall: tilt, offset and radius.
fn cylinder(parts: &[&Part], axis: Vec3, center: Vec3) -> (Vec3, Vec3) {
    let lip = lip_radius(parts, axis, center);
    let mut points: Vec<Vec3> = Vec::new();
    for part in parts {
        let step = (part.positions.len() / 30_000).max(1);
        let near = |p: &&Vec3| (lip * 0.9..=lip * 1.04).contains(&radius(**p - center, axis));
        points.extend(part.positions.iter().step_by(step).filter(near));
    }
    if points.len() < 64 {
        return (axis, center);
    }
    let e2 = up(axis);
    let e3 = axis.cross(e2);
    let place = |x: &[f64; 5]| {
        let a = (axis + e2 * x[0] as f32 + e3 * x[1] as f32).normalize();
        (a, center + e2 * x[2] as f32 + e3 * x[3] as f32)
    };
    let residuals = |x: &[f64; 5]| -> Vec<f64> {
        let (a, c) = place(x);
        points.iter().map(|p| f64::from(radius(*p - c, a)) - x[4]).collect()
    };
    let limit = 0.02 * f64::from(lip);
    let cost = |x: &[f64; 5]| -> f64 {
        let each = |r: f64| if r.abs() <= limit { 0.5 * r * r } else { limit * (r.abs() - 0.5 * limit) };
        residuals(x).into_iter().map(each).sum()
    };
    let mut x = [0.0, 0.0, 0.0, 0.0, f64::from(lip)];
    let (mut best, mut damping) = (cost(&x), 1e-3);
    for _ in 0..12 {
        let base = residuals(&x);
        let columns: [Vec<f64>; 5] = std::array::from_fn(|k| {
            let step = if k < 2 { 1e-4 } else { 1e-5 * f64::from(lip).max(1e-3) };
            let mut moved = x;
            moved[k] += step;
            residuals(&moved).iter().zip(&base).map(|(a, b)| (a - b) / step).collect()
        });
        let (mut left, mut right) = ([[0.0; 5]; 5], [0.0; 5]);
        for (i, r) in base.iter().enumerate() {
            let w = if r.abs() <= limit { 1.0 } else { limit / r.abs() };
            for a in 0..5 {
                right[a] += w * columns[a][i] * r;
                for b in 0..5 {
                    left[a][b] += w * columns[a][i] * columns[b][i];
                }
            }
        }
        let mut better = false;
        for _ in 0..6 {
            let mut m = [[0.0; 6]; 5];
            for a in 0..5 {
                m[a][..5].copy_from_slice(&left[a]);
                m[a][a] += damping * (left[a][a] + 1e-12);
                m[a][5] = -right[a];
            }
            if let Some(step) = solve(m) {
                let trial = std::array::from_fn(|k| x[k] + step[k]);
                let now = cost(&trial);
                if now < best {
                    (x, best, damping, better) = (trial, now, (damping / 3.0).max(1e-9), true);
                    break;
                }
            }
            damping *= 10.0;
        }
        if !better {
            break;
        }
    }
    let (a, c) = place(&x);
    // A result far from the start means that the points were no cylinder.
    if a.dot(axis) < 5f32.to_radians().cos() || c.distance(center) > lip * 0.25 { (axis, center) } else { (a, c) }
}

fn solve(mut m: [[f64; 6]; 5]) -> Option<[f64; 5]> {
    for c in 0..5 {
        let pivot = (c..5).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs()))?;
        if m[pivot][c].abs() < 1e-18 {
            return None;
        }
        m.swap(pivot, c);
        let row = m[c];
        for (r, other) in m.iter_mut().enumerate().filter(|(r, _)| *r != c) {
            debug_assert_ne!(r, c);
            let f = other[c] / row[c];
            other.iter_mut().zip(row).for_each(|(v, p)| *v -= f * p);
        }
    }
    Some(std::array::from_fn(|i| m[i][5] / m[i][i]))
}

/// Axis from the planes of the front and the rear edge.
fn ring_planes(parts: &[&Part], axis: Vec3, center: Vec3, slab: f32) -> Vec3 {
    let lip = lip_radius(parts, axis, center);
    let near = |d: &Vec3| (lip * 0.95..=lip * 1.03).contains(&radius(*d, axis));
    let band: Vec<(Vec3, f32)> =
        parts.iter().flat_map(|p| &p.positions).map(|p| *p - center).filter(near).map(|d| (d, d.dot(axis))).collect();
    let (low, high) = band.iter().fold((f32::MAX, f32::MIN), |(lo, hi), b| (lo.min(b.1), hi.max(b.1)));
    let width = high - low;
    if band.len() < 100 || width < lip * 0.02 {
        return axis;
    }
    let mut sum = Vec3::ZERO;
    for front in [true, false] {
        let on_edge = |b: &&(Vec3, f32)| if front { b.1 <= low + slab * width } else { b.1 >= high - slab * width };
        let end: Vec<Vec3> = band.iter().filter(on_edge).map(|b| b.0).collect();
        if end.len() < 50 {
            continue;
        }
        let mean = end.iter().sum::<Vec3>() / end.len() as f32;
        let normal = thinnest(end.iter().map(|p| (*p - mean, 1.0)));
        sum += if normal.dot(axis) < 0.0 { -normal } else { normal };
    }
    let refined = sum.normalize_or(axis);
    if refined.dot(axis) < 5f32.to_radians().cos() { axis } else { refined }
}

// ---------------------------------------------------------------- splitting

struct Stats {
    area: f32,
    centroid: f32,
    max: f32,
    min: f32,
    start: f32,
    depth: f32,
    triangles: usize,
}

/// Separates one mesh into its loose pieces and gives them slots by size and place.
pub fn split(parts: &[Part]) -> Vec<Part> {
    let mut pieces: Vec<Part> = parts.iter().flat_map(components).collect();
    if pieces.len() <= 1 {
        return parts.to_vec();
    }
    let stats: Vec<Stats> = pieces.iter().map(describe).collect();
    let largest = stats.iter().map(|s| s.area).fold(0.0, f32::max);
    let biggest = stats.iter().position(|s| s.area == largest);
    let small = |s: &Stats| s.area < largest * 0.02;
    for (i, piece) in pieces.iter_mut().enumerate() {
        let s = &stats[i];
        let like = |o: &&Stats| {
            small(o) && o.triangles.abs_diff(s.triangles) <= (s.triangles / 4).max(2) && (o.centroid - s.centroid).abs() < 0.015
        };
        let similar = stats.iter().filter(like).count();
        let at_lip = s.max >= STOCK_LIP * 0.93;
        let zone = if Some(i) == biggest {
            RIM
        } else if at_lip && s.depth >= 0.35 {
            INNER
        } else if at_lip && s.min >= STOCK_LIP * 0.7 && s.area >= largest * 0.04 {
            LIP
        } else if s.centroid < STOCK_LIP * 0.04 && s.max < STOCK_LIP * 0.45 {
            if s.area >= largest * 0.01 && s.start <= 0.08 { CENTER_CAP } else { HUB }
        } else if small(s) && similar >= 3 {
            if s.centroid < STOCK_LIP * 0.6 { LUG } else { DETAIL }
        } else if small(s) {
            if s.centroid >= STOCK_LIP * 0.55 && s.triangles >= 8 && similar == 1 { VALVE_STEM } else { RIM }
        } else if s.area >= largest * 0.25 {
            RIM2
        } else {
            DETAIL
        };
        piece.zone = zone.into();
        piece.name = format!("{zone}_{}", i + 1);
    }
    pieces
}

fn describe(p: &Part) -> Stats {
    let (mut area, mut centroid) = (0.0, Vec3::ZERO);
    for t in p.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| p.positions[i as usize]);
        let size = 0.5 * (b - a).cross(c - a).length();
        area += size;
        centroid += (a + b + c) / 3.0 * size;
    }
    let centroid = if area > 1e-12 { centroid / area } else { centroid };
    let range = |values: &mut dyn Iterator<Item = f32>| values.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let (min, max) = range(&mut p.positions.iter().map(|v| v.y.hypot(v.z)));
    let (start, end) = range(&mut p.positions.iter().map(|v| v.x));
    Stats { area, centroid: centroid.y.hypot(centroid.z), max, min, start, depth: end - start, triangles: p.indices.len() / 3 }
}

fn components(part: &Part) -> Vec<Part> {
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut parent: Vec<usize> = (0..part.positions.len()).collect();
    let join = |parent: &mut Vec<usize>, a: usize, b: usize| {
        let (a, b) = (root(parent, a), root(parent, b));
        parent[a] = b;
    };
    let mut places: HashMap<[i64; 3], usize> = HashMap::new();
    for (i, p) in part.positions.iter().enumerate() {
        let other = *places.entry(p.to_array().map(|v| (v / 1e-5).round() as i64)).or_insert(i);
        join(&mut parent, i, other);
    }
    let triangles = part.indices.as_chunks::<3>().0;
    let valid = |t: &&[u32; 3]| t.iter().all(|i| (*i as usize) < part.positions.len());
    for t in triangles.iter().filter(valid) {
        join(&mut parent, t[0] as usize, t[1] as usize);
        join(&mut parent, t[1] as usize, t[2] as usize);
    }
    let mut order: Vec<usize> = Vec::new();
    let mut groups: HashMap<usize, (Part, HashMap<u32, u32>)> = HashMap::new();
    for t in triangles.iter().filter(valid) {
        let key = root(&mut parent, t[0] as usize);
        let (piece, map) = groups.entry(key).or_insert_with(|| {
            order.push(key);
            let empty = Part {
                name: part.name.clone(),
                zone: part.zone.clone(),
                normals: part.normals.as_ref().map(|_| Vec::new()),
                uvs: part.uvs.as_ref().map(|_| Vec::new()),
                ..Part::default()
            };
            (empty, HashMap::new())
        });
        for i in t {
            let local = *map.entry(*i).or_insert_with(|| {
                let old = *i as usize;
                piece.positions.push(part.positions[old]);
                if let (Some(to), Some(from)) = (&mut piece.normals, &part.normals) {
                    to.push(from[old]);
                }
                if let (Some(to), Some(from)) = (&mut piece.uvs, &part.uvs) {
                    to.push(from[old]);
                }
                piece.positions.len() as u32 - 1
            });
            piece.indices.push(local);
        }
    }
    order.into_iter().filter_map(|key| groups.remove(&key).map(|g| g.0)).collect()
}
