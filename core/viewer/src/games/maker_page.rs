//! Mod Maker: mods from a form for all games besides Forza and GTA VI.

use super::output;
use crate::{
    app::Shared,
    car_stage,
    kit::{self, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use std::path::PathBuf;
use torqsmith_formats::{
    games::{Info, Made},
    recipes::{self, Ask, Need, Recipe, TARGETS, Target, Values},
    texture::Image,
};

pub struct MakerPage {
    target: Target,
    at: usize,
    find: String,
    values: Values,
    info: Info,
    picture: Option<(String, Image, egui::TextureHandle)>,
    files: Vec<(String, Vec<u8>)>,
    made: Result<Made, String>,
    /// Of the files that are made
    file: usize,
    stale: bool,
}

impl Default for MakerPage {
    fn default() -> Self {
        Self { target: Target::FiveM, at: 0, find: String::new(), values: recipes::of(Target::FiveM)[0].usual(), info: Info::default(), picture: None, files: Vec::new(), made: Err(String::new()), file: 0, stale: true }
    }
}

impl MakerPage {
    fn recipe(&self) -> &'static Recipe {
        let list = recipes::of(self.target);
        list[self.at.min(list.len() - 1)]
    }

    fn choose(&mut self, target: Target, at: usize) {
        (self.target, self.at, self.file, self.stale) = (target, at, 0, true);
        self.values = self.recipe().usual();
        self.files.clear();
    }

    fn take(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) -> Result<(), String> {
        let need = self.recipe().need;
        for path in paths {
            let name = kit::file_name(&path);
            match need {
                Need::Picture => {
                    let image = crate::loader::read_logo(&path, false)?;
                    let small = crate::loader::limited(image.clone(), 256).remove(0);
                    let look = ctx.load_texture("maker", egui::ColorImage::from_rgba_unmultiplied([small.width as usize, small.height as usize], &small.rgba), Default::default());
                    self.picture = Some((name, image, look));
                }
                Need::Files { one, .. } => {
                    let data = std::fs::read(&path).map_err(|e| format!("{name}: {e}"))?;
                    if data.len() > 400 << 20 {
                        return Err(format!("{name} is larger than 400 MB"));
                    }
                    if one { self.files.clear(); }
                    self.files.retain(|f| f.0 != name);
                    self.files.push((name, data));
                }
                Need::Nothing => return Err("This kind of mod takes no files".into()),
            }
        }
        self.stale = true;
        Ok(())
    }

    fn list(&mut self, ui: &mut Ui) {
        kit::heading(ui, "Game");
        let mut game = TARGETS.iter().position(|t| t.0 == self.target).unwrap_or(0).to_string();
        let numbers: Vec<String> = (0..TARGETS.len()).map(|n| n.to_string()).collect();
        let options: Vec<(&str, &str)> = numbers.iter().zip(TARGETS).map(|(n, t)| (n.as_str(), t.1)).collect();
        let wide = ui.available_width() - 12.0;
        if theme::combo(ui, "maker game", wide, &mut game, &options) {
            self.choose(TARGETS[game.parse::<usize>().unwrap_or(0)].0, 0);
        }
        ui.add_space(6.0);
        kit::search_field(ui, &mut self.find, "Search all games");
        let find = self.find.to_lowercase();
        ScrollArea::vertical().id_salt("maker list").auto_shrink(false).show(ui, |ui| {
            let games: Vec<(Target, &str)> = TARGETS.into_iter().filter(|t| if find.is_empty() { t.0 == self.target } else { true }).collect();
            let mut none = true;
            for (target, name) in games {
                for (k, r) in recipes::of(target).into_iter().enumerate() {
                    if !format!("{} {} {name}", r.title, r.about).to_lowercase().contains(&find) {
                        continue;
                    }
                    none = false;
                    let detail = if find.is_empty() { r.about.to_owned() } else { format!("{name}: {}", r.about) };
                    if kit::list_row(ui, (target, k) == (self.target, self.at), r.title, &detail).on_hover_text(r.about).clicked() {
                        self.choose(target, k);
                    }
                }
            }
            if none {
                kit::label(ui, "Nothing was found.");
            }
        });
    }

    fn form(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let r = self.recipe();
        ScrollArea::vertical().id_salt(("maker form", self.target, self.at)).auto_shrink(false).show(ui, |ui| {
            theme::card(ui, 16, |ui| {
                ui.set_width(ui.available_width());
                ui.label(strong(r.title, 20.0));
                ui.label(RichText::new(r.about).color(palette(ui).secondary));
            });
            ui.add_space(8.0);
            if r.need != Need::Nothing {
                theme::card(ui, 16, |ui| {
                    ui.set_width(ui.available_width());
                    self.inputs(ui, shared, r.need);
                });
                ui.add_space(8.0);
            }
            theme::card(ui, 16, |ui| {
                ui.set_width(ui.available_width());
                for f in r.fields {
                    let value = self.values.entry(f.key.into()).or_insert_with(|| recipes::usual(&f.ask));
                    self.stale |= field(ui, f, value);
                    ui.add_space(6.0);
                }
            });
        });
    }

    fn inputs(&mut self, ui: &mut Ui, shared: &mut Shared, need: Need) {
        let (label, ends, one): (&str, Vec<&str>, bool) = match need {
            Need::Picture => ("Picture", vec!["png", "jpg", "jpeg", "dds", "tga", "webp"], true),
            // a whole name such as weapon.dat is asked for by its ending
            Need::Files { ends, one, .. } => ("Files", ends.iter().map(|e| e.rsplit('.').next().unwrap_or(e)).collect(), one),
            Need::Nothing => return,
        };
        ui.horizontal(|ui| {
            ui.label(strong(if one && need != Need::Picture { "File" } else { label }, 14.0));
            if theme::button(ui, icon::FOLDER_OPEN, "Choose", Kind::Standard).clicked() {
                let paths = if one { kit::pick(label, &ends).into_iter().collect() } else { kit::pick_many(label, &ends) };
                if let Err(e) = self.take(ui.ctx(), paths) {
                    shared.error(e);
                }
            }
            let text = match need {
                Need::Files { ends, free, .. } => format!("{}{}", ends.join(", "), if free { ", not needed" } else { "" }),
                _ => "Without one a plain color is used".into(),
            };
            ui.label(RichText::new(text).size(12.0).color(palette(ui).secondary));
        });
        if need == Need::Picture {
            let mut out = false;
            if let Some((name, image, look)) = &self.picture {
                ui.horizontal(|ui| {
                    let size = look.resolution_vec2();
                    ui.image((look.id(), size * (72.0 / size.x.max(size.y))));
                    ui.vertical(|ui| {
                        ui.label(name);
                        ui.label(RichText::new(format!("{} x {}", image.width, image.height)).size(12.0).color(palette(ui).secondary));
                        out = theme::link(ui, "Take out", 12.0).clicked();
                    });
                });
            }
            if out {
                (self.picture, self.stale) = (None, true);
            }
        }
        let mut out = None;
        for (k, (name, data)) in self.files.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(name);
                ui.label(RichText::new(crate::backup_page::size_text(data.len() as u64)).size(12.0).color(palette(ui).secondary));
                if theme::link(ui, "Take out", 12.0).clicked() {
                    out = Some(k);
                }
            });
        }
        if let Some(k) = out {
            self.files.remove(k);
            self.stale = true;
        }
    }

    fn result(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let kind = self.recipe().title;
        let game = TARGETS.iter().find(|t| t.0 == self.target).map_or("", |t| t.1);
        ScrollArea::vertical().id_salt("maker result").auto_shrink(false).show(ui, |ui| {
            kit::heading(ui, "Your mod");
            self.stale |= output::info_fields(ui, &mut self.info);
            ui.add_space(8.0);
            let wide = vec2(ui.available_width() - 8.0, 34.0);
            let made = match &self.made {
                Ok(m) => m,
                Err(e) => {
                    ui.label(RichText::new(format!("{}  {e}", icon::INFO)).color(palette(ui).critical));
                    return;
                }
            };
            if theme::sized_button(ui, icon::PACKAGE, "Save as a file", Kind::Accent, wide).clicked() {
                output::to_file(shared, made, &self.info, kind, self.target, game);
            }
            ui.add_space(4.0);
            if theme::sized_button(ui, icon::FOLDER_OPEN, "Save as a folder", Kind::Standard, wide).clicked() {
                output::to_folder(shared, made, &self.info, kind, game);
            }
            kit::heading(ui, "What to do with it");
            for n in &made.notes {
                ui.label(RichText::new(n).size(12.0).color(palette(ui).secondary));
                ui.add_space(3.0);
            }
            kit::heading(ui, "Files");
            self.file = self.file.min(made.files.len().saturating_sub(1));
            for (k, (name, data)) in made.files.iter().enumerate() {
                if kit::list_row(ui, k == self.file, name.rsplit('/').next().unwrap_or(name), &crate::backup_page::size_text(data.len() as u64)).on_hover_text(name).clicked() {
                    self.file = k;
                }
            }
            if let Some((_, data)) = made.files.get(self.file)
                && let Ok(text) = std::str::from_utf8(&data[..data.len().min(20_000)])
                && !text.contains('\0')
            {
                ui.add_space(6.0);
                ScrollArea::horizontal().id_salt("maker text").show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text).monospace().size(11.0)).extend().selectable(true));
                });
            }
        });
    }
}

