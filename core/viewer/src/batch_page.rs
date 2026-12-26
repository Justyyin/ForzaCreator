//! Batch Tool: the same work for many files at once.

use crate::{
    app::Shared,
    cli::target_path,
    creator_page::{self, Recipe},
    kit::{self, Job, Source, ToolPage, command},
    materials_page::game_combo,
    swatch_page,
    theme::{self, palette, strong},
};
use eframe::egui::{self, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use forzacreator_formats::{builder::Game, codec::Guid, convert::TARGETS, export, import, texture::Texture, zip_write};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

#[derive(Clone, Copy, PartialEq)]
enum Work {
    Swatchbins,
    Png,
    Dds,
    Modelbins,
    Glb,
    Fbx,
}

const WORK: [(Work, &str, &str); 6] = [
    (Work::Swatchbins, "Pictures to swatchbin", "PNG, JPG, TGA, BMP, WebP and DDS become textures for the game"),
    (Work::Png, "Textures to PNG", "Swatchbin and DDS files, also inside of car ZIPs"),
    (Work::Dds, "Textures to DDS", "Keeps the compression, so nothing is lost"),
    (Work::Modelbins, "3D models to modelbin", "FBX, OBJ, GLB and glTF, with materials from your library"),
    (Work::Glb, "Modelbins to GLB", "For Blender and most other 3D programs"),
    (Work::Fbx, "Modelbins to FBX", "For 3ds Max, Maya and others"),
];

impl Work {
    fn takes(self, name: &str) -> bool {
        let extension = name.rsplit_once('.').map_or("", |n| n.1).to_lowercase();
        match self {
            Work::Swatchbins => swatch_page::PICTURES.contains(&extension.as_str()),
            Work::Png | Work::Dds => ["swatchbin", "dds"].contains(&extension.as_str()),
            Work::Modelbins => import::EXTENSIONS.contains(&extension.as_str()),
            Work::Glb | Work::Fbx => extension == "modelbin",
        }
    }
    fn extension(self) -> &'static str {
        match self {
            Work::Swatchbins => "swatchbin",
            Work::Png => "png",
            Work::Dds => "dds",
            Work::Modelbins => "modelbin",
            Work::Glb => "glb",
            Work::Fbx => "fbx",
        }
    }
    /// Entries of a ZIP can be used directly.
    fn in_archives(self) -> bool {
        matches!(self, Work::Png | Work::Dds)
    }
}

#[derive(Clone)]
struct Options {
    work: Work,
    /// None: chosen by the name of the picture
    format: Option<u32>,
    mips: bool,
    game: Game,
    recipe: Recipe,
}

/// A file and its name in the output folder, without the extension
type Item = (Source, String);

struct Line {
    ok: bool,
    name: String,
    detail: String,
}

pub struct BatchPage {
    options: Options,
    items: Vec<Item>,
    log: Arc<Mutex<Vec<Line>>>,
    stop: Arc<AtomicBool>,
    job: Option<Job<PathBuf>>,
    message: String,
}

impl Default for BatchPage {
    fn default() -> Self {
        let options = Options { work: Work::Swatchbins, format: None, mips: true, game: Game::Fh6, recipe: Recipe::default() };
        Self { options, items: Vec::new(), log: Arc::default(), stop: Arc::default(), job: None, message: String::new() }
    }
}

/// Files, folders with everything in them, and ZIPs where they can be read directly
fn find(paths: &[PathBuf], work: Work) -> Vec<Item> {
    let stem = |name: &str| name.rsplit_once('.').map_or(name, |n| n.0).replace('\\', "/");
    let mut found = Vec::new();
    for (path, name) in zip_write::collect(paths).unwrap_or_default() {
        if work.takes(&name) {
            found.push((Source::File(path), stem(&name)));
        } else if work.in_archives() && kit::has_extension(&path, "zip") {
            for source in kit::sources(&path, |n| work.takes(n)).unwrap_or_default() {
                let Source::Zip(_, entry) = &source else { continue };
                let name = format!("{}/{}", stem(&name), stem(entry));
                found.push((source, name));
            }
        }
    }
    found
}

