//! Game Tuner: the game on this computer, changed with sliders. Effects, cameras, menus, intro and sounds, for every game.

use crate::{
    app::Shared,
    journal,
    kit::{self, Job, ToolPage},
    store,
    studio::ac::picture,
    swatch_page,
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Color32, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}},
};
use torqsmith_formats::{
    codec::Guid,
    soundbank::{self, Bank, KINDS, Kind as Noise},
    tune::{Camera, GROUPS, Group, PRESETS, Sheet, Skin},
    tuner::{self, At, Found, Profile, Title, What},
    vorbis::{self, Setups},
};

mod more;
mod preview;
mod spots;

/// In front of files that are not in the folder of the game
const OWN: &str = "Your settings/";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Effects,
    Camera,
    Lamps,
    Particles,
    Sky,
    Menu,
    Sounds,
    Values,
    Files,
    Install,
}

/// A bank or a single sound file
struct Noises {
    found: Found,
    /// `None` for WAV and Ogg
    bank: Option<Bank>,
    sounds: Vec<(String, Noise, f32)>,
}

impl Noises {
    /// Whether a sound can also be louder or quieter
    fn can(&self, sound: usize, setups: &Setups) -> bool {
        match &self.bank {
            Some(b) => b.can_change(sound, setups),
            None => [".wav", ".ogg"].iter().any(|e| self.found.path.to_lowercase().ends_with(e)),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
enum Intro {
    #[default]
    Keep,
    Skip,
    Mine(PathBuf),
}

enum Done {
    Searched(PathBuf, Vec<Found>, Vec<(Found, Sheet)>, Vec<String>, Box<more::Extra>),
    Opened(Vec<(Found, Sheet)>, Vec<String>),
    Sounds(Vec<Noises>, usize, Setups),
    Made(PathBuf, Vec<String>),
    /// How many files, what changed, and what else there is to know
    Installed(usize, Vec<String>, String),
    Undone(usize),
}

/// What was put into a game, so that it can be taken out again
#[derive(Serialize, Deserialize, Default)]
struct Installed {
    /// Written files, each with the copy of what was there before
    files: Vec<(PathBuf, Option<PathBuf>)>,
    /// Videos that got another name: now, before
    renamed: Vec<(PathBuf, PathBuf)>,
    /// Folders that were not there before
    #[serde(default)]
    made: Vec<PathBuf>,
}

pub struct GameTuner {
    profile: &'static Profile,
    tab: Tab,
    root: Option<PathBuf>,
    found: Vec<Found>,
    sheets: Vec<(Found, Sheet)>,
    problems: Vec<String>,
    factors: BTreeMap<Group, f64>,
    /// Groups with the number of values and files that have them
    counts: BTreeMap<Group, (usize, usize)>,
    camera: Camera,
    skin: Skin,
    noises: Vec<Noises>,
    /// How loud each kind is; 1 as it is, 0 silent
    volumes: BTreeMap<Noise, f32>,
    /// Single sounds that are not as their kind: bank and number
    single: BTreeMap<(usize, usize), f32>,
    /// What the Vorbis sounds of the game are made with, from its programs
    setups: Setups,
    intros: BTreeMap<String, Intro>,
    pictures: BTreeMap<String, PathBuf>,
    shown: Option<(String, egui::TextureHandle)>,
    search: String,
    group: Option<Group>,
    only_changed: bool,
    name: String,
    job: Option<Job<Result<Done, String>>>,
    seen: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    more: more::More,
    /// What happened in the folder of the game
    told: String,
    preview: preview::Preview,
    /// Before and after are shown
    compare: bool,
}

fn symbol(g: Group) -> &'static str {
    match g {
        Group::Rain => icon::CLOUD_RAIN,
        Group::Drops => icon::DROP,
        Group::WaterStay => icon::TIMER,
        Group::Splash => icon::DROP_HALF_BOTTOM,
        Group::SnowDepth => icon::MOUNTAINS,
        Group::Snow => icon::SNOWFLAKE,
        Group::SnowSpray => icon::CLOUD_SNOW,
        Group::Water => icon::WAVES,
        Group::Fog => icon::CLOUD_FOG,
        Group::Lightning => icon::CLOUD_LIGHTNING,
        Group::Wind => icon::WIND,
        Group::Light => icon::SUN,
        Group::Headlights => icon::HEADLIGHTS,
        Group::Colors => icon::PALETTE,
        Group::Fov => icon::FRAME_CORNERS,
        Group::Camera => icon::VIDEO_CAMERA,
        Group::Shake => icon::VIBRATE,
        Group::TireSmoke => icon::TIRE,
        Group::Dirt => icon::CAR_PROFILE,
        Group::DirtSpray => icon::MOUNTAINS,
        Group::Smoke => icon::SPARKLE,
        Group::Backfire => icon::FIRE,
        Group::ExhaustSmoke => icon::CLOUD,
        Group::BrakeHeat => icon::THERMOMETER_HOT,
        Group::WheelBlur => icon::CIRCLE_DASHED,
        Group::Animation => icon::FILM_STRIP,
        Group::Damage => icon::WARNING,
        Group::Traffic => icon::TRAFFIC_SIGNAL,
        Group::Loot => icon::TREASURE_CHEST,
        Group::Grip => icon::PATH,
        Group::Drive => icon::ENGINE,
        Group::TurboSound => icon::FAN,
        Group::Whine => icon::GEAR_SIX,
        Group::BackfireSound => icon::SPEAKER_HIFI,
        Group::EngineSound => icon::SPEAKER_HIGH,
        Group::Sound => icon::SPEAKER_SIMPLE_HIGH,
        Group::Menu => icon::SQUARES_FOUR,
        Group::MenuSpeed => icon::FAST_FORWARD,
        Group::Hud => icon::GAUGE,
        Group::Other => icon::SLIDERS_HORIZONTAL,
    }
}

/// Small text that wraps
fn note(ui: &mut Ui, text: &str) {
    let color = palette(ui).secondary;
    ui.label(RichText::new(text).size(12.0).color(color));
}

/// Text in a column of its own, cut off at its end
fn cell(ui: &mut Ui, width: f32, text: RichText) -> egui::Response {
    ui.allocate_ui_with_layout(vec2(width, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}

/// A slider with its value as a button that puts it back. Returns true after a change.
fn slider(ui: &mut Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>, normal: f64, show: impl Fn(f64) -> String) -> bool {
    let before = *value;
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 70.0).max(60.0);
        ui.add(egui::Slider::new(value, range).show_value(false));
        let text = RichText::new(show(*value)).size(12.0).strong();
        if ui.add(egui::Button::new(text).frame(false).min_size(vec2(56.0, 20.0))).on_hover_text("Put it back").clicked() {
            *value = normal;
        }
    });
    *value != before
}

fn times(v: f64) -> String {
    if v == 0.0 { "off".into() } else { format!("{v:.2} x") }
}

/// `base` is the folder of this app for its own files.
fn record(base: &Path, title: Title) -> PathBuf {
    base.join(format!("tuner-{title:?}.json"))
}

/// Looks in the programs of a game for what its Vorbis sounds are made with.
fn setups(root: Option<&Path>, noises: &[Noises], stop: &AtomicBool) -> Setups {
    let wanted: BTreeSet<u32> = noises.iter().filter_map(|n| n.bank.as_ref()).flat_map(|b| b.sounds.iter().map(|s| s.setup)).filter(|s| *s != 0).collect();
    let mut out = Setups::new();
    let mut folders: Vec<(PathBuf, u32)> = root.filter(|r| !r.as_os_str().is_empty()).map(|r| (r.to_owned(), 0)).into_iter().collect();
    while let Some((folder, deep)) = folders.pop() {
        for path in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()) {
            if out.len() >= wanted.len() || stop.load(Ordering::Relaxed) {
                return out;
            }
            if path.is_dir() && !path.is_symlink() {
                if deep < 3 {
                    folders.push((path, deep + 1));
                }
            } else if ["exe", "dll", "so", "dylib"].iter().any(|e| kit::has_extension(&path, e))
                && path.metadata().is_ok_and(|m| m.len() < 800 << 20)
                && let Ok(data) = std::fs::read(&path)
            {
                vorbis::find(&data, &wanted, &mut out);
            }
        }
    }
    out
}

fn open_sounds(found: &[Found], seen: &AtomicUsize, stop: &AtomicBool) -> (Vec<Noises>, usize) {
    let (mut out, mut without) = (Vec::new(), 0);
    for f in found.iter().filter(|f| f.what == What::Sound) {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        seen.fetch_add(1, Ordering::Relaxed);
        if !f.path.to_lowercase().ends_with(".bank") {
            let kind = soundbank::kind_of(f.file().rsplit_once('.').map_or(f.file(), |n| n.0), f.path.rsplit_once('/').map_or("", |n| n.0));
            out.push(Noises { sounds: vec![(f.file().to_owned(), kind, 0.0)], bank: None, found: f.clone() });
            continue;
        }
        let bank = match &f.at {
            At::File(path) => Bank::open(path),
            At::Inside(..) => f.at.read().and_then(|d| Bank::read(&mut std::io::Cursor::new(&d), d.len() as u64)),
        };
        match bank {
            Ok(bank) if bank.can().is_ok() => out.push(Noises { sounds: bank.sounds.iter().map(|s| (s.name.clone(), soundbank::kind_of(&s.name, f.file()), s.seconds())).collect(), bank: Some(bank), found: f.clone() }),
            _ => without += 1,
        }
    }
    (out, without)
}

