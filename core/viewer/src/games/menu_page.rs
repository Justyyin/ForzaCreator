//! Menu Creator: a start menu, a menu while playing and a loading screen, drawn here and written for the game.

use crate::{
    app::Shared,
    journal,
    kit::{self, ToolPage},
    studio::ac::picture,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use std::path::PathBuf;
use torqsmith_formats::{menu::{self, ACTS, Design, Entry, For, Place, TARGETS}, texture::Image};

pub struct MenuPage {
    design: Design,
    target: For,
    name: String,
    picture: Option<(PathBuf, Image)>,
    shown: Option<egui::TextureHandle>,
    chosen: usize,
}

impl Default for MenuPage {
    fn default() -> Self {
        Self { design: Design::default(), target: For::FiveM, name: "My menu".into(), picture: None, shown: None, chosen: 0 }
    }
}

const ICONS: [&str; 24] = ["▶", "⚙", "☀", "☂", "❄", "◎", "✕", "★", "♥", "☰", "✓", "⌂", "⚑", "♪", "✎", "⟳", "⏱", "☁", "⚡", "◆", "●", "➜", "?", ""];

fn color(c: [u8; 3], a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8)
}

impl MenuPage {
    fn choose(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let image = std::fs::read(&path).ok().and_then(|d| picture(&kit::file_name(&path), &d));
        match image {
            Some(i) if i.width.max(i.height) <= 8192 => {
                let shown = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
                self.shown = Some(ctx.load_texture("menu", shown, Default::default()));
                self.picture = Some((path, i));
            }
            _ => shared.error(format!("{} is no picture this app can read, or it is larger than 8192 points.", kit::file_name(&path))),
        }
    }

