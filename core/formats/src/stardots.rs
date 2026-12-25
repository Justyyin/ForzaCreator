//! Star dots: small raised dots over a surface, as a model of its own. Good for a starlight roof or a logo.

use crate::geometry::{Geometry, any_perpendicular};
use glam::{Vec2, Vec3};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Down,
    Up,
    Any,
}
pub const SIDES: [(Side, &str); 3] = [(Side::Down, "Down"), (Side::Up, "Up"), (Side::Any, "Any")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Stars,
    Logo,
    Both,
}
pub const PATTERNS: [(Pattern, &str); 3] = [(Pattern::Stars, "Stars"), (Pattern::Logo, "Logo"), (Pattern::Both, "Both")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Fill,
    Outline,
    Both,
}
pub const STYLES: [(Style, &str); 3] = [(Style::Fill, "Fill"), (Style::Outline, "Outline"), (Style::Both, "Both")];

/// All lengths in metres
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub side: Side,
    /// The dots belong on the back of the faces.
    pub flip: bool,
    pub edge: f32,
    pub pattern: Pattern,
    pub seed: u64,
    pub stars: usize,
    pub star_size: f32,
    /// 0: all stars have one size, 1: many small and a few big ones
    pub mix: f32,
    pub star_colors: Vec<Vec3>,
    pub style: Style,
    pub dot: f32,
    /// Free space between two dots
    pub space: f32,
    pub outline: f32,
    pub width: f32,
    /// To the right and to the front
    pub shift: Vec2,
    pub turn: f32,
    pub mirror: bool,
    pub picture_colors: bool,
    pub logo_color: Vec3,
    pub invert: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            side: Side::Down,
            flip: false,
            edge: 0.03,
            pattern: Pattern::Stars,
            seed: 1,
            stars: 600,
            star_size: 0.003,
            mix: 0.5,
            star_colors: vec![Vec3::ONE],
            style: Style::Fill,
            dot: 0.003,
            space: 0.004,
            outline: 0.004,
            width: 0.5,
            shift: Vec2::ZERO,
            turn: 0.0,
            mirror: false,
            picture_colors: false,
            logo_color: Vec3::ONE,
            invert: false,
        }
    }
}

/// Most dots of one model, so that it stays usable in the game
pub const MOST: usize = 20_000;
const LOGO_COLORS: usize = 6;

/// A picture as RGBA; the first row is the top.
#[derive(Debug, Clone, Default)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub at: Vec3,
    pub normal: Vec3,
    pub size: f32,
    /// Number of the material
    pub material: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dots {
    pub list: Vec<Dot>,
    /// Name and color as shown on the screen
    pub materials: Vec<(String, Vec3)>,
}

/// Metres for one unit of a file, guessed from its size: a car part is between a few centimetres and some metres long.
pub fn guess_unit(objects: &[Geometry]) -> f32 {
    let longest = objects.iter().map(|g| g.bounds()).map(|(a, b)| (b - a).max_element()).fold(0.0, f32::max);
    if longest > 700.0 { 0.001 } else if longest > 10.0 { 0.01 } else { 1.0 }
}

pub fn triangles(objects: &[Geometry]) -> Vec<[Vec3; 3]> {
    let all = objects.iter().flat_map(|g| g.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| g.positions[i as usize])));
    all.collect()
}

/// Small random numbers that are the same on every computer (SplitMix64)
struct Random(u64);
impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Points in cells, to find neighbours quickly
struct Cells {
    size: f32,
    map: HashMap<[i32; 3], Vec<Vec3>>,
}
impl Cells {
    fn new(size: f32) -> Self {
        Self { size: size.max(1e-5), map: HashMap::new() }
    }
    fn key(&self, p: Vec3) -> [i32; 3] {
        (p / self.size).floor().to_array().map(|v| v as i32)
    }
    fn add(&mut self, p: Vec3) {
        self.map.entry(self.key(p)).or_default().push(p);
    }
    /// `distance` must not be larger than a cell.
    fn near(&self, p: Vec3, distance: f32) -> bool {
        let [x, y, z] = self.key(p);
        let around = (-1..=1).flat_map(|a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| [x + a, y + b, z + c])));
        around.filter_map(|k| self.map.get(&k)).flatten().any(|o| o.distance_squared(p) < distance * distance)
    }
}

