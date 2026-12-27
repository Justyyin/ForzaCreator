//! Character Browser: people and animals of the game, dressed as in the game or by hand.

use super::engine::{Gta, Task, finished};
use crate::{
    app::Shared,
    car_stage,
    data::Page,
    kit::{self, ToolPage},
    stage::Stage,
    theme::{self, Kind, palette, strong},
    view::SCENES,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use serde::Deserialize;
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Clone, Default, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
struct Character {
    name: String,
    kind: String,
    parts: usize,
    display: Option<String>,
    outfits: usize,
    uncertain: bool,
}

impl Character {
    fn title(&self) -> &str {
        match self.name.as_str() {
            "player_story000_00" => "Lucia",
            "player_story000_01" => "Jason",
            _ => self.display.as_deref().filter(|d| !d.trim().is_empty()).unwrap_or(&self.name),
        }
    }

    fn detail(&self) -> String {
        let kind = match self.kind.as_str() {
            "character" => "Character",
            "animal" => "Animal",
            "model" => "Ped model",
            other => other,
        };
        let mut text = kind.to_owned();
        if self.title() != self.name {
            text = format!("{}  ·  {text}", self.name);
        }
        if self.parts > 0 {
            text += &format!("  ·  {} parts", self.parts);
        }
        if self.outfits > 0 {
            text += &format!("  ·  {} outfits", self.outfits);
        }
        if self.uncertain {
            text += "  ·  name uncertain";
        }
        text
    }
}

#[derive(Clone, Default, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
struct Part {
    offset: u64,
    name: String,
    group: String,
    label: String,
    default: bool,
}

#[derive(Clone, Default, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
struct Outfit {
    label: String,
    parts: Vec<u64>,
}

#[derive(Clone, Default, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
struct Wardrobe {
    parts: Vec<Part>,
    outfits: Vec<Outfit>,
    outfits_note: Option<String>,
}

impl Wardrobe {
    fn groups(&self) -> Vec<&str> {
        let mut all: Vec<&str> = Vec::new();
        self.parts.iter().for_each(|p| if !all.contains(&p.group.as_str()) { all.push(&p.group) });
        all
    }

    /// What is worn: outfit 0 are the own parts, the others follow the list. An outfit that says nothing about hair leaves the hair.
    fn worn(&self, outfit: usize) -> BTreeSet<u64> {
        let own = |p: &&Part| p.default;
        let Some(look) = outfit.checked_sub(1).and_then(|i| self.outfits.get(i)) else { return self.parts.iter().filter(own).map(|p| p.offset).collect() };
        let mut worn: BTreeSet<u64> = self.parts.iter().map(|p| p.offset).filter(|o| look.parts.contains(o)).collect();
        for group in self.groups().into_iter().filter(|g| ["hair", "beard"].contains(&g.to_lowercase().as_str())) {
            let mut of = self.parts.iter().filter(|p| p.group == group);
            if !of.clone().any(|p| worn.contains(&p.offset)) {
                worn.extend(of.find(own).map(|p| p.offset));
            }
        }
        worn
    }
}

enum Done {
    List(Vec<Character>),
    Wardrobe(Wardrobe),
    Shown(Box<crate::loader::Loaded>, PathBuf),
    Exported(PathBuf),
}

pub struct CharacterPage {
    all: Vec<Character>,
    listed: String,
    search: String,
    kind: String,
    current: Option<Character>,
    wardrobe: Wardrobe,
    outfit: usize,
    worn: BTreeSet<u64>,
    hair: bool,
    task: Option<Task<Done>>,
    stage: Stage,
    shown: Option<PathBuf>,
}

impl Default for CharacterPage {
    fn default() -> Self {
        let mut stage = Stage::default();
        stage.options.single_color = false;
        stage.options.choose_scene(SCENES.iter().position(|s| s.0 == "Studio").unwrap_or(0));
        Self { all: Vec::new(), listed: String::new(), search: String::new(), kind: "character".into(), current: None, wardrobe: Wardrobe::default(), outfit: 0, worn: BTreeSet::new(), hair: true, task: None, stage, shown: None }
    }
}

impl ToolPage for CharacterPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, _path: PathBuf) {}

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = finished(ui.ctx(), &mut self.task) {
            match result {
                Ok(Done::List(all)) => self.all = all,
                Ok(Done::Wardrobe(wardrobe)) => {
                    self.wardrobe = wardrobe;
                    // The first outfit is a whole look; the own parts are often just the head.
                    self.outfit = usize::from(!self.wardrobe.outfits.is_empty());
                    self.worn = self.wardrobe.worn(self.outfit);
                    self.assemble(ui.ctx(), None);
                }
                Ok(Done::Shown(loaded, path)) => {
                    let same = self.shown.as_ref().is_some_and(|s| s.parent() == path.parent() && s.file_name() == path.file_name());
                    self.stage.show_loaded(*loaded);
                    if same {
                        self.stage.keep_camera();
                    }
                    self.shown = Some(path);
                }
                Ok(Done::Exported(path)) => shared.saved(&path),
                Err(e) => shared.error(e),
            }
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            if !super::ready(ui, shared) {
                return;
            }
            let game = Gta::now().game;
            if self.listed != game && self.task.is_none() {
                self.listed = game;
                self.list(ui.ctx());
            }
            car_stage::columns(ui, "gta-characters", |ui, column| match column {
                0 => self.choose(ui),
                1 => self.middle(ui, shared),
                _ => self.side(ui, shared),
            });
        });
    }
}