/// A picture in the form of the file it takes the place of
fn replaced(target: &str, original: &[u8], source: &Path) -> Result<Vec<u8>, String> {
    let end = |n: &str| n.rsplit('.').next().unwrap_or("").to_lowercase();
    let (to, from) = (end(target), end(&kit::file_name(source)));
    let data = || std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()));
    if to == from || (to == "jpeg" && from == "jpg") || (to == "jpg" && from == "jpeg") {
        return data();
    }
    let image = || picture(&kit::file_name(source), &data()?).ok_or_else(|| format!("{} is no picture this app can read", source.display()));
    match to.as_str() {
        // The new one keeps the format and the number of the old one, which the game looks for.
        "swatchbin" => {
            let old = torqsmith_formats::texture::Texture::parse(original).map_err(|e| format!("{target}: {e}"))?;
            let guid = old.details.as_ref().and_then(|d| Guid::parse(&d.guid)).unwrap_or_else(Guid::random);
            swatch_page::picture_to_swatchbin(source, Some(old.format), old.mips > 1, guid).map(|d| d.0)
        }
        "dds" => torqsmith_formats::games::dds_of(&image()?).map_err(|e| e.to_string()),
        "png" => image()?.to_png().map_err(|e| e.to_string()),
        "jpg" | "jpeg" => super::page::jpeg(&image()?).ok_or_else(|| "The picture could not be written".into()),
        other => Err(format!("A .{other} can only be replaced by another .{other}")),
    }
}

impl GameTuner {
    pub fn new(title: Title) -> Self {
        let profile = title.profile();
        Self {
            profile,
            tab: Tab::Effects,
            root: None,
            found: Vec::new(),
            sheets: Vec::new(),
            problems: Vec::new(),
            factors: BTreeMap::new(),
            counts: BTreeMap::new(),
            camera: Camera::default(),
            skin: Skin::default(),
            noises: Vec::new(),
            volumes: BTreeMap::new(),
            single: BTreeMap::new(),
            setups: Setups::new(),
            intros: BTreeMap::new(),
            pictures: BTreeMap::new(),
            shown: None,
            search: String::new(),
            group: None,
            only_changed: false,
            name: "My tuning".into(),
            job: None,
            seen: Arc::default(),
            stop: Arc::default(),
            more: more::More::default(),
            told: String::new(),
            preview: preview::Preview::default(),
            compare: true,
        }
    }

    // -------------------------------------------------------- reading

    /// The folder of the game, or `None` when it is nowhere to be found
    fn detect(&self, shared: &Shared) -> Option<PathBuf> {
        if self.profile.title == Title::Forza
            && let Some((_, path)) = shared.settings.connected_game()
        {
            return Some(path);
        }
        store::places(self.profile.folders).into_iter().find(|p| self.profile.is_game(p))
    }

    fn start(&mut self, ctx: &egui::Context, root: PathBuf) {
        let (profile, seen, stop) = (self.profile, self.seen.clone(), self.stop.clone());
        seen.store(0, Ordering::Relaxed);
        stop.store(false, Ordering::Relaxed);
        self.job = Some(Job::start(ctx, move || {
            let mut go = |n| {
                seen.store(n, Ordering::Relaxed);
                !stop.load(Ordering::Relaxed)
            };
            let mut found = tuner::search(profile, &root, &mut go);
            // Settings in the user folder belong to the game as well.
            if profile.is_game(&root) {
                for folder in store::user_places().iter().flat_map(|p| profile.own.iter().map(move |o| p.join(o))).filter(|p| p.is_dir() && !p.starts_with(&root) && !root.starts_with(p)) {
                    found.extend(tuner::search(profile, &folder, &mut go).into_iter().filter(|f| f.what == What::Values && matches!(f.at, At::File(_))).map(|f| Found { path: format!("{OWN}{}", f.path), ..f }));
                }
            }
            let mut found = originals(found, &store::folder(), profile.title);
            if profile.title == Title::Forza {
                found = tuner::in_use(found);
            }
            let mut wanted: Vec<Found> = found.iter().filter(|f| f.wanted()).cloned().collect();
            // Known files come first; the rest as far as there is room.
            let mut size = 0;
            wanted.retain(|f| {
                size += f.size;
                size < 160 << 20
            });
            wanted.truncate(3000);
            let (sheets, problems) = tuner::open(&wanted);
            let extra = more::read(&found, &stop);
            Ok(Done::Searched(root, found, sheets, problems, Box::new(extra)))
        }));
    }

    fn open_files(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let profile = self.profile;
        self.job = Some(Job::start(ctx, move || {
            let (mut all, mut wanted) = (Vec::new(), Vec::new());
            for p in paths {
                let archive = ["zip", "scs", "jar"].iter().any(|e| kit::has_extension(&p, e));
                if p.is_dir() || archive {
                    let found = tuner::search(profile, &p, &mut |_| true);
                    // An archive that was opened on its own is the whole place.
                    let found: Vec<Found> = found.into_iter().map(|f| Found { path: f.path.trim_start_matches('/').to_owned(), ..f }).collect();
                    wanted.extend(found.iter().filter(|f| matches!(f.what, What::Values | What::Menu) && f.size < 8 << 20).take(3000).cloned());
                    all.extend(found);
                } else {
                    let text = p.to_string_lossy().replace('\\', "/");
                    let size = p.metadata().map_or(0, |m| m.len());
                    let what = tuner::what(&text).unwrap_or(What::Values);
                    // The place in the game is in the path, when the file comes from there.
                    let path = profile.place(&text, None);
                    let path = if path == text { kit::file_name(&p) } else { path };
                    let f = Found { about: profile.about(&text), group: torqsmith_formats::tune::group_of(&kit::file_name(&p)), path, at: At::File(p), size, what };
                    if matches!(f.what, What::Values | What::Menu) {
                        wanted.push(f.clone());
                    }
                    all.push(f);
                }
            }
            let (sheets, problems) = tuner::open(&wanted);
            let extra = more::read(&all, &AtomicBool::new(false));
            Ok(Done::Searched(PathBuf::new(), all, sheets, problems, Box::new(extra)))
        }));
    }

    fn take(&mut self, done: Done, shared: &mut Shared) {
        match done {
            Done::Searched(root, found, sheets, problems, extra) => {
                if root.as_os_str().is_empty() {
                    // Files that were added take the place of the same ones.
                    self.found.retain(|f| !found.iter().any(|n| n.path == f.path));
                    self.sheets.retain(|s| !sheets.iter().any(|n| n.0.path == s.0.path));
                    self.found.extend(found);
                    self.sheets.extend(sheets);
                    self.more.extra.join(*extra);
                } else {
                    self.more = more::More { extra: *extra, ..more::More::default() };
                    (self.root, self.found, self.sheets) = (Some(root), found, sheets);
                    (self.noises, self.single) = (Vec::new(), BTreeMap::new());
                    self.intros.clear();
                }
                self.problems = problems;
                self.problems.append(&mut self.more.extra.problems);
                shared.status = format!("{} files found, {} opened", self.found.len(), self.sheets.len());
                self.count();
                self.apply();
            }
            Done::Opened(sheets, problems) => {
                self.sheets.retain(|s| !sheets.iter().any(|n| n.0.path == s.0.path));
                self.sheets.extend(sheets);
                self.problems.extend(problems);
                self.count();
                self.apply();
            }
            Done::Sounds(noises, without, setups) => {
                self.setups = setups;
                shared.status = format!("{} sounds in {} files{}", noises.iter().map(|n| n.sounds.len()).sum::<usize>(), noises.len(), if without > 0 { format!("; {without} banks hold no recordings") } else { String::new() });
                self.noises = noises;
            }
            Done::Made(path, lines) => {
                shared.saved(&path);
                journal::made(&path, &lines);
                shared.status = format!("{} is ready with {} changes", kit::file_name(&path), lines.len());
            }
            Done::Installed(count, lines, more) => {
                shared.status = format!("{count} files are in the game, with {} changes. Start it again to see them", lines.len());
                self.told = more;
                self.tab = if self.told.is_empty() { self.tab } else { Tab::Install };
            }
            Done::Undone(count) => shared.status = format!("{count} files are as they were before"),
        }
    }

    fn count(&mut self) {
        self.counts.clear();
        for (_, s) in &self.sheets {
            let mut here = BTreeSet::new();
            for v in s.values.iter().filter(|v| v.amount) {
                let c = self.counts.entry(v.group).or_default();
                c.0 += 1;
                c.1 += usize::from(here.insert(v.group));
            }
        }
        for p in self.more.extra.effects.iter().filter(|p| p.effect.has_amount()) {
            let c = self.counts.entry(p.group).or_default();
            *c = (c.0 + 1, c.1 + 1);
        }
    }

    fn apply(&mut self) {
        for (_, s) in &mut self.sheets {
            s.apply(&self.factors, &self.camera, &self.skin);
        }
    }

    // -------------------------------------------------------- writing

    /// How loud a sound will be: its own setting, or that of its kind
    fn loud(&self, file: usize, sound: usize) -> f32 {
        self.single.get(&(file, sound)).copied().unwrap_or_else(|| {
            let of_kind = self.volumes.get(&self.noises[file].sounds[sound].1).copied().unwrap_or(1.0);
            // What can only be turned off stays as it is with a slider in the middle.
            if of_kind == 0.0 || self.noises[file].can(sound, &self.setups) { of_kind } else { 1.0 }
        })
    }

    fn changes(&self) -> usize {
        let noises = (0..self.noises.len()).filter(|i| self.noise_changed(*i)).count();
        self.sheets.iter().filter(|s| s.1.changed()).count() + noises + self.more_changes() + self.pictures.len() + self.intros.values().filter(|i| **i != Intro::Keep).count()
    }

    fn noise_changed(&self, i: usize) -> bool {
        (0..self.noises[i].sounds.len()).any(|s| self.loud(i, s) != 1.0)
    }

    /// Everything that the files of the mod are made from, for another thread
    fn order(&self) -> Result<Order, String> {
        let noises = (0..self.noises.len()).filter(|i| self.noise_changed(*i)).map(|i| {
            let n = &self.noises[i];
            let which = (0..n.sounds.len()).map(|s| (s, self.loud(i, s))).filter(|s| s.1 != 1.0).collect();
            (n.found.clone(), n.bank.clone(), which, n.sounds.iter().map(|s| s.0.clone()).collect())
        }).collect();
        let found = |path: &String| self.found.iter().find(|f| f.path == *path).cloned();
        let work = self.work()?;
        // Files of the other pages already hold the changed values.
        let whole: BTreeSet<&str> = work.whole().collect();
        let sheets = self.sheets.iter().filter(|s| s.1.changed() && !whole.contains(s.0.path.as_str())).cloned().collect();
        Ok(Order {
            profile: self.profile,
            name: self.name.trim().to_owned(),
            sheets,
            work,
            noises,
            setups: self.setups.clone(),
            pictures: self.pictures.iter().filter_map(|(p, s)| Some((found(p)?, s.clone()))).collect(),
            intros: self.intros.iter().filter(|i| *i.1 != Intro::Keep).filter_map(|(p, i)| Some((found(p)?, i.clone()))).collect(),
        })
    }

