//! The night sky of the game: stars, a Milky Way, a glow above the horizon, and fewer clouds, painted into the sky
//! pictures with their full brightness. And pictures that get sharper, larger, brighter or another color.

use crate::{
    Result, bc6, err,
    model::half,
    texture::{Image, Texture},
};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// A picture whose brightness has no upper end
#[derive(Clone, Debug, PartialEq)]
pub struct Bright {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Vec3>,
}

/// Runs over the rows of a picture on all processors.
fn rows<T: Send>(height: usize, work: impl Fn(usize) -> Vec<T> + Sync) -> Vec<T> {
    let parts = std::thread::available_parallelism().map_or(4, usize::from).min(height.max(1));
    let each = height.div_ceil(parts).max(1);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..parts).map(|p| {
            let work = &work;
            scope.spawn(move || (p * each..((p + 1) * each).min(height)).flat_map(work).collect::<Vec<T>>())
        }).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    })
}

fn to_half(v: f32) -> u16 {
    if v.is_nan() || v <= 0.0 {
        return 0;
    }
    let bits = v.min(65504.0).to_bits();
    let power = (bits >> 23) as i32 - 112;
    if power <= 0 {
        return (v * 16_777_216.0).round() as u16;
    }
    (((power as u32) << 10) | ((bits >> 13) & 0x3FF)) as u16
}

impl Bright {
    /// The largest picture of a texture with BC6H or 16 bit numbers
    pub fn read(t: &Texture) -> Result<Self> {
        let (w, h) = (t.width as usize, t.height as usize);
        let pixels = match t.format {
            95 | 96 => {
                let across = w.div_ceil(4);
                if t.data.len() < across * h.div_ceil(4) * 16 {
                    return err("The texture is shorter than its size says");
                }
                let lines = rows(h.div_ceil(4), |by| {
                    let mut out = vec![Vec3::ZERO; across * 16];
                    for bx in 0..across {
                        let mut block = [[0; 3]; 16];
                        bc6::block(&t.data[(by * across + bx) * 16..][..16], &mut block, t.format == 96);
                        for (i, p) in block.iter().enumerate() {
                            out[(i / 4) * across * 4 + bx * 4 + i % 4] = Vec3::from_array(p.map(half));
                        }
                    }
                    out
                });
                (0..h).flat_map(|y| lines[y * across * 4..][..w].iter().copied()).collect()
            }
            10 => t.data.chunks_exact(8).take(w * h).map(|p| Vec3::new(half(u16::from_le_bytes([p[0], p[1]])), half(u16::from_le_bytes([p[2], p[3]])), half(u16::from_le_bytes([p[4], p[5]])))).collect(),
            _ => return err("This texture has no bright values"),
        };
        Ok(Self { width: t.width, height: t.height, pixels })
    }

    fn half_size(&self) -> Self {
        let (w, h) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let at = |x: u32, y: u32| self.pixels[(y.min(self.height - 1) * self.width + x.min(self.width - 1)) as usize];
        let pixels = (0..w * h).map(|i| {
            let (x, y) = (i % w * 2, i / w * 2);
            (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) / 4.0
        }).collect();
        Self { width: w, height: h, pixels }
    }

    /// A texture in BC6H, with as many smaller copies as the old one had
    pub fn texture(&self, old: &Texture) -> Result<Texture> {
        if old.cube || old.layers > 1 || old.depth > 1 {
            return err("A sky of several pictures cannot be written");
        }
        let (mut data, mut level, mut count) = (Vec::new(), self.clone(), 0);
        loop {
            let (w, h) = (level.width as usize, level.height as usize);
            let l = &level;
            data.extend(rows(h.div_ceil(4), |by| {
                (0..w.div_ceil(4)).flat_map(|bx| encode(&std::array::from_fn(|i| l.pixels[(by * 4 + i / 4).min(h - 1) * w + (bx * 4 + i % 4).min(w - 1)]))).collect()
            }));
            count += 1;
            if count >= old.mips.max(1) || w == 1 && h == 1 {
                break;
            }
            level = level.half_size();
        }
        Ok(Texture { width: self.width, height: self.height, mips: count, format: 95, data, details: old.details.clone(), ..old.clone() })
    }

