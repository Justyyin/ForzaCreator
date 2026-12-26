//! Parts of the livery page: new liveries, paint, filling, logos and the saves of the games.
//! This file is under the GNU Affero General Public License 3.0, see core/livery/LICENSE.

use super::*;
use forzacreator_formats::texture::Image;
use forzacreator_livery::{
    create,
    fill,
    paint::{FINISHES, PARTS},
    save::{New, Save},
    sides,
};
use std::time::{SystemTime, UNIX_EPOCH};

/// What a click on the drawing area does
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Tool {
    #[default]
    Select,
    /// Draws an outline that is filled when it closes
    Outline,
    /// Fills an enclosed area
    Bucket,
    /// A line with a width
    Line,
    /// Takes a color from the picture
    Pipette,
}

/// Dialog for a new livery
pub(super) struct NewLivery {
    /// Number in [`create::GAMES`], or none for a vinyl group
    game: Option<usize>,
    car: u32,
}

pub(super) struct SaveDialog {
    save: Save,
    assets: Vec<forzacreator_livery::save::Asset>,
    chosen: Option<usize>,
}

const GAME_NAMES: [(&str, &str); 8] = [
    ("FH6", "Forza Horizon 6"),
    ("FH5", "Forza Horizon 5"),
    ("FH4", "Forza Horizon 4"),
    ("FM7", "Forza Motorsport 7"),
    ("FH3", "Forza Horizon 3"),
    ("FM6", "Forza Motorsport 6"),
    ("FH2", "Forza Horizon 2"),
    ("FM5", "Forza Motorsport 5"),
];

fn long_name(code: &str) -> &str {
    GAME_NAMES.iter().find(|g| g.0 == code).map_or(code, |g| g.1)
}

impl LiveryPage {
    // ------------------------------------------------------------ new

    pub(super) fn ask_new(&mut self) {
        self.creating = Some(NewLivery { game: None, car: self.project.livery.as_ref().map_or(0, |l| l.0.car) });
    }

    pub(super) fn new_dialog(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(new) = &mut self.creating else { return };
        let ready = new.game.is_none() || new.car > 0;
        let answer = kit::dialog(ctx, "New", "Create", ready, |ui| {
            ui.radio_value(&mut new.game, None, "Vinyl group");
            for (i, game) in create::GAMES.iter().enumerate() {
                ui.radio_value(&mut new.game, Some(i), format!("Livery for {}", long_name(game.code)));
            }
            if new.game.is_some() {
                ui.add_space(6.0);
                kit::row(ui, 130.0, "Number of the car", |ui| ui.add(egui::DragValue::new(&mut new.car).range(0..=99_999).speed(1)));
                caption(ui, "The number (ordinal) the game gives the car. It stands in the table Data_Car and in the name of a livery in the save.", 11.0);
            }
        });
        let Some(accept) = answer else { return };
        let Some(new) = self.creating.take().filter(|_| accept) else { return };
        let project = match new.game {
            None => Project::default(),
            Some(i) => match create::livery(&create::GAMES[i], new.car, [0; 8]) {
                Ok(project) => project,
                Err(e) => return shared.error(e.0),
            },
        };
        self.start(project, None);
        shared.status = match new.game {
            Some(i) => format!("New livery for car {} of {}.", new.car, long_name(create::GAMES[i].code)),
            None => "New vinyl group.".into(),
        };
    }

    // ------------------------------------------------------------ paint

    pub(super) fn paint(&mut self, ui: &mut Ui) {
        if self.project.paint.is_empty() {
            return;
        }
        egui::CollapsingHeader::new("Paint of the car").default_open(true).show(ui, |ui| {
            let mut change = None;
            for (part, (name, _)) in PARTS.iter().enumerate() {
                let Some(material) = self.project.paint(part).copied() else { continue };
                let mut colors = material.colors;
                let mut finish = material.finish;
                kit::row(ui, 90.0, name, |ui| {
                    let mut own = colors[0].is_some();
                    if ui.checkbox(&mut own, "").on_hover_text("Own color instead of the paint of the factory").changed() {
                        colors = [own.then_some([180, 180, 184]), None];
                    }
                    if let Some(color) = &mut colors[0] {
                        ui.color_edit_button_srgb(color);
                        let mut second = colors[1].is_some();
                        if ui.checkbox(&mut second, "").on_hover_text("Second color, for finishes with two").changed() {
                            colors[1] = second.then_some([40, 40, 44]);
                        }
                        if let Some(color) = &mut colors[1] {
                            ui.color_edit_button_srgb(color);
                        }
                    } else {
                        caption(ui, "Factory", 12.0);
                    }
                });
                if colors[0].is_some() && *name != "Windows" {
                    let known = FINISHES.iter().find(|f| f.0 == finish).map_or_else(|| format!("Finish {finish}"), |f| f.1.to_owned());
                    kit::row(ui, 90.0, "", |ui| {
                        egui::ComboBox::from_id_salt(("finish", part)).width(ui.available_width()).selected_text(known).show_ui(ui, |ui| {
                            for (id, name) in FINISHES {
                                ui.selectable_value(&mut finish, id, name);
                            }
                        });
                    });
                }
                if colors != material.colors || finish != material.finish {
                    change = Some((part, colors, finish));
                }
            }
            if let Some((part, colors, finish)) = change {
                self.project.set_paint(part, colors, finish);
                self.changed(&format!("paint {part}"));
                self.preview_paint();
            }
        });
        theme::line(ui);
    }