    fn save(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let order = match self.order() {
            Ok(o) => o,
            Err(e) => return shared.error(e),
        };
        let clean: String = order.name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
        let Some(path) = kit::pick_save(&format!("{}.{}", if clean.is_empty() { "mod" } else { &clean }, self.profile.package()), "Mod", self.profile.package()) else { return };
        // The mod must not lie in the place of the archive it is made from.
        if order.sheets.iter().any(|s| matches!(&s.0.at, At::Inside(a, _) if *a == path)) {
            return shared.error("Choose another name: this is the archive of the game itself.");
        }
        self.job = Some(Job::start(ctx, move || {
            let (mut files, lines) = order.files()?;
            if files.is_empty() {
                return Err("Nothing is changed yet, or only the intro is skipped. For that use Put into the game".into());
            }
            files.push(("Install.txt".into(), order.guide().into_bytes()));
            torqsmith_formats::zip_write::create_from(&path, files).map_err(|e| e.to_string())?;
            Ok(Done::Made(path, lines))
        }));
    }

    /// Whether files can go straight into the folder of the game
    fn direct(&self) -> bool {
        // Forza is looked for when it is time to write.
        if self.profile.title == Title::Forza {
            return true;
        }
        self.root.as_ref().is_some_and(|r| !r.as_os_str().is_empty()) && matches!(self.profile.title, Title::Forza | Title::GtaIv | Title::San | Title::Corsa | Title::Gmod | Title::DayZ | Title::Cyber)
    }

    /// The folder of the game to write into
    fn target(&self, shared: &mut Shared) -> Option<PathBuf> {
        let open = self.root.clone().filter(|r| !r.as_os_str().is_empty());
        if self.profile.title != Title::Forza {
            return open;
        }
        // Single files may be open without the game.
        let known = open.into_iter().chain(self.detect(shared)).find_map(|r| tuner::forza_root(&r));
        let found = known.or_else(|| {
            shared.status = "The game was not found. Choose its folder, the one with media in it".into();
            tuner::forza_root(&rfd::FileDialog::new().set_title("Folder of Forza Horizon").pick_folder()?)
        });
        if found.is_none() {
            shared.error("This is not the folder of the game: neither media nor mediapc is in it. Nothing was written.");
        }
        found.map(|f| f.0)
    }

    /// Puts finished mods of other pages into mediapc: archives with a folder mediapc, or cars.
    fn add_mods(&mut self, shared: &mut Shared) {
        let paths = kit::pick_many("Mods and cars", &["zip"]);
        if paths.is_empty() {
            return;
        }
        let Some(root) = self.target(shared) else { return };
        let there = tuner::inside(&root, "mediapc").is_dir();
        let files = match finished(&paths) {
            Ok(f) => f,
            Err(e) => return shared.error(e),
        };
        let names: Vec<(String, Vec<u8>)> = files.into_iter().map(|(n, d)| (tuner::inside(&root, &n).strip_prefix(&root).map_or(n, |p| p.to_string_lossy().into_owned()), d)).collect();
        match torqsmith_formats::graphics::put(&root, &names, &mods_folder()) {
            Ok(n) => {
                journal::update(&mods_folder().join("mods.zip"), &names.iter().map(|f| format!("In the game: `{}`", f.0)).collect::<Vec<_>>());
                shared.status = format!("{n} files are in the game");
                self.told = told(&root, there, &names.iter().map(|f| f.0.clone()).collect::<Vec<_>>());
            }
            Err(e) => shared.error(e.to_string()),
        }
    }

    fn install(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(root) = self.target(shared) else { return };
        let order = match self.order() {
            Ok(o) => o,
            Err(e) => return shared.error(e),
        };
        self.job = Some(Job::start(ctx, move || order.install(&store::folder(), &root)));
    }