/// Triangles that take dots, with the direction the dots face
fn chosen(surface: &[[Vec3; 3]], s: &Settings) -> Vec<([Vec3; 3], Vec3)> {
    let facing = |t: &[Vec3; 3]| {
        let n = (t[1] - t[0]).cross(t[2] - t[0]).try_normalize()?;
        let n = if s.flip { -n } else { n };
        let good = match s.side {
            Side::Down => n.y < -0.25,
            Side::Up => n.y > 0.25,
            Side::Any => true,
        };
        good.then_some((*t, n))
    };
    surface.iter().filter_map(facing).collect()
}

/// Points along the border of the triangles
fn border(faces: &[([Vec3; 3], Vec3)], distance: f32) -> Cells {
    let mut cells = Cells::new(distance);
    if distance <= 0.0 {
        return cells;
    }
    let key = |p: Vec3| p.to_array().map(|v| (v * 20_000.0).round() as i32);
    let mut edges = HashMap::new();
    for (t, _) in faces {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (ka, kb) = (key(a), key(b));
            edges.entry(if ka < kb { (ka, kb) } else { (kb, ka) }).or_insert((a, b, 0)).2 += 1;
        }
    }
    for (a, b, _) in edges.into_values().filter(|e| e.2 == 1) {
        let steps = (a.distance(b) / (distance * 0.3)).ceil().clamp(1.0, 5000.0) as usize;
        (0..=steps).for_each(|i| cells.add(a.lerp(b, i as f32 / steps as f32)));
    }
    cells
}

/// Where the picture is laid onto the surface: seen from the side the dots face
struct Plane {
    origin: Vec3,
    right: Vec3,
    up: Vec3,
    normal: Vec3,
    /// Faces by place in the plane
    bins: HashMap<[i32; 2], Vec<usize>>,
    bin: f32,
}

impl Plane {
    fn new(faces: &[([Vec3; 3], Vec3)], side: Side) -> Self {
        let normal = match side {
            Side::Down => Vec3::NEG_Y,
            Side::Up => Vec3::Y,
            Side::Any => {
                let sum: Vec3 = faces.iter().map(|(t, n)| *n * (t[1] - t[0]).cross(t[2] - t[0]).length()).sum();
                sum.normalize_or(Vec3::Y)
            }
        };
        // The front of the car is the top of the picture on roofs and floors.
        let up = if normal.y.abs() > 0.7 { Vec3::Z } else { Vec3::Y };
        // The games count in a left-handed system.
        let right = up.cross(-normal).normalize();
        let up = (-normal).cross(right).normalize();
        let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        faces.iter().flat_map(|f| f.0).for_each(|p| (low, high) = (low.min(p), high.max(p)));
        let mut plane = Self { origin: (low + high) / 2.0, right, up, normal, bins: HashMap::new(), bin: ((high - low).max_element() / 100.0).max(1e-4) };
        for (i, (t, n)) in faces.iter().enumerate() {
            if n.dot(normal) < 0.05 {
                continue;
            }
            let p = t.map(|p| plane.flat(p));
            let (low, high) = (p[0].min(p[1]).min(p[2]) / plane.bin, p[0].max(p[1]).max(p[2]) / plane.bin);
            for x in low.x.floor() as i32..=high.x.floor() as i32 {
                for y in low.y.floor() as i32..=high.y.floor() as i32 {
                    plane.bins.entry([x, y]).or_default().push(i);
                }
            }
        }
        plane
    }

    fn flat(&self, p: Vec3) -> Vec2 {
        Vec2::new((p - self.origin).dot(self.right), (p - self.origin).dot(self.up))
    }

