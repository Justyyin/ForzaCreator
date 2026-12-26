//! Puts the artwork of a livery on the model of a car. Every side is a drawing area of 2048 x 1024 units that is
//! projected onto the car from outside. Where it goes and what it covers comes from the files LiveryMasks of the car.

use crate::{Kind, Layer, car::SECTIONS, logos::Picture, shapes::Library};
use glam::{DAffine2, DMat2, DVec2, DVec3};
use std::array::from_fn;

pub const COUNT: usize = SECTIONS.len();
/// Half of the drawing area
const HALF: DVec2 = DVec2::new(1024.0, 512.0);
/// Names in Masks.xml and of the pictures next to it
pub const FILES: [(&str, &str); COUNT] = [
    ("Front", "front"),
    ("Back", "back"),
    ("Top", "top"),
    ("Left", "left"),
    ("Right", "right"),
    ("Wing", "wing"),
    ("Glass_Front", "glass_Front"),
    ("Glass_Back", "glass_Back"),
    ("Glass_Top", "glass_Top"),
    ("Glass_Left", "glass_Left"),
    ("Glass_Right", "glass_Right"),
];
/// Directions the sides look to. +X is right, +Y up and +Z the front of the car.
const FACING: [DVec3; COUNT] = [
    DVec3::Z, DVec3::NEG_Z, DVec3::Y, DVec3::NEG_X, DVec3::X, DVec3::Y, DVec3::Z, DVec3::NEG_Z, DVec3::Y, DVec3::NEG_X, DVec3::X,
];
const SPOILER: usize = 5;
pub const BODY: u16 = 0b1_1111;
pub const GLASS: u16 = 0b111_1100_0000;

/// What a side covers, 0 to 255, from the top left
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub coverage: Vec<u8>,
}
impl Mask {
    fn at(&self, canvas: DVec2) -> bool {
        let uv = to_uv(canvas);
        if self.coverage.is_empty() {
            return true;
        }
        let place = |v: f64, size: usize| ((v * (size - 1) as f64).round().max(0.0) as usize).min(size - 1);
        (0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y) && self.coverage[place(uv.y, self.height) * self.width + place(uv.x, self.width)] >= 128
    }
}

fn to_uv(canvas: DVec2) -> DVec2 {
    DVec2::new((canvas.x + HALF.x) / (2.0 * HALF.x), (HALF.y - canvas.y) / (2.0 * HALF.y))
}
fn from_uv(uv: DVec2) -> DVec2 {
    DVec2::new(uv.x * 2.0 * HALF.x - HALF.x, HALF.y - uv.y * 2.0 * HALF.y)
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Side {
    /// Axis of the car and factor, for both directions of the drawing area
    axes: [(usize, f64); 2],
    /// Part of the drawing area the car covers
    from: DVec2,
    to: DVec2,
    /// From the drawing area to the layers
    layers: DAffine2,
    mask: Mask,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sides {
    sides: [Option<Side>; COUNT],
    /// Comes from the car and is not guessed
    pub exact: bool,
}

/// A part of the car
pub struct Part<'a> {
    pub positions: &'a [DVec3],
    pub normals: &'a [DVec3],
    pub indices: &'a [u32],
    /// Sides that can show on it, one bit each
    pub sides: u16,
    /// Sides whose size it helps to measure
    pub measure: u16,
    /// Places on the drawing area that come with the model, 0 to 2 and 0 to 1
    pub places: Option<Vec<DVec2>>,
}

/// Places the car gives for lining up, along its length
#[derive(Debug, Clone, Copy, Default)]
pub struct Anchors {
    pub middle_of_axles: Option<f64>,
    /// Back and front bumper
    pub bumpers: Option<(f64, f64)>,
}

/// A triangle with the side it shows and its places in the picture of the side
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub side: usize,
    pub corners: [u32; 3],
    pub places: [DVec2; 3],
}

#[derive(Debug, Clone, Copy)]
struct Area {
    low: DVec2,
    high: DVec2,
}

