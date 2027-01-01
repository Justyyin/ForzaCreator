//! Plate Designer: a license plate with your own texts, colors and bumps, on a car or on all cars of the game.

use crate::{
    app::Shared,
    compose::{blend, cover, letters_of},
    kit::{self, ToolPage},
    stage::Stage,
    studio::ac::picture,
    theme::{self, FONT, Kind, palette, strong},
};
use eframe::egui::{self, Color32, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use torqsmith_formats::{
    glam::{Vec2, Vec3},
    plates::{self, Becomes, Depth, REGIONS, Region},
    texture::Image,
    zip::Archive,
    zip_write,
};

/// Width of the finished picture
const WIDE: u32 = 1024;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Text {
    text: String,
    /// Middle, in shares of the plate
    at: [f32; 2],
    /// Height of capital letters as a share of the plate
    size: f32,
    /// Narrow letters are below 1
    wide: f32,
    color: [u8; 3],
    raised: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Design {
    /// Millimeters
    size: [f32; 2],
    round: f32,
    base: [u8; 3],
    border: [u8; 3],
    border_wide: f32,
    /// Share of the width at the left and the right, 0 for none
    band: [f32; 2],
    band_color: [u8; 3],
    texts: Vec<Text>,
    strength: f32,
    smooth: f32,
    inward: bool,
    picture: Option<PathBuf>,
    font: Option<PathBuf>,
}

fn text(text: &str, at: [f32; 2], size: f32, wide: f32, color: [u8; 3], raised: bool) -> Text {
    Text { text: text.into(), at, size, wide, color, raised }
}

/// Shapes and colors of common kinds, without coats of arms and seals
fn templates() -> Vec<(&'static str, Design)> {
    const BLACK: [u8; 3] = [18, 18, 20];
    const WHITE: [u8; 3] = [240, 240, 238];
    let plain = Design { size: [520.0, 110.0], round: 8.0, base: WHITE, border: BLACK, border_wide: 3.0, band: [0.0; 2], band_color: [0, 51, 153], texts: vec![text("TORQ 911", [0.5, 0.5], 0.66, 0.85, BLACK, true)], strength: 3.0, smooth: 2.0, inward: false, picture: None, font: None };
    vec![
        ("Europe", Design { band: [0.083, 0.0], texts: vec![text("TS R 911", [0.54, 0.5], 0.68, 0.85, BLACK, true), text("D", [0.042, 0.78], 0.18, 1.0, WHITE, false)], ..plain.clone() }),
        ("Britain", Design { size: [520.0, 111.0], base: [250, 204, 22], border_wide: 0.0, texts: vec![text("TQ23 SMH", [0.5, 0.5], 0.7, 0.8, BLACK, false)], strength: 0.0, ..plain.clone() }),
        ("USA", Design { size: [305.0, 152.0], round: 12.0, border: [30, 64, 140], border_wide: 2.0, texts: vec![text("TORQSMITH", [0.5, 0.14], 0.13, 1.0, [30, 64, 140], false), text("911TRBO", [0.5, 0.53], 0.46, 0.72, [30, 64, 140], true), text("drive more", [0.5, 0.9], 0.08, 1.0, [30, 64, 140], false)], ..plain.clone() }),
        ("Japan", Design { size: [330.0, 165.0], round: 14.0, border: [20, 92, 62], border_wide: 0.0, texts: vec![text("TS 330", [0.5, 0.19], 0.18, 0.9, [20, 92, 62], true), text("9 11", [0.55, 0.64], 0.46, 1.0, [20, 92, 62], true)], ..plain.clone() }),
        ("Black", Design { base: BLACK, border: WHITE, border_wide: 2.0, texts: vec![text("TORQSMITH", [0.5, 0.5], 0.55, 0.85, WHITE, true)], ..plain.clone() }),
        ("Empty", Design { texts: Vec::new(), border_wide: 0.0, ..plain }),
    ]
}

/// The finished pictures, kept until something changes
#[derive(Clone)]
struct Drawn {
    color: Image,
    normal: Image,
}

impl Design {
    /// Color and bumps. `back` is the picture behind everything.
    fn draw(&self, back: Option<&Image>, font: &[u8], wide: u32) -> Drawn {
        let (w, h) = (wide as usize, (wide as f32 * self.size[1] / self.size[0]).round().max(4.0) as usize);
        let scale = w as f32 / self.size[0];
        let mut rgba = [self.base[0], self.base[1], self.base[2], 255].repeat(w * h);
        if let Some(b) = back.filter(|b| b.width > 0 && b.height > 0) {
            // Fills the plate; what is too much is cut off.
            let k = (b.width as f32 / w as f32).min(b.height as f32 / h as f32);
            let (x0, y0) = ((b.width as f32 - w as f32 * k) / 2.0, (b.height as f32 - h as f32 * k) / 2.0);
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = (((x as f32 + 0.5) * k + x0) as usize, ((y as f32 + 0.5) * k + y0) as usize);
                    let i = (sy.min(b.height as usize - 1) * b.width as usize + sx.min(b.width as usize - 1)) * 4;
                    blend(&mut rgba[(y * w + x) * 4..][..4], [b.rgba[i], b.rgba[i + 1], b.rgba[i + 2]], f32::from(b.rgba[i + 3]) / 255.0);
                }
            }
        }
        let mut heights = vec![0.0f32; w * h];
        let round = self.round * scale;
        // How far a point lies inside the edge with its round corners
        let inside = |x: usize, y: usize| {
            let (px, py) = ((x as f32 + 0.5 - w as f32 / 2.0).abs() - w as f32 / 2.0 + round, (y as f32 + 0.5 - h as f32 / 2.0).abs() - h as f32 / 2.0 + round);
            round - (px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0))
        };
        for y in 0..h {
            for x in 0..w {
                let (share, i) = ((x as f32 + 0.5) / w as f32, y * w + x);
                if share < self.band[0] || share > 1.0 - self.band[1] {
                    blend(&mut rgba[i * 4..][..4], self.band_color, 1.0);
                }
                if self.border_wide > 0.0 {
                    // A small space stays between the line and the edge.
                    let d = inside(x, y) - 2.0 * scale;
                    let line = (d + 0.5).clamp(0.0, 1.0) * (self.border_wide * scale - d + 0.5).clamp(0.0, 1.0);
                    blend(&mut rgba[i * 4..][..4], self.border, line);
                    heights[i] = line;
                }
            }
        }
        for t in &self.texts {
            // Capital letters of the font are 0.73 of its size.
            let size = t.size * h as f32 / 0.73;
            let Some(mut edges) = letters_of(font, &t.text, size, [0.0, t.at[1] * h as f32]) else { continue };
            for e in &mut edges {
                (e[0], e[2]) = (e[0] * t.wide + t.at[0] * w as f32, e[2] * t.wide + t.at[0] * w as f32);
            }
            for (i, share) in cover(&edges, w, h).into_iter().enumerate().filter(|c| c.1 > 0.0) {
                blend(&mut rgba[i * 4..][..4], t.color, share);
                if t.raised {
                    heights[i] = heights[i].max(share);
                }
            }
        }
        let depth = Depth { strength: self.strength, smooth: self.smooth, inward: self.inward };
        let normal = plates::bumps(&heights, w as u32, h as u32, depth, None);
        Drawn { color: Image { width: w as u32, height: h as u32, rgba }, normal }
    }
}

