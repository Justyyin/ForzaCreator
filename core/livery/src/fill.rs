//! Filling: closed lines and enclosed areas become shapes the games know. Every area is cut into right triangles
//! and parallelograms, which a sheared square covers exactly.

use crate::{Error, Layer, Result, Transform, err};
use glam::{DAffine2, DMat2, DVec2};

const SQUARE: u16 = 101;
/// Corners at (-64, -64), (64, -64) and (-64, 64)
const CORNER: u16 = 104;

fn area(points: &[DVec2]) -> f64 {
    (0..points.len()).map(|i| points[i].perp_dot(points[(i + 1) % points.len()])).sum::<f64>() / 2.0
}

fn in_triangle(p: DVec2, [a, b, c]: [DVec2; 3]) -> bool {
    (b - a).perp_dot(p - a) >= 0.0 && (c - b).perp_dot(p - b) >= 0.0 && (a - c).perp_dot(p - c) >= 0.0
}

fn cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// Leaves out points that hardly change the line.
pub fn simplify(points: &[DVec2], tolerance: f64) -> Vec<DVec2> {
    fn part(points: &[DVec2], tolerance: f64, out: &mut Vec<DVec2>) {
        let (Some(&a), Some(&b)) = (points.first(), points.last()) else { return };
        let line = b - a;
        let far = |p: DVec2| if line.length_squared() < 1e-12 { p.distance(a) } else { (line.perp_dot(p - a) / line.length()).abs() };
        let most = (1..points.len().saturating_sub(1)).max_by(|x, y| far(points[*x]).total_cmp(&far(points[*y])));
        if let Some(i) = most.filter(|i| far(points[*i]) > tolerance) {
            part(&points[..=i], tolerance, out);
            part(&points[i..], tolerance, out);
        } else {
            out.push(a);
        }
    }
    if points.len() < 4 {
        return points.to_vec();
    }
    // A closed line is cut at the point furthest from its start.
    let far = (0..points.len()).max_by(|a, b| points[*a].distance(points[0]).total_cmp(&points[*b].distance(points[0]))).unwrap_or(0);
    let mut out = Vec::new();
    part(&points[..=far], tolerance, &mut out);
    let rest: Vec<DVec2> = points[far..].iter().chain(&points[..1]).copied().collect();
    part(&rest, tolerance, &mut out);
    out
}

/// Cuts an area with holes into triangles.
pub fn triangles(outside: &[DVec2], holes: &[Vec<DVec2>]) -> Result<Vec<[DVec2; 3]>> {
    let mut line = outside.to_vec();
    line.dedup_by(|a, b| a.distance_squared(*b) < 1e-12);
    if line.len() < 3 || area(&line).abs() < 1e-6 {
        return err("The line encloses no area");
    }
    for i in 0..line.len() {
        for k in i + 2..line.len() {
            if (i, k) != (0, line.len() - 1) && cross(line[i], line[(i + 1) % line.len()], line[k], line[(k + 1) % line.len()]) {
                return err("The line crosses itself");
            }
        }
    }
    if area(&line) < 0.0 {
        line.reverse();
    }
    // Every hole is joined to the outside with a cut nothing crosses.
    let mut holes: Vec<Vec<DVec2>> = holes.iter().filter(|h| h.len() > 2).cloned().collect();
    holes.iter_mut().filter(|h| area(h) > 0.0).for_each(|h| h.reverse());
    let right = |h: &Vec<DVec2>| h.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    holes.sort_by(|a, b| right(b).total_cmp(&right(a)));
    while !holes.is_empty() {
        let hole = holes.remove(0);
        let clear = |a: DVec2, b: DVec2| {
            let edges = |l: &[DVec2]| (0..l.len()).all(|i| !cross(a, b, l[i], l[(i + 1) % l.len()]));
            edges(&line) && edges(&hole) && holes.iter().all(|h| edges(h))
        };
        let mut pairs: Vec<(f64, usize, usize)> =
            line.iter().enumerate().flat_map(|(i, a)| hole.iter().enumerate().map(move |(k, b)| (a.distance_squared(*b), i, k))).collect();
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(_, i, k)) = pairs.iter().find(|p| clear(line[p.1], hole[p.2])) else { return err("The holes of this area could not be cut out") };
        let ring = hole[k..].iter().chain(&hole[..=k]).copied().chain([line[i]]);
        line.splice(i + 1..i + 1, ring.collect::<Vec<_>>());
    }
    let mut out = Vec::new();
    while line.len() > 3 {
        let count = line.len();
        let corner = |i: usize| [line[(i + count - 1) % count], line[i], line[(i + 1) % count]];
        let turn = |i: usize| { let [a, b, c] = corner(i); (b - a).perp_dot(c - b) };
        if let Some(flat) = (0..count).find(|i| turn(*i).abs() < 1e-9) {
            line.remove(flat);
            continue;
        }
        let ear = |i: &usize| {
            let t = corner(*i);
            turn(*i) > 0.0 && line.iter().all(|p| t.contains(p) || !in_triangle(*p, t))
        };
        // The roundest ear first avoids splinters.
        let quality = |i: usize| { let [a, b, c] = corner(i); turn(i) / (a.distance_squared(b) + b.distance_squared(c) + c.distance_squared(a)) };
        let best = (0..count).filter(ear).max_by(|a, b| quality(*a).total_cmp(&quality(*b)));
        let Some(i) = best.or_else(|| (0..count).find(|i| turn(*i) > 0.0)) else { break };
        out.push(corner(i));
        line.remove(i);
    }
    if let [a, b, c] = line[..] {
        out.push([a, b, c]);
    }
    Ok(out)
}

