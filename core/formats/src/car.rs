//! A car in one simple form, whatever it came from. The files of every game are made from it.
//! The front looks along +z, the left side is at +x and y points up, all in meters.

use crate::{gtav::textures::scaled, geometry::Geometry, texture::Image};
use glam::{Vec2, Vec3};
use std::collections::{BTreeMap, HashMap};

/// Names of the wheels in the order of [`Car::places`]
pub const WHEELS: [&str; 4] = ["wheel_rf", "wheel_lf", "wheel_rr", "wheel_lr"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum Kind {
    /// Takes the color of the car
    Paint,
    Glass,
    Lamp,
    Chrome,
    Metal,
    Rubber,
    /// A picture under clear lacquer, such as a livery
    Coat,
    #[default]
    Plain,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint {
    pub name: String,
    pub color: [u8; 3],
    pub alpha: u8,
    /// Name of its picture among those of the car
    pub picture: Option<String>,
    pub kind: Kind,
}

#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// `chassis`, `door_lf`, `bonnet`, `boot`, `bump_front`, `wheel` and so on
    pub part: &'static str,
    /// Which wheel it belongs to
    pub wheel: usize,
    pub geometry: Geometry,
    pub paint: usize,
}

#[derive(Clone, Default)]
pub struct Car {
    pub title: String,
    pub pieces: Vec<Piece>,
    pub paints: Vec<Paint>,
    pub pictures: BTreeMap<String, Image>,
    /// Middle points of the wheels: right front, left front, right rear, left rear
    pub places: [Vec3; 4],
    /// The places come from wheels that were found.
    pub has_wheels: bool,
    pub radius: f32,
    pub low: Vec3,
    pub high: Vec3,
    pub notes: Vec<String>,
    /// How it drives; without it the values follow from the size.
    pub drive: Option<crate::games::drive::Drive>,
}

pub fn bounds<'a>(points: impl Iterator<Item = &'a Vec3>) -> (Vec3, Vec3) {
    points.fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)))
}

/// Several meshes as one
pub fn join<'a>(all: impl IntoIterator<Item = &'a Geometry>) -> Geometry {
    let mut out = Geometry { uvs: vec![Vec::new()], ..Geometry::default() };
    for g in all {
        let first = out.positions.len() as u32;
        let n = g.positions.len();
        out.positions.extend(&g.positions);
        out.normals.extend((0..n).map(|i| g.normals.get(i).copied().unwrap_or(Vec3::Y)));
        out.uvs[0].extend((0..n).map(|i| g.uvs.first().and_then(|u| u.get(i)).copied().unwrap_or(Vec2::ZERO)));
        out.indices.extend(g.indices.iter().map(|i| i + first));
    }
    out
}

/// Parts with `most` corners at most
pub fn split(g: &Geometry, most: usize) -> Vec<Geometry> {
    if g.positions.len() <= most {
        return vec![g.clone()];
    }
    let mut out = Vec::new();
    let mut known: HashMap<u32, u32> = HashMap::new();
    let mut now = Geometry::default();
    let empty = || Geometry { name: g.name.clone(), material: g.material.clone(), uvs: vec![Vec::new(); g.uvs.len()], ..Geometry::default() };
    now.clone_from(&empty());
    for t in g.indices.as_chunks::<3>().0 {
        if now.positions.len() + 3 > most {
            out.push(std::mem::replace(&mut now, empty()));
            known.clear();
        }
        for v in t {
            let i = *known.entry(*v).or_insert_with(|| {
                let v = *v as usize;
                now.positions.push(g.positions[v]);
                now.normals.extend(g.normals.get(v));
                now.uvs.iter_mut().zip(&g.uvs).for_each(|(a, b)| a.extend(b.get(v)));
                now.positions.len() as u32 - 1
            });
            now.indices.push(i);
        }
    }
    if !now.indices.is_empty() {
        out.push(now);
    }
    out
}

/// How much a missing triangle shows: paint is large and smooth, and the spokes of rims are thin
pub fn weight(kind: Kind, wheel: bool) -> f32 {
    match kind {
        Kind::Paint | Kind::Coat => 4.0,
        Kind::Rubber => 1.0,
        _ if wheel => 3.0,
        _ => 1.0,
    }
}

/// Share of its triangles each piece keeps, so that `most` are left. Pieces are given by triangles and weight.
pub fn shares(pieces: &[(usize, f32)], most: usize) -> Vec<f32> {
    let left = |s: f32| pieces.iter().map(|p| p.0 as f32 * (s * p.1).min(1.0)).sum::<f32>();
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if left(middle) > most as f32 { high = middle } else { low = middle }
    }
    pieces.iter().map(|p| (high * p.1).min(1.0)).collect()
}