    // -------------------------------------------------------- pages

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let busy = self.job.is_some();
        if kit::command(ui, icon::MAGNIFYING_GLASS, "Find my game", "Looks for the game on this computer and opens every file that can be changed", !busy) {
            match self.detect(shared) {
                Some(path) => self.start(ui.ctx(), path),
                None => shared.error(format!("{} was not found on this computer. Choose its folder, or open single files of it.", self.profile.name)),
            }
        }
        if kit::command(ui, icon::FOLDER_OPEN, "Choose a folder", "The folder of the game, or a folder with files of it", !busy)
            && let Some(path) = rfd::FileDialog::new().pick_folder()
        {
            self.start(ui.ctx(), path);
        }
        if kit::command(ui, icon::FILE_PLUS, "Import", "Single files of the game, or an archive of a mod, to change them here", !busy) {
            let files = rfd::FileDialog::new().pick_files().unwrap_or_default();
            if !files.is_empty() {
                self.open_files(ui.ctx(), files);
            }
        }
        ui.add_space(8.0);
        kit::text_field(ui, &mut self.name, 170.0, "Name of the mod");
        let changes = self.changes();
        ui.add_enabled_ui(changes > 0 && !busy, |ui| {
            if theme::button(ui, icon::PACKAGE, "Save as a mod", if changes > 0 { Kind::Accent } else { Kind::Standard }).on_hover_text("A finished package with everything you changed").clicked() {
                self.save(ui.ctx(), shared);
            }
        });
        if kit::command(ui, icon::EXPORT, "Export files", "Writes the changed files into a folder, each in its place", changes > 0 && !busy)
            && let Some(to) = rfd::FileDialog::new().pick_folder()
        {
            match self.order() {
                Err(e) => shared.error(e),
                Ok(order) => self.job = Some(Job::start(ui.ctx(), move || {
                    let (files, lines) = order.files()?;
                    let root = to.join(if order.name.is_empty() { "My tuning".to_owned() } else { order.name.replace(['/', '\\', ':'], "_") });
                    for (path, data) in files {
                        kit::write_file(&root.join(path), &data)?;
                    }
                    Ok(Done::Made(root, lines))
                })),
            }
        }
        if self.direct() {
            if kit::command(ui, icon::DOWNLOAD_SIMPLE, "Put into the game", "Writes the files into the folder of the game. What was there is kept", changes > 0 && !busy) {
                self.install(ui.ctx(), shared);
            }
            let title = self.profile.title;
            if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Take out", "Puts the game back as it was before", record(&store::folder(), title).exists() && !busy) {
                self.job = Some(Job::start(ui.ctx(), move || undo(&store::folder(), title).map(Done::Undone)));
            }
        }
        if busy {
            ui.spinner();
            note(ui, &format!("{} files", self.seen.load(Ordering::Relaxed)));
            if ui.button("Stop").clicked() {
                self.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    fn start_page(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        let p = palette(ui);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space((rect.height() * 0.06).min(40.0));
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(icon::SLIDERS_HORIZONTAL).size(44.0).color(p.secondary));
                ui.label(strong(format!("Make {} your own", self.profile.name), 20.0));
                note(ui, "Press Find my game. The app opens the files that can be changed, and you set every effect with a slider.");
            });
            ui.add_space(16.0);
            kit::heading(ui, "What is looked for");
            for (pattern, about) in self.profile.known {
                ui.horizontal(|ui| {
                    cell(ui, 230.0, RichText::new(*pattern).size(12.0).monospace());
                    note(ui, about);
                });
            }
        });
    }

    /// Both pictures with the car, if they are wanted
    fn before_and_after(&mut self, ui: &mut Ui, shared: &mut Shared, height: f32, factor: f32) {
        if self.compare {
            let gpu = shared.gpu.clone();
            // Cars come from Forza, also for the other games.
            let forza = self.profile.title == Title::Forza;
            let game = self.root.clone().filter(|r| forza && !r.as_os_str().is_empty()).and_then(|r| tuner::forza_root(&r)).map(|r| r.0).or_else(|| shared.settings.connected_game().map(|g| g.1));
            self.compare = !self.preview.show(ui, gpu.as_ref(), height, &preview::Values { factor, behaviour: &self.more.behaviour, camera: &self.camera }, game.as_deref(), shared);
        } else if ui.button("Show before and after").clicked() {
            self.compare = true;
        }
        ui.add_space(4.0);
    }

    fn effects(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let mut changed = false;
        let mut seen = None;
        if let preview::Look::Effect(g) = self.preview.look {
            let factor = self.factors.get(&g).copied().unwrap_or(1.0);
            self.before_and_after(ui, shared, (ui.available_height() * 0.42).clamp(150.0, 330.0), factor as f32);
        } else {
            self.preview.turn_to(preview::Look::Effect(Group::Rain));
        }
        kit::columns(ui, &[0.24, 0.76], |ui, column| {
            ScrollArea::vertical().id_salt(("effects", column)).auto_shrink(false).show(ui, |ui| {
                if column == 0 {
                    kit::heading(ui, "Ready settings");
                    for (name, about, list) in PRESETS {
                        let there = list.iter().any(|l| self.counts.contains_key(&l.0));
                        let on = list.iter().filter(|l| self.counts.contains_key(&l.0)).all(|l| self.factors.get(&l.0) == Some(&l.1)) && there;
                        ui.add_enabled_ui(there, |ui| {
                            if kit::list_row(ui, on, name, about).clicked() {
                                for (g, f) in list {
                                    if on { self.factors.remove(g) } else { self.factors.insert(*g, *f) };
                                }
                                changed = true;
                            }
                        });
                    }
                    ui.add_space(8.0);
                    if kit::command(ui, icon::ARROW_COUNTER_CLOCKWISE, "Everything back", "All sliders to 1", !self.factors.is_empty()) {
                        self.factors.clear();
                        changed = true;
                    }
                    return;
                }
                let there: Vec<_> = GROUPS.iter().filter(|g| g.group.scales() && self.counts.contains_key(&g.group)).collect();
                if there.is_empty() {
                    note(ui, "None of the open files has values for an effect. Look under All values, or add more files.");
                }
                let wide = ui.available_width();
                let across = ((wide / 330.0) as usize).clamp(1, 4);
                let width = (wide - 10.0 * across as f32) / across as f32;
                for row in there.chunks(across) {
                    ui.horizontal_top(|ui| {
                        for g in row {
                            let (values, files) = self.counts[&g.group];
                            let mut factor = self.factors.get(&g.group).copied().unwrap_or(1.0);
                            ui.allocate_ui_with_layout(vec2(width, 132.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                theme::card(ui, 12, |ui| {
                                    ui.set_width(width - 26.0);
                                    ui.set_height(108.0);
                                    ui.horizontal(|ui| {
                                        let color = if factor == 1.0 { palette(ui).secondary } else { palette(ui).accent_text };
                                        ui.label(RichText::new(symbol(g.group)).size(18.0).color(color));
                                        ui.label(strong(g.name, 14.0));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let on = self.preview.look == preview::Look::Effect(g.group);
                                            if preview::drawn(g.group) && ui.selectable_label(on, icon::EYE).on_hover_text("Show before and after").clicked() {
                                                (seen, self.compare) = (Some(g.group), true);
                                            }
                                            let count = RichText::new(format!("{values}")).size(11.0).color(palette(ui).tertiary);
                                            if ui.add(egui::Button::new(count).frame(false)).on_hover_text(format!("{values} values in {files} files. Click to see each of them")).clicked() {
                                                (self.tab, self.group) = (Tab::Values, Some(g.group));
                                            }
                                        });
                                    });
                                    note(ui, g.about);
                                    if slider(ui, &mut factor, 0.0..=5.0, 1.0, times) {
                                        if factor == 1.0 { self.factors.remove(&g.group) } else { self.factors.insert(g.group, (factor * 20.0).round() / 20.0) };
                                        changed = true;
                                        seen = Some(g.group);
                                    }
                                    let text = if factor > 1.0 { g.more } else if factor < 1.0 { g.less } else { "As the game has it" };
                                    ui.label(RichText::new(text).size(11.0).color(palette(ui).tertiary));
                                });
                            });
                        }
                    });
                    ui.add_space(4.0);
                }
                let missing: Vec<&str> = GROUPS.iter().filter(|g| g.group.scales() && !self.counts.contains_key(&g.group)).map(|g| g.name).collect();
                if !missing.is_empty() {
                    ui.add_space(6.0);
                    note(ui, &format!("Not in the open files: {}", missing.join(", ")));
                }
            });
        });
        if let Some(g) = seen.filter(|g| preview::drawn(*g)) {
            self.preview.turn_to(preview::Look::Effect(g));
        }
        if changed {
            self.apply();
        }
    }

    fn cameras(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.profile.title == Title::Forza {
            if !matches!(self.preview.look, preview::Look::Chase | preview::Look::Hood) {
                self.preview.turn_to(preview::Look::Chase);
            }
            self.before_and_after(ui, shared, (ui.available_height() * 0.42).clamp(150.0, 330.0), 1.0);
        }
        let files = self.sheets.iter().any(|s| matches!(s.1.file().to_lowercase().as_str(), "camerasettings.ini" | "cameraphysics.xml"));
        let before = self.camera;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if self.profile.title != Title::Forza {
                note(ui, "Every value of a camera in the open files. The same values are under All values.");
                self.value_list(ui, &[Group::Fov, Group::Camera, Group::Shake]);
                return;
            }
            if !files {
                note(ui, "These sliders need CameraSettings.ini and CameraPhysics.xml. The game keeps them packed, so add them from a camera mod you have or from your own unpacked copy: Import.");
                ui.add_space(6.0);
            }
            ui.add_enabled_ui(files, |ui| {
                let c = &mut self.camera;
                let degrees = |v: f64| format!("{v:+.0}°");
                let meters = |v: f64| format!("{v:+.2} m");
                ui.columns(2, |ui| {
                    theme::card(&mut ui[0], 14, |ui| {
                        kit::heading(ui, "Field of view");
                        for (i, (name, about)) in [("Behind the car", "Both chase cameras"), ("Cockpit", "From the seat of the driver"), ("Hood and bumper", "Cameras on the car")].into_iter().enumerate() {
                            ui.label(name);
                            note(ui, about);
                            slider(ui, &mut c.fov[i], -25.0..=45.0, 0.0, degrees);
                        }
                        kit::heading(ui, "Place behind the car");
                        for (name, about, value, range) in [("Height", "Lower feels faster", &mut c.height, -1.0..=2.0), ("Distance", "Minus is closer to the car", &mut c.distance, -3.0..=5.0), ("Aim", "Where the camera looks to, up and down", &mut c.aim, -1.5..=1.5)] {
                            ui.label(name);
                            note(ui, about);
                            slider(ui, value, range, 0.0, meters);
                        }
                    });
                    ui[0].add_space(8.0);
                    theme::card(&mut ui[0], 14, |ui| {
                        kit::heading(ui, "Seat and hood");
                        for (name, value) in [("Seat to the right", 0), ("Seat up", 1), ("Seat back", 2)] {
                            ui.label(name);
                            slider(ui, &mut c.seat[value], -0.4..=0.4, 0.0, |v| format!("{:+.0} cm", v * 100.0));
                        }
                        for (name, value) in [("Hood camera up", 0), ("Hood camera forward", 1)] {
                            ui.label(name);
                            slider(ui, &mut c.hood[value], -1.0..=1.0, 0.0, |v| format!("{:+.0} cm", v * 100.0));
                        }
                    });
                    theme::card(&mut ui[1], 14, |ui| {
                        kit::heading(ui, "Movement");
                        for (name, about, value, range) in [("Shaking", "Bumps, speed and crashes. 0 is a calm camera", &mut c.shake, 0.0..=4.0), ("Wider with speed", "How much the view opens up when you are fast", &mut c.speed, 0.0..=4.0)] {
                            ui.label(name);
                            note(ui, about);
                            slider(ui, value, range, 1.0, times);
                        }
                        ui.label("Forces and bumps of the game");
                        note(ui, "How far acceleration, the springs and jumps push the camera");
                        slider(ui, &mut c.push, 0.0..=3.0, 1.0, times);
                        for (name, about, value, range) in [("Look into the drift", "Turns the view into the corner while the car slides", &mut c.drift, -15.0..=15.0), ("Lean in corners", "Tips the horizon", &mut c.lean, -10.0..=10.0)] {
                            ui.label(name);
                            note(ui, about);
                            slider(ui, value, range, 0.0, degrees);
                        }
                        kit::heading(ui, "Your head in the cockpit");
                        note(ui, "New movements for the seat of the driver; the hood camera gets a little less of them");
                        let f = &mut c.feel;
                        for (name, about, value) in [
                            ("Pressed into the seat", "Back when you accelerate, forward when you brake", &mut f.force),
                            ("Jolt", "A short knock with the pedal", &mut f.jolt),
                            ("Lean with the corner", "The head tips and moves to the outside", &mut f.corner),
                            ("Tremble at speed", "Starts softly at about 100 km/h", &mut f.speed),
                            ("Tremble of ABS", "When the wheels are about to lock", &mut f.abs),
                            ("Breath", "A little up and down, never twice the same", &mut f.breath),
                            ("Look around", "The view drifts slowly, as with a real head", &mut f.sway),
                        ] {
                            ui.label(name);
                            note(ui, about);
                            slider(ui, value, 0.0..=3.0, 0.0, times);
                        }
                        kit::heading(ui, "Photo mode");
                        ui.horizontal(|ui| {
                            theme::switch(ui, &mut c.photo);
                            ui.label("No walls around the car, deeper zoom, and through objects");
                        });
                        ui.add_space(8.0);
                        for (name, set) in [
                            ("Drift", Camera { fov: [6.0, 0.0, 0.0], height: -0.4, distance: -0.5, drift: 6.0, lean: 2.0, ..Camera::default() }),
                            ("Cinematic", Camera { fov: [-10.0, -4.0, -6.0], height: -0.5, distance: 1.2, shake: 1.5, lean: 1.5, ..Camera::default() }),
                            ("Arcade speed", Camera { fov: [14.0, 8.0, 10.0], height: -0.3, distance: -0.4, speed: 2.5, shake: 1.6, ..Camera::default() }),
                            ("Real head", Camera { feel: torqsmith_formats::tune::Feel { force: 1.0, jolt: 1.0, speed: 1.0, breath: 1.0, sway: 0.6, abs: 1.0, corner: 1.3 }, ..Camera::default() }),
                            ("Calm", Camera { push: 0.5, shake: 0.0, speed: 0.3, ..Camera::default() }),
                            ("As the game has it", Camera::default()),
                        ] {
                            if ui.add(egui::Button::new(name).min_size(vec2(ui.available_width(), 26.0))).clicked() {
                                *c = set;
                            }
                        }
                    });
                });
            });
        });
        if self.camera != before {
            self.apply();
        }
    }

    fn menus(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let colors: usize = self.sheets.iter().map(|s| s.1.colors.len()).sum();
        let before = self.skin;
        let mut set: Option<([u8; 4], [u8; 4])> = None;
        self.menu_preview(ui);
        kit::columns(ui, &[0.34, 0.33, 0.33], |ui, column| {
            ScrollArea::vertical().id_salt(("menus", column)).auto_shrink(false).show(ui, |ui| match column {
                0 => {
                    kit::heading(ui, "Look of the menus");
                    note(ui, &format!("{colors} colors in the open files of the menus"));
                    ui.add_enabled_ui(colors > 0, |ui| {
                        let s = &mut self.skin;
                        ui.label("Solid surfaces");
                        let mut solid = f64::from(s.solid);
                        if slider(ui, &mut solid, 0.0..=1.0, 1.0, |v| format!("{:.0} %", v * 100.0)) {
                            s.solid = solid as f32;
                        }
                        note(ui, "Less lets the game shine through. Letters stay solid.");
                        ui.horizontal(|ui| {
                            theme::switch(ui, &mut s.dark);
                            ui.label("Dark menus");
                        });
                        ui.horizontal(|ui| {
                            let mut on = s.accent.is_some();
                            if theme::switch(ui, &mut on).changed() {
                                s.accent = on.then_some([0xE0, 0xE0, 0xE6]);
                            }
                            ui.label("Own main color");
                            if let Some(c) = &mut s.accent {
                                ui.color_edit_button_srgb(c);
                            }
                        });
                        for (name, value) in [("Size of letters", &mut s.text), ("Round corners", &mut s.corners), ("Space between parts", &mut s.spacing)] {
                            ui.label(name);
                            slider(ui, value, 0.0..=3.0, 1.0, times);
                        }
                    });
                    ui.add_space(6.0);
                    kit::heading(ui, "Start of the game");
                    let videos: Vec<Found> = self.found.iter().filter(|f| f.what == What::Video).cloned().collect();
                    let (start, other): (Vec<_>, Vec<_>) = videos.into_iter().partition(|v| self.profile.intro.iter().any(|w| v.file().to_lowercase().contains(w)));
                    if start.is_empty() {
                        note(ui, "No video of the start was found in the open folder.");
                    }
                    for v in &start {
                        self.video(ui, shared, v);
                    }
                    if !other.is_empty() {
                        ui.collapsing(format!("{} other videos", other.len()), |ui| {
                            for v in other.iter().take(200) {
                                self.video(ui, shared, v);
                            }
                        });
                    }
                    self.scenes(ui);
                    for (option, about) in self.profile.launch {
                        ui.horizontal(|ui| {
                            if ui.button(RichText::new(*option).monospace()).on_hover_text("Copy").clicked() {
                                ui.ctx().copy_text((*option).to_owned());
                                shared.status = format!("{option} is copied. Put it into the start options of the game");
                            }
                            note(ui, about);
                        });
                    }
                }
                1 => {
                    self.map_and_words(ui);
                    kit::heading(ui, "Every color");
                    note(ui, "A color you choose here stays, whatever the sliders do.");
                    let mut all: BTreeMap<[u8; 4], (usize, String, [u8; 4])> = BTreeMap::new();
                    for c in self.sheets.iter().flat_map(|s| &s.1.colors).filter(|c| !c.is_map()) {
                        let e = all.entry(c.old).or_insert_with(|| (0, c.name.clone(), c.now));
                        e.0 += 1;
                    }
                    let mut list: Vec<_> = all.into_iter().collect();
                    list.sort_by_key(|c| std::cmp::Reverse(c.1.0));
                    for (old, (count, name, mut now)) in list.into_iter().take(160) {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(22.0, 18.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 4.0, Color32::from_rgba_unmultiplied(old[0], old[1], old[2], old[3]));
                            ui.label(RichText::new(icon::ARROW_RIGHT).size(11.0));
                            if ui.color_edit_button_srgba_unmultiplied(&mut now).changed() {
                                set = Some((old, now));
                            }
                            ui.add(egui::Label::new(RichText::new(format!("{name}  ·  {count} times")).size(12.0)).truncate());
                        });
                    }
                }
                _ => {
                    kit::heading(ui, "Icons and pictures");
                    kit::search_field(ui, &mut self.search, "Search a picture");
                    let find = self.search.to_lowercase();
                    let list: Vec<Found> = self.found.iter().filter(|f| f.what == What::Picture && (find.is_empty() || f.path.to_lowercase().contains(&find))).take(400).cloned().collect();
                    if list.is_empty() {
                        note(ui, "No pictures of menus in the open folder.");
                    }
                    if let Some((_, t)) = &self.shown {
                        let size = t.resolution_vec2();
                        let fit = (ui.available_width() / size.x).min(180.0 / size.y).min(1.0);
                        ui.image((t.id(), size * fit));
                    }
                    for f in list {
                        let mine = self.pictures.contains_key(&f.path);
                        let detail = self.pictures.get(&f.path).map_or_else(|| f.path.clone(), |p| format!("replaced by {}", kit::file_name(p)));
                        let chosen = self.shown.as_ref().is_some_and(|s| s.0 == f.path);
                        let response = kit::list_row(ui, chosen || mine, f.file(), &detail).on_hover_text("Click to look at it. Right click to replace it");
                        if response.clicked() {
                            self.look(ui.ctx(), &f);
                        }
                        response.context_menu(|ui| {
                            if ui.button("Replace with my picture").clicked() {
                                if let Some(p) = kit::pick("Pictures", swatch_page::PICTURES) {
                                    self.pictures.insert(f.path.clone(), p);
                                }
                                ui.close();
                            }
                            if mine && ui.button("Keep the original").clicked() {
                                self.pictures.remove(&f.path);
                                ui.close();
                            }
                        });
                    }
                }
            });
        });
        if let Some((old, now)) = set {
            for c in self.sheets.iter_mut().flat_map(|s| &mut s.1.colors).filter(|c| c.old == old) {
                (c.now, c.own) = (now, now != old);
            }
        }
        if self.skin != before {
            self.apply();
        }
    }

    /// The picture of a file, or the one that takes its place
    fn read_picture(&self, f: &Found) -> Option<(String, torqsmith_formats::texture::Image)> {
        let (name, data) = match self.pictures.get(&f.path) {
            Some(p) => (kit::file_name(p), std::fs::read(p).ok()?),
            None => (f.path.clone(), f.at.read().ok()?),
        };
        let image = if name.to_lowercase().ends_with(".swatchbin") { torqsmith_formats::texture::Texture::parse(&data).and_then(|t| t.decode()).ok() } else { picture(&name, &data) };
        image.map(|i| (name, i))
    }

    fn look(&mut self, ctx: &egui::Context, f: &Found) {
        self.shown = self.read_picture(f).filter(|i| i.1.width.max(i.1.height) <= 8192).map(|(_, i)| {
            let picture = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
            (f.path.clone(), ctx.load_texture("tuner", picture, Default::default()))
        });
    }

    fn video(&mut self, ui: &mut Ui, shared: &mut Shared, v: &Found) {
        let now = self.intros.get(&v.path).cloned().unwrap_or_default();
        ui.add(egui::Label::new(RichText::new(v.file()).size(13.0)).truncate()).on_hover_text(&v.path);
        ui.horizontal(|ui| {
            if ui.selectable_label(now == Intro::Keep, "Keep").clicked() {
                self.intros.remove(&v.path);
            }
            if ui.selectable_label(now == Intro::Skip, "Skip").on_hover_text("The video gets another name in the game. Some games stay black for as long as it would run").clicked() {
                self.intros.insert(v.path.clone(), Intro::Skip);
            }
            let mine = match &now {
                Intro::Mine(p) => kit::file_name(p),
                _ => "My own video".into(),
            };
            let end = v.file().rsplit('.').next().unwrap_or("").to_lowercase();
            if ui.selectable_label(matches!(now, Intro::Mine(_)), mine).on_hover_text(format!("Another .{end} video")).clicked()
                && let Some(p) = kit::pick("Video", &[&end])
            {
                let mut head = [0; 12];
                let read = std::fs::File::open(&p).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head));
                match read.ok().and_then(|()| tuner::video(&head)) {
                    Some(kind) if kind == end => _ = self.intros.insert(v.path.clone(), Intro::Mine(p)),
                    _ => shared.error(format!("The game needs a .{end} here, and this file is none inside. Convert the video first; for Bink there are free tools of its maker.")),
                }
            }
        });
    }

    fn sounds(&mut self, ui: &mut Ui) {
        let there = self.found.iter().filter(|f| f.what == What::Sound).count();
        if self.noises.is_empty() {
            ui.add_space(8.0);
            note(ui, &format!("{there} sound files in the open folder. Reading their lists takes a moment."));
            if kit::command(ui, icon::SPEAKER_HIGH, "Read the sounds", "Opens the lists of all banks", there > 0 && self.job.is_none()) {
                let (found, seen, stop, root) = (self.found.clone(), self.seen.clone(), self.stop.clone(), self.root.clone());
                seen.store(0, Ordering::Relaxed);
                stop.store(false, Ordering::Relaxed);
                self.job = Some(Job::start(ui.ctx(), move || {
                    let (noises, without) = open_sounds(&found, &seen, &stop);
                    let setups = setups(root.as_deref(), &noises, &stop);
                    Ok(Done::Sounds(noises, without, setups))
                }));
            }
            return;
        }
        // How many sounds a kind has, and how many of them can be louder or quieter
        let mut count: BTreeMap<Noise, (usize, usize)> = BTreeMap::new();
        for n in &self.noises {
            for (i, s) in n.sounds.iter().enumerate() {
                let c = count.entry(s.1).or_default();
                c.0 += 1;
                c.1 += usize::from(n.can(i, &self.setups));
            }
        }
        let fixed = count.values().any(|c| c.1 < c.0);
        kit::columns(ui, &[0.42, 0.58], |ui, column| {
            if column == 0 {
                ScrollArea::vertical().id_salt("noise kinds").auto_shrink(false).show(ui, |ui| {
                    note(ui, if fixed { "Louder, quieter or off. Sounds without a slider can only be turned off: what they are made with was not found in the programs of the game. Choose the whole folder of the game for it." } else { "Louder, quieter or off, for a whole kind or for single sounds on the right." });
                    ui.add_space(4.0);
                    for (kind, name, about, _) in KINDS {
                        let Some((sounds, can)) = count.get(&kind).copied() else { continue };
                        let mut volume = self.volumes.get(&kind).copied().unwrap_or(1.0);
                        let was = volume;
                        ui.horizontal(|ui| {
                            let mut on = volume > 0.0;
                            if theme::switch(ui, &mut on).changed() {
                                volume = if on { 1.0 } else { 0.0 };
                            }
                            ui.vertical(|ui| {
                                ui.label(strong(format!("{name}  ·  {sounds}"), 13.0));
                                note(ui, about);
                                if can > 0 {
                                    let mut v = f64::from(volume);
                                    if slider(ui, &mut v, 0.0..=3.0, 1.0, times) {
                                        volume = (v * 20.0).round() as f32 / 20.0;
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);
                        if volume != was {
                            if volume == 1.0 { self.volumes.remove(&kind) } else { self.volumes.insert(kind, volume) };
                            // The setting of the kind counts for all of its sounds again.
                            let noises = &self.noises;
                            self.single.retain(|(f, s), _| noises[*f].sounds[*s].1 != kind);
                        }
                    }
                });
                return;
            }
            kit::search_field(ui, &mut self.search, "Search a sound or a bank");
            let find = self.search.to_lowercase();
            let list: Vec<(usize, usize)> = self.noises.iter().enumerate().flat_map(|(f, n)| {
                let bank = n.found.path.to_lowercase().contains(&find);
                let find = &find;
                n.sounds.iter().enumerate().filter(move |s| bank || s.1.0.to_lowercase().contains(find)).map(move |s| (f, s.0))
            }).collect();
            note(ui, &format!("{} sounds. Each one has its own volume.", list.len()));
            ScrollArea::vertical().id_salt("noise list").auto_shrink(false).show_rows(ui, 24.0, list.len(), |ui, rows| {
                for (f, s) in &list[rows] {
                    let volume = self.loud(*f, *s);
                    let n = &self.noises[*f];
                    let (name, kind, seconds) = &n.sounds[*s];
                    let mut new = volume;
                    let wide = ui.available_width();
                    ui.horizontal(|ui| {
                        let mut on = volume > 0.0;
                        if ui.checkbox(&mut on, "").changed() {
                            new = if on { 1.0 } else { 0.0 };
                        }
                        cell(ui, wide * 0.3, RichText::new(name).size(12.0)).on_hover_text(name);
                        if n.can(*s, &self.setups) {
                            ui.allocate_ui_with_layout(vec2(wide * 0.3, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_width(wide * 0.3);
                                let mut v = f64::from(volume);
                                if slider(ui, &mut v, 0.0..=3.0, 1.0, times) {
                                    new = (v * 20.0).round() as f32 / 20.0;
                                }
                            });
                        } else {
                            cell(ui, wide * 0.3, RichText::new("on or off").size(11.0).color(palette(ui).tertiary));
                        }
                        let length = if *seconds > 0.0 { format!("{seconds:.1} s  ·  ") } else { String::new() };
                        cell(ui, ui.available_width(), RichText::new(format!("{length}{}  ·  {}", kind.name(), n.found.file())).size(11.0).color(palette(ui).secondary));
                    });
                    if new != volume {
                        self.single.insert((*f, *s), new);
                    }
                }
            });
        });
    }

    fn value_list(&mut self, ui: &mut Ui, groups: &[Group]) {
        let find = self.search.to_lowercase();
        let list: Vec<(usize, usize)> = self.sheets.iter().enumerate().flat_map(|(f, (found, s))| {
            let file = !find.is_empty() && found.path.to_lowercase().contains(&find);
            let (find, only) = (&find, self.only_changed);
            s.values.iter().enumerate().filter(move |(_, v)| (groups.is_empty() || groups.contains(&v.group)) && (!only || v.changed()) && (file || find.is_empty() || v.name.to_lowercase().contains(find) || v.place.to_lowercase().contains(find))).map(move |v| (f, v.0))
        }).collect();
        note(ui, &format!("{} values. Hover a name to read what it does; click the arrow to put it back.", list.len()));
        ScrollArea::vertical().id_salt("values").auto_shrink(false).show_rows(ui, 30.0, list.len(), |ui, rows| {
            for (f, i) in &list[rows] {
                let (found, sheet) = &mut self.sheets[*f];
                let v = &mut sheet.values[*i];
                let wide = ui.available_width();
                ui.horizontal(|ui| {
                    let color = if v.changed() { palette(ui).accent_text } else { palette(ui).text };
                    let name = cell(ui, wide * 0.24, RichText::new(&v.name).size(13.0).color(color));
                    name.on_hover_text(v.explain());
                    let place = format!("{}  ·  {}", v.place, found.file());
                    cell(ui, wide * 0.32, RichText::new(&place).size(11.0).color(palette(ui).secondary)).on_hover_text(format!("{}\n{}", v.place, found.path));
                    let many = v.numbers.len();
                    if many > 4 {
                        // A whole day or a curve: one factor for all
                        let old: f64 = v.numbers.iter().map(|n| n.old.abs()).sum();
                        let now: f64 = v.numbers.iter().map(|n| n.now.abs()).sum();
                        let mut factor = if old > 0.0 { now / old } else { 1.0 };
                        if slider(ui, &mut factor, 0.0..=5.0, 1.0, times) {
                            v.own = true;
                            v.numbers.iter_mut().for_each(|n| n.now = n.old * factor);
                        }
                        note(ui, &format!("{many} numbers"));
                    } else {
                        for n in &mut v.numbers {
                            if kit::number(ui, &mut n.now, 78.0) {
                                v.own = true;
                            }
                        }
                    }
                    if v.changed() && ui.button(icon::ARROW_COUNTER_CLOCKWISE).on_hover_text("Back to the value of the game").clicked() {
                        v.own = false;
                        v.numbers.iter_mut().for_each(|n| n.now = n.old);
                    }
                });
            }
        });
    }

    fn all_values(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("tuner group").width(210.0).selected_text(self.group.map_or("Everything", Group::name)).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.group, None, "Everything");
                for g in &GROUPS {
                    ui.selectable_value(&mut self.group, Some(g.group), g.name);
                }
            });
            ui.checkbox(&mut self.only_changed, "Only changed ones");
            kit::search_field(ui, &mut self.search, "Search a value, a place or a file");
        });
        if let Some(g) = self.group {
            note(ui, g.about().about);
        }
        let groups: Vec<Group> = self.group.into_iter().collect();
        self.value_list(ui, &groups);
    }

    fn files(&mut self, ui: &mut Ui) {
        kit::search_field(ui, &mut self.search, "Search a file of the game");
        let find = self.search.to_lowercase();
        let open: BTreeSet<&str> = self.sheets.iter().map(|s| s.0.path.as_str()).collect();
        let list: Vec<Found> = self.found.iter().filter(|f| matches!(f.what, What::Values | What::Menu) && (find.is_empty() || f.path.to_lowercase().contains(&find))).cloned().collect();
        note(ui, &format!("{} files with values, {} of them open. Click a file to open or close it.", list.len(), open.len()));
        let open: BTreeSet<String> = open.into_iter().map(str::to_owned).collect();
        let mut click = None;
        let below = if self.problems.is_empty() { 0.0 } else { 130.0 };
        ScrollArea::vertical().id_salt("tuner files").max_height(ui.available_height() - below).auto_shrink(false).show_rows(ui, 42.0, list.len(), |ui, rows| {
            for f in &list[rows] {
                let detail = f.about.map_or_else(|| f.path.clone(), |a| format!("{a}  ·  {}", f.path));
                if kit::list_row(ui, open.contains(&f.path), f.file(), &detail).clicked() {
                    click = Some(f.clone());
                }
            }
        });
        if !self.problems.is_empty() {
            kit::heading(ui, "Could not be opened");
            ScrollArea::vertical().id_salt("tuner problems").auto_shrink(false).show(ui, |ui| {
                for p in &self.problems {
                    note(ui, p);
                }
            });
        }
        if let Some(f) = click {
            if open.contains(&f.path) {
                self.sheets.retain(|s| s.0.path != f.path);
                self.count();
            } else if self.job.is_none() {
                self.job = Some(Job::start(ui.ctx(), move || {
                    let (sheets, problems) = tuner::open(&[f]);
                    if sheets.is_empty() { Err(problems.join("\n")) } else { Ok(Done::Opened(sheets, problems)) }
                }));
            }
        }
    }

    fn how(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if self.profile.title == Title::Forza {
                theme::card(ui, 14, |ui| {
                    ui.set_width(ui.available_width());
                    kit::heading(ui, "The folder mediapc");
                    if self.told.is_empty() {
                        note(ui, "Put into the game looks for the game and its folder mediapc and writes your changes there. If the folder is missing, it is made, and you read it here. The files in media stay untouched.");
                        note(ui, crate::placed::RULES);
                    } else {
                        ui.add(egui::Label::new(RichText::new(&self.told).size(12.5)).selectable(true).wrap());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Add finished mods").on_hover_text("Cars and mods you made on other pages, as ZIP").clicked() {
                            self.add_mods(shared);
                        }
                        if mods_folder().join("record.json").exists() && ui.button("Take these mods out").clicked() {
                            match torqsmith_formats::graphics::take_out(&mods_folder(), 0) {
                                Ok(n) => shared.status = format!("{n} files are as they were before"),
                                Err(e) => shared.error(e.to_string()),
                            }
                        }
                    });
                });
            }
            kit::heading(ui, "Into the game");
            note(ui, self.profile.install);
            kit::heading(ui, "What is changed");
            let lines: Vec<String> = self.sheets.iter().flat_map(|s| s.1.changes()).take(500).collect();
            if lines.is_empty() {
                note(ui, "Nothing yet.");
            }
            for l in lines {
                note(ui, &l);
            }
        });
    }
}

