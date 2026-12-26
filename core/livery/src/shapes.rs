//! Outlines of the shapes. The exact ones belong to the game; they come from the assets of Forza Livery Studio when
//! the user has it. Without them the simple shapes are calculated and the others appear as frames.

use crate::{Error, Result, err, logos::{Logos, Picture}};
use flate2::read::GzDecoder;
use serde_json::Value;
use std::{collections::HashMap, f64::consts::TAU, io::Read, path::Path, sync::Arc};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outline {
    /// Position and opacity; the shape is about 128 units wide
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

const NAMES: [&str; 40] = [
    "Square", "Circle", "Triangle", "Right triangle", "Hexagon", "Octagon", "Cut square", "Five point star", "Half circle", "Shield",
    "Square frame", "Circle frame", "Triangle frame", "Right triangle frame", "Hexagon frame", "Octagon frame", "Cut square frame",
    "Star frame", "Half circle frame", "Stack", "Pentagon star", "Rounded square", "Ten point star", "Bean", "Up arrow", "Fan", "Fang",
    "Teardrop", "Half crescent", "Shape 130", "Shape 131", "Shape 132", "Shape 133", "Shape 134", "Shape 135", "Shape 136", "Shape 137",
    "Shape 138", "Shape 139", "Shape 140",
];

pub fn name(id: u16) -> String {
    let basic = usize::from(id).checked_sub(101).and_then(|i| NAMES.get(i));
    basic.map_or_else(|| format!("Shape {id}"), |n| (*n).to_owned())
}

/// Pages of forty shapes each, by the hundreds of their numbers
pub const PAGES: [(u16, &str); 13] = [
    (1, "Primitives"),
    (2, "Gradients"),
    (3, "Stripes"),
    (4, "Tears"),
    (5, "Racing icons"),
    (6, "Flames"),
    (7, "Paint splats"),
    (8, "Tribal"),
    (9, "Nature"),
    (21, "Community 1"),
    (22, "Community 2"),
    (23, "Community 3"),
    (24, "Community 4"),
];

/// Numbers the games use for shapes and letters
pub fn known(id: u16) -> bool {
    (1..=38).contains(&(id / 100)) && id % 100 <= 40
}

#[derive(Debug, Clone, Default)]
pub struct Library {
    outlines: HashMap<u16, Outline>,
    names: HashMap<u16, String>,
    /// The exact shapes are loaded
    pub complete: bool,
    pub logos: Logos,
    /// Pictures of the user as they are shown
    pub own: HashMap<u32, Arc<Picture>>,
    /// Game whose logos are shown
    pub game: String,
}

impl Library {
    /// Shapes that can be calculated
    pub fn simple() -> Self {
        let ring = |count: usize, turn: f64| -> Vec<[f64; 2]> {
            (0..count).map(|i| (i as f64 / count as f64 * TAU + turn).sin_cos()).map(|(s, c)| [s * 64.0, c * 64.0]).collect()
        };
        let star = |points: usize, inner: f64| -> Vec<[f64; 2]> {
            let all = ring(points * 2, 0.0);
            all.into_iter().enumerate().map(|(i, p)| if i % 2 == 0 { p } else { p.map(|v| v * inner) }).collect()
        };
        let square = vec![[-64.0, -64.0], [64.0, -64.0], [64.0, 64.0], [-64.0, 64.0]];
        let half: Vec<[f64; 2]> = (0..=32).map(|i| (f64::from(i) / 64.0 * TAU).sin_cos()).map(|(s, c)| [c * 64.0, s * 64.0 - 32.0]).collect();
        let solid: [(u16, Vec<[f64; 2]>); 9] = [
            (1, square.clone()),
            (2, ring(64, 0.0)),
            (3, vec![[-64.0, -64.0], [64.0, -64.0], [0.0, 64.0]]),
            (4, vec![[-64.0, -64.0], [64.0, -64.0], [-64.0, 64.0]]),
            (5, ring(6, TAU / 12.0)),
            (6, ring(8, TAU / 16.0)),
            (7, vec![[-64.0, -64.0], [64.0, -64.0], [64.0, 32.0], [32.0, 64.0], [-64.0, 64.0]]),
            (8, star(5, 0.382)),
            (9, half),
        ];
        let mut library = Self::default();
        for (i, points) in solid {
            // From the middle, so stars are filled correctly
            let count = points.len() as u32;
            let middle = points.iter().fold([0.0; 2], |s, p| [s[0] + p[0] / f64::from(count), s[1] + p[1] / f64::from(count)]);
            let corner = |p: &[f64; 2]| [p[0] as f32, p[1] as f32, 1.0];
            let mut vertices: Vec<[f32; 3]> = points.iter().map(corner).collect();
            vertices.push(corner(&middle));
            let triangles = (0..count).map(|k| [k, (k + 1) % count, count]).collect();
            library.outlines.insert(100 + i, Outline { vertices, triangles });
            library.outlines.insert(110 + i, frame(&points, middle, 0.78));
        }
        library.outlines.insert(0, frame(&square, [0.0; 2], 0.9));
        library
    }

    /// Reads assets/vector of Forza Livery Studio. `folder` is that folder or one above it.
    pub fn load(folder: &Path) -> Result<Self> {
        let file = ["", "vector", "assets/vector"].iter().map(|p| folder.join(p).join("shape_geometry.json.gz")).find(|p| p.is_file());
        let Some(file) = file else { return err("Choose the folder of Forza Livery Studio; it contains assets/vector/shape_geometry.json.gz") };
        let data = std::fs::read(&file).map_err(|e| Error(e.to_string()))?;
        let mut text = String::new();
        GzDecoder::new(&data[..]).read_to_string(&mut text).map_err(|e| Error(e.to_string()))?;
        let root: Value = serde_json::from_str(&text).map_err(|e| Error(e.to_string()))?;
        let mut library = Self { complete: true, ..Self::simple() };
        for (id, shape) in root["shapes"].as_object().into_iter().flatten() {
            let Ok(id) = id.parse::<u16>() else { continue };
            let number = |v: &Value, i: usize| v[i].as_f64().unwrap_or(0.0) as f32;
            let vertices: Vec<[f32; 3]> =
                shape["vertices"].as_array().into_iter().flatten().map(|v| [number(v, 0), number(v, 1), v[2].as_f64().unwrap_or(1.0) as f32]).collect();
            let index = |v: &Value, i: usize| v[i].as_u64().unwrap_or(u64::MAX).min(u32::MAX.into()) as u32;
            let mut triangles: Vec<[u32; 3]> =
                shape["triangles"].as_array().into_iter().flatten().map(|t| [index(t, 0), index(t, 1), index(t, 2)]).collect();
            triangles.retain(|t| t.iter().all(|i| (*i as usize) < vertices.len()));
            if !triangles.is_empty() {
                library.outlines.insert(id, Outline { vertices, triangles });
            }
        }
        if let Ok(text) = std::fs::read_to_string(file.with_file_name("shape_names.json"))
            && let Ok(Value::Object(names)) = serde_json::from_str(&text)
        {
            let read = |(id, v): (String, Value)| Some((id.parse().ok()?, v["name"].as_str()?.to_owned()));
            library.names = names.into_iter().filter_map(read).collect();
        }
        library.logos = Logos::load(folder).unwrap_or_default();
        Ok(library)
    }

    pub fn logo(&self, id: u32) -> Option<Arc<Picture>> {
        self.own.get(&id).cloned().or_else(|| self.logos.picture(&self.game, id))
    }

    /// The outline, or a frame for shapes that are not known here
    pub fn outline(&self, id: u16) -> &Outline {
        &self.outlines[if self.outlines.contains_key(&id) { &id } else { &0 }]
    }

    pub fn name(&self, id: u16) -> String {
        self.names.get(&id).cloned().unwrap_or_else(|| name(id))
    }

    /// Numbers of all shapes that can be drawn
    pub fn ids(&self) -> Vec<u16> {
        let mut ids: Vec<u16> = self.outlines.keys().copied().filter(|i| *i > 0).collect();
        ids.sort_unstable();
        ids
    }
}

fn frame(points: &[[f64; 2]], middle: [f64; 2], inner: f64) -> Outline {
    let count = points.len() as u32;
    let outside = points.iter().map(|p| [p[0] as f32, p[1] as f32, 1.0]);
    let toward = |p: &[f64; 2], i: usize| (middle[i] + (p[i] - middle[i]) * inner) as f32;
    let inside = points.iter().map(|p| [toward(p, 0), toward(p, 1), 1.0]);
    let sides = (0..count).flat_map(|k| {
        let next = (k + 1) % count;
        [[k, next, count + k], [next, count + next, count + k]]
    });
    Outline { vertices: outside.chain(inside).collect(), triangles: sides.collect() }
}
