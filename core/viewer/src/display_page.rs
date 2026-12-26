//! Display Lights: colors of the digital displays, the engine speed and the shift lights in the cabin.

use crate::{
    app::Shared,
    car_stage::{CarStage, chips, color_field, columns},
    data::Page,
    kit::{self, History, Source, ToolPage},
    loader::Loaded,
    theme::{self, Kind, caption, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    bundle::{OwnedBundle, tag},
    display::{self, Display, Role},
    glam::Vec3,
    lamp_glass::linear,
    params::{Parameter, Parameters, Value},
    scene::{Location, file_name},
    texture::{Image, Texture},
    texture_write::replace_picture,
    zip::Archive,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    path::PathBuf,
};

const SCREEN: &str = "forzacreator:display";
const LIGHT: [(&str, [u8; 3]); 14] = [
    ("White", [255, 255, 255]), ("Ice blue", [178, 208, 255]), ("Blue", [40, 110, 255]), ("Turquoise", [40, 230, 220]), ("Green", [60, 255, 110]),
    ("Lime", [170, 255, 40]), ("Yellow", [255, 228, 26]), ("Orange", [255, 130, 20]), ("Red", [255, 48, 48]), ("Dark red", [150, 10, 16]),
    ("Pink", [255, 80, 190]), ("Purple", [160, 70, 255]), ("Grey", [130, 130, 136]), ("Black", [0, 0, 0]),
];

/// What the user changed
#[derive(Debug, Clone, PartialEq, Default)]
struct Paint {
    /// By number of the element
    colors: BTreeMap<usize, [u8; 3]>,
    /// Pictures of the display and of the gauges, by path
    pictures: BTreeMap<String, [u8; 3]>,
    /// White parts of the pictures change too
    whole: bool,
    /// Glow of needles and dials, by model and material
    glow: BTreeMap<(usize, usize), [u8; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
enum Target {
    Role(Role),
    AllShift,
    Element(usize),
    Picture(String),
    AllPictures,
    Glow(usize, usize),
}

struct Sheet {
    source: Source,
    text: String,
    display: Display,
}

#[derive(Default)]
pub struct DisplayPage {
    car: CarStage,
    sheet: Option<Sheet>,
    /// Pictures as they were, by path; the flag marks those of the display
    pictures: BTreeMap<String, (Image, bool)>,
    /// Model, material, name and first color of gauges with a glow
    glows: Vec<(usize, usize, String, [u8; 3])>,
    paint: Paint,
    history: Option<History<Paint>>,
    target: Option<Target>,
    /// Engine speed in the picture, from 0 to 1
    speed: f32,
}

/// The layout of the displays beside the car file
fn find_sheet(car: &Path, location: Option<&Location>) -> Option<Source> {
    let is_sheet = |name: &str| name.to_lowercase().ends_with(".xaml");
    match location {
        Some(Location::Zip(archive, _)) => {
            let entries = Archive::open(archive).ok()?;
            let entry = entries.entries.iter().find(|e| is_sheet(&e.name) && e.name.to_lowercase().replace('\\', "/").contains("ui/"))?;
            Some(Source::Zip(archive.clone(), entry.name.clone()))
        }
        other => {
            let root = match other {
                Some(Location::File(file)) => file.parent()?.to_owned(),
                _ => car.to_owned(),
            };
            let folder = std::fs::read_dir(root).ok()?.flatten().find(|e| e.file_name().eq_ignore_ascii_case("ui"))?.path();
            let mut files: Vec<PathBuf> = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| is_sheet(&p.to_string_lossy())).collect();
            files.sort();
            files.into_iter().next().map(Source::File)
        }
    }
}

fn stem(path: &str) -> String {
    let leaf = file_name(path);
    leaf.rsplit_once('.').map_or(leaf, |l| l.0).to_lowercase()
}

/// "POR_911TurboS_23_DriverTach" becomes "DriverTach".
fn short(path: &str, car: &str) -> String {
    let leaf = file_name(path);
    let leaf = leaf.rsplit_once('.').map_or(leaf, |l| l.0);
    let start = car.len() + 1;
    if leaf.to_lowercase().starts_with(&car.to_lowercase()) && leaf.is_char_boundary(start.min(leaf.len())) && leaf.len() > start { leaf[start..].into() } else { leaf.into() }
}

const EMISSIVE: [u32; 2] = [0x1D6A_A640, 0x21EC_1E4D];
const EMISSIVE_ON: u32 = 0xBC07_9A2B;

fn is_dial(base: &str) -> Option<bool> {
    let base = base.to_lowercase();
    if base.contains("gaugeface") { Some(true) } else if base.contains("gaugeneedle") { Some(false) } else { None }
}

impl DisplayPage {
    fn show_car(&mut self, mut loaded: Loaded) {
        let path = self.car.path.clone().unwrap_or_default();
        self.sheet = find_sheet(&path, loaded.scene.car_location.as_ref()).and_then(|source| {
            let text = String::from_utf8(source.read().ok()?).ok()?;
            Some(Sheet { display: Display::parse(&text).ok()?, text, source })
        });
        self.pictures.clear();
        self.glows.clear();
        let wanted: Vec<String> = self.sheet.iter().flat_map(|s| s.display.pictures()).map(String::from).collect();
        for path in &loaded.scene.textures {
            let lower = path.to_lowercase().replace('\\', "/");
            let shown = wanted.contains(&stem(path)) && lower.contains("ui/");
            // Dials and the light the displays throw into the cabin
            let gauge = lower.contains("/gauges/") && ["basecolor", "diff", "radiosity"].iter().any(|w| stem(path).contains(w));
            if (shown || gauge)
                && let Ok(image) = loaded.scene.load_texture(path).and_then(|t| t.decode())
            {
                self.pictures.insert(path.clone(), (image, shown));
            }
        }
        for (m, model) in loaded.scene.models.iter().enumerate() {
            for (k, material) in model.model.materials.iter().enumerate() {
                if is_dial(material.base.as_deref().unwrap_or("")).is_none() || !model.model.meshes.iter().any(|x| x.material == Some(k) && !x.indices.is_empty()) {
                    continue;
                }
                let color = material.parameters.iter().find_map(|p| match &p.value {
                    forzacreator_formats::material::Value::Vector(v) if EMISSIVE.contains(&p.hash) => Some(v.truncate()),
                    _ => None,
                });
                let color = lamp_bytes(color.unwrap_or(Vec3::ONE));
                self.glows.push((m, k, format!("{} · {}", stem(&model.path), material.name), color));
            }
        }
        // The game draws the display itself, so its surface has no picture in the files.
        if self.sheet.is_some() {
            for (m, model) in loaded.scene.models.iter().enumerate() {
                for (k, mesh) in model.model.meshes.iter().enumerate() {
                    let base = mesh.material.and_then(|x| model.model.materials[x].base.as_deref()).unwrap_or("").to_lowercase();
                    if base.contains("digitalscreen") {
                        let look = &mut loaded.looks[m][k];
                        (look.diffuse_texture, look.color, look.maps.emissive) = (Some(SCREEN.into()), None, Some(SCREEN.into()));
                    }
                }
            }
        }
        loaded.textures.insert(SCREEN.into(), crate::loader::mip_chain(self.screen_picture().unwrap_or_else(|| Image { width: 1, height: 1, rgba: vec![0, 0, 0, 255] })));
        let steer = loaded.scene.instances.iter().find(|i| loaded.scene.models[i.model].path.to_lowercase().contains("steeringwheel")).map(|i| i.model);
        self.car.show_car(loaded);
        self.car.inside(steer);
        (self.paint, self.target) = Default::default();
        self.history = Some(History::new(&self.paint));
        self.speed = 0.8;
        self.refresh();
    }

    fn picture(&self, path: &str) -> Option<Image> {
        let mut image = self.pictures.get(path)?.0.clone();
        if let Some(color) = self.paint.pictures.get(path) {
            display::tint(&mut image, *color, !self.paint.whole);
        }
        Some(image)
    }

    fn screen_picture(&self) -> Option<Image> {
        let sheet = self.sheet.as_ref()?;
        let own = self.pictures.iter().filter(|p| p.1.1).filter_map(|(path, _)| Some((stem(path), self.picture(path)?)));
        let own: HashMap<String, Image> = own.collect();
        Some(sheet.display.draw(&own, &self.paint.colors, self.speed))
    }

    fn refresh(&mut self) {
        if let Some(image) = self.screen_picture() {
            self.car.stage.set_picture(SCREEN, image);
        }
        let dials: Vec<String> = self.pictures.iter().filter(|p| !p.1.1).map(|p| p.0.clone()).collect();
        for path in dials {
            let there = self.car.stage.view.as_ref().is_some_and(|v| v.loaded.textures.contains_key(&path.to_lowercase()));
            if there && let Some(image) = self.picture(&path) {
                self.car.stage.set_picture(&path.to_lowercase(), image);
            }
        }
        if let Some(view) = &mut self.car.stage.view {
            for (m, k, _, first) in &self.glows {
                let color = self.paint.glow.get(&(*m, *k)).unwrap_or(first);
                for (i, mesh) in view.loaded.scene.models[*m].model.meshes.iter().enumerate().filter(|x| x.1.material == Some(*k)) {
                    let _ = mesh;
                    view.loaded.looks[*m][i].color = Some(linear(from_bytes(*color)));
                }
            }
        }
        self.car.stage.redraw();
    }

    fn changed(&mut self, step: &str) {
        if let Some(history) = &mut self.history {
            history.changed(&self.paint, step);
        }
        self.refresh();
    }

    /// Elements a choice stands for
    fn elements(&self, target: &Target) -> Vec<usize> {
        let items = self.sheet.iter().flat_map(|s| &s.display.items).filter(|i| i.color.is_some());
        let fits = |role: Role, number: usize| match target {
            Target::Role(r) => *r == role,
            Target::AllShift => matches!(role, Role::Shift(_)),
            Target::Element(n) => *n == number,
            _ => false,
        };
        items.filter(|i| fits(i.role, i.number)).map(|i| i.number).collect()
    }

    fn color_of(&self, target: &Target) -> [u8; 3] {
        match target {
            Target::Picture(path) => self.paint.pictures.get(path).copied().unwrap_or([255; 3]),
            Target::AllPictures => self.paint.pictures.values().next().copied().unwrap_or([255; 3]),
            Target::Glow(m, k) => {
                let first = self.glows.iter().find(|g| (g.0, g.1) == (*m, *k)).map_or([255; 3], |g| g.3);
                self.paint.glow.get(&(*m, *k)).copied().unwrap_or(first)
            }
            _ => self.elements(target).first().map_or([255; 3], |n| {
                let first = self.sheet.iter().flat_map(|s| &s.display.items).find(|i| i.number == *n).and_then(|i| i.color);
                self.paint.colors.get(n).copied().or(first).unwrap_or([255; 3])
            }),
        }
    }

    fn set(&mut self, target: &Target, color: Option<[u8; 3]>, step: &str) {
        fn put<K: Ord>(map: &mut BTreeMap<K, [u8; 3]>, key: K, color: Option<[u8; 3]>) {
            match color {
                Some(c) => drop(map.insert(key, c)),
                None => drop(map.remove(&key)),
            }
        }
        match target {
            Target::Picture(path) => put(&mut self.paint.pictures, path.clone(), color),
            Target::AllPictures => {
                for path in self.pictures.iter().filter(|p| p.1.1).map(|p| p.0) {
                    put(&mut self.paint.pictures, path.clone(), color);
                }
            }
            Target::Glow(m, k) => put(&mut self.paint.glow, (*m, *k), color),
            _ => {
                for n in self.elements(target) {
                    put(&mut self.paint.colors, n, color);
                }
            }
        }
        self.changed(step);
    }

    fn row(&mut self, ui: &mut Ui, target: Target, name: &str) {
        let color = self.color_of(&target);
        let on = self.target.as_ref() == Some(&target);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(20.0, 16.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 4.0, egui::Color32::from_rgb(color[0], color[1], color[2]));
            if ui.add(egui::Button::selectable(on, RichText::new(name).size(12.0)).truncate()).clicked() {
                self.target = Some(target);
            }
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        if self.car.stage.view.is_none() {
            caption(ui, "Open a car to see its displays.", 12.0);
            return;
        }
        let car = self.sheet.as_ref().map_or(String::new(), |s| stem(&s.source.name()));
        let lights: BTreeMap<usize, ()> = self.sheet.iter().flat_map(|s| &s.display.items).filter_map(|i| if let Role::Shift(n) = i.role { Some((n, ())) } else { None }).collect();
        let has = |page: &Self, role: Role| !page.elements(&Target::Role(role)).is_empty();
        if !lights.is_empty() {
            ui.label(strong("Shift lights (RPM)", 13.0));
            self.row(ui, Target::AllShift, "All lights");
            for n in lights.keys() {
                self.row(ui, Target::Role(Role::Shift(*n)), &format!("Light {}", n + 1));
            }
            if has(self, Role::Flash) {
                self.row(ui, Target::Role(Role::Flash), "Flashing at the shift point");
            }
            ui.add_space(6.0);
        }
        if self.sheet.is_some() {
            ui.label(strong("Display", 13.0));
            for (role, name) in [(Role::Text, "Digits and texts"), (Role::Shape, "Shapes"), (Role::Background, "Background")] {
                if has(self, role) {
                    self.row(ui, Target::Role(role), name);
                }
            }
            let texts: Vec<(usize, String)> = self.sheet.iter().flat_map(|s| &s.display.items).filter(|i| i.role == Role::Text && i.color.is_some()).map(|i| (i.number, i.name.clone())).collect();
            if texts.len() > 1 {
                ui.collapsing("Each digit and text", |ui| {
                    for (number, name) in texts {
                        self.row(ui, Target::Element(number), &name.replace('_', " "));
                    }
                });
            }
            ui.add_space(6.0);
            ui.label(strong("Pictures of the display", 13.0));
            self.row(ui, Target::AllPictures, "All pictures");
            for path in self.pictures.iter().filter(|p| p.1.1).map(|p| p.0.clone()).collect::<Vec<_>>() {
                self.row(ui, Target::Picture(path.clone()), &short(&path, &car));
            }
        } else {
            caption(ui, "This car has no digital display with a layout of its own (UI/*.xaml).", 11.0);
        }
        let dials: Vec<String> = self.pictures.iter().filter(|p| !p.1.1).map(|p| p.0.clone()).collect();
        if !self.glows.is_empty() || !dials.is_empty() {
            ui.add_space(6.0);
            ui.label(strong("Gauges and their light", 13.0));
            for (m, k, name, _) in self.glows.clone() {
                self.row(ui, Target::Glow(m, k), &format!("Glow: {name}"));
            }
            for path in dials {
                let name = short(&path, &car);
                let name = if name.to_lowercase().contains("radiosity") { format!("Light in the cabin: {name}") } else { name };
                self.row(ui, Target::Picture(path), &name);
            }
        }
    }

    fn values(&mut self, ui: &mut Ui) {
        ui.label(strong("Color", 15.0));
        match self.target.clone() {
            None => drop(caption(ui, "Choose a light, a digit or a picture on the left.", 12.0)),
            Some(target) => {
                let mut color = from_bytes(self.color_of(&target));
                ui.horizontal(|ui| {
                    ui.label("Color");
                    if color_field(ui, &mut color) {
                        self.set(&target, Some(to_bytes(color)), "color");
                    }
                });
                if let Some(color) = chips(ui, &LIGHT) {
                    self.set(&target, Some(to_bytes(color)), "");
                }
                if theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Original color", Kind::Standard).clicked() {
                    self.set(&target, None, "");
                }
                if matches!(target, Target::Picture(_) | Target::AllPictures) {
                    if ui.checkbox(&mut self.paint.whole, "Also white and grey parts").changed() {
                        self.changed("");
                    }
                    caption(ui, "Pictures keep their light and dark, only the color changes.", 11.0);
                }
            }
        }
        if self.sheet.is_some() {
            theme::line(ui);
            ui.label(strong("Preview", 13.0));
            ui.label(RichText::new("Engine speed").size(12.0));
            ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(80.0);
            if ui.add(egui::Slider::new(&mut self.speed, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0))).changed() {
                self.refresh();
            }
            caption(ui, "Speed, clock and other numbers are examples; the game writes the real ones in its own font.", 11.0);
        }
        theme::line(ui);
        if theme::button(ui, icon::STEERING_WHEEL, "Driver's seat", Kind::Ghost).clicked() {
            let steer = self.car.stage.view.as_ref().and_then(|v| v.loaded.scene.models.iter().position(|m| m.path.to_lowercase().contains("steeringwheel")));
            self.car.inside(steer);
        }
    }

    fn files(&self) -> Result<Vec<(Source, Vec<u8>)>, String> {
        let mut files = Vec::new();
        if let Some(sheet) = self.sheet.as_ref().filter(|_| !self.paint.colors.is_empty()) {
            files.push((sheet.source.clone(), display::recolor(&sheet.text, &self.paint.colors).map_err(|e| e.0)?.into_bytes()));
        }
        let Some(view) = &self.car.stage.view else { return Ok(files) };
        for path in self.paint.pictures.keys() {
            let place = view.loaded.scene.texture_location(path).ok_or_else(|| format!("{path} is no longer in the car"))?;
            let source = Source::from(&place);
            let old = source.read()?;
            let texture = Texture::parse(&old).map_err(|e| e.0)?;
            let image = self.picture(path).ok_or("The picture is gone")?;
            if (image.width, image.height) != (texture.width, texture.height) {
                return Err(format!("{}: the picture has another size than its file", source.name()));
            }
            files.push((source.clone(), replace_picture(&old, 0, &image).map_err(|e| format!("{}: {e}", source.name()))?));
        }
        let mut models: BTreeMap<usize, Vec<(usize, [u8; 3])>> = BTreeMap::new();
        for ((m, k), color) in &self.paint.glow {
            models.entry(*m).or_default().push((*k, *color));
        }
        for (m, list) in models {
            let source = Source::from(&view.loaded.scene.models[m].location);
            let mut bundle = OwnedBundle::parse(&source.read()?).map_err(|e| e.0)?;
            for (k, color) in list {
                set_glow(&mut bundle, k, linear(from_bytes(color))).map_err(|e| format!("{}: {e}", source.name()))?;
            }
            files.push((source, bundle.write().map_err(|e| e.0)?));
        }
        Ok(files)
    }

    fn save(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let files = match self.files() {
            Ok(files) => files,
            Err(e) => return shared.error(e),
        };
        let count = files.len();
        if let Some(target) = self.car.write(shared, files) {
            crate::journal::made(&target, &[format!("- New colors for displays and shift lights in {count} file(s)")]);
            shared.status = format!("Saved {} with new display colors in {count} file(s).", target.display());
            self.car.load(ctx, target);
        }
    }
}