impl CharacterPage {
    fn list(&mut self, ctx: &egui::Context) {
        self.task = Some(Task::start(ctx, "Reading the characters. The first time takes a few minutes", |run| {
            let now = Gta::now();
            let answer = run.core(&["characters", "--game", &now.game, "--work", &now.work])?;
            let list = answer.get("characters").cloned().unwrap_or(answer);
            serde_json::from_value(list).map(Done::List).map_err(|e| format!("The list of characters could not be read: {e}"))
        }));
    }

    fn choose(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(strong("Characters", 14.0));
            if kit::command(ui, icon::ARROWS_CLOCKWISE, "", "Read the list again", self.task.is_none()) {
                self.list(ui.ctx());
            }
        });
        kit::search_field(ui, &mut self.search, "Search characters");
        theme::combo(ui, "gta-kind", ui.available_width(), &mut self.kind, &[("character", "Characters"), ("model", "Ped models"), ("animal", "Animals"), ("all", "All")]);
        let words = self.search.trim().to_lowercase();
        let fits = |c: &&Character| (self.kind == "all" || c.kind == self.kind) && (c.name.to_lowercase().contains(&words) || c.title().to_lowercase().contains(&words));
        let found: Vec<&Character> = self.all.iter().filter(fits).collect();
        ui.label(RichText::new(format!("{} of {}", found.len(), self.all.len())).size(11.0).color(palette(ui).secondary));
        let mut chosen = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
            for character in &found[range] {
                let now = self.current.as_ref().is_some_and(|c| c.name == character.name);
                if kit::list_row(ui, now, character.title(), &character.detail()).clicked() && !now {
                    chosen = Some((*character).clone());
                }
            }
        });
        if let Some(character) = chosen {
            let name = character.name.clone();
            self.current = Some(character);
            self.wardrobe = Wardrobe::default();
            self.task = Some(Task::start(ui.ctx(), "Reading the parts", move |run| {
                let now = Gta::now();
                let answer = run.core(&["character-parts", "--game", &now.game, "--work", &now.work, &name])?;
                serde_json::from_value(answer).map(Done::Wardrobe).map_err(|e| format!("The parts could not be read: {e}"))
            }));
        }
    }

    fn assemble(&mut self, ctx: &egui::Context, save: Option<PathBuf>) {
        let Some(character) = &self.current else { return };
        let name = character.name.clone();
        let parts: Vec<String> = self.worn.iter().map(u64::to_string).collect();
        let (parts, outfit, hair) = (parts.join(","), self.outfit.saturating_sub(1).to_string(), self.hair);
        self.task = Some(Task::start(ctx, &format!("Assembling {}", character.title()), move |run| {
            let now = Gta::now();
            let mut arguments = vec!["character-glb", "--game", &now.game, "--work", &now.work, &name, "--outfit", &outfit];
            if !parts.is_empty() {
                arguments.extend(["--parts", &parts]);
            }
            if !hair {
                arguments.push("--no-hair");
            }
            let answer = run.core(&arguments)?;
            let made = PathBuf::from(answer["glb"].as_str().ok_or("The engine made no model")?);
            match save {
                Some(target) => {
                    kit::write_file(&target, &std::fs::read(&made).map_err(|e| e.to_string())?)?;
                    Ok(Done::Exported(target))
                }
                None => {
                    run.say("Opening the model");
                    Ok(Done::Shown(Box::new(super::load_gltf(&made)?), made))
                }
            }
        }));
    }

    fn middle(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(task) = &self.task {
            super::working(ui, task);
        }
        let rect = ui.available_rect_before_wrap();
        if self.stage.view.is_none() {
            theme::empty_state(ui, rect, icon::USER, "Pick a character", "People and animals are shown here with their outfits.", "The first look takes a few minutes, because the colors lie in several archives.");
        } else {
            self.stage.show(ui, rect, shared.gpu.as_ref());
        }
    }

    fn side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(character) = self.current.clone() else {
            ui.label(RichText::new("No character chosen").color(palette(ui).secondary));
            return;
        };
        let free = self.task.is_none();
        ui.label(strong(character.title(), 16.0));
        ui.label(RichText::new(character.detail()).size(11.0).color(palette(ui).secondary));
        let mut changed = false;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            kit::heading(ui, "Outfit");
            let name = |i: usize| match i.checked_sub(1).and_then(|i| self.wardrobe.outfits.get(i)) {
                Some(o) => format!("{i}. {}", o.label),
                None => "Own parts only".into(),
            };
            let before = self.outfit;
            let mut outfit = self.outfit;
            egui::ComboBox::from_id_salt("gta-outfit").width(ui.available_width()).selected_text(name(outfit)).show_ui(ui, |ui| {
                for i in 0..=self.wardrobe.outfits.len() {
                    ui.selectable_value(&mut outfit, i, name(i));
                }
            });
            if outfit != before && free {
                self.outfit = outfit;
                self.worn = self.wardrobe.worn(outfit);
                changed = true;
            }
            if let Some(note) = &self.wardrobe.outfits_note {
                ui.label(RichText::new(note).size(11.0).color(palette(ui).secondary));
            }
            changed |= ui.checkbox(&mut self.hair, "Hair").changed();
            kit::heading(ui, "Parts");
            for group in self.wardrobe.groups() {
                let choices: Vec<&Part> = self.wardrobe.parts.iter().filter(|p| p.group == group).collect();
                let label = |p: &Part| if p.label.trim().is_empty() { p.name.clone() } else { p.label.clone() };
                let on: Vec<&&Part> = choices.iter().filter(|p| self.worn.contains(&p.offset)).collect();
                let shown = match on.as_slice() {
                    [] => "None".into(),
                    [one] => label(one),
                    [first, rest @ ..] => format!("{} and {} more", label(first), rest.len()),
                };
                kit::label(ui, group);
                let mut new: Option<Option<u64>> = None;
                egui::ComboBox::from_id_salt(("gta-part", group)).width(ui.available_width()).selected_text(shown).show_ui(ui, |ui| {
                    if ui.selectable_label(on.is_empty(), "None").clicked() {
                        new = Some(None);
                    }
                    for part in &choices {
                        if ui.selectable_label(self.worn.contains(&part.offset), label(part)).on_hover_text(&part.name).clicked() {
                            new = Some(Some(part.offset));
                        }
                    }
                });
                if let Some(new) = new.filter(|_| free) {
                    choices.iter().for_each(|p| {
                        self.worn.remove(&p.offset);
                    });
                    self.worn.extend(new);
                    changed = true;
                }
            }
            ui.add_space(8.0);
            let width = vec2(ui.available_width(), 30.0);
            ui.add_enabled_ui(free && self.shown.is_some(), |ui| {
                if theme::sized_button(ui, icon::CUBE, "Open in the 3D viewer", Kind::Accent, width).clicked()
                    && let Some(path) = self.shown.clone()
                {
                    shared.open_in(Page::GtaViewer, path);
                }
            });
            ui.add_enabled_ui(free, |ui| {
                if theme::sized_button(ui, icon::EXPORT, "Export GLB", Kind::Standard, width).on_hover_text("With bones and textures, for Blender").clicked()
                    && let Some(path) = kit::pick_save(&format!("{}.glb", character.name), "glTF", "glb")
                {
                    self.assemble(ui.ctx(), Some(path));
                }
            });
        });
        if changed && free {
            self.assemble(ui.ctx(), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outfit_without_hair_keeps_the_own() {
        let part = |offset, group: &str, default| Part { offset, group: group.into(), default, ..Part::default() };
        let wardrobe = Wardrobe {
            parts: vec![part(1, "hair", true), part(2, "top", true), part(3, "top", false), part(4, "head", true)],
            outfits: vec![Outfit { label: "Beach".into(), parts: vec![3, 4, 99] }],
            outfits_note: None,
        };
        assert_eq!(wardrobe.worn(0), BTreeSet::from([1, 2, 4]));
        assert_eq!(wardrobe.worn(1), BTreeSet::from([1, 3, 4]));
    }
}
