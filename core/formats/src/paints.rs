//! Names of the paints the game has: the kinds of its paint shop and the colors of the factories. A material only
//! names the file of the game; nothing of the game itself is stored here.

use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Gloss,
    Matte,
    Flakes,
    Metal,
    Brushed,
    Chrome,
    Carbon,
    Wood,
    Camouflage,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paint {
    /// From the paint shop, as opposed to a color of a factory
    pub shop: bool,
    /// Below `Game:\\Media\\cars\\_library\\materials\\_fmnext`, without the ending
    pub path: &'static str,
    pub name: &'static str,
    /// As on the screen
    pub color: [u8; 3],
    pub kind: Kind,
    /// Parameters for another color; empty where the color is fixed
    pub tint: Vec<u32>,
    pub second: Option<u32>,
}

static PAINTS: LazyLock<Vec<Paint>> = LazyLock::new(|| include_str!("data/paints.txt").lines().filter_map(read).collect());

fn read(line: &'static str) -> Option<Paint> {
    let mut parts = line.split('|');
    let (group, path, name, color, kind, tint) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let color = u32::from_str_radix(color, 16).ok()?.to_be_bytes();
    let hash = |t: &str| u32::from_str_radix(t, 16).ok();
    let (tint, second) = tint.split_once('+').map_or((tint, None), |(a, b)| (a, hash(b)));
    let kind = match kind {
        "matte" => Kind::Matte,
        "flakes" => Kind::Flakes,
        "metal" => Kind::Metal,
        "brushed" => Kind::Brushed,
        "chrome" => Kind::Chrome,
        "carbon" => Kind::Carbon,
        "wood" => Kind::Wood,
        "camo" => Kind::Camouflage,
        _ => Kind::Gloss,
    };
    Some(Paint { shop: group == "shop", path, name, color: [color[1], color[2], color[3]], kind, tint: tint.split(',').filter_map(hash).collect(), second })
}

pub fn all() -> &'static [Paint] {
    &PAINTS
}

/// A pattern like the one of the game, for the picture: the game's own is only in its files.
pub fn pattern(paint: &Paint) -> crate::texture::Image {
    const SIZE: u32 = 256;
    let colors: [[u8; 3]; 4] = match paint.path {
        p if p.contains("spyshot") => [[235; 3], [235; 3], [20; 3], [20; 3]],
        p if p.contains("snow") => [[238, 241, 243], [196, 203, 208], [142, 150, 156], [86, 92, 98]],
        p if p.contains("desert") => [[202, 178, 133], [170, 138, 92], [122, 92, 60], [222, 206, 172]],
        _ => [[88, 98, 58], [54, 66, 38], [92, 70, 46], [26, 28, 22]],
    };
    let digital = paint.path.contains("digital");
    let hash = |x: i32, y: i32, z: i32| {
        let mut h = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ z.wrapping_mul(1_274_126_177)) as u32;
        h = (h ^ h >> 13).wrapping_mul(1_274_126_177);
        ((h ^ h >> 16) & 0xFFFF) as f32 / 65_535.0
    };
    // Smooth noise that repeats at the edges
    let noise = |x: f32, y: f32, cells: i32, z: i32| {
        let (x, y) = (x * cells as f32, y * cells as f32);
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let soft = |t: f32| t * t * (3.0 - 2.0 * t);
        let (u, v) = (soft(x.fract()), soft(y.fract()));
        let at = |a: i32, b: i32| hash((i + a).rem_euclid(cells), (j + b).rem_euclid(cells), z);
        (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
    };
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let snap = |v: u32| if digital { (v / 6 * 6) as f32 } else { v as f32 } / SIZE as f32;
            let (u, v) = (snap(x), snap(y));
            let layer = |z: i32| noise(u, v, 5, z) * 0.65 + noise(u, v, 11, z + 9) * 0.35;
            let pick = (1..4).rev().find(|z| layer(*z) > 0.58).unwrap_or(0);
            rgba.extend(colors[pick as usize]);
            rgba.push(255);
        }
    }
    crate::texture::Image { width: SIZE, height: SIZE, rgba }
}

/// Relief of cushions sewn in diamonds, for the picture
pub fn quilt() -> crate::texture::Image {
    const SIZE: u32 = 256;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (u, v) = (x as f32 / SIZE as f32 * 4.0, y as f32 / SIZE as f32 * 4.0);
            // Slope of a cushion along both seams
            let slope = |t: f32| {
                let t = t.rem_euclid(1.0) * 2.0 - 1.0;
                t.powi(3) * 0.8
            };
            let (a, b) = (slope(u + v), slope(u - v));
            rgba.extend([(a + b) * 0.5, (a - b) * 0.5].map(|s| ((s * 0.5 + 0.5) * 255.0) as u8));
            rgba.extend([255, 255]);
        }
    }
    crate::texture::Image { width: SIZE, height: SIZE, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_paints_are_read() {
        let lines = include_str!("data/paints.txt").lines().count();
        assert_eq!(all().len(), lines);
        let find = |path: &str| all().iter().find(|p| p.path == path).unwrap();
        assert!(find("usercustomizable/camodigitalsnowmatte").tint.is_empty());
        assert_eq!(find("usercustomizable/chromiumpolished").kind, Kind::Chrome);
        assert!(find("usercustomizable/twotonematte").second.is_some());
        assert!(all().iter().filter(|p| p.shop).count() > 60 && all().iter().filter(|p| !p.shop).count() > 900);
        let camo = pattern(find("usercustomizable/camoclassicwoodlandmatte"));
        let kinds: std::collections::HashSet<_> = camo.rgba.as_chunks::<4>().0.iter().collect();
        assert_eq!(kinds.len(), 4);
    }
}