    /// The surface closest to the viewer at a place of the plane
    fn lift(&self, faces: &[([Vec3; 3], Vec3)], p: Vec2) -> Option<(Vec3, Vec3)> {
        let bin = self.bins.get(&(p / self.bin).floor().to_array().map(|v| v as i32))?;
        let hits = bin.iter().filter_map(|i| {
            let (t, n) = &faces[*i];
            let [a, b, c] = t.map(|p| self.flat(p));
            let area = (b - a).perp_dot(c - a);
            let (u, v) = ((p - a).perp_dot(c - a) / area, (b - a).perp_dot(p - a) / area);
            (area.abs() > 1e-14 && u >= -1e-5 && v >= -1e-5 && u + v <= 1.0 + 1e-5).then(|| (t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v, *n))
        });
        hits.max_by(|a, b| a.0.dot(self.normal).total_cmp(&b.0.dot(self.normal)))
    }
}

/// Which pixels of a picture belong to the logo
struct Logo {
    width: usize,
    height: usize,
    /// Number of the color for each pixel of the logo
    pixels: Vec<Option<usize>>,
    /// Distance to the outside in pixels
    depth: Vec<f32>,
    colors: Vec<Vec3>,
}

impl Logo {
    fn new(picture: &Picture, s: &Settings) -> Option<Self> {
        let (width, height) = (picture.width, picture.height);
        let pixels = picture.rgba.as_chunks::<4>().0;
        if width == 0 || pixels.len() != width * height {
            return None;
        }
        let clear = pixels.iter().filter(|p| p[3] < 128).count() * 200 > pixels.len();
        let solid = |p: &[u8; 4]| {
            let light = 0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]);
            (if clear { p[3] > 127 } else { light < 128.0 }) != s.invert
        };
        let mask: Vec<bool> = pixels.iter().map(solid).collect();
        let color = |p: &[u8; 4]| Vec3::new(p[0].into(), p[1].into(), p[2].into()) / 255.0;
        let used: Vec<Vec3> = pixels.iter().zip(&mask).filter(|p| *p.1).map(|p| color(p.0)).collect();
        if used.is_empty() {
            return None;
        }
        let colors = if s.picture_colors { main_colors(&used) } else { vec![s.logo_color] };
        let number = |(p, on): (&[u8; 4], &bool)| on.then(|| nearest(color(p), &colors));
        let numbers = pixels.iter().zip(&mask).map(number).collect();
        // Distances in two passes, over the picture and back
        let mut depth: Vec<f32> = mask.iter().map(|on| if *on { 1e9 } else { 0.0 }).collect();
        let look = |depth: &[f32], x: i32, y: i32, step: &[(i32, i32, f32)]| {
            let outside = |x: i32, y: i32| x < 0 || y < 0 || x >= width as i32 || y >= height as i32;
            let each = step.iter().map(|(dx, dy, d)| if outside(x + dx, y + dy) { *d } else { depth[(y + dy) as usize * width + (x + dx) as usize] + d });
            each.fold(depth[y as usize * width + x as usize], f32::min)
        };
        let diagonal = std::f32::consts::SQRT_2;
        let before = [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, diagonal), (1, -1, diagonal)];
        let after = [(1, 0, 1.0), (0, 1, 1.0), (1, 1, diagonal), (-1, 1, diagonal)];
        for i in 0..mask.len() {
            depth[i] = look(&depth, (i % width) as i32, (i / width) as i32, &before);
        }
        for i in (0..mask.len()).rev() {
            depth[i] = look(&depth, (i % width) as i32, (i / width) as i32, &after);
        }
        Some(Self { width, height, pixels: numbers, depth, colors })
    }

    fn at(&self, x: f32, y: f32) -> Option<usize> {
        let inside = x >= 0.0 && y >= 0.0 && x < self.width as f32 && y < self.height as f32;
        inside.then(|| self.pixels[y as usize * self.width + x as usize])?
    }
}

fn nearest(c: Vec3, colors: &[Vec3]) -> usize {
    (0..colors.len()).min_by(|a, b| c.distance_squared(colors[*a]).total_cmp(&c.distance_squared(colors[*b]))).unwrap_or(0)
}

