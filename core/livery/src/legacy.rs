//! Artwork as FH2, FH3 and Motorsport 5 to 7 store it: shapes without a state, masks as groups of their own.

use crate::{
    Kind, Layer, Result, Transform,
    game::{self, Item, middle},
};
use glam::DVec2;

/// These games keep numbers in smaller ranges; larger artwork gets a scaled group around it.
const FAR: f64 = 25_000.0;
const LARGE: f64 = 100.0;

fn is_mask(layer: &Layer) -> bool {
    matches!(layer.kind, Kind::Shape { mask: true, .. })
}

fn header(out: &mut Vec<u8>, marker: Option<u8>, groups: &[bool]) {
    out.extend(marker);
    let blocks = groups.len().div_ceil(8);
    out.extend((groups.len() as u16).to_le_bytes());
    out.extend((blocks as u16).to_le_bytes());
    out.extend([0, 0]);
    out.extend(groups.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |b, (i, g)| b | u8::from(*g) << i)));
}

fn kinds(items: &[Item]) -> Vec<bool> {
    items.iter().map(|i| match i { Item::Group(_) => true, Item::Shape(layer, _) => is_mask(layer) }).collect()
}

fn largest(items: &[Item]) -> f64 {
    items.iter().map(|i| match i {
        Item::Group(inner) => largest(inner),
        Item::Shape(_, t) => (t.position.abs().max_element() / FAR).max(t.scale.abs().max_element() / LARGE),
    }).fold(1.0, f64::max)
}

fn placement(out: &mut Vec<u8>, at: DVec2, scale: f64) {
    [at.x, at.y, scale, 0.0].iter().for_each(|v| out.extend((*v as f32).to_le_bytes()));
}

fn children(out: &mut Vec<u8>, items: &[Item], origin: DVec2, scale: f64) -> Result<()> {
    for item in items {
        match item {
            Item::Group(inner) => {
                let own = middle(inner) / scale;
                placement(out, own - origin, 1.0);
                let marker = if item.all_masked() { 0x60 } else if inner.len() > 1 { 0 } else { 0x20 };
                header(out, Some(marker), &kinds(inner));
                children(out, inner, own, scale)?;
            }
            Item::Shape(layer, place) => {
                if is_mask(layer) {
                    header(out, Some(0x60), &[false]);
                }
                let place = Transform { position: place.position / scale, scale: place.scale / scale, ..*place };
                let start = out.len();
                game::write_shape(out, layer, &place, origin)?;
                out[start] = 1;
            }
        }
    }
    Ok(())
}

/// The artwork of one side
pub(crate) fn write_side(out: &mut Vec<u8>, items: &[Item]) -> Result<()> {
    if u16::try_from(items.len()).is_err() {
        return crate::err("A group can hold at most 65535 layers");
    }
    let scale = largest(items).ceil();
    if scale > 1.0 {
        header(out, None, &[true]);
        placement(out, DVec2::ZERO, scale);
        header(out, Some(if items.len() > 1 { 0 } else { 0x20 }), &kinds(items));
    } else {
        header(out, None, &kinds(items));
    }
    children(out, items, DVec2::ZERO, scale)
}