fn convert(source: &Source, target: &Path, o: &Options) -> Result<String, String> {
    let texture = || Texture::parse(&source.read()?).map_err(|e| e.to_string());
    match o.work {
        Work::Swatchbins => {
            let Source::File(path) = source else { return Err("Not a file".into()) };
            let (data, text) = swatch_page::picture_to_swatchbin(path, o.format, o.mips, Guid::random())?;
            kit::write_file(target, &data)?;
            Ok(text)
        }
        Work::Png => {
            let t = texture()?;
            kit::write_file(target, &t.decode().and_then(|i| i.to_png()).map_err(|e| e.to_string())?)?;
            Ok(format!("{} x {}", t.width, t.height))
        }
        Work::Dds => {
            let t = texture()?;
            kit::write_file(target, &t.to_dds())?;
            Ok(format!("{} x {}, {}", t.width, t.height, t.format_name()))
        }
        Work::Modelbins => {
            let Source::File(path) = source else { return Err("Not a file".into()) };
            creator_page::quick(path, o.game, &o.recipe, target)?;
            Ok("built and read back".into())
        }
        Work::Glb | Work::Fbx => {
            let Source::File(path) = source else { return Err("Not a file".into()) };
            let loaded = crate::loader::load(path, &|_| {}).map_err(|e| e.to_string())?;
            let view = crate::view::View::new(loaded, crate::view::Options::default());
            let kind = if o.work == Work::Glb { export::Kind::Glb } else { export::Kind::Fbx };
            let s = export::export(&view.loaded.scene, &view.export_items(false, false), target, kind, view.options.paint, &export::Choice::default()).map_err(|e| e.to_string())?;
            Ok(format!("{} meshes, {} triangles", s.meshes, s.triangles))
        }
    }
}

/// Works through the list on several threads.
fn run(items: &[Item], folder: &Path, o: &Options, log: &Mutex<Vec<Line>>, stop: &AtomicBool) {
    let next = AtomicUsize::new(0);
    let used = Mutex::new(std::collections::HashSet::new());
    // Compressing a texture and simplifying a model use several threads themselves.
    let own = matches!(o.work, Work::Modelbins | Work::Glb | Work::Fbx);
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(if own { 2 } else { 8 }).min(items.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((source, name)) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let work = || {
                        // "a.png" and "a.jpg" must not overwrite each other.
                        let free = |n: u32| if n == 0 { name.clone() } else { format!("{name}_{n}") };
                        let mut used = used.lock().map_err(|e| e.to_string())?;
                        let name = (0..).map(free).find(|n| used.insert(n.to_lowercase())).expect("endless");
                        drop(used);
                        let target = target_path(folder, &format!("{name}.{}", o.work.extension()))?;
                        std::fs::create_dir_all(target.parent().unwrap_or(folder)).map_err(|e| e.to_string())?;
                        convert(source, &target, o)
                    };
                    // One broken file must not end the whole run.
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                        .unwrap_or_else(|_| Err("The file could not be read because of an internal error".into()));
                    let (ok, detail) = result.map_or_else(|e| (false, e), |t| (true, t));
                    log.lock().expect("log").push(Line { ok, name: source.label(), detail });
                }
            });
        }
    });
}