    /// For the eye: dark parts become visible.
    pub fn show(&self, exposure: f32) -> Image {
        let rgba = self.pixels.iter().flat_map(|p| {
            let v = (*p * exposure / (Vec3::ONE + *p * exposure)).powf(1.0 / 2.2) * 255.0;
            [v.x as u8, v.y as u8, v.z as u8, 255]
        }).collect();
        Image { width: self.width, height: self.height, rgba }
    }
}

/// One block of BC6H with two colors of ten bits for each channel
fn encode(block: &[Vec3; 16]) -> [u8; 16] {
    const SHARES: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
    let numbers = block.map(|p| p.to_array().map(|v| i32::from(to_half(v))));
    let (mut low, mut high) = ([i32::MAX; 3], [0; 3]);
    for p in &numbers {
        for c in 0..3 {
            low[c] = low[c].min(p[c]);
            high[c] = high[c].max(p[c]);
        }
    }
    // Channels that fall while the widest one rises change their ends.
    let widest = (0..3).max_by_key(|c| high[*c] - low[*c]).unwrap_or(0);
    let middle: [i32; 3] = std::array::from_fn(|c| numbers.iter().map(|p| p[c]).sum::<i32>() / 16);
    for c in 0..3 {
        let together: i64 = numbers.iter().map(|p| i64::from(p[c] - middle[c]) * i64::from(p[widest] - middle[widest])).sum();
        if together < 0 {
            std::mem::swap(&mut low[c], &mut high[c]);
        }
    }
    let short = |v: i32| (v * 64 / 31 / 64).clamp(0, 1023);
    let long = |e: i32| if e == 0 { 0 } else if e == 1023 { 0xFFFF } else { ((e << 16) + 0x8000) >> 10 };
    let mut ends = [low.map(short), high.map(short)];
    let pick = |ends: &[[i32; 3]; 2]| -> [usize; 16] {
        let table: [[i32; 3]; 16] = std::array::from_fn(|i| std::array::from_fn(|c| (((long(ends[0][c]) * (64 - SHARES[i]) + long(ends[1][c]) * SHARES[i] + 32) >> 6) * 31) >> 6));
        numbers.map(|p| (0..16).min_by_key(|i| (0..3).map(|c| i64::from(table[*i][c] - p[c]).pow(2)).sum::<i64>()).unwrap_or(0))
    };
    let mut index = pick(&ends);
    // The first index has only three bits.
    if index[0] > 7 {
        ends.swap(0, 1);
        index = index.map(|i| 15 - i);
    }
    let (mut bits, mut at) = (3u128, 5);
    for v in ends.iter().flatten() {
        bits |= (*v as u128) << at;
        at += 10;
    }
    for (i, v) in index.iter().enumerate() {
        bits |= (*v as u128) << at;
        at += if i == 0 { 3 } else { 4 };
    }
    bits.to_le_bytes()
}

/// How a picture lies on the sky
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Shape {
    /// Straight up is in the middle, the horizon is a circle
    #[default]
    Dome,
    /// All around from left to right, with the ground in the lower half
    Around,
    /// All around from left to right, the horizon is the lower edge
    AroundSky,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sky {
    pub shape: Shape,
    /// Number of stars in thousands
    pub stars: f32,
    pub star_light: f32,
    pub star_size: f32,
    /// How bright the Milky Way is, how wide, and how it stands, in degrees
    pub way: f32,
    pub way_width: f32,
    pub way_turn: f32,
    pub way_tilt: f32,
    /// How gold its middle is
    pub warm: f32,
    /// Green light above the horizon
    pub airglow: f32,
    /// What is left of the sky of the game, with its clouds
    pub keep: f32,
    pub seed: u32,
}

impl Default for Sky {
    fn default() -> Self {
        Self { shape: Shape::Dome, stars: 24.0, star_light: 1.0, star_size: 1.0, way: 1.0, way_width: 1.0, way_turn: 20.0, way_tilt: 62.0, warm: 1.0, airglow: 0.4, keep: 0.5, seed: 7 }
    }
}

fn chance(seed: u32, x: i32, y: i32, z: i32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B1) ^ (x as u32).wrapping_mul(0x85EB_CA77) ^ (y as u32).wrapping_mul(0xC2B2_AE3D) ^ (z as u32).wrapping_mul(0x27D4_EB2F);
    h = (h ^ h >> 15).wrapping_mul(0x85EB_CA6B);
    h = (h ^ h >> 13).wrapping_mul(0xC2B2_AE35);
    (h ^ h >> 16) as f32 / u32::MAX as f32
}

