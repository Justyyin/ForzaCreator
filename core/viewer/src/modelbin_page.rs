//! Modelbin Editor: meshes, materials and bones of a model.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Source, Tab, ToolPage, command},
    layout_panel,
    materials_page::{material_editor, read_json},
    theme::{self, Kind, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    bundle::{OwnedBundle, tag},
    carbin::LODS,
    glam::Mat4,
    library,
    mesh::{Bone, Buffer, Layout, Mesh, ModelInfo, Skeleton, bucket},
    weather,
};
use std::path::PathBuf;

struct Open {
    source: Source,
    bundle: OwnedBundle,
    history: History<OwnedBundle>,
    view: View,
    selected: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Meshes,
    Materials,
    Skeleton,
    Layouts,
}

#[derive(Default)]
pub struct ModelbinPage {
    files: Vec<Open>,
    active: usize,
    search: String,
    parameter_search: String,
    message: String,
    copied: Option<Mat4>,
    rename: Option<(String, String)>,
}

const BUCKETS: [(u16, &str); 6] = [
    (bucket::OPAQUE, "Opaque"),
    (bucket::DECAL, "Decal"),
    (bucket::TRANSPARENT, "Transparent"),
    (bucket::SHADOW, "Shadow"),
    (bucket::NOT_SHADOW, "Not Shadow"),
    (bucket::ALPHA_TO_COVERAGE, "Alpha To Coverage"),
];

fn places(bundle: &OwnedBundle, kind: u32) -> Vec<usize> {
    (0..bundle.blobs.len()).filter(|i| bundle.blobs[*i].tag == kind).collect()
}
/// Names of the materials by their id.
fn materials(bundle: &OwnedBundle) -> Vec<(i16, String)> {
    let instances = bundle.blobs.iter().filter(|b| b.tag == tag::MATERIAL_INSTANCE).enumerate();
    instances.map(|(i, b)| (b.id().map_or(i as i16, |id| id as i16), b.name().unwrap_or_default())).collect()
}

impl ToolPage for ModelbinPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let list = self.files.iter().map(|f| (f, || f.bundle.write().map_err(|e| e.to_string())));
        list.flat_map(|(f, write)| kit::unsaved([(&f.source, &f.history, &write as _)])).collect()
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let source = Source::File(path);
        if let Some(i) = self.files.iter().position(|f| f.source == source) {
            self.active = i;
            return;
        }
        match source.read().and_then(|d| OwnedBundle::parse(&d).map_err(|e| e.to_string())) {
            Ok(bundle) => {
                self.message = format!("Bundle v{}.{}", bundle.version.0, bundle.version.1);
                let history = History::new(&bundle);
                // For pictures
                let layouts = std::env::var("FORZACREATOR_DEMO").is_ok_and(|d| d == "uv");
                let view = if layouts { View::Layouts } else { View::Meshes };
                self.files.push(Open { source, bundle, history, view, selected: 0 });
                self.active = self.files.len() - 1;
            }
            Err(e) => shared.error(format!("{}: {e}", source.name())),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.files.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop a .modelbin file here, or use Open";
                theme::empty_state(ui, rect, icon::CUBE, "No modelbin open", text, crate::pages::OPEN_HINT);
                return;
            }
            if self.files.len() > 1 {
                let names: Vec<String> =
                    self.files.iter().map(|f| f.source.name() + if f.history.dirty { " *" } else { "" }).collect();
                match kit::tab_bar(ui, &names, self.active) {
                    Some(Tab::Select(i)) => self.active = i,
                    Some(Tab::Close(i)) => {
                        self.files.remove(i);
                        self.active = self.active.min(self.files.len().saturating_sub(1));
                    }
                    None => {}
                }
            }
            let Some(file) = self.files.get_mut(self.active) else { return };
            ui.horizontal(|ui| {
                for (view, title) in [
                    (View::Meshes, "Meshes"),
                    (View::Materials, "Materials"),
                    (View::Skeleton, "Skeleton"),
                    (View::Layouts, "Vertex Layouts & Buffers"),
                ] {
                    if kit::pivot(ui, file.view == view, title) {
                        (file.view, file.selected) = (view, 0);
                    }
                }
            });
            match file.view {
                View::Layouts => kit::columns(ui, &[1.0], |ui, _| {
                    if let Some(key) = layouts(ui, shared, &mut file.bundle) {
                        file.history.changed(&file.bundle, &key);
                    }
                }),
                _ => kit::columns(ui, &[1.0, 1.8], |ui, i| if i == 0 { self.list(ui) } else { self.form(ui, shared) }),
            }
        });
        self.rename_dialog(ui);
    }
}