    /// The car in the preview wears the color of the livery.
    pub(super) fn preview_paint(&mut self) {
        if let Some(color) = self.project.paint(0).and_then(|m| m.colors[0]) {
            self.preview.set_paint(color);
        }
    }

    // ------------------------------------------------------------ fill

    /// Handles the drawing area while a fill tool is chosen.
    pub(super) fn fill_input(&mut self, ui: &Ui, response: &egui::Response, shared: &mut Shared, to_world: impl Fn(Pos2) -> DVec2, rect: Rect) {
        let pointer = response.interact_pointer_pos().map(&to_world);
        let near = 10.0 / self.zoom;
        if self.tool == Tool::Bucket {
            if let Some(p) = pointer.filter(|_| response.clicked()) {
                match self.bucket(p, to_world(rect.left_bottom()), to_world(rect.right_top())) {
                    Ok(layer) => {
                        shared.status = format!("Filled with {} layers.", layer.count());
                        self.insert_filled(layer);
                    }
                    Err(e) => shared.error(e),
                }
            }
            return;
        }
        if self.tool == Tool::Pipette {
            if let Some(p) = pointer.filter(|_| response.clicked()) {
                match self.color_at(p) {
                    Some(color) => {
                        self.color = color;
                        self.tool = Tool::Select;
                        shared.status = format!("Color #{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
                    }
                    None => shared.status = "There is no color here.".into(),
                }
            }
            return;
        }
        let line = self.tool == Tool::Line;
        let mut close = ui.input(|i| i.key_pressed(egui::Key::Enter)) || response.double_clicked();
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.outline.clear();
        }
        if let Some(p) = pointer {
            let far = self.outline.last().is_none_or(|l| l.distance(p) > 3.0 / self.zoom);
            if response.dragged_by(egui::PointerButton::Primary) && far {
                self.outline.push(p);
            } else if response.clicked() && !close {
                if !line && self.outline.len() > 2 && self.outline[0].distance(p) < near {
                    close = true;
                } else if far {
                    self.outline.push(p);
                }
            }
        }
        // A line drawn freely closes when the button is let go.
        close |= response.drag_stopped() && self.outline.len() > 8;
        if close && self.outline.len() > if line { 1 } else { 2 } {
            let mut points = std::mem::take(&mut self.outline);
            if self.smooth {
                points = fill::smooth(&points, !line);
            }
            let tolerance = 0.8 / self.zoom;
            let result = if line {
                // The function treats its points as closed, so the way back is left out again.
                let end = points[points.len() - 1];
                let mut open = fill::simplify(&points, tolerance);
                if let Some(at) = open.iter().rposition(|p| *p == end) {
                    open.truncate(at + 1);
                }
                fill::stroke(&open, self.width, self.color)
            } else {
                fill::polygon(&fill::simplify(&points, tolerance), self.color)
            };
            match result {
                Ok(layer) => self.insert_filled(layer),
                Err(e) => shared.error(e.0),
            }
        }
    }

    /// Puts a filling at its place, even if the side stands somewhere else.
    fn insert_filled(&mut self, mut layer: Layer) {
        let base: Spot = self.section().into_iter().chain([0]).collect();
        layer.transform = Transform::from_matrix(above(&self.project.root, &base).inverse());
        self.add(layer);
    }

