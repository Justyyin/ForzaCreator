//! Light Editor: headlights, cockpit lights and other lights of a car, in the layout of Forza Chroma Studio. Left the lights, right their values,
//! in the middle the car with its glow.

use crate::{
    app::Shared,
    kit::{self, History, Job, ToolPage},
    loader::{self, Loaded},
    neon_panel::{PALETTE, SHINE, written},
    render::MAX_LAMPS,
    stage::Stage,
    theme::{self, Kind, caption, palette, sized_button, strong},
    view::{SCENES, View},
};
use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    glam::{Vec2, Vec3},
    lamps::Set,
    neon::{self, COLORS, Colors, Neon, Shape},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

mod lamps;
mod stars;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Select,
    Single,
    Strip,
}

/// The three parts of the page
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Lights,
    Stars,
    Lamps,
}

/// Everything that undo brings back
type State = (Vec<Neon>, BTreeMap<usize, Vec3>, Vec<Set>);

pub struct NeonPage {
    mode: Mode,
    stars: stars::Stars,
    lamps: lamps::Lamps,
    stage: Stage,
    path: Option<PathBuf>,
    loading: Option<Job<Result<Loaded, String>>>,
    tool: Tool,
    selected: BTreeSet<usize>,
    /// Strip that gets further points with every click
    drawing: Option<usize>,
    /// Light being dragged and the point of its line, if one was hit
    drag: Option<(usize, Option<usize>)>,
    drags: u32,
    history: History<State>,
    several: bool,
    /// New points follow the body between clicks
    follow: bool,
    /// Distance from the surface in metres
    gap: f32,
    /// Step of the position buttons in metres
    step: f32,
    /// Light of the car whose behaviour the new ones copy
    pattern: usize,
    own_open: bool,
    stock: bool,
    /// Lamps of the car to point out
    shown: Option<usize>,
}

impl Default for NeonPage {
    fn default() -> Self {
        let mut stage = Stage::default();
        dark(&mut stage);
        Self {
            mode: Mode::Lights,
            stars: Default::default(),
            lamps: Default::default(),
            stage,
            path: None,
            loading: None,
            tool: Tool::Select,
            selected: BTreeSet::new(),
            drawing: None,
            drag: None,
            drags: 0,
            history: History::new(&State::default()),
            several: false,
            follow: true,
            gap: 0.015,
            step: 0.01,
            pattern: 0,
            own_open: false,
            stock: true,
            shown: None,
        }
    }
}

fn dark(stage: &mut Stage) {
    let scene = SCENES.iter().position(|s| s.0 == "Dark Studio").unwrap_or(0);
    stage.options.choose_scene(scene);
    stage.options.paint = [0.74, 0.75, 0.80];
    stage.options.reflection = 0.0;
}

/// Place in the view from -1 to 1
fn plane(rect: Rect, p: Pos2) -> Vec2 {
    Vec2::new((p.x - rect.left()) / rect.width() * 2.0 - 1.0, 1.0 - (p.y - rect.top()) / rect.height() * 2.0)
}

fn screen(view: &View, rect: Rect, point: Vec3) -> Option<Pos2> {
    let clip = view.camera.view_projection(rect.width() / rect.height()) * point.extend(1.0);
    (clip.w > 0.0).then(|| {
        let p = clip.truncate() / clip.w;
        rect.min + vec2((p.x * 0.5 + 0.5) * rect.width(), (0.5 - p.y * 0.5) * rect.height())
    })
}

/// A square with a symbol, a title and a line below, as the four buttons on the left
fn tile(ui: &mut Ui, on: bool, symbol: &str, title: &str, text: &str, width: f32) -> bool {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 44.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, title));
    let fill = if on || response.hovered() { p.control_hover } else { p.control };
    ui.painter().rect(rect, 8.0, fill, Stroke::new(1.0, if on { p.accent_text } else { p.card_stroke }), egui::StrokeKind::Inside);
    let square = Rect::from_center_size(rect.left_center() + vec2(16.0, 0.0), vec2(24.0, 24.0));
    ui.painter().rect_filled(square, 6.0, if on { p.accent } else { p.subtle });
    let color = if on { p.on_accent } else { p.text };
    ui.painter().text(square.center(), Align2::CENTER_CENTER, symbol, FontId::proportional(15.0), color);
    let x = square.right() + 5.0;
    ui.painter().text(pos2(x, rect.top() + 15.0), Align2::LEFT_CENTER, title, FontId::new(12.0, theme::semibold()), p.text);
    ui.painter().text(pos2(x, rect.top() + 30.0), Align2::LEFT_CENTER, text, FontId::proportional(10.0), p.secondary);
    response.clicked()
}

/// Button of the bar above the view that stays pressed
fn toggle(ui: &mut Ui, on: bool, text: &str, hint: &str) -> bool {
    let kind = if on { Kind::Accent } else { Kind::Standard };
    sized_button(ui, "", text, kind, vec2(0.0, 26.0)).on_hover_text(hint).clicked()
}

fn slider(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, shown: String) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(shown).size(12.0)));
    });
    ui.spacing_mut().slider_width = ui.available_width();
    ui.add(egui::Slider::new(value, range).show_value(false)).changed()
}

/// Color field without the numbers next to it
fn small_color(ui: &mut Ui, color: &mut Vec3) -> bool {
    let mut bytes = color.to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    let changed = ui.color_edit_button_srgb(&mut bytes).changed();
    if changed {
        *color = Vec3::from(bytes.map(|c| f32::from(c) / 255.0));
    }
    changed
}

fn title(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(10.5).color(palette(ui).secondary).font(FontId::new(10.5, theme::semibold())));
}

fn chip(ui: &mut Ui, color: Vec3, size: egui::Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let [r, g, b] = color.clamp(Vec3::ZERO, Vec3::ONE).to_array().map(|c| (c * 255.0).round() as u8);
    ui.painter().rect_filled(rect, 5.0, Color32::from_rgb(r, g, b));
    response
}

/// Takes over what changed between two versions of a light into another one.
fn apply(target: &mut Neon, before: &Neon, after: &Neon) {
    macro_rules! fields {
        ($($field:ident),*) => { $( if before.$field != after.$field { target.$field = after.$field; } )* };
    }
    fields!(shine, bundle, colors, color, brightness, reach, on, dots, cockpit);
    if before.count != after.count && target.shape != Shape::Single {
        target.count = after.count;
    }
    target.center += after.center - before.center;
}

impl NeonPage {
    fn load(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.path = Some(path.clone());
        self.loading = Some(Job::start(ctx, move || loader::load(&path, &|_| {}).map_err(|e| e.to_string())));
    }

    fn receive(&mut self, shared: &mut Shared) {
        let Some(result) = self.loading.as_ref().and_then(Job::poll) else { return };
        self.loading = None;
        match result.and_then(|r| r) {
            Ok(loaded) if loaded.scene.models.is_empty() => shared.error("The file contains no models."),
            Ok(loaded) => {
                shared.status = format!("Opened {}.", loaded.scene.title);
                self.pattern = loaded.scene.extras.own_lamps.first().map_or(0, |g| g.example);
                self.stage.show_loaded(loaded);
                (self.selected, self.drawing, self.shown) = Default::default();
                self.history = History::new(&State::default());
                self.forget_part();
            }
            Err(e) => shared.error(e),
        }
    }

    fn state(&self) -> State {
        self.stage.view.as_ref().map(|v| (v.neon.clone(), v.own_colors.clone(), v.lamp_sets.clone())).unwrap_or_default()
    }

