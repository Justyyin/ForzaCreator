//! Any picture on the body of a car: the body is laid flat, seen from its sides, and the pictures are painted on that.

use torqsmith_formats::{
    geometry::Geometry,
    glam::{Mat3, Mat4, Vec2, Vec3},
    texture::Image,
};
use std::sync::Arc;

pub const SIDES: [&str; 5] = ["Left", "Right", "Top", "Front", "Rear"];
pub const WIDTH: u32 = 2048;
pub const HEIGHT: u32 = 2048;
/// Name of the picture in the files of the car
pub const PICTURE: &str = "tq_livery";

/// Where each side lies on the picture: left, top, width and height
const PLACES: [[f32; 4]; 5] = [[0.0, 0.0, 1.0, 0.27], [0.0, 0.27, 1.0, 0.27], [0.0, 0.54, 1.0, 0.3], [0.0, 0.84, 0.5, 0.16], [0.5, 0.84, 0.5, 0.16]];

#[derive(Clone, PartialEq, Debug)]
pub struct Layer {
    pub name: String,
    pub picture: Arc<Image>,
    pub side: usize,
    /// Middle of the picture on the side, from 0 to 1
    pub at: [f32; 2],
    /// Width as a share of the side
    pub size: f32,
    pub turn: f32,
    pub mirror: bool,
    pub strength: f32,
}

/// Size of the body: its corners
pub type Bounds = (Vec3, Vec3);

fn side_of(normal: Vec3) -> usize {
    let a = normal.abs();
    if a.y > a.x && a.y > a.z * 0.8 {
        2
    } else if a.x >= a.z {
        // The left side of the car is at +x.
        usize::from(normal.x < 0.0)
    } else if normal.z > 0.0 {
        3
    } else {
        4
    }
}

/// Place on a side, from 0 to 1, with the picture upright for someone who looks at it
fn on_side(p: Vec3, side: usize, (low, high): Bounds) -> Vec2 {
    let s = (p - low) / (high - low).max(Vec3::splat(1e-4));
    match side {
        0 => Vec2::new(1.0 - s.z, 1.0 - s.y),
        1 => Vec2::new(s.z, 1.0 - s.y),
        2 => Vec2::new(1.0 - s.z, s.x),
        3 => Vec2::new(s.x, 1.0 - s.y),
        _ => Vec2::new(1.0 - s.x, 1.0 - s.y),
    }
}

/// Lays a part of the body on the picture. Corners that belong to two sides are doubled.
pub fn unwrap(g: &Geometry, place: Mat4, bounds: Bounds) -> Geometry {
    let turn = Mat3::from_mat4(place).inverse().transpose();
    let mut known = std::collections::HashMap::new();
    let mut out = Geometry { name: g.name.clone(), material: g.material.clone(), uvs: vec![Vec::new()], ..Geometry::default() };
    for t in g.indices.as_chunks::<3>().0 {
        let points = t.map(|v| place.transform_point3(g.positions[v as usize]));
        let mut normal = t.iter().filter_map(|v| g.normals.get(*v as usize)).fold(Vec3::ZERO, |a, n| a + turn * *n);
        if normal.length_squared() < 1e-6 {
            normal = (points[1] - points[0]).cross(points[2] - points[0]);
        }
        let side = side_of(normal);
        for (v, p) in t.iter().zip(points) {
            let index = *known.entry((*v, side)).or_insert_with(|| {
                out.positions.push(g.positions[*v as usize]);
                out.normals.push(g.normals.get(*v as usize).copied().unwrap_or(Vec3::Y));
                let [x, y, w, h] = PLACES[side];
                // A little space at the edges, so that neighbours do not shine through
                let at = on_side(p, side, bounds).clamp(Vec2::ZERO, Vec2::ONE) * 0.984 + 0.008;
                out.uvs[0].push(Vec2::new(x + at.x * w, 1.0 - (y + at.y * h)));
                out.positions.len() as u32 - 1
            });
            out.indices.push(index);
        }
    }
    out
}

/// Real width and height of a side
pub fn side_size(side: usize, (low, high): Bounds) -> Vec2 {
    let s = high - low;
    match side {
        0 | 1 => Vec2::new(s.z, s.y),
        2 => Vec2::new(s.z, s.x),
        _ => Vec2::new(s.x, s.y),
    }
}