// ------------------------------------------------------------ the finished mod

/// A file with sounds, which of them change and how much, and all their names
type Louder = (Found, Option<Bank>, Vec<(usize, f32)>, Vec<String>);

struct Order {
    work: more::Work,
    profile: &'static Profile,
    name: String,
    sheets: Vec<(Found, Sheet)>,
    noises: Vec<Louder>,
    setups: Setups,
    pictures: Vec<(Found, PathBuf)>,
    intros: Vec<(Found, Intro)>,
}

impl Order {
    /// The files with their places in the mod, and a line for each change
    fn files(&self) -> Result<(Vec<(String, Vec<u8>)>, Vec<String>), String> {
        let mut lines: Vec<String> = self.sheets.iter().flat_map(|s| s.1.changes()).collect();
        let (mut more, new) = self.work.files()?;
        lines.extend(new);
        for (f, bank, which, names) in &self.noises {
            let mut data = f.at.read().map_err(|e| e.to_string())?;
            match bank {
                Some(bank) => bank.volume(&mut data, which, &self.setups).map_err(|e| format!("{}: {e}", f.path))?,
                None => data = soundbank::louder(f.file(), &data, which.first().map_or(1.0, |w| w.1)).map_err(|e| e.to_string())?,
            }
            let mut by: BTreeMap<String, Vec<&str>> = BTreeMap::new();
            for (i, v) in which {
                by.entry(if *v == 0.0 { "silent".into() } else { format!("volume {}", times(f64::from(*v))) }).or_default().extend(names.get(*i).map(String::as_str));
            }
            lines.extend(by.into_iter().map(|(how, list)| format!("`{}`: {how}: {}{}", f.file(), list.iter().take(40).copied().collect::<Vec<_>>().join(", "), if list.len() > 40 { format!(" and {} more", list.len() - 40) } else { String::new() })));
            more.push((f.clone(), data));
        }
        for (f, source) in &self.pictures {
            more.push((f.clone(), replaced(f.file(), &f.at.read().map_err(|e| e.to_string())?, source)?));
            lines.push(format!("`{}`: new picture from {}", f.file(), kit::file_name(source)));
        }
        for (f, intro) in &self.intros {
            match intro {
                Intro::Mine(p) => {
                    more.push((f.clone(), std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?));
                    lines.push(format!("`{}`: new video from {}", f.file(), kit::file_name(p)));
                }
                _ => lines.push(format!("`{}`: skipped at the start", f.file())),
            }
        }
        let files = tuner::build(self.profile, &self.name, &self.sheets, more).map_err(|e| e.to_string())?;
        Ok((files, lines))
    }

