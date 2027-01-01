//! GTA 6 Clothes, Motion & Sounds: other clothes for the people of the game, new movements and new recordings.
//! Everything goes into the mod that is chosen at the top, and is built together.

use super::{
    engine::{Gta, Runner, Task, finished},
    mod_bar::ModBar,
    mods,
};
use crate::{
    app::Shared,
    car_stage,
    kit::{self, ToolPage},
    stage::Stage,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

/// What a mod changes. Kept beside the mods, because the files are always built from those of the game.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
struct Plans {
    /// Person, then outfit and the piece that goes: what comes
    people: BTreeMap<String, BTreeMap<String, Value>>,
    /// Dictionary, then clip: the change
    motion: BTreeMap<String, BTreeMap<String, Value>>,
    /// Bank and id of a recording: the change
    sounds: BTreeMap<String, Value>,
}

fn plan_file(name: &str) -> PathBuf {
    Path::new(&Gta::now().projects).join("_plans").join(format!("{name}.json"))
}

impl Plans {
    fn load(name: &str) -> Self {
        std::fs::read(plan_file(name)).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }

    fn save(&self, name: &str) -> Result<(), String> {
        let file = plan_file(name);
        std::fs::create_dir_all(file.parent().expect("has one")).map_err(|e| e.to_string())?;
        std::fs::write(&file, serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", file.display()))
    }

    fn count(&self) -> usize {
        self.people.values().chain(self.motion.values()).map(BTreeMap::len).sum::<usize>() + self.sounds.len()
    }

    /// The commands of the engine with their plans
    fn jobs(&self) -> Vec<(&'static str, Value)> {
        let mut out = Vec::new();
        if !self.people.is_empty() {
            let people: Vec<Value> = self.people.iter().map(|(name, all)| json!({"name": name, "changes": all.values().collect::<Vec<_>>()})).collect();
            out.push(("outfit-build", json!({"people": people})));
        }
        out.extend(self.motion.iter().map(|(d, all)| ("anim-build", json!({"dictionary": d, "clips": all.values().collect::<Vec<_>>()}))));
        if !self.sounds.is_empty() {
            out.push(("sound-build", json!({"sounds": self.sounds.values().collect::<Vec<_>>()})));
        }
        out
    }

    fn build(&self, run: &Runner, name: &str) -> Result<Done, String> {
        let now = Gta::now();
        let folder = now.mod_folder(name);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let out = folder.to_string_lossy().into_owned();
        let at = now.work().join(format!("plan-{}.json", std::process::id()));
        std::fs::create_dir_all(now.work()).map_err(|e| e.to_string())?;
        let mut files = 0;
        for (command, plan) in self.jobs() {
            std::fs::write(&at, plan.to_string()).map_err(|e| e.to_string())?;
            run.say(match command { "outfit-build" => "Writing the clothes", "anim-build" => "Writing the movements", _ => "Writing the sounds" });
            let answer = run.core(&[command, "--game", &now.game, "--work", &now.work, "--plan", &at.to_string_lossy(), "--out", &out]);
            let answer = answer.inspect_err(|_| { let _ = std::fs::remove_file(&at); })?;
            files += answer["files"].as_array().map_or(1, Vec::len);
        }
        let _ = std::fs::remove_file(&at);
        mods::package(run, &folder, name)?;
        Ok(Done::Built(format!("{name}: {files} files are built and checked")))
    }
}

enum Done {
    People(Vec<Value>),
    Wardrobe(Value, Value),
    Shown(Box<crate::loader::Loaded>),
    Dictionaries(Value),
    Clips(Value),
    Source(PathBuf, Value),
    Sounds(Vec<Value>),
    Wav(PathBuf),
    Built(String),
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Clothes,
    Motion,
    Sounds,
}

#[derive(Default)]
pub struct MakerPage {
    tab: Tab,
    bar: ModBar,
    /// The mod the plans are of
    of: Option<String>,
    plans: Plans,
    task: Option<Task<Done>>,
    find: String,
    stage: Stage,
    people: Vec<Value>,
    person: String,
    wardrobe: Value,
    closet: Value,
    outfit: usize,
    piece: usize,
    look: String,
    color: Option<[u8; 3]>,
    dictionaries: Value,
    clips: Value,
    clip: usize,
    source: Option<(PathBuf, Value)>,
    animation: usize,
    speed: f32,
    female: bool,
    /// Round, in place, mirrored, backwards
    ways: [bool; 4],
    sounds: Vec<Value>,
    sound: usize,
    file: Option<PathBuf>,
    gain: f32,
    /// Asked for once, so that a failure is not tried again and again
    asked: [bool; 2],
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn rgb(hex: &str) -> Option<[u8; 3]> {
    torqsmith_formats::recipes::color(hex)
}

/// A piece of the closet or of an outfit as the engine wants it
fn worn(kit: &str, model: &str, look: &Value, color: Option<[u8; 3]>) -> Value {
    let mut v = json!({"kit": kit, "item": look["item"], "state": look["state"], "model": model});
    if let Some(c) = color {
        v["colour"] = json!(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]));
    }
    v
}

impl MakerPage {
    fn start(&mut self, ui: &Ui, title: &str, work: impl FnOnce(&Runner) -> Result<Done, String> + Send + 'static) {
        if self.task.is_none() {
            self.task = Some(Task::start(ui.ctx(), title, work));
        }
    }

    fn arrived(&mut self, shared: &mut Shared, done: Result<Done, String>) {
        match done {
            Ok(Done::People(list)) => self.people = list,
            Ok(Done::Wardrobe(wardrobe, closet)) => (self.wardrobe, self.closet, self.outfit, self.piece) = (wardrobe, closet, 0, 0),
            Ok(Done::Shown(model)) => self.stage.show_loaded(*model),
            Ok(Done::Dictionaries(v)) => self.dictionaries = v,
            Ok(Done::Clips(v)) => (self.clips, self.clip, self.speed, self.ways) = (v, 0, 1.0, [false; 4]),
            Ok(Done::Source(path, v)) => (self.source, self.animation) = (Some((path, v)), 0),
            Ok(Done::Sounds(list)) => self.sounds = list,
            Ok(Done::Wav(path)) => (shared.platform.open)(path.as_os_str()),
            Ok(Done::Built(text)) => shared.status = text,
            Err(e) => shared.error(e),
        }
    }

    /// Writes down a change; building comes later.
    fn kept(&mut self, shared: &mut Shared) {
        let Some(name) = &self.of else { return };
        match self.plans.save(name) {
            Ok(()) => shared.status = format!("{} changes are noted for {name}. Press Build when you are done", self.plans.count()),
            Err(e) => shared.error(e),
        }
    }

    // ------------------------------------------------------------ clothes

    fn clothes(&mut self, ui: &mut Ui, shared: &mut Shared, column: usize) {
        match column {
            0 => {
                kit::heading(ui, "People");
                kit::search_field(ui, &mut self.find, "Search");
                let words = self.find.to_lowercase();
                let found: Vec<(String, String, u64)> = self.people.iter().map(|p| (text(p, "name").to_owned(), p["label"].as_str().unwrap_or(text(p, "name")).to_owned(), p["outfits"].as_u64().unwrap_or(0))).filter(|p| p.0.to_lowercase().contains(&words) || p.1.to_lowercase().contains(&words)).collect();
                let mut open = None;
                ScrollArea::vertical().id_salt("people").auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
                    for (name, label, outfits) in &found[range] {
                        if kit::list_row(ui, *name == self.person, label, &format!("{outfits} outfits")).clicked() {
                            open = Some(name.clone());
                        }
                    }
                });
                if let Some(name) = open.filter(|_| self.task.is_none()) {
                    self.person = name.clone();
                    self.stage.clear();
                    self.start(ui, "Opening the wardrobe", move |run| {
                        let now = Gta::now();
                        let wardrobe = run.core(&["outfit-wardrobe", "--game", &now.game, "--work", &now.work, &name])?;
                        let closet = match wardrobe["fit"].as_str() {
                            Some(fit) => run.core(&["outfit-closet", "--game", &now.game, "--work", &now.work, "--fit", fit])?,
                            None => Value::Null,
                        };
                        Ok(Done::Wardrobe(wardrobe, closet))
                    });
                }
            }
            1 => {
                let rect = ui.available_rect_before_wrap();
                if self.stage.view.is_some() {
                    self.stage.show(ui, rect, shared.gpu.as_ref());
                } else {
                    let (title, more) = if self.person.is_empty() { ("Dress the people of the game", "Choose someone on the left. The first time takes some minutes.") } else { ("Press Show", "The person is put together with the clothes you chose.") };
                    theme::empty_state(ui, rect, icon::T_SHIRT, title, more, "Every change goes into your mod, the game itself stays as it is");
                }
            }
            _ => self.dress(ui, shared),
        }
    }

    fn dress(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let outfits = self.wardrobe["outfits"].as_array().cloned().unwrap_or_default();
        let Some(outfit) = outfits.get(self.outfit) else {
            kit::label(ui, "No one is chosen.");
            return;
        };
        ScrollArea::vertical().id_salt("dress").auto_shrink(false).show(ui, |ui| {
            let wide = ui.available_width() - 8.0;
            kit::heading(ui, "Outfit");
            let label = |o: &Value| format!("{}. {}", o["number"].as_u64().unwrap_or(0), text(o, "label"));
            egui::ComboBox::from_id_salt("maker outfit").width(wide).selected_text(label(outfit)).show_ui(ui, |ui| {
                for (k, o) in outfits.iter().enumerate() {
                    if ui.selectable_label(k == self.outfit, label(o)).clicked() {
                        (self.outfit, self.piece) = (k, 0);
                    }
                }
            });
            let changes = self.plans.people.get(&self.person).cloned().unwrap_or_default();
            let key = |p: &Value| format!("{} {}", text(outfit, "id"), text(p, "item"));
            kit::heading(ui, "Pieces");
            let pieces = outfit["pieces"].as_array().cloned().unwrap_or_default();
            for (k, p) in pieces.iter().enumerate() {
                let now = changes.get(&key(p));
                let detail = match now {
                    None => text(p, "slot").to_owned(),
                    Some(c) if c["wear"].is_null() => "Taken off".into(),
                    Some(c) => format!("Now: {}", text(&c["wear"], "model")),
                };
                if kit::list_row(ui, k == self.piece, text(p, "label"), &detail).on_hover_text(text(p, "model")).clicked() {
                    (self.piece, self.look, self.color) = (k, String::new(), None);
                }
            }
            let Some(piece) = pieces.get(self.piece) else { return };
            kit::heading(ui, "Instead of it");
            let garments: Vec<Value> = self.closet["garments"].as_array().into_iter().flatten().filter(|g| g["slot"] == piece["slot"]).cloned().collect();
            let shown = garments.iter().find(|g| text(g, "model") == self.look).map_or("The same piece", |g| text(g, "label")).to_owned();
            egui::ComboBox::from_id_salt("maker garment").width(wide).selected_text(shown).height(360.0).show_ui(ui, |ui| {
                if ui.selectable_label(self.look.is_empty(), "The same piece").clicked() {
                    self.look.clear();
                }
                for g in &garments {
                    if ui.selectable_label(self.look == text(g, "model"), text(g, "label")).on_hover_text(text(g, "model")).clicked() {
                        self.look = text(g, "model").to_owned();
                    }
                }
            });
            let mut own = self.color.is_some();
            ui.horizontal(|ui| {
                if ui.checkbox(&mut own, "Own color").changed() {
                    self.color = own.then(|| rgb(text(piece, "colour")).unwrap_or([128; 3]));
                }
                if let Some(c) = &mut self.color {
                    ui.color_edit_button_srgb(c);
                }
            });
            ui.add_space(6.0);
            let (id, was) = (text(outfit, "id").to_owned(), text(piece, "item").to_owned());
            let mut change = None;
            let size = vec2(wide, 30.0);
            let some = !self.look.is_empty() || self.color.is_some();
            if ui.add_enabled_ui(some, |ui| theme::sized_button(ui, icon::CHECK, "Put it on", Kind::Accent, size)).inner.clicked() {
                let new = match garments.iter().find(|g| text(g, "model") == self.look) {
                    Some(g) => { let look = &g["looks"][0]; worn(text(look, "kit"), &self.look, look, self.color) }
                    None => worn(&self.person, text(piece, "model"), piece, self.color),
                };
                change = Some(Some(json!({"outfit": id, "was": was, "wear": new})));
            }
            if theme::sized_button(ui, icon::X, "Take it off", Kind::Standard, size).clicked() {
                change = Some(Some(json!({"outfit": id, "was": was, "wear": null})));
            }
            if changes.contains_key(&key(piece)) && theme::sized_button(ui, icon::ARROW_COUNTER_CLOCKWISE, "As in the game", Kind::Standard, size).clicked() {
                change = Some(None);
            }
            if let Some(change) = change {
                let all = self.plans.people.entry(self.person.clone()).or_default();
                match change { Some(c) => { all.insert(key(piece), c); } None => { all.remove(&key(piece)); } }
                self.plans.people.retain(|_, c| !c.is_empty());
                self.kept(shared);
            }
            ui.add_space(6.0);
            if ui.add_enabled_ui(self.task.is_none(), |ui| theme::sized_button(ui, icon::EYE, "Show", Kind::Standard, size)).inner.clicked() {
                let changes = self.plans.people.get(&self.person).cloned().unwrap_or_default();
                let pieces: Vec<Value> = pieces.iter().filter_map(|p| match changes.get(&key(p)) {
                    None => Some(worn(&self.person, text(p, "model"), p, None)),
                    Some(c) => Some(c["wear"].clone()).filter(|w| !w.is_null()),
                }).collect();
                let plan = json!({"name": self.person, "outfit": id, "pieces": pieces});
                self.start(ui, "Dressing", move |run| {
                    let now = Gta::now();
                    let at = now.work().join("dressed.json");
                    std::fs::create_dir_all(now.work()).and_then(|()| std::fs::write(&at, plan.to_string())).map_err(|e| e.to_string())?;
                    let answer = run.core(&["outfit-look", "--game", &now.game, "--work", &now.work, "--plan", &at.to_string_lossy()])?;
                    let made = PathBuf::from(answer["glb"].as_str().ok_or("The engine made no model")?);
                    super::load_gltf(&made).map(|m| Done::Shown(Box::new(m)))
                });
            }
        });
    }

    // ------------------------------------------------------------ movements

    fn motion(&mut self, ui: &mut Ui, shared: &mut Shared, column: usize) {
        match column {
            0 => {
                kit::heading(ui, "Find movements");
                let go = kit::search_field(ui, &mut self.find, "dance, walk, sit, phone") & ui.input(|i| i.key_pressed(egui::Key::Enter));
                let wide = vec2(ui.available_width() - 8.0, 30.0);
                if (ui.add_enabled_ui(self.task.is_none(), |ui| theme::sized_button(ui, icon::MAGNIFYING_GLASS, "Search", Kind::Standard, wide)).inner.on_hover_text("The first time takes some minutes").clicked() || go) && self.task.is_none() {
                    let find = self.find.clone();
                    self.start(ui, "Searching the movements", move |run| {
                        let now = Gta::now();
                        run.core(&["anim-dicts", "--game", &now.game, "--work", &now.work, "--find", &find]).map(Done::Dictionaries)
                    });
                }
                let all = self.dictionaries["dictionaries"].as_array().cloned().unwrap_or_default();
                if let Some(n) = self.dictionaries["found"].as_u64() {
                    kit::label(ui, &format!("{n} found"));
                }
                let mut open = None;
                ScrollArea::vertical().id_salt("dictionaries").auto_shrink(false).show_rows(ui, 42.0, all.len(), |ui, range| {
                    for d in &all[range] {
                        let name = text(d, "name");
                        if kit::list_row(ui, name == text(&self.clips, "dictionary"), name.rsplit('@').next().unwrap_or(name), text(d, "clips")).on_hover_text(name).clicked() {
                            open = Some(name.to_owned());
                        }
                    }
                });
                if let Some(name) = open {
                    self.start(ui, "Reading the movements", move |run| {
                        let now = Gta::now();
                        run.core(&["anim-clips", "--game", &now.game, "--work", &now.work, &name]).map(Done::Clips)
                    });
                }
            }
            1 => {
                let clips = self.clips["clips"].as_array().cloned().unwrap_or_default();
                if clips.is_empty() {
                    let rect = ui.available_rect_before_wrap();
                    theme::empty_state(ui, rect, icon::PERSON_SIMPLE_RUN, "New movements for the game", "Search for a movement of the game, then change it or put your own in its place.", "Your own can be .glb or .fbx from Blender, Mixamo and others");
                    return;
                }
                ui.label(strong(text(&self.clips, "dictionary"), 14.0));
                let changed = self.plans.motion.get(text(&self.clips, "dictionary"));
                ScrollArea::vertical().id_salt("clips").auto_shrink(false).show_rows(ui, 42.0, clips.len(), |ui, range| {
                    for k in range {
                        let c = &clips[k];
                        let name = text(c, "name");
                        let note = c["cannotChange"].as_str().map_or(String::new(), |r| format!(", stays as it is: {r}"));
                        let mine = if changed.is_some_and(|m| m.contains_key(name)) { "Changed. " } else { "" };
                        if kit::list_row(ui, k == self.clip, text(c, "label"), &format!("{mine}{:.1} s{note}", c["seconds"].as_f64().unwrap_or(0.0))).on_hover_text(name).clicked() {
                            self.clip = k;
                        }
                    }
                });
            }
            _ => self.move_side(ui, shared),
        }
    }

    fn move_side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(clip) = self.clips["clips"].get(self.clip).cloned() else {
            kit::label(ui, "No movement is chosen.");
            return;
        };
        let name = text(&clip, "name").to_owned();
        ScrollArea::vertical().id_salt("move side").auto_shrink(false).show(ui, |ui| {
            let size = vec2(ui.available_width() - 8.0, 30.0);
            kit::heading(ui, text(&clip, "label"));
            if let Some(why) = clip["cannotChange"].as_str() {
                ui.label(RichText::new(why).size(12.0).color(palette(ui).critical));
                return;
            }
            kit::heading(ui, "Your own in its place");
            if theme::sized_button(ui, icon::FOLDER_OPEN, "Choose .glb or .fbx", Kind::Standard, size).clicked()
                && let Some(p) = kit::pick("Animations", &["glb", "gltf", "fbx"])
            {
                self.source_from(ui.ctx(), p);
            }
            if let Some((path, v)) = &self.source {
                kit::label(ui, &kit::file_name(path));
                for (k, a) in v["animations"].as_array().into_iter().flatten().enumerate() {
                    if kit::list_row(ui, k == self.animation, text(a, "name"), &format!("{:.1} s", a["seconds"].as_f64().unwrap_or(0.0))).clicked() {
                        self.animation = k;
                    }
                }
            }
            if self.source.is_some() && theme::link(ui, "Use the movement of the game", 12.0).clicked() {
                self.source = None;
            }
            kit::heading(ui, "Change");
            if self.speed <= 0.0 { self.speed = 1.0; }
            kit::row(ui, 90.0, "Speed", |ui| ui.add(egui::Slider::new(&mut self.speed, 0.1..=5.0).logarithmic(true)));
            for (on, label) in self.ways.iter_mut().zip(["Goes round without a jump", "Stays in place", "Left and right changed", "Backwards"]) {
                ui.checkbox(on, label);
            }
            ui.checkbox(&mut self.female, "Body of a woman").on_hover_text("Whose body your own movement is fitted to");
            ui.add_space(6.0);
            let dictionary = text(&self.clips, "dictionary").to_owned();
            let have = self.plans.motion.get(&dictionary).is_some_and(|m| m.contains_key(&name));
            let mut done = false;
            if theme::sized_button(ui, icon::CHECK, "Note this change", Kind::Accent, size).clicked() {
                let mut edit = json!({"clip": name, "speed": self.speed, "inPlace": self.ways[1], "mirror": self.ways[2], "reverse": self.ways[3], "female": self.female});
                if self.ways[0] { edit["loopBlend"] = json!(0.25); }
                if let Some((path, _)) = &self.source {
                    edit["import"] = json!({"file": path, "animation": self.animation.to_string(), "female": self.female});
                }
                self.plans.motion.entry(dictionary.clone()).or_default().insert(name.clone(), edit);
                done = true;
            }
            if have && theme::sized_button(ui, icon::ARROW_COUNTER_CLOCKWISE, "As in the game", Kind::Standard, size).clicked() {
                if let Some(m) = self.plans.motion.get_mut(&dictionary) { m.remove(&name); }
                self.plans.motion.retain(|_, m| !m.is_empty());
                done = true;
            }
            if done { self.kept(shared); }
        });
    }

    fn source_from(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.task.is_none() {
            self.task = Some(Task::start(ctx, "Reading the animation", move |run| run.core(&["anim-file", &path.to_string_lossy()]).map(|v| Done::Source(path, v))));
        }
    }

    // ------------------------------------------------------------ sounds

    fn noise(&mut self, ui: &mut Ui, shared: &mut Shared, column: usize) {
        match column {
            0 => {
                kit::heading(ui, "Kinds");
                let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
                for s in &self.sounds {
                    *kinds.entry(text(s, "bank").split('/').next().unwrap_or("").to_owned()).or_default() += 1;
                }
                ScrollArea::vertical().id_salt("banks").auto_shrink(false).show(ui, |ui| {
                    if kit::list_row(ui, self.look.is_empty(), "All", &format!("{} recordings", self.sounds.len())).clicked() {
                        self.look.clear();
                    }
                    for (kind, n) in kinds {
                        if kit::list_row(ui, self.look == kind, &kind, &format!("{n} recordings")).clicked() {
                            self.look = kind;
                        }
                    }
                });
            }
            1 => {
                if self.sounds.is_empty() {
                    let rect = ui.available_rect_before_wrap();
                    theme::empty_state(ui, rect, icon::SPEAKER_HIGH, "New sounds for the game", "Engines, turbos, horns and other recordings of cars, louder, quieter or your own.", "The list is read once, which takes some minutes");
                    return;
                }
                kit::search_field(ui, &mut self.find, "Search by name");
                let words = self.find.to_lowercase();
                let found: Vec<usize> = (0..self.sounds.len()).filter(|k| { let s = &self.sounds[*k]; let bank = text(s, "bank"); (self.look.is_empty() || bank.split('/').next() == Some(&self.look)) && (bank.to_lowercase().contains(&words) || text(s, "name").to_lowercase().contains(&words) || text(s, "id").contains(&words)) }).collect();
                ScrollArea::vertical().id_salt("recordings").auto_shrink(false).show_rows(ui, 42.0, found.len(), |ui, range| {
                    for k in range {
                        let s = &self.sounds[found[k]];
                        let name = s["name"].as_str().map_or_else(|| text(s, "id").to_owned(), |n| n.replace('_', " "));
                        let mine = if self.plans.sounds.contains_key(&format!("{} {}", text(s, "bank"), text(s, "id"))) { "Changed. " } else { "" };
                        if kit::list_row(ui, found[k] == self.sound, &name, &format!("{mine}{}, {:.1} s", text(s, "bank"), s["seconds"].as_f64().unwrap_or(0.0))).clicked() {
                            self.sound = found[k];
                        }
                    }
                });
            }
            _ => self.sound_side(ui, shared),
        }
    }

    fn sound_side(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(s) = self.sounds.get(self.sound).cloned() else {
            kit::label(ui, "No recording is chosen.");
            return;
        };
        let (bank, id) = (text(&s, "bank").to_owned(), text(&s, "id").to_owned());
        let key = format!("{bank} {id}");
        ScrollArea::vertical().id_salt("sound side").auto_shrink(false).show(ui, |ui| {
            let size = vec2(ui.available_width() - 8.0, 30.0);
            kit::heading(ui, &s["name"].as_str().map_or_else(|| id.clone(), |n| n.replace('_', " ")));
            kit::label(ui, &bank);
            if ui.add_enabled_ui(self.task.is_none(), |ui| theme::sized_button(ui, icon::PLAY, "Listen", Kind::Standard, size)).inner.on_hover_text("Opens it in the player of your computer").clicked() {
                let (bank, id) = (bank.clone(), id.clone());
                self.start(ui, "Reading the sound", move |run| {
                    let now = Gta::now();
                    let out = now.work().join("listen").join(format!("{id}.wav"));
                    std::fs::create_dir_all(out.parent().expect("has one")).map_err(|e| e.to_string())?;
                    run.core(&["sound-wav", "--game", &now.game, "--work", &now.work, "--bank", &bank, "--id", &id, "--out", &out.to_string_lossy()]).map(|_| Done::Wav(out))
                });
            }
            if s["canReplace"] != true {
                kit::label(ui, "This recording is stored in a way that cannot be written.");
                return;
            }
            kit::heading(ui, "Your own in its place");
            if theme::sized_button(ui, icon::FOLDER_OPEN, "Choose a sound", Kind::Standard, size).clicked() {
                self.file = kit::pick("Sounds", &["wav", "mp3", "ogg", "flac", "m4a"]).or(self.file.take());
            }
            if let Some(f) = self.file.clone() {
                kit::label(ui, &kit::file_name(&f));
                if theme::link(ui, "Use the sound of the game", 12.0).clicked() {
                    self.file = None;
                }
            }
            kit::heading(ui, "Louder or quieter");
            ui.add(egui::Slider::new(&mut self.gain, -60.0..=12.0).suffix(" dB").step_by(0.5));
            kit::label(ui, "0 is as loud as in the game, -60 is silent.");
            ui.add_space(6.0);
            let mut done = false;
            if ui.add_enabled_ui(self.file.is_some() || self.gain != 0.0, |ui| theme::sized_button(ui, icon::CHECK, "Note this change", Kind::Accent, size)).inner.clicked() {
                let mut change = json!({"bank": bank, "id": id, "file": self.file, "gain": self.gain});
                // an engine recording keeps the speeds of the game's own
                for (to, from) in [("rpmFrom", "rpmFrom"), ("rpmTo", "rpmTo")] {
                    if !s[from].is_null() { change[to] = s[from].clone(); }
                }
                self.plans.sounds.insert(key.clone(), change);
                done = true;
            }
            if self.plans.sounds.contains_key(&key) && theme::sized_button(ui, icon::ARROW_COUNTER_CLOCKWISE, "As in the game", Kind::Standard, size).clicked() {
                self.plans.sounds.remove(&key);
                done = true;
            }
            if done { self.kept(shared); }
        });
    }
}