fn from_bytes(c: [u8; 3]) -> Vec3 {
    Vec3::from(c.map(|v| f32::from(v) / 255.0))
}
fn to_bytes(c: Vec3) -> [u8; 3] {
    c.to_array().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}
fn lamp_bytes(c: Vec3) -> [u8; 3] {
    to_bytes(forzacreator_formats::lamp_glass::shown(c))
}

/// The color a dial or a needle glows in, by the place of its material
fn set_glow(bundle: &mut OwnedBundle, material: usize, color: Vec3) -> Result<(), String> {
    let blob = bundle.blobs.iter_mut().filter(|b| b.tag == tag::MATERIAL_INSTANCE).nth(material).ok_or("The material is no longer in the file")?;
    let mut inner = OwnedBundle::parse(&blob.data).map_err(|e| e.0)?;
    let base = inner.first(tag::MATERIAL_RESOURCE).map(|b| String::from_utf8_lossy(&b.data).into_owned()).unwrap_or_default();
    let dial = is_dial(&base).ok_or("The material is no gauge")?;
    if inner.first(tag::MATERIAL_PARAMETERS).is_none() {
        inner.blobs.push(Parameters::empty_blob());
    }
    let place = inner.first_mut(tag::MATERIAL_PARAMETERS).expect("just added");
    let mut parameters = Parameters::read(place).map_err(|e| e.0)?;
    let version = parameters.list.first().map_or((3, 4), |p| p.version);
    let mut set = |hash: u32, value: Value| match parameters.list.iter_mut().find(|p| p.hash == hash) {
        Some(p) => p.value = value,
        None => parameters.list.push(Parameter { version, hash, value, ..Parameter::default() }),
    };
    if dial {
        set(EMISSIVE[0], Value::Color(color.extend(1.0)));
    } else {
        set(EMISSIVE[1], Value::Color(color.extend(1.0)));
        set(EMISSIVE_ON, Value::Bool(true));
    }
    parameters.write(place).map_err(|e| e.0)?;
    blob.data = inner.write().map_err(|e| e.0)?;
    Ok(())
}