    fn guide(&self) -> String {
        let mut text = format!("{}\nFor {}\n\n{}\n{}\n", self.name, self.profile.name, self.profile.install, self.profile.note);
        let skipped: Vec<&str> = self.intros.iter().filter(|i| i.1 == Intro::Skip).map(|i| i.0.path.as_str()).collect();
        if !skipped.is_empty() {
            text += &format!("\nTo skip the start videos, give these files of the game another name, for example with .off at the end:\n{}\n", skipped.join("\n"));
        }
        if self.sheets.iter().any(|s| s.0.path.starts_with(OWN)) {
            text += "\nFiles under Your settings belong into your user folder, where the game keeps its settings.\n";
        }
        text
    }

    /// Writes everything into the game. If one file fails, all others are put back.
    fn install(&self, base: &Path, root: &Path) -> Result<Done, String> {
        let (files, lines) = self.files()?;
        let target = |path: &str| -> PathBuf {
            // Settings of the user are not in the folder of the game.
            self.sheets.iter().find(|s| s.0.path == path && path.starts_with(OWN)).and_then(|s| match &s.0.at {
                At::File(p) => Some(p.clone()),
                At::Inside(..) => None,
            }).unwrap_or_else(|| tuner::inside(root, path))
        };
        let title = self.profile.title;
        // What is in the game now was the first original, so it is taken out first.
        undo(base, title)?;
        let keep = base.join("Tuner").join(format!("{title:?}"));
        let fail = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        std::fs::create_dir_all(&keep).map_err(|e| fail(&keep, e))?;
        let there = title != Title::Forza || tuner::inside(root, "mediapc").is_dir();
        let mut done = Installed::default();
        let mut work = || -> Result<(), String> {
            for (i, (path, data)) in files.iter().enumerate() {
                let to = target(path);
                let old = if to.exists() {
                    let copy = keep.join(format!("{i}_{}", kit::file_name(&to)));
                    std::fs::copy(&to, &copy).map_err(|e| fail(&to, e))?;
                    Some(copy)
                } else {
                    None
                };
                if let Some(folder) = to.parent() {
                    done.made.extend(folder.ancestors().take_while(|f| !f.exists()).map(Path::to_owned));
                    std::fs::create_dir_all(folder).map_err(|e| fail(folder, e))?;
                }
                done.files.push((to.clone(), old));
                std::fs::write(&to, data).map_err(|e| fail(&to, e))?;
            }
            for (f, _) in self.intros.iter().filter(|i| i.1 == Intro::Skip) {
                if let At::File(p) = &f.at {
                    let off = p.with_file_name(format!("{}.off", kit::file_name(p)));
                    std::fs::rename(p, &off).map_err(|e| fail(p, e))?;
                    done.renamed.push((off, p.clone()));
                }
            }
            Ok(())
        };
        let result = work();
        let text = serde_json::to_vec_pretty(&done).map_err(|e| e.to_string())?;
        std::fs::write(record(base, title), text).map_err(|e| e.to_string())?;
        if let Err(e) = result {
            undo(base, title)?;
            return Err(format!("{e}. The game is as it was before"));
        }
        let notes = base.join("Tuner").join(format!("{}.zip", self.profile.name));
        journal::update(&notes, &lines);
        let text = if title == Title::Forza { told(root, there, &files.iter().map(|f| f.0.clone()).collect::<Vec<_>>()) } else { String::new() };
        Ok(Done::Installed(done.files.len() + done.renamed.len(), lines, text))
    }
}