impl Sides {
    /// `attribute` reads Masks.xml: name of the side and of the value.
    pub fn read(attribute: impl Fn(&str, &str) -> Option<String>, mut mask: impl FnMut(&str) -> Option<Mask>) -> Self {
        let sides = from_fn(|i| {
            let (tag, file) = FILES[i];
            if !attribute(tag, "valid")?.eq_ignore_ascii_case("true") {
                return None;
            }
            let number = |name: &str, default: f64| attribute(tag, name).and_then(|v| v.trim().parse().ok()).filter(|v: &f64| v.is_finite()).unwrap_or(default);
            let axis = |name: &str, scale: f64| {
                let text = attribute(tag, name).unwrap_or_default().to_ascii_lowercase();
                let axis = if text.ends_with('y') { 1 } else if text.ends_with('z') { 2 } else { 0 };
                // The file counts X to the left.
                let sign = if text.starts_with('-') { -1.0 } else { 1.0 } * if axis == 0 { -1.0 } else { 1.0 };
                (axis, sign * scale)
            };
            let axes = [axis("xAxis", number("xScale", 1.0)), axis("yAxis", number("yScale", 1.0))];
            let mut origin = DVec2::new(number("xorigin", 0.0), number("yorigin", 0.0));
            let mut from = DVec2::new(number("left", 0.0), number("top", 0.0));
            let mut to = DVec2::new(number("right", 0.0), number("bottom", 0.0));
            let mut mask = mask(file).filter(|m| m.width > 0 && m.height > 0 && m.coverage.len() == m.width * m.height).unwrap_or_default();
            if !mask.coverage.is_empty() && (mask.width < 2048 || mask.height < 1024) {
                // Smaller pictures lie in the top left corner of the area.
                let (width, height) = (mask.width.max(2048), mask.height.max(1024));
                let move_by = DVec2::new((mask.width as f64 - width as f64) / 2.0, (height as f64 - mask.height as f64) / 2.0);
                let mut coverage = vec![0; width * height];
                for (row, line) in mask.coverage.chunks(mask.width).enumerate() {
                    coverage[row * width..][..mask.width].copy_from_slice(line);
                }
                mask = Mask { width, height, coverage };
                (origin, from, to) = (origin + move_by, from + move_by, to + move_by);
            }
            let signs = match i {
                4 | 7 | 10 => DVec2::NEG_ONE,
                6 => DVec2::new(-1.0, 1.0),
                _ => DVec2::ONE,
            };
            let matrix = if matches!(i, 5..=7) {
                DMat2::from_cols(DVec2::new(0.0, signs.y), DVec2::new(signs.x, 0.0))
            } else {
                DMat2::from_diagonal(signs)
            };
            let layers = DAffine2 { matrix2: matrix, translation: -(matrix * origin) };
            Some(Side { axes, from, to, layers, mask })
        });
        Self { sides, exact: true }
    }

    /// For models without these files: every side as seen from outside
    pub fn guess(parts: &[Part]) -> Self {
        const RIGHT_AND_UP: [[(usize, f64); 2]; 5] =
            [[(0, -1.0), (1, 1.0)], [(0, 1.0), (1, 1.0)], [(2, -1.0), (0, 1.0)], [(2, -1.0), (1, 1.0)], [(2, 1.0), (1, 1.0)]];
        let mut guess = Self { sides: Default::default(), exact: false };
        for i in 0..COUNT {
            let axes = if i == SPOILER { [(0, 1.0), (2, 1.0)] } else { RIGHT_AND_UP[if i > SPOILER { i - 6 } else { i }] };
            guess.sides[i] = Some(Side { axes, ..Side::default() });
        }
        let areas = guess.measure(parts, &Anchors::default());
        let longest = areas.iter().flatten().map(|a| (a.high - a.low).max_element()).fold(0.1, f64::max);
        for (side, area) in guess.sides.iter_mut().zip(areas) {
            let Some(area) = area else {
                *side = None;
                continue;
            };
            let half = (area.high - area.low) * 900.0 / longest;
            if let Some(side) = side {
                (side.from, side.to) = (-half, half);
            }
        }
        guess
    }

    pub fn has(&self, side: usize) -> bool {
        self.sides[side].is_some()
    }

    /// Where a place in the picture of a side is among its layers
    pub fn to_layers(&self, side: usize, uv: DVec2) -> DVec2 {
        self.sides[side].as_ref().map_or(DAffine2::IDENTITY, |s| s.layers).transform_point2(from_uv(uv))
    }

    /// The corners of a piece where the layers are drawn
    pub fn on_layers(&self, piece: &Piece) -> [DVec2; 3] {
        let change = self.sides[piece.side].as_ref().map_or(DAffine2::IDENTITY, |s| s.layers);
        piece.places.map(|p| change.transform_point2(from_uv(p)))
    }