    /// The menu as it will look, on a screen of 16 to 9
    fn preview(&mut self, ui: &mut Ui) {
        let room = ui.available_rect_before_wrap();
        let size = vec2(room.width(), room.width() * 9.0 / 16.0);
        let size = if size.y > room.height() { vec2(room.height() * 16.0 / 9.0, room.height()) } else { size };
        let screen = Rect::from_center_size(pos2(room.center().x, room.top() + size.y / 2.0), size);
        ui.allocate_rect(room, Sense::hover());
        let paint = ui.painter().with_clip_rect(screen.intersect(ui.clip_rect()));
        match &self.shown {
            Some(t) => {
                // Fills the screen, what is too much is cut off.
                let egui::Vec2 { x: w, y: h } = t.resolution_vec2();
                let (sx, sy) = if w / h > 16.0 / 9.0 { (h * 16.0 / 9.0 / w, 1.0) } else { (1.0, w * 9.0 / 16.0 / h) };
                let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(sx, sy));
                paint.image(t.id(), screen, uv, Color32::WHITE);
            }
            None => {
                // A road at night stands in for the game.
                let mut sky = egui::Mesh::default();
                for (y, c) in [(0.0, Color32::from_rgb(38, 46, 62)), (0.55, Color32::from_rgb(120, 112, 116)), (0.56, Color32::from_rgb(52, 54, 58)), (1.0, Color32::from_rgb(28, 29, 32))] {
                    let y = screen.top() + screen.height() * y;
                    sky.colored_vertex(pos2(screen.left(), y), c);
                    sky.colored_vertex(pos2(screen.right(), y), c);
                }
                for i in [0, 2, 4] {
                    sky.add_triangle(i, i + 1, i + 2);
                    sky.add_triangle(i + 1, i + 2, i + 3);
                }
                paint.add(sky);
                let at = |x: f32, y: f32| pos2(screen.left() + screen.width() * x, screen.top() + screen.height() * y);
                paint.add(egui::Shape::convex_polygon(vec![at(0.49, 0.555), at(0.53, 0.555), at(0.85, 1.0), at(0.22, 1.0)], Color32::from_rgb(66, 67, 72), Stroke::NONE));
                for i in 0..5 {
                    let (a, b) = (0.58 + 0.085 * i as f32, 0.61 + 0.09 * i as f32);
                    paint.line_segment([at(0.511 + 0.05 * (a - 0.555), a), at(0.511 + 0.05 * (b - 0.555), b)], Stroke::new(1.0 + i as f32, Color32::from_white_alpha(120)));
                }
            }
        }
        let d = &self.design;
        paint.rect_filled(screen, 0.0, Color32::from_black_alpha((d.dim * 255.0) as u8));
        let s = screen.height() / 1080.0;
        let bottom = d.place == Place::Bottom;
        let entries: Vec<usize> = (0..d.entries.len()).filter(|i| self.target == For::Minecraft || menu::can(self.target, d.entries[*i].act)).collect();
        let width = screen.width() * d.width;
        let head = (d.size * 3.4 + 24.0) * s;
        let height = head + if bottom { d.row * s } else { (d.row + 6.0) * s * entries.len() as f32 } + 20.0 * s;
        let corner = match d.place {
            Place::Left => pos2(screen.left() + screen.width() * 0.04, screen.center().y - height / 2.0),
            Place::Center => screen.center() - vec2(width, height) / 2.0,
            Place::Right => pos2(screen.right() - screen.width() * 0.04 - width, screen.center().y - height / 2.0),
            Place::Bottom => pos2(screen.center().x - width / 2.0, screen.bottom() - screen.height() * 0.05 - height),
        };
        let menu = Rect::from_min_size(corner, vec2(width, height));
        let round = d.round * s;
        paint.rect_filled(menu, round, color(d.surface, d.solid));
        let pad = 20.0 * s;
        let inside = paint.with_clip_rect(menu.intersect(screen));
        inside.text(menu.min + vec2(pad, pad * 0.8), Align2::LEFT_TOP, &d.title, FontId::new(d.size * 1.7 * s, theme::bold()), color(d.letters, 1.0));
        inside.text(menu.min + vec2(pad, pad * 0.8 + d.size * 2.1 * s), Align2::LEFT_TOP, &d.subtitle, FontId::proportional(d.size * 0.75 * s), color(d.letters, 0.7));
        let mut click = None;
        for (n, i) in entries.iter().enumerate() {
            let e = &d.entries[*i];
            let rect = if bottom {
                let w = (width - pad) / entries.len() as f32;
                Rect::from_min_size(pos2(menu.left() + pad / 2.0 + w * n as f32, menu.top() + head), vec2(w - 4.0 * s, d.row * s))
            } else {
                Rect::from_min_size(pos2(menu.left() + pad / 2.0, menu.top() + head + (d.row + 6.0) * s * n as f32), vec2(width - pad, d.row * s))
            };
            let on = *i == self.chosen;
            if on {
                inside.rect_filled(rect, round * 0.6, color(d.accent, 0.95));
            }
            let tint = color(if on { d.on_accent() } else { d.letters }, 1.0);
            let text = if d.capitals { e.text.to_uppercase() } else { e.text.clone() };
            let font = FontId::proportional(d.size * s);
            let x = if e.icon.is_empty() { 14.0 } else { 44.0 };
            inside.text(rect.left_center() + vec2(14.0 * s, 0.0), Align2::LEFT_CENTER, &e.icon, font.clone(), tint);
            inside.text(rect.left_center() + vec2(x * s, 0.0), Align2::LEFT_CENTER, text, font, tint);
            if ui.interact(rect, ui.scope_id().with(("entry", i)), Sense::click()).clicked() {
                click = Some(*i);
            }
        }
        ui.painter().rect_stroke(screen, 6.0, Stroke::new(1.0, palette(ui).card_stroke), StrokeKind::Outside);
        self.chosen = click.unwrap_or(self.chosen);
    }

    fn look(&mut self, ui: &mut Ui, shared: &mut Shared) {
        kit::heading(ui, "Start with");
        ui.horizontal_wrapped(|ui| {
            for (name, look) in menu::looks() {
                if ui.button(name).clicked() {
                    // Texts and entries stay, only the look changes.
                    let d = self.design.clone();
                    self.design = Design { title: d.title, subtitle: d.subtitle, website: d.website, entries: d.entries, key: d.key, ..look };
                }
            }
        });
        kit::heading(ui, "Texts");
        let wide = ui.available_width() - 90.0;
        let d = &mut self.design;
        for (name, value) in [("Title", &mut d.title), ("Line below", &mut d.subtitle), ("Website", &mut d.website), ("Key", &mut d.key)] {
            kit::row(ui, 80.0, name, |ui| kit::text_field(ui, value, wide, name));
        }
        ui.spacing_mut().slider_width = (ui.available_width() - 190.0).clamp(40.0, 220.0);
        kit::heading(ui, "Colors");
        for (name, value) in [("Surface", &mut d.surface), ("Main color", &mut d.accent), ("Letters", &mut d.letters)] {
            kit::row(ui, 120.0, name, |ui| ui.color_edit_button_srgb(value));
        }
        for (name, value, range) in [("Solid", &mut d.solid, 0.0..=1.0), ("Game gets darker", &mut d.dim, 0.0..=1.0), ("Round corners", &mut d.round, 0.0..=40.0), ("Width", &mut d.width, 0.1..=1.0), ("Height of an entry", &mut d.row, 24.0..=110.0), ("Size of letters", &mut d.size, 10.0..=44.0), ("Seconds to come in", &mut d.speed, 0.0..=1.5)] {
            kit::row(ui, 120.0, name, |ui| ui.add(egui::Slider::new(value, range).max_decimals(2)));
        }
        ui.checkbox(&mut d.blur, "Blur the game behind it").on_hover_text("Works in FiveM");
        ui.checkbox(&mut d.capitals, "Only capital letters");
        kit::row(ui, 80.0, "Place", |ui| {
            for (p, name) in [(Place::Left, "Left"), (Place::Center, "Center"), (Place::Right, "Right"), (Place::Bottom, "Bottom")] {
                ui.selectable_value(&mut d.place, p, name);
            }
        });
        kit::heading(ui, "Background picture");
        ui.horizontal(|ui| {
            if kit::command(ui, icon::IMAGE, "Choose a picture", "For the start menu or the loading screen", true)
                && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds"])
            {
                self.choose(ui.ctx(), shared, path);
            }
            if self.picture.is_some() && ui.button("Remove").clicked() {
                (self.picture, self.shown) = (None, None);
            }
        });
    }

    fn entries(&mut self, ui: &mut Ui) {
        kit::heading(ui, "Entries");
        let (mut up, mut gone) = (None, None);
        let count = self.design.entries.len();
        for i in 0..count {
            let works = self.target == For::Minecraft || menu::can(self.target, self.design.entries[i].act);
            let e = &mut self.design.entries[i];
            theme::card(ui, 8, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(("icon", i)).width(46.0).selected_text(&e.icon).show_ui(ui, |ui| {
                        for s in ICONS {
                            ui.selectable_value(&mut e.icon, s.to_owned(), if s.is_empty() { "none" } else { s });
                        }
                    });
                    kit::text_field(ui, &mut e.text, (ui.available_width() - 74.0).max(60.0), "Text");
                    if ui.add_enabled(i > 0, egui::Button::new(icon::ARROW_UP)).clicked() {
                        up = Some(i);
                    }
                    if ui.button(icon::TRASH).clicked() {
                        gone = Some(i);
                    }
                });
                let now = ACTS.iter().find(|a| a.0 == e.act).map_or("", |a| a.1);
                egui::ComboBox::from_id_salt(("act", i)).width(ui.available_width() - 10.0).selected_text(now).show_ui(ui, |ui| {
                    for (act, name, about) in ACTS {
                        ui.selectable_value(&mut e.act, act, name).on_hover_text(about);
                    }
                });
                if !works {
                    ui.label(RichText::new("Not possible in this game, it is left out").size(11.0).color(palette(ui).critical));
                }
            });
            ui.add_space(4.0);
        }
        if let Some(i) = up {
            self.design.entries.swap(i, i - 1);
        }
        if let Some(i) = gone {
            self.design.entries.remove(i);
        }
        if count < 24 && theme::button(ui, icon::PLUS, "Add an entry", Kind::Standard).clicked() {
            self.design.entries.push(Entry { text: "New entry".into(), icon: "◆".into(), act: menu::Act::Resume });
        }
    }

    fn save(&self, shared: &mut Shared) {
        let Some(folder) = rfd::FileDialog::new().set_title("Folder for the menu").pick_folder() else { return };
        let clean: String = self.name.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
        let to = folder.join(if clean.is_empty() { "my-menu" } else { &clean });
        let files = match self.design.build(self.target, self.name.trim(), self.picture.as_ref().map(|p| &p.1)) {
            Ok(f) => f,
            Err(e) => return shared.error(e.to_string()),
        };
        for (path, data) in &files {
            let file = to.join(path);
            let made = file.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| e.to_string());
            if let Err(e) = made.and_then(|()| kit::write_file(&file, data)) {
                return shared.error(e);
            }
        }
        journal::made(&to, &files.iter().map(|f| format!("Menu: `{}`", f.0)).collect::<Vec<_>>());
        shared.saved(&to);
        shared.status = format!("{} files are in {}", files.len(), to.display());
    }
}

