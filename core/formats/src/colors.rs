//! Manufacturer colours: the paint choices the game offers for a car.

use crate::{
    Result, err,
    bundle::{OwnedBlob, OwnedBundle, tag},
    codec::{self, Codec},
};
use glam::Vec3;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Colors {
    pub version: (u8, u8),
    pub groups: Vec<Group>,
    /// FH6 files come in two layouts; this one stores a second colour list per group.
    pub secondary_layout: bool,
    pub trailing: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub entries: Vec<Entry>,
    pub secondary: Vec<Entry>,
    pub primary_present: u8,
    pub primary_color: Vec3,
    pub zero: u8,
    pub secondary_present: u8,
    pub secondary_color: Vec3,
    /// A zero byte between two groups
    pub gap: bool,
}
impl Default for Group {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            secondary: Vec::new(),
            primary_present: 1,
            primary_color: Vec3::ZERO,
            zero: 0,
            secondary_present: 1,
            secondary_color: Vec3::ZERO,
            gap: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entry {
    /// Names of the painted parts, from version 2
    pub parts: Vec<String>,
    /// Painted materials as bits, before version 2
    pub mask: u32,
    pub color: Vec3,
    pub path: String,
}

impl Group {
    /// The paint of a surface, or none when this choice leaves it as it is. `text` holds the lower-case names
    /// of the mesh, its material and the file the material is based on.
    pub fn paint(&self, text: &str, material: Option<usize>, body: bool) -> Option<Vec3> {
        let named = |token: &str| {
            let token = token.trim().replace('\\', "/").to_lowercase();
            let leaf = token.rsplit('/').next().unwrap_or("");
            let leaf = leaf.rsplit_once('.').map_or(leaf, |l| l.0);
            !leaf.is_empty() && text.split([' ', '/', '.']).any(|word| word == leaf)
        };
        let masked = |e: &Entry| material.is_some_and(|m| m < 32 && e.mask >> m & 1 == 1);
        let own = self.entries.iter().find(|e| e.parts.iter().any(|p| named(p)) || masked(e));
        own.or_else(|| self.entries.first().filter(|_| body)).map(|e| e.color)
    }
}

impl Colors {
    pub fn new(major: u8) -> Self {
        Self { version: (major, 0), groups: vec![Group::default()], ..Self::default() }
    }
    pub fn names_parts(&self) -> bool {
        self.version >= (2, 0)
    }

    pub fn parse(blob: &OwnedBlob) -> Result<Self> {
        let version = blob.version;
        let read = |secondary: bool| {
            codec::read(&blob.data, |c, s: &mut Colors| {
                (s.version, s.secondary_layout) = (version, secondary);
                format(c, s)
            })
        };
        if version >= (2, 0)
            && let Ok((colors, _)) = read(true)
        {
            return Ok(colors);
        }
        Ok(read(false).or_else(|e| err(format!("Manufacturer colors, {}", e.0)))?.0)
    }

    /// Puts the colours into the bundle they came from.
    pub fn store(&self, bundle: &mut OwnedBundle) -> Result<()> {
        if self.groups.len() > 255 || self.groups.iter().any(|g| g.entries.len() > 255 || g.secondary.len() > 255) {
            return err("A file can hold 255 groups with 255 entries each");
        }
        if self.secondary_layout && self.groups.iter().any(|g| g.entries.is_empty()) {
            return err("In this file every group needs at least one entry. Remove the empty groups first.");
        }
        let data = codec::write(&mut self.clone(), format)?;
        match bundle.first_mut(tag::MANUFACTURER_COLORS) {
            Some(blob) => blob.data = data,
            None => {
                bundle.blobs.push(OwnedBlob { tag: tag::MANUFACTURER_COLORS, version: self.version, data, ..Default::default() })
            }
        }
        Ok(())
    }
}

fn list(c: &mut Codec, entries: &mut Vec<Entry>, each: impl FnMut(&mut Codec, &mut Entry) -> Result<()>) -> Result<()> {
    let mut count = entries.len() as u8;
    c.u8(&mut count)?;
    // The closure works for any codec lifetime, `entries` needs one.
    let mut each = each;
    c.entries(entries, count.into(), |c, e| each(c, e))
}

fn format(c: &mut Codec, s: &mut Colors) -> Result<()> {
    let (version, secondary) = (s.version, s.secondary_layout);
    let mut count = s.groups.len() as u8;
    c.u8(&mut count)?;
    let mut left = count;
    c.entries(&mut s.groups, count.into(), |c, g| {
        left = left.saturating_sub(1);
        list(c, &mut g.entries, |c, e| {
            if version >= (2, 0) {
                c.list(&mut e.parts, 1, |c, p| c.string7(p))?;
            } else if version >= (1, 1) {
                c.u32(&mut e.mask)?;
            } else {
                let mut mask = e.mask as u16;
                c.u16(&mut mask)?;
                e.mask = mask.into();
            }
            c.vec3(&mut e.color)?;
            c.string7(&mut e.path)
        })?;
        if version < (2, 0) {
            return Ok(());
        }
        if secondary {
            if g.entries.is_empty() {
                return err("Group without entries");
            }
            list(c, &mut g.secondary, |c, e| {
                c.vec3(&mut e.color)?;
                c.string7(&mut e.path)
            })?;
            if let Codec::Read(r) = c {
                g.gap = left > 0 && r.clone().u8() == Ok(0);
            }
            return if g.gap { c.u8(&mut 0) } else { Ok(()) };
        }
        if matches!(c, Codec::Read(r) if r.remaining() < 27) {
            return Ok(());
        }
        c.u8(&mut g.primary_present)?;
        c.vec3(&mut g.primary_color)?;
        c.u8(&mut g.zero)?;
        c.u8(&mut g.secondary_present)?;
        c.vec3(&mut g.secondary_color)
    })?;
    c.rest(&mut s.trailing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paint_finds_its_surfaces() {
        let entry = |parts: &[&str], mask, color| Entry { parts: parts.iter().map(|p| p.to_string()).collect(), mask, color, path: String::new() };
        let group = Group {
            entries: vec![entry(&["carpaint"], 0, Vec3::X), entry(&["carpaint_secondary"], 0, Vec3::Y), entry(&[], 4, Vec3::Z)],
            ..Group::default()
        };
        assert_eq!(group.paint("hood carpaint media/carpaint.materialbin", None, true), Some(Vec3::X));
        assert_eq!(group.paint("roof carpaint_secondary", None, true), Some(Vec3::Y));
        assert_eq!(group.paint("trim plastic", Some(2), false), Some(Vec3::Z));
        assert_eq!(group.paint("trim plastic", Some(1), false), None);
    }
}