/// The colors that matter in a logo. Soft edges between two of them do not count as a color.
fn main_colors(pixels: &[Vec3]) -> Vec<Vec3> {
    let step = pixels.len().div_ceil(20_000);
    let sample: Vec<Vec3> = pixels.iter().step_by(step).copied().collect();
    let mut colors = vec![sample[0]];
    while colors.len() < LOGO_COLORS {
        let far = |p: &Vec3| p.distance(colors[nearest(*p, &colors)]);
        let Some(next) = sample.iter().copied().max_by(|a, b| far(a).total_cmp(&far(b))).filter(|p| far(p) > 0.18) else { break };
        colors.push(next);
    }
    let mut counts = vec![0; colors.len()];
    for _ in 0..8 {
        let mut sums = vec![Vec3::ZERO; colors.len()];
        counts = vec![0; colors.len()];
        for p in &sample {
            let i = nearest(*p, &colors);
            sums[i] += *p;
            counts[i] += 1;
        }
        (0..colors.len()).filter(|i| counts[*i] > 0).for_each(|i| colors[i] = sums[i] / counts[i] as f32);
    }
    let least = sample.len() / 50;
    let kept: Vec<Vec3> = colors.iter().zip(&counts).filter(|c| *c.1 > least).map(|c| *c.0).collect();
    if kept.is_empty() { colors } else { kept }
}

/// Spreads the dots over triangles given in metres.
pub fn place(surface: &[[Vec3; 3]], s: &Settings, picture: Option<&Picture>) -> Dots {
    let faces = chosen(surface, s);
    let mut dots = Dots::default();
    if faces.is_empty() {
        return dots;
    }
    let edge = border(&faces, s.edge);
    let mut logo_cells = Cells::new((s.dot + s.space).max(s.star_size * 2.0));
    let logo = picture.filter(|_| s.pattern != Pattern::Stars).and_then(|p| Logo::new(p, s));
    let plane = logo.as_ref().map(|_| Plane::new(&faces, s.side));
    // From the plane to the pixels of the picture
    let pixel = |logo: &Logo, p: Vec2| {
        let mut p = Vec2::from_angle(-s.turn.to_radians()).rotate(p - s.shift);
        if s.mirror {
            p.x = -p.x;
        }
        let scale = logo.width as f32 / s.width.max(1e-4);
        Vec2::new(p.x * scale + logo.width as f32 / 2.0, logo.height as f32 / 2.0 - p.y * scale)
    };
    if let (Some(logo), Some(plane)) = (&logo, &plane) {
        for (i, color) in logo.colors.iter().enumerate() {
            let name = if s.picture_colors { format!("StarDots_Logo_{}", i + 1) } else { "StarDots_Logo".into() };
            dots.materials.push((name, *color));
        }
        let pitch = (s.dot + s.space).max(1e-4);
        let scale = s.width.max(1e-4) / logo.width as f32;
        let mut put = |p: Vec2, material: usize, apart: f32| {
            let Some((at, normal)) = plane.lift(&faces, p) else { return };
            if dots.list.len() < MOST && !logo_cells.near(at, apart) && !(s.edge > 0.0 && edge.near(at, s.edge)) {
                logo_cells.add(at);
                dots.list.push(Dot { at, normal, size: s.dot, material });
            }
        };
        if s.style != Style::Fill {
            // From the contour inwards, so that the edge of the logo stays sharp
            let reach = (s.outline / scale).max(1.0);
            let mut band: Vec<usize> = (0..logo.pixels.len()).filter(|i| logo.pixels[*i].is_some() && logo.depth[*i] <= reach).collect();
            band.sort_by(|a, b| (logo.depth[*a] as u32).cmp(&(logo.depth[*b] as u32)));
            for i in band {
                let mut p = Vec2::new((i % logo.width) as f32 + 0.5 - logo.width as f32 / 2.0, logo.height as f32 / 2.0 - (i / logo.width) as f32 - 0.5) * scale;
                if s.mirror {
                    p.x = -p.x;
                }
                put(Vec2::from_angle(s.turn.to_radians()).rotate(p) + s.shift, logo.pixels[i].unwrap_or(0), pitch * 0.98);
            }
        }
        if s.style != Style::Outline {
            let row = pitch * 0.866;
            let half = Vec2::new(s.width, s.width * logo.height as f32 / logo.width as f32) / 2.0;
            let size = half.length();
            let steps = ((size / row) as i32).min(2000);
            for y in -steps..=steps {
                for x in -steps..=steps {
                    let p = s.shift + Vec2::new((x as f32 + (y & 1) as f32 * 0.5) * pitch, y as f32 * row);
                    let q = pixel(logo, p);
                    if let Some(material) = logo.at(q.x, q.y) {
                        put(p, material, pitch * 0.8);
                    }
                }
            }
        }
    }
    if s.pattern != Pattern::Logo && !s.star_colors.is_empty() {
        let first = dots.materials.len();
        let names = s.star_colors.iter().enumerate().map(|(i, c)| (format!("StarDots_Stars_{}", i + 1), *c));
        dots.materials.extend(names);
        let mut sum = 0.0;
        let areas: Vec<f32> = faces.iter().map(|(t, _)| { sum += (t[1] - t[0]).cross(t[2] - t[0]).length(); sum }).collect();
        let mut random = Random(s.seed.wrapping_mul(0x5851_F42D_4C95_7F2D));
        let mut stars = Cells::new(s.star_size * 2.5);
        let mut left = s.stars.min(MOST);
        for _ in 0..s.stars.min(MOST) * 20 {
            if left == 0 || dots.list.len() >= MOST {
                break;
            }
            let (t, normal) = &faces[areas.partition_point(|a| *a < random.next() * sum).min(faces.len() - 1)];
            let (mut u, mut v) = (random.next(), random.next());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let at = t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v;
            // Many small ones and a few big ones
            let size = s.star_size * (1.0 + s.mix * (random.next().powi(3) * 1.5 - 0.5));
            let color = ((random.next() * s.star_colors.len() as f32) as usize).min(s.star_colors.len() - 1);
            let on_logo = logo.as_ref().zip(plane.as_ref()).is_some_and(|(logo, plane)| {
                let q = pixel(logo, plane.flat(at));
                logo.at(q.x, q.y).is_some() || logo_cells.near(at, s.dot + s.space)
            });
            if on_logo || s.edge > 0.0 && edge.near(at, s.edge) || stars.near(at, s.star_size * 1.6) {
                continue;
            }
            stars.add(at);
            dots.list.push(Dot { at, normal: *normal, size, material: first + color });
            left -= 1;
        }
    }
    dots
}

