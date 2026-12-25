//! Star dots: a model of small dots over a surface, for a starlight roof or a logo.

use super::*;
use crate::render::LineVertex;
use forzacreator_formats::{
    geometry::Geometry,
    import, obj,
    stardots::{self, Dots, PATTERNS, Pattern, Picture, SIDES, STYLES, Settings, Side, Style},
};

enum Surface {
    /// Name of the file, metres for one of its units, objects in metres
    File(String, f32, Vec<Geometry>),
    /// Number of the placed model
    Part(usize),
}

pub struct Stars {
    settings: Settings,
    surface: Option<Surface>,
    only: bool,
    picking: bool,
    picture: Option<(String, Picture)>,
    dots: Dots,
    dirty: bool,
    /// Shows an imported surface without the car
    stage: Stage,
    color: usize,
}

impl Default for Stars {
    fn default() -> Self {
        let mut stage = Stage::default();
        dark(&mut stage);
        Self { settings: Settings::default(), surface: None, only: true, picking: false, picture: None, dots: Dots::default(), dirty: false, stage, color: 0 }
    }
}

const UNITS: [(f32, &str); 3] = [(1.0, "Metres"), (0.01, "Centimetres"), (0.001, "Millimetres")];

/// Meshes of a placed model as objects in the space of the car
fn part(view: &View, instance: usize) -> Vec<Geometry> {
    let ids = view.listed().filter(|id| id.0 == instance);
    let object = |id| {
        let mesh = view.mesh(id);
        let mut g = Geometry {
            name: mesh.name.clone(),
            material: mesh.material_name.clone(),
            positions: mesh.positions.clone(),
            normals: mesh.normals.clone(),
            uvs: mesh.uvs.iter().map(|uv| uv.iter().map(|p| Vec2::new(p.x, 1.0 - p.y)).collect()).collect(),
            indices: mesh.indices.clone(),
            ..Geometry::default()
        };
        g.transform(view.placed(id));
        g
    };
    ids.map(object).collect()
}

fn marks(dots: &Dots) -> Vec<LineVertex> {
    let mut lines = Vec::with_capacity(dots.list.len() * 6);
    for dot in &dots.list {
        let color = dots.materials[dot.material].1.extend(1.0).to_array();
        let x = forzacreator_formats::geometry::any_perpendicular(dot.normal);
        let y = dot.normal.cross(x);
        let at = dot.at + dot.normal * 0.002;
        for i in 0..3 {
            let out = Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_3);
            let out = (x * out.x + y * out.y) * dot.size / 2.0;
            lines.extend([at - out, at + out].map(|p| LineVertex { position: p.to_array(), color }));
        }
    }
    lines
}

fn centimetres(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    let text = if *range.end() < 0.05 { format!("{:.1} mm", *value * 1000.0) } else { format!("{:.1} cm", *value * 100.0) };
    slider(ui, label, value, range, text)
}

/// Buttons next to each other of which one is on
fn choice<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, list: &[(T, &str)]) {
    ui.horizontal(|ui| {
        let each = vec2((ui.available_width() - 6.0 * (list.len() - 1) as f32) / list.len() as f32, 26.0);
        ui.spacing_mut().item_spacing.x = 6.0;
        for (kind, name) in list {
            if sized_button(ui, "", name, if value == kind { Kind::Accent } else { Kind::Standard }, each).clicked() {
                *value = *kind;
            }
        }
    });
}

impl NeonPage {
    fn surface_stage(&mut self) -> &mut Stage {
        let alone = matches!(self.stars.surface, Some(Surface::File(..))) && (self.stars.only || self.stage.view.is_none());
        if alone { &mut self.stars.stage } else { &mut self.stage }
    }

    /// Spreads the dots again when something changed.
    pub(super) fn update_stars(&mut self) {
        if !std::mem::take(&mut self.stars.dirty) {
            return;
        }
        let objects = match &self.stars.surface {
            Some(Surface::File(_, _, objects)) => stardots::triangles(objects),
            Some(Surface::Part(i)) => self.stage.view.as_ref().map(|v| stardots::triangles(&part(v, *i))).unwrap_or_default(),
            None => Vec::new(),
        };
        self.stars.dots = stardots::place(&objects, &self.stars.settings, self.stars.picture.as_ref().map(|p| &p.1));
        let lines = marks(&self.stars.dots);
        let only = match self.stars.surface {
            Some(Surface::Part(i)) if self.stars.only => Some(i),
            _ => None,
        };
        for stage in [&mut self.stage, &mut self.stars.stage] {
            if let Some(view) = &mut stage.view {
                (view.marks, view.only) = (lines.clone(), only);
                stage.redraw();
            }
        }
    }