impl ToolPage for MenuPage {
    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if path.is_dir() {
            return;
        }
        self.choose(ctx, shared, path);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "Menu Creator", "Your own start menu, menu while playing and loading screen. What you see is what the game shows.", |ui| {
                let now = TARGETS.iter().find(|t| t.0 == self.target).map_or("", |t| t.1);
                egui::ComboBox::from_id_salt("menu game").width(200.0).selected_text(now).show_ui(ui, |ui| {
                    for (t, name, about) in TARGETS {
                        ui.selectable_value(&mut self.target, t, name).on_hover_text(about);
                    }
                });
                kit::text_field(ui, &mut self.name, 170.0, "Name");
                if theme::button(ui, icon::PACKAGE, "Save the menu", Kind::Accent).clicked() {
                    self.save(shared);
                }
                ui.label(RichText::new("Forza and other games keep their own menus: change their look in the Game Tuner").size(12.0).color(palette(ui).secondary));
            });
            kit::columns(ui, &[0.25, 0.52, 0.23], |ui, column| match column {
                0 => _ = ScrollArea::vertical().id_salt("menu look").auto_shrink(false).show(ui, |ui| self.look(ui, shared)),
                1 => {
                    ui.label(strong("Preview", 14.0));
                    let about = TARGETS.iter().find(|t| t.0 == self.target).map_or("", |t| t.2);
                    kit::label(ui, about);
                    ui.add_space(4.0);
                    self.preview(ui);
                }
                _ => _ = ScrollArea::vertical().id_salt("menu entries").auto_shrink(false).show(ui, |ui| self.entries(ui)),
            });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        if std::env::var("TORQSMITH_DEMO").is_ok_and(|d| d == "race") {
            self.design = menu::looks()[3].1.clone();
        }
    }
}