/// The dots as flat domes, one object for each material
pub fn geometry(dots: &Dots) -> Vec<Geometry> {
    const CORNERS: u32 = 8;
    let objects = dots.materials.iter().enumerate().map(|(material, (name, _))| {
        let mut g = Geometry { name: name.clone(), material: name.clone(), uvs: vec![Vec::new()], ..Geometry::default() };
        for dot in dots.list.iter().filter(|d| d.material == material) {
            let x = any_perpendicular(dot.normal);
            let y = dot.normal.cross(x);
            let radius = dot.size / 2.0;
            let first = g.positions.len() as u32;
            // A hair above the surface, so that both do not flicker
            let base = dot.at + dot.normal * (radius * 0.12).max(0.0002);
            g.positions.push(base + dot.normal * radius * 0.45);
            g.normals.push(dot.normal);
            g.uvs[0].push(Vec2::splat(0.5));
            for i in 0..CORNERS {
                let (sin, cos) = (i as f32 / CORNERS as f32 * std::f32::consts::TAU).sin_cos();
                let out = x * cos + y * sin;
                g.positions.push(base + out * radius);
                g.normals.push((out + dot.normal * 0.6).normalize());
                g.uvs[0].push(Vec2::new(cos, sin) * 0.5 + 0.5);
                g.indices.extend([first, first + 1 + i, first + 1 + (i + 1) % CORNERS]);
            }
        }
        g
    });
    objects.filter(|g| !g.indices.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A roof of 1.2 x 1.6 m, seen from below, and its outer skin
    fn roof() -> Vec<[Vec3; 3]> {
        let c = |x: f32, y: f32, z: f32| Vec3::new(x * 0.6, y, z * 0.8);
        let side = |y: f32, up: bool| {
            let q = [c(-1.0, y, -1.0), c(1.0, y, -1.0), c(1.0, y, 1.0), c(-1.0, y, 1.0)];
            let t = [[q[0], q[1], q[2]], [q[0], q[2], q[3]]];
            if up { t.map(|[a, b, c]| [a, c, b]) } else { t }
        };
        [side(1.2, false), side(1.25, true)].concat()
    }

    #[test]
    fn stars_stay_on_their_side_and_away_from_the_edge() {
        let s = Settings { star_colors: vec![Vec3::ONE, Vec3::X], ..Settings::default() };
        let dots = place(&roof(), &s, None);
        assert_eq!(dots.list.len(), 600);
        for d in &dots.list {
            assert!((d.at.y - 1.2).abs() < 1e-4 && d.normal.y < -0.99, "{d:?}");
            assert!(d.at.x.abs() < 0.575 && d.at.z.abs() < 0.775, "{d:?}");
        }
        assert_eq!(place(&roof(), &s, None), dots);
        assert_ne!(place(&roof(), &Settings { seed: 2, ..s.clone() }, None), dots);
        let up = place(&roof(), &Settings { side: Side::Up, ..s.clone() }, None);
        assert!(up.list.iter().all(|d| (d.at.y - 1.25).abs() < 1e-4));
        let flipped = place(&roof(), &Settings { flip: true, ..s }, None);
        assert!(flipped.list.iter().all(|d| (d.at.y - 1.25).abs() < 1e-4 && d.normal.y < 0.0));
        let objects = geometry(&dots);
        assert_eq!(objects.iter().map(|g| g.material.as_str()).collect::<Vec<_>>(), ["StarDots_Stars_1", "StarDots_Stars_2"]);
        assert_eq!(objects.iter().map(|g| g.indices.len()).sum::<usize>(), 600 * 24);
        // The faces look where the dots look.
        let g = &objects[0];
        for t in triangles(&objects[..1]) {
            assert!((t[1] - t[0]).cross(t[2] - t[0]).y < 0.0);
        }
        assert!(g.positions.iter().all(|p| p.y < 1.2));
    }

    #[test]
    fn logos_read_the_right_way_and_keep_their_colors() {
        // Red on the left, blue on the right, nothing in the lower half
        let mut rgba = Vec::new();
        for y in 0..64 {
            for x in 0..128 {
                rgba.extend(if y >= 32 { [0; 4] } else if x < 64 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
            }
        }
        let picture = Picture { width: 128, height: 64, rgba };
        let s = Settings { pattern: Pattern::Logo, picture_colors: true, width: 0.8, ..Settings::default() };
        let dots = place(&roof(), &s, Some(&picture));
        assert_eq!(dots.materials.len(), 2);
        let red = dots.materials.iter().position(|m| m.1.x > 0.9).unwrap();
        assert!(dots.list.len() > 2000, "{}", dots.list.len());
        for d in &dots.list {
            // Seen from below with the front of the car on top, +X is on the left.
            assert_eq!(d.material == red, d.at.x > 0.0, "{d:?}");
            assert!(d.at.z > -0.01 && d.at.z < 0.21);
        }
        let outline = place(&roof(), &Settings { style: Style::Outline, ..s.clone() }, Some(&picture));
        assert!(!outline.list.is_empty() && outline.list.len() < dots.list.len() / 4);
        let both = place(&roof(), &Settings { pattern: Pattern::Both, stars: 200, ..s }, Some(&picture));
        let stars = both.list.iter().filter(|d| d.material >= 2);
        assert_eq!(stars.clone().count(), 200);
        assert!(stars.into_iter().all(|d| d.at.x.abs() > 0.4 || d.at.z < 0.0 || d.at.z > 0.2));
    }

    #[test]
    fn units_are_guessed_from_the_size() {
        let g = |s: f32| vec![Geometry { positions: vec![Vec3::ZERO, Vec3::X * s, Vec3::Z], ..Geometry::default() }];
        assert_eq!([1.6, 160.0, 1600.0].map(|s| guess_unit(&g(s))), [1.0, 0.01, 0.001]);
    }
}