fn noise(seed: u32, p: Vec3) -> f32 {
    let (cell, f) = (p.floor(), p - p.floor());
    let (c, f) = (cell.as_ivec3(), f * f * (Vec3::splat(3.0) - 2.0 * f));
    let at = |x: i32, y: i32, z: i32| chance(seed, c.x + x, c.y + y, c.z + z);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let layer = |z: i32| mix(mix(at(0, 0, z), at(1, 0, z), f.x), mix(at(0, 1, z), at(1, 1, z), f.x), f.y);
    mix(layer(0), layer(1), f.z)
}

/// Clouds of several sizes, from 0 to 1
fn clouds(seed: u32, p: Vec3, steps: u32) -> f32 {
    let (mut sum, mut all, mut size, mut part) = (0.0, 0.0, 1.0, 1.0);
    for i in 0..steps {
        sum += noise(seed + i, p * size) * part;
        all += part;
        size *= 2.03;
        part *= 0.55;
    }
    sum / all
}

impl Shape {
    /// Where a place of the picture looks to; up is y. `None` is below the horizon.
    fn direction(self, uv: Vec2) -> Option<Vec3> {
        let from = |around: f32, height: f32| Vec3::new(around.sin() * height.cos(), height.sin(), around.cos() * height.cos());
        match self {
            Self::Dome => {
                let p = uv * 2.0 - 1.0;
                let r = p.length();
                (r <= 1.0).then(|| from(p.x.atan2(p.y), (1.0 - r) * PI / 2.0))
            }
            Self::Around => (uv.y <= 0.5).then(|| from(uv.x * TAU, (0.5 - uv.y) * PI)),
            Self::AroundSky => Some(from(uv.x * TAU, (1.0 - uv.y) * PI / 2.0)),
        }
    }

    fn place(self, d: Vec3) -> Option<Vec2> {
        let (height, around) = (d.y.clamp(-1.0, 1.0).asin(), d.x.atan2(d.z));
        if height < 0.0 {
            return None;
        }
        Some(match self {
            Self::Dome => {
                let r = 1.0 - height / (PI / 2.0);
                Vec2::new(around.sin() * r, around.cos() * r) * 0.5 + 0.5
            }
            Self::Around => Vec2::new(around.rem_euclid(TAU) / TAU, 0.5 - height / PI),
            Self::AroundSky => Vec2::new(around.rem_euclid(TAU) / TAU, 1.0 - height / (PI / 2.0)),
        })
    }
}