impl ToolPage for MakerPage {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        if ["glb", "gltf", "fbx"].iter().any(|e| kit::has_extension(&path, e)) {
            self.tab = Tab::Motion;
            self.source_from(ctx, path);
        } else {
            (self.tab, self.file) = (Tab::Sounds, Some(path));
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(done) = finished(ui.ctx(), &mut self.task) {
            self.arrived(shared, done);
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            if !super::ready(ui, shared) {
                return;
            }
            let now = Gta::now();
            if self.of.as_ref() != Some(&now.edit_mod) {
                self.plans = Plans::load(&now.edit_mod);
                self.of = Some(now.edit_mod.clone());
            }
            self.bar.show(ui, shared, false);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (tab, symbol, name) in [(Tab::Clothes, icon::T_SHIRT, "Clothes"), (Tab::Motion, icon::PERSON_SIMPLE_RUN, "Movements"), (Tab::Sounds, icon::SPEAKER_HIGH, "Sounds")] {
                    if theme::button(ui, symbol, name, if self.tab == tab { Kind::Accent } else { Kind::Ghost }).clicked() && self.tab != tab {
                        (self.tab, self.find, self.look) = (tab, String::new(), String::new());
                    }
                }
                let n = self.plans.count();
                if kit::command(ui, icon::HAMMER, &format!("Build {n} changes"), "Makes the files from those of your game and checks the mod", n > 0 && self.task.is_none()) {
                    let (plans, name) = (self.plans.clone(), now.edit_mod.clone());
                    self.start(ui, "Building", move |run| plans.build(run, &name));
                }
                if let Some(task) = &self.task {
                    super::working(ui, task);
                }
            });
            ui.add_space(6.0);
            if self.task.is_none() && self.tab == Tab::Clothes && !self.asked[0] {
                self.asked[0] = true;
                self.start(ui, "Reading who wears what. The first time takes some minutes", |run| {
                    let now = Gta::now();
                    run.core(&["outfit-characters", "--game", &now.game, "--work", &now.work]).map(|v| Done::People(v["characters"].as_array().cloned().unwrap_or_default()))
                });
            }
            if self.task.is_none() && self.tab == Tab::Sounds && !self.asked[1] {
                self.asked[1] = true;
                self.start(ui, "Reading the sounds", |run| {
                    let now = Gta::now();
                    run.core(&["sound-index", "--game", &now.game, "--work", &now.work]).map(|v| Done::Sounds(v["recordings"].as_array().cloned().unwrap_or_default()))
                });
            }
            car_stage::columns(ui, "gta-maker", |ui, column| match self.tab {
                Tab::Clothes => self.clothes(ui, shared, column),
                Tab::Motion => self.motion(ui, shared, column),
                Tab::Sounds => self.noise(ui, shared, column),
            });
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        self.asked = [true; 2];
        self.task = None;
        self.people = ["Jason", "Lucia"].map(|n| json!({"name": n, "label": n, "outfits": 12})).to_vec();
        self.person = "Jason".into();
        self.wardrobe = json!({"fit": "x", "outfits": [{"id": "0000000a", "number": 1, "label": "Shirt, Jeans", "pieces": [
            {"item": "01", "state": "00", "slot": "top", "model": "m_shirt_plain", "label": "Shirt", "colour": "#aa3322"}, {"item": "02", "state": "00", "slot": "bottom", "model": "m_jeans", "label": "Jeans"}]}]});
        self.closet = json!({"garments": [{"slot": "top", "label": "Jacket", "model": "m_jacket", "looks": [{"kit": "Lucia", "item": "09", "state": "00"}]}]});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_are_what_the_engine_reads() {
        let mut p = Plans::default();
        p.people.entry("Jason".into()).or_default().insert("a 01".into(), json!({"outfit": "a", "was": "01", "wear": worn("Lucia", "m_jacket", &json!({"item": "09", "state": "00"}), Some([255, 0, 16]))}));
        p.motion.entry("dance@x".into()).or_default().insert("idle".into(), json!({"clip": "idle", "speed": 2.0}));
        p.sounds.insert("b 1".into(), json!({"bank": "b", "id": "1", "file": null, "gain": -3.0}));
        let jobs = p.jobs();
        assert_eq!(jobs.iter().map(|j| j.0).collect::<Vec<_>>(), ["outfit-build", "anim-build", "sound-build"]);
        assert!(jobs[0].1["people"][0]["changes"][0]["wear"]["colour"] == "#ff0010" && p.count() == 3);
        // the engine's own types take them
        torqsmith_gta6::plans_read(&jobs.iter().map(|j| (j.0, j.1.to_string())).collect::<Vec<_>>()).unwrap();
        assert_eq!(serde_json::from_str::<Plans>(&serde_json::to_string(&p).unwrap()).unwrap(), p);
    }
}