    /// From the layers of a side to the drawing area
    fn canvas(&self, side: usize) -> DAffine2 {
        self.sides[side].as_ref().map_or(DAffine2::IDENTITY, |s| s.layers.inverse())
    }

    fn flat(axes: &[(usize, f64); 2], p: DVec3) -> DVec2 {
        DVec2::new(axes[0].1 * p[axes[0].0], axes[1].1 * p[axes[1].0])
    }

    fn measure(&self, parts: &[Part], anchors: &Anchors) -> [Option<Area>; COUNT] {
        from_fn(|i| {
            let side = self.sides[i].as_ref()?;
            let mut area = Area { low: DVec2::INFINITY, high: DVec2::NEG_INFINITY };
            for p in parts.iter().filter(|p| p.measure >> i & 1 == 1).flat_map(|p| p.positions) {
                let p = Self::flat(&side.axes, *p);
                (area.low, area.high) = (area.low.min(p), area.high.max(p));
            }
            if let (2..=4, (2, factor), Some((back, front))) = (i, side.axes[0], anchors.bumpers)
                && (front - back).abs() * factor.abs() >= 0.5
            {
                let (a, b) = (back * factor, front * factor);
                (area.low.x, area.high.x) = (a.min(b), a.max(b));
            }
            (area.low.is_finite() && (area.high - area.low).min_element() > 0.0).then_some(area)
        })
    }

    /// Shares the triangles of the parts out between the sides. What no side covers is left out.
    pub fn place(&self, parts: &[Part], anchors: &Anchors) -> Vec<Vec<Piece>> {
        let measured = self.measure(parts, anchors);
        let areas: Vec<Option<Area>> = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..COUNT)
                .map(|i| {
                    let (side, area) = (self.sides[i].as_ref(), measured[i]);
                    scope.spawn(move || Some(if self.exact { line_up(i, side?, area?, parts, anchors) } else { area? }))
                })
                .collect();
            jobs.into_iter().map(|j| j.join().expect("does not panic")).collect()
        });
        parts.iter().map(|part| self.pieces(part, &areas)).collect()
    }

    fn pieces(&self, part: &Part, areas: &[Option<Area>]) -> Vec<Piece> {
        let place = |t: [u32; 3]| {
            let corners = t.map(|v| v as usize);
            if corners.iter().any(|v| *v >= part.positions.len() || *v >= part.normals.len()) {
                return None;
            }
            let normal: DVec3 = corners.iter().map(|v| part.normals[*v]).sum::<DVec3>().try_normalize()?;
            let mut best: Option<(f64, bool, Piece)> = None;
            for (i, side) in self.sides.iter().enumerate().filter(|(i, _)| part.sides >> i & 1 == 1) {
                let Some(side) = side else { continue };
                let facing = FACING[i].dot(normal);
                let canvas = match (&part.places, areas[i]) {
                    (Some(places), _) => corners.map(|v| from_uv(places[v] * DVec2::new(0.5, 1.0))),
                    (None, Some(area)) if facing > 0.0 => corners.map(|v| {
                        let share = (Self::flat(&side.axes, part.positions[v]) - area.low) / (area.high - area.low);
                        side.from + (side.to - side.from) * share
                    }),
                    _ => continue,
                };
                let middle = (canvas[0] + canvas[1] + canvas[2]) / 3.0;
                let inner = side.mask.at(middle);
                let between = (0..3).map(|k| (canvas[k] + canvas[(k + 1) % 3]) / 2.0);
                if !inner && !canvas.into_iter().chain(between).any(|c| side.mask.at(c)) {
                    continue;
                }
                if best.is_none_or(|(f, m, _)| (inner, facing) > (m, f)) {
                    best = Some((facing, inner, Piece { side: i, corners: t, places: canvas.map(to_uv) }));
                }
            }
            best.map(|b| b.2)
        };
        part.indices.as_chunks::<3>().0.iter().filter_map(|t| place(*t)).collect()
    }

    /// Picture of a side, with the color of the car where nothing is drawn. Without one it stays transparent.
    pub fn picture(&self, side: usize, layers: &[Layer], library: &Library, size: [usize; 2], paint: Option<[u8; 3]>) -> Vec<u8> {
        let ground = paint.map_or([0.0; 4], |p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2]), 255.0]);
        let mut pixels = vec![ground; size[0] * size[1]];
        let scale = DVec2::new(size[0] as f64, size[1] as f64) / (2.0 * HALF);
        let to_pixels = DAffine2 { matrix2: DMat2::from_diagonal(DVec2::new(scale.x, -scale.y)), translation: HALF * scale };
        let mut cover = Cover { values: vec![0.0; size[0] * size[1]], size };
        for layer in layers {
            draw(layer, to_pixels * self.canvas(side), library, &mut cover, &mut |at, share| {
                let Kind::Shape { color, mask, .. } = at.1 else { return };
                let pixel = &mut pixels[at.0];
                let share = share * f32::from(color[3]) / 255.0;
                let new = if *mask { ground } else { [f32::from(color[0]), f32::from(color[1]), f32::from(color[2]), 255.0] };
                if paint.is_some() {
                    (0..3).for_each(|c| pixel[c] += (new[c] - pixel[c]) * share);
                } else {
                    // The color counts as much as it can be seen.
                    let alpha = pixel[3] + (new[3] - pixel[3]) * share;
                    if alpha > 0.0 && !*mask {
                        (0..3).for_each(|c| pixel[c] = (pixel[c] * pixel[3] * (1.0 - share) + new[c] * 255.0 * share) / alpha);
                    }
                    pixel[3] = alpha;
                }
            });
        }
        if let (Some(paint), Some(mask)) = (paint, self.sides[side].as_ref().map(|s| &s.mask).filter(|m| !m.coverage.is_empty())) {
            for (i, pixel) in pixels.iter_mut().enumerate() {
                let uv = DVec2::new(((i % size[0]) as f64 + 0.5) / size[0] as f64, ((i / size[0]) as f64 + 0.5) / size[1] as f64);
                if !mask.at(from_uv(uv)) {
                    (0..3).for_each(|c| pixel[c] = f32::from(paint[c]));
                }
            }
        }
        pixels.into_iter().flat_map(|p| p.map(|v| v.round() as u8)).collect()
    }
}