impl Sky {
    /// Light to add to each pixel. It is the same for all pictures of a night.
    pub fn light(&self, width: u32, height: u32) -> Vec<Vec3> {
        let (w, h) = (width as usize, height as usize);
        let (turn, tilt) = (self.way_turn.to_radians(), self.way_tilt.to_radians());
        // The band runs around this axis; its bright middle is low above the horizon.
        let axis = Vec3::new(tilt.sin() * turn.cos(), tilt.cos(), tilt.sin() * turn.sin()).normalize();
        let side = axis.cross(Vec3::Y).normalize_or(Vec3::X);
        let core = (side.cross(axis) * -0.35 + side).normalize();
        let band = |d: Vec3| {
            let (off, along) = (d.dot(axis), d.dot(core) * 0.5 + 0.5);
            let wide = (0.10 + 0.12 * along.powi(4)) * self.way_width.max(0.1);
            let bend = (clouds(self.seed + 11, d * 3.0, 3) - 0.5) * 0.12;
            (off + bend, wide, along)
        };
        let mut out = rows(h, |y| {
            (0..w).map(|x| {
                let Some(d) = self.shape.direction(Vec2::new((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32)) else { return Vec3::ZERO };
                let mut c = Vec3::ZERO;
                if self.way > 0.0 {
                    let (off, wide, along) = band(d);
                    let shine = (-(off / wide).powi(2)).exp();
                    if shine > 0.003 {
                        let structure = clouds(self.seed + 3, d * 9.0, 6);
                        // Dark dust runs along the middle.
                        let dust = (-(off / (wide * 0.38)).powi(2)).exp() * ((clouds(self.seed + 29, d * 7.0, 5) - 0.36) * 3.2).clamp(0.0, 1.0);
                        let strength = shine * (0.25 + 1.5 * structure.powi(2)) * (0.45 + 1.4 * along.powi(6)) * (1.0 - 0.85 * dust);
                        let blue = Vec3::new(0.62, 0.74, 1.0);
                        let gold = Vec3::new(1.0, 0.78, 0.5);
                        let share = (along.powi(8) * 0.9 + dust * 0.3) * self.warm;
                        c += blue.lerp(gold, share.clamp(0.0, 1.0)) * strength * 0.05 * self.way;
                        // Red clouds of gas here and there
                        let gas = ((clouds(self.seed + 47, d * 14.0, 4) - 0.66) * 6.0).clamp(0.0, 1.0);
                        c += Vec3::new(1.0, 0.28, 0.42) * gas * shine * 0.02 * self.way;
                        // Countless stars too small to see one by one
                        let grain = chance(self.seed, x as i32, y as i32, 5).powi(40);
                        c += Vec3::splat(grain * shine * (1.0 - dust) * 0.18 * self.way * self.star_light);
                    }
                }
                let low = (-(d.y - 0.07).powi(2) / 0.012).exp();
                c + Vec3::new(0.35, 1.0, 0.45) * low * 0.012 * self.airglow
            }).collect()
        });
        let count = (self.stars.clamp(0.0, 200.0) * 1000.0) as i32;
        let scale = height as f32 / 2048.0;
        for i in 0..count {
            let r = |n: i32| chance(self.seed, i, n, 77);
            let (height, around) = (r(0), r(1) * TAU);
            let flat = (1.0 - height * height).sqrt();
            let d = Vec3::new(flat * around.sin(), height, flat * around.cos());
            let Some(p) = self.shape.place(d) else { continue };
            // A few bright ones, many weak ones
            let bright = 0.03 + 0.25 * r(2).powi(9) + 3.0 * r(3).powi(160);
            let heat = r(4);
            let color = if heat < 0.35 { Vec3::new(0.7, 0.82, 1.0) } else if heat < 0.8 { Vec3::ONE } else { Vec3::new(1.0, 0.8, 0.6) };
            // Close to the horizon they fade in the haze.
            let light = color * bright * self.star_light * (d.y * 6.0).min(1.0);
            let size = (0.62 + bright.sqrt() * 0.75) * self.star_size.max(0.2) * scale.max(0.5);
            let (cx, cy, reach) = (p.x * w as f32, p.y * h as f32, (size * 3.0).ceil() as i32);
            for y in -reach..=reach {
                for x in -reach..=reach {
                    let (px, py) = (cx.floor() as i32 + x, cy.floor() as i32 + y);
                    let px = if self.shape == Shape::Dome { px } else { px.rem_euclid(w as i32) };
                    if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                        continue;
                    }
                    let away = Vec2::new(cx.floor() + x as f32 + 0.5 - cx, cy.floor() + y as f32 + 0.5 - cy).length_squared();
                    out[py as usize * w + px as usize] += light * (-away / (size * size)).exp();
                }
            }
        }
        out
    }

    /// Paints the light into a picture of the night. `strength` fits it to how bright the game keeps its nights.
    pub fn paint(&self, picture: &mut Bright, light: &[Vec3], strength: f32) {
        for (p, l) in picture.pixels.iter_mut().zip(light) {
            *p = *p * self.keep + *l * strength;
        }
    }
}