impl ToolPage for BatchPage {
    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.add(&[path]);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(done) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match done {
                Ok(folder) => {
                    let log = self.log.lock().expect("log");
                    let failed = log.iter().filter(|l| !l.ok).count();
                    self.message = format!("{} files finished, {failed} failed", log.len());
                    shared.saved(&folder);
                }
                Err(e) => shared.error(e),
            }
        }
        let busy = self.job.is_some();
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let text = "The same work for many files at once. Drop files or folders here, choose what happens, and start.";
            theme::page_header(ui, "Batch Tool", text, |ui| {
                if command(ui, icon::FILE_PLUS, "Add files", "Choose several files", !busy) {
                    let files = rfd::FileDialog::new().pick_files().unwrap_or_default();
                    self.add(&files);
                }
                if command(ui, icon::FOLDER_PLUS, "Add folder", "Everything in a folder that fits", !busy)
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    self.add(&[folder]);
                }
                if command(ui, icon::TRASH, "Clear", "Empty the list", !busy && !self.items.is_empty()) {
                    self.items.clear();
                }
                theme::separator(ui);
                if command(ui, icon::PLAY, "Start", "Choose the output folder and start", !busy && !self.items.is_empty())
                    && let Some(folder) = rfd::FileDialog::new().set_title("Folder for the results").pick_folder()
                {
                    self.start(ui.ctx(), folder);
                }
                if command(ui, icon::STOP, "Stop", "Finish the files being worked on and stop", busy) {
                    self.stop.store(true, Ordering::Relaxed);
                }
                if busy {
                    ui.spinner();
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    self.message = format!("{} of {}", self.log.lock().expect("log").len(), self.items.len());
                }
                kit::status(ui, "", &self.message);
            });
            kit::columns(ui, &[1.0, 1.3, 1.3], |ui, i| match i {
                0 => {
                    ui.add_enabled_ui(!busy, |ui| self.settings(ui));
                }
                1 => self.list(ui, busy),
                _ => self.report(ui),
            });
        });
    }
}

impl BatchPage {
    fn add(&mut self, paths: &[PathBuf]) {
        if self.job.is_some() || paths.is_empty() {
            return;
        }
        let mut found = find(paths, self.options.work);
        // Files of another kind were dropped: change to the work that takes them.
        if found.is_empty() && self.items.is_empty()
            && let Some((work, list)) = WORK.iter().map(|w| (w.0, find(paths, w.0))).find(|w| !w.1.is_empty())
        {
            (self.options.work, found) = (work, list);
        }
        found.retain(|f| !self.items.iter().any(|i| i.0 == f.0));
        self.message = if found.is_empty() { "Nothing new that fits was found".into() } else { format!("{} files added", found.len()) };
        self.items.append(&mut found);
    }

    fn start(&mut self, ctx: &egui::Context, folder: PathBuf) {
        self.log.lock().expect("log").clear();
        self.stop = Arc::default();
        let (items, options, log, stop) = (self.items.clone(), self.options.clone(), self.log.clone(), self.stop.clone());
        self.job = Some(Job::start(ctx, move || {
            run(&items, &folder, &options, &log, &stop);
            folder
        }));
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.label(strong("What to do", 16.0));
        let o = &mut self.options;
        for (work, title, hint) in WORK {
            if ui.radio(o.work == work, title).on_hover_text(hint).clicked() && o.work != work {
                o.work = work;
                self.items.retain(|(s, _)| work.takes(&s.name()) && (work.in_archives() || matches!(s, Source::File(_))));
            }
        }
        let hint = WORK.iter().find(|w| w.0 == o.work).map_or("", |w| w.2);
        theme::caption(ui, hint, 12.0);
        match o.work {
            Work::Swatchbins => {
                kit::heading(ui, "Texture format");
                if ui.radio(o.format.is_none(), "By the name: normal maps BC5, others BC7").clicked() {
                    o.format = None;
                }
                for (plain, _, name, use_for) in forzacreator_formats::texture_write::FORMATS {
                    if ui.radio(o.format == Some(plain), format!("{name}: {use_for}")).clicked() {
                        o.format = Some(plain);
                    }
                }
                ui.checkbox(&mut o.mips, "Smaller copies for the distance (mip levels)");
            }
            Work::Modelbins => {
                kit::heading(ui, "Models");
                kit::row(ui, 100.0, "Target Game", |ui| game_combo(ui, "batch-game", &mut o.game, &TARGETS));
                recipe(ui, &mut o.recipe);
            }
            _ => {}
        }
    }