impl ModelbinPage {
    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "Open a .modelbin to change its meshes, materials, LOD levels, render flags and bones.";
        theme::page_header(ui, "Modelbin Editor", text, |ui| {
            if command(ui, icon::FILE_ARROW_UP, "Open", "Open one or more .modelbin files", true) || keys.open {
                for path in kit::pick_many("Modelbin", &["modelbin"]) {
                    shared.remember(&path, Page::ModelbinEditor);
                    self.open(&ui.ctx().clone(), shared, path);
                }
            }
            let loaded = !self.files.is_empty();
            let save = command(ui, icon::FLOPPY_DISK, "Save", "Save changes back to the opened file", loaded) || keys.save;
            let save_as =
                command(ui, icon::FLOPPY_DISK_BACK, "Save As", "Save the selected file under a new name or location", loaded) || keys.save_as;
            if save || save_as {
                self.save(shared, save_as);
            }
            if (command(ui, icon::X, "Close File", "Close the selected file", loaded) || keys.close) && loaded {
                self.files.remove(self.active);
                self.active = self.active.min(self.files.len().saturating_sub(1));
            }
            if command(ui, icon::X_SQUARE, "Close All", "Close every open file", loaded) {
                self.files.clear();
            }
            theme::separator(ui);
            if let Some(file) = self.files.get_mut(self.active) {
                file.history.buttons(ui, &mut file.bundle);
                let hint = "Repairs the weather data of a part built by an older version without building it again: the red vertex color gets \
                            the height of every vertex and a UV4 that repeats another layout gets the view from above";
                if command(ui, icon::CLOUD_RAIN, "Fix weather data", hint, true) {
                    match weather::repair(&mut file.bundle) {
                        Ok(0) => self.message = "The weather data of this file is already right.".into(),
                        Ok(n) => {
                            self.message = format!("Weather data repaired on {n} meshes. Save to keep it.");
                            file.history.changed(&file.bundle, "");
                        }
                        Err(e) => shared.error(e.to_string()),
                    }
                }
                if command(ui, icon::EYE, "Open in 3D Viewer", "Show the saved file in the 3D Viewer", !file.history.dirty)
                    && let Source::File(path) = &file.source
                {
                    shared.open_in(Page::Viewer, path.clone());
                }
            }
            let name = self.files.get(self.active).map(|f| f.source.name()).unwrap_or_default();
            kit::status(ui, &name, &self.message);
        });
    }

    fn save(&mut self, shared: &mut Shared, choose: bool) {
        let Some(file) = self.files.get_mut(self.active) else { return };
        let mut source = file.source.clone();
        if choose {
            let Some(path) = kit::pick_save(&source.name(), "Forza Modelbin", "modelbin") else { return };
            source = Source::File(path);
        }
        match file.bundle.write().map_err(|e| e.to_string()).and_then(|d| source.write(&d)) {
            Ok(()) => {
                self.message = format!("Saved: {}", source.name());
                file.source = source;
                file.history.dirty = false;
            }
            Err(e) => shared.error(e),
        }
    }

    fn list(&mut self, ui: &mut Ui) {
        let Some(file) = self.files.get_mut(self.active) else { return };
        kit::search_field(ui, &mut self.search, "Search");
        let term = self.search.trim().to_lowercase();
        let mut rows: Vec<(usize, String, String)> = Vec::new();
        match file.view {
            View::Meshes => {
                let names = materials(&file.bundle);
                for (n, i) in places(&file.bundle, tag::MESH).into_iter().enumerate() {
                    let blob = &file.bundle.blobs[i];
                    let detail = Mesh::read(blob).map_or("cannot be read".into(), |m| {
                        let material = names.iter().find(|x| x.0 == m.material()).map_or("no material", |x| x.1.as_str());
                        let lods: Vec<&str> = LODS.iter().enumerate().filter(|(b, _)| m.lods >> b & 1 == 1).map(|l| *l.1).collect();
                        format!("{material}  ·  {} triangles  ·  {}", m.triangle_count, lods.join(" "))
                    });
                    rows.push((n, blob.name().unwrap_or_default(), detail));
                }
            }
            View::Materials => {
                for (n, (id, name)) in materials(&file.bundle).into_iter().enumerate() {
                    rows.push((n, name, format!("Material ID {id}")));
                }
            }
            _ => {
                if let Some(skeleton) = file.bundle.first(tag::SKELETON).and_then(|b| Skeleton::read(b).ok()) {
                    let parent = |b: &Bone| usize::try_from(b.parent).ok().and_then(|p| skeleton.bones.get(p)).map_or("", |p| p.name.as_str());
                    rows = skeleton.bones.iter().enumerate().map(|(i, b)| (i, b.name.clone(), parent(b).to_owned())).collect();
                }
            }
        }
        rows.retain(|r| format!("{} {}", r.1, r.2).to_lowercase().contains(&term));
        kit::label(ui, &format!("{} entries", rows.len()));
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, rows.len(), |ui, range| {
            for (i, title, detail) in &rows[range] {
                let title = if title.is_empty() { "(unnamed)" } else { title };
                if kit::list_row(ui, file.selected == *i, title, detail).clicked() {
                    file.selected = *i;
                }
            }
        });
    }

    fn form(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(file) = self.files.get_mut(self.active) else { return };
        let mut change: Option<String> = None;
        match file.view {
            View::Meshes => {
                let Some(place) = places(&file.bundle, tag::MESH).get(file.selected).copied() else {
                    ui.label("Select a mesh");
                    return;
                };
                let names = materials(&file.bundle);
                let bones: Vec<String> = file
                    .bundle
                    .first(tag::SKELETON)
                    .and_then(|b| Skeleton::read(b).ok())
                    .map(|s| s.bones.into_iter().map(|b| b.name).collect())
                    .unwrap_or_default();
                let blob = &mut file.bundle.blobs[place];
                let Ok(mut mesh) = Mesh::read(blob) else {
                    ui.label("This mesh cannot be read");
                    return;
                };
                let before = mesh.clone();
                let mut name = blob.name().unwrap_or_default();
                ScrollArea::vertical().id_salt("mesh").auto_shrink(false).show(ui, |ui| {
                    ui.push_id(place, |ui| {
                        kit::label(ui, "Name");
                        let width = ui.available_width();
                        if kit::text_field(ui, &mut name, width, "") {
                            blob.set_name(&name);
                            change = Some(format!("name{place}"));
                        }
                        mesh_form(ui, &mut mesh, &names, &bones);
                    });
                });
                if mesh != before {
                    match mesh.write(blob) {
                        Ok(()) => change = Some(format!("mesh{place}")),
                        Err(e) => shared.error(e.to_string()),
                    }
                }
            }
            View::Materials => {
                let Some(place) = places(&file.bundle, tag::MATERIAL_INSTANCE).get(file.selected).copied() else {
                    ui.label("Select a material");
                    return;
                };
                let blob = &mut file.bundle.blobs[place];
                let name = blob.name().unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    ui.label(strong(name.clone(), 16.0));
                    if theme::button(ui, icon::PENCIL_SIMPLE, "Rename", Kind::Ghost).clicked() {
                        self.rename = Some((name.clone(), name.clone()));
                    }
                    if theme::button(ui, icon::EXPORT, "Save to JSON", Kind::Ghost).on_hover_text("Save this material to a JSON file").clicked()
                        && let Some(path) = kit::pick_save(&format!("{name}.json"), "JSON File", "json")
                    {
                        let one = library::Materials::from([(name.clone(), blob.clone())]);
                        match kit::write_file(&path, library::write(&one).as_bytes()) {
                            Ok(()) => shared.saved(&path),
                            Err(e) => shared.error(e),
                        }
                    }
                    let hint = "Replace this material with one from a JSON file. The meshes keep their assignment";
                    if theme::button(ui, icon::FILE_ARROW_UP, "Replace JSON", Kind::Ghost).on_hover_text(hint).clicked()
                        && let Some(path) = kit::pick("JSON File", &["json"])
                    {
                        match read_json(&path) {
                            Ok(all) => {
                                // The own name first, so a file with several materials can be applied to all of them.
                                let chosen = all.get(&name).or_else(|| all.values().next()).cloned();
                                if let Some(new) = chosen {
                                    blob.set_name(&new.name().unwrap_or_else(|| name.clone()));
                                    blob.data = new.data;
                                    change = Some(String::new());
                                }
                            }
                            Err(e) => shared.error(e),
                        }
                    }
                });
                match OwnedBundle::parse(&blob.data) {
                    Ok(mut inner) => {
                        let key = ui.push_id(place, |ui| material_editor(ui, &mut inner, &mut self.parameter_search)).inner;
                        if let Some(key) = key {
                            match inner.write() {
                                Ok(data) => {
                                    blob.data = data;
                                    change = Some(if key.is_empty() { key } else { format!("{place}{key}") });
                                }
                                Err(e) => shared.error(e.to_string()),
                            }
                        }
                    }
                    Err(_) => {
                        ui.label("This is an empty placeholder material without content.");
                    }
                }
            }
            _ => {
                let Some(blob) = file.bundle.first_mut(tag::SKELETON) else {
                    ui.label("This modelbin has no skeleton");
                    return;
                };
                let Ok(mut skeleton) = Skeleton::read(blob) else {
                    ui.label("The skeleton cannot be read");
                    return;
                };
                let before = skeleton.clone();
                ScrollArea::vertical().id_salt("bone").auto_shrink(false).show(ui, |ui| {
                    bones(ui, &mut skeleton, &mut file.selected, &mut self.copied);
                });
                if skeleton != before {
                    match skeleton.write(blob) {
                        Ok(()) => change = Some(format!("bone{}{}", file.selected, skeleton.bones.len())),
                        Err(e) => shared.error(e.to_string()),
                    }
                }
            }
        }
        if let Some(key) = change {
            file.history.changed(&file.bundle, &key);
        }
    }

    fn rename_dialog(&mut self, ui: &mut Ui) {
        let Some((old, new)) = &mut self.rename else { return };
        let answer = kit::dialog(&ui.ctx().clone(), "Rename Material", "Rename", !new.trim().is_empty(), |ui| {
            ui.label("The carbin finds materials by their name. Change it there too if it lists this one.");
            let width = ui.available_width();
            kit::text_field(ui, new, width, "");
        });
        let Some(accepted) = answer else { return };
        if accepted && let Some(file) = self.files.get_mut(self.active) {
            for blob in file.bundle.blobs.iter_mut().filter(|b| b.tag == tag::MATERIAL_INSTANCE) {
                if blob.name().as_deref() == Some(old) {
                    blob.set_name(new.trim());
                }
            }
            file.history.changed(&file.bundle, "");
        }
        self.rename = None;
    }
}