/// Changes of any picture
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Touch {
    pub larger: bool,
    pub sharp: f32,
    pub bright: f32,
    pub contrast: f32,
    pub color: f32,
    /// Degrees all colors turn
    pub hue: f32,
    pub solid: f32,
}

impl Default for Touch {
    fn default() -> Self {
        Self { larger: false, sharp: 0.0, bright: 1.0, contrast: 1.0, color: 1.0, hue: 0.0, solid: 1.0 }
    }
}

/// Twice as many pixels on each side, with clean edges
pub fn twice(image: &Image) -> Image {
    let weight = |x: f32| if x == 0.0 { 1.0 } else if x.abs() >= 3.0 { 0.0 } else { let p = PI * x; 3.0 * p.sin() * (p / 3.0).sin() / (p * p) };
    let (w, h) = (image.width as usize, image.height as usize);
    // The new pixels lie a quarter to the left and to the right of an old one.
    let kernel = [-0.25f32, 0.25].map(|off| {
        let k: [f32; 6] = std::array::from_fn(|i| weight(i as f32 - if off < 0.0 { 3.0 } else { 2.0 } - off));
        let sum: f32 = k.iter().sum();
        k.map(|v| v / sum)
    });
    let first = |half: usize| if half == 0 { -3isize } else { -2 };
    let wide: Vec<[f32; 4]> = rows(h, |y| {
        (0..w * 2).map(|x| {
            let (old, half) = ((x / 2) as isize, x % 2);
            let mut c = [0.0; 4];
            for (i, k) in kernel[half].iter().enumerate() {
                let sx = (old + first(half) + i as isize).clamp(0, w as isize - 1) as usize;
                let p = &image.rgba[(y * w + sx) * 4..][..4];
                (0..4).for_each(|n| c[n] += f32::from(p[n]) * k);
            }
            c
        }).collect()
    });
    let rgba = rows(h * 2, |y| {
        let (old, half) = ((y / 2) as isize, y % 2);
        (0..w * 2).flat_map(|x| {
            let mut c = [0.0f32; 4];
            for (i, k) in kernel[half].iter().enumerate() {
                let sy = (old + first(half) + i as isize).clamp(0, h as isize - 1) as usize;
                (0..4).for_each(|n| c[n] += wide[sy * w * 2 + x][n] * k);
            }
            c.map(|v| v.round().clamp(0.0, 255.0) as u8)
        }).collect()
    });
    Image { width: image.width * 2, height: image.height * 2, rgba }
}