/// One field of a form. True when it was changed.
fn field(ui: &mut Ui, f: &recipes::Field, value: &mut String) -> bool {
    let grey = palette(ui).secondary;
    let wide = ui.available_width();
    let title = |ui: &mut Ui| {
        ui.label(strong(f.label, 13.0));
        if !f.hint.is_empty() {
            ui.label(RichText::new(f.hint).size(12.0).color(grey));
        }
    };
    let side = |ui: &mut Ui, content: &mut dyn FnMut(&mut Ui) -> bool| {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(vec2(wide * 0.42, 34.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(wide * 0.42);
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(strong(f.label, 13.0));
                if !f.hint.is_empty() {
                    ui.add(egui::Label::new(RichText::new(f.hint).size(12.0).color(grey)).wrap());
                }
            });
            content(ui)
        })
        .inner
    };
    match f.ask {
        Ask::Number(low, high, usual) => side(ui, &mut |ui| {
            let mut v: f32 = value.parse().unwrap_or(low);
            let whole = usual.fract() == 0.0 && low.fract() == 0.0 && (14.0..10_000.0).contains(&(high - low)) && (usual == 0.0 || usual >= 3.0) || high > 60_000.0;
            ui.spacing_mut().slider_width = (wide * 0.58 - 90.0).max(60.0);
            let slider = egui::Slider::new(&mut v, low..=high).logarithmic(high - low > 3000.0 && low >= 0.0);
            let changed = ui.add(if whole { slider.step_by(1.0) } else { slider.max_decimals(3) }).changed();
            if changed { *value = v.to_string(); }
            changed
        }),
        Ask::Switch(_) => side(ui, &mut |ui| {
            let mut on = value == "true";
            let changed = ui.checkbox(&mut on, "").changed();
            if changed { *value = on.to_string(); }
            changed
        }),
        Ask::Choice(list) => side(ui, &mut |ui| theme::combo(ui, f.key, (wide * 0.58 - 20.0).min(260.0), value, list)),
        Ask::Color(_) => side(ui, &mut |ui| {
            let mut c = recipes::color(value).unwrap_or_default();
            let changed = ui.color_edit_button_srgb(&mut c).changed();
            if changed { *value = format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]); }
            changed
        }),
        Ask::Text(hint) => side(ui, &mut |ui| kit::text_field(ui, value, wide * 0.58 - 16.0, hint)),
        Ask::Lines(hint) => {
            title(ui);
            let rows = value.lines().count().clamp(3, 14);
            ui.add(egui::TextEdit::multiline(value).hint_text(hint).font(egui::TextStyle::Monospace).desired_rows(rows).desired_width(wide - 16.0).margin(vec2(8.0, 6.0)).background_color(Color32::from_black_alpha(60))).changed()
        }
    }
}

impl ToolPage for MakerPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if std::mem::take(&mut self.stale) {
            self.made = self.recipe().make(&self.info, &self.values, self.picture.as_ref().map(|p| &p.1), &self.files).map_err(|e| e.to_string());
        }
        car_stage::columns(ui, "maker", |ui, column| match column {
            0 => self.list(ui),
            1 => self.form(ui, shared),
            _ => self.result(ui, shared),
        });
    }

    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        if let Err(e) = self.take(ctx, vec![path]) {
            shared.error(e);
        }
    }

    #[cfg(test)]
    fn demo(&mut self, what: &str) {
        match what.split_once('.') {
            Some((game, at)) => {
                if let Some(t) = TARGETS.iter().find(|t| format!("{:?}", t.0) == game) {
                    self.choose(t.0, at.parse().unwrap_or(0));
                }
            }
            None => self.choose(Target::FiveM, 8),
        }
    }
}