/// Shape whose corner lies at `a`, with the two sides `u` and `v`
fn sheared(shape: u16, a: DVec2, u: DVec2, v: DVec2, color: [u8; 4]) -> Layer {
    let place = DAffine2 { matrix2: DMat2::from_cols(u / 128.0, v / 128.0), translation: a + (u + v) / 2.0 };
    Layer { transform: Transform::from_matrix(place), ..Layer::shape(shape, color) }
}

/// Layers that cover the triangles
pub fn layers(triangles: &[[DVec2; 3]], color: [u8; 4]) -> Vec<Layer> {
    let mut used = vec![false; triangles.len()];
    let mut out = Vec::new();
    for i in 0..triangles.len() {
        if std::mem::replace(&mut used[i], true) {
            continue;
        }
        let t = triangles[i];
        // Two triangles that form a parallelogram need one layer only.
        let pair = (i + 1..triangles.len()).filter(|k| !used[*k]).find_map(|k| {
            (0..3).find_map(|c| {
                let (a, b, d) = (t[c], t[(c + 1) % 3], t[(c + 2) % 3]);
                let far = b + d - a;
                let near = |p: DVec2| triangles[k].iter().any(|q| q.distance(p) < 1e-3 * b.distance(d));
                (near(b) && near(d) && near(far)).then_some((k, a, b - a, d - a))
            })
        });
        out.push(match pair {
            Some((k, a, u, v)) => {
                used[k] = true;
                sheared(SQUARE, a, u, v, color)
            }
            None => sheared(CORNER, t[0], t[1] - t[0], t[2] - t[0], color),
        });
    }
    out
}