    fn changed(&mut self, key: &str) {
        let state = self.state();
        self.history.changed(&state, key);
        self.stage.redraw();
    }

    fn restore(&mut self, redo: bool) {
        let mut state = self.state();
        if redo { self.history.redo(&mut state) } else { self.history.undo(&mut state) }
        if let Some(view) = &mut self.stage.view {
            (view.neon, view.own_colors, view.lamp_sets) = state;
            self.selected.retain(|i| *i < view.neon.len());
        }
        self.drawing = None;
        self.stage.redraw();
    }

    fn add(&mut self, new: Vec<Neon>) {
        let Some(view) = &mut self.stage.view else { return };
        let first = view.neon.len();
        view.neon.extend(new);
        self.selected = (first..view.neon.len()).collect();
        self.changed("");
    }

    /// A light in the cabin, seen from the driver's seat too
    fn cockpit(&mut self) {
        let Some((min, max)) = self.stage.view.as_ref().and_then(View::bounds) else { return };
        let center = (min + max) / 2.0 + Vec3::Y * (max.y - min.y) * 0.3;
        let color = [Vec3::new(1.0, 0.88, 0.72); 2];
        self.add(vec![Neon { center, color, cockpit: true, reach: 1.2, brightness: 0.4, ..Neon::new(Shape::Single, "Cockpit light".into()) }]);
    }

    /// Four strips beside the car
    #[cfg(test)]
    fn sample(&mut self) {
        let strip = |i: usize| {
            let center = Vec3::new(if i % 2 == 0 { -1.2 } else { 1.2 }, 0.4 + (i / 2) as f32 * 0.4, 0.0);
            Neon { center, count: 8, ..Neon::new(Shape::Strip, format!("Strip {}", i + 1)) }
        };
        self.add((0..4).map(strip).collect());
    }

    /// A click on the car with one of the drawing tools
    fn place(&mut self, at: Vec3, normal: Vec3) {
        let point = at + normal * self.gap;
        let (follow, gap) = (self.follow, self.gap);
        let Some(view) = &mut self.stage.view else { return };
        if self.tool == Tool::Single {
            let name = format!("Light {}", view.neon.len() + 1);
            let new = Neon { center: point, shine: normal, reach: 0.8, ..Neon::new(Shape::Single, name) };
            return self.add(vec![new]);
        }
        match self.drawing.filter(|i| *i < view.neon.len()) {
            None => {
                let name = format!("Strip {}", view.neon.len() + 1);
                let new = Neon { center: point, path: vec![Vec3::ZERO], shine: normal, count: 1, reach: 0.6, ..Neon::new(Shape::Path, name) };
                self.add(vec![new]);
                self.drawing = self.selected.first().copied();
            }
            Some(i) => {
                let last = view.neon[i].center + view.neon[i].path.last().copied().unwrap_or(Vec3::ZERO);
                let mut points = vec![point];
                if follow {
                    // Points in between, laid onto the body
                    let steps = (last.distance(point) / 0.12).ceil().clamp(1.0, 24.0) as usize;
                    let toward = view.neon[i].shine;
                    let lay = |k: usize| {
                        let t = k as f32 / steps as f32;
                        let p = last.lerp(point, t);
                        let out = toward.lerp(normal, t).normalize_or(normal);
                        view.along(p + out * 0.25, -out).filter(|d| *d < 0.5).map_or(p, |d| p + out * (0.25 - d + gap))
                    };
                    points = (1..steps).map(lay).chain(points).collect();
                }
                let n = &mut view.neon[i];
                n.path.extend(points.iter().map(|p| *p - n.center));
                n.shine = (n.shine + normal).normalize_or(normal);
                n.count = (n.total() / 0.14).round().clamp(2.0, MAX_LAMPS as f32) as usize;
                self.changed("");
            }
        }
    }

    /// Moves the selected lights onto the closest surface.
    fn stick(&mut self) {
        let Some(view) = &mut self.stage.view else { return };
        let gap = self.gap;
        let lay = |view: &View, p: Vec3| {
            let sides = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
            let hits = sides.into_iter().filter_map(|d| Some((view.along(p, d)?, d)));
            hits.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(p, |(distance, d)| p + d * (distance - gap))
        };
        for i in self.selected.iter().copied() {
            let Some(n) = view.neon.get(i).cloned() else { continue };
            let center = lay(view, n.center);
            let path = n.path.iter().map(|p| lay(view, n.center + *p) - center).collect();
            (view.neon[i].center, view.neon[i].path) = (center, path);
        }
        self.changed("");
    }

    fn remove(&mut self) {
        let Some(view) = &mut self.stage.view else { return };
        for i in std::mem::take(&mut self.selected).into_iter().rev() {
            view.neon.remove(i);
        }
        self.drawing = None;
        self.changed("");
    }

    fn copy(&mut self, mirror: bool) {
        let Some(view) = &self.stage.view else { return };
        let copy = |i: &usize| {
            let n = view.neon.get(*i)?;
            Some(if mirror { n.mirrored() } else { Neon { name: format!("{} (copy)", n.name), center: n.center + Vec3::Y * 0.05, ..n.clone() } })
        };
        let new = self.selected.iter().filter_map(copy).collect();
        self.add(new);
    }

    fn nudge(&mut self, by: Vec3) {
        let Some(view) = &mut self.stage.view else { return };
        self.selected.iter().for_each(|i| view.neon[*i].center += by);
        self.changed("nudge");
    }

    /// Writes the lights: into a copy of the ZIP, or into the unpacked folder after a backup.
    fn save(&mut self, shared: &mut Shared) {
        let (Some(view), Some(path)) = (&self.stage.view, &self.path) else { return };
        let (mut files, bytes, count) = match written(view, self.pattern) {
            Ok(files) => files,
            Err(e) => return shared.error(e),
        };
        let mut target = path.clone();
        if kit::has_extension(path, "zip") {
            let Some(copy) = kit::pick_save(&kit::file_name(path), "Car", "zip") else { return };
            if copy == *path {
                return shared.error("Choose another name or folder. The original stays as it is.");
            }
            if let Err(e) = std::fs::copy(path, &copy) {
                return shared.error(format!("{}: {e}", copy.display()));
            }
            for file in &mut files {
                if let kit::Source::Zip(archive, _) = file {
                    archive.clone_from(&copy);
                }
            }
            target = copy;
        }
        match files.iter().zip(&bytes).try_for_each(|(f, b)| f.write(b)) {
            Ok(()) => {
                shared.saved(&target);
                shared.status = format!("Saved {} with {count} new lights.", target.display());
                self.history.dirty = false;
            }
            Err(e) => {
                // An unfinished copy is of no use; the original was not touched.
                if target != *path {
                    let _ = std::fs::remove_file(&target);
                }
                shared.error(e);
            }
        }
    }

    // ------------------------------------------------------------ bar on top