impl Touch {
    pub fn apply(&self, image: &Image) -> Image {
        let image = if self.larger && image.width.max(image.height) <= 4096 { twice(image) } else { image.clone() };
        let (w, h) = (image.width as usize, image.height as usize);
        let (sin, cos) = self.hue.to_radians().sin_cos();
        let axis = Vec3::splat(1.0 / 3f32.sqrt());
        let at = |x: usize, y: usize, c: usize| f32::from(image.rgba[(y * w + x) * 4 + c]);
        let rgba = rows(h, |y| {
            (0..w).flat_map(|x| {
                let mut v = Vec3::from_array(std::array::from_fn(|c| {
                    let old = at(x, y, c);
                    if self.sharp == 0.0 {
                        return old;
                    }
                    let around = (at(x.saturating_sub(1), y, c) + at((x + 1).min(w - 1), y, c) + at(x, y.saturating_sub(1), c) + at(x, (y + 1).min(h - 1), c)) / 4.0;
                    old + (old - around) * self.sharp
                })) / 255.0;
                if self.hue != 0.0 {
                    v = v * cos + axis.cross(v) * sin + axis * axis.dot(v) * (1.0 - cos);
                }
                let gray = v.dot(Vec3::new(0.2126, 0.7152, 0.0722));
                v = Vec3::splat(gray) + (v - gray) * self.color;
                v = ((v - 0.5) * self.contrast + 0.5) * self.bright;
                let c = (v * 255.0).round().clamp(Vec3::ZERO, Vec3::splat(255.0));
                [c.x as u8, c.y as u8, c.z as u8, (at(x, y, 3) * self.solid).round().clamp(0.0, 255.0) as u8]
            }).collect()
        });
        Image { width: image.width, height: image.height, rgba }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bright_pictures_keep_their_light() {
        for v in [0.0, 0.0001, 0.02, 1.0, 37.5, 9000.0] {
            assert!((half(to_half(v)) - v).abs() <= v * 0.001 + 1e-6, "{v}");
        }
        let pixels: Vec<Vec3> = (0..64 * 32).map(|i| Vec3::new(0.01, 0.02, 0.05) * (1.0 + (i % 64) as f32 / 16.0) * if i / 64 >= 24 { 200.0 } else { 1.0 }).collect();
        let old = Texture { width: 64, height: 32, mips: 7, cube: false, layers: 1, depth: 1, format: 95, details: None, data: Vec::new() };
        let picture = Bright { width: 64, height: 32, pixels };
        let t = picture.texture(&old).unwrap();
        assert_eq!((t.mips, t.data.len()), (7, (16 * 8 + 8 * 4 + 4 * 2 + 2 + 1 + 1 + 1) * 16));
        let back = Bright::read(&t).unwrap();
        for (a, b) in picture.pixels.iter().zip(&back.pixels) {
            assert!((*a - *b).abs().max_element() <= a.max_element() * 0.04, "{a} {b}");
        }
        // The other decoder sees the same picture.
        let small = Bright { pixels: picture.pixels.iter().map(|p| *p / 60.0).collect(), ..picture };
        let t = small.texture(&old).unwrap();
        let shown = t.decode().unwrap();
        let wrong = small.pixels.iter().enumerate().filter(|(i, p)| (f32::from(shown.rgba[i * 4 + 2]) - p.z * 255.0).abs() > 3.0).count();
        assert!(wrong < 30, "{wrong}");
    }

    #[test]
    fn a_night_with_stars() {
        for shape in [Shape::Dome, Shape::Around, Shape::AroundSky] {
            for d in [Vec3::new(0.3, 0.5, -0.4), Vec3::new(-0.7, 0.2, 0.1)] {
                let d = d.normalize();
                assert!(shape.direction(shape.place(d).unwrap()).unwrap().distance(d) < 1e-3);
            }
            let sky = Sky { shape, ..Sky::default() };
            let light = sky.light(256, 256);
            assert!(light.iter().all(|l| l.is_finite() && l.min_element() >= 0.0) && light.iter().filter(|l| l.max_element() > 0.05).count() > 100);
        }
        let sky = Sky::default();
        let mut picture = Bright { width: 256, height: 256, pixels: vec![Vec3::splat(0.2); 256 * 256] };
        sky.paint(&mut picture, &sky.light(256, 256), 1.0);
        // The corners of a dome are under the horizon and stay dark.
        assert!((picture.pixels[0] - Vec3::splat(0.1)).length() < 1e-5);
        if let Ok(path) = std::env::var("TORQSMITH_NIGHT") {
            let night = Bright { width: 1024, height: 1024, pixels: sky.light(1024, 1024) };
            std::fs::write(path, night.show(14.0).to_png().unwrap()).unwrap();
        }
    }

    #[test]
    fn pictures_change() {
        let image = Image { width: 16, height: 16, rgba: (0..256).flat_map(|i| if i % 16 < 8 { [200, 40, 40, 255] } else { [20, 20, 20, 128] }).collect() };
        assert_eq!(Touch::default().apply(&image), image);
        let large = twice(&image);
        assert_eq!((large.width, large.rgba[0], large.rgba[31 * 4]), (32, 200, 20));
        let new = Touch { hue: 120.0, solid: 0.5, ..Touch::default() }.apply(&image);
        assert!(new.rgba[1] > 150 && new.rgba[0] < 60 && new.rgba[3] == 128, "{:?}", &new.rgba[..4]);
        assert!(Touch { color: 0.0, ..Touch::default() }.apply(&image).rgba[..3].windows(2).all(|p| p[0] == p[1]));
    }
}
