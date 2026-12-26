//! Vertex layouts of a modelbin: which data a vertex has, in which order and format.

use crate::{
    app::Shared,
    kit,
    theme::{self, Kind, palette},
};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::mesh::{Element, Layout};
use serde::{Deserialize, Serialize};

/// Number of the format, its name and its size in bytes
const FORMATS: [(i32, &str, usize); 13] = [
    (2, "R32G32B32A32 Float", 16),
    (6, "R32G32B32 Float", 12),
    (10, "R16G16B16A16 Float", 8),
    (11, "R16G16B16A16 UNorm", 8),
    (13, "R16G16B16A16 SNorm", 8),
    (16, "R32G32 Float", 8),
    (24, "R10G10B10A2 UNorm", 4),
    (28, "R8G8B8A8 UNorm", 4),
    (31, "R8G8B8A8 SNorm", 4),
    (34, "R16G16 Float", 4),
    (35, "R16G16 UNorm", 4),
    (37, "R16G16 SNorm", 4),
    (87, "B8G8R8A8 UNorm", 4),
];

/// A layout as it is stored in a JSON file
#[derive(Serialize, Deserialize)]
struct Stored {
    names: Vec<String>,
    /// Name, index, slot, slot class, format, offset, step
    elements: Vec<[i32; 7]>,
    packed: Vec<i32>,
    flags: u32,
}

fn write(layout: &Layout) -> String {
    let row = |e: &Element| [e.name.into(), e.index.into(), e.slot.into(), e.slot_class.into(), e.format, e.offset, e.step];
    let stored = Stored {
        names: layout.names.clone(),
        elements: layout.elements.iter().map(row).collect(),
        packed: layout.packed.clone(),
        flags: layout.flags,
    };
    serde_json::to_string_pretty(&stored).unwrap_or_default()
}

/// Reads a stored layout into one of a file. Whether there is a second format list depends on the file.
fn read(text: &str, into: &mut Layout) -> Result<(), String> {
    let stored: Stored = serde_json::from_str(text).map_err(|e| format!("This is not a stored vertex layout: {e}"))?;
    let mut elements = Vec::new();
    for e in &stored.elements {
        let small = |i: usize| i16::try_from(e[i]).map_err(|_| "The stored vertex layout is damaged".to_owned());
        let name = small(0)?;
        if usize::try_from(name).ok().and_then(|n| stored.names.get(n)).is_none() {
            return Err("The stored vertex layout is damaged".into());
        }
        let (index, slot, slot_class) = (small(1)?, small(2)?, small(3)?);
        elements.push(Element { name, index, slot, slot_class, format: e[4], offset: e[5], step: e[6] });
    }
    if !into.packed.is_empty() {
        if stored.packed.len() != elements.len() {
            return Err("The layout comes from an older game and has no second format list, which this file needs".into());
        }
        into.packed = stored.packed;
    }
    (into.names, into.elements, into.flags) = (stored.names, elements, stored.flags);
    Ok(())
}

/// The flags tell the game which channels exist.
fn flags(layout: &Layout) -> u32 {
    let bits = layout.elements.iter().map(|e| match (layout.name_of(e), e.index) {
        ("TEXCOORD", i @ 0..=5) => 1 << i,
        ("TANGENT", i @ 0..=4) => 1 << (i + 5),
        ("COLOR", 0) => 0x400,
        _ => 0,
    });
    bits.fold(0, |a, b| a | b)
}

/// Bytes of a vertex in a slot, if all formats are known
fn stride(layout: &Layout, slot: i16) -> Option<usize> {
    let sizes = layout.elements.iter().filter(|e| e.slot == slot).map(|e| FORMATS.iter().find(|f| f.0 == e.format).map(|f| f.2));
    sizes.sum()
}