impl Car {
    pub fn triangles(&self) -> usize {
        self.pieces.iter().map(|p| p.geometry.indices.len() / 3).sum()
    }
    pub fn wheelbase(&self) -> f32 {
        (self.places[0].z + self.places[1].z - self.places[2].z - self.places[3].z).abs() / 2.0
    }
    /// Name of the part a piece belongs to, with the side for wheels
    pub fn part_name(piece: &Piece) -> &'static str {
        if piece.part == "wheel" { WHEELS[piece.wheel.min(3)] } else { piece.part }
    }
    /// One mesh for each part and paint
    pub fn meshes(&self) -> BTreeMap<(&'static str, usize), Geometry> {
        let mut all: BTreeMap<_, Vec<&Geometry>> = BTreeMap::new();
        for p in &self.pieces {
            all.entry((Self::part_name(p), p.paint)).or_default().push(&p.geometry);
        }
        all.into_iter().map(|(k, list)| (k, join(list))).collect()
    }
}

#[derive(Clone, Copy, Debug)]
enum Spot {
    Color(Vec2),
    /// Corner and size
    Picture(Vec2, Vec2),
}

/// Many colors and pictures in one, for games whose models can hold only a few materials
pub struct Atlas {
    pub image: Image,
    spots: HashMap<usize, Spot>,
    /// Pictures that repeat are left out; their mean color stands for them.
    pub flattened: usize,
}

fn mean(image: &Image) -> [u8; 3] {
    let step = (image.rgba.len() / 4 / 4096).max(1);
    let (mut sum, mut n) = ([0u64; 3], 0);
    for p in image.rgba.as_chunks::<4>().0.iter().step_by(step) {
        (0..3).for_each(|i| sum[i] += u64::from(p[i]));
        n += 1;
    }
    sum.map(|s| (s / n.max(1)) as u8)
}

/// How far the places of a triangle on its picture are apart, and the whole number they start at
fn span(uv: [Vec2; 3]) -> (Vec2, Vec2) {
    let (low, high) = (uv[0].min(uv[1]).min(uv[2]), uv[0].max(uv[1]).max(uv[2]));
    ((low + 1e-4).floor(), high - low)
}

