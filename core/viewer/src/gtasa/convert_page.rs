//! Any model becomes one of San Andreas: a car, an object, a weapon or a wheel, with textures and collision.

use crate::journal;
use crate::{
    app::Shared,
    car_source::{role, wheel_places},
    data::Page,
    kit::{self, Job, ToolPage},
    loader::{self, Loaded},
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use torqsmith_formats::{
    car::bounds,
    geometry::Geometry,
    glam::{Vec2, Vec3},
    gtasa::{col::{self, Collision}, dff::{self, Material, NewPart}, txd::Txd},
    simplify,
    texture::Image,
};
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub name: String,
    pub vehicle: bool,
    pub scale: f32,
    /// Quarter turns around the upright axis
    pub turn: u8,
    /// The model stands on the ground.
    pub ground: bool,
    /// Most triangles of the whole model
    pub most: usize,
    /// Largest side of a texture
    pub texture: u32,
    pub collision: bool,
    /// Car paint takes the colors the game chooses.
    pub game_paint: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { name: "mymodel".into(), vehicle: true, scale: 1.0, turn: 0, ground: true, most: 60_000, texture: 1024, collision: true, game_paint: true }
    }
}

pub struct Made {
    pub dff: Vec<u8>,
    pub txd: Vec<u8>,
    pub col: Option<Vec<u8>>,
    pub notes: Vec<String>,
}

struct Piece {
    part: &'static str,
    geometry: Geometry,
    material: usize,
}