    fn header(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let keys = kit::file_keys(ui);
        let open = self.stage.view.is_some();
        ui.horizontal(|ui| {
            ui.label(strong("Light Editor", 18.0));
            if let (Some(path), Some(view)) = (&self.path, &self.stage.view) {
                let scene = &view.loaded.scene;
                let text = format!("{}   {} lights · {} parts", kit::file_name(path), scene.extras.lights.len(), scene.instances.len());
                ui.label(RichText::new(text).size(12.0).color(palette(ui).secondary));
            }
            ui.add_space(8.0);
            for (mode, symbol, name, hint) in [
                (Mode::Lights, icon::LIGHTBULB, "Lights", "Single lights, cockpit lights and strips"),
                (Mode::Stars, icon::STAR_FOUR, "Star dots", "A model of small dots, for a starlight roof or a logo"),
                (Mode::Lamps, icon::HEADLIGHTS, "Lamps", "Working lights for a new headlight or taillight model"),
            ] {
                let kind = if self.mode == mode { Kind::Accent } else { Kind::Standard };
                if sized_button(ui, symbol, name, kind, vec2(0.0, 26.0)).on_hover_text(hint).clicked() {
                    self.enter(mode);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let changed = open && self.state() != State::default();
                let hint = "Saves a new copy of the car ZIP. The original is never changed.";
                ui.add_enabled_ui(changed, |ui| {
                    if theme::button(ui, icon::FLOPPY_DISK, "Save car", Kind::Accent).on_hover_text(hint).clicked() || changed && keys.save {
                        self.save(shared);
                    }
                });
                if theme::button(ui, icon::FOLDER_OPEN, "Open car", Kind::Standard).clicked() || keys.open {
                    let dialog = rfd::FileDialog::new().add_filter("Cars and models", &["zip", "carbin", "modelbin", "fbx", "obj", "glb"]);
                    if let Some(path) = dialog.pick_file() {
                        shared.remember(&path, crate::data::Page::Neon);
                        self.load(ui.ctx(), path);
                    }
                }
                let redo = kit::shortcut(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || kit::shortcut(ui, Modifiers::COMMAND, Key::Y);
                let undo = kit::shortcut(ui, Modifiers::COMMAND, Key::Z);
                if (kit::command(ui, icon::ARROW_CLOCKWISE, "", "Redo", self.history.can_redo()) || redo) && self.history.can_redo() {
                    self.restore(true);
                }
                if (kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "", "Undo", self.history.can_undo()) || undo) && self.history.can_undo() {
                    self.restore(false);
                }
            });
        });
    }

    // ------------------------------------------------------------ left side