    fn bucket(&self, at: DVec2, low: DVec2, high: DVec2) -> Result<Layer, String> {
        const LONG: f64 = 900.0;
        let whole = high - low;
        let scale = LONG / whole.max_element();
        let size = [(whole.x * scale).ceil() as usize, (whole.y * scale).ceil() as usize].map(|s| s.max(8));
        let layers = if self.is_car() { self.on_side(self.side) } else { self.project.root.children().to_vec() };
        let picture = sides::view(&layers, &self.library, low, high, size, [0; 4]);
        let step = whole / DVec2::new(size[0] as f64, size[1] as f64);
        let start = [((at.x - low.x) / step.x) as usize, ((high.y - at.y) / step.y) as usize].map(|v| v.min(size[0].max(size[1])));
        let outlines = fill::region(&picture, size, start, 24).map_err(|e| e.0)?;
        let to_world = |p: &DVec2| DVec2::new(low.x + p.x * step.x, high.y - p.y * step.y);
        let outlines: Vec<Vec<DVec2>> = outlines.iter().map(|o| o.iter().map(to_world).collect()).collect();
        let triangles = fill::triangles(&outlines[0], &outlines[1..]).map_err(|e| e.0)?;
        Ok(Layer::group("Fill", fill::layers(&triangles, self.color)))
    }

    // ------------------------------------------------------------ logos

    pub(super) fn logo_texture(&mut self, ctx: &egui::Context, id: u32) -> Option<egui::TextureHandle> {
        let library = self.library.clone();
        let make = || {
            let picture = library.logo(id)?;
            let mut image = egui::ColorImage::from_rgba_unmultiplied(picture.size, &picture.rgba);
            // Large ones are only needed small.
            while image.resolution()[0].max(image.resolution()[1]) > 1024 {
                let size = image.resolution().map(|s| (s / 2).max(1));
                let pixels = (0..size[0] * size[1]).map(|i| image.pixels()[(i / size[0] * 2) * image.resolution()[0] + i % size[0] * 2]).collect();
                image = egui::ColorImage::new(size, pixels);
            }
            Some(ctx.load_texture(format!("logo {id}"), image, egui::TextureOptions::LINEAR))
        };
        self.logo_textures.entry(id).or_insert_with(make).clone()
    }