fn mesh_form(ui: &mut Ui, mesh: &mut Mesh, names: &[(i16, String)], bones: &[String]) {
    const W: f32 = 140.0;
    kit::heading(ui, "Material & Bone");
    kit::row(ui, W, "Material", |ui| {
        let mut id = mesh.material();
        let text = names.iter().find(|n| n.0 == id).map_or_else(|| id.to_string(), |n| n.1.clone());
        egui::ComboBox::from_id_salt("material").width(ui.available_width() - 100.0).selected_text(text).show_ui(ui, |ui| {
            ui.selectable_value(&mut id, -1, "(none)");
            for (value, name) in names {
                ui.selectable_value(&mut id, *value, name);
            }
        });
        if id != mesh.material() {
            mesh.set_material(id);
        }
    });
    kit::row(ui, W, "Rigid Bone", |ui| {
        kit::integer(ui, &mut mesh.bone, 70.0);
        let text = usize::try_from(mesh.bone).ok().and_then(|b| bones.get(b)).map_or("(none)", String::as_str).to_owned();
        egui::ComboBox::from_id_salt("bone").width(ui.available_width() - 100.0).selected_text(text).show_ui(ui, |ui| {
            for (i, name) in bones.iter().enumerate() {
                ui.selectable_value(&mut mesh.bone, i as i16, name);
            }
        });
    });
    kit::heading(ui, "LOD Flags");
    ui.horizontal_wrapped(|ui| {
        let mut flags = u32::from(mesh.lods);
        for (i, name) in LODS.iter().enumerate() {
            kit::bit(ui, &mut flags, 1 << i, name);
        }
        mesh.lods = flags as u16;
    });
    kit::heading(ui, "Bucket Flags");
    ui.horizontal_wrapped(|ui| {
        let mut flags = u32::from(mesh.bucket);
        for (mask, name) in BUCKETS {
            kit::bit(ui, &mut flags, mask.into(), name);
        }
        mesh.bucket = flags as u16;
    });
    kit::heading(ui, "Position Transforms");
    for (name, value) in [("Scale", &mut mesh.scale), ("Translate", &mut mesh.translate)] {
        kit::row(ui, W, name, |ui| four(ui, name, value.as_mut()));
    }
    egui::CollapsingHeader::new("UV Coord Transforms").show(ui, |ui| {
        kit::label(ui, "Offset U, scale U, offset V, scale V");
        for (i, value) in mesh.uv_transforms.iter_mut().enumerate() {
            kit::row(ui, W, &format!("TexCoord {i}"), |ui| four(ui, &format!("uv{i}"), value.as_mut()));
        }
    });
    egui::CollapsingHeader::new("Other Properties").show(ui, |ui| {
        kit::row(ui, W, "Morph damage", |ui| theme::switch(ui, &mut mesh.morph_damage));
        kit::row(ui, W, "Bucket order", |ui| kit::integer(ui, &mut mesh.bucket_order, 100.0));
        kit::row(ui, W, "Source mesh", |ui| kit::integer(ui, &mut mesh.source_mesh, 100.0));
        for (name, value) in [
            ("Index count", mesh.index_count.to_string()),
            ("Triangles", mesh.triangle_count.to_string()),
            ("Vertices", mesh.vertex_count.to_string()),
            ("Vertex layout", mesh.layout.to_string()),
            ("Morph targets", mesh.morph_targets.to_string()),
        ] {
            kit::row(ui, W, name, |ui| ui.label(value));
        }
    });
}

