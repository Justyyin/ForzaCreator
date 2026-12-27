//! Pictures of materials, drawn here: for games whose surfaces are only a color and a picture.

use torqsmith_formats::{paints::{self, Paint}, texture::Image};

/// What a surface is made of
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Finish {
    /// As the file has it
    #[default]
    Stock,
    Gloss,
    Satin,
    Matte,
    Metallic,
    Pearl,
    Chrome,
    Brushed,
    Carbon,
    ForgedCarbon,
    Wood,
    Leather,
    Alcantara,
    Rubber,
    /// Number of the paint in the list of the app
    Camouflage(usize),
}

pub const FINISHES: [(Finish, &str); 14] = [
    (Finish::Stock, "As in the file"),
    (Finish::Gloss, "Gloss"),
    (Finish::Satin, "Satin"),
    (Finish::Matte, "Matte"),
    (Finish::Metallic, "Metallic"),
    (Finish::Pearl, "Pearl"),
    (Finish::Chrome, "Chrome"),
    (Finish::Brushed, "Brushed metal"),
    (Finish::Carbon, "Carbon"),
    (Finish::ForgedCarbon, "Forged carbon"),
    (Finish::Wood, "Wood"),
    (Finish::Leather, "Leather"),
    (Finish::Alcantara, "Alcantara"),
    (Finish::Rubber, "Rubber"),
];

impl Finish {
    pub fn of(paint: usize) -> Self {
        use paints::Kind as K;
        match paints::all()[paint].kind {
            K::Gloss => Self::Gloss,
            K::Matte => Self::Matte,
            K::Flakes => Self::Pearl,
            K::Metal => Self::Metallic,
            K::Brushed => Self::Brushed,
            K::Chrome => Self::Chrome,
            K::Carbon => Self::Carbon,
            K::Wood => Self::Wood,
            K::Camouflage => Self::Camouflage(paint),
        }
    }

    pub fn name(self) -> String {
        match self {
            Self::Camouflage(i) => paints::all().get(i).map_or("Camouflage", |p| p.name).into(),
            _ => FINISHES.iter().find(|f| f.0 == self).map_or("", |f| f.1).into(),
        }
    }

    /// Reflection, highlight and roughness, each from 0 to 1
    pub fn shine(self) -> (f32, f32, f32) {
        match self {
            Self::Stock | Self::Gloss => (0.25, 0.6, 0.12),
            Self::Satin => (0.1, 0.35, 0.5),
            Self::Matte | Self::Camouflage(_) => (0.0, 0.05, 0.85),
            Self::Metallic => (0.35, 0.8, 0.3),
            Self::Pearl => (0.4, 0.9, 0.35),
            Self::Chrome => (1.0, 1.0, 0.05),
            Self::Brushed => (0.3, 0.6, 0.35),
            Self::Carbon | Self::ForgedCarbon => (0.25, 0.8, 0.2),
            Self::Wood => (0.1, 0.3, 0.5),
            Self::Leather => (0.0, 0.15, 0.45),
            Self::Alcantara | Self::Rubber => (0.0, 0.0, 0.95),
        }
    }

    /// Short name of its picture in a file. Finishes without one are only a color.
    pub fn picture_name(self) -> Option<String> {
        Some(match self {
            Self::Brushed => "tq_brushed".into(),
            Self::Carbon => "tq_carbon".into(),
            Self::ForgedCarbon => "tq_forged".into(),
            Self::Wood => "tq_wood".into(),
            Self::Leather => "tq_leather".into(),
            Self::Alcantara => "tq_alcantara".into(),
            Self::Pearl => "tq_flakes".into(),
            Self::Camouflage(i) => format!("tq_camo{i}"),
            _ => return None,
        })
    }

    /// The picture in shades of gray, to be multiplied with the color; camouflage has its own colors.
    pub fn picture(self) -> Option<Image> {
        if let Self::Camouflage(i) = self {
            return paints::all().get(i).map(|p: &Paint| paints::pattern(p));
        }
        self.picture_name()?;
        const SIZE: u32 = 256;
        let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let v = (self.shade(x, y, SIZE).clamp(0.0, 1.0) * 255.0) as u8;
                rgba.extend([v, v, v, 255]);
            }
        }
        Some(Image { width: SIZE, height: SIZE, rgba })
    }

    fn shade(self, x: u32, y: u32, size: u32) -> f32 {
        let (u, v) = (x as f32 / size as f32, y as f32 / size as f32);
        match self {
            Self::Carbon => {
                // Two threads over, two under
                let cell = size / 16;
                let (cx, cy) = (x / cell, y / cell);
                let along = if (cx + cy) % 4 < 2 { (x % cell) as f32 } else { (y % cell) as f32 } / cell as f32;
                0.35 + 0.45 * (along * std::f32::consts::PI).sin() + if (cx + cy) % 4 < 2 { 0.15 } else { 0.0 }
            }
            Self::ForgedCarbon => {
                let flake = noise(u, v, 9, 3) * 0.6 + noise(u, v, 23, 4) * 0.4;
                0.3 + 0.6 * (flake * 7.0).fract()
            }
            Self::Brushed => 0.7 + 0.25 * noise(u, v, 3, 1) * hash(0, y as i32, 5) + 0.1 * hash(x as i32 / 24, y as i32, 6),
            Self::Wood => {
                let ring = (v * 9.0 + noise(u, v, 4, 7) * 1.6).fract();
                0.55 + 0.35 * ring + 0.1 * hash(x as i32 / 6, y as i32, 8)
            }
            Self::Leather => 0.72 + 0.28 * noise(u, v, 40, 9) - if noise(u, v, 22, 10) < 0.22 { 0.16 } else { 0.0 },
            Self::Alcantara => 0.72 + 0.12 * hash(x as i32, y as i32, 11) + 0.16 * noise(u, v, 6, 12),
            _ => 0.82 + if hash(x as i32, y as i32, 13) > 0.93 { 0.18 } else { 0.08 * hash(x as i32, y as i32, 14) },
        }
    }
}

fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ z.wrapping_mul(1_274_126_177)) as u32;
    h = (h ^ h >> 13).wrapping_mul(1_274_126_177);
    ((h ^ h >> 16) & 0xFFFF) as f32 / 65_535.0
}

/// Smooth noise that repeats at the edges
fn noise(x: f32, y: f32, cells: i32, z: i32) -> f32 {
    let (x, y) = (x * cells as f32, y * cells as f32);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let soft = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (soft(x.fract()), soft(y.fract()));
    let at = |a: i32, b: i32| hash((i + a).rem_euclid(cells), (j + b).rem_euclid(cells), z);
    (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
}

/// Multiplies a picture with a color.
pub fn tinted(image: &Image, color: [u8; 3]) -> Image {
    let mut out = Image { width: image.width, height: image.height, rgba: image.rgba.clone() };
    if color != [255; 3] {
        for p in out.rgba.as_chunks_mut::<4>().0 {
            (0..3).for_each(|i| p[i] = (u32::from(p[i]) * u32::from(color[i]) / 255) as u8);
        }
    }
    out
}