    fn left(&mut self, ui: &mut Ui, shared: &mut Shared) {
        title(ui, "ADD LIGHTS");
        let width = (ui.available_width() - 6.0) / 2.0;
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let before = self.tool;
        ui.add_enabled_ui(self.stage.view.is_some(), |ui| {
            ui.horizontal(|ui| {
                if tile(ui, self.tool == Tool::Select, icon::CURSOR, "Select", "Pick, move", width) {
                    self.tool = Tool::Select;
                }
                if tile(ui, self.tool == Tool::Single, icon::SUN, "Single", "One light", width) {
                    self.tool = Tool::Single;
                }
            });
            ui.horizontal(|ui| {
                if tile(ui, self.tool == Tool::Strip, icon::LINE_SEGMENTS, "Strip", "Curved line", width) {
                    (self.tool, self.drawing) = (Tool::Strip, None);
                }
                if tile(ui, false, icon::STEERING_WHEEL, "Cockpit", "Cabin light", width) {
                    self.tool = Tool::Select;
                    self.cockpit();
                }
            });
        });
        if self.tool != before {
            self.drawing = None;
        }
        let hint = match (self.tool, self.drawing) {
            (Tool::Select, _) => "Click a light to select it and drag it to move it. Drag beside it to orbit, Shift-drag to pan, scroll to zoom.",
            (Tool::Single, _) => "Click on the car to place a light.",
            (Tool::Strip, None) => "Click on the car where the strip begins.",
            (Tool::Strip, Some(_)) => "Click the next points. Return or Esc ends the strip.",
        };
        caption(ui, hint, 11.0);
        theme::line(ui);
        ui.horizontal(|ui| {
            title(ui, "YOUR LIGHTS");
            if toggle(ui, self.several, "Several", "Clicks add to the selection") {
                self.several = !self.several;
            }
            if toggle(ui, false, "None", "Select nothing") {
                self.selected.clear();
            }
        });
        let foot = 256.0;
        let height = (ui.available_height() - foot).max(80.0);
        let (mut clicked, mut visible) = (None, None);
        ScrollArea::vertical().id_salt("neon-list").max_height(height).auto_shrink(false).show(ui, |ui| {
            let Some(view) = &self.stage.view else { return };
            ui.spacing_mut().item_spacing.y = 3.0;
            for (i, n) in view.neon.iter().enumerate() {
                let p = palette(ui);
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
                let on = self.selected.contains(&i);
                ui.painter().rect_filled(rect, 6.0, if on || response.hovered() { p.control_hover } else { p.control });
                if on {
                    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 1.5, p.accent_text);
                }
                let [r, g, b] = n.color[0].to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
                ui.painter().circle_filled(rect.left_center() + vec2(13.0, 0.0), 4.5, Color32::from_rgb(r, g, b));
                let color = if n.on { p.text } else { p.tertiary };
                let name = ui.painter().with_clip_rect(rect.with_max_x(rect.right() - 48.0).intersect(ui.clip_rect()));
                name.text(rect.left_center() + vec2(25.0, 0.0), Align2::LEFT_CENTER, &n.name, FontId::new(12.0, theme::semibold()), color);
                let count = n.points().len().to_string();
                ui.painter().text(rect.right_center() - vec2(28.0, 0.0), Align2::RIGHT_CENTER, count, FontId::proportional(10.5), p.secondary);
                let eye = Rect::from_center_size(rect.right_center() - vec2(13.0, 0.0), vec2(20.0, 20.0));
                let look = ui.interact(eye, response.id.with("eye"), Sense::click());
                let symbol = if n.on { icon::EYE } else { icon::EYE_SLASH };
                ui.painter().text(eye.center(), Align2::CENTER_CENTER, symbol, FontId::proportional(13.0), p.secondary);
                if look.on_hover_text("Switch on or off").clicked() {
                    visible = Some(i);
                } else if response.clicked() {
                    clicked = Some(i);
                }
            }
            if view.neon.is_empty() {
                caption(ui, "No lights yet. \"Cockpit\" puts a light into the cabin, \"Single\" places one where you click.", 11.0);
            }
        });
        if let Some(i) = clicked {
            self.select(i, ui.input(|i| i.modifiers.command || i.modifiers.shift));
        }
        if let (Some(i), Some(view)) = (visible, &mut self.stage.view) {
            view.neon[i].on = !view.neon[i].on;
            self.changed("");
        }
        let used: usize = self.stage.view.iter().flat_map(|v| &v.neon).filter(|n| n.on).map(|n| n.points().len()).sum();
        let more = if used > MAX_LAMPS { format!(" The preview shows the first {MAX_LAMPS}.") } else { String::new() };
        ui.label(RichText::new(format!("{used} lights in total.{more}")).size(11.5));
        theme::line(ui);
        title(ui, "LIGHT TYPE");
        let lamps = self.stage.view.as_ref().map_or(&[][..], |v| &v.loaded.scene.extras.own_lamps[..]);
        let plate = lamps.iter().find(|g| g.name.contains("Plate")).map(|g| g.example);
        let first = lamps.first().map(|g| g.example);
        let on_plate = plate.is_some() && plate == Some(self.pattern);
        ui.horizontal(|ui| {
            let half = vec2((ui.available_width() - 6.0) / 2.0, 26.0);
            let kind = |on| if on { Kind::Accent } else { Kind::Standard };
            if sized_button(ui, "", "Own presets", kind(!on_plate), half).clicked() {
                self.pattern = first.unwrap_or(0);
            }
            ui.add_enabled_ui(plate.is_some(), |ui| {
                let button = sized_button(ui, "", "Plate light", kind(on_plate), half);
                if button.on_disabled_hover_text("The open car has no plate light").clicked() {
                    self.pattern = plate.unwrap_or(0);
                }
            });
        });
        caption(ui, "Each color gets its own preset. It switches on with the lamp chosen under Behaviour.", 11.0);
        theme::line(ui);
        title(ui, "CAR'S OWN LIGHTS");
        caption(ui, "Change the color of the car's headlights, taillights and other lights.", 11.0);
        let full = vec2(ui.available_width(), 28.0);
        ui.add_enabled_ui(!lamps.is_empty(), |ui| {
            let button = sized_button(ui, icon::PALETTE, "Change colors...", Kind::Standard, full);
            if button.on_disabled_hover_text("Open a car with Lights.bin and LightPresets.bin").clicked() {
                self.own_open = !self.own_open;
            }
        });
        ui.horizontal(|ui| {
            if theme::button(ui, icon::FOLDER_OPEN, "Layout", Kind::Ghost).on_hover_text("Load lights from a file").clicked()
                && let Some(path) = kit::pick("Light layout", &["json"])
            {
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| neon::from_json(&t).map_err(|e| e.0)) {
                    Ok(list) => self.add(list),
                    Err(e) => shared.error(e),
                }
            }
            let list = self.stage.view.as_ref().map(|v| v.neon.clone()).unwrap_or_default();
            ui.add_enabled_ui(!list.is_empty(), |ui| {
                if theme::button(ui, icon::FLOPPY_DISK, "Layout", Kind::Ghost).on_hover_text("Save the lights to a file, for other cars").clicked()
                    && let Some(path) = kit::pick_save("lights.json", "Light layout", "json")
                {
                    match kit::write_file(&path, neon::to_json(&list).as_bytes()) {
                        Ok(()) => shared.saved(&path),
                        Err(e) => shared.error(e),
                    }
                }
            });
        });
    }

    fn select(&mut self, i: usize, add: bool) {
        if add || self.several {
            if !self.selected.remove(&i) {
                self.selected.insert(i);
            }
        } else {
            self.selected = BTreeSet::from([i]);
        }
    }

    // ------------------------------------------------------------ right side

    fn right(&mut self, ui: &mut Ui) {
        let count = self.selected.len();
        ui.horizontal(|ui| {
            title(ui, &match count {
                0 => "NOTHING SELECTED".to_owned(),
                1 => "1 LIGHT SELECTED".to_owned(),
                n => format!("{n} LIGHTS SELECTED"),
            });
        });
        let first = self.selected.first().and_then(|i| self.stage.view.as_ref()?.neon.get(*i).cloned());
        let Some(before) = first else {
            caption(ui, "Add a light on the left, or click one on the car.", 11.0);
            return;
        };
        let mut n = before.clone();
        if count > 1 {
            caption(ui, "Changes apply to all of them.", 11.0);
        } else {
            let width = ui.available_width();
            kit::text_field(ui, &mut n.name, width, "Name");
        }
        let mut action = None;
        ScrollArea::vertical().id_salt("neon-values").auto_shrink(false).show(ui, |ui| {
            theme::card(ui, 10, |ui| {
                ui.label(strong(format!("{}  Color", icon::CIRCLE_HALF), 13.0));
                ui.horizontal(|ui| {
                    let names = ["One color", "Gradient", "Pattern"];
                    let third = vec2((ui.available_width() - 12.0) / 3.0, 25.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for ((colors, _), name) in COLORS.into_iter().zip(names) {
                        let kind = if n.colors == colors { Kind::Accent } else { Kind::Standard };
                        if sized_button(ui, "", name, kind, third).clicked() {
                            n.colors = colors;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    for (i, color) in n.color.iter_mut().enumerate() {
                        if i == 0 || n.colors != Colors::One {
                            small_color(ui, color);
                            let bytes = color.to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                            let [r, g, b] = bytes;
                            let text = format!("#{r:02x}{g:02x}{b:02x}");
                            if let Some(new) = kit::text_when_done(ui, ("hex", i), &text, 84.0, "#rrggbb")
                                && let Ok(v) = u32::from_str_radix(new.trim().trim_start_matches('#'), 16)
                            {
                                *color = Vec3::new((v >> 16 & 255) as f32, (v >> 8 & 255) as f32, (v & 255) as f32) / 255.0;
                            }
                        }
                    }
                });
                let size = vec2((ui.available_width() - 7.0 * 4.0) / 8.0, 17.0);
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for row in PALETTE.chunks(8) {
                    ui.horizontal(|ui| {
                        for color in row {
                            let color = Vec3::from(color.map(|c| f32::from(c) / 255.0));
                            let response = chip(ui, color, size);
                            let second = n.colors != Colors::One && ui.input(|i| i.modifiers.shift);
                            if n.color[0].distance(color) < 0.004 {
                                ui.painter().rect_stroke(response.rect, 5.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
                            }
                            if response.on_hover_text("Shift: second color").clicked() {
                                n.color[usize::from(second)] = color;
                            }
                        }
                    });
                }
            });
            theme::card(ui, 10, |ui| {
                ui.label(strong(format!("{}  Light", icon::SUN), 13.0));
                let text = format!("{:.0}%", n.brightness * 75.0);
                slider(ui, "Brightness", &mut n.brightness, 0.0..=4.0, text);
                let text = format!("{:.0} cm", n.reach * 100.0);
                slider(ui, "Glow spread", &mut n.reach, 0.1..=4.0, text);
                let total = before.total();
                if n.shape != Shape::Single && total > 0.0 {
                    let mut space = total / n.count.max(1) as f32 * 100.0;
                    let text = format!("{space:.0} cm");
                    if slider(ui, "Space between lights", &mut space, 3.0..=60.0, text) {
                        n.count = (total * 100.0 / space).round().clamp(1.0, MAX_LAMPS as f32) as usize;
                    }
                }
                let text = format!("{:.1} cm", self.gap * 100.0);
                slider(ui, "Distance from the surface", &mut self.gap, 0.0..=0.15, text);
                ui.checkbox(&mut n.dots, "Visible glowing dots").on_hover_text("In the game each light also shows as a small glowing dot");
                ui.checkbox(&mut self.follow, "Follow the surface between points");
            });
            theme::card(ui, 10, |ui| {
                ui.label(strong(format!("{}  Behaviour", icon::LIGHTNING), 13.0));
                ui.label(RichText::new("Shine").size(12.0));
                let near = SHINE.iter().find(|s| s.1.distance(n.shine) < 0.02);
                egui::ComboBox::from_id_salt("shine").width(ui.available_width()).selected_text(near.map_or("Away from the car", |s| s.0)).show_ui(ui, |ui| {
                    for (name, direction) in SHINE {
                        ui.selectable_value(&mut n.shine, direction, name);
                    }
                });
                let text = format!("{:.0}%", n.bundle * 100.0);
                slider(ui, "Narrow beam", &mut n.bundle, 0.0..=1.0, text);
                ui.label(RichText::new("Turns on with").size(12.0));
                let groups = self.stage.view.as_ref().map_or(&[][..], |v| &v.loaded.scene.extras.own_lamps[..]);
                let name = groups.iter().find(|g| g.example == self.pattern).map_or("Headlights (default)", |g| g.name.as_str());
                ui.add_enabled_ui(!groups.is_empty(), |ui| {
                    egui::ComboBox::from_id_salt("turns-on").width(ui.available_width()).selected_text(name).show_ui(ui, |ui| {
                        for group in groups {
                            ui.selectable_value(&mut self.pattern, group.example, &group.name);
                        }
                    });
                });
                ui.checkbox(&mut n.cockpit, "Inside the car (cockpit view)").on_hover_text("For lights in the cabin, so that the cockpit camera shows them too");
            });
            theme::card(ui, 10, |ui| {
                ui.horizontal(|ui| {
                    ui.label(strong(format!("{}  Position", icon::ARROWS_OUT_CARDINAL), 13.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_salt("step").width(64.0).selected_text(format!("{:.0} cm", self.step * 100.0)).show_ui(ui, |ui| {
                            for step in [0.01, 0.05, 0.10, 0.25] {
                                ui.selectable_value(&mut self.step, step, format!("{:.0} cm", step * 100.0));
                            }
                        });
                    });
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let size = vec2((ui.available_width() - 3.0 * 12.0 - 24.0) / 6.0, 24.0);
                    for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                        ui.label(RichText::new(name).size(11.0).color(palette(ui).secondary));
                        for (sign, text) in [(-1.0, icon::MINUS), (1.0, icon::PLUS)] {
                            if sized_button(ui, text, "", Kind::Standard, size).clicked() {
                                n.center[axis] += sign * self.step;
                            }
                        }
                    }
                });
                if n.shape == Shape::Strip && count == 1 {
                    let text = format!("{:.2} m", n.length);
                    slider(ui, "Length", &mut n.length, 0.05..=6.0, text);
                    let text = format!("{:.0}°", n.turn);
                    slider(ui, "Turn", &mut n.turn, -180.0..=180.0, text);
                    let text = format!("{:.0}°", n.tilt);
                    slider(ui, "Tilt", &mut n.tilt, -90.0..=90.0, text);
                }
                if sized_button(ui, "", "Stick to surface", Kind::Standard, vec2(ui.available_width(), 26.0)).clicked() {
                    action = Some(3);
                }
                caption(ui, "In the view: drag a point to slide it along the car, or drag a line to move all of it. Hold X, Y or Z for one direction. Arrow keys and Page Up / Page Down nudge it.", 11.0);
            });
            ui.horizontal(|ui| {
                let third = vec2((ui.available_width() - 12.0) / 3.0, 27.0);
                ui.spacing_mut().item_spacing.x = 6.0;
                for (i, name) in ["Mirror", "Duplicate", "Delete"].into_iter().enumerate() {
                    if sized_button(ui, "", name, Kind::Standard, third).clicked() {
                        action = Some(i);
                    }
                }
            });
        });
        if n != before
            && let Some(view) = &mut self.stage.view
        {
            for (k, i) in self.selected.iter().enumerate() {
                if k == 0 { view.neon[*i] = n.clone() } else { apply(&mut view.neon[*i], &before, &n) }
            }
            self.changed("values");
        }
        match action {
            Some(0) => self.copy(true),
            Some(1) => self.copy(false),
            Some(2) => self.remove(),
            Some(_) => self.stick(),
            None => {}
        }
    }

    // ------------------------------------------------------------ view

    fn canvas(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let rect = ui.available_rect_before_wrap();
        if self.mode == Mode::Stars && self.stars_ready() {
            return self.stars_canvas(ui, rect, shared);
        }
        if self.stage.view.is_none() {
            ui.painter().rect_filled(rect, 10.0, Color32::from_rgb(0x12, 0x12, 0x15));
            if self.loading.is_some() {
                ui.put(Rect::from_center_size(rect.center(), vec2(36.0, 36.0)), egui::Spinner::new().size(36.0));
            } else {
                let hint = "Lights can only be written into a car that contains Lights.bin and LightPresets.bin.";
                theme::empty_state(ui, rect, icon::LIGHTBULB_FILAMENT, "No car open", "Drop a car ZIP here, or use Open car", hint);
            }
            return;
        }
        let response = self.stage.show(ui, rect, shared.gpu.as_ref());
        if self.mode == Mode::Lamps {
            self.lamps_pointer(ui, rect, response.as_ref());
        } else {
            self.pointer(ui, rect, response.as_ref());
        }
        self.markers(ui, rect);
        if self.mode == Mode::Lamps {
            self.lamp_markers(ui, rect);
        }
        self.bar(ui, rect);
        self.own_lights(ui, rect);
        if let (Some(path), Some(view)) = (&self.path, &self.stage.view) {
            let used: usize = view.neon.iter().filter(|n| n.on).map(|n| n.points().len()).sum();
            let text = format!("{} · {used} added lights", kit::file_name(path));
            let galley = ui.painter().layout_no_wrap(text, FontId::proportional(11.0), Color32::from_gray(190));
            let at = Rect::from_min_size(rect.left_bottom() + vec2(10.0, -32.0), galley.size() + vec2(16.0, 10.0));
            ui.painter().rect(at, 6.0, Color32::from_black_alpha(150), Stroke::new(1.0, Color32::from_gray(50)), egui::StrokeKind::Inside);
            ui.painter().galley(at.min + vec2(8.0, 5.0), galley, Color32::WHITE);
        }
    }

    /// The light under the pointer, with the corner of its line if one is there
    fn hit(&self, rect: Rect, pointer: Pos2) -> Option<(usize, Option<usize>)> {
        let view = self.stage.view.as_ref()?;
        let near = |p: Vec3| screen(view, rect, p).map(|s| s.distance(pointer)).filter(|d| *d < 10.0);
        let mut best: Option<(f32, usize, Option<usize>)> = None;
        for (i, n) in view.neon.iter().enumerate().filter(|(_, n)| n.on) {
            let corners = n.path.iter().enumerate().map(|(k, p)| (n.center + *p, Some(k)));
            for (p, corner) in corners.chain(n.points().into_iter().map(|p| (p.0, None))) {
                // Corners of the selected line come first.
                let bonus = if corner.is_some() && self.selected.contains(&i) { 6.0 } else { 0.0 };
                if let Some(d) = near(p).map(|d| d - bonus)
                    && best.is_none_or(|b| d < b.0)
                {
                    best = Some((d, i, corner.filter(|_| self.selected.contains(&i))));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    fn pointer(&mut self, ui: &mut Ui, rect: Rect, response: Option<&egui::Response>) {
        let Some(response) = response else { return };
        let aspect = rect.width() / rect.height();
        let point = |p: Pos2| plane(rect, p);
        if response.drag_started_by(egui::PointerButton::Primary)
            && self.tool == Tool::Select
            && let Some(hit) = ui.input(|i| i.pointer.press_origin()).and_then(|p| self.hit(rect, p))
        {
            if !self.selected.contains(&hit.0) {
                self.select(hit.0, false);
            }
            self.drag = Some(hit);
            self.drags += 1;
        }
        // While a light is dragged the camera stands still.
        self.stage.hold = self.drag.is_some();
        if let (Some((light, corner)), Some(pointer)) = (self.drag, response.interact_pointer_pos())
            && response.dragged()
            && response.drag_delta() != egui::Vec2::ZERO
            && let Some(view) = &mut self.stage.view
        {
            let n = &view.neon[light];
            let start = n.center + corner.and_then(|c| n.path.get(c).copied()).unwrap_or(Vec3::ZERO);
            let onto = corner.is_some() || n.shape == Shape::Single;
            let surface = onto.then(|| view.surface(point(pointer), aspect)).flatten();
            let mut by = match surface {
                Some((at, normal)) => at + normal * self.gap - start,
                None => {
                    // In the plane that faces the viewer, through the light
                    let (from, to) = (view.camera.ray(point(pointer - response.drag_delta()), aspect), view.camera.ray(point(pointer), aspect));
                    let facing = view.camera.backward();
                    let at = |(o, d): (Vec3, Vec3)| o + d * ((start - o).dot(facing) / d.dot(facing));
                    at(to) - at(from)
                }
            };
            let locked = ui.input(|i| [Key::X, Key::Y, Key::Z].map(|k| i.key_down(k)));
            if let Some(axis) = locked.iter().position(|l| *l) {
                by *= [Vec3::X, Vec3::Y, Vec3::Z][axis];
            }
            if by.is_finite() && by.length() < 20.0 {
                match corner {
                    Some(c) => view.neon[light].path[c] += by,
                    None => self.selected.iter().for_each(|i| view.neon[*i].center += by),
                }
                self.changed(&format!("drag {}", self.drags));
            }
        }
        if !response.dragged() {
            self.drag = None;
        }
        if response.clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            if self.tool == Tool::Select {
                match self.hit(rect, pointer) {
                    Some((i, _)) => self.select(i, ui.input(|i| i.modifiers.command || i.modifiers.shift)),
                    None => self.selected.clear(),
                }
            } else if let Some((at, normal)) = self.stage.view.as_ref().and_then(|v| v.surface(point(pointer), aspect)) {
                self.place(at, normal);
            }
        }
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if key(Key::Escape) || key(Key::Enter) {
            (self.tool, self.drawing) = (Tool::Select, None);
        }
        if !self.selected.is_empty() {
            if key(Key::Delete) || key(Key::Backspace) {
                return self.remove();
            }
            for (k, by) in [
                (Key::ArrowLeft, Vec3::NEG_X),
                (Key::ArrowRight, Vec3::X),
                (Key::ArrowUp, Vec3::Z),
                (Key::ArrowDown, Vec3::NEG_Z),
                (Key::PageUp, Vec3::Y),
                (Key::PageDown, Vec3::NEG_Y),
            ] {
                if key(k) {
                    self.nudge(by * self.step);
                }
            }
        }
    }

    /// Dots on the lights: white for corners that can be dragged, small ones for the lamps of the car
    fn markers(&self, ui: &Ui, rect: Rect) {
        let Some(view) = &self.stage.view else { return };
        let painter = ui.painter().with_clip_rect(rect);
        let extras = &view.loaded.scene.extras;
        if self.stock {
            for (i, light) in extras.lights.iter().enumerate() {
                let group = extras.own_lamps.iter().position(|g| g.members.contains(&i));
                let color = group.map_or(Vec3::ONE, |g| view.own_colors.get(&g).copied().unwrap_or(extras.own_lamps[g].color));
                let [r, g, b] = color.to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
                if let Some(at) = screen(view, rect, light.position.truncate()) {
                    let marked = self.shown.is_some() && group == self.shown;
                    painter.circle(at, if marked { 6.0 } else { 2.5 }, Color32::from_rgb(r, g, b), Stroke::new(1.0, Color32::from_black_alpha(120)));
                }
            }
        }
        for i in self.selected.iter().filter(|_| self.mode == Mode::Lights) {
            let Some(n) = view.neon.get(*i) else { continue };
            for (p, _) in n.points() {
                if let Some(at) = screen(view, rect, p) {
                    painter.circle_filled(at, 1.8, Color32::from_white_alpha(170));
                }
            }
            for p in &n.path {
                if let Some(at) = screen(view, rect, n.center + *p) {
                    painter.circle(at, 4.5, Color32::WHITE, Stroke::new(1.0, Color32::BLACK));
                }
            }
        }
    }

    fn bar(&mut self, ui: &mut Ui, rect: Rect) {
        let area = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(rect.width() - 16.0, 60.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            ui.horizontal_wrapped(|ui| {
                let aspect = rect.width() / rect.height();
                for (name, direction) in [
                    ("3D", Vec3::new(0.62, 0.22, 0.75)),
                    ("Top", Vec3::Y),
                    ("Under", Vec3::NEG_Y),
                    ("Left", Vec3::NEG_X),
                    ("Right", Vec3::X),
                    ("Front", Vec3::Z),
                    ("Rear", Vec3::NEG_Z),
                ] {
                    if toggle(ui, false, name, "Look from this side") {
                        self.stage.look_from(direction.normalize());
                        self.stage.frame_all();
                    }
                }
                if toggle(ui, false, "Inside", "Look at the cockpit from the driver's seat")
                    && let Some(view) = &mut self.stage.view
                    && let Some((min, max)) = view.bounds()
                {
                    let head = (min + max) / 2.0 + Vec3::Y * (max.y - min.y) * 0.18;
                    view.camera.frame((head - 0.35, head + 0.35), aspect);
                    view.camera.look_from(Vec3::NEG_Z);
                    self.stage.redraw();
                }
                theme::separator(ui);
                let o = &mut self.stage.options;
                let studio = o.surroundings.lamps > 0.0;
                let night = o.surroundings.sun_strength < 0.5;
                for (i, (on, name, hint)) in [
                    (o.glass, "Glass", "Show the windows"),
                    (o.cut, "Cutaway", "Show one half, to look inside"),
                    (self.stock, "Stock lights", "Show the lamps the car already has"),
                    (o.glow, "Glow preview", "Show the light of your lights"),
                    (studio, "Studio light", "Long lamps above the car"),
                    (night, "Night", "Only your lights shine"),
                    (!o.single_color, "Textures", "Show materials and textures"),
                ]
                .into_iter()
                .enumerate()
                {
                    if !toggle(ui, on, name, hint) {
                        continue;
                    }
                    match i {
                        0 => o.glass = !on,
                        1 => o.cut = !on,
                        2 => self.stock = !on,
                        3 => o.glow = !on,
                        4 => o.surroundings.lamps = if on { 0.0 } else { 0.35 },
                        5 => {
                            o.surroundings.sun_strength = if on { 1.5 } else { 0.06 };
                            o.surroundings.lamps = if on { 0.35 } else { 0.0 };
                        }
                        _ => (o.single_color, o.color) = (on, o.paint),
                    }
                }
                theme::flyout(ui, "", "Look...", 26.0, |ui| self.look(ui));
                theme::flyout(ui, "", "Parts...", 26.0, |ui| self.parts(ui));
            });
        });
    }

    fn look(&mut self, ui: &mut Ui) {
        let o = &mut self.stage.options;
        egui::ComboBox::from_label("Scene").selected_text(o.scene).show_ui(ui, |ui| {
            for (i, scene) in SCENES.iter().enumerate() {
                if ui.selectable_label(o.scene == scene.0, scene.0).clicked() {
                    o.choose_scene(i);
                }
            }
        });
        ui.checkbox(&mut o.surroundings.show_lines, "Grid on the ground");
        ui.horizontal(|ui| {
            for (label, color) in [("Car", &mut o.paint), ("Ground", &mut o.surroundings.ground), ("Background", &mut o.surroundings.sky)] {
                let mut value = Vec3::from(*color);
                if small_color(ui, &mut value) {
                    *color = value.to_array();
                    if label == "Background" {
                        o.surroundings.horizon = *color;
                    }
                }
                ui.label(label);
            }
        });
        let ([exposure, _, saturation, _], [fog, rain, _]) = (&mut o.post, &mut o.weather);
        for (label, value, range) in [
            ("Exposure", exposure, 0.2..=4.0),
            ("Saturation", saturation, 0.0..=2.0),
            ("Reflection", &mut o.reflection, 0.0..=1.0),
            ("Fog", fog, 0.0..=1.0),
            ("Rain", rain, 0.0..=1.0),
        ] {
            let text = format!("{value:.2}");
            slider(ui, label, value, range, text);
        }
        if theme::button(ui, "", "Reset look", Kind::Standard).clicked() {
            let lod = o.lod;
            dark(&mut self.stage);
            self.stage.options.lod = lod;
        }
    }

    /// Switches parts of the car on and off.
    fn parts(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.stage.options.upgrades, "Upgrade parts");
        let Some(view) = &mut self.stage.view else { return };
        let mut parts: BTreeMap<String, Vec<_>> = BTreeMap::new();
        for id in view.listed() {
            let model = &view.loaded.scene.models[view.loaded.scene.instances[id.0].model];
            parts.entry(forzacreator_formats::scene::file_name(&model.path).to_owned()).or_default().push(id);
        }
        let mut changed = false;
        ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (name, ids) in parts {
                let mut on = ids.iter().any(|id| !view.hidden.contains(id));
                if ui.checkbox(&mut on, name).changed() {
                    if on { view.hidden.retain(|id| !ids.contains(id)) } else { view.hidden.extend(ids) }
                    changed = true;
                }
            }
        });
        if changed {
            self.stage.redraw();
        }
    }

    /// Window with the lamps of the car, at the top right of the view
    fn own_lights(&mut self, ui: &mut Ui, rect: Rect) {
        let mut open = self.own_open;
        let (mut change, mut focus) = (None, None);
        let width = 330.0;
        egui::Window::new("Car's own lights")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(width)
            .default_pos(rect.right_top() + vec2(-width - 30.0, 74.0))
            .show(ui.ctx(), |ui| {
                ui.set_width(width);
                let text = "Changes only the color of the light the car's own lamps give, the beam and its glow. Nothing is added or removed. \
                            Glass and bulbs keep their look. Not tested in the game yet.";
                caption(ui, text, 11.0);
                let Some(view) = &self.stage.view else { return };
                ScrollArea::vertical().max_height((rect.height() - 200.0).max(160.0)).show(ui, |ui| {
                    let mut last = None;
                    for (i, own) in view.loaded.scene.extras.own_lamps.iter().enumerate() {
                        if last != Some(own.front) {
                            title(ui, if own.front { "FRONT" } else { "REAR" });
                            last = Some(own.front);
                        }
                        ui.horizontal(|ui| {
                            let mut color = view.own_colors.get(&i).copied().unwrap_or(own.color);
                            if small_color(ui, &mut color) {
                                change = Some((i, Some(color)));
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.set_width(width - 170.0);
                                ui.add(egui::Label::new(strong(&own.name, 12.5)).wrap());
                                ui.label(RichText::new(format!("{} lights", own.count)).size(10.5).color(palette(ui).secondary));
                                if own.name.contains(" + ") {
                                    let text = "These share their settings in this car, so they change together.";
                                    ui.label(RichText::new(text).size(10.5).color(palette(ui).critical));
                                }
                            });
                            if theme::button(ui, "", "Show", Kind::Standard).clicked() {
                                focus = Some(i);
                            }
                            ui.add_enabled_ui(view.own_colors.contains_key(&i), |ui| {
                                if theme::button(ui, "", "Reset", Kind::Ghost).clicked() {
                                    change = Some((i, None));
                                }
                            });
                        });
                        theme::line(ui);
                    }
                });
                caption(ui, "Strong colors such as deep red or blue look darker on the road: the beam keeps the same strength.", 11.0);
            });
        self.own_open = open;
        if let (Some((i, color)), Some(view)) = (change, &mut self.stage.view) {
            match color {
                Some(color) => drop(view.own_colors.insert(i, color)),
                None => drop(view.own_colors.remove(&i)),
            }
            self.changed(&format!("own {i}"));
        }
        if let (Some(i), Some(view)) = (focus, &mut self.stage.view) {
            self.shown = if self.shown == Some(i) { None } else { Some(i) };
            self.stock = true;
            let front = view.loaded.scene.extras.own_lamps[i].front;
            view.camera.look_from(Vec3::new(0.45, 0.2, if front { 0.87 } else { -0.87 }));
            self.stage.redraw();
        }
    }
}

