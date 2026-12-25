//! Modelbin Creator: builds modelbins from models of 3D programs.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, Job, ToolPage, command},
    materials_page::{game_combo, load_library},
    theme::{self, Kind, strong},
};
use eframe::egui::{self, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    builder::{self, Game, Object, Options, shared_radius},
    carbin::Effects,
    convert::TARGETS,
    geometry::{CREASE_ANGLE, Geometry, smooth_normals, tangents, weather_color, weather_uvs},
    glam::{EulerRot, Mat4, Quat, Vec3, Vec4},
    import,
    library::Materials,
    mesh::bucket,
};
use std::path::{Path, PathBuf};

struct Item {
    geometry: Geometry,
    include: bool,
    bucket: u16,
    /// Empty: all chosen levels
    lod: Option<u8>,
}

/// Decimals with a switch, as the page shows them.
#[derive(Clone)]
struct Settings {
    game: Game,
    lods: [bool; 6],
    single_mesh: bool,
    shadows: bool,
    recalculate: bool,
    crease: f32,
    flip: [bool; 3],
    flip_faces: bool,
    flip_uv: [bool; 2],
    scale: f32,
    offset: Vec3,
    rotation: Vec3,
    interior: bool,
    keep_colors: bool,
    keep_rain_uv: bool,
    livery: bool,
    separate: bool,
    effects: Effects,
}

pub struct CreatorPage {
    source: Option<PathBuf>,
    items: Vec<Item>,
    selected: usize,
    settings: Settings,
    library: Option<(Game, Materials)>,
    search: String,
    loading: Option<Job<Result<Vec<Geometry>, String>>>,
    building: Option<Job<Result<Vec<PathBuf>, String>>>,
    message: String,
    /// Last result, for the viewer
    result: Vec<PathBuf>,
}

impl Default for CreatorPage {
    fn default() -> Self {
        Self {
            source: None,
            items: Vec::new(),
            selected: 0,
            settings: Settings {
                game: Game::Fh6,
                lods: [true; 6],
                single_mesh: false,
                shadows: true,
                recalculate: false,
                crease: CREASE_ANGLE,
                flip: [false; 3],
                flip_faces: false,
                flip_uv: [false; 2],
                scale: 1.0,
                offset: Vec3::ZERO,
                rotation: Vec3::ZERO,
                interior: false,
                keep_colors: true,
                keep_rain_uv: false,
                livery: true,
                separate: false,
                effects: Effects::for_part(false),
            },
            library: None,
            search: String::new(),
            loading: None,
            building: None,
            message: String::new(),
            result: Vec::new(),
        }
    }
}

/// "hood_LOD2" belongs to level 2 only.
fn lod_of(name: &str) -> Option<u8> {
    let upper = name.to_uppercase();
    let digit = upper.split("LOD").nth(1)?.chars().next()?.to_digit(10)?;
    (digit <= 5).then_some(digit as u8)
}

fn is_glass(name: &str) -> bool {
    let name = name.to_lowercase();
    ["glass", "window", "windshield", "lens"].iter().any(|w| name.contains(w))
}

/// Applies the settings of the page to one object.
fn prepare(mut g: Geometry, s: &Settings) -> Geometry {
    let axis = |i: usize| if s.flip[i] { -s.scale } else { s.scale };
    let r = s.rotation * std::f32::consts::PI / 180.0;
    let turn = Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z);
    g.transform(Mat4::from_scale_rotation_translation(Vec3::new(axis(0), axis(1), axis(2)), turn, s.offset));
    if s.flip_faces {
        g.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
        g.normals.iter_mut().for_each(|n| *n = -*n);
    }
    if s.recalculate {
        g.normals = smooth_normals(&g.positions, &g.indices, s.crease);
    }
    for uv in g.uvs.iter_mut().flatten() {
        if s.flip_uv[0] {
            uv.x = 1.0 - uv.x;
        }
        if s.flip_uv[1] {
            uv.y = 1.0 - uv.y;
        }
    }
    g.tangents = tangents(&g.positions, &g.normals, &g.uvs[0], &g.indices);
    // The game expects five channels: the last one places rain and dirt.
    let imported = g.uvs.len();
    while g.uvs.len() < 5 {
        let slot = g.uvs.len();
        let from = forzacreator_formats::geometry::source_channel(slot, imported).unwrap_or(0);
        g.uvs.push(g.uvs[from].clone());
    }
    g.uvs.truncate(5);
    if !s.livery {
        g.uvs[3].iter_mut().for_each(|uv| *uv = Default::default());
    }
    if !(s.keep_rain_uv && imported >= 5) {
        g.uvs[4] = weather_uvs(&g.positions);
    }
    let painted = |c: &Vec<Vec4>| c.iter().any(|v| (*v - c[0]).abs().max_element() > 0.002);
    if !(s.keep_colors && g.colors.as_ref().is_some_and(painted)) {
        g.colors = Some(if s.interior { vec![Vec4::ONE; g.positions.len()] } else { g.positions.iter().map(|p| weather_color(p.y)).collect() });
    }
    g
}