/// Turns an opened model into files of the game.
pub fn convert(loaded: &Loaded, s: &Settings) -> Result<Made, String> {
    if !torqsmith_formats::gtasa::img::valid_name(&format!("{}.dff", s.name)) {
        return Err("The name has 19 letters at most, and no spaces".into());
    }
    let mut notes = Vec::new();
    let mut materials: Vec<Material> = Vec::new();
    let mut keys: Vec<(String, String, [u8; 4])> = Vec::new();
    let mut pictures: BTreeMap<String, Image> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut wheels: Vec<(Vec3, Vec3)> = Vec::new();
    let turn = torqsmith_formats::glam::Quat::from_rotation_y(f32::from(s.turn) * std::f32::consts::FRAC_PI_2);
    for instance in loaded.scene.instances.iter().filter(|i| i.stock && !i.helper) {
        let model = &loaded.scene.models[instance.model];
        let normal = torqsmith_formats::model::normal_matrix(instance.transform);
        for (k, mesh) in model.model.meshes.iter().enumerate() {
            if mesh.shadow || !mesh.in_lod(0) || mesh.indices.is_empty() || mesh.is_blur() || mesh.is_proxy() {
                continue;
            }
            let look = &loaded.looks[instance.model][k];
            let texture = look.diffuse_texture.as_ref().map(|t| t.to_lowercase()).filter(|t| loaded.textures.contains_key(t));
            let color = look.color.or(look.fallback).unwrap_or(if texture.is_some() { Vec3::ONE } else { Vec3::splat(0.55) });
            let alpha = if look.transparent { (look.alpha.clamp(0.15, 0.9) * 255.0) as u8 } else { 255 };
            let mut rgba = [0, 1, 2].map(|i| (color[i].clamp(0.0, 1.0) * 255.0) as u8);
            if look.car_paint && s.vehicle && s.game_paint {
                rgba = dff::PAINT[0].0;
            } else if dff::role([rgba[0], rgba[1], rgba[2], 255]).is_some() {
                // A color of the model must not be taken for one of the marks.
                rgba[2] = rgba[2].wrapping_add(if rgba[2] > 250 { 250 } else { 3 });
            }
            let rgba = [rgba[0], rgba[1], rgba[2], alpha];
            let key = (texture.clone().unwrap_or_default(), if look.car_paint { "paint" } else { "" }.to_owned(), rgba);
            let material = keys.iter().position(|x| *x == key).unwrap_or_else(|| {
                keys.push(key);
                let name = texture.as_ref().map(|t| {
                    names.entry(t.clone()).or_insert_with(|| {
                        // The name tells the studio later that this is a tire.
                        let rubber = matches!(look.finish, torqsmith_formats::material::Finish::Tire | torqsmith_formats::material::Finish::Rubber) && !t.contains("tire");
                        let name = if rubber { short_name(&format!("tire_{}", t.replace('\\', "/").rsplit('/').next().unwrap_or(t)), &pictures) } else { short_name(t, &pictures) };
                        let levels = &loaded.textures[t];
                        let level = levels.iter().find(|l| l.width.max(l.height) <= s.texture).unwrap_or(&levels[levels.len() - 1]);
                        pictures.insert(name.clone(), Image { width: level.width, height: level.height, rgba: level.rgba.clone() });
                        name
                    }).clone()
                });
                let shiny = look.car_paint || look.transparent || matches!(look.finish, torqsmith_formats::material::Finish::Metal | torqsmith_formats::material::Finish::Chrome | torqsmith_formats::material::Finish::Painted);
                let chrome = look.finish == torqsmith_formats::material::Finish::Chrome;
                materials.push(Material { color: rgba, texture: name, mask: None, light: [1.0; 3], reflection: if chrome { 0.8 } else if shiny && s.vehicle { 0.25 } else { 0.0 }, specular: if shiny && s.vehicle { 0.6 } else { 0.0 } });
                materials.len() - 1
            });
            let place = |p: &Vec3| turn * instance.transform.transform_point3(*p) * s.scale;
            let geometry = Geometry {
                positions: mesh.positions.iter().map(place).collect(),
                normals: mesh.normals.iter().map(|n| (turn * (normal * *n)).normalize_or_zero()).collect(),
                uvs: mesh.uvs.iter().take(1).map(|uv| uv.iter().map(|p| Vec2::new(p.x, 1.0 - p.y)).collect()).collect(),
                indices: mesh.indices.clone(),
                ..Geometry::default()
            };
            let file = model.path.replace('\\', "/");
            let of_wheel = instance.wheel.is_some() || file.rsplit('/').next().is_some_and(|f| role(f) == Some("wheel")) || role(&mesh.name) == Some("wheel");
            let part = if !s.vehicle {
                "model"
            } else if of_wheel {
                "wheel"
            } else {
                role(&mesh.name).or_else(|| role(file.rsplit('/').next().unwrap_or(""))).filter(|r| *r != "wheel").unwrap_or("chassis")
            };
            if part == "wheel" {
                wheels.push(bounds(geometry.positions.iter()));
            }
            pieces.push(Piece { part, geometry, material });
        }
    }
    if pieces.is_empty() {
        return Err("The model has no triangles".into());
    }
    let triangles: usize = pieces.iter().map(|p| p.geometry.indices.len() / 3).sum();
    // Tires and rims are counted once: only one wheel is kept.
    if triangles > s.most {
        use torqsmith_formats::car::{Kind, shares, weight};
        // Smooth paint shows missing triangles first.
        let painted = |m: usize| if keys[m].1 == "paint" { Kind::Paint } else { Kind::Plain };
        let list: Vec<(usize, f32)> = pieces.iter().map(|p| (p.geometry.indices.len() / 3, weight(painted(p.material), p.part == "wheel"))).collect();
        for (p, share) in pieces.iter_mut().zip(shares(&list, s.most)).filter(|p| p.0.geometry.indices.len() > 300) {
            p.geometry = simplify::simplify(&p.geometry, share);
        }
        let now: usize = pieces.iter().map(|p| p.geometry.indices.len() / 3).sum();
        notes.push(format!("Simplified from {triangles} to {now} triangles"));
    }
    let all = bounds(pieces.iter().flat_map(|p| &p.geometry.positions));
    let shift = if s.vehicle || s.ground { Vec3::new(-(all.0.x + all.1.x) / 2.0, if s.ground { -all.0.y } else { 0.0 }, -(all.0.z + all.1.z) / 2.0) } else { Vec3::ZERO };
    pieces.iter_mut().for_each(|p| p.geometry.positions.iter_mut().for_each(|v| *v += shift));
    wheels.iter_mut().for_each(|w| *w = (w.0 + shift, w.1 + shift));
    let all = (all.0 + shift, all.1 + shift);
    let mut parts = Vec::new();
    if s.vehicle {
        vehicle_parts(&mut parts, &mut pieces, &wheels, all, &mut notes)?;
    } else {
        parts.extend(split("model", None, Vec3::ZERO, pieces.drain(..).map(|p| (p.geometry, p.material)).collect()));
        if parts.len() > 1 {
            notes.push(format!("The model is large and became {} meshes. MTA and the game show all of them; an object of the map needs one mesh, so lower the number of triangles for that.", parts.len()));
        }
        parts[0].name.clone_from(&s.name);
    }
    let col = s.collision.then(|| collision(s, &parts, all)).transpose()?;
    let made = dff::build(&s.name, &parts, &materials).map_err(|e| e.to_string())?;
    let mut txd = Txd::new();
    for (name, image) in &pictures {
        txd.set(name, image).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(Made { dff: made, txd: txd.write(), col, notes })
}

/// A mesh has 65535 corners at most; larger parts become several.
fn split(name: &str, parent: Option<&str>, place: Vec3, pieces: Vec<(Geometry, usize)>) -> Vec<NewPart> {
    let mut out: Vec<NewPart> = Vec::new();
    let mut count = usize::MAX;
    let mut add = |g: Geometry, m: usize| {
        if count.saturating_add(g.positions.len()) > dff::MOST {
            let name = if out.is_empty() { name.to_owned() } else { format!("{name}_{}", out.len()) };
            out.push(NewPart { name, parent: parent.map(str::to_owned), place, pieces: Vec::new() });
            count = 0;
        }
        count += g.positions.len();
        out.last_mut().expect("just made").pieces.push((g, m));
    };
    for (g, m) in pieces {
        if g.positions.len() <= dff::MOST {
            add(g, m);
            continue;
        }
        for triangles in g.indices.chunks(dff::MOST / 3 * 3) {
            let mut known = std::collections::HashMap::new();
            let mut new = Geometry { uvs: vec![Vec::new(); g.uvs.len()], ..Geometry::default() };
            for v in triangles {
                let i = *known.entry(*v).or_insert_with(|| {
                    let v = *v as usize;
                    new.positions.push(g.positions[v]);
                    new.normals.extend(g.normals.get(v));
                    new.uvs.iter_mut().zip(&g.uvs).for_each(|(a, b)| a.extend(b.get(v)));
                    new.positions.len() as u32 - 1
                });
                new.indices.push(i);
            }
            add(new, m);
        }
    }
    out
}

fn vehicle_parts(parts: &mut Vec<NewPart>, pieces: &mut Vec<Piece>, wheels: &[(Vec3, Vec3)], all: (Vec3, Vec3), notes: &mut Vec<String>) -> Result<(), String> {
    let size = all.1 - all.0;
    let places = wheel_places(wheels, all).unwrap_or_else(|| {
        notes.push("Four wheels were not found by their names, so their places are estimated. Name the meshes of the wheels \"wheel\" in your 3D program for the right places.".into());
        let (x, y, z) = (size.x * 0.42, size.y * 0.24, size.z * 0.3);
        [Vec3::new(-x, y, z), Vec3::new(x, y, z), Vec3::new(-x, y, -z), Vec3::new(x, y, -z)]
    });
    let mut by_part: BTreeMap<&'static str, Vec<(Geometry, usize)>> = BTreeMap::new();
    let mut wheel: Vec<(Geometry, usize)> = Vec::new();
    for piece in pieces.drain(..) {
        if piece.part != "wheel" {
            by_part.entry(piece.part).or_default().push((piece.geometry, piece.material));
            continue;
        }
        // The game has one wheel, the right front one, and puts it everywhere.
        let (low, high) = bounds(piece.geometry.positions.iter());
        let middle = (low + high) / 2.0;
        let near = (0..4).min_by(|a, b| places[*a].distance(middle).total_cmp(&places[*b].distance(middle)));
        if near == Some(0) {
            wheel.push((piece.geometry, piece.material));
        }
    }
    let chassis = by_part.remove("chassis").unwrap_or_default();
    if chassis.is_empty() {
        return Err("No body is left: every mesh has the name of another part. Name the body \"chassis\".".into());
    }
    parts.push(NewPart { name: "chassis_dummy".into(), parent: None, place: Vec3::ZERO, pieces: Vec::new() });
    parts.extend(split("chassis", Some("chassis_dummy"), Vec3::ZERO, chassis));
    for (name, list) in by_part {
        let (low, high) = bounds(list.iter().flat_map(|p| &p.0.positions));
        let middle = (low + high) / 2.0;
        // Where the hinge is: doors in front, the bonnet at the windscreen, the boot at the roof
        let hinge = match name {
            "bonnet" => Vec3::new(0.0, high.y, low.z),
            "boot" => Vec3::new(0.0, high.y, high.z),
            n if n.starts_with("door") => Vec3::new(middle.x, middle.y, high.z),
            _ => middle,
        };
        let list = list.into_iter().map(|(mut g, m)| { g.positions.iter_mut().for_each(|p| *p -= hinge); (g, m) }).collect();
        let dummy = format!("{name}_dummy");
        parts.push(NewPart { name: dummy.clone(), parent: Some("chassis_dummy".into()), place: hinge, pieces: Vec::new() });
        parts.extend(split(&format!("{name}_ok"), Some(&dummy), Vec3::ZERO, list));
        notes.push(format!("{name} is a part of its own and can open or fall off"));
    }
    let turn_right = [("wheel_rf_dummy", 0), ("wheel_lf_dummy", 1), ("wheel_rb_dummy", 2), ("wheel_lb_dummy", 3)];
    for (name, i) in turn_right {
        parts.push(NewPart { name: name.into(), parent: Some("chassis_dummy".into()), place: places[i], pieces: Vec::new() });
    }
    if wheel.is_empty() {
        notes.push("The car has no wheel of its own. The wheel of the vehicle it replaces is not taken over; add one in the studio or name a mesh \"wheel\".".into());
    } else {
        wheel.iter_mut().for_each(|(g, _)| g.positions.iter_mut().for_each(|p| *p -= places[0]));
        parts.extend(split("wheel", Some("wheel_rf_dummy"), Vec3::ZERO, wheel));
    }
    // Places the game asks for; people sit and lamps shine there.
    let (low, high) = all;
    let at = |x: f32, y: f32, z: f32| Vec3::new(size.x * x, low.y + size.y * y, if z > 0.0 { high.z * z } else { -low.z * z });
    for (name, place) in [
        ("ped_frontseat", at(-0.2, 0.42, 0.02)),
        ("ped_backseat", at(-0.2, 0.42, -0.35)),
        ("headlights", at(-0.36, 0.45, 0.96)),
        ("taillights", at(-0.36, 0.5, -0.97)),
        ("engine", at(0.0, 0.5, 0.7)),
        ("exhaust", at(-0.25, 0.18, -0.99)),
        ("petrolcap", at(-0.48, 0.6, -0.6)),
    ] {
        parts.push(NewPart { name: name.into(), parent: Some("chassis_dummy".into()), place, pieces: Vec::new() });
    }
    Ok(())
}

fn collision(s: &Settings, parts: &[NewPart], all: (Vec3, Vec3)) -> Result<Vec<u8>, String> {
    let mut out = if s.vehicle {
        // Cars bump with balls along both sides and are shot at through a box.
        let mut c = Collision { name: s.name.clone(), version: 3, ..Collision::default() };
        let paint = col::Surface { material: 63, flag: 0, brightness: 0, light: 255 };
        let size = all.1 - all.0;
        let radius = (size.x * 0.25).min(size.y * 0.35);
        for z in 0..5 {
            for x in [-1.0f32, 1.0] {
                let p = Vec3::new(x * (size.x / 2.0 - radius), all.0.y + size.y * 0.25 + radius, all.0.z + radius + (size.z - 2.0 * radius) * z as f32 / 4.0);
                c.spheres.push((torqsmith_formats::gtasa::to_game(p), radius, paint));
            }
        }
        c
    } else {
        let meshes: Vec<Geometry> = parts
            .iter()
            .flat_map(|p| p.pieces.iter().map(|(g, _)| { let mut g = simplify::simplify(g, 0.25); g.positions.iter_mut().for_each(|v| *v += p.place); g }))
            .collect();
        Collision::from_geometry(&s.name, &meshes)
    };
    out.measure();
    col::write(&[out]).map_err(|e| e.to_string())
}

/// A name of 24 letters at most that is not taken yet
fn short_name(path: &str, taken: &BTreeMap<String, Image>) -> String {
    let stem = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = stem.rsplit_once('.').map_or(stem, |s| s.0);
    let clean: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(24).collect();
    let clean = if clean.is_empty() { "texture".into() } else { clean };
    (0..).map(|n| if n == 0 { clean.clone() } else { format!("{clean}_{n}") }).find(|n| !taken.contains_key(n)).expect("endless")
}

pub struct ConvertPage {
    path: Option<PathBuf>,
    loaded: Option<Arc<Loaded>>,
    settings: Settings,
    reading: Option<Job<Result<Loaded, String>>>,
    making: Option<Job<Result<(Made, PathBuf), String>>>,
    notes: Vec<String>,
    /// The files that were made last
    made: Option<PathBuf>,
    stage: Stage,
}

impl Default for ConvertPage {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self { path: None, loaded: None, settings: Settings::default(), reading: None, making: None, notes: Vec::new(), made: None, stage }
    }
}