impl ToolPage for NeonPage {
    /// Only the lights themselves, as a layout that fits every car
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let lights = self.stage.view.as_ref().map(|v| &v.neon).filter(|n| !n.is_empty());
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map_or("lights".into(), |s| s.to_string_lossy());
        let source = kit::Source::New(format!("{stem}_lights.json"));
        lights.map_or(Vec::new(), |l| kit::unsaved([(&source, &self.history, &(|| Ok(neon::to_json(l).into_bytes())) as _)]))
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.receive(shared);
        self.update_stars();
        egui::Frame::new().inner_margin(10).show(ui, |ui| {
            self.header(ui, shared);
            ui.add_space(4.0);
            let area = ui.available_rect_before_wrap();
            let (left, right) = (area.left() + 226.0, area.right() - 274.0);
            for (i, rect) in [
                Rect::from_min_max(area.min, pos2(left, area.bottom())),
                Rect::from_min_max(pos2(left + 8.0, area.top()), pos2(right - 8.0, area.bottom())),
                Rect::from_min_max(pos2(right, area.top()), area.max),
            ]
            .into_iter()
            .enumerate()
            {
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt(("neon", i)), |ui| match i {
                    1 => self.canvas(ui, shared),
                    _ => kit::panel(ui, |ui| {
                        ui.set_height(ui.available_height());
                        match (self.mode, i) {
                            (Mode::Lights, 0) => self.left(ui, shared),
                            (Mode::Lights, _) => self.right(ui),
                            (Mode::Stars, 0) => self.stars_left(ui, shared),
                            (Mode::Stars, _) => self.stars_right(ui, shared),
                            (Mode::Lamps, 0) => self.lamps_left(ui),
                            (Mode::Lamps, _) => self.lamps_right(ui),
                        }
                    }),
                });
            }
        });
    }

    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.load(ctx, path);
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        match std::env::var("FORZACREATOR_DEMO").as_deref() {
            Ok("stars") => {
                let file = |name: &str| self.path.as_ref().unwrap().with_file_name(name);
                let (surface, logo) = (file("roof.obj"), image::open(file("logo.png")).unwrap().into_rgba8());
                let logo = forzacreator_formats::stardots::Picture { width: logo.width() as usize, height: logo.height() as usize, rgba: logo.into_raw() };
                self.enter(Mode::Stars);
                self.import_surface(&surface).unwrap();
                self.stars_demo(None, Some(logo));
            }
            Ok("lamps") => {
                self.enter(Mode::Lamps);
                tests::with_lights(self, &std::env::temp_dir().join("forzacreator_lamps_demo"));
                self.lamps_demo("scene/new_headlightL_a.modelbin", Vec3::new(-0.6, 0.62, 2.0));
                self.lamps_demo("scene/new_headlightR_a.modelbin", Vec3::new(0.6, 0.62, 2.0));
            }
            Ok("cockpit") => {
                self.cockpit();
                let front = |x: f32| Neon { center: Vec3::new(x, 0.62, 2.1), shine: Vec3::Z, color: [Vec3::new(0.9, 0.95, 1.0); 2], reach: 2.5, ..Neon::new(Shape::Single, "Headlight".into()) };
                self.add(vec![front(-0.62), front(0.62)]);
            }
            Ok("dots") => {
                self.sample();
                self.stage.view.iter_mut().flat_map(|v| &mut v.neon).for_each(|n| n.dots = true);
            }
            _ => self.sample(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forzacreator_formats::{geometry::Geometry, scene::Scene};
    use std::path::Path;

    /// A box of 2 x 1 x 4 m
    fn page() -> NeonPage {
        let corner = |i: usize| Vec3::new(if i & 1 == 0 { -1.0 } else { 1.0 }, if i & 2 == 0 { 0.0 } else { 1.0 }, if i & 4 == 0 { -2.0 } else { 2.0 });
        let sides = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 2, 6, 4], [1, 5, 7, 3], [2, 3, 7, 6], [0, 4, 5, 1]];
        let positions: Vec<Vec3> = (0..8).map(corner).collect();
        let body = Geometry {
            name: "body".into(),
            normals: vec![Vec3::Y; 8],
            positions,
            indices: sides.iter().flat_map(|s: &[u32; 4]| [s[0], s[1], s[2], s[0], s[2], s[3]]).collect(),
            ..Geometry::default()
        };
        let mut page = NeonPage::default();
        let scene = Scene::from_objects("", vec![body], Path::new(""));
        let looks = vec![scene.models[0].model.meshes.iter().map(|m| scene.look(0, m)).collect()];
        page.stage.show_loaded(Loaded { scene, looks, textures: Default::default(), warnings: Vec::new(), own: Default::default(), shade: Default::default(), damaged: false });
        page
    }

    /// Gives the car two headlights with their files in a folder.
    pub fn with_lights(page: &mut NeonPage, folder: &Path) {
        use forzacreator_formats::{glam::Vec4, lamps, lights::*, scene::Location};
        let preset = |id: u32, range: f32| {
            let color = [1f32; 3].iter().flat_map(|v| v.to_le_bytes()).collect();
            let number = |v: f32| v.to_le_bytes().to_vec();
            Preset { id, parameters: vec![(1, vec![1, 0, 0, 0]), (2, color), (3, number(range)), (4, number(2.0))], trailing: Vec::new() }
        };
        let presets = Presets { version: 2, presets: vec![preset(1, 40.0), preset(2, 90.0)], trailing: Vec::new() };
        let light = |id: u32, side: f32| {
            let position = Vec4::new(side * (0.55 + id as f32 * 0.05), 0.55, 2.1, 1.0);
            let placement = Placement { position, damage_position: position, ..Placement::default() };
            Light { id, attachment: u32::from(side > 0.0), placement, ..Light::default() }
        };
        let paths = ["scene/headlightL_a.modelbin", "scene/headlightR_a.modelbin"];
        let lights = Lights {
            version: 3,
            attachments: paths.map(|p| Attachment { path: p.into(), bone: 0 }).to_vec(),
            lights: vec![light(1, -1.0), light(2, -1.0), light(1, 1.0), light(2, 1.0)],
            ..Lights::default()
        };
        std::fs::create_dir_all(folder).unwrap();
        let files = [folder.join("Lights.bin"), folder.join("LightPresets.bin")];
        std::fs::write(&files[0], lights.write().unwrap()).unwrap();
        std::fs::write(&files[1], presets.write().unwrap()).unwrap();
        let extras = &mut page.stage.view.as_mut().unwrap().loaded.scene.extras;
        extras.lights = lights.lights.iter().map(|l| l.placement).collect();
        extras.lamps = lamps::donors(&lights, &presets);
        extras.own_lamps = neon::own_lamps(&lights, &presets);
        extras.light_files = files.map(|f| Some(Location::File(f)));
    }

    #[test]
    fn dots_are_spread_and_exported() {
        let mut page = page();
        assert_eq!(page.stars_demo(Some(0), None), 600);
        let view = page.stage.view.as_ref().unwrap();
        assert!(view.quiet && view.marks.len() == 600 * 6 && view.visible().count() == 1);
        let file = std::env::temp_dir().join("forzacreator_star_dots.obj");
        page.stars_export(&file, true).unwrap();
        let objects = forzacreator_formats::import::load(&file).unwrap();
        assert_eq!((objects.len(), objects[1].material.as_str()), (2, "StarDots_Stars_1"));
        // An imported surface keeps its units.
        let small: Vec<Geometry> = objects[..1].iter().cloned().map(|mut g| { g.positions.iter_mut().for_each(|p| *p *= 100.0); g }).collect();
        forzacreator_formats::obj::write_objects(&file, &small, |_| [1.0; 3]).unwrap();
        page.import_surface(&file).unwrap();
        page.stars_demo(None, None);
        page.stars_export(&file, false).unwrap();
        let top = forzacreator_formats::import::load(&file).unwrap()[0].bounds();
        // The box is inside out: its bottom looks up.
        assert!(top.0.y > 0.0 && top.1.y < 1.0 && top.1.x > 80.0, "{top:?}");
        page.enter(Mode::Lights);
        let view = page.stage.view.as_ref().unwrap();
        assert!(!view.quiet && view.marks.is_empty() && view.only.is_none());
        let _ = (std::fs::remove_file(file.with_extension("mtl")), std::fs::remove_file(file));
    }

    #[test]
    fn lamp_sets_are_written_with_the_lights() {
        let mut page = page();
        let folder = std::env::temp_dir().join("forzacreator_lamps_test");
        with_lights(&mut page, &folder);
        page.sample();
        let neon: usize = page.stage.view.as_ref().unwrap().neon.iter().map(|n| n.points().len()).sum();
        page.lamps_demo("scene/newL.modelbin", Vec3::new(-0.6, 0.8, 1.9));
        let (files, bytes, count) = written(page.stage.view.as_ref().unwrap(), 0).unwrap();
        assert_eq!(count, neon + 2);
        files.iter().zip(&bytes).for_each(|(f, b)| f.write(b).unwrap());
        let again = forzacreator_formats::lights::Lights::parse(&std::fs::read(folder.join("Lights.bin")).unwrap()).unwrap();
        assert_eq!((again.lights.len(), again.attachments[2].path.as_str()), (4 + neon + 2, "scene/newL.modelbin"));
        assert!(again.lights[4 + neon..].iter().all(|l| l.placement.position.x < 0.0 && l.attachment == 2));
        page.restore(false);
        assert!(page.stage.view.as_ref().unwrap().lamp_sets.is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn strips_follow_the_body_and_changes_can_be_undone() {
        let mut page = page();
        page.sample();
        assert_eq!(page.selected.len(), 4);
        page.tool = Tool::Strip;
        page.place(Vec3::new(1.0, 0.5, -1.0), Vec3::X);
        page.place(Vec3::new(1.0, 0.5, 1.0), Vec3::X);
        let strip = page.stage.view.as_ref().unwrap().neon[4].clone();
        assert!(strip.path.len() > 10 && (strip.total() - 2.0).abs() < 0.01, "{strip:?}");
        for (p, _) in strip.points() {
            assert!((p.x - 1.015).abs() < 1e-3, "{p}");
        }
        page.gap = 0.0;
        page.stick();
        let moved = &page.stage.view.as_ref().unwrap().neon[4];
        assert!(moved.points().iter().all(|p| (p.0.x - 1.0).abs() < 1e-3));
        page.copy(true);
        let mirrored = &page.stage.view.as_ref().unwrap().neon[5];
        assert!(mirrored.points().iter().all(|p| (p.0.x + 1.0).abs() < 1e-3));
        for _ in 0..5 {
            page.restore(false);
        }
        assert!(page.stage.view.as_ref().unwrap().neon.is_empty());
        page.restore(true);
        assert_eq!(page.stage.view.as_ref().unwrap().neon.len(), 4);
    }
}