    fn list(&mut self, ui: &mut Ui, busy: bool) {
        ui.label(strong(format!("Files ({})", self.items.len()), 16.0));
        let mut remove = None;
        ScrollArea::vertical().id_salt("batch-files").auto_shrink(false).show_rows(ui, 30.0, self.items.len(), |ui, rows| {
            for i in rows {
                let (source, name) = &self.items[i];
                if kit::list_row(ui, false, &source.label(), "").on_hover_text(format!("{name}.{}", self.options.work.extension())).secondary_clicked() {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove.filter(|_| !busy) {
            self.items.remove(i);
        }
    }

    fn report(&self, ui: &mut Ui) {
        ui.label(strong("Result", 16.0));
        let log = self.log.lock().expect("log");
        let p = palette(ui);
        ScrollArea::vertical().id_salt("batch-log").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            for line in log.iter() {
                let (symbol, color) = if line.ok { (icon::CHECK_CIRCLE, p.success) } else { (icon::X_CIRCLE, p.critical) };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(symbol).color(color));
                    ui.label(&line.name);
                    ui.label(RichText::new(&line.detail).size(12.0).color(p.secondary));
                });
            }
        });
    }
}

/// Settings of a model that is built without the Modelbin Creator
pub fn recipe(ui: &mut Ui, r: &mut Recipe) -> bool {
    let before = r.clone();
    ui.checkbox(&mut r.auto_lods, "Calculate the lower levels").on_hover_text("Makes a simpler model for every level. Objects named _LOD0 to _LOD5 keep their own.");
    ui.checkbox(&mut r.interior, "Interior part").on_hover_text("No snow, dirt and rain on seats and dashboard");
    ui.checkbox(&mut r.livery, "Takes liveries");
    ui.checkbox(&mut r.shadows, "Cast shadows");
    kit::row(ui, 100.0, "Scale", |ui| kit::number32(ui, &mut r.scale, 100.0));
    *r != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_files_are_converted_and_broken_ones_reported() {
        let folder = std::env::temp_dir().join(format!("forzacreator-batch-{}", std::process::id()));
        let (input, output) = (folder.join("in"), folder.join("out"));
        std::fs::create_dir_all(input.join("sub")).unwrap();
        let picture = image::RgbImage::from_fn(16, 16, |x, y| image::Rgb([(x * 16) as u8, (y * 16) as u8, 90]));
        for name in ["a.png", "a.bmp", "sub/b_normal.tga"] {
            picture.save(input.join(name)).unwrap();
        }
        std::fs::write(input.join("broken.png"), "no picture").unwrap();
        std::fs::write(input.join("text.txt"), "no picture").unwrap();
        let mut page = BatchPage::default();
        page.add(std::slice::from_ref(&input));
        assert_eq!(page.items.len(), 4);
        page.add(std::slice::from_ref(&input));
        assert_eq!(page.items.len(), 4);
        run(&page.items, &output, &page.options, &page.log, &page.stop);
        let failed = page.log.lock().unwrap().iter().filter(|l| !l.ok).count();
        assert_eq!((page.log.lock().unwrap().len(), failed), (4, 1));

        // And back, from a ZIP this time
        let zip = folder.join("textures.zip");
        zip_write::create(&zip, &zip_write::collect(std::slice::from_ref(&output)).unwrap()).unwrap();
        let items = find(&[zip], Work::Png);
        assert_eq!(items.len(), 3);
        let options = Options { work: Work::Png, ..page.options.clone() };
        let log = Mutex::default();
        run(&items, &folder.join("back"), &options, &log, &AtomicBool::new(false));
        assert!(log.into_inner().unwrap().iter().all(|l| l.ok));
        let formats: Vec<u32> = items.iter().map(|i| Texture::parse(&i.0.read().unwrap()).unwrap().format).collect();
        assert_eq!(formats.iter().filter(|f| **f == 83).count(), 1, "{formats:?}");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