/// Returns whether something was changed. `strides` are the sizes of a vertex that the meshes with this layout use, by slot.
pub fn show(ui: &mut Ui, shared: &mut Shared, layout: &mut Layout, strides: &[(u32, u32)]) -> bool {
    let before = layout.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label("Flags");
        ui.label(RichText::new(format!("0x{:X}", layout.flags)).monospace());
        if theme::button(ui, "", "Recompute", Kind::Ghost).on_hover_text("Sets the flags to match the elements. FH3 and FH4 files usually have 0x4FF, with one bit more").clicked() {
            layout.flags = flags(layout);
        }
        if theme::button(ui, icon::EXPORT, "Save to JSON", Kind::Ghost).clicked()
            && let Some(path) = kit::pick_save("layout.json", "JSON File", "json")
        {
            match kit::write_file(&path, write(layout).as_bytes()) {
                Ok(()) => shared.saved(&path),
                Err(e) => shared.error(e),
            }
        }
        if theme::button(ui, icon::FILE_ARROW_UP, "Load JSON", Kind::Ghost).clicked()
            && let Some(path) = kit::pick("JSON File", &["json"])
        {
            let result = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| read(&t, layout));
            if let Err(e) = result {
                shared.error(e);
            }
        }
    });
    let (mut remove, mut moved) = (None, None);
    let names = layout.names.clone();
    let count = layout.elements.len();
    egui::Grid::new("elements").striped(true).num_columns(7).spacing([10.0, 4.0]).show(ui, |ui| {
        for title in ["Meaning", "Index", "Slot", "Format", "Offset", "Packed format", ""] {
            ui.label(theme::strong(title, 12.0));
        }
        ui.end_row();
        for (i, e) in layout.elements.iter_mut().enumerate() {
            let name = names.get(e.name as usize).map_or("?", String::as_str);
            egui::ComboBox::from_id_salt(("name", i)).selected_text(name).show_ui(ui, |ui| {
                for (n, name) in names.iter().enumerate() {
                    ui.selectable_value(&mut e.name, n as i16, name);
                }
            });
            ui.add(egui::DragValue::new(&mut e.index).range(0..=15));
            ui.add(egui::DragValue::new(&mut e.slot).range(0..=7));
            let known = FORMATS.iter().find(|f| f.0 == e.format).map_or_else(|| format!("Format {}", e.format), |f| f.1.to_owned());
            egui::ComboBox::from_id_salt(("format", i)).width(170.0).selected_text(known).show_ui(ui, |ui| {
                for (number, name, _) in FORMATS {
                    ui.selectable_value(&mut e.format, number, name);
                }
            });
            ui.add(egui::DragValue::new(&mut e.offset).range(-1..=255)).on_hover_text("-1: directly after the element before it");
            match layout.packed.get_mut(i) {
                Some(packed) => ui.add(egui::DragValue::new(packed).range(0..=255)),
                None => ui.label("–"),
            };
            ui.horizontal(|ui| {
                ui.add_enabled_ui(i > 0, |ui| {
                    if ui.small_button(icon::ARROW_UP).clicked() {
                        moved = Some((i, i - 1));
                    }
                });
                ui.add_enabled_ui(i + 1 < count, |ui| {
                    if ui.small_button(icon::ARROW_DOWN).clicked() {
                        moved = Some((i, i + 1));
                    }
                });
                if ui.small_button(icon::TRASH).on_hover_text("Remove").clicked() {
                    remove = Some(i);
                }
            });
            ui.end_row();
        }
    });
    if let Some((a, b)) = moved {
        layout.elements.swap(a, b);
        if layout.packed.len() == count {
            layout.packed.swap(a, b);
        }
    }
    if let Some(i) = remove {
        layout.elements.remove(i);
        if layout.packed.len() == count {
            layout.packed.remove(i);
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Add Element", |ui| {
            for name in ["TEXCOORD", "TANGENT", "COLOR", "NORMAL", "POSITION"] {
                if ui.button(name).clicked() {
                    add(layout, name);
                    ui.close();
                }
            }
        });
        for (slot, size) in strides {
            let now = stride(layout, *slot as i16);
            if now != Some(*size as usize) {
                let now = now.map_or("an unknown number of".into(), |n| n.to_string());
                let text = format!("Slot {slot}: the layout has {now} bytes, the vertices in the file have {size}. The model would be drawn wrong.");
                ui.label(RichText::new(text).size(12.0).color(palette(ui).critical));
            }
        }
    });
    *layout != before
}

fn add(layout: &mut Layout, name: &str) {
    let place = layout.names.iter().position(|n| n == name).unwrap_or_else(|| {
        layout.names.push(name.into());
        layout.names.len() - 1
    }) as i16;
    let index = layout.elements.iter().filter(|e| e.name == place).map(|e| e.index + 1).max().unwrap_or(0);
    // Formats the game uses for these, with their number in the second list
    let (format, packed, slot) = match name {
        "TEXCOORD" => (35, 46, 1),
        "TANGENT" => (24, 48, 1),
        "COLOR" => (28, 22, 1),
        "NORMAL" => (37, 52, 1),
        _ => (13, 49, 0),
    };
    if layout.packed.len() == layout.elements.len() && !(layout.packed.is_empty() && !layout.elements.is_empty()) {
        layout.packed.push(packed);
    }
    layout.elements.push(Element { name: place, index, slot, format, offset: -1, ..Element::default() });
    // FH4 files have a bit without an element, so nothing is taken away.
    layout.flags |= flags(layout);
}

#[cfg(test)]
mod tests {
    use super::*;
    use forzacreator_formats::bundle::{OwnedBundle, tag};

    #[test]
    fn layouts_of_the_games_are_understood() {
        for game in ["fh4", "fh5", "fh6", "fm2023"] {
            let path = format!("{}/../formats/tests/data/ref_{game}.modelbin", env!("CARGO_MANIFEST_DIR"));
            let bundle = OwnedBundle::parse(&std::fs::read(path).unwrap()).unwrap();
            let layout = Layout::read(bundle.first(tag::VERTEX_LAYOUT).unwrap()).unwrap();
            // The original writes the third tangent into FH3 and FH4 files although there are two.
            let extra = if game == "fh4" { 0x80 } else { 0 };
            assert_eq!(flags(&layout) | extra, layout.flags, "{game}");
            let mut other = Layout { packed: layout.packed.clone(), ..Layout::default() };
            read(&write(&layout), &mut other).unwrap();
            assert_eq!((&other.names, &other.elements, &other.packed), (&layout.names, &layout.elements, &layout.packed));
            let before = stride(&layout, 1).unwrap();
            add(&mut other, "TEXCOORD");
            assert_eq!(stride(&other, 1), Some(before + 4));
            assert_eq!(other.packed.len(), if layout.packed.is_empty() { 0 } else { other.elements.len() });
        }
        assert!(read("{}", &mut Layout::default()).is_err());
    }
}