fn read(path: &Path) -> Result<Loaded, String> {
    loader::load(path, &|_| {}).map_err(|e| e.to_string())
}

impl ToolPage for ConvertPage {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        let clean: String = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).take(19).collect();
        if !clean.is_empty() {
            self.settings.name = clean;
        }
        (self.made, self.notes) = (None, Vec::new());
        self.path = Some(path.clone());
        self.reading = Some(Job::start(ctx, move || read(&path)));
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match result.and_then(|r| r) {
                Ok(loaded) => {
                    self.stage.show_loaded(loaded);
                    // Once more for the conversion; the view keeps its own.
                    self.loaded = self.path.as_ref().and_then(|p| read(p).ok()).map(Arc::new);
                }
                Err(e) => shared.error(e),
            }
        }
        if let Some(result) = self.making.as_ref().and_then(Job::poll) {
            self.making = None;
            match result.and_then(|r| r) {
                Ok((made, path)) => {
                    self.notes = made.notes;
                    shared.saved(&path);
                    self.made = Some(path);
                }
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "Model Converter", "Cars of Forza, files from Blender and models of other games become a .dff with its .txd and collision.", |_| {});
            kit::columns(ui, &[0.66, 0.34], |ui, column| {
                if column == 0 {
                    let rect = ui.available_rect_before_wrap();
                    if self.stage.view.is_none() {
                        ui.painter().rect_filled(rect, 10.0, egui::Color32::from_rgb(0x12, 0x12, 0x15));
                        theme::empty_state(ui, rect, icon::ARROWS_LEFT_RIGHT, "No model open", "Open a car ZIP, .modelbin, .glb, .fbx or .obj.", "Use only models you made or may use.");
                    } else {
                        self.stage.show(ui, rect, shared.gpu.as_ref());
                    }
                } else {
                    self.side(ui, shared);
                }
            });
        });
    }
}