/// Flags for the Carbin Editor, next to the modelbin, as the Windows version writes them.
fn write_effects(path: &Path, e: &Effects) -> std::io::Result<()> {
    let text = serde_json::json!({"Snow": e.snow, "Dirt": e.dirt, "Wet": e.wet, "Damage": e.damage, "Scratches": e.scratches});
    std::fs::write(sidecar(path), serde_json::to_string_pretty(&text).unwrap_or_default())
}
fn sidecar(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".surface.json");
    name.into()
}
pub fn read_effects(path: &Path) -> Option<Effects> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(sidecar(path)).ok()?).ok()?;
    let on = |name: &str| v[name].as_bool();
    Some(Effects { snow: on("Snow")?, dirt: on("Dirt")?, wet: on("Wet")?, damage: on("Damage")?, scratches: on("Scratches")? })
}

fn build(objects: &[Object], s: &Settings, path: &Path) -> Result<(), String> {
    let mut options = Options::new(s.game);
    options.lods = (0..6).filter(|i| s.lods[*i as usize]).collect();
    (options.single_mesh, options.shadows) = (s.single_mesh, s.shadows);
    options.shared_radius = shared_radius(objects.iter().flat_map(|o| &o.geometry.positions));
    let data = builder::build(objects, &options).and_then(|b| b.write()).map_err(|e| e.to_string())?;
    // Read back what was written before anything is replaced.
    forzacreator_formats::model::parse(&data).map_err(|e| format!("The result cannot be read back: {e}"))?;
    kit::write_file(path, &data)?;
    write_effects(path, &s.effects).map_err(|e| e.to_string())
}

impl ToolPage for CreatorPage {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.message = format!("Loading {}…", kit::file_name(&path));
        self.source = Some(path.clone());
        self.loading = Some(Job::start(ctx, move || import::load(&path).map_err(|e| e.to_string())));
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.receive(shared);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.items.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop an FBX, OBJ, GLB or glTF file here, or use Open Model";
                theme::empty_state(ui, rect, icon::CUBE, "No model loaded", text, crate::pages::OPEN_HINT);
                return;
            }
            let game = self.settings.game;
            if self.library.as_ref().is_none_or(|l| l.0 != game) {
                self.library = Some((game, load_library(game)));
            }
            kit::columns(ui, &[1.2, 1.4, 1.3], |ui, i| match i {
                0 => self.objects(ui),
                1 => self.object(ui),
                _ => self.options(ui),
            });
        });
    }
}