fn mods_folder() -> PathBuf {
    store::folder().join("Tuner").join("ForzaMods")
}

/// What was done in the folder of the game, for the page
fn told(root: &Path, there: bool, files: &[String]) -> String {
    let folder = tuner::inside(root, "mediapc");
    let first = if there { format!("The folder mediapc was found and used: {}", folder.display()) } else { format!("The game had no folder mediapc, so it was made: {}\nThe game looks there first and takes the files of media for everything else. Take out removes it again.", folder.display()) };
    let more = if files.len() > 40 { format!("\nand {} more", files.len() - 40) } else { String::new() };
    format!("{first}\n\n{}{more}", files.iter().take(40).map(String::as_str).collect::<Vec<_>>().join("\n"))
}

/// The files of finished mods with their places in the game
fn finished(paths: &[PathBuf]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    for path in paths {
        let name = kit::file_name(path);
        let archive = torqsmith_formats::zip::Archive::open(path).map_err(|e| format!("{name}: {e}"))?;
        // Packages can have their own folder around mediapc.
        let inner = |n: &str| {
            let n = n.replace('\\', "/");
            let small = n.to_lowercase();
            small.match_indices("mediapc/").map(|m| m.0).find(|at| *at == 0 || small.as_bytes()[at - 1] == b'/').map(|at| format!("mediapc/{}", &n[at + 8..]))
        };
        let before = out.len();
        for e in archive.entries.iter().filter(|e| !e.name.ends_with(['/', '\\'])) {
            let Some(to) = inner(&e.name) else { continue };
            if [".exe", ".dll", ".bat", ".cmd", ".ps1", ".asi"].iter().any(|x| to.to_lowercase().ends_with(x)) {
                return Err(format!("{name} brings a program: {to}. Only files of the game are put into mediapc, so nothing was written."));
            }
            out.push((to, archive.extract(e).map_err(|x| format!("{name}: {x}"))?));
        }
        if out.len() == before {
            if !archive.entries.iter().any(|e| e.name.to_lowercase().ends_with(".carbin")) {
                return Err(format!("{name} is neither a car nor a mod with a folder mediapc."));
            }
            out.push((format!("mediapc/Cars/{name}"), std::fs::read(path).map_err(|e| format!("{name}: {e}"))?));
        }
    }
    Ok(out)
}

/// Files this page wrote before are not read again, or every change would count twice: the copy of the original takes their place.
fn originals(found: Vec<Found>, base: &Path, title: Title) -> Vec<Found> {
    let list: Installed = std::fs::read(record(base, title)).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
    found.into_iter().filter_map(|mut f| {
        let At::File(p) = &f.at else { return Some(f) };
        match list.files.iter().find(|l| l.0 == *p) {
            Some((_, None)) => None,
            Some((_, Some(old))) => {
                f.at = At::File(old.clone());
                Some(f)
            }
            None => Some(f),
        }
    }).collect()
}

/// Puts a game back as it was before. Without a record there is nothing to do.
fn undo(base: &Path, title: Title) -> Result<usize, String> {
    let path = record(base, title);
    let Ok(text) = std::fs::read(&path) else { return Ok(0) };
    let list: Installed = serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let fail = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    for (to, old) in &list.files {
        match old {
            Some(old) if old.exists() => _ = std::fs::copy(old, to).map_err(|e| fail(to, e))?,
            Some(old) => return Err(format!("The copy {} is missing, so {} stays as it is", old.display(), to.display())),
            None if to.exists() => std::fs::remove_file(to).map_err(|e| fail(to, e))?,
            None => {}
        }
    }
    // Folders that were made for the mod go as well, if nothing else is in them. The deepest come first.
    let mut made = list.made.clone();
    made.sort_by_key(|m| std::cmp::Reverse(m.components().count()));
    for m in made {
        let _ = std::fs::remove_dir(m);
    }
    for (now, before) in &list.renamed {
        // An update of the game may have brought the video back.
        if now.exists() && !before.exists() {
            std::fs::rename(now, before).map_err(|e| fail(now, e))?;
        }
    }
    std::fs::remove_file(&path).map_err(|e| fail(&path, e))?;
    Ok(list.files.len() + list.renamed.len())
}

