//! Interior Paint and Rim Paint: surfaces that change color together with the hood, or have a paint of their own.

use crate::{
    app::Shared,
    car_stage::{CarStage, chips, color_field, columns, plane},
    data::Page,
    kit::{self, History, Source, ToolPage},
    loader::Loaded,
    theme::{self, Kind, caption, palette, strong},
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    bundle::OwnedBundle,
    carbin,
    glam::Vec3,
    lamp_glass::{linear, shown},
    material::{Finish, Look, Value},
    paint_area::{self, AREAS, COVERS, SURFACES, Surface},
    paints::{self, Kind as PaintKind},
    rim::library,
    scene::file_name,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

const QUILT: &str = "forzacreator:quilt";
/// Hard surfaces that are often wanted in a cabin and on rims
const TRIM: [(&str, &str); 7] = [
    ("Carbon", "usercustomizable/carbonfiberpolished"), ("Carbon, matte", "usercustomizable/carbonfibermatte"),
    ("Aluminum", "usercustomizable/aluminumbrushed"), ("Chrome", "usercustomizable/chromiumpolished"),
    ("Light wood", "usercustomizable/woodlightmatte"), ("Wood", "usercustomizable/woodmediummatte"), ("Dark wood", "usercustomizable/wooddarkmatte"),
];
const PATTERN: &str = "forzacreator:pattern:";
const PAINT_COLOR: u32 = 0xC0CB_2820;
const COLORS: [(&str, [u8; 3]); 14] = [
    ("Red", [200, 20, 24]), ("Bordeaux", [96, 12, 24]), ("Orange", [240, 96, 16]), ("Yellow", [246, 206, 30]), ("Green", [24, 120, 60]),
    ("Turquoise", [20, 160, 160]), ("Blue", [24, 70, 190]), ("Dark blue", [14, 26, 74]), ("Purple", [96, 40, 160]), ("Pink", [230, 90, 150]),
    ("Cognac", [146, 78, 36]), ("Beige", [205, 186, 156]), ("White", [235, 235, 232]), ("Black", [18, 18, 20]),
];

/// What a surface of the cabin takes its color from
#[derive(Debug, Clone, Copy, PartialEq)]
struct Link {
    /// Area of the paint, or nothing for the color below
    area: Option<&'static str>,
    surface: Surface,
    /// As on the screen; until the car is painted, or always without an area
    color: Vec3,
    /// Seen from the side, for two-tone paint
    second: Vec3,
}

type Links = BTreeMap<String, Link>;

/// All places that show one material
struct Group {
    name: String,
    base: String,
    /// Area it has in the file
    area: Option<&'static str>,
    paint: bool,
    color: Option<Vec3>,
    triangles: usize,
    /// Model and mesh, with the look at first
    places: Vec<((usize, usize), Look)>,
    models: BTreeSet<usize>,
}

pub struct InteriorPage {
    /// The rims instead of the cabin
    rims: bool,
    car: CarStage,
    scene: Option<carbin::Scene>,
    codes: Vec<(&'static str, u64)>,
    groups: BTreeMap<String, Group>,
    /// Painted parts outside, with their area
    outside: Vec<((usize, usize), &'static str)>,
    links: Links,
    history: Option<History<Links>>,
    selected: BTreeSet<String>,
    /// Paint of the car in the picture, by area
    trial: [Vec3; 4],
    search: String,
    /// Rims in the folders of the games
    library: Vec<Vec<library::Info>>,
    game_folders: [Option<PathBuf>; 2],
    rim_search: String,
}

impl Default for InteriorPage {
    fn default() -> Self {
        Self {
            rims: false,
            car: CarStage::default(),
            scene: None,
            codes: Vec::new(),
            groups: BTreeMap::new(),
            outside: Vec::new(),
            links: Links::new(),
            history: None,
            selected: BTreeSet::new(),
            trial: [Vec3::new(0.78, 0.08, 0.09), Vec3::splat(0.86), Vec3::splat(0.86), Vec3::splat(0.86)],
            search: String::new(),
            library: Vec::new(),
            game_folders: [None, None],
            rim_search: String::new(),
        }
    }
}

/// Surfaces that make no sense in the color of the car
fn is_other(base: &str) -> bool {
    ["glass", "lamp", "label", "specialcase", "reflector", "mirror", "livery", "\\detail", "undercarriage"].iter().any(|w| base.contains(w))
}

fn finish(look: &mut Look, surface: Surface) {
    let (finish, roughness) = match surface {
        Surface::Same => return,
        Surface::Cover(i) => {
            let cover = &COVERS[i];
            look.finish = if cover.kind == paint_area::Kind::Leather { Finish::Leather } else { Finish::Fabric };
            (look.maps.normal, look.maps.surface) = (cover.quilted.then(|| QUILT.to_owned()), None);
            (look.maps.roughness, look.maps.normal_strength, look.maps.tiling) = (Some(if look.finish == Finish::Leather { 0.45 } else { 0.95 }), 1.0, [1.0; 2]);
            return;
        }
        Surface::Library(number) => match paints::all().get(number).map(|p| p.kind) {
            Some(PaintKind::Matte) => (Finish::Plain, 0.85),
            Some(PaintKind::Flakes) => (Finish::Metal, 0.35),
            Some(PaintKind::Metal) => (Finish::Metal, 0.3),
            Some(PaintKind::Brushed) => (Finish::Brushed, 0.35),
            Some(PaintKind::Chrome) => (Finish::Chrome, 0.05),
            Some(PaintKind::Carbon) => (Finish::Carbon, 0.2),
            Some(PaintKind::Wood) => (Finish::Plain, 0.5),
            Some(PaintKind::Camouflage) => (Finish::Plain, 0.6),
            Some(PaintKind::Gloss) | None => (Finish::Painted, 0.12),
        },
        Surface::Matte => (Finish::Plain, 0.85),
        Surface::Satin => (Finish::Painted, 0.5),
        Surface::Gloss => (Finish::Painted, 0.12),
        Surface::Metallic | Surface::TwoTone => (Finish::Metal, 0.35),
        Surface::Pearl => (Finish::Metal, 0.5),
    };
    look.finish = finish;
    look.maps.roughness = Some(roughness);
    (look.maps.normal, look.maps.surface) = (None, None);
}

impl InteriorPage {
    pub fn rims() -> Self {
        Self { rims: true, ..Self::default() }
    }

    fn show_car(&mut self, loaded: Loaded, shared: Option<&mut Shared>) {
        let place = loaded.scene.car_location.as_ref().map(Source::from);
        self.scene = place.and_then(|p| p.read().ok()).and_then(|b| carbin::Scene::parse(&b).ok());
        if self.scene.is_none() && !self.rims && let Some(shared) = shared {
            shared.error("The car has no readable .carbin file, so its paint areas are not known. Open the car ZIP or its unpacked folder.");
        }
        self.codes = self.scene.as_ref().map(paint_area::codes).unwrap_or_default();
        self.groups.clear();
        self.outside.clear();
        let scene = &loaded.scene;
        let rims = self.rims;
        let inside = |m: usize| {
            let path = scene.models[m].path.to_lowercase().replace('\\', "/");
            let steering = path.contains("steeringwheel");
            if rims { !steering && (file_name(&path).contains("wheel") || scene.instances.len() < 5) && !path.contains("wheelwell") } else { path.contains("/interior/") || steering }
        };
        let used: BTreeSet<usize> = scene.instances.iter().filter(|i| i.wheel.is_none()).map(|i| i.model).collect();
        // Some mods keep the same surface in a second model outside; both have to change.
        let shape = |m: usize, k: usize| {
            let mesh = &scene.models[m].model.meshes[k];
            (mesh.name.clone(), mesh.positions.len(), mesh.indices.len())
        };
        let cabin: BTreeSet<_> = used.iter().filter(|m| inside(**m)).flat_map(|m| (0..scene.models[*m].model.meshes.len()).map(move |k| (*m, k))).map(|(m, k)| shape(m, k)).collect();
        for m in &used {
            let model = &scene.models[*m];
            for (k, mesh) in model.model.meshes.iter().enumerate().filter(|(_, x)| !x.shadow && !x.indices.is_empty()) {
                let Some(material) = mesh.material.map(|i| &model.model.materials[i]) else { continue };
                let base = material.base.as_deref().unwrap_or("").to_lowercase().replace('/', "\\");
                let number = self.scene.as_ref().and_then(|s| paint_area::area_of(s, &model.path, &material.name));
                let area = number.and_then(|n| self.codes.iter().find(|c| c.1 == n)).map(|c| c.0);
                let paint = paint_area::is_paint(&base);
                if paint && (area == Some("Body") && !rims || !inside(*m) && !cabin.contains(&shape(*m, k))) {
                    if let Some(area) = area {
                        self.outside.push(((*m, k), area));
                    }
                    continue;
                }
                if is_other(&base) || rims && ["tire", "rubber"].iter().any(|w| base.contains(w)) || !inside(*m) && !cabin.contains(&shape(*m, k)) {
                    continue;
                }
                let color = material.parameters.iter().find_map(|p| match &p.value {
                    Value::Vector(v) if p.hash == PAINT_COLOR => Some(v.truncate()),
                    _ => None,
                });
                let look = loaded.looks[*m][k].clone();
                let group = self.groups.entry(material.name.to_lowercase()).or_insert_with(|| Group {
                    name: material.name.clone(),
                    base: file_name(&base).trim_end_matches(".materialbin").to_owned(),
                    area,
                    paint,
                    color: color.or(look.color),
                    triangles: 0,
                    places: Vec::new(),
                    models: BTreeSet::new(),
                });
                group.triangles += if mesh.in_lod(0) { mesh.indices.len() / 3 } else { 0 };
                group.places.push(((*m, k), look));
                group.models.insert(*m);
            }
        }
        let steer = scene.instances.iter().find(|i| scene.models[i.model].path.to_lowercase().contains("steeringwheel")).map(|i| i.model);
        self.car.show_car(loaded);
        if self.rims { self.look_at_rim() } else { self.car.inside(steer) }
        self.links.clear();
        self.selected.clear();
        self.history = Some(History::new(&self.links));
        self.refresh();
    }

    fn trial_of(&self, area: &str) -> Vec3 {
        AREAS.iter().position(|a| a.0 == area).map_or(Vec3::ONE, |i| self.trial[i])
    }

    /// Paints the car in the picture.
    fn refresh(&mut self) {
        let trial = AREAS.map(|a| self.trial_of(a.0));
        let color_of = |area: &str| linear(trial[AREAS.iter().position(|a| a.0 == area).unwrap_or(0)]);
        let Some(view) = &mut self.car.stage.view else { return };
        for ((m, k), area) in &self.outside {
            let look = &mut view.loaded.looks[*m][*k];
            (look.color, look.car_paint) = (Some(color_of(area)), false);
            (look.finish, look.maps.roughness) = (Finish::Painted, Some(0.12));
        }
        let mut reload = false;
        for (key, group) in &self.groups {
            let link = self.links.get(key);
            for ((m, k), before) in &group.places {
                let mut look = before.clone();
                match link {
                    Some(link) => {
                        let color = link.area.map_or(linear(link.color), color_of);
                        (look.color, look.car_paint, look.diffuse_texture, look.fallback) = (Some(color), false, None, None);
                        look.transparent = false;
                        if let Surface::Library(number) = link.surface
                            && let Some(paint) = paints::all().get(number).filter(|p| p.kind == PaintKind::Camouflage)
                        {
                            // The renderer needs all pictures from the start, so the pattern is sent with the car.
                            let key = format!("{PATTERN}{}", paint.path);
                            if !view.loaded.textures.contains_key(&key) {
                                view.loaded.textures.insert(key.clone(), crate::loader::mip_chain(paints::pattern(paint)));
                                reload = true;
                            }
                            (look.diffuse_texture, look.color) = (Some(key), None);
                        }
                        finish(&mut look, link.surface);
                        if look.maps.normal.as_deref() == Some(QUILT) && !view.loaded.textures.contains_key(QUILT) {
                            view.loaded.textures.insert(QUILT.into(), crate::loader::mip_chain(paints::quilt()));
                            reload = true;
                        }
                    }
                    None if group.paint => {
                        let color = group.area.map_or(group.color.unwrap_or(Vec3::splat(0.5)), color_of);
                        (look.color, look.car_paint) = (Some(color), false);
                    }
                    None => {}
                }
                view.loaded.looks[*m][*k] = look;
            }
        }
        if reload {
            self.car.stage.reload();
        }
        self.car.stage.redraw();
    }

    fn changed(&mut self, step: &str) {
        if let Some(history) = &mut self.history {
            history.changed(&self.links, step);
        }
        self.refresh();
    }

    fn state(&self, key: &str) -> Link {
        let group = &self.groups[key];
        let color = group.color.map_or(Vec3::new(0.78, 0.08, 0.09), shown);
        self.links.get(key).copied().unwrap_or(Link { area: group.area, surface: Surface::Same, color, second: Vec3::new(0.45, 0.1, 0.8) })
    }

    /// Changes all chosen surfaces.
    fn edit(&mut self, step: &str, change: impl Fn(&mut Link)) {
        for key in self.selected.clone() {
            let mut link = self.state(&key);
            change(&mut link);
            self.links.insert(key, link);
        }
        self.changed(step);
    }

    fn label(&self, key: &str) -> String {
        let group = &self.groups[key];
        let link = self.links.get(key);
        let area = link.map_or(group.area, |l| l.area);
        match (link, area) {
            (_, Some(area)) => format!("follows: {}", AREAS.iter().find(|a| a.0 == area).map_or(area, |a| a.1).to_lowercase()),
            (Some(Link { surface: Surface::Library(n), .. }), None) => paints::all().get(*n).map_or(String::new(), |p| p.name.into()),
            (Some(_), None) => "own color".into(),
            (None, None) => group.base.clone(),
        }
    }

    /// Rims of both games, to paint one that belongs to no car
    fn rims_of_the_game(&mut self, ui: &mut Ui, shared: &Shared) {
        let folders = ["FH6", "FH5"].map(|g| shared.settings.game_paths.get(g).filter(|p| !p.is_empty()).map(PathBuf::from));
        if folders != self.game_folders {
            self.library = folders.iter().flatten().filter_map(|g| library::folder(g)).map(|f| library::scan(&f)).collect();
            self.game_folders = folders;
        }
        let count: usize = self.library.iter().map(Vec::len).sum();
        if count == 0 {
            return;
        }
        let mut open = None;
        egui::ComboBox::from_id_salt("game-rims").width(ui.available_width() - 8.0).selected_text("Open a rim of the game…").close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            ui.set_min_width(260.0);
            ui.add(egui::TextEdit::singleline(&mut self.rim_search).hint_text("Search a rim").desired_width(f32::INFINITY));
            let words = self.rim_search.to_lowercase();
            let hits: Vec<_> = self.library.iter().flatten().filter(|i| words.split_whitespace().all(|w| i.name.to_lowercase().contains(w))).collect();
            ScrollArea::vertical().max_height(300.0).show_rows(ui, 24.0, hits.len(), |ui, rows| {
                for info in &hits[rows] {
                    if ui.selectable_label(false, &info.name).clicked() {
                        open = Some(info.path.clone());
                    }
                }
            });
        });
        if let Some(path) = open {
            egui::Popup::close_all(ui.ctx());
            self.car.load(ui.ctx(), path);
        }
    }

    fn list(&mut self, ui: &mut Ui) {
        ui.label(strong(if self.rims { "Surfaces of the rims" } else { "Surfaces of the cabin" }, 15.0));
        if self.groups.is_empty() {
            let text = match (self.car.stage.view.is_some(), self.rims) {
                (true, true) => "The car has no rim model of its own; it uses one of the game. Build one in the Wheel Maker first.",
                (true, false) => "The car has no surfaces in the cabin that can be painted.",
                (false, true) => "Open a car or a wheel to see the surfaces of its rims.",
                (false, false) => "Open a car to see the surfaces of its cabin.",
            };
            caption(ui, text, 12.0);
            return;
        }
        ui.horizontal(|ui| {
            if self.rims {
                if ui.button("All").clicked() {
                    self.selected = self.groups.keys().cloned().collect();
                }
            } else if ui.button("Leather and fabric").on_hover_text("Chooses all surfaces of leather, Alcantara and fabric").clicked() {
                let soft = |g: &&String| ["leather", "alcantara", "fabric"].iter().any(|w| self.groups[*g].base.contains(w) || g.contains(w));
                self.selected = self.groups.keys().filter(soft).cloned().collect();
            }
            if ui.button("None").clicked() {
                self.selected.clear();
            }
        });
        let mut order: Vec<&String> = self.groups.keys().collect();
        order.sort_by_key(|k| (self.groups[*k].area.is_none() && !self.links.contains_key(*k), std::cmp::Reverse(self.groups[*k].triangles)));
        let mut clicked = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for key in order {
                let p = palette(ui);
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                let on = self.selected.contains(key);
                ui.painter().rect_filled(rect, 6.0, if on || response.hovered() { p.control_hover } else { p.control });
                let link = self.state(key);
                let color = link.area.map_or(link.color, |a| self.trial_of(a));
                let [r, g, b] = color.to_array().map(|c| (c * 255.0).round() as u8);
                ui.painter().rect_filled(egui::Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), vec2(18.0, 18.0)), 4.0, Color32::from_rgb(r, g, b));
                let clip = ui.painter().with_clip_rect(rect.shrink(4.0).intersect(ui.clip_rect()));
                clip.text(rect.left_top() + vec2(34.0, 11.0), egui::Align2::LEFT_CENTER, &self.groups[key].name, egui::FontId::proportional(12.0), p.text);
                clip.text(rect.left_top() + vec2(34.0, 25.0), egui::Align2::LEFT_CENTER, self.label(key), egui::FontId::proportional(10.5), p.secondary);
                if response.clicked() {
                    clicked = Some((key.clone(), ui.input(|i| i.modifiers.command || i.modifiers.shift)));
                }
            }
        });
        if let Some((key, more)) = clicked {
            self.choose(key, more);
        }
    }

    fn choose(&mut self, key: String, more: bool) {
        if !more {
            self.selected = BTreeSet::from([key]);
        } else if !self.selected.remove(&key) {
            self.selected.insert(key);
        }
    }

    fn values(&mut self, ui: &mut Ui) {
        ui.label(strong("Color comes from", 15.0));
        match self.selected.first().cloned() {
            None => drop(caption(ui, "Choose surfaces on the left, or click them in the picture. Shift-click adds more.", 12.0)),
            Some(first) => {
                let link = self.state(&first);
                ui.label(RichText::new(if self.selected.len() == 1 { self.groups[&first].name.clone() } else { format!("{} surfaces", self.selected.len()) }).size(11.5).color(palette(ui).secondary));
                let known: Vec<_> = AREAS.into_iter().filter(|a| self.codes.iter().any(|c| c.0 == a.0)).collect();
                for (area, name) in known {
                    if ui.radio(link.area == Some(area), format!("Paint of the car: {name}")).clicked() {
                        self.edit("", |l| {
                            l.area = Some(area);
                            // Paints of the shop have a color of their own and cannot follow.
                            if matches!(l.surface, Surface::Library(_)) {
                                l.surface = Surface::Gloss;
                            }
                        });
                    }
                }
                let own = link.area.is_none() && self.links.contains_key(&first);
                if ui.radio(own, "A color of its own").clicked() {
                    self.edit("", |l| l.area = None);
                }
                theme::line(ui);
                if !self.rims {
                    ui.label(strong("Leather and fabric", 13.0));
                    ui.horizontal_wrapped(|ui| {
                        for (i, cover) in COVERS.iter().enumerate() {
                            if ui.selectable_label(link.surface == Surface::Cover(i), cover.name).clicked() {
                                self.edit("", |l| l.surface = Surface::Cover(i));
                            }
                        }
                    });
                }
                ui.label(strong("Trim", 13.0));
                ui.horizontal_wrapped(|ui| {
                    for (name, path) in TRIM {
                        let Some(i) = paints::all().iter().position(|p| p.path == path) else { continue };
                        if ui.selectable_label(link.surface == Surface::Library(i), name).clicked() {
                            self.choose_paint(i);
                        }
                    }
                });
                ui.label(strong("Paint", 13.0));
                ui.horizontal_wrapped(|ui| {
                    for (surface, name) in SURFACES {
                        if ui.selectable_label(link.surface == surface, name).clicked() {
                            self.edit("", |l| l.surface = surface);
                        }
                    }
                });
                self.shop(ui, link.surface);
                theme::line(ui);
                let fixed = matches!(link.surface, Surface::Library(n) if paints::all().get(n).is_some_and(|p| p.tint.is_empty()));
                if fixed {
                    caption(ui, "The color of this paint is fixed.", 11.0);
                } else {
                ui.label(strong(if own { "Color" } else { "Color until the car is painted" }, 13.0));
                let mut color = link.color;
                if color_field(ui, &mut color) {
                    self.edit("color", |l| l.color = color);
                }
                if let Some(color) = chips(ui, &COLORS) {
                    self.edit("", |l| l.color = color);
                }
                let two = matches!(link.surface, Surface::Library(n) if paints::all().get(n).is_some_and(|p| p.second.is_some())) || link.surface == Surface::TwoTone;
                if two {
                    let mut color = link.second;
                    ui.horizontal(|ui| {
                        if color_field(ui, &mut color) {
                            self.edit("second", |l| l.second = color);
                        }
                        ui.label("Second color, from the side");
                    });
                }
                }
                let any = self.selected.iter().any(|k| self.links.contains_key(k));
                ui.add_enabled_ui(any, |ui| {
                    if theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "As in the file", Kind::Standard).clicked() {
                        for key in self.selected.clone() {
                            self.links.remove(&key);
                        }
                        self.changed("");
                    }
                });
                caption(ui, "Patterns and pictures of the surface give way to the color.", 11.0);
            }
        }
        theme::line(ui);
        ui.label(strong("Try paints", 13.0));
        caption(ui, "Only in this picture. In the game you paint the car, and what follows it changes too.", 11.0);
        let mut again = false;
        for (i, (area, name)) in AREAS.into_iter().enumerate().filter(|(_, a)| self.codes.iter().any(|c| c.0 == a.0)) {
            let _ = area;
            ui.horizontal(|ui| {
                again |= color_field(ui, &mut self.trial[i]);
                ui.label(name);
            });
        }
        if again {
            self.refresh();
        }
        ui.horizontal(|ui| {
            if self.rims && theme::button(ui, icon::TIRE, "Rim", Kind::Ghost).clicked() {
                self.look_at_rim();
            }
            if !self.rims && theme::button(ui, icon::STEERING_WHEEL, "Inside", Kind::Ghost).clicked() {
                let steer = self.car.stage.view.as_ref().and_then(|v| v.loaded.scene.models.iter().position(|m| m.path.to_lowercase().contains("steeringwheel")));
                self.car.inside(steer);
            }
            if theme::button(ui, icon::CAR_PROFILE, "Outside", Kind::Ghost).clicked() {
                self.car.outside();
            }
        });
    }

    /// All paints of the game, with a search
    fn shop(&mut self, ui: &mut Ui, now: Surface) {
        let all = paints::all();
        let name = if let Surface::Library(n) = now { all.get(n).map_or("", |p| p.name) } else { "Paints of the game…" };
        let mut chosen = None;
        egui::ComboBox::from_id_salt("paint-shop").width(ui.available_width() - 8.0).height(360.0).selected_text(name).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            ui.set_min_width(300.0);
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search: camouflage, chrome, POR, red…").desired_width(f32::INFINITY));
            let words: Vec<String> = self.search.to_lowercase().split_whitespace().map(String::from).collect();
            let hits: Vec<usize> = (0..all.len()).filter(|i| {
                let text = all[*i].name.to_lowercase();
                words.iter().all(|w| text.contains(w))
            }).collect();
            let height = 24.0;
            ScrollArea::vertical().max_height(300.0).show_rows(ui, height, hits.len(), |ui, rows| {
                for i in hits[rows].iter().copied() {
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
                    let p = palette(ui);
                    if response.hovered() || now == Surface::Library(i) {
                        ui.painter().rect_filled(rect, 5.0, p.control_hover);
                    }
                    let [r, g, b] = all[i].color;
                    ui.painter().rect_filled(egui::Rect::from_center_size(rect.left_center() + vec2(14.0, 0.0), vec2(16.0, 14.0)), 3.0, Color32::from_rgb(r, g, b));
                    ui.painter().text(rect.left_center() + vec2(28.0, 0.0), egui::Align2::LEFT_CENTER, all[i].name, egui::FontId::proportional(12.0), p.text);
                    if response.clicked() {
                        chosen = Some(i);
                    }
                }
            });
        });
        if let Some(i) = chosen {
            self.choose_paint(i);
            egui::Popup::close_all(ui.ctx());
        }
        if matches!(now, Surface::Library(_)) {
            caption(ui, "Taken from the game by its name. In the game it has its real pattern and gloss; this picture is an approximation.", 11.0);
        }
    }

    fn choose_paint(&mut self, i: usize) {
        let paint = &paints::all()[i];
        let color = from(paint.color);
        // The second one is the flakes, or for two-tone paint what the side shows.
        let second = if paint.name.starts_with("Two-tone") { Vec3::new(0.45, 0.1, 0.8) } else { color.lerp(Vec3::ONE, 0.5) };
        self.edit("", |l| (l.area, l.surface, l.color, l.second) = (None, Surface::Library(i), color, second));
    }

    fn look_at_rim(&mut self) {
        let Some(view) = &self.car.stage.view else { return };
        let scene = &view.loaded.scene;
        let rim = self.groups.values().next().and_then(|g| g.models.first()).copied();
        // The one in front on the left side
        let boxes = scene.instances.iter().filter(|i| Some(i.model) == rim).filter_map(|i| {
            forzacreator_formats::scene::placed_bounds(scene.models[i.model].model.meshes.iter().filter(|m| !m.shadow).map(|m| (m, i.transform)))
        });
        if let Some((min, max)) = boxes.max_by(|a, b| a.0.z.total_cmp(&b.0.z)) {
            self.car.look_from_side(min, max);
        }
    }

    fn files(&self) -> Result<Vec<(Source, Vec<u8>)>, String> {
        let Some(view) = &self.car.stage.view else { return Err("No car is open".into()) };
        let mut scene = self.scene.clone();
        let mut models: BTreeMap<usize, Vec<(&Group, &Link)>> = BTreeMap::new();
        for (key, link) in &self.links {
            let group = &self.groups[key];
            let area = link.area.and_then(|a| self.codes.iter().find(|c| c.0 == a)).map_or(0, |c| c.1);
            for m in &group.models {
                if let Some(scene) = &mut scene {
                    paint_area::assign(scene, &view.loaded.scene.models[*m].path, &group.name, area);
                }
                models.entry(*m).or_default().push((group, link));
            }
        }
        let mut files = Vec::new();
        for (m, list) in models {
            let source = Source::from(&view.loaded.scene.models[m].location);
            let old = source.read()?;
            let mut bundle = OwnedBundle::parse(&old).map_err(|e| e.0)?;
            for (group, link) in list {
                // Paint that only gets another area keeps its material.
                let same = group.paint && link.surface == Surface::Same && group.color.is_some_and(|c| shown(c).abs_diff_eq(link.color, 1e-3));
                if !same {
                    paint_area::make_paint(&mut bundle, &group.name, link.surface, linear(link.color), linear(link.second)).map_err(|e| format!("{}: {e}", source.name()))?;
                }
            }
            let new = bundle.write().map_err(|e| e.0)?;
            if new != old {
                files.push((source, new));
            }
        }
        if let (Some(place), Some(scene)) = (&view.loaded.scene.car_location, scene) {
            let source = Source::from(place);
            let new = scene.write().map_err(|e| e.0)?;
            if source.read()? != new {
                files.push((source, new));
            }
        }
        if files.is_empty() { Err("Nothing in the files would change".into()) } else { Ok(files) }
    }

    fn save(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let files = match self.files() {
            Ok(files) => files,
            Err(e) => return shared.error(e),
        };
        let count = self.links.len();
        if let Some(target) = self.car.write(shared, files) {
            crate::journal::made(&target, &[format!("- {count} surface(s) of the {} with the paint of the car or a paint of their own", if self.rims { "rims" } else { "cabin" })]);
            shared.status = format!("Saved {} with {count} painted surface(s).", target.display());
            self.car.load(ctx, target);
        }
    }
}