    /// Hides or shows what belongs to the other tabs.
    pub(super) fn enter(&mut self, mode: Mode) {
        self.mode = mode;
        (self.stars.picking, self.lamps.pick) = Default::default();
        if let Some(view) = &mut self.stage.view {
            view.quiet = mode == Mode::Stars;
            view.marks.clear();
            view.only = None;
        }
        self.stars.dirty = mode == Mode::Stars;
        self.stage.redraw();
    }

    /// Another car: a part of the old one is gone.
    pub(super) fn forget_part(&mut self) {
        if matches!(self.stars.surface, Some(Surface::Part(_))) {
            self.stars.surface = None;
        }
        self.enter(self.mode);
    }

    pub(super) fn import_surface(&mut self, path: &std::path::Path) -> Result<(), String> {
        let mut objects = import::load(path).map_err(|e| e.0)?;
        let unit = stardots::guess_unit(&objects);
        objects.iter_mut().flat_map(|g| &mut g.positions).for_each(|p| *p *= unit);
        self.stars.stage.set(objects.clone(), Vec::new(), true);
        self.stars.surface = Some(Surface::File(kit::file_name(path), unit, objects));
        (self.stars.only, self.stars.dirty) = (true, true);
        Ok(())
    }

    pub(super) fn stars_left(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let before = self.stars.settings.clone();
        ScrollArea::vertical().id_salt("stars-left").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            title(ui, "1  SURFACE");
            let full = vec2(ui.available_width(), 27.0);
            if sized_button(ui, icon::FOLDER_OPEN, "Import OBJ...", Kind::Standard, full).on_hover_text("A roof or any other surface, exported from a 3D program").clicked()
                && let Some(path) = kit::pick("Models", &["obj", "fbx", "glb"])
                && let Err(e) = self.import_surface(&path)
            {
                shared.error(e);
            }
            let mut chosen = None;
            if let Some(view) = &self.stage.view {
                let scene = &view.loaded.scene;
                let name = |i: usize| forzacreator_formats::scene::file_name(&scene.models[scene.instances[i].model].path);
                let shown = match &self.stars.surface {
                    Some(Surface::File(name, ..)) => name.as_str(),
                    Some(Surface::Part(i)) => name(*i),
                    None => "Part of the car",
                };
                egui::ComboBox::from_id_salt("stars-part").width(ui.available_width()).selected_text(shown).show_ui(ui, |ui| {
                    let mut parts: Vec<usize> = view.listed().map(|id| id.0).collect();
                    parts.dedup();
                    // Roofs and linings are what most people look for.
                    parts.sort_by_key(|i| (!["roof", "headliner", "ceiling"].iter().any(|w| name(*i).to_lowercase().contains(w)), name(*i).to_lowercase()));
                    for i in parts {
                        let on = matches!(self.stars.surface, Some(Surface::Part(p)) if p == i);
                        if ui.selectable_label(on, name(i)).clicked() {
                            chosen = Some(i);
                        }
                    }
                });
                let kind = if self.stars.picking { Kind::Accent } else { Kind::Standard };
                if sized_button(ui, icon::CROSSHAIR, "Pick on the car", kind, full).on_hover_text("Click a part in the view. Esc cancels.").clicked() {
                    self.stars.picking = !self.stars.picking;
                }
            }
            if let Some(i) = chosen {
                self.stars.surface = Some(Surface::Part(i));
                self.stars.dirty = true;
            }
            if let Some(Surface::File(_, unit, objects)) = &mut self.stars.surface {
                let old = *unit;
                kit::row(ui, 70.0, "OBJ units", |ui| {
                    let name = UNITS.iter().find(|u| u.0 == *unit).map_or("", |u| u.1);
                    egui::ComboBox::from_id_salt("stars-unit").width(ui.available_width()).selected_text(name).show_ui(ui, |ui| {
                        UNITS.iter().for_each(|(u, name)| drop(ui.selectable_value(unit, *u, *name)));
                    });
                });
                if old != *unit {
                    let scale = *unit / old;
                    objects.iter_mut().flat_map(|g| &mut g.positions).for_each(|p| *p *= scale);
                    self.stars.stage.set(objects.clone(), Vec::new(), true);
                    self.stars.dirty = true;
                }
            }
            if ui.checkbox(&mut self.stars.only, "Show only this surface").changed() {
                self.stars.dirty = true;
            }
            theme::line(ui);
            let s = &mut self.stars.settings;
            title(ui, "2  DOTS ON THE SIDE FACING");
            choice(ui, &mut s.side, &SIDES);
            let hint = match s.side {
                Side::Down => "For a roof lining, seen from inside.",
                Side::Up => "For a floor or the top of a panel.",
                Side::Any => "The whole part.",
            };
            caption(ui, hint, 11.0);
            ui.checkbox(&mut s.flip, "Other side (flip)");
            centimetres(ui, "Keep away from the edges", &mut s.edge, 0.0..=0.2);
            theme::line(ui);
            title(ui, "3  PATTERN");
            choice(ui, &mut s.pattern, &PATTERNS);
            if s.pattern != Pattern::Logo {
                let mut stars = s.stars as f32;
                let text = format!("{stars:.0}");
                if slider(ui, "Number of stars", &mut stars, 10.0..=5000.0, text) {
                    s.stars = stars as usize;
                }
                centimetres(ui, "Star size", &mut s.star_size, 0.001..=0.02);
                let text = format!("{:.0}%", s.mix * 100.0);
                slider(ui, "Small and big mixed", &mut s.mix, 0.0..=1.0, text);
                ui.label(RichText::new("Colors, one material each").size(12.0));
                ui.horizontal_wrapped(|ui| {
                    for color in &mut s.star_colors {
                        small_color(ui, color);
                    }
                    if s.star_colors.len() < 6 && theme::button(ui, icon::PLUS, "", Kind::Ghost).on_hover_text("Add a color").clicked() {
                        let [r, g, b] = PALETTE[self.stars.color % PALETTE.len()];
                        self.stars.color += 3;
                        s.star_colors.push(Vec3::new(r.into(), g.into(), b.into()) / 255.0);
                    }
                    if s.star_colors.len() > 1 && theme::button(ui, icon::MINUS, "", Kind::Ghost).on_hover_text("Remove the last color").clicked() {
                        s.star_colors.pop();
                    }
                });
            }
            if s.pattern != Pattern::Stars {
                theme::line(ui);
                let name = self.stars.picture.as_ref().map_or("Load image...", |p| p.0.as_str());
                if sized_button(ui, icon::IMAGE, name, Kind::Standard, full).on_hover_text("PNG, JPG, WEBP or BMP. A transparent background works best.").clicked()
                    && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
                {
                    match image::open(&path) {
                        Ok(picture) => {
                            let small = if picture.width().max(picture.height()) > 640 { picture.resize(640, 640, image::imageops::FilterType::Triangle) } else { picture };
                            let small = small.into_rgba8();
                            let picture = Picture { width: small.width() as usize, height: small.height() as usize, rgba: small.into_raw() };
                            self.stars.picture = Some((kit::file_name(&path), picture));
                            self.stars.dirty = true;
                        }
                        Err(e) => shared.error(format!("{}: {e}", path.display())),
                    }
                }
                ui.checkbox(&mut s.invert, "Invert");
                choice(ui, &mut s.style, &STYLES);
                centimetres(ui, "Dot size", &mut s.dot, 0.001..=0.02);
                centimetres(ui, "Space between dots", &mut s.space, 0.0..=0.03);
                if s.style != Style::Fill {
                    centimetres(ui, "Outline width", &mut s.outline, 0.001..=0.04);
                }
                centimetres(ui, "Logo width", &mut s.width, 0.05..=2.5);
                centimetres(ui, "Left / right", &mut s.shift.x, -1.5..=1.5);
                centimetres(ui, "Back / forward", &mut s.shift.y, -1.5..=1.5);
                let text = format!("{:.0}°", s.turn);
                slider(ui, "Rotate", &mut s.turn, -180.0..=180.0, text);
                ui.checkbox(&mut s.mirror, "Mirror");
                ui.checkbox(&mut s.picture_colors, "Use the image's colors").on_hover_text("Up to 6 colors, one material each");
                if !s.picture_colors {
                    kit::row(ui, 70.0, "Color", |ui| small_color(ui, &mut s.logo_color));
                }
            }
            if s.pattern != Pattern::Logo && sized_button(ui, icon::SHUFFLE, "Shuffle", Kind::Standard, full).on_hover_text("Scatter the stars differently").clicked() {
                s.seed += 1;
            }
        });
        self.stars.dirty |= self.stars.settings != before;
    }

    pub(super) fn stars_right(&mut self, ui: &mut Ui, shared: &mut Shared) {
        title(ui, "STAR DOTS");
        let count = self.stars.dots.list.len();
        ui.label(strong(format!("{count} dots"), 18.0));
        for (i, (name, color)) in self.stars.dots.materials.iter().enumerate() {
            let used = self.stars.dots.list.iter().filter(|d| d.material == i).count();
            ui.horizontal(|ui| {
                chip(ui, *color, vec2(14.0, 14.0));
                ui.label(RichText::new(format!("{name}  ({used})")).size(12.0));
            });
        }
        if count >= stardots::MOST {
            caption(ui, format!("A model holds at most {} dots.", stardots::MOST), 11.0);
        }
        if count == 0 {
            let text = match (&self.stars.surface, self.stars.settings.pattern, &self.stars.picture) {
                (None, ..) => "Choose a surface on the left first.",
                (_, Pattern::Logo, None) => "Load an image for the logo.",
                _ => "No dot fits. Try another side, flip, or a smaller distance from the edges.",
            };
            caption(ui, text, 11.0);
        }
        theme::line(ui);
        title(ui, "EXPORT");
        let full = vec2(ui.available_width(), 30.0);
        let mut export = None;
        ui.add_enabled_ui(count > 0, |ui| {
            if sized_button(ui, icon::EXPORT, "Dots only (OBJ)", Kind::Accent, full).clicked() {
                export = Some(false);
            }
            if sized_button(ui, icon::EXPORT, "Surface + dots (OBJ)", Kind::Standard, full).clicked() {
                export = Some(true);
            }
        });
        caption(ui, "The car file is not changed. An MTL file with the same name is saved next to the OBJ.", 11.0);
        theme::line(ui);
        title(ui, "THEN");
        let text = "Import the OBJ on the Creator page and attach it to the same part as the surface. Give every StarDots material an emissive material, \
                    for example one that turns on with the headlights.";
        caption(ui, text, 11.0);
        if let Some(with_surface) = export
            && let Some(path) = kit::pick_save("star_dots.obj", "Model", "obj")
        {
            match self.stars_export(&path, with_surface) {
                Ok(()) => {
                    shared.saved(&path);
                    shared.status = format!("Saved {count} dots to {}.", path.display());
                }
                Err(e) => shared.error(e),
            }
        }
    }

    pub(super) fn stars_export(&self, path: &std::path::Path, with_surface: bool) -> Result<(), String> {
        let (unit, surface) = match (&self.stars.surface, &self.stage.view) {
            (Some(Surface::File(_, unit, objects)), _) => (*unit, objects.clone()),
            (Some(Surface::Part(i)), Some(view)) => (1.0, part(view, *i)),
            _ => return Err("Choose a surface first".into()),
        };
        let mut objects = if with_surface { surface } else { Vec::new() };
        objects.extend(stardots::geometry(&self.stars.dots));
        objects.iter_mut().flat_map(|g| &mut g.positions).for_each(|p| *p /= unit);
        let color = |name: &str| self.stars.dots.materials.iter().find(|m| m.0 == name).map_or([0.6; 3], |m| m.1.to_array());
        obj::write_objects(path, &objects, color).map_err(|e| e.0)
    }

    pub(super) fn stars_canvas(&mut self, ui: &mut Ui, rect: Rect, shared: &mut Shared) {
        let stage = self.surface_stage();
        stage.hold = false;
        let response = stage.show(ui, rect, shared.gpu.as_ref());
        if self.stars.picking {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.stars.picking = false;
            }
            if let Some(p) = response.filter(|r| r.clicked()).and_then(|r| r.interact_pointer_pos())
                && let Some(id) = self.stage.view.as_ref().and_then(|v| v.pick(plane(rect, p), rect.width() / rect.height()))
            {
                self.stars.surface = Some(Surface::Part(id.0));
                (self.stars.picking, self.stars.dirty) = (false, true);
            }
        }
        // The bar works on the view that is shown.
        let alone = !std::ptr::eq(self.surface_stage(), &self.stage);
        if alone {
            std::mem::swap(&mut self.stage, &mut self.stars.stage);
        }
        self.bar(ui, rect);
        if alone {
            std::mem::swap(&mut self.stage, &mut self.stars.stage);
        }
    }

    pub(super) fn stars_ready(&self) -> bool {
        self.stage.view.is_some() || matches!(self.stars.surface, Some(Surface::File(..)))
    }

    #[cfg(test)]
    pub(super) fn stars_demo(&mut self, instance: Option<usize>, logo: Option<Picture>) -> usize {
        self.enter(Mode::Stars);
        if let Some(i) = instance {
            self.stars.surface = Some(Surface::Part(i));
        }
        self.stars.settings.side = if logo.is_some() { Side::Down } else { Side::Up };
        if let Some(logo) = logo {
            self.stars.settings.pattern = Pattern::Both;
            self.stars.settings.picture_colors = true;
            self.stars.settings.stars = 900;
            self.stars.stage.look_from(Vec3::new(0.25, -0.9, -0.35));
            self.stars.picture = Some(("logo.png".into(), logo));
        }
        self.update_stars();
        self.stars.dots.list.len()
    }
}