/// Moves and scales the area a little, until the outline of the car lies on the outline of the mask.
fn line_up(index: usize, side: &Side, area: Area, parts: &[Part], anchors: &Anchors) -> Area {
    let region = (side.to - side.from).abs();
    if side.mask.coverage.is_empty() || region.min_element() < 1.0 {
        return area;
    }
    const LONG: f64 = 256.0;
    let short = |a: f64, b: f64| if a >= b { LONG } else { (LONG * a / b).round().max(32.0) };
    let size = [short(region.x, region.y) as usize, short(region.y, region.x) as usize];
    let last = DVec2::new((size[0] - 1) as f64, (size[1] - 1) as f64);
    let range = area.high - area.low;
    let axle = |axis: usize| match (index, side.axes[axis], anchors.middle_of_axles) {
        (2..=4, (2, factor), Some(z)) => (factor * z - area.low[axis]) / range[axis],
        _ => 0.5,
    };
    let pivot = DVec2::new(axle(0), axle(1));

    let mut car = Cover { values: vec![0.0; size[0] * size[1]], size };
    for part in parts.iter().filter(|p| p.measure >> index & 1 == 1) {
        for t in part.indices.as_chunks::<3>().0 {
            let corners = t.map(|v| v as usize);
            if corners.iter().any(|v| *v >= part.positions.len()) {
                continue;
            }
            let facing = corners.iter().filter_map(|v| part.normals.get(*v)).map(|n| n.dot(FACING[index])).sum::<f64>();
            if facing > 0.0 {
                car.triangle(corners.map(|v| (Sides::flat(&side.axes, part.positions[v]) - area.low) / range * last), [1.0; 3]);
            }
        }
    }
    let car: Vec<bool> = car.values.iter().map(|v| *v >= 0.5).collect();
    let center = |i: usize| DVec2::new(((i % size[0]) as f64 + 0.5) / size[0] as f64, ((i / size[0]) as f64 + 0.5) / size[1] as f64);
    let mask: Vec<bool> = (0..car.len()).map(|i| side.mask.at(side.from + (side.to - side.from) * center(i))).collect();

    let outline = |image: &[bool]| -> Vec<usize> {
        let edge = |i: usize| {
            let (x, y) = (i % size[0], i / size[0]);
            x == 0 || y == 0 || x + 1 == size[0] || y + 1 == size[1] || !image[i - 1] || !image[i + 1] || !image[i - size[0]] || !image[i + size[0]]
        };
        (0..image.len()).filter(|i| image[*i] && edge(*i)).collect()
    };
    let (car, mask) = (outline(&car), outline(&mask));
    if car.is_empty() || mask.is_empty() {
        return area;
    }
    let most = (size[0].min(size[1]) as f64 * 0.08).max(6.0);
    let distances = |points: &[usize]| {
        let mut field = vec![most; size[0] * size[1]];
        points.iter().for_each(|p| field[*p] = 0.0);
        let mut pass = |order: &mut dyn Iterator<Item = usize>, step: isize| {
            for i in order {
                let (x, y) = ((i % size[0]) as isize, (i / size[0]) as isize);
                for (dx, dy, far) in [(step, 0, 1.0), (0, step, 1.0), (step, step, std::f64::consts::SQRT_2), (-step, step, std::f64::consts::SQRT_2)] {
                    let (x, y) = (x + dx, y + dy);
                    if x >= 0 && y >= 0 && x < size[0] as isize && y < size[1] as isize {
                        field[i] = field[i].min(field[y as usize * size[0] + x as usize] + far);
                    }
                }
            }
        };
        let count = size[0] * size[1];
        pass(&mut (0..count), -1);
        pass(&mut (0..count).rev(), 1);
        field
    };
    let (car_field, mask_field) = (distances(&car), distances(&mask));
    let average = |points: &[usize], field: &[f64], change: &dyn Fn(DVec2) -> DVec2| {
        let far = |i: &usize| {
            let p = change(DVec2::new((i % size[0]) as f64, (i / size[0]) as f64) / last);
            if p.min_element() < 0.0 || p.max_element() > 1.0 {
                return most;
            }
            let p = (p * last).round();
            field[p.y as usize * size[0] + p.x as usize]
        };
        points.iter().map(far).sum::<f64>() / points.len() as f64
    };
    // Scale in both directions, then movement
    let cost = |v: &[f64; 4]| {
        let (scale, offset) = (DVec2::new(v[0], v[1]), DVec2::new(v[2], v[3]));
        0.65 * average(&car, &mask_field, &|p| pivot + offset + scale * (p - pivot)) + 0.35 * average(&mask, &car_field, &|p| pivot + (p - pivot - offset) / scale)
    };
    let mut best = [1.0, 1.0, 0.0, 0.0];
    let start = cost(&best);
    let mut lowest = start;
    let fixed = anchors.bumpers.is_some() && matches!(index, 2..=4) && side.axes[0].0 == 2;
    for round in 0..7 {
        let step = 0.5f64.powi(round);
        for value in (0..4).filter(|v| !(fixed && v % 2 == 0)) {
            let from = best;
            for direction in [-2.0, -1.0, 1.0, 2.0] {
                let mut new = from;
                new[value] += direction * step * if value < 2 { 0.025 } else { 0.015 };
                let allowed = if value < 2 { (0.85..=1.15).contains(&new[value]) } else { new[value].abs() <= 0.08 };
                if allowed && let cost = cost(&new) && cost < lowest {
                    (lowest, best) = (cost, new);
                }
            }
        }
    }
    if lowest > start - 0.05 {
        return area;
    }
    let (scale, offset) = (DVec2::new(best[0], best[1]), DVec2::new(best[2], best[3]));
    let size = range / scale;
    let low = area.low - (pivot + offset - scale * pivot) * size;
    Area { low, high: low + size }
}