impl ToolPage for GameTuner {
    fn open(&mut self, ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        if path.is_dir() {
            self.start(ctx, path);
        } else {
            self.open_files(ctx, vec![path]);
        }
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok(done) => self.take(done, shared),
                Err(e) => shared.error(e),
            }
        }
        if self.job.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let about = match &self.root {
                Some(root) if !root.as_os_str().is_empty() => format!("{}  ·  {}  ·  {} files open", self.profile.name, root.display(), self.sheets.len()),
                _ => format!("Change {} on your own computer: effects, cameras, menus, start videos and sounds.", self.profile.name),
            };
            theme::page_header(ui, "Game Tuner", &about, |ui| self.commands(ui, shared));
            if self.found.is_empty() && self.sheets.is_empty() {
                self.start_page(ui);
                return;
            }
            ui.horizontal(|ui| {
                let forza = self.profile.title == Title::Forza;
                for (tab, name) in [(Tab::Effects, "Effects"), (Tab::Camera, "Camera"), (Tab::Lamps, "Lamps"), (Tab::Particles, "Particles"), (Tab::Sky, "Sky and pictures"), (Tab::Menu, "Menu and intro"), (Tab::Sounds, "Sounds"), (Tab::Values, "All values"), (Tab::Files, "Files"), (Tab::Install, "Into the game")] {
                    if !forza && matches!(tab, Tab::Lamps | Tab::Particles | Tab::Sky) {
                        continue;
                    }
                    if kit::pivot(ui, self.tab == tab, name) {
                        self.tab = tab;
                        self.search.clear();
                    }
                }
            });
            ui.add_space(6.0);
            match self.tab {
                Tab::Effects => self.effects(ui, shared),
                Tab::Camera => self.cameras(ui, shared),
                Tab::Lamps => self.lamps(ui, shared),
                Tab::Particles => self.particles(ui, shared),
                Tab::Sky => self.sky(ui),
                Tab::Menu => self.menus(ui, shared),
                Tab::Sounds => self.sounds(ui),
                Tab::Values => self.all_values(ui),
                Tab::Files => self.files(ui),
                Tab::Install => self.how(ui, shared),
            }
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        if let Ok(car) = std::env::var("TORQSMITH_CAR") {
            self.preview.wait(Path::new(&car));
        }
        match std::env::var("TORQSMITH_DEMO").as_deref() {
            Ok("camera") => self.tab = Tab::Camera,
            Ok("lamps") => (self.tab, self.more.behaviour.flash, self.more.behaviour.warn) = (Tab::Lamps, true, true),
            Ok("particles") => (self.tab, self.more.effect) = (Tab::Particles, Some(0)),
            Ok("sky") => (self.tab, self.more.sky_on) = (Tab::Sky, true),
            Ok("menu") => self.tab = Tab::Menu,
            Ok("install") => (self.tab, self.told) = (Tab::Install, told(Path::new("/Games/ForzaHorizon6"), false, &["mediapc/Camera/CameraPhysics.xml".into(), "mediapc/Cars/_library/DefaultLightControllers.xml".into()])),
            Ok("sounds") => {
                self.noises = open_sounds(&self.found, &AtomicUsize::new(0), &AtomicBool::new(false)).0;
                self.volumes.insert(Noise::Transmission, 0.0);
                self.volumes.insert(Noise::Turbo, 1.8);
                self.tab = Tab::Sounds;
            }
            Ok(fx) if fx.starts_with("fx") => {
                let list = [Group::Rain, Group::TireSmoke, Group::DirtSpray, Group::Splash, Group::SnowSpray, Group::Backfire, Group::WaterStay, Group::Fog, Group::Headlights, Group::Snow, Group::Drops, Group::BrakeHeat];
                let g = list[fx[2..].parse::<usize>().unwrap_or(0) % list.len()];
                self.factors.insert(g, 3.0);
                self.preview.turn_to(preview::Look::Effect(g));
                self.preview.playing = false;
                self.apply();
            }
            Ok("values") => self.tab = Tab::Values,
            Ok("files") => self.tab = Tab::Files,
            _ => {
                self.factors = [(Group::Rain, 2.5), (Group::WaterStay, 3.0), (Group::TireSmoke, 2.0), (Group::Dirt, 0.0)].into();
                self.apply();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_changed_and_put_back() {
        let root = std::env::temp_dir().join(format!("torqsmith-install-{}", std::process::id()));
        let base = root.join("app");
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::create_dir_all(root.join("movies")).unwrap();
        std::fs::write(root.join("gta_sa.exe"), b"").unwrap();
        std::fs::write(root.join("movies/Logo.mpg"), b"\0\0\x01\xBA").unwrap();
        let text = "rain.amount 1.0\n";
        std::fs::write(root.join("data/particle.cfg"), text).unwrap();
        let mut t = GameTuner::new(Title::San);
        t.found = tuner::search(t.profile, &root, &mut |_| true);
        t.sheets = tuner::open(&t.found.iter().filter(|f| f.wanted()).cloned().collect::<Vec<_>>()).0;
        assert_eq!(t.sheets.len(), 1, "{:?}", t.found);
        t.root = Some(root.clone());
        t.factors.insert(Group::Rain, 3.0);
        t.intros.insert("movies/Logo.mpg".into(), Intro::Skip);
        t.apply();
        assert_eq!(t.changes(), 2);
        let read = || std::fs::read_to_string(root.join("data/particle.cfg")).unwrap();
        // Twice, so that the copy is still the file of the game and not of the first time.
        for _ in 0..2 {
            assert!(matches!(t.order().unwrap().install(&base, &root).unwrap(), Done::Installed(2, ..)));
            assert_eq!(read(), "rain.amount 3.0\n");
            assert!(!root.join("movies/Logo.mpg").exists());
        }
        assert_eq!(undo(&base, Title::San).unwrap(), 2);
        assert_eq!(read(), text);
        assert!(root.join("movies/Logo.mpg").exists() && undo(&base, Title::San).unwrap() == 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mediapc_is_made_and_removed() {
        let root = std::env::temp_dir().join(format!("torqsmith-forza-{}", std::process::id()));
        let (base, game) = (root.join("app"), root.join("game"));
        std::fs::create_dir_all(game.join("media/Camera")).unwrap();
        std::fs::write(game.join("media/Camera/CameraSettings.ini"), "[Photo]\nHoodFOV=50\n").unwrap();
        let look = || tuner::in_use(originals(tuner::search(Title::Forza.profile(), &game, &mut |_| true), &base, Title::Forza));
        let mut t = GameTuner::new(Title::Forza);
        t.found = look();
        t.sheets = tuner::open(&t.found).0;
        t.sheets[0].1.values[0].numbers[0].now = 70.0;
        let Done::Installed(1, _, text) = t.order().unwrap().install(&base, &game).unwrap() else { panic!() };
        assert!(text.contains("it was made"), "{text}");
        let new = game.join("mediapc/Camera/CameraSettings.ini");
        assert!(std::fs::read_to_string(&new).unwrap().contains("70"));
        // The next search opens the file of the game again and not the changed one.
        let again = look();
        assert!(again.len() == 1 && String::from_utf8(again[0].at.read().unwrap()).unwrap().contains("50"), "{again:?}");
        undo(&base, Title::Forza).unwrap();
        assert!(!game.join("mediapc").exists() && game.join("media/Camera/CameraSettings.ini").exists());
        // A car and a mod of other pages
        let (car, pack) = (root.join("POR_Test_20.zip"), root.join("mod.zip"));
        torqsmith_formats::zip_write::create_from(&car, vec![("POR_Test_20.carbin".into(), b"1".to_vec())]).unwrap();
        torqsmith_formats::zip_write::create_from(&pack, vec![("My mod/mediapc/UI/a.xaml".into(), b"2".to_vec()), ("readme.txt".into(), b"3".to_vec())]).unwrap();
        let files = finished(&[car, pack.clone()]).unwrap();
        assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["mediapc/Cars/POR_Test_20.zip", "mediapc/UI/a.xaml"]);
        torqsmith_formats::zip_write::create_from(&pack, vec![("mediapc/version.dll".into(), b"2".to_vec())]).unwrap();
        assert!(finished(&[pack]).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// With copies of real files: TORQSMITH_FH6 is a folder with mediapc in it
    #[test]
    fn forza_files_are_changed() {
        let Ok(root) = std::env::var("TORQSMITH_FH6").map(PathBuf::from) else { return };
        let mut t = GameTuner::new(Title::Forza);
        t.found = tuner::search(t.profile, &root, &mut |_| true);
        let (sheets, problems) = tuner::open(&t.found.iter().filter(|f| f.wanted()).cloned().collect::<Vec<_>>());
        t.sheets = sheets;
        t.more.extra = more::read(&t.found, &AtomicBool::new(false));
        let e = &t.more.extra;
        println!("{} files, {} with values, {} effects, {} lamps, {problems:?} {:?}", t.found.len(), t.sheets.len(), e.effects.len(), e.lights.len(), e.problems);
        assert!(e.effects.len() == 2 && e.lights.len() == 1 && e.menu.is_some());
        t.factors = [(Group::TireSmoke, 2.0), (Group::DirtSpray, 0.5)].into();
        t.more.behaviour.flash = true;
        t.more.scenes = t.found.iter().filter(|f| f.what == What::Scene).map(|f| f.path.clone()).collect();
        t.more.silent = tuner::menu_sounds(&t.more.extra.menu.as_ref().unwrap().1).into_iter().take(3).map(|m| m.0).collect();
        t.apply();
        let lamps = t.more.extra.lights[0].0.path.clone();
        for c in t.sheets.iter_mut().flat_map(|s| &mut s.1.colors).filter(|c| c.is_map() && c.name == "color_undiscovered_road_color") {
            c.now = [255, 0, 0, 255];
        }
        // The lamps are changed on two pages; both changes have to be in the one file.
        let twice = t.sheets.iter_mut().find(|s| s.0.path == lamps).and_then(|s| s.1.values.first_mut());
        twice.unwrap().numbers[0].now += 1.0;
        let (files, lines) = t.order().unwrap().files().unwrap();
        for f in &files {
            println!("{} {}", f.0, f.1.len());
        }
        println!("{}", lines.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
        let places: BTreeSet<String> = files.iter().map(|f| f.0.to_lowercase()).collect();
        assert!(places.len() == files.len(), "a file is there twice");
        for end in ["surface_smoke.pkfx", "surface_dust_trail.pkfx", "defaultlightcontrollers.xml", "ui4audio.xml", "mapincludemainroads.xml", "mapincludehudroads.xml"] {
            assert!(places.iter().any(|p| p.starts_with("mediapc/") && p.ends_with(end)), "{end} is missing");
        }
    }
}