impl Atlas {
    /// `size` is the side of the picture, a power of two.
    pub fn new(car: &Car, paints: &[usize], size: u32) -> Self {
        const SWATCH: u32 = 16;
        const EDGE: u32 = 4;
        let mut image = Image { width: size, height: size, rgba: [128, 128, 128, 255].repeat((size * size) as usize) };
        let (mut spots, mut flattened) = (HashMap::new(), 0);
        let mut pictures: Vec<(usize, &Image)> = Vec::new();
        let mut colors: Vec<(usize, [u8; 3])> = Vec::new();
        for &i in paints {
            let paint = &car.paints[i];
            let Some(picture) = paint.picture.as_ref().and_then(|p| car.pictures.get(p)) else {
                colors.push((i, paint.color));
                continue;
            };
            let (mut all, mut far) = (0usize, 0usize);
            for g in car.pieces.iter().filter(|p| p.paint == i).map(|p| &p.geometry) {
                let Some(uvs) = g.uvs.first().filter(|u| u.len() == g.positions.len()) else { continue };
                all += g.indices.len() / 3;
                far += g.indices.as_chunks::<3>().0.iter().filter(|t| span(t.map(|v| uvs[v as usize])).1.max_element() > 1.01).count();
            }
            if all == 0 || far * 5 > all {
                flattened += 1;
                let m = mean(picture);
                colors.push((i, std::array::from_fn(|k| (u32::from(m[k]) * u32::from(paint.color[k]) / 255) as u8)));
            } else {
                pictures.push((i, picture));
            }
        }
        let across = (size / SWATCH) as usize;
        let rows = colors.len().div_ceil(across) as u32 * SWATCH;
        for (n, (i, color)) in colors.iter().enumerate() {
            let (x, y) = ((n % across) as u32 * SWATCH, (n / across) as u32 * SWATCH);
            if y + SWATCH > size {
                break;
            }
            for py in y..y + SWATCH {
                for px in x..x + SWATCH {
                    let at = ((py * size + px) * 4) as usize;
                    image.rgba[at..at + 3].copy_from_slice(color);
                }
            }
            spots.insert(*i, Spot::Color(Vec2::new((x + SWATCH / 2) as f32, (y + SWATCH / 2) as f32) / size as f32));
        }
        // Smaller and smaller until all of them fit
        let mut most = size / 2;
        let packed = loop {
            let mut list: Vec<(usize, &Image, u32, u32)> = pictures
                .iter()
                .map(|(i, p)| {
                    let f = (most as f32 / p.width.max(p.height) as f32).min(1.0);
                    (*i, *p, ((p.width as f32 * f) as u32).max(4), ((p.height as f32 * f) as u32).max(4))
                })
                .collect();
            list.sort_by_key(|l| std::cmp::Reverse(l.3));
            let (mut x, mut y, mut row, mut out, mut fits) = (0, rows, 0, Vec::new(), true);
            for (i, p, w, h) in list {
                if x + w + 2 * EDGE > size {
                    (x, y, row) = (0, y + row, 0);
                }
                if y + h + 2 * EDGE > size {
                    fits = false;
                    break;
                }
                out.push((i, p, w, h, x + EDGE, y + EDGE));
                x += w + 2 * EDGE;
                row = row.max(h + 2 * EDGE);
            }
            if fits || most <= 8 {
                break out;
            }
            most /= 2;
        };
        for (i, picture, w, h, x, y) in packed {
            let small = scaled(picture, w, h);
            let tint = car.paints[i].color;
            for py in 0..h + 2 * EDGE {
                for px in 0..w + 2 * EDGE {
                    let (sx, sy) = (px.saturating_sub(EDGE).min(w - 1), py.saturating_sub(EDGE).min(h - 1));
                    let from = ((sy * w + sx) * 4) as usize;
                    let at = (((y - EDGE + py) * size + x - EDGE + px) * 4) as usize;
                    (0..3).for_each(|k| image.rgba[at + k] = (u32::from(small.rgba[from + k]) * u32::from(tint[k]) / 255) as u8);
                    image.rgba[at + 3] = small.rgba[from + 3];
                }
            }
            spots.insert(i, Spot::Picture(Vec2::new(x as f32, y as f32) / size as f32, Vec2::new(w as f32, h as f32) / size as f32));
        }
        Self { image, spots, flattened }
    }

    /// A mesh with its places moved into the common picture. V points up, before and after.
    pub fn place(&self, paint: usize, g: &Geometry) -> Geometry {
        let n = g.positions.len();
        let spot = self.spots.get(&paint).copied().unwrap_or(Spot::Color(Vec2::splat(0.001)));
        let uvs = g.uvs.first().filter(|u| u.len() == n);
        let (Spot::Picture(corner, size), Some(uvs)) = (spot, uvs) else {
            let at = match spot { Spot::Color(c) => c, Spot::Picture(c, s) => c + s / 2.0 };
            return Geometry { uvs: vec![vec![Vec2::new(at.x, 1.0 - at.y); n]], tangents: Vec::new(), tangent_sets: Vec::new(), ..g.clone() };
        };
        let mut out = Geometry { name: g.name.clone(), material: g.material.clone(), uvs: vec![Vec::new()], ..Geometry::default() };
        let mut known: HashMap<(u32, i32, i32), u32> = HashMap::new();
        for t in g.indices.as_chunks::<3>().0 {
            let start = span(t.map(|v| uvs[v as usize])).0;
            for v in t {
                let i = *known.entry((*v, start.x as i32, start.y as i32)).or_insert_with(|| {
                    let k = *v as usize;
                    let uv = (uvs[k] - start).clamp(Vec2::ZERO, Vec2::ONE);
                    let at = corner + Vec2::new(uv.x, 1.0 - uv.y) * size;
                    out.positions.push(g.positions[k]);
                    out.normals.push(g.normals.get(k).copied().unwrap_or(Vec3::Y));
                    out.uvs[0].push(Vec2::new(at.x, 1.0 - at.y));
                    out.positions.len() as u32 - 1
                });
                out.indices.push(i);
            }
        }
        out
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn cube(low: Vec3, high: Vec3) -> Geometry {
        let mut g = Geometry { uvs: vec![Vec::new()], ..Geometry::default() };
        for (axis, side) in (0..3).flat_map(|a| [(a, 0.0f32), (a, 1.0)]) {
            let first = g.positions.len() as u32;
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let mut p = Vec3::ZERO;
                (p[axis], p[u], p[v]) = (side, a, b);
                g.positions.push(low + p * (high - low));
                let mut n = Vec3::ZERO;
                n[axis] = side * 2.0 - 1.0;
                g.normals.push(n);
                g.uvs[0].push(Vec2::new(a, b));
            }
            let order = if side > 0.5 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
            g.indices.extend(order.map(|i| first + i));
        }
        g
    }