/// How much of each pixel a shape covers
struct Cover {
    values: Vec<f32>,
    size: [usize; 2],
}

impl Cover {
    /// Adds a triangle and returns the pixels it can touch. `opacity` belongs to the corners.
    fn triangle(&mut self, p: [DVec2; 3], opacity: [f32; 3]) -> Option<[usize; 4]> {
        const SAMPLES: [DVec2; 4] = [DVec2::new(0.13, 0.38), DVec2::new(0.62, 0.12), DVec2::new(0.88, 0.63), DVec2::new(0.37, 0.87)];
        let double = (p[1] - p[0]).perp_dot(p[2] - p[0]);
        let limit = DVec2::new(self.size[0] as f64, self.size[1] as f64);
        let low = p[0].min(p[1]).min(p[2]).floor().max(DVec2::ZERO);
        let high = p[0].max(p[1]).max(p[2]).ceil().min(limit);
        if !double.is_finite() || double.abs() < 1e-9 || low.x >= high.x || low.y >= high.y {
            return None;
        }
        let area = [low.x as usize, low.y as usize, high.x as usize, high.y as usize];
        for y in area[1]..area[3] {
            for x in area[0]..area[2] {
                let corner = DVec2::new(x as f64, y as f64);
                for s in SAMPLES {
                    let s = corner + s;
                    let b = (s - p[0]).perp_dot(p[2] - p[0]) / double;
                    let c = (p[1] - p[0]).perp_dot(s - p[0]) / double;
                    let a = 1.0 - b - c;
                    if a >= 0.0 && b >= 0.0 && c >= 0.0 {
                        self.values[y * self.size[0] + x] += (a as f32 * opacity[0] + b as f32 * opacity[1] + c as f32 * opacity[2]) / 4.0;
                    }
                }
            }
        }
        Some(area)
    }
}