    pub(super) fn logo_list(&mut self, ui: &mut Ui) {
        if self.library.logos.is_empty() {
            return;
        }
        let ids = self.library.logos.ids(&self.library.game);
        egui::CollapsingHeader::new(format!("Logos ({})", ids.len())).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let fit = ((ui.available_width() + 4.0) / 60.0).floor().max(1.0) as usize;
            let mut chosen = None;
            ScrollArea::vertical().id_salt("logos").max_height(260.0).show_rows(ui, 56.0, ids.len().div_ceil(fit), |ui, rows| {
                for row in ids.chunks(fit).skip(rows.start).take(rows.len()) {
                    ui.horizontal(|ui| {
                        for id in row.iter().copied() {
                            let (rect, response) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::click());
                            let p = palette(ui);
                            ui.painter().rect_filled(rect, 6.0, if response.hovered() { p.control_hover } else { p.card });
                            if let Some(texture) = self.logo_texture(ui.ctx(), id) {
                                let size = texture.resolution_vec2();
                                let place = Rect::from_center_size(rect.center(), size * (48.0 / size.max_elem()));
                                let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                                ui.painter().image(texture.id(), place, whole, Color32::WHITE);
                            }
                            if response.on_hover_text(format!("Logo {id}")).clicked() {
                                chosen = Some(id);
                            }
                        }
                    });
                }
            });
            if let Some(id) = chosen {
                let mut layer = Layer::shape(0, [255; 4]);
                layer.name = format!("Logo {id}");
                layer.kind = Kind::Shape { shape: 0, logo: Some(id), color: [255; 4], mask: false };
                layer.transform.position = self.center;
                self.add(layer);
            }
        });
    }

    // ------------------------------------------------------------ saves

    pub(super) fn ask_save(&mut self, shared: &mut Shared) {
        let Some(folder) = rfd::FileDialog::new().set_title("Folder of the save with containers.index, or User_ folder of Azimuth").pick_folder() else { return };
        match Save::open(&folder) {
            Ok(save) => self.saving = Some(SaveDialog { assets: save.assets(), save, chosen: None }),
            Err(e) => shared.error(e.0),
        }
    }

    pub(super) fn save_dialog(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(dialog) = &mut self.saving else { return };
        let name = self.project.name.clone();
        let some = self.project.root.count() > 0;
        let accept = if dialog.chosen.is_some() { "Open" } else { "Add to the save" };
        let answer = kit::dialog(ctx, "Save of the game", accept, dialog.chosen.is_some() || some, |ui| {
            ui.label(long_name(dialog.save.game.code));
            caption(ui, "Close the game and wait until the cloud has finished before something is added. Nothing that is there is changed.", 12.0);
            ui.add_space(6.0);
            ui.radio_value(&mut dialog.chosen, None, format!("Add \"{name}\" as something new"));
            for (i, asset) in dialog.assets.iter().enumerate() {
                let kind = if asset.livery { "Livery" } else { "Vinyl group" };
                ui.radio_value(&mut dialog.chosen, Some(i), format!("Open {kind}: {}", asset.title)).on_hover_text(&asset.container);
            }
        });
        let Some(accept) = answer else { return };
        let Some(dialog) = self.saving.take().filter(|_| accept) else { return };
        if let Some(asset) = dialog.chosen.and_then(|i| dialog.assets.get(i)) {
            let header = asset.header.as_ref().and_then(|h| std::fs::read(h).ok());
            let result = std::fs::read(&asset.file).map_err(|e| e.to_string()).and_then(|d| car::open(&d, header).map_err(|e| e.0));
            match result {
                Ok(project) => {
                    shared.status = format!("{} layers.", project.root.count());
                    self.start(project, None);
                }
                Err(e) => shared.error(e),
            }
            return;
        }
        match self.add_to_save(&dialog.save) {
            Ok(folder) if dialog.save.azimuth => shared.status = format!("Added to the save: {}", folder.display()),
            Ok(backup) => shared.status = format!("Added to the save. The old list is kept in {}.", backup.display()),
            Err(e) => shared.error(e),
        }
    }

    fn add_to_save(&self, save: &Save) -> Result<PathBuf, String> {
        let (artwork, car) = match &self.project.livery {
            Some(livery) => {
                if livery.0.game() != save.game.code {
                    return Err(format!("The livery was made for {}, but this is a save of {}", long_name(livery.0.game()), long_name(save.game.code)));
                }
                let own = livery.0.with_creator(save.creator).map_err(|e| e.0)?;
                (own.write(&self.project).map_err(|e| e.0)?, own.car)
            }
            None => (game::write(&self.project).map_err(|e| e.0)?, 0),
        };
        let now = SystemTime::now();
        let (year, month, day, hour, minute, second) = forzacreator_formats::zip_write::civil_time(now);
        let new = New {
            name: &self.project.name,
            livery: self.is_car(),
            artwork: &artwork,
            layers: self.project.root.count() as u32,
            car,
            thumbnail: &|size| self.thumbnail(size).map_err(forzacreator_livery::Error),
            date: [year as u16, month as u16, day as u16, hour as u16, minute as u16, second as u16],
            seconds: now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            random: &mut || Guid::random().0,
        };
        save.add(new).map_err(|e| e.0)
    }

    /// The fullest side, or the whole vinyl group
    fn thumbnail(&self, size: [u32; 2]) -> Result<Vec<u8>, String> {
        let sides = self.project.root.children();
        let layers = if self.is_car() {
            sides.iter().max_by_key(|c| c.count()).map(|c| vec![c.clone()]).unwrap_or_default()
        } else {
            sides.to_vec()
        };
        let whole = Layer { transform: self.project.root.transform, ..Layer::group("", layers.clone()) };
        let (low, high) = self.extent(&whole, |_| true).unwrap_or((DVec2::splat(-64.0), DVec2::splat(64.0)));
        let middle = (low + high) / 2.0;
        let wide = f64::from(size[0]) / f64::from(size[1]);
        let height = ((high - low).y.max((high - low).x / wide) * 1.08).max(1.0);
        let half = DVec2::new(height * wide, height) / 2.0;
        let ground = match (self.is_car(), self.project.paint(0).and_then(|m| m.colors[0])) {
            (true, color) => { let [r, g, b] = color.unwrap_or([120, 122, 126]); [r, g, b, 255] }
            (false, _) => [0; 4],
        };
        let rgba = sides::view(&layers, &self.library, middle - half, middle + half, size.map(|s| s as usize), ground);
        Image { width: size[0], height: size[1], rgba }.to_png().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_fills_a_frame() {
        let mut page = LiveryPage::default();
        for (x, y, w, h) in [(0.0, 100.0, 220.0, 20.0), (0.0, -100.0, 220.0, 20.0), (100.0, 0.0, 20.0, 220.0), (-100.0, 0.0, 20.0, 220.0)] {
            let mut bar = Layer::shape(101, [255, 0, 0, 255]);
            bar.transform.position = DVec2::new(x, y);
            bar.transform.scale = DVec2::new(w, h) / 128.0;
            page.add(bar);
        }
        let (low, high) = (DVec2::splat(-200.0), DVec2::splat(200.0));
        let layer = page.bucket(DVec2::ZERO, low, high).unwrap();
        assert!(layer.count() <= 2, "{}", layer.count());
        let (a, b) = page.extent(&layer, |_| true).unwrap();
        assert!(a.distance(DVec2::splat(-90.0)) < 2.0 && b.distance(DVec2::splat(90.0)) < 2.0, "{a} {b}");
        assert!(page.bucket(DVec2::splat(150.0), low, high).unwrap_err().contains("not closed"));
        assert!(page.thumbnail([64, 64]).unwrap().starts_with(b"\x89PNG"));
    }
}