    /// A car of boxes: painted body, window, door, seat with a picture and four wheels
    pub fn sample() -> Car {
        let places = [Vec3::new(-0.8, 0.35, 1.3), Vec3::new(0.8, 0.35, 1.3), Vec3::new(-0.8, 0.35, -1.3), Vec3::new(0.8, 0.35, -1.3)];
        let mut pieces = vec![
            Piece { part: "chassis", paint: 0, geometry: cube(Vec3::new(-0.9, 0.2, -2.2), Vec3::new(0.9, 0.9, 2.2)), ..Piece::default() },
            Piece { part: "chassis", paint: 1, geometry: cube(Vec3::new(-0.7, 0.9, -1.0), Vec3::new(0.7, 1.4, 0.8)), ..Piece::default() },
            Piece { part: "door_lf", paint: 0, geometry: cube(Vec3::new(0.9, 0.3, -0.5), Vec3::new(0.95, 0.9, 0.6)), ..Piece::default() },
            Piece { part: "chassis", paint: 2, geometry: cube(Vec3::new(0.2, 0.5, -0.4), Vec3::new(0.6, 1.0, 0.0)), ..Piece::default() },
        ];
        for (wheel, p) in places.iter().enumerate() {
            pieces.push(Piece { part: "wheel", wheel, paint: 3, geometry: cube(*p - Vec3::new(0.1, 0.35, 0.35), *p + Vec3::new(0.1, 0.35, 0.35)) });
        }
        let paint = |name: &str, color, alpha, picture: Option<&str>, kind| Paint { name: name.into(), color, alpha, picture: picture.map(str::to_owned), kind };
        Car {
            title: "sample".into(),
            pieces,
            paints: vec![paint("paint", [180, 20, 20], 255, None, Kind::Paint), paint("glass", [30, 30, 30], 100, None, Kind::Glass), paint("seat", [255; 3], 255, Some("leather"), Kind::Plain), paint("tire", [20; 3], 255, None, Kind::Rubber)],
            pictures: BTreeMap::from([("leather".into(), Image { width: 8, height: 8, rgba: [90, 60, 30, 255].repeat(64) })]),
            places,
            has_wheels: true,
            radius: 0.35,
            low: Vec3::new(-0.95, 0.0, -2.2),
            high: Vec3::new(0.95, 1.4, 2.2),
            notes: Vec::new(), drive: None,
        }
    }

    #[test]
    fn paint_keeps_more_triangles() {
        let s = shares(&[(1000, 3.0), (9000, 1.0)], 4000);
        assert!((s[0] - 1.0).abs() < 1e-3 && (s[1] - 1.0 / 3.0).abs() < 0.01, "{s:?}");
        assert_eq!(shares(&[(10, 1.0)], 100), [1.0]);
    }

    #[test]
    fn colors_and_pictures_share_one_texture() {
        let car = sample();
        let atlas = Atlas::new(&car, &[2, 3], 256);
        let at = |g: &Geometry, i: usize| {
            let uv = g.uvs[0][i];
            let p = ((((1.0 - uv.y) * 256.0) as usize).min(255) * 256 + ((uv.x * 256.0) as usize).min(255)) * 4;
            [atlas.image.rgba[p], atlas.image.rgba[p + 1], atlas.image.rgba[p + 2]]
        };
        let seat = atlas.place(2, &car.pieces[3].geometry);
        assert!((0..seat.positions.len()).all(|i| at(&seat, i) == [90, 60, 30]));
        let tire = atlas.place(3, &car.pieces[4].geometry);
        assert!((0..tire.positions.len()).all(|i| at(&tire, i) == [20; 3]));
        // The same place one picture further is the same place.
        let mut far = car.pieces[3].geometry.clone();
        far.uvs[0].iter_mut().for_each(|u| *u += Vec2::new(3.0, -2.0));
        assert!(atlas.place(2, &far).uvs[0].iter().zip(&seat.uvs[0]).all(|(a, b)| a.distance(*b) < 1e-4));
        assert_eq!(car.meshes().len(), 8);
        let parts = split(&car.pieces[0].geometry, 9);
        assert!(parts.len() > 2 && parts.iter().all(|p| p.positions.len() <= 9));
        assert_eq!(parts.iter().map(|p| p.indices.len()).sum::<usize>(), 36);
    }
}