type Paint<'a> = &'a mut dyn FnMut((usize, &Kind), f32);

fn draw(layer: &Layer, above: DAffine2, library: &Library, cover: &mut Cover, paint: Paint) {
    if !layer.visible {
        return;
    }
    let place = above * layer.transform.matrix();
    let Kind::Shape { shape, logo, .. } = &layer.kind else {
        layer.children().iter().for_each(|c| draw(c, place, library, cover, paint));
        return;
    };
    if let Some(picture) = logo.and_then(|id| library.logo(id)) {
        return draw_logo(&layer.kind, &picture, place, cover.size, paint);
    }
    let outline = library.outline(if logo.is_some() { 0 } else { *shape });
    let points: Vec<DVec2> = outline.vertices.iter().map(|v| place.transform_point2(DVec2::new(v[0].into(), v[1].into()))).collect();
    let mut touched: Option<[usize; 4]> = None;
    for t in &outline.triangles {
        let corners = t.map(|i| i as usize);
        if let Some(a) = cover.triangle(corners.map(|i| points[i]), corners.map(|i| outline.vertices[i][2])) {
            touched = Some(touched.map_or(a, |b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]));
        }
    }
    let Some(area) = touched else { return };
    for y in area[1]..area[3] {
        for x in area[0]..area[2] {
            let i = y * cover.size[0] + x;
            let share = std::mem::take(&mut cover.values[i]);
            if share > 0.0 {
                paint((i, &layer.kind), share.min(1.0));
            }
        }
    }
}

fn draw_logo(kind: &Kind, picture: &Picture, place: DAffine2, size: [usize; 2], paint: Paint) {
    let Kind::Shape { color, mask, .. } = kind else { return };
    let half = DVec2::from(picture.half());
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| place.transform_point2(half * DVec2::new(x, y)));
    let low = corners.into_iter().fold(DVec2::INFINITY, DVec2::min).max(DVec2::ZERO);
    let high = corners.into_iter().fold(DVec2::NEG_INFINITY, DVec2::max).ceil().min(DVec2::new(size[0] as f64, size[1] as f64));
    let back = place.inverse();
    if !back.is_finite() || low.x >= high.x || low.y >= high.y {
        return;
    }
    // Large pictures are drawn small: the mean of several places keeps them smooth.
    let pixels = DVec2::new(picture.size[0] as f64, picture.size[1] as f64) / (half * 2.0);
    let step = (back.matrix2.x_axis * pixels).length().max((back.matrix2.y_axis * pixels).length());
    let fine = (step.ceil() as usize).clamp(1, 4);
    let sample = |x: usize, y: usize| {
        let (mut sum, mut cover) = ([0.0f32; 3], 0.0f32);
        for i in 0..fine * fine {
            let inside = DVec2::new((i % fine) as f64 + 0.5, (i / fine) as f64 + 0.5) / fine as f64;
            let p = back.transform_point2(DVec2::new(x as f64, y as f64) + inside) / half;
            if p.abs().max_element() < 1.0 {
                let c = picture.at((p.x + 1.0) / 2.0, (1.0 - p.y) / 2.0).map(f32::from);
                (0..3).for_each(|k| sum[k] += c[k] * c[3]);
                cover += c[3];
            }
        }
        let color = sum.map(|v| if cover > 0.0 { (v / cover).round() as u8 } else { 0 });
        [color[0], color[1], color[2], (cover / (fine * fine) as f32).round() as u8]
    };
    for y in low.y as usize..high.y as usize {
        for x in low.x as usize..high.x as usize {
            let [r, g, b, a] = sample(x, y);
            if a > 0 {
                let kind = Kind::Shape { shape: 0, logo: None, color: [r, g, b, color[3]], mask: *mask };
                paint((y * size[0] + x, &kind), f32::from(a) / 255.0);
            }
        }
    }
}