fn four(ui: &mut Ui, id: &str, values: &mut [f32; 4]) {
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - 40.0) / 4.0).clamp(60.0, 120.0);
            for value in values {
                kit::number32(ui, value, width);
            }
        })
    });
}

fn bones(ui: &mut Ui, skeleton: &mut Skeleton, selected: &mut usize, copied: &mut Option<Mat4>) {
    ui.horizontal(|ui| {
        if theme::button(ui, icon::PLUS, "Add Bone", Kind::Standard).on_hover_text("Add a new bone").clicked() {
            let parent = if skeleton.bones.is_empty() { -1 } else { *selected as i16 };
            skeleton.bones.push(Bone { name: "newBone".into(), parent, ..Bone::default() });
            *selected = skeleton.bones.len() - 1;
        }
        // Bones are used by their number, so only the last one can go without breaking others.
        let last = !skeleton.bones.is_empty() && *selected == skeleton.bones.len() - 1;
        ui.add_enabled_ui(last, |ui| {
            let hint = "Delete the selected bone. Only the last bone can be deleted, because meshes refer to bones by number";
            if theme::button(ui, icon::TRASH, "Delete Bone", Kind::Standard).on_hover_text(hint).clicked() {
                skeleton.bones.pop();
                *selected = selected.saturating_sub(1);
            }
        });
    });
    let Some(bone) = skeleton.bones.get_mut(*selected) else {
        ui.label("Select a bone");
        return;
    };
    ui.push_id(*selected, |ui| {
        ui.label(strong("Bone Properties", 16.0));
        kit::row(ui, 120.0, "Name", |ui| {
            let width = ui.available_width();
            kit::text_field(ui, &mut bone.name, width, "")
        });
        for (name, value) in [("Parent Index", &mut bone.parent), ("First Child", &mut bone.first_child), ("Next Sibling", &mut bone.next)] {
            kit::row(ui, 120.0, name, |ui| kit::integer(ui, value, 100.0));
        }
        kit::heading(ui, "Transform Matrix (row-major)");
        ui.horizontal(|ui| {
            if theme::button(ui, icon::COPY, "Copy Bone Matrix", Kind::Ghost).clicked() {
                *copied = Some(bone.matrix);
            }
            ui.add_enabled_ui(copied.is_some(), |ui| {
                if theme::button(ui, icon::CLIPBOARD, "Paste Bone Matrix", Kind::Ghost).clicked()
                    && let Some(m) = copied
                {
                    bone.matrix = *m;
                }
            });
        });
        let mut rows = bone.matrix.to_cols_array_2d();
        for (i, row) in rows.iter_mut().enumerate() {
            four(ui, &format!("row{i}"), row);
        }
        bone.matrix = Mat4::from_cols_array_2d(&rows);
    });
}