/// Paints the layers on the color of the car, the later ones on top.
pub fn paint(layers: &[Layer], base: &dyn Fn(f32, f32) -> [u8; 3], bounds: Bounds, scale: u32) -> Image {
    let (width, height) = (WIDTH / scale, HEIGHT / scale);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            rgba.extend(base(x as f32 / width as f32, y as f32 / height as f32));
            rgba.push(255);
        }
    }
    for layer in layers {
        let [left, top, w, h] = PLACES[layer.side];
        let (x0, y0) = ((left * width as f32) as u32, (top * height as f32) as u32);
        let (x1, y1) = (((left + w) * width as f32) as u32, ((top + h) * height as f32) as u32);
        let real = side_size(layer.side, bounds).max(Vec2::splat(1e-3));
        let (sin, cos) = layer.turn.to_radians().sin_cos();
        let wide = (layer.size * real.x).max(1e-4);
        let tall = wide * layer.picture.height as f32 / layer.picture.width.max(1) as f32;
        for y in y0..y1.min(height) {
            for x in x0..x1.min(width) {
                let u = ((x as f32 + 0.5) / width as f32 - left) / w;
                let v = ((y as f32 + 0.5) / height as f32 - top) / h;
                let d = Vec2::new((u - layer.at[0]) * real.x, (v - layer.at[1]) * real.y);
                let d = Vec2::new(d.x * cos + d.y * sin, d.y * cos - d.x * sin);
                let mut p = Vec2::new(d.x / wide + 0.5, d.y / tall + 0.5);
                if layer.mirror {
                    p.x = 1.0 - p.x;
                }
                if p.min_element() < 0.0 || p.max_element() >= 1.0 {
                    continue;
                }
                let color = sample(&layer.picture, p);
                let part = color[3] / 255.0 * layer.strength;
                let at = ((y * width + x) * 4) as usize;
                (0..3).for_each(|i| rgba[at + i] = (f32::from(rgba[at + i]) * (1.0 - part) + color[i] * part) as u8);
            }
        }
    }
    Image { width, height, rgba }
}

fn sample(image: &Image, p: Vec2) -> [f32; 4] {
    let (x, y) = ((p.x * image.width as f32 - 0.5).max(0.0), (p.y * image.height as f32 - 0.5).max(0.0));
    let (i, j) = (x as u32, y as u32);
    let at = |i: u32, j: u32, c: usize| f32::from(image.rgba[((j.min(image.height - 1) * image.width + i.min(image.width - 1)) * 4) as usize + c]);
    let (u, v) = (x.fract(), y.fract());
    std::array::from_fn(|c| (at(i, j, c) * (1.0 - u) + at(i + 1, j, c) * u) * (1.0 - v) + (at(i, j + 1, c) * (1.0 - u) + at(i + 1, j + 1, c) * u) * v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_lands_on_its_side_only() {
        let bounds = (Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 1.0, 2.0));
        let red = Arc::new(Image { width: 2, height: 2, rgba: [255, 0, 0, 255].repeat(4) });
        let layer = Layer { name: "a".into(), picture: red, side: 0, at: [0.5; 2], size: 0.2, turn: 0.0, mirror: false, strength: 1.0 };
        let image = paint(&[layer], &|_, _| [0, 0, 255], bounds, 8);
        // Two triangles on the left and one on the right, all through the middle of the car
        let quad = |x: f32, n: Vec3| Geometry { positions: vec![Vec3::new(x, 0.4, -0.1), Vec3::new(x, 0.6, -0.1), Vec3::new(x, 0.5, 0.2)], normals: vec![n; 3], indices: vec![0, 1, 2], ..Geometry::default() };
        let color = |g: &Geometry| {
            let g = unwrap(g, Mat4::IDENTITY, bounds);
            let uv = g.uvs[0].iter().sum::<Vec2>() / 3.0;
            let at = (((1.0 - uv.y) * image.height as f32) as u32 * image.width + (uv.x * image.width as f32) as u32) as usize * 4;
            [image.rgba[at], image.rgba[at + 2]]
        };
        assert_eq!(color(&quad(1.0, Vec3::X)), [255, 0]);
        assert_eq!(color(&quad(-1.0, Vec3::NEG_X)), [0, 255]);
        assert_eq!((side_of(Vec3::Y), side_of(Vec3::Z), side_of(Vec3::NEG_Z)), (2, 3, 4));
    }
}
