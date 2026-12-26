//! Vinyl groups of Forza games. Ported from Forza Livery Studio 2.0.1 by Arstz
//! (https://github.com/Arstz/ForzaLiveryStudio), GNU Affero General Public License 3.0. See LICENSE in this folder.

mod azimuth;
pub mod car;
pub mod create;
pub mod fill;
pub mod game;
pub mod image;
mod legacy;
pub mod logos;
pub mod own;
pub mod paint;
pub mod project;
pub mod save;
pub mod shapes;
pub mod sides;
pub mod svg;

use glam::{DAffine2, DMat2, DVec2};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);
pub type Result<T> = std::result::Result<T, Error>;
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
pub(crate) fn err<T>(text: impl Into<String>) -> Result<T> {
    Err(Error(text.into()))
}

/// Placement of a layer. Y points up, angles are degrees against the clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub position: DVec2,
    pub scale: DVec2,
    pub rotation: f64,
    pub skew: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self { position: DVec2::ZERO, scale: DVec2::ONE, rotation: 0.0, skew: 0.0 }
    }
}

impl Transform {
    pub fn matrix(&self) -> DAffine2 {
        let skew = DMat2::from_cols(DVec2::X, DVec2::new(self.skew, 1.0));
        let linear = DMat2::from_angle(self.rotation.to_radians()) * skew * DMat2::from_diagonal(self.scale);
        DAffine2::from_mat2_translation(linear, self.position)
    }

    pub fn from_matrix(m: DAffine2) -> Self {
        let (x, y) = (m.matrix2.x_axis, m.matrix2.y_axis);
        let width = x.length();
        if width < 1e-12 {
            return Self { position: m.translation, scale: DVec2::new(0.0, y.length()), ..Self::default() };
        }
        let along = x / width;
        let height = x.perp_dot(y) / width;
        let skew = if height.abs() < 1e-12 { 0.0 } else { along.dot(y) / height };
        let rotation = along.y.atan2(along.x).to_degrees().rem_euclid(360.0);
        // Adding zero turns -0 into 0.
        Self { position: m.translation + 0.0, scale: DVec2::new(width, height), rotation: rotation + 0.0, skew: skew + 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Group(Vec<Layer>),
    Shape {
        shape: u16,
        /// Number of a picture (logo) instead of a shape
        logo: Option<u32>,
        /// Red, green, blue, opacity
        color: [u8; 4],
        /// Cuts out the layers below it
        mask: bool,
    },
    /// Guides and figures of the original program: kept, but not shown
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub transform: Transform,
    pub kind: Kind,
    /// Side of the car whose artwork this group is, see [`car::SECTIONS`]
    pub section: Option<usize>,
    /// Entry of the project file, with fields this program does not know
    pub raw: Option<serde_json::Value>,
}

impl Layer {
    pub fn group(name: &str, children: Vec<Self>) -> Self {
        Self { name: name.into(), visible: true, locked: false, transform: Transform::default(), kind: Kind::Group(children), section: None, raw: None }
    }
    pub fn shape(shape: u16, color: [u8; 4]) -> Self {
        let kind = Kind::Shape { shape, logo: None, color, mask: false };
        Self { kind, ..Self::group(&shapes::name(shape), Vec::new()) }
    }
    pub fn children(&self) -> &[Self] {
        if let Kind::Group(children) = &self.kind { children } else { &[] }
    }
    /// Calls `visit` for every shape that is shown, with its placement and whether a group above masks.
    pub fn walk<'a>(&'a self, parent: DAffine2, path: &mut Vec<usize>, visit: &mut impl FnMut(&'a Self, DAffine2, &[usize])) {
        if !self.visible {
            return;
        }
        let place = parent * self.transform.matrix();
        match &self.kind {
            Kind::Group(children) => {
                for (i, child) in children.iter().enumerate() {
                    path.push(i);
                    child.walk(place, path, visit);
                    path.pop();
                }
            }
            Kind::Shape { .. } => visit(self, place, path),
            Kind::Other => {}
        }
    }
    pub fn count(&self) -> usize {
        match &self.kind {
            Kind::Group(children) => children.iter().map(Self::count).sum(),
            Kind::Shape { .. } => 1,
            Kind::Other => 0,
        }
    }
}

/// A vinyl group with everything that belongs to its files
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub name: String,
    /// Always a group
    pub root: Layer,
    /// The .3so document it was read from
    pub document: Option<serde_json::Value>,
    /// The file "header" of the game, kept for saving
    pub header: Option<Vec<u8>>,
    /// The whole car this artwork belongs to
    pub livery: Option<car::Shared>,
    /// Paint of that car
    pub paint: Vec<paint::Material>,
    /// Pictures of the user, by the number their layers have as a logo
    pub pictures: own::Pictures,
}

impl Default for Project {
    fn default() -> Self {
        Self { name: "Untitled".into(), root: Layer::group("Project", Vec::new()), document: None, header: None, livery: None, paint: Vec::new(), pictures: own::Pictures::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements_come_back_from_their_matrix() {
        for (scale, rotation, skew) in [(DVec2::new(2.0, 0.5), 30.0, 0.0), (DVec2::new(1.0, -3.0), 200.0, 0.4), (DVec2::ONE, 0.0, -1.0)] {
            let t = Transform { position: DVec2::new(5.0, -7.0), scale, rotation, skew };
            let back = Transform::from_matrix(t.matrix());
            assert!(back.matrix().abs_diff_eq(t.matrix(), 1e-9), "{t:?} {back:?}");
        }
    }
}