pub struct PlateDesign {
    design: Design,
    history: kit::History<Design>,
    chosen: usize,
    drag: Option<usize>,
    font: Vec<u8>,
    back: Option<Image>,
    drawn: Option<(Design, Drawn, egui::TextureHandle)>,
    stage: Stage,
    region: Region,
    own_size: bool,
    /// The right side shows the cars of the game
    on_cars: bool,
    cars: crate::plate_cars::Cars,
}

impl Default for PlateDesign {
    fn default() -> Self {
        let design = templates().swap_remove(0).1;
        Self { history: kit::History::new(&design), design, chosen: 0, drag: None, font: FONT.to_vec(), back: None, drawn: None, stage: Stage::default(), region: Region::Europe, own_size: true, on_cars: false, cars: Default::default() }
    }
}

impl PlateDesign {
    fn refresh(&mut self, ctx: &egui::Context) {
        let busy = ctx.input(|i| i.pointer.any_down());
        if self.drawn.as_ref().is_some_and(|d| d.0 == self.design) || busy && self.drawn.is_some() && self.drag.is_none() {
            return;
        }
        let drawn = self.design.draw(self.back.as_ref(), &self.font, if self.drag.is_some() { 512 } else { WIDE });
        let shown = egui::ColorImage::from_rgba_unmultiplied([drawn.color.width as usize, drawn.color.height as usize], &drawn.color.rgba);
        let texture = ctx.load_texture("plate", shown, Default::default());
        if self.drag.is_none() {
            let size = Vec2::from(self.design.size) / 1000.0;
            let plate = plates::slab(size, self.design.round / 1000.0, Vec3::Z, Vec3::NEG_X, 1.0, "plate");
            let first = self.stage.view.is_none();
            if first {
                self.stage.options.choose_scene(crate::view::SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
                self.stage.options.grid = false;
            }
            self.stage.set(vec![plate], vec![("plate".into(), drawn.color.clone())], first);
            if first {
                self.stage.look_from(Vec3::new(0.35, 0.2, 1.0));
            }
        }
        self.drawn = Some((self.design.clone(), drawn, texture));
    }

    /// Font and picture are files of the user, which may be gone.
    fn load(&mut self, shared: &mut Shared) {
        self.font = match self.design.font.as_ref().map(std::fs::read) {
            Some(Ok(f)) if letters_of(&f, "A", 20.0, [0.0; 2]).is_some_and(|l| !l.is_empty()) => f,
            Some(_) => {
                shared.error("The font cannot be read, so the one of the app is used.");
                self.design.font = None;
                FONT.to_vec()
            }
            None => FONT.to_vec(),
        };
        self.back = self.design.picture.as_ref().and_then(|p| picture(&kit::file_name(p), &std::fs::read(p).ok()?)).filter(|i| i.width.max(i.height) <= 8192);
        if self.design.picture.is_some() && self.back.is_none() {
            shared.error("The background picture cannot be read, or it is larger than 8192 points.");
            self.design.picture = None;
        }
        self.drawn = None;
    }

    fn look(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.spacing_mut().slider_width = (ui.available_width() - 215.0).clamp(50.0, 220.0);
        kit::heading(ui, "Start with");
        ui.horizontal_wrapped(|ui| {
            for (name, design) in templates() {
                if ui.button(name).clicked() {
                    self.design = design;
                    self.chosen = 0;
                    self.load(shared);
                }
            }
        });
        let d = &mut self.design;
        kit::heading(ui, "Plate");
        let slide = |ui: &mut Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str| kit::row(ui, 120.0, name, |ui| ui.add(egui::Slider::new(v, range).max_decimals(1).suffix(unit)));
        slide(ui, "Width", &mut d.size[0], 150.0..=600.0, " mm");
        slide(ui, "Height", &mut d.size[1], 60.0..=300.0, " mm");
        slide(ui, "Round corners", &mut d.round, 0.0..=40.0, " mm");
        kit::row(ui, 120.0, "Color", |ui| ui.color_edit_button_srgb(&mut d.base));
        kit::row(ui, 120.0, "Color of the border", |ui| ui.color_edit_button_srgb(&mut d.border));
        slide(ui, "Border", &mut d.border_wide, 0.0..=12.0, " mm");
        kit::row(ui, 120.0, "Color of bands", |ui| ui.color_edit_button_srgb(&mut d.band_color));
        for (i, name) in ["Band on the left", "Band on the right"].into_iter().enumerate() {
            kit::row(ui, 120.0, name, |ui| ui.add(egui::Slider::new(&mut d.band[i], 0.0..=0.3).custom_formatter(|v, _| format!("{:.0} %", v * 100.0))));
        }
        kit::heading(ui, "Background picture");
        let mut again = false;
        ui.horizontal(|ui| {
            if ui.button("Choose a picture").clicked()
                && let Some(p) = kit::pick("Pictures", crate::swatch_page::PICTURES)
            {
                (self.design.picture, again) = (Some(p), true);
            }
            if self.design.picture.is_some() && ui.button("Remove").clicked() {
                (self.design.picture, again) = (None, true);
            }
        });
        kit::heading(ui, "Font");
        ui.horizontal(|ui| {
            if ui.button("Choose a font").on_hover_text("A .ttf or .otf file of yours").clicked()
                && let Some(p) = kit::pick("Fonts", &["ttf", "otf"])
            {
                (self.design.font, again) = (Some(p), true);
            }
            if self.design.font.is_some() && ui.button("Font of the app").clicked() {
                (self.design.font, again) = (None, true);
            }
        });
        if again {
            self.load(shared);
        }
        let d = &mut self.design;
        kit::heading(ui, "Pressed metal");
        slide(ui, "Height", &mut d.strength, 0.0..=12.0, "");
        slide(ui, "Soft edges", &mut d.smooth, 0.0..=10.0, "");
        ui.checkbox(&mut d.inward, "Letters are pressed in");
    }

    fn texts(&mut self, ui: &mut Ui) {
        kit::heading(ui, "Texts");
        kit::label(ui, "Drag a text on the plate to move it.");
        let (mut gone, d) = (None, &mut self.design);
        for (i, t) in d.texts.iter_mut().enumerate() {
            theme::card(ui, 10, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if ui.selectable_label(self.chosen == i, format!("{}", i + 1)).clicked() {
                        self.chosen = i;
                    }
                    kit::text_field(ui, &mut t.text, (ui.available_width() - 74.0).max(60.0), "Text");
                    ui.color_edit_button_srgb(&mut t.color);
                    if ui.button(icon::TRASH).clicked() {
                        gone = Some(i);
                    }
                });
                kit::row(ui, 50.0, "Size", |ui| ui.add(egui::Slider::new(&mut t.size, 0.03..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0))));
                kit::row(ui, 50.0, "Width", |ui| ui.add(egui::Slider::new(&mut t.wide, 0.3..=2.0).max_decimals(2)));
                ui.checkbox(&mut t.raised, "Pressed into the metal");
            });
            ui.add_space(6.0);
        }
        if let Some(i) = gone {
            d.texts.remove(i);
        }
        if d.texts.len() < 30 && theme::button(ui, icon::PLUS, "Add a text", Kind::Standard).clicked() {
            d.texts.push(text("TEXT", [0.5, 0.5], 0.3, 1.0, [18, 18, 20], true));
            self.chosen = d.texts.len() - 1;
        }
    }

    fn flat(&mut self, ui: &mut Ui) {
        let Some((_, _, texture)) = &self.drawn else { return };
        let share = self.design.size[1] / self.design.size[0];
        let wide = (ui.available_width() - 8.0).min((ui.available_height() * 0.5) / share);
        let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), wide * share + 12.0), Sense::click_and_drag());
        let rect = Rect::from_center_size(area.center(), vec2(wide, wide * share));
        ui.painter().image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        // About the room a text takes
        let room = |t: &Text| {
            let letters = letters_of(&self.font, &t.text, 100.0, [0.0; 2]).unwrap_or_default();
            let half = letters.iter().map(|e| e[0].abs().max(e[2].abs())).fold(5.0, f32::max) / 100.0;
            let high = t.size * rect.height();
            Rect::from_center_size(rect.min + vec2(t.at[0], t.at[1]) * rect.size(), vec2(half * 2.0 * high / 0.73 * t.wide, high)).expand(3.0)
        };
        let rooms: Vec<Rect> = self.design.texts.iter().map(room).collect();
        if response.drag_started() || response.clicked() {
            let hit = response.interact_pointer_pos().and_then(|p| rooms.iter().rposition(|r| r.contains(p)));
            self.chosen = hit.unwrap_or(self.chosen);
            self.drag = hit.filter(|_| response.drag_started());
        }
        if let Some(t) = self.drag.and_then(|i| self.design.texts.get_mut(i)) {
            let by = response.drag_delta() / rect.size();
            t.at = [(t.at[0] + by.x).clamp(0.0, 1.0), (t.at[1] + by.y).clamp(0.0, 1.0)];
        }
        if response.drag_stopped() {
            (self.drag, self.drawn) = (None, None);
        }
        if let Some(r) = rooms.get(self.chosen) {
            ui.painter().rect_stroke(*r, 3.0, Stroke::new(1.0, palette(ui).accent_text), StrokeKind::Outside);
        }
    }

    fn finished(&self) -> Drawn {
        self.design.draw(self.back.as_ref(), &self.font, WIDE)
    }

    /// Into a copy of the car, or into its unpacked folder
    fn write_car(&self) -> Result<Option<(PathBuf, Vec<String>)>, String> {
        let Some(path) = kit::pick("Car", &["zip"]) else { return Ok(None) };
        let archive = Archive::open(&path).map_err(|e| e.to_string())?;
        let models: Vec<(String, Vec<u8>)> = archive.entries.iter().filter(|e| plates::is_plate(&e.name)).map(|e| Ok((e.name.clone(), archive.extract(e).map_err(|e| e.to_string())?))).collect::<Result<_, String>>()?;
        let file = kit::file_name(&path);
        let car = file.rsplit_once('.').map_or(file.as_str(), |f| f.0);
        let drawn = self.finished();
        let size = self.own_size.then(|| Vec2::from(self.design.size) / 1000.0);
        let (files, notes) = plates::dress(&models, car, &drawn.color, &drawn.normal, size, self.design.round / 1000.0).map_err(|e| e.to_string())?;
        // The game finds a car by the name of its file, so the copy goes into another folder.
        let Some(to) = kit::pick_save(&file, "Car", "zip") else { return Ok(None) };
        if to == path {
            return Err("Choose another folder. The original stays as it is.".into());
        }
        zip_write::rebuild(&path, &to, &files).map_err(|e| e.to_string())?;
        Ok(Some((to, notes)))
    }

    fn write_game(&self) -> Result<Option<(PathBuf, usize)>, String> {
        let Some(path) = kit::pick("Textures.zip of cars/_library", &["zip"]) else { return Ok(None) };
        let archive = Archive::open(&path).map_err(|e| e.to_string())?;
        let drawn = self.finished();
        let mut files = Vec::new();
        for e in &archive.entries {
            let Some(becomes) = plates::shared(&e.name, self.region) else { continue };
            let new = archive.extract(e).and_then(|d| plates::shared_texture(&d, becomes, &drawn.color, &drawn.normal)).map_err(|x| format!("{}: {x}", e.name))?;
            files.push((e.name.clone(), new, becomes));
        }
        if !files.iter().any(|f| f.2 == Becomes::Picture) {
            return Err("No plates of this region are in the archive. In Forza Horizon 5 they are in media/cars/_library/Textures.zip.".into());
        }
        let Some(to) = kit::pick_save("Textures.zip", "Archive", "zip") else { return Ok(None) };
        if to == path {
            return Err("Choose another folder. The original stays as it is.".into());
        }
        let files: Vec<(String, Vec<u8>)> = files.into_iter().map(|f| (f.0, f.1)).collect();
        zip_write::rebuild(&path, &to, &files).map_err(|e| e.to_string())?;
        Ok(Some((to, files.len())))
    }
}