fn from(c: [u8; 3]) -> Vec3 {
    Vec3::from(c.map(|v| f32::from(v) / 255.0))
}

impl ToolPage for InteriorPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        Vec::new()
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(loaded) = self.car.receive(shared) {
            shared.status = format!("Opened {}.", loaded.scene.title);
            self.show_car(loaded, Some(shared));
        }
        egui::Frame::new().inner_margin(10).show(ui, |ui| {
            let steps = self.history.as_ref().map_or([false; 2], |h| [h.can_undo(), h.can_redo()]);
            let pressed = self.car.header(ui, shared, if self.rims { Page::RimPaint } else { Page::InteriorPaint }, if self.rims { "Rim Paint" } else { "Interior Paint" }, !self.links.is_empty(), steps);
            if let Some(history) = &mut self.history
                && (pressed.undo || pressed.redo)
            {
                if pressed.redo { history.redo(&mut self.links) } else { history.undo(&mut self.links) }
                self.refresh();
            }
            if pressed.save {
                self.save(&ui.ctx().clone(), shared);
            }
            columns(ui, "interior", |ui, i| match i {
                0 => {
                    if self.rims {
                        self.rims_of_the_game(ui, shared);
                    }
                    self.list(ui);
                }
                2 => drop(ScrollArea::vertical().id_salt("interior-right").auto_shrink(false).show(ui, |ui| self.values(ui))),
                _ => {
                    let hint = if self.rims { "Every paint of the game for the rims: matte, metallic, chrome, camouflage, or the color of the hood." } else { "Seats, dashboard and doors take the color of the hood: paint the hood in the game and the cabin changes with it." };
                    let Some((rect, response)) = self.car.canvas(ui, shared, if self.rims { icon::TIRE } else { icon::PAINT_BUCKET }, hint) else { return };
                    let Some(view) = &self.car.stage.view else { return };
                    if let Some(p) = response.interact_pointer_pos().filter(|_| response.clicked()) {
                        let hit = view.pick(plane(rect, p), rect.width() / rect.height()).map(|id| (view.loaded.scene.instances[id.0].model, id.1));
                        let key = hit.and_then(|h| self.groups.iter().find(|g| g.1.places.iter().any(|x| x.0 == h))).map(|g| g.0.clone());
                        match key {
                            Some(key) => self.choose(key, ui.input(|i| i.modifiers.command || i.modifiers.shift)),
                            None => self.selected.clear(),
                        }
                    }
                }
            });
        });
    }

    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.car.load(ctx, path);
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let Ok(car) = std::env::var("FORZACREATOR_CAR") else { return };
        let loaded = self.car.wait(None, car.into());
        self.show_car(loaded, None);
        for (key, g) in &self.groups {
            println!("{key} [{}] {:?} paint {} tris {} models {:?}", g.base, g.area, g.paint, g.triangles, g.models);
        }
        if self.rims {
            let find = |path: &str| Surface::Library(paints::all().iter().position(|p| p.path == path).unwrap());
            let keys: Vec<String> = self.groups.keys().cloned().collect();
            for (key, path) in keys.iter().zip(["usercustomizable/camoclassicwoodlandmatte", "usercustomizable/goldpolished", "usercustomizable/candypaint"].iter().cycle()) {
                self.selected = BTreeSet::from([key.clone()]);
                let surface = if key == "rim" { find("usercustomizable/camoclassicwoodlandmatte") } else { find(path) };
                let color = if let Surface::Library(n) = surface { from(paints::all()[n].color) } else { Vec3::ONE };
                self.edit("", |l| (l.area, l.surface, l.color) = (None, surface, color));
            }
            for (source, bytes) in self.files().unwrap() {
                println!("{} {} -> {} bytes", source.name(), source.read().unwrap().len(), bytes.len());
            }
            return;
        }
        self.trial[0] = Vec3::new(0.08, 0.32, 0.85);
        let wanted = ["leather_smooth_mgl", "p9_fabric"];
        self.selected = self.groups.keys().filter(|k| wanted.contains(&k.as_str())).cloned().collect();
        self.edit("", |l| (l.area, l.surface) = (Some("Hood"), Surface::Cover(0)));
        if std::env::var("FORZACREATOR_DEMO").as_deref() == Ok("covers") {
            let carbon = Surface::Library(paints::all().iter().position(|p| p.path == "usercustomizable/carbonfiberpolished").unwrap());
            for (key, surface, color) in [("p9_leather_red", Surface::Cover(5), [150, 20, 24]), ("leather_smooth_mgl", Surface::Cover(4), [196, 170, 130]), ("plastic_smooth_c", carbon, [22, 22, 22])] {
                self.selected = BTreeSet::from([key.to_owned()]);
                self.edit("", |l| (l.area, l.surface, l.color) = (None, surface, from(color)));
            }
        }
        if std::env::var("FORZACREATOR_DEMO").as_deref() == Ok("outside") {
            self.car.outside();
        }
        for (source, bytes) in self.files().unwrap() {
            println!("{} {} -> {} bytes", source.name(), source.read().unwrap().len(), bytes.len());
            if source.name().ends_with(".carbin") && std::env::var("FORZACREATOR_DEMO").as_deref() != Ok("covers") {
                let again = carbin::Scene::parse(&bytes).unwrap();
                for g in self.groups.values().filter(|g| wanted.contains(&g.name.to_lowercase().as_str())) {
                    let path = &self.car.stage.view.as_ref().unwrap().loaded.scene.models[*g.models.first().unwrap()].path;
                    assert_eq!(paint_area::area_of(&again, path, &g.name), Some(paint_area::code("Hood")));
                }
            }
        }
    }
}