/// Any part of the artwork as a picture: colors with opacity, from the top left
pub fn view(layers: &[Layer], library: &Library, low: DVec2, high: DVec2, size: [usize; 2], ground: [u8; 4]) -> Vec<u8> {
    let scale = DVec2::new(size[0] as f64, size[1] as f64) / (high - low);
    let to_pixels = DAffine2 { matrix2: DMat2::from_diagonal(DVec2::new(scale.x, -scale.y)), translation: DVec2::new(-low.x * scale.x, high.y * scale.y) };
    let ground = ground.map(f32::from);
    let mut pixels = vec![ground; size[0] * size[1]];
    let mut cover = Cover { values: vec![0.0; size[0] * size[1]], size };
    for layer in layers {
        draw(layer, to_pixels, library, &mut cover, &mut |at, share| {
            let Kind::Shape { color, mask, .. } = at.1 else { return };
            let new = if *mask { ground } else { [f32::from(color[0]), f32::from(color[1]), f32::from(color[2]), 255.0] };
            let share = share * f32::from(color[3]) / 255.0;
            (0..4).for_each(|c| pixels[at.0][c] += (new[c] - pixels[at.0][c]) * share);
        });
    }
    pixels.into_iter().flat_map(|p| p.map(|v| v.round() as u8)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box as long as a car
    fn body() -> (Vec<DVec3>, Vec<DVec3>, Vec<u32>) {
        let (mut positions, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
        for normal in [DVec3::X, DVec3::NEG_X, DVec3::Y, DVec3::NEG_Y, DVec3::Z, DVec3::NEG_Z] {
            let (u, v) = (normal.yzx(), normal.zxy());
            let first = positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                positions.push((normal + u * a + v * b) * DVec3::new(1.0, 0.7, 2.0) + DVec3::Y * 0.7);
                normals.push(normal);
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        }
        (positions, normals, indices)
    }
    use glam::Vec3Swizzles;

    fn part<'a>((positions, normals, indices): &'a (Vec<DVec3>, Vec<DVec3>, Vec<u32>)) -> Part<'a> {
        Part { positions, normals, indices, sides: BODY, measure: BODY, places: None }
    }

    /// Color of the car at a point of its surface
    fn color(sides: &Sides, part: Part, side: usize, layers: &[Layer], at: DVec3) -> [u8; 4] {
        let pieces = sides.place(std::slice::from_ref(&part), &Anchors::default()).remove(0);
        let (picture, size) = (sides.picture(side, layers, &Library::simple(), [1024, 512], Some([9, 9, 9])), DVec2::new(1024.0, 512.0));
        for piece in pieces.iter().filter(|p| p.side == side) {
            let [a, b, c] = piece.corners.map(|v| part.positions[v as usize]);
            let normal = (b - a).cross(c - a);
            let share = |p: DVec3, q: DVec3| (p - at).cross(q - at).dot(normal) / normal.length_squared();
            let (u, v, w) = (share(b, c), share(c, a), share(a, b));
            if u >= -1e-9 && v >= -1e-9 && w >= -1e-9 && (u + v + w - 1.0).abs() < 1e-6 {
                let p = (piece.places[0] * u + piece.places[1] * v + piece.places[2] * w) * size;
                let i = (p.y as usize * 1024 + p.x as usize) * 4;
                return picture[i..i + 4].try_into().unwrap();
            }
        }
        // No side covers it, so the car keeps its paint.
        [9, 9, 9, 255]
    }

    #[test]
    fn sides_are_seen_from_outside() {
        let body = body();
        let sides = Sides::guess(&[part(&body)]);
        // A square to the right and above the middle of every side
        let mut square = Layer::shape(101, [200, 0, 0, 255]);
        square.transform.position = DVec2::new(120.0, 100.0);
        square.transform.scale = DVec2::splat(0.5);
        for (side, at) in [
            (0, DVec3::new(-0.27, 0.92, 2.0)),
            (1, DVec3::new(0.27, 0.92, -2.0)),
            (2, DVec3::new(0.22, 1.4, -0.27)),
            (3, DVec3::new(-1.0, 0.92, -0.27)),
            (4, DVec3::new(1.0, 0.92, 0.27)),
        ] {
            assert_eq!(color(&sides, part(&body), side, &[square.clone()], at), [200, 0, 0, 255], "side {side}");
            let other = DVec3::new(-at.x, at.y, -at.z);
            let mirrored = if side <= 2 { DVec3::new(-at.x, at.y, at.z) } else { DVec3::new(at.x, at.y, other.z) };
            assert_eq!(color(&sides, part(&body), side, &[square.clone()], mirrored), [9, 9, 9, 255], "side {side}");
        }
    }

    #[test]
    fn files_of_the_car_decide() {
        // The side of the car lies 100 units beside the middle, in a picture smaller than the drawing area.
        let attribute = |side: &str, name: &str| {
            let values = [
                ("valid", "True"), ("xorigin", "0"), ("yorigin", "0"), ("left", "-300"), ("right", "500"), ("top", "-140"),
                ("bottom", "140"), ("xAxis", "-z"), ("yAxis", "+y"),
            ];
            values.iter().find(|v| side == "Left" && v.0 == name).map(|v| v.1.to_owned())
        };
        // Covers the back half only
        let (width, height) = (1600, 600);
        let coverage = (0..width * height).map(|i| if (900..1300).contains(&(i % width)) && (160..440).contains(&(i / width)) { 255 } else { 0 }).collect();
        let mask = Mask { width, height, coverage };
        let mut sides = Sides::read(attribute, |name| (name == "left").then(|| mask.clone()));
        assert_eq!((0..COUNT).map(|i| sides.has(i)).collect::<Vec<_>>(), [3].map(|n| (0..COUNT).map(|i| i == n).collect::<Vec<_>>())[0]);
        let body = body();
        let mut square = Layer::shape(101, [200, 0, 0, 255]);
        square.transform.scale = DVec2::splat(30.0);
        sides.exact = false; // without lining up, for exact places
        assert_eq!(color(&sides, part(&body), 3, &[square.clone()], DVec3::new(-1.0, 0.7, -1.0)), [200, 0, 0, 255]);
        assert_eq!(color(&sides, part(&body), 3, &[square], DVec3::new(-1.0, 0.7, 1.0)), [9, 9, 9, 255]);
        let hidden = sides.place(&[Part { sides: 1, ..part(&body) }], &Anchors::default());
        assert!(hidden[0].is_empty());
    }

    #[test]
    fn masks_line_the_car_up() {
        let body = body();
        let attribute = |side: &str, name: &str| {
            let values = [("valid", "true"), ("left", "-1000"), ("right", "1000"), ("top", "-350"), ("bottom", "350"), ("xAxis", "-z"), ("yAxis", "+y")];
            values.iter().find(|v| side == "Left" && v.0 == name).map(|v| v.1.to_owned())
        };
        // The picture shows the car 20 units further to the right and smaller.
        let coverage = (0..2048 * 1024).map(|i| if (74..2014).contains(&(i % 2048)) && (180..844).contains(&(i / 2048)) { 255 } else { 0 }).collect();
        let mask = Mask { width: 2048, height: 1024, coverage };
        let sides = Sides::read(attribute, |_| Some(mask.clone()));
        let part = part(&body);
        let area = sides.measure(std::slice::from_ref(&part), &Anchors::default())[3].unwrap();
        let new = line_up(3, sides.sides[3].as_ref().unwrap(), area, &[part], &Anchors::default());
        let at = |x: f64| -1000.0 + 2000.0 * (x - new.low.x) / (new.high.x - new.low.x);
        assert!((at(-2.0) + 950.0).abs() < 25.0 && (at(2.0) - 990.0).abs() < 25.0, "{} {}", at(-2.0), at(2.0));
    }

    #[test]
    fn masks_cut_down_to_the_paint() {
        let sides = Sides { sides: Default::default(), exact: false };
        let mut cut = Layer::shape(101, [0, 0, 0, 255]);
        cut.transform.scale = DVec2::splat(0.5);
        if let Kind::Shape { mask, .. } = &mut cut.kind {
            *mask = true;
        }
        let layers = [Layer::shape(101, [250, 100, 0, 255]), cut];
        for (paint, inside) in [(Some([1, 2, 3]), [1, 2, 3, 255]), (None, [250, 100, 0, 0])] {
            let picture = sides.picture(0, &layers, &Library::simple(), [2048, 1024], paint);
            let at = |x: usize, y: usize| <[u8; 4]>::try_from(&picture[(y * 2048 + x) * 4..][..4]).unwrap();
            assert_eq!((at(1024, 512), at(1024 + 50, 512)), (inside, [250, 100, 0, 255]));
        }
    }
}