impl ConvertPage {
    fn side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = vec2(ui.available_width(), 30.0);
            let busy = self.reading.is_some() || self.making.is_some();
            if theme::sized_button(ui, icon::FOLDER_OPEN, "Open model", Kind::Standard, width).clicked()
                && let Some(path) = kit::pick("Models", &["zip", "modelbin", "glb", "gltf", "fbx", "obj", "dff", "yft", "ydr"])
            {
                self.open(ui.ctx(), shared, path);
            }
            let s = &mut self.settings;
            kit::heading(ui, "Name");
            kit::text_field(ui, &mut s.name, 200.0, "infernus");
            kit::label(ui, "The name of the model it replaces, or a new one.");
            kit::heading(ui, "Kind");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut s.vehicle, true, "Car");
                ui.selectable_value(&mut s.vehicle, false, "Object, weapon, wheel");
            });
            kit::heading(ui, "Place");
            ui.add(egui::Slider::new(&mut s.scale, 0.01..=10.0).logarithmic(true).text("Size"));
            ui.horizontal(|ui| {
                ui.label("Turn");
                for (i, name) in ["0°", "90°", "180°", "270°"].iter().enumerate() {
                    ui.selectable_value(&mut s.turn, i as u8, *name);
                }
            });
            ui.checkbox(&mut s.ground, "Stand on the ground");
            kit::heading(ui, "Detail");
            ui.add(egui::Slider::new(&mut s.most, 2_000..=400_000).logarithmic(true).text("Triangles at most"));
            egui::ComboBox::from_label("Largest texture").selected_text(format!("{} pixels", s.texture)).show_ui(ui, |ui| {
                for size in [256, 512, 1024, 2048] {
                    ui.selectable_value(&mut s.texture, size, format!("{size} pixels"));
                }
            });
            ui.checkbox(&mut s.collision, "Collision (.col)");
            if s.vehicle {
                ui.checkbox(&mut s.game_paint, "The game chooses the car paint");
            }
            ui.add_space(8.0);
            ui.add_enabled_ui(!busy && self.loaded.is_some(), |ui| {
                if theme::sized_button(ui, icon::HAMMER, "Convert", Kind::Accent, width).clicked()
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                    && let Some(loaded) = self.loaded.clone()
                {
                    let settings = self.settings.clone();
                    self.making = Some(Job::start(ui.ctx(), move || {
                        let file = |end: &str| folder.join(format!("{}.{end}", settings.name));
                        let made = convert(&loaded, &settings).inspect_err(|e| journal::errors(&file("dff"), &[journal::Entry::failure(e, &settings.name)], true))?;
                        let mut lines = vec![format!("- Converted from {}", loaded.scene.title)];
                        for (end, data) in [("dff", Some(&made.dff)), ("txd", Some(&made.txd)), ("col", made.col.as_ref())] {
                            if let Some(data) = data {
                                lines.extend(journal::change(&format!("{}.{end}", settings.name), std::fs::read(file(end)).ok().as_deref(), Some(data)));
                                journal::quiet(|| kit::write_file(&file(end), data))?;
                            }
                        }
                        journal::update(&file("dff"), &lines);
                        let notes: Vec<_> = made.notes.iter().map(|n| journal::Entry::new(false, n, &settings.name, "It comes from the way the game stores models", "Look at the model in the 3D viewer. If it matters, convert again with other settings or change the model")).collect();
                        journal::errors(&file("dff"), &notes, false);
                        Ok((made, file("dff")))
                    }));
                }
            });
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Working");
                });
            }
            if let Some(path) = self.made.clone() {
                ui.label(strong("Finished", 14.0));
                for (page, text, symbol) in [(Page::SaViewer, "Open in the 3D viewer", icon::CUBE), (Page::SaStudio, "Open in the studio", icon::PAINT_BUCKET), (Page::SaMta, "Put into an MTA resource", icon::PACKAGE)] {
                    if theme::sized_button(ui, symbol, text, Kind::Standard, width).clicked() {
                        shared.open_in(page, path.clone());
                    }
                }
            }
            for note in &self.notes {
                ui.label(RichText::new(note).size(12.0).color(palette(ui).secondary));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio;

    #[test]
    fn a_car_of_another_format_becomes_one_of_the_game() {
        let folder = std::env::temp_dir().join(format!("torqsmith-sa-convert-{}", std::process::id()));
        let path = studio::sa::sample(&folder);
        let loaded = studio::sa::load(&path).unwrap();
        let made = convert(&loaded, &Settings { name: "newcar".into(), ..Settings::default() }).unwrap();
        std::fs::write(folder.join("newcar.dff"), &made.dff).unwrap();
        std::fs::write(folder.join("newcar.txd"), &made.txd).unwrap();
        let car = studio::sa::read(&folder.join("newcar.dff"), &[]).unwrap();
        assert!(car.notes.is_empty(), "{:?} {:?}", car.notes, made.notes);
        assert!(car.surfaces.iter().any(|s| s.slot == Some("Color 1")) && car.surfaces.iter().any(|s| s.alpha < 200));
        let (before, after) = (studio::wheel::places(&studio::sa::read(&path, &[]).unwrap()), studio::wheel::places(&car));
        assert_eq!(after.len(), 4);
        for (a, b) in before.iter().zip(&after) {
            assert!(a.0.w_axis.distance(b.0.w_axis) < 0.05, "{} {}", a.0.w_axis, b.0.w_axis);
        }
        assert_eq!(col::read(&made.col.unwrap()).unwrap()[0].spheres.len(), 10);
        let object = convert(&loaded, &Settings { name: "thing".into(), vehicle: false, most: 40, ..Settings::default() }).unwrap();
        assert_eq!(dff::Dff::read(&object.dff).unwrap().atomics.len(), 1);
        assert!(convert(&loaded, &Settings { name: "a b".into(), ..Settings::default() }).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn large_meshes_are_split() {
        let big = Geometry { positions: vec![Vec3::ZERO; 70_000], indices: (0..69_999).collect(), ..Geometry::default() };
        let parts = split("a", None, Vec3::ZERO, vec![(big, 0)]);
        assert!(parts.len() == 2 && parts.iter().all(|p| p.pieces.iter().map(|g| g.0.positions.len()).sum::<usize>() <= dff::MOST));
    }

    /// Converts a car of the user and tells what came out: TORQSMITH_CAR=folder TORQSMITH_OUT=folder
    #[test]
    #[ignore = "needs a car"]
    fn a_real_car() {
        let (car, out) = (std::env::var_os("TORQSMITH_CAR").unwrap(), PathBuf::from(std::env::var_os("TORQSMITH_OUT").unwrap()));
        let loaded = loader::load(Path::new(&car), &|_| {}).unwrap();
        let settings = Settings { name: "porsche".into(), ..Settings::default() };
        let made = convert(&loaded, &settings).unwrap();
        println!("{} KB dff, {} KB txd\n{}", made.dff.len() / 1024, made.txd.len() / 1024, made.notes.join("\n"));
        for (end, data) in [("dff", &made.dff), ("txd", &made.txd), ("col", made.col.as_ref().unwrap())] {
            std::fs::write(out.join(format!("porsche.{end}")), data).unwrap();
        }
        let read = dff::Dff::read(&made.dff).unwrap();
        assert!(read.frames.iter().any(|f| f.name == "wheel_rf_dummy"));
    }
}