/// Rounds the corners of a line, which still passes through all of its points (Catmull-Rom).
pub fn smooth(points: &[DVec2], closed: bool) -> Vec<DVec2> {
    const STEPS: usize = 8;
    let count = points.len();
    if count < 3 {
        return points.to_vec();
    }
    let at = |i: isize| if closed { points[i.rem_euclid(count as isize) as usize] } else { points[i.clamp(0, count as isize - 1) as usize] };
    let parts = if closed { count } else { count - 1 };
    let mut out = Vec::new();
    for i in 0..parts as isize {
        let [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        for step in 0..STEPS {
            let t = step as f64 / STEPS as f64;
            out.push(b + (c - a) * (t / 2.0) + (a * 2.0 - b * 5.0 + c * 4.0 - d) * (t * t / 2.0) + (b * 3.0 - a - c * 3.0 + d) * (t * t * t / 2.0));
        }
    }
    if !closed {
        out.push(points[count - 1]);
    }
    out
}

/// A line with a width: one shape for every straight part, and a circle where it turns
pub fn stroke(points: &[DVec2], width: f64, color: [u8; 4]) -> Result<Layer> {
    const CIRCLE: u16 = 102;
    let mut points = points.to_vec();
    points.dedup_by(|a, b| a.distance_squared(*b) < 1e-12);
    if points.len() < 2 || width <= 0.0 {
        return err("The line needs at least two points");
    }
    let mut out = Vec::new();
    for (i, pair) in points.windows(2).enumerate() {
        let along = pair[1] - pair[0];
        let across = along.normalize().perp() * width;
        out.push(sheared(SQUARE, pair[0] - across / 2.0, along, across, color));
        let turns = points.get(i + 2).is_some_and(|c| (*c - pair[1]).normalize().dot(along.normalize()) < 0.9999);
        if turns {
            let place = Transform { position: pair[1], scale: DVec2::splat(width / 128.0), ..Transform::default() };
            out.push(Layer { transform: place, ..Layer::shape(CIRCLE, color) });
        }
    }
    Ok(Layer::group("Line", out))
}

/// A closed line becomes a group.
pub fn polygon(points: &[DVec2], color: [u8; 4]) -> Result<Layer> {
    Ok(Layer::group("Fill", layers(&triangles(points, &[])?, color)))
}

/// Finds the area of similar color around a pixel and returns its outlines, the outer one first.
pub fn region(picture: &[u8], size: [usize; 2], start: [usize; 2], tolerance: u8) -> Result<Vec<Vec<DVec2>>> {
    let [width, height] = size;
    if picture.len() != width * height * 4 || start[0] >= width || start[1] >= height {
        return err("The area lies outside of the picture");
    }
    let pixel = |i: usize| <[u8; 4]>::try_from(&picture[i * 4..i * 4 + 4]).expect("four bytes");
    let first = pixel(start[1] * width + start[0]);
    let similar = |i: usize| pixel(i).iter().zip(first).all(|(a, b)| a.abs_diff(b) <= tolerance);
    let mut inside = vec![false; width * height];
    let mut open = vec![start[1] * width + start[0]];
    while let Some(i) = open.pop() {
        if std::mem::replace(&mut inside[i], true) {
            continue;
        }
        let (x, y) = (i % width, i / width);
        if x == 0 || y == 0 || x + 1 == width || y + 1 == height {
            return err("This area is not closed");
        }
        open.extend([i - 1, i + 1, i - width, i + width].into_iter().filter(|n| !inside[*n] && similar(*n)));
    }
    // One pixel more hides the soft edges of the shapes around it.
    let around = [width + 1, width, width - 1, 1, 0].into_iter();
    let grown: Vec<bool> = (0..inside.len())
        .map(|i| around.clone().any(|o| [i.wrapping_sub(o), i + o].iter().any(|n| inside.get(*n) == Some(&true))))
        .collect();
    // Edges between inside and outside, with the area on the left
    let mut next = std::collections::HashMap::<[usize; 2], Vec<[usize; 2]>>::new();
    let filled = |x: usize, y: usize| grown[y * width + x];
    for y in 0..height {
        for x in 0..width {
            if !filled(x, y) {
                continue;
            }
            let mut edge = |a, b| next.entry(a).or_default().push(b);
            if y == 0 || !filled(x, y - 1) { edge([x, y], [x + 1, y]) }
            if x + 1 == width || !filled(x + 1, y) { edge([x + 1, y], [x + 1, y + 1]) }
            if y + 1 == height || !filled(x, y + 1) { edge([x + 1, y + 1], [x, y + 1]) }
            if x == 0 || !filled(x - 1, y) { edge([x, y + 1], [x, y]) }
        }
    }
    let mut outlines = Vec::new();
    while let Some(start) = next.keys().min().copied() {
        let mut outline = Vec::new();
        let (mut at, mut from) = (start, start);
        while let Some(list) = next.get_mut(&at) {
            // At a point two outlines share, the sharpest turn stays on the same one.
            let turn = |b: &[usize; 2]| {
                let d = |a: [usize; 2], b: [usize; 2]| (b[0] as i64 - a[0] as i64, b[1] as i64 - a[1] as i64);
                let (p, q) = (d(from, at), d(at, *b));
                p.0 * q.1 - p.1 * q.0
            };
            let best = (0..list.len()).max_by_key(|i| turn(&list[*i])).unwrap_or(0);
            let to = list.swap_remove(best);
            if list.is_empty() {
                next.remove(&at);
            }
            outline.push(DVec2::new(at[0] as f64, at[1] as f64));
            (from, at) = (at, to);
            if at == start {
                break;
            }
        }
        outlines.push(outline);
    }
    outlines.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
    let mut outlines: Vec<Vec<DVec2>> = outlines.iter().map(|o| simplify(o, 0.8)).filter(|o| o.len() > 2 && area(o).abs() > 2.0).collect();
    if outlines.is_empty() { return Err(Error("This area is too small to fill".into())) }
    outlines.truncate(200);
    Ok(outlines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_get_a_width_and_round_corners() {
        let points = [DVec2::ZERO, DVec2::new(100.0, 0.0), DVec2::new(100.0, 50.0)];
        let line = stroke(&points, 10.0, [1, 2, 3, 255]).unwrap();
        assert_eq!(line.children().len(), 3);
        let first = line.children()[0].transform.matrix();
        assert!(first.transform_point2(DVec2::new(-64.0, -64.0)).distance(DVec2::new(0.0, -5.0)) < 1e-9);
        assert!(first.transform_point2(DVec2::new(64.0, 64.0)).distance(DVec2::new(100.0, 5.0)) < 1e-9);
        assert!(stroke(&points[..1], 10.0, [0; 4]).is_err());
        for closed in [false, true] {
            let round = smooth(&points, closed);
            assert!(points.iter().all(|p| round.iter().any(|q| q.distance(*p) < 1e-9)), "{closed}");
        }
    }

    fn sum(t: &[[DVec2; 3]]) -> f64 {
        t.iter().map(|t| area(t).abs()).sum()
    }

    #[test]
    fn areas_are_covered_exactly() {
        let p = |x: f64, y: f64| DVec2::new(x, y);
        let frame = [p(0.0, 0.0), p(100.0, 0.0), p(100.0, 60.0), p(0.0, 60.0)];
        let holes = [vec![p(10.0, 10.0), p(30.0, 10.0), p(30.0, 30.0), p(10.0, 30.0)], vec![p(60.0, 20.0), p(80.0, 40.0), p(60.0, 40.0)]];
        let cut = triangles(&frame, &holes).unwrap();
        assert!((sum(&cut) - (6000.0 - 400.0 - 200.0)).abs() < 1e-6, "{}", sum(&cut));
        let arrow = [p(0.0, 0.0), p(50.0, 50.0), p(100.0, 0.0), p(50.0, 100.0)];
        assert!((sum(&triangles(&arrow, &[]).unwrap()) - 2500.0).abs() < 1e-6);
        assert!(triangles(&[p(0.0, 0.0), p(10.0, 10.0), p(10.0, 0.0), p(0.0, 10.0)], &[]).is_err());
        // A square is a single layer again.
        let square = polygon(&frame, [1, 2, 3, 255]).unwrap();
        assert_eq!(square.count(), 1);
        let place = square.children()[0].transform.matrix();
        let mut corners: Vec<[i64; 2]> = [(-64.0, -64.0), (64.0, -64.0), (64.0, 64.0), (-64.0, 64.0)]
            .map(|(x, y)| place.transform_point2(p(x, y)).round().to_array().map(|v| v as i64)).to_vec();
        corners.sort_unstable();
        assert_eq!(corners, [[0, 0], [0, 60], [100, 0], [100, 60]]);
    }

    #[test]
    fn enclosed_areas_are_found() {
        // A ring with a dot inside, on a picture of 64 x 64
        let picture: Vec<u8> = (0..64 * 64)
            .flat_map(|i| {
                let far = DVec2::new((i % 64) as f64 - 32.0, (i / 64) as f64 - 32.0).length();
                if (20.0..24.0).contains(&far) || far < 5.0 { [255; 4] } else { [0; 4] }
            })
            .collect();
        let found = region(&picture, [64, 64], [32, 20], 20).unwrap();
        assert_eq!(found.len(), 2);
        let filled = sum(&triangles(&found[0], &found[1..]).unwrap());
        let wanted = std::f64::consts::PI * (21.0f64.powi(2) - 4.0f64.powi(2));
        assert!((filled / wanted - 1.0).abs() < 0.08, "{filled} {wanted}");
        assert!(region(&picture, [64, 64], [2, 2], 20).unwrap_err().0.contains("not closed"));
    }
}