impl ToolPage for DisplayPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        Vec::new()
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(loaded) = self.car.receive(shared) {
            shared.status = format!("Opened {}.", loaded.scene.title);
            self.show_car(loaded);
        }
        egui::Frame::new().inner_margin(10).show(ui, |ui| {
            let steps = self.history.as_ref().map_or([false; 2], |h| [h.can_undo(), h.can_redo()]);
            let changed = !(self.paint.colors.is_empty() && self.paint.pictures.is_empty() && self.paint.glow.is_empty());
            let pressed = self.car.header(ui, shared, Page::DisplayLights, "Display Lights", changed, steps);
            if let Some(history) = &mut self.history
                && (pressed.undo || pressed.redo)
            {
                if pressed.redo { history.redo(&mut self.paint) } else { history.undo(&mut self.paint) }
                self.refresh();
            }
            if pressed.save {
                self.save(&ui.ctx().clone(), shared);
            }
            columns(ui, "display", |ui, i| match i {
                0 => drop(ScrollArea::vertical().id_salt("display-left").auto_shrink(false).show(ui, |ui| self.list(ui))),
                2 => drop(ScrollArea::vertical().id_salt("display-right").auto_shrink(false).show(ui, |ui| self.values(ui))),
                _ => {
                    let hint = "Displays, digits, engine speed and shift lights get any color you like.";
                    self.car.canvas(ui, shared, icon::GAUGE, hint);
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
        self.show_car(loaded);
        for i in 0..5 {
            for n in [i, 9 - i] {
                self.set(&Target::Role(Role::Shift(n)), Some([[60, 160, 255], [90, 120, 255], [150, 80, 255], [220, 60, 220], [255, 40, 140]][i]), "");
            }
        }
        self.set(&Target::Role(Role::Text), Some([255, 120, 40]), "");
        self.set(&Target::AllPictures, Some([255, 120, 40]), "");
        if let Some(g) = self.glows.first().cloned() {
            self.set(&Target::Glow(g.0, g.1), Some([255, 60, 60]), "");
        }
        self.target = Some(Target::AllShift);
        if let (Ok(folder), Some(image)) = (std::env::var("FORZACREATOR_OUT"), self.screen_picture()) {
            image::RgbaImage::from_raw(image.width, image.height, image.rgba).unwrap().save(Path::new(&folder).join("screen.png")).unwrap();
        }
        for (source, bytes) in self.files().unwrap() {
            println!("{} {} -> {} bytes", source.name(), source.read().unwrap().len(), bytes.len());
        }
    }
}