/// Returns the changed place for the undo history.
fn layouts(ui: &mut Ui, shared: &mut Shared, bundle: &mut OwnedBundle) -> Option<String> {
    let mut changed = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        if let Some(info) = bundle.first(tag::MODEL).and_then(|b| ModelInfo::read(b).ok()) {
            ui.label(strong("Counts", 14.0));
            ui.label(format!(
                "Meshes {}  ·  Buffers {}  ·  Vertex layouts {}  ·  Materials {}  ·  LOD {} to {}",
                info.meshes, info.buffers, info.layouts, info.materials, info.min_lod, info.max_lod
            ));
        }
        let meshes: Vec<(String, Mesh)> = places(bundle, tag::MESH)
            .into_iter()
            .filter_map(|i| Some((bundle.blobs[i].name().unwrap_or_default(), Mesh::read(&bundle.blobs[i]).ok()?)))
            .collect();
        for place in places(bundle, tag::VERTEX_LAYOUT) {
            let blob = &mut bundle.blobs[place];
            let Ok(mut layout) = Layout::read(blob) else { continue };
            let id = blob.id().unwrap_or(0);
            let users: Vec<_> = meshes.iter().filter(|m| m.1.layout == id as i32).collect();
            let mut strides: Vec<(u32, u32)> = users.iter().flat_map(|m| &m.1.streams).map(|s| (s.slot, s.stride)).collect();
            strides.sort();
            strides.dedup();
            let title = format!("Vertex layout {id}: {} elements, used by {} meshes", layout.elements.len(), users.len());
            let open = meshes.len() < 20;
            egui::CollapsingHeader::new(strong(title, 13.0)).id_salt(place).default_open(open).show(ui, |ui| {
                let names: Vec<&str> = users.iter().map(|m| m.0.as_str()).collect();
                ui.add(egui::Label::new(RichText::new(names.join("  ·  ")).size(12.0)).truncate());
                if layout_panel::show(ui, shared, &mut layout, &strides) {
                    match layout.write(blob) {
                        Ok(()) => changed = Some(format!("layout{place}")),
                        Err(e) => shared.error(e.to_string()),
                    }
                }
            });
        }
        kit::heading(ui, "Buffers");
        egui::Grid::new("buffers").striped(true).num_columns(5).spacing([24.0, 6.0]).show(ui, |ui| {
            for title in ["Kind", "ID", "Elements", "Stride", "Bytes"] {
                ui.label(strong(title, 12.0));
            }
            ui.end_row();
            for (kind, name) in [
                (tag::INDEX_BUFFER, "Index"),
                (tag::VERTEX_BUFFER, "Vertex"),
                (tag::MORPH_BUFFER, "Morph"),
                (tag::SKIN, "Skin"),
            ] {
                for blob in bundle.blobs.iter().filter(|b| b.tag == kind) {
                    let Ok(buffer) = Buffer::read(blob) else { continue };
                    ui.label(name);
                    ui.label(blob.id().map(|i| i as i32).unwrap_or(0).to_string());
                    ui.label(RichText::new(buffer.count().to_string()).monospace());
                    ui.label(buffer.stride.to_string());
                    ui.label(buffer.data.len().to_string());
                    ui.end_row();
                }
            }
        });
    });
    changed
}