impl ToolPage for PlateDesign {
    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        if std::env::var("TORQSMITH_DEMO").as_deref() == Ok("ids") {
            self.on_cars = true;
            self.design = templates().into_iter().find(|t| t.0 == "Japan").unwrap().1;
            self.cars.demo();
        }
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|d| serde_json::from_slice::<Design>(&d).map_err(|e| e.to_string())) {
            Ok(d) if d.size.iter().all(|s| (20.0..=2000.0).contains(s)) && d.texts.len() <= 100 => {
                self.design = d;
                self.load(shared);
            }
            Ok(_) => shared.error("This plate has a size that is not possible."),
            Err(e) => shared.error(format!("{} is no plate of this page: {e}", kit::file_name(&path))),
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.refresh(ui.ctx());
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let before = self.design.clone();
            theme::page_header(ui, "Plate Designer", "Your own license plate, pressed from metal. For Forza Horizon 6 and 5: on one car, on many, or on all.", |ui| {
                self.history.buttons(ui, &mut self.design);
                if kit::command(ui, icon::FOLDER_OPEN, "Open", "A plate you saved here", true)
                    && let Some(p) = kit::pick("Plate", &["plate"])
                {
                    self.open(ui.ctx(), shared, p);
                }
                if kit::command(ui, icon::FLOPPY_DISK, "Save", "The plate, to change it later", true)
                    && let Some(p) = kit::pick_save("My plate.plate", "Plate", "plate")
                {
                    match serde_json::to_vec_pretty(&self.design).map_err(|e| e.to_string()).and_then(|d| kit::write_file(&p, &d)) {
                        Ok(()) => shared.saved(&p),
                        Err(e) => shared.error(e),
                    }
                }
                if kit::command(ui, icon::IMAGE, "Export pictures", "Color and bumps as PNG", true)
                    && let Some(p) = kit::pick_save("plate.png", "Picture", "png")
                {
                    let d = self.finished();
                    let bumps = p.with_file_name(format!("{}_nrml.png", p.file_stem().unwrap_or_default().to_string_lossy()));
                    let done = [(&d.color, &p), (&d.normal, &bumps)].into_iter().try_for_each(|(i, p)| kit::write_file(p, &i.to_png().map_err(|e| e.to_string())?));
                    match done {
                        Ok(()) => shared.saved(&p),
                        Err(e) => shared.error(e),
                    }
                }
                if theme::button(ui, icon::CAR, "Put on a car", Kind::Accent).on_hover_text("Choose the ZIP of a car. You get a copy with this plate").clicked() {
                    match self.write_car() {
                        Ok(Some((to, notes))) => {
                            crate::journal::made(&to, &["- Own license plate".to_owned()]);
                            shared.saved(&to);
                            shared.status = if notes.is_empty() { format!("The plate is on {}", to.display()) } else { notes.join(". ") };
                        }
                        Ok(None) => {}
                        Err(e) => shared.error(e),
                    }
                }
                theme::flyout(ui, icon::GARAGE, "All cars of FH5", 32.0, |ui| {
                    for (r, name) in REGIONS {
                        ui.radio_value(&mut self.region, r, name);
                    }
                    if ui.button("Choose Textures.zip").clicked() {
                        ui.close();
                        match self.write_game() {
                            Ok(Some((to, n))) => {
                                crate::journal::made(&to, &[format!("- Own license plate in {n} textures")]);
                                shared.saved(&to);
                                shared.status = format!("{n} textures of plates are new in {}", to.display());
                            }
                            Ok(None) => {}
                            Err(e) => shared.error(e),
                        }
                    }
                });
                ui.checkbox(&mut self.own_size, "Size of my plate").on_hover_text("Otherwise the plate of the car keeps its size");
            });
            let gpu = shared.gpu.clone();
            kit::columns(ui, &[0.25, 0.48, 0.27], |ui, column| match column {
                0 => drop(ScrollArea::vertical().id_salt("plate look").auto_shrink(false).show(ui, |ui| self.look(ui, shared))),
                1 => {
                    self.flat(ui);
                    ui.add_space(6.0);
                    ui.label(strong("On the car", 13.0));
                    ui.label(RichText::new("Drag to turn. The bumps show in the game.").size(11.0).color(palette(ui).secondary));
                    let rect = ui.available_rect_before_wrap();
                    self.stage.show(ui, rect, gpu.as_ref());
                }
                _ => {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.on_cars, false, "Texts");
                        ui.selectable_value(&mut self.on_cars, true, "Cars of FH6");
                    });
                    if self.on_cars {
                        let size = self.own_size.then(|| Vec2::from(self.design.size) / 1000.0);
                        let (design, back, font) = (&self.design, self.back.as_ref(), &self.font);
                        self.cars.show(ui, shared, || {
                            let d = design.draw(back, font, WIDE);
                            crate::plate_cars::Plate { color: d.color, normal: d.normal, size, round: design.round / 1000.0 }
                        });
                    } else {
                        ScrollArea::vertical().id_salt("plate texts").auto_shrink(false).show(ui, |ui| self.texts(ui));
                    }
                }
            });
            if !ui.input(|i| i.pointer.any_down()) {
                self.history.changed(&self.design, "plate");
            }
            if self.design.font != before.font || self.design.picture != before.picture {
                self.load(shared);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plates_are_drawn() {
        for (name, d) in templates() {
            let drawn = d.draw(None, FONT, 512);
            assert_eq!(drawn.color.rgba.len(), (drawn.color.width * drawn.color.height * 4) as usize);
            // Letters are there, and only raised ones make bumps.
            let flat = drawn.normal.rgba.as_chunks::<4>().0.iter().all(|p| p[0].abs_diff(128) < 3 && p[1].abs_diff(128) < 3);
            let raised = d.strength > 0.0 && (d.border_wide > 0.0 || d.texts.iter().any(|t| t.raised));
            assert_eq!(flat, !raised, "{name}");
            let other = drawn.color.rgba.as_chunks::<4>().0.iter().filter(|p| p[..3] != d.base[..]).count();
            assert_eq!(other > 500, name != "Empty", "{name} {other}");
            assert_eq!(serde_json::from_slice::<Design>(&serde_json::to_vec(&d).unwrap()).unwrap(), d);
        }
    }

    /// With a real car in TORQSMITH_CAR_ZIP
    #[test]
    fn a_plate_is_written_into_a_car() {
        let Ok(path) = std::env::var("TORQSMITH_CAR_ZIP").map(PathBuf::from) else { return };
        let archive = Archive::open(&path).unwrap();
        let models: Vec<_> = archive.entries.iter().filter(|e| plates::is_plate(&e.name)).map(|e| (e.name.clone(), archive.extract(e).unwrap())).collect();
        println!("{:?}", models.iter().map(|m| &m.0).collect::<Vec<_>>());
        let d = templates()[0].1.draw(None, FONT, WIDE);
        let (files, notes) = plates::dress(&models, "POR_911TurboS_23", &d.color, &d.normal, None, 0.01).unwrap();
        println!("{notes:?} {:?}", files.iter().map(|f| (&f.0, f.1.len())).collect::<Vec<_>>());
    }
}