impl CreatorPage {
    fn receive(&mut self, shared: &mut Shared) {
        if let Some(result) = self.loading.as_ref().and_then(Job::poll) {
            self.loading = None;
            match result.and_then(|r| r) {
                Ok(list) => {
                    let triangles: usize = list.iter().map(|g| g.indices.len() / 3).sum();
                    self.message = format!("{} objects, {triangles} triangles", list.len());
                    let item = |geometry: Geometry| {
                        let glass = is_glass(&geometry.material) || is_glass(&geometry.name);
                        let kind = if glass { bucket::TRANSPARENT } else { bucket::OPAQUE };
                        Item { lod: lod_of(&geometry.name), include: true, bucket: kind | bucket::NOT_SHADOW, geometry }
                    };
                    self.items = list.into_iter().map(item).collect();
                    self.selected = 0;
                    self.result.clear();
                }
                Err(e) => {
                    self.message.clear();
                    shared.error(e);
                }
            }
        }
        if let Some(result) = self.building.as_ref().and_then(Job::poll) {
            self.building = None;
            match result.and_then(|r| r) {
                Ok(files) => {
                    self.message = format!("{} modelbin file(s) written and read back", files.len());
                    if let Some(first) = files.first() {
                        shared.saved(first);
                    }
                    self.result = files;
                }
                Err(e) => shared.error(e),
            }
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let text = "Build a modelbin from an FBX, OBJ, GLB or glTF model: assign materials, choose the levels of detail and save.";
        theme::page_header(ui, "Modelbin Creator", text, |ui| {
            let busy = self.loading.is_some() || self.building.is_some();
            if (command(ui, icon::FILE_ARROW_UP, "Open Model", "Open an FBX, OBJ, GLB or glTF file", !busy) || keys.open)
                && let Some(path) = kit::pick("3D models", import::EXTENSIONS)
            {
                shared.remember(&path, Page::ModelbinCreator);
                self.open(&ui.ctx().clone(), shared, path);
            }
            let ready = !busy && self.items.iter().any(|i| i.include) && self.settings.lods.contains(&true);
            if command(ui, icon::HAMMER, "Build Modelbin", "Build the included objects and save the modelbin", ready) || keys.save && ready {
                self.start(ui.ctx());
            }
            if command(ui, icon::EYE, "Open in 3D Viewer", "Show the last result", !self.result.is_empty()) {
                shared.open_in(Page::Viewer, self.result[0].clone());
            }
            if command(ui, icon::X, "Close", "Close the current model", !self.items.is_empty()) || keys.close {
                let settings = self.settings.clone();
                *self = Self { settings, ..Self::default() };
            }
            if busy {
                ui.spinner();
            }
            let name = self.source.as_deref().map(kit::file_name).unwrap_or_default();
            kit::status(ui, &name, &self.message);
        });
    }

    fn start(&mut self, ctx: &egui::Context) {
        let settings = self.settings.clone();
        let stem = self.source.as_ref().and_then(|p| p.file_stem()).map_or("model".into(), |s| s.to_string_lossy().into_owned());
        let library = self.library.as_ref().map(|l| &l.1);
        let objects: Vec<Object> = self
            .items
            .iter()
            .filter(|i| i.include)
            .map(|i| {
                let mut object = Object::new(i.geometry.clone());
                object.material = library.and_then(|l| l.get(&i.geometry.material)).cloned();
                object.bucket = i.bucket;
                object.lods = i.lod.into_iter().collect();
                object.bone = 0;
                object.morph_damage = settings.effects.damage;
                object
            })
            .collect();
        if settings.separate {
            let Some(folder) = rfd::FileDialog::new().set_title("Folder for the modelbins").pick_folder() else { return };
            self.building = Some(Job::start(ctx, move || {
                let mut written = Vec::new();
                for mut object in objects {
                    object.geometry = prepare(object.geometry, &settings);
                    let name: String =
                        object.geometry.name.chars().map(|c| if c.is_alphanumeric() || "_-. ".contains(c) { c } else { '_' }).collect();
                    let path = folder.join(format!("{}.modelbin", name.trim()));
                    build(&[object], &settings, &path).map_err(|e| format!("{name}: {e}"))?;
                    written.push(path);
                }
                Ok(written)
            }));
            return;
        }
        let Some(path) = kit::pick_save(&format!("{stem}.modelbin"), "Forza Modelbin", "modelbin") else { return };
        self.building = Some(Job::start(ctx, move || {
            let mut objects = objects;
            objects.iter_mut().for_each(|o| o.geometry = prepare(std::mem::take(&mut o.geometry), &settings));
            build(&objects, &settings, &path).map(|()| vec![path])
        }));
    }

    fn objects(&mut self, ui: &mut Ui) {
        ui.label(strong(format!("Objects ({})", self.items.len()), 16.0));
        ui.horizontal(|ui| {
            if theme::button(ui, "", "All", Kind::Ghost).clicked() {
                self.items.iter_mut().for_each(|i| i.include = true);
            }
            if theme::button(ui, "", "None", Kind::Ghost).clicked() {
                self.items.iter_mut().for_each(|i| i.include = false);
            }
            if theme::button(ui, "", "Invert", Kind::Ghost).clicked() {
                self.items.iter_mut().for_each(|i| i.include = !i.include);
            }
        });
        kit::search_field(ui, &mut self.search, "Search objects");
        let term = self.search.trim().to_lowercase();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (n, item) in self.items.iter_mut().enumerate() {
                let g = &item.geometry;
                if !format!("{} {}", g.name, g.material).to_lowercase().contains(&term) {
                    continue;
                }
                ui.push_id(n, |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut item.include, "");
                        let lod = item.lod.map_or(String::new(), |l| format!("  ·  LOD{l}"));
                        let detail = format!("{}  ·  {} triangles{lod}", g.material, g.indices.len() / 3);
                        if kit::list_row(ui, self.selected == n, &g.name, &detail).clicked() {
                            self.selected = n;
                        }
                    });
                });
            }
        });
    }

    fn object(&mut self, ui: &mut Ui) {
        const W: f32 = 100.0;
        let Some(item) = self.items.get_mut(self.selected) else { return };
        let old = item.geometry.material.clone();
        let mut material = old.clone();
        ui.push_id(self.selected, |ui| {
            ui.label(strong("Selected Object", 16.0));
            kit::row(ui, W, "Name", |ui| {
                let width = ui.available_width();
                kit::text_field(ui, &mut item.geometry.name, width, "")
            });
            let g = &item.geometry;
            let (min, max) = g.bounds();
            let size = max - min;
            kit::label(
                ui,
                &format!("{} vertices  ·  {} UV channels  ·  {:.2} × {:.2} × {:.2} m", g.positions.len(), g.uvs.len(), size.x, size.y, size.z),
            );
            kit::row(ui, W, "Only LOD", |ui| {
                let text = item.lod.map_or("All chosen levels".to_owned(), |l| format!("LOD{l}"));
                egui::ComboBox::from_id_salt("lod").selected_text(text).show_ui(ui, |ui| {
                    ui.selectable_value(&mut item.lod, None, "All chosen levels");
                    (0..6).for_each(|l| {
                        ui.selectable_value(&mut item.lod, Some(l), format!("LOD{l}"));
                    });
                });
            });
            ui.horizontal_wrapped(|ui| {
                let mut flags = u32::from(item.bucket);
                for (mask, name) in [
                    (bucket::OPAQUE, "Opaque"),
                    (bucket::TRANSPARENT, "Transparent"),
                    (bucket::DECAL, "Decal"),
                    (bucket::ALPHA_TO_COVERAGE, "Alpha To Coverage"),
                ] {
                    kit::bit(ui, &mut flags, mask.into(), name);
                }
                item.bucket = flags as u16;
            });
            kit::heading(ui, "Material");
            let width = ui.available_width();
            kit::text_field(ui, &mut material, width, "Name or path of a library material");
        });
        let library = self.library.as_ref().map(|l| &l.1);
        let known = library.is_some_and(|l| l.contains_key(&material));
        let text = if known {
            "Taken from your material library.".to_owned()
        } else {
            format!("Points to {}", builder::material_path(&material, None))
        };
        theme::caption(ui, text, 12.0);
        let same = self.items.iter().filter(|i| i.geometry.material == old).count();
        let mut all = false;
        ui.add_enabled_ui(same > 1, |ui| {
            let id = egui::Id::unique("creator-same");
            all = ui.data(|d| d.get_temp(id)).unwrap_or(true);
            ui.checkbox(&mut all, format!("Change all {same} objects with this material"));
            ui.data_mut(|d| d.insert_temp(id, all));
        });
        kit::heading(ui, "Material Library");
        if let Some(library) = library {
            if library.is_empty() {
                theme::caption(ui, "Empty for this game. The Material Extractor fills it from existing modelbins.", 12.0);
            }
            ScrollArea::vertical().id_salt("library").auto_shrink(false).show(ui, |ui| {
                for name in library.keys() {
                    if kit::list_row(ui, *name == material, name, "").clicked() {
                        material = name.clone();
                    }
                }
            });
        }
        if material != old {
            let selected = self.selected;
            for (i, item) in self.items.iter_mut().enumerate() {
                if i == selected || all && item.geometry.material == old {
                    item.geometry.material = material.clone();
                }
            }
        }
    }

    fn options(&mut self, ui: &mut Ui) {
        const W: f32 = 120.0;
        let s = &mut self.settings;
        ScrollArea::vertical().id_salt("options").auto_shrink(false).show(ui, |ui| {
            ui.label(strong("Build Options", 16.0));
            kit::row(ui, W, "Target Game", |ui| game_combo(ui, "creator-game", &mut s.game, &TARGETS));
            kit::heading(ui, "Levels of Detail");
            ui.horizontal_wrapped(|ui| {
                for (i, on) in s.lods.iter_mut().enumerate() {
                    ui.checkbox(on, format!("LOD{i}"));
                }
            });
            ui.checkbox(&mut s.single_mesh, "All LODs on one mesh");
            ui.checkbox(&mut s.shadows, "Cast shadows");
            ui.checkbox(&mut s.separate, "One modelbin per object").on_hover_text("Splits the model into parts, one file for each object");
            kit::heading(ui, "Transform");
            kit::row(ui, W, "Scale", |ui| kit::number32(ui, &mut s.scale, 100.0));
            for (name, value) in [("Move (m)", &mut s.offset), ("Rotate (°)", &mut s.rotation)] {
                kit::row(ui, W, name, |ui| {
                    ui.push_id(name, |ui| {
                        ui.horizontal(|ui| {
                            for v in value.as_mut() {
                                kit::number32(ui, v, 66.0);
                            }
                        })
                    })
                });
            }
            ui.horizontal_wrapped(|ui| {
                for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                    ui.checkbox(&mut s.flip[i], format!("Mirror {axis}"));
                }
            });
            ui.checkbox(&mut s.flip_faces, "Turn faces inside out");
            ui.checkbox(&mut s.recalculate, "Recalculate normals");
            if s.recalculate {
                kit::row(ui, W, "Hard edges from", |ui| kit::number32(ui, &mut s.crease, 80.0));
            }
            kit::heading(ui, "Texture Coordinates");
            ui.checkbox(&mut s.flip_uv[0], "Flip U");
            ui.checkbox(&mut s.flip_uv[1], "Flip V");
            ui.checkbox(&mut s.livery, "Takes liveries").on_hover_text("Off: the livery channel stays empty and no paint job shows on the part");
            let hint = "Off: the channel is made from above, as the game's own parts have it";
            ui.checkbox(&mut s.keep_rain_uv, "Use the fifth channel of the file for rain").on_hover_text(hint);
            kit::heading(ui, "Weather and Damage");
            if ui.checkbox(&mut s.interior, "Interior part").changed() {
                s.effects = Effects::for_part(s.interior);
            }
            ui.checkbox(&mut s.keep_colors, "Keep vertex colors of the file");
            let e = &mut s.effects;
            ui.horizontal_wrapped(|ui| {
                for (name, on) in [
                    ("Snow", &mut e.snow),
                    ("Dirt", &mut e.dirt),
                    ("Wet and rain", &mut e.wet),
                    ("Damage", &mut e.damage),
                    ("Scratches", &mut e.scratches),
                ] {
                    ui.checkbox(on, name);
                }
            });
            theme::caption(ui, "The Carbin Editor takes these flags over when you add the modelbin to a car.", 12.0);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_obj_becomes_a_model_and_keeps_its_effects() {
        let text = "o hood_LOD0\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0.5\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl paint\nf 1/1 2/2 3/3 4/4\n";
        let mut parts = import::obj(text).unwrap();
        parts.iter_mut().for_each(Geometry::complete);
        let page = CreatorPage::default();
        let mut settings = page.settings.clone();
        settings.flip[0] = true;
        let folder = std::env::temp_dir().join(format!("forzacreator-creator-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("hood.modelbin");
        let object = Object::new(prepare(parts.remove(0), &settings));
        build(&[object], &settings, &path).unwrap();
        let model = forzacreator_formats::model::parse(&std::fs::read(&path).unwrap()).unwrap();
        let mesh = model.meshes.iter().find(|m| !m.shadow).unwrap();
        assert!((mesh.min.x + 1.0).abs() < 1e-3 && mesh.max.x.abs() < 1e-3, "{:?}", mesh.min);
        assert_eq!(mesh.uvs.len(), 5);
        assert_eq!(forzacreator_formats::weather::check(mesh), Default::default());
        assert_eq!(read_effects(&path), Some(settings.effects));
        assert_eq!((lod_of("hood_LOD2"), lod_of("hood")), (Some(2), None));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
