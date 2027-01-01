//! Map Maker: places objects from above and writes the map for several games.

use super::output;
use crate::{
    app::Shared,
    car_stage,
    kit::{self, History, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as icon;
use std::path::PathBuf;
use torqsmith_formats::{games::Info, glam::Vec3, maps::{self, GAMES, Thing}, recipes::Target};

pub struct MapPage {
    target: Target,
    model: String,
    things: Vec<Thing>,
    chosen: Option<usize>,
    /// Height for new objects
    height: f32,
    snap: f32,
    middle: Vec2,
    /// Points for a meter
    zoom: f32,
    count: usize,
    step: Vec3,
    bend: f32,
    radius: f32,
    info: Info,
    history: History<Vec<Thing>>,
    placing: bool,
    /// Show everything with the next picture
    fit: bool,
}

impl Default for MapPage {
    fn default() -> Self {
        Self { target: Target::FiveM, model: GAMES[0].2.into(), things: Vec::new(), chosen: None, height: 30.0, snap: 1.0, middle: Vec2::ZERO, zoom: 8.0, count: 8, step: Vec3::new(4.0, 0.0, 0.0), bend: 0.0, radius: 15.0, info: Info { title: "My Map".into(), id: "my_map".into(), ..Info::default() }, history: History::new(&Vec::new()), placing: true, fit: false }
    }
}

impl MapPage {
    fn changed(&mut self, key: &str) {
        self.history.changed(&self.things, key);
    }

    fn whole(&mut self, size: Vec2) {
        let Some((a, b)) = maps::bounds(&self.things) else { return };
        self.middle = vec2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let wide = (b - a).truncate() + 8.0;
        self.zoom = (size.x / wide.x).min(size.y / wide.y).clamp(0.02, 80.0);
    }

    fn read(&mut self, shared: &mut Shared, path: PathBuf) {
        let name = kit::file_name(&path);
        match std::fs::read(&path).map_err(|e| format!("{name}: {e}")).and_then(|d| maps::read(&name, &d).map_err(|e| e.to_string())) {
            Ok(list) => {
                shared.status = format!("{name}: {} objects", list.len());
                self.target = if name.ends_with(".map") { Target::Mta } else if name.ends_with(".ipl") { Target::San } else if name.ends_with(".json") { Target::DayZ } else { Target::FiveM };
                self.model = list[0].model.clone();
                self.height = list[0].at.z;
                (self.things, self.chosen) = (list, None);
                self.changed("");
                self.fit = true;
            }
            Err(e) => shared.error(e),
        }
    }

    fn left(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ScrollArea::vertical().id_salt("map left").auto_shrink(false).show(ui, |ui| {
            let wide = ui.available_width() - 12.0;
            kit::heading(ui, "Game");
            let mut game = GAMES.iter().position(|g| g.0 == self.target).unwrap_or(0).to_string();
            let numbers: Vec<String> = (0..GAMES.len()).map(|n| n.to_string()).collect();
            let options: Vec<(&str, &str)> = numbers.iter().zip(GAMES).map(|(n, g)| (n.as_str(), g.1)).collect();
            if theme::combo(ui, "map game", wide, &mut game, &options) {
                let g = GAMES[game.parse::<usize>().unwrap_or(0)];
                (self.target, self.model) = (g.0, g.2.into());
            }
            kit::heading(ui, "Next object");
            let number = matches!(self.target, Target::Mta | Target::San);
            kit::label(ui, if number { "Number of the model" } else { "Name of the model" });
            kit::text_field(ui, &mut self.model, wide, GAMES.iter().find(|g| g.0 == self.target).map_or("", |g| g.2));
            kit::row(ui, 90.0, "Height", |ui| kit::number32(ui, &mut self.height, 90.0));
            kit::row(ui, 90.0, "Grid", |ui| kit::number32(ui, &mut self.snap, 90.0));
            self.snap = self.snap.clamp(0.0, 100.0);
            kit::heading(ui, "Common objects");
            for (name, model) in maps::usual(self.target) {
                if kit::list_row(ui, self.model == *model, name, model).clicked() {
                    self.model = (*model).into();
                    self.placing = true;
                }
            }
            kit::heading(ui, "A map you have");
            if theme::button(ui, icon::FOLDER_OPEN, "Open a map", Kind::Standard).on_hover_text(".map of MTA, .ipl of San Andreas, .ymap.xml of GTA 5, .json of DayZ").clicked()
                && let Some(p) = kit::pick("Maps", &["map", "ipl", "xml", "json"])
            {
                self.read(shared, p);
            }
        });
    }

    fn canvas(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (on, symbol, text, hint) in [(true, icon::PLUS_CIRCLE, "Place", "Click puts the object down"), (false, icon::CURSOR, "Move", "Click chooses an object, drag moves it")] {
                if theme::button(ui, symbol, text, if self.placing == on { Kind::Accent } else { Kind::Ghost }).on_hover_text(hint).clicked() {
                    self.placing = on;
                }
            }
            if self.history.buttons(ui, &mut self.things) {
                self.chosen = None;
            }
            if kit::command(ui, icon::CORNERS_OUT, "Show all", "All objects in the window", !self.things.is_empty()) {
                self.fit = true;
            }
            if kit::command(ui, icon::TRASH, "Empty", "Takes all objects out. Undo brings them back", !self.things.is_empty()) {
                self.things.clear();
                self.chosen = None;
                self.changed("");
            }
        });
        let rect = ui.available_rect_before_wrap();
        if std::mem::take(&mut self.fit) {
            self.whole(rect.size());
        }
        let response = ui.interact(rect, ui.scope_id().with("map"), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        let c = palette(ui);
        p.rect_filled(rect, 10.0, Color32::from_gray(0x16));
        let (middle, zoom) = (self.middle, self.zoom);
        let to = |x: f32, y: f32| pos2(rect.center().x + (x - middle.x) * zoom, rect.center().y - (y - middle.y) * zoom);
        let from = |q: Pos2| vec2((q.x - rect.center().x) / zoom + middle.x, (rect.center().y - q.y) / zoom + middle.y);

        // lines of 1, 5, 10, 50 … meters, whatever is readable
        let step = [1.0, 5.0, 10.0, 50.0, 100.0, 500.0, 1000.0, 5000.0].into_iter().find(|s| s * zoom > 24.0).unwrap_or(10_000.0);
        let (low, high) = (from(rect.left_bottom()), from(rect.right_top()));
        let line = |n: i64| Stroke::new(1.0, Color32::from_white_alpha(if n == 0 { 60 } else if n % 5 == 0 { 26 } else { 11 }));
        for n in (low.x / step).floor() as i64..=(high.x / step).ceil() as i64 {
            p.vline(to(n as f32 * step, 0.0).x, rect.y_range(), line(n));
        }
        for n in (low.y / step).floor() as i64..=(high.y / step).ceil() as i64 {
            p.hline(rect.x_range(), to(0.0, n as f32 * step).y, line(n));
        }
        let small = FontId::proportional(11.0);
        for (k, t) in self.things.iter().enumerate() {
            let at = to(t.at.x, t.at.y);
            if !rect.expand(40.0).contains(at) {
                continue;
            }
            let half = (zoom * t.scale * 1.2).clamp(5.0, 46.0);
            let turn = egui::emath::Rot2::from_angle(-t.turn.z.to_radians());
            let on = self.chosen == Some(k);
            let fill = if on { c.accent } else { Color32::from_rgb(0x6E, 0x86, 0xA0) };
            let corners: Vec<Pos2> = [vec2(-half, -half * 0.6), vec2(half, -half * 0.6), vec2(half, half * 0.6), vec2(-half, half * 0.6)].map(|v| at + turn * v).to_vec();
            p.add(egui::Shape::convex_polygon(corners, fill.gamma_multiply(0.55), Stroke::new(if on { 2.0 } else { 1.0 }, fill)));
            p.line_segment([at, at + turn * vec2(half, 0.0)], Stroke::new(2.0, Color32::WHITE));
            if zoom > 14.0 || on {
                p.text(at + vec2(0.0, half + 4.0), Align2::CENTER_TOP, t.model.rsplit('/').next().unwrap_or(&t.model), small.clone(), c.secondary);
            }
        }
        if self.things.is_empty() {
            theme::empty_state(ui, rect, icon::MAP_TRIFOLD, "Build a map from above", "Choose an object on the left and click where it should stand.", "Scroll to zoom, drag with the right button to move the view");
        }
        p.rect_stroke(rect, 10.0, Stroke::new(1.0, c.card_stroke), StrokeKind::Inside);
        let snap = |v: f32, s: f32| if s > 0.0 { (v / s).round() * s } else { v };
        if let Some(q) = response.hover_pos() {
            let w = from(q);
            p.text(rect.left_bottom() + vec2(12.0, -10.0), Align2::LEFT_BOTTOM, format!("x {:.1}   y {:.1}   north is up   {} objects", w.x, w.y, self.things.len()), small, c.secondary);
            let wheel = ui.input(|i| i.smooth_scroll_delta().y + (i.zoom_delta() - 1.0) * 300.0);
            if wheel != 0.0 {
                self.zoom = (self.zoom * (wheel * 0.004).exp()).clamp(0.02, 80.0);
                // the place under the pointer stays there
                self.middle = w - vec2(q.x - rect.center().x, rect.center().y - q.y) / self.zoom;
            }
        }
        if response.dragged_by(egui::PointerButton::Secondary) || response.dragged_by(egui::PointerButton::Middle) {
            let d = response.drag_delta();
            self.middle -= vec2(d.x, -d.y) / self.zoom;
        }
        let near = |things: &[Thing], q: Pos2| things.iter().enumerate().map(|(k, t)| (k, to(t.at.x, t.at.y).distance(q))).filter(|n| n.1 < 24.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|n| n.0);
        if let Some(q) = response.interact_pointer_pos() {
            let w = from(q);
            if response.clicked() {
                if self.placing && !self.model.trim().is_empty() {
                    self.things.push(Thing::new(self.model.trim(), Vec3::new(snap(w.x, self.snap), snap(w.y, self.snap), self.height)));
                    self.chosen = Some(self.things.len() - 1);
                    self.changed("");
                } else {
                    self.chosen = near(&self.things, q);
                }
            }
            if !self.placing && response.drag_started_by(egui::PointerButton::Primary) {
                self.chosen = near(&self.things, q);
            }
            if !self.placing && response.dragged_by(egui::PointerButton::Primary)
                && let Some(t) = self.chosen.and_then(|k| self.things.get_mut(k))
            {
                (t.at.x, t.at.y) = (snap(w.x, self.snap), snap(w.y, self.snap));
                self.changed("drag");
            }
            if response.drag_stopped() {
                self.changed("dropped");
            }
        }
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
            self.remove();
        }
    }

    fn remove(&mut self) {
        if let Some(k) = self.chosen.take().filter(|k| *k < self.things.len()) {
            self.things.remove(k);
            self.changed("");
        }
    }

    fn right(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ScrollArea::vertical().id_salt("map right").auto_shrink(false).show(ui, |ui| {
            let wide = ui.available_width() - 8.0;
            kit::heading(ui, "Chosen object");
            if let Some(k) = self.chosen.filter(|k| *k < self.things.len()) {
                let t = &mut self.things[k];
                let mut on = false;
                let number = matches!(self.target, Target::Mta | Target::San);
                if kit::text_field(ui, &mut t.model, wide, "Model") {
                    if number || t.id == 0 { t.id = t.model.trim().parse().unwrap_or(t.id); }
                    on = true;
                }
                for (name, v) in [("x", &mut t.at.x), ("y", &mut t.at.y), ("Height", &mut t.at.z), ("Turned", &mut t.turn.z), ("Tilt ahead", &mut t.turn.x), ("Tilt aside", &mut t.turn.y), ("Size", &mut t.scale)] {
                    on |= kit::row(ui, 90.0, name, |ui| kit::number32(ui, v, 110.0));
                }
                t.scale = t.scale.clamp(0.01, 100.0);
                if on { self.changed("values"); }
                ui.horizontal(|ui| {
                    if theme::button(ui, icon::COPY, "Copy", Kind::Standard).clicked() {
                        let mut new = self.things[k].clone();
                        new.at.x += self.snap.max(2.0);
                        self.things.push(new);
                        self.chosen = Some(self.things.len() - 1);
                        self.changed("");
                    }
                    if theme::button(ui, icon::TRASH, "Take out", Kind::Standard).clicked() {
                        self.remove();
                    }
                });
                kit::heading(ui, "Many at once");
                kit::row(ui, 90.0, "How many", |ui| kit::integer(ui, &mut self.count, 110.0));
                self.count = self.count.clamp(1, 1000);
                for (name, v) in [("Step x", &mut self.step.x), ("Step y", &mut self.step.y), ("Step up", &mut self.step.z), ("Bend", &mut self.bend), ("Radius", &mut self.radius)] {
                    kit::row(ui, 90.0, name, |ui| kit::number32(ui, v, 110.0));
                }
                ui.horizontal(|ui| {
                    let first = self.things.get(k).cloned();
                    if theme::button(ui, icon::DOTS_THREE, "Row", Kind::Standard).on_hover_text("Copies behind each other. With Bend they make a curve").clicked()
                        && let Some(t) = &first
                    {
                        self.things.extend(maps::row(t, self.count, self.step, self.bend));
                        self.changed("");
                    }
                    if theme::button(ui, icon::CIRCLE_DASHED, "Ring", Kind::Standard).on_hover_text("A circle around this object").clicked()
                        && let Some(t) = &first
                    {
                        self.things.extend(maps::ring(t, self.count, self.radius));
                        self.changed("");
                    }
                });
            } else {
                kit::label(ui, "Press Move and click an object.");
            }
            kit::heading(ui, "Your mod");
            output::info_fields(ui, &mut self.info);
            ui.add_space(8.0);
            let game = GAMES.iter().find(|g| g.0 == self.target).map_or("", |g| g.1);
            let size = vec2(wide, 34.0);
            let (file, folder) = (theme::sized_button(ui, icon::PACKAGE, "Save as a file", Kind::Accent, size).clicked(), theme::sized_button(ui, icon::FOLDER_OPEN, "Save as a folder", Kind::Standard, size).clicked());
            if file || folder {
                match maps::write(self.target, &self.things, &self.info) {
                    Ok(made) if file => output::to_file(shared, &made, &self.info, "Map", self.target, game),
                    Ok(made) => output::to_folder(shared, &made, &self.info, "Map", game),
                    Err(e) => shared.error(e.to_string()),
                }
            }
            ui.add_space(6.0);
            ui.label(strong(game, 13.0));
            ui.label(RichText::new(match self.target {
                Target::FiveM => "A resource for your server, and the same map as .ymap.xml for map editors. Your place in the game is shown by the command coords of most servers.",
                Target::Mta => "A resource with a .map, as the editor of MTA makes it. It opens there too.",
                Target::San => "An .ipl for the mod loader of the game.",
                Target::Gmod => "Places are units of the game: 1 meter is about 39. getpos in the console shows where you are.",
                Target::Arma => "A script for your mission. The height counts from the sea.",
                Target::DayZ => "A file for the object spawner of the server.",
                _ => "One block for each object, built where you stand when you call it. Places count from you.",
            }).size(12.0).color(palette(ui).secondary));
        });
    }
}

impl ToolPage for MapPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        car_stage::columns(ui, "map", |ui, column| match column {
            0 => self.left(ui, shared),
            1 => self.canvas(ui),
            _ => self.right(ui, shared),
        });
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.read(shared, path);
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        let cone = Thing::new("prop_roadcone02a", Vec3::new(0.0, 0.0, 30.0));
        self.things = maps::ring(&cone, 20, 22.0);
        self.things.push(Thing::new("prop_mp_ramp_01", Vec3::new(0.0, 0.0, 30.0)));
        self.things.extend(maps::row(&Thing::new("prop_container_01a", Vec3::new(-34.0, -18.0, 30.0)), 5, Vec3::new(0.0, 7.0, 0.0), 0.0));
        self.chosen = Some(20);
        self.changed("");
        self.fit = true;
    }
}
