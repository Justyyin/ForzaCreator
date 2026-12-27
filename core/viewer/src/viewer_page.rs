//! 3D Viewer. Its commands sit in the title bar, as in the Windows version.

use crate::{
    app::Shared,
    camera::Mode,
    compare::ComparePanel,
    data::Page,
    edit::{Grab, Tool},
    kit::{self, Watch},
    motion_panel::{self, MotionPanel},
    neon_panel::{NeonPanel, Outcome},
    loader::{self, Loaded},
    logos,
    render::{Renderer, Shading},
    uv_panel::{self, UvPanel},
    theme::{self, COMPACT, Kind, menu_item, palette, sized_button, strong},
    view::{MeshId, Options, SCENES, View},
};
use eframe::{
    egui::{
        self, Align2, Color32, FontId, Key, Modifiers, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
    },
    egui_wgpu, wgpu,
};
use egui_phosphor::regular as icon;
use torqsmith_formats::{
    export,
    glam::{Mat4, Vec2, Vec3},
    obj,
    scene::file_name,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
};

enum Message {
    Progress(String),
    Loaded(PathBuf, Box<Result<Loaded, String>>),
    /// An animation for the open car
    Animation(PathBuf),
}

#[derive(Default)]
struct Node {
    children: BTreeMap<String, Node>,
    model: Option<usize>,
}

/// One opened file.
struct Tab {
    path: PathBuf,
    view: View,
    tree: Node,
    open_nodes: HashSet<String>,
    motion: MotionPanel,
    watch: Watch,
}

pub struct ViewerPage {
    page: Page,
    gpu: egui_wgpu::RenderState,
    renderer: Renderer,
    pictures: Vec<egui::TextureId>,
    split: Split,
    tabs: Vec<Tab>,
    active: usize,
    options: Options,
    upload: bool,
    redraw: bool,
    frame_all: bool,
    aspect: f32,
    panel_open: bool,
    whole_model: bool,
    filter: String,
    messages: (Sender<Message>, Receiver<Message>),
    loading: Option<String>,
    show_notes: bool,
    show_logos: bool,
    /// The light before a single wheel was shown
    light_before: Option<[f32; 2]>,
    tool: Option<Tool>,
    grab: Option<Grab>,
    drags: u32,
    /// Asked before unsaved changes are lost
    closing: Option<Closing>,
    show_uv: bool,
    uv: UvPanel,
    exporting: ExportOptions,
    show_export: bool,
    /// Saved files that are read again
    waiting: Vec<PathBuf>,
    /// Point the camera turns around while dragging
    pivot: Option<Vec3>,
    /// Movement that goes on after letting go
    spin: Vec2,
    settings_open: bool,
    settings_tab: SettingsTab,
    snap: bool,
    compare: ComparePanel,
    neon: NeonPanel,
    /// Folder of the game, for the tires all cars share
    game: Option<PathBuf>,
}

/// Choices of the window "Export Options"
#[derive(Clone, PartialEq)]
struct ExportOptions {
    choice: export::Choice,
    /// All levels of detail instead of the shown one
    all_lods: bool,
    scale: f32,
    /// Z instead of Y points up
    z_up: bool,
    /// One file for every part of the car
    parts: bool,
    bones: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self { choice: export::Choice::default(), all_lods: false, scale: 1.0, z_up: false, parts: false, bones: false }
    }
}

impl ExportOptions {
    fn matrix(&self) -> Mat4 {
        let turn = if self.z_up { Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) } else { Mat4::IDENTITY };
        turn * Mat4::from_scale(Vec3::splat(self.scale))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Split {
    Off,
    /// The saved file next to the changed one
    Original,
    /// The model from above, the front and the side next to it
    Sides,
    /// Another open file next to this one, seen from the same place
    Files,
}

impl Split {
    /// Places of the panes. The first one is the main view.
    fn panes(self, all: Rect) -> Vec<Rect> {
        const GAP: f32 = 2.0;
        let part = |x: [f32; 2], y: [f32; 2]| {
            let at = |t: egui::Vec2| all.min + t * all.size();
            Rect::from_min_max(at(vec2(x[0], y[0])), at(vec2(x[1], y[1])))
        };
        let cut = |mut r: Rect, left: bool, top: bool| {
            r.min += vec2(if left { GAP } else { 0.0 }, if top { GAP } else { 0.0 });
            r
        };
        match self {
            Split::Off => vec![all],
            Split::Original | Split::Files => vec![cut(part([0.5, 1.0], [0.0, 1.0]), true, false), part([0.0, 0.5], [0.0, 1.0])],
            Split::Sides => {
                let side = |i: f32| cut(part([0.68, 1.0], [i / 3.0, (i + 1.0) / 3.0]), true, i > 0.0);
                vec![part([0.0, 0.68], [0.0, 1.0]), side(0.0), side(1.0), side(2.0)]
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SettingsTab {
    Scene,
    Camera,
    Lighting,
    Neon,
    Animation,
    Weather,
    Post,
    Render,
}

#[derive(Clone, Copy, PartialEq)]
enum Closing {
    Tab(usize),
    All,
    Reload,
}

impl ViewerPage {
    /// `page` is the page of the menu it belongs to.
    pub fn new(gpu: egui_wgpu::RenderState, page: Page) -> Self {
        Self {
            page,
            renderer: Renderer::new(&gpu.device, &gpu.queue),
            gpu,
            pictures: Vec::new(),
            split: Split::Off,
            tabs: Vec::new(),
            active: 0,
            options: Options::default(),
            upload: false,
            redraw: true,
            frame_all: false,
            aspect: 1.6,
            panel_open: true,
            whole_model: false,
            filter: String::new(),
            messages: channel(),
            loading: None,
            show_notes: false,
            show_logos: false,
            light_before: None,
            tool: None,
            grab: None,
            drags: 0,
            closing: None,
            show_uv: false,
            uv: UvPanel::default(),
            exporting: ExportOptions::default(),
            show_export: false,
            waiting: Vec::new(),
            pivot: None,
            spin: Vec2::ZERO,
            settings_open: true,
            settings_tab: SettingsTab::Scene,
            snap: false,
            compare: ComparePanel::default(),
            neon: NeonPanel::default(),
            game: None,
        }
    }

    pub fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.loading.is_some() {
            return;
        }
        if motion_panel::is_animation(&path) {
            let _ = self.messages.0.send(Message::Animation(path));
            return;
        }
        self.loading = Some(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        let (sender, ctx, game) = (self.messages.0.clone(), ctx.clone(), self.game.clone());
        std::thread::spawn(move || {
            let progress = {
                let (sender, ctx) = (sender.clone(), ctx.clone());
                move |text| {
                    let _ = sender.send(Message::Progress(text));
                    ctx.request_repaint();
                }
            };
            // A bug in a file reader must not leave the window waiting forever.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| loader::load_with(&path, game.as_deref(), &progress)));
            let result = match result {
                Ok(result) => result.map_err(|e| e.to_string()),
                Err(_) => Err("The file could not be read because of an internal error".into()),
            };
            let _ = sender.send(Message::Loaded(path, Box::new(result)));
            ctx.request_repaint();
        });
    }

    /// Reads the shown file again when another program has saved it.
    fn follow(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if !shared.settings.live || self.loading.is_some() {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        if !tab.watch.changed(ctx) {
            return;
        }
        if tab.view.edits.is_empty() {
            let path = tab.path.clone();
            self.open(ctx, path);
        } else {
            shared.status = "The file was changed by another program. Save or discard your changes, then reload it.".into();
        }
    }

    pub fn receive(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        self.follow(ctx, shared);
        self.next_waiting(ctx);
        let game = shared.settings.game_paths.get("FH6").filter(|p| !p.is_empty()).map(PathBuf::from);
        if self.game != game {
            self.game = game;
        }
        while let Ok(message) = self.messages.1.try_recv() {
            match message {
                Message::Progress(text) => self.loading = Some(text),
                Message::Animation(path) => {
                    let Some(tab) = self.tabs.get_mut(self.active) else {
                        shared.error("Open the car first, then its animation.");
                        continue;
                    };
                    let data = std::fs::read(&path).map_err(|e| e.to_string());
                    let name = kit::file_name(&path);
                    match data.and_then(|data| tab.motion.load(&mut tab.view, &name, &data)) {
                        Ok(text) => shared.status = text,
                        Err(e) => shared.error(e),
                    }
                    (self.settings_open, self.settings_tab, self.redraw) = (true, SettingsTab::Animation, true);
                }
                Message::Loaded(path, result) => {
                    self.loading = None;
                    match *result {
                        Ok(loaded) if loaded.scene.models.is_empty() => {
                            shared.error("The file contains no models. Textures open in the Swatchbin Editor.");
                        }
                        Ok(loaded) => self.add(shared, path, loaded),
                        Err(e) => shared.error(e),
                    }
                }
            }
        }
    }

    fn add(&mut self, shared: &mut Shared, path: PathBuf, loaded: Loaded) {
        let mut tree = Node::default();
        let tire = |m: usize| loaded.scene.instances.iter().any(|i| i.model == m && i.wheel.is_some());
        for (i, model) in loaded.scene.models.iter().enumerate().filter(|(i, _)| !tire(*i)) {
            let mut node = &mut tree;
            for part in model.path.split('/').filter(|p| !p.is_empty()) {
                node = node.children.entry(part.to_owned()).or_default();
            }
            node.model = Some(i);
        }
        shared.status = match loaded.warnings.len() {
            0 => format!("Opened {}.", loaded.scene.title),
            n => format!("Opened {} with {n} note(s), see View > Notes.", loaded.scene.title),
        };
        let mut view = View::new(loaded, self.options.clone());
        view.whole_model = self.whole_model;
        self.options.lod = view.options.lod;
        // Opening a file again replaces its tab and keeps the point of view.
        let old = self.tabs.iter().position(|t| t.path == path).map(|i| self.tabs.remove(i));
        self.frame_all = old.is_none();
        let mut open_nodes = HashSet::from([String::new()]);
        if let Some(old) = old {
            view.camera = old.view.camera;
            view.neon = old.view.neon;
            view.factory = old.view.factory.filter(|f| *f < view.loaded.scene.extras.paints.len());
            open_nodes = old.open_nodes;
        }
        self.tabs.push(Tab { watch: Watch::new(&path), path, view, tree, open_nodes, motion: MotionPanel::default() });
        self.activate(self.tabs.len() - 1);
    }

    fn activate(&mut self, index: usize) {
        self.active = index;
        self.upload = true;
        self.redraw = true;
    }

    /// Closes or reloads; asks first when changes would be lost.
    fn close_asking(&mut self, ctx: &egui::Context, what: Closing) {
        let dirty = |t: &Tab| !t.view.edits.is_empty();
        let lost = match what {
            Closing::Tab(i) => self.tabs.get(i).is_some_and(dirty),
            Closing::All => self.tabs.iter().any(dirty),
            Closing::Reload => self.tabs.get(self.active).is_some_and(dirty),
        };
        if lost { self.closing = Some(what) } else { self.finish_closing(ctx, what) }
    }

    fn finish_closing(&mut self, ctx: &egui::Context, what: Closing) {
        match what {
            Closing::Tab(i) => self.close(i),
            Closing::All => self.tabs.clear(),
            Closing::Reload => {
                if let Some(path) = self.tabs.get(self.active).map(|t| t.path.clone()) {
                    self.open(ctx, path);
                }
            }
        }
    }

    fn ask_before_closing(&mut self, ctx: &egui::Context) {
        let Some(what) = self.closing else { return };
        let answer = kit::dialog(ctx, "Unsaved changes", "Discard changes", true, |ui| {
            ui.label("The file was changed. Without saving, these changes are lost.");
        });
        if let Some(discard) = answer {
            self.closing = None;
            if discard {
                self.finish_closing(ctx, what);
            }
        }
    }

    fn save(&mut self, ctx: &egui::Context, shared: &mut Shared, elsewhere: bool) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let files = match tab.view.changed_files() {
            Ok(files) if files.is_empty() => {
                shared.status = "There are no changes to save.".into();
                return;
            }
            Ok(files) => files,
            Err(e) => return shared.error(e),
        };
        if elsewhere {
            let target = if let [(source, _)] = &files[..] {
                let name = source.name();
                let extension = name.rsplit_once('.').map_or("modelbin", |n| n.1).to_owned();
                kit::pick_save(&name, "Forza", &extension).map(|p| vec![p])
            } else {
                let folder = rfd::FileDialog::new().set_title("Folder for the changed files").pick_folder();
                folder.map(|f| files.iter().map(|(s, _)| f.join(s.name())).collect())
            };
            let Some(targets) = target else { return };
            for (path, (_, bytes)) in targets.iter().zip(&files) {
                if let Err(e) = kit::write_file(path, bytes) {
                    return shared.error(e);
                }
                shared.saved(path);
            }
            return;
        }
        if let Err(e) = write_changes(&files) {
            return shared.error(e);
        }
        let path = tab.path.clone();
        shared.saved(&path);
        self.open(ctx, path);
    }

    /// Saves every open file with changes. The files stay open; their changes are now part of them.
    fn save_all(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let changed: Vec<usize> = (0..self.tabs.len()).filter(|i| !self.tabs[*i].view.edits.is_empty()).collect();
        let mut saved = Vec::new();
        for i in changed {
            let tab = &self.tabs[i];
            match tab.view.changed_files().and_then(|files| write_changes(&files)) {
                Ok(()) => saved.push(tab.path.clone()),
                Err(e) => {
                    shared.error(format!("{}: {e}", kit::file_name(&tab.path)));
                    break;
                }
            }
        }
        saved.iter().for_each(|p| shared.saved(p));
        self.waiting.extend(saved);
        self.next_waiting(ctx);
    }

    /// Reads the next saved file again; one file is read at a time.
    fn next_waiting(&mut self, ctx: &egui::Context) {
        if self.loading.is_none()
            && let Some(path) = self.waiting.pop()
        {
            self.open(ctx, path);
        }
    }

    fn close(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.tabs.remove(index);
            self.activate(self.active.min(self.tabs.len().saturating_sub(1)));
        }
    }

    fn tab(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    fn pick_file(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let dialog = rfd::FileDialog::new().add_filter(self.page.tool().title, crate::data::viewer_files(self.page)).add_filter("All files", &["*"]);
        if let Some(file) = dialog.pick_file() {
            shared.remember(&file, self.page);
            self.open(ctx, file);
        }
    }

    fn pick_folder(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            shared.remember(&folder, self.page);
            self.open(ctx, folder);
        }
    }

    fn export(&mut self, shared: &mut Shared, only_selected: bool, extension: &str) {
        let color = if self.options.single_color { self.options.color } else { self.options.paint };
        let Some(tab) = self.tabs.get(self.active) else { return };
        let options = &self.exporting;
        let matrix = options.matrix();
        let mut items = tab.view.export_items(only_selected, options.all_lods);
        items.iter_mut().for_each(|i| i.transform = matrix * i.transform);
        if items.is_empty() {
            shared.error(if only_selected { "Select a part first." } else { "Nothing is visible." });
            return;
        }
        let title = &tab.view.loaded.scene.title;
        let name = title.rsplit_once('.').map_or(title.as_str(), |(n, _)| n);
        let label = extension.to_uppercase();
        let Some(path) = kit::pick_save(&format!("{name}.{extension}"), &label, extension) else { return };
        let scene = &tab.view.loaded.scene;
        let mut files: BTreeMap<PathBuf, Vec<obj::Item>> = BTreeMap::new();
        for item in items {
            let file = if options.parts {
                let part = file_name(&scene.models[item.model].path);
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                path.with_file_name(format!("{stem}_{}.{extension}", part.rsplit_once('.').map_or(part, |p| p.0)))
            } else {
                path.clone()
            };
            files.entry(file).or_default().push(item);
        }
        // The question of the save window was only about the chosen name.
        let taken = files.keys().filter(|f| **f != path && f.exists()).count();
        if taken > 0 {
            return shared.error(format!("{taken} of the files for the parts already exist in this folder. Choose an empty folder."));
        }
        let choice = export::Choice { bones: options.bones.then_some(matrix), ..options.choice.clone() };
        let mut total = obj::Summary::default();
        for (path, items) in &files {
            let result = match extension {
                "fbx" => export::export(scene, items, path, export::Kind::Fbx, color, &choice),
                "glb" => export::export(scene, items, path, export::Kind::Glb, color, &choice),
                _ => obj::export(scene, items, path, color),
            };
            match result {
                Ok(summary) => {
                    total.meshes += summary.meshes;
                    total.triangles += summary.triangles;
                    total.textures += summary.textures;
                    total.warnings.extend(summary.warnings);
                }
                Err(e) => return shared.error(format!("{}: {e}", path.display())),
            }
        }
        if let Some(first) = files.keys().next() {
            shared.saved(first);
        }
        let place = if files.len() == 1 { path.display().to_string() } else { format!("{} files", files.len()) };
        shared.status =
            format!("Exported {} meshes, {} triangles, {} textures to {place}", total.meshes, total.triangles, total.textures);
        if !total.warnings.is_empty() {
            let list = total.warnings.iter().take(5).cloned().collect::<Vec<_>>().join("\n");
            shared.error(format!("The model was exported, but {} textures are missing:\n{list}", total.warnings.len()));
        }
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let o = &mut self.exporting;
        egui::Window::new("Export Options").open(&mut self.show_export).resizable(false).default_width(330.0).show(ctx, |ui| {
            ui.checkbox(&mut o.all_lods, "All levels of detail").on_hover_text("Otherwise only the level that is shown");
            ui.checkbox(&mut o.parts, "One file for every model").on_hover_text("The names of the models are added to the file name");
            ui.checkbox(&mut o.z_up, "Z points up").on_hover_text("Turns the model for programs that do not do this themselves");
            ui.horizontal(|ui| {
                ui.label("Scale");
                ui.add(egui::DragValue::new(&mut o.scale).speed(0.01).range(0.0001..=10_000.0).max_decimals(4));
                for (label, value) in [("Meters", 1.0), ("Centimeters", 100.0)] {
                    ui.selectable_value(&mut o.scale, value, label);
                }
            });
            theme::line(ui);
            ui.label(RichText::new("FBX and GLB").size(12.0).color(palette(ui).secondary));
            ui.horizontal(|ui| {
                for (i, on) in o.choice.channels.iter_mut().enumerate() {
                    ui.checkbox(on, format!("UV{i}"));
                }
            });
            ui.checkbox(&mut o.choice.colors, "Vertex colors");
            ui.checkbox(&mut o.choice.textures, "Textures");
            ui.checkbox(&mut o.bones, "Bones").on_hover_text("Adds the skeleton. Every mesh hangs on its bone.");
            theme::line(ui);
            if theme::button(ui, "", "Default Values", Kind::Standard).clicked() {
                *o = ExportOptions::default();
            }
        });
    }

    fn screenshot(&mut self, shared: &mut Shared) {
        let Some(path) = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name("Screenshot.png").save_file() else {
            return;
        };
        let result = self.renderer.read_image().and_then(|i| i.to_png().map_err(|e| e.to_string()));
        match result.and_then(|png| std::fs::write(&path, png).map_err(|e| e.to_string())) {
            Ok(()) => shared.saved(&path),
            Err(e) => shared.error(e),
        }
    }

    // ------------------------------------------------------------ title bar

    pub fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        let has_model = !self.tabs.is_empty();
        let selected = self.tabs.get(self.active).is_some_and(|t| t.view.selected.is_some());
        let labels = ui.available_width() > 900.0;
        let text = |t: &'static str| if labels { t } else { "" };
        // The commands with a hint lose their label first.
        let roomy = ui.available_width() > 1080.0;
        let hinted = |t: &'static str| if roomy { t } else { "" };
        ui.spacing_mut().item_spacing.x = 2.0;

        theme::menu(ui, icon::FILE_ARROW_UP, text("Open"), COMPACT, |ui| {
            if menu_item(ui, icon::FILE_ARROW_UP, "Open Files...").clicked() {
                self.pick_file(&ctx, shared);
                ui.close();
            }
            if menu_item(ui, icon::FOLDER_OPEN, "Open Folder...").clicked() {
                self.pick_folder(&ctx, shared);
                ui.close();
            }
        })
        .on_hover_text("Open files");
        let dirty = self.tabs.iter().any(|t| !t.view.edits.is_empty());
        ui.add_enabled_ui(dirty, |ui| {
            theme::menu(ui, icon::FLOPPY_DISK, text("Save"), COMPACT, |ui| {
                if menu_item(ui, icon::FLOPPY_DISK, "Save").clicked() {
                    self.save(&ctx, shared, false);
                    ui.close();
                }
                if menu_item(ui, icon::FLOPPY_DISK_BACK, "Save As...").clicked() {
                    self.save(&ctx, shared, true);
                    ui.close();
                }
                if menu_item(ui, icon::FLOPPY_DISK, "Save All").on_hover_text("Every open file with changes").clicked() {
                    self.save_all(&ctx, shared);
                    ui.close();
                }
            })
            .on_hover_text("Write the changes into their files");
        });
        if let Some(tab) = self.tabs.get_mut(self.active) {
            let history = &tab.view.history;
            for (symbol, hint, possible, back) in [
                (icon::ARROW_COUNTER_CLOCKWISE, "Undo", history.can_undo(), true),
                (icon::ARROW_CLOCKWISE, "Redo", history.can_redo(), false),
            ] {
                ui.add_enabled_ui(possible, |ui| {
                    if sized_button(ui, symbol, "", Kind::Ghost, vec2(0.0, COMPACT)).on_hover_text(hint).clicked() {
                        tab.view.step(back);
                        self.redraw = true;
                    }
                });
            }
        }
        ui.add_enabled_ui(has_model, |ui| {
            let small = |ui: &mut Ui, symbol, label, hint: &str| {
                sized_button(ui, symbol, label, Kind::Ghost, vec2(0.0, COMPACT)).on_hover_text(hint).clicked()
            };
            if small(ui, icon::X, hinted("Close Selected"), "Close the current file") {
                self.close_asking(&ctx, Closing::Tab(self.active));
            }
            if small(ui, icon::TRASH, hinted("Close All"), "Close all files") {
                self.close_asking(&ctx, Closing::All);
            }
            if small(ui, icon::ARROWS_CLOCKWISE, hinted("Reload"), "Read the current file again") {
                self.close_asking(&ctx, Closing::Reload);
            }
            theme::separator(ui);
            theme::menu(ui, icon::EXPORT, text("Export"), COMPACT, |ui| {
                if menu_item(ui, icon::CAMERA, "Screenshot (PNG)...").clicked() {
                    self.screenshot(shared);
                    ui.close();
                }
                if menu_item(ui, icon::SLIDERS_HORIZONTAL, "Export Options...").clicked() {
                    self.show_export = true;
                    ui.close();
                }
                theme::line(ui);
                for (label, extension) in [("FBX", "fbx"), ("GLB", "glb"), ("OBJ", "obj")] {
                    if menu_item(ui, icon::EXPORT, &format!("{label}: Export Scene")).clicked() {
                        self.export(shared, false, extension);
                        ui.close();
                    }
                    ui.add_enabled_ui(selected, |ui| {
                        if menu_item(ui, icon::EXPORT, &format!("{label}: Export Selected")).clicked() {
                            self.export(shared, true, extension);
                            ui.close();
                        }
                    });
                }
            });
            theme::separator(ui);
            theme::menu(ui, icon::FUNNEL, text("Filter"), COMPACT, |ui| {
                ui.add_enabled_ui(selected, |ui| {
                    if menu_item(ui, icon::EYE_SLASH, "Hide Selected").clicked() {
                        self.change(View::hide_selected);
                    }
                    if menu_item(ui, icon::CORNERS_OUT, "Isolate Selected").clicked() {
                        self.change(View::isolate_selected);
                    }
                });
                if menu_item(ui, icon::EYE, "Unhide Hidden").clicked() {
                    self.change(|v| v.hidden.clear());
                }
                theme::line(ui);
                ui.checkbox(&mut self.options.upgrades, "Upgrade parts");
                ui.checkbox(&mut self.options.helpers, "Helper models");
            });
            theme::separator(ui);
            theme::flyout(ui, icon::PALETTE, text("Materials"), COMPACT, |ui| {
                let mut materials = !self.options.single_color;
                ui.checkbox(&mut materials, "Show materials and textures");
                self.options.single_color = !materials;
                ui.add_enabled_ui(materials, |ui| {
                    ui.horizontal(|ui| {
                        color_button(ui, &mut self.options.paint);
                        ui.label("Car paint color");
                    });
                });
                logos::disc_choice(ui, &mut self.options.disc);
                if menu_item(ui, icon::IMAGE, "Logos and Emblems...").clicked() {
                    self.show_logos = true;
                    ui.close();
                }
                theme::line(ui);
                self.factory_paints(ui);
                ui.checkbox(&mut self.show_uv, "UV Maps").on_hover_text("Texture layout of the selected mesh");
            });
            let wheels = self.tabs.get(self.active).map(|t| t.view.wheels()).unwrap_or_default();
            ui.add_enabled_ui(!wheels.is_empty(), |ui| {
                theme::menu(ui, icon::TIRE, text("Wheels"), COMPACT, |ui| {
                    for (wheel, name) in &wheels {
                        if menu_item(ui, icon::TIRE, name).clicked() {
                            let light = self.tabs.get_mut(self.active).map(|t| t.view.show_wheel(*wheel, 1.0));
                            self.light_before.get_or_insert(self.options.light);
                            self.options.light[0] = light.unwrap_or(self.options.light[0]);
                            self.redraw = true;
                            self.frame_all = true;
                            ui.close();
                        }
                    }
                    theme::line(ui);
                    if menu_item(ui, icon::EYE, "Whole File").clicked() {
                        self.change(|v| v.hidden.clear());
                        self.options.light = self.light_before.take().unwrap_or(self.options.light);
                        self.frame_all = true;
                        ui.close();
                    }
                });
            });
            theme::separator(ui);
            theme::flyout(ui, icon::EYE, text("View"), COMPACT, |ui| {
                for lod in 0..6 {
                    let available = self.tabs.get(self.active).is_some_and(|t| t.view.has_lod(lod));
                    ui.add_enabled_ui(available, |ui| ui.radio_value(&mut self.options.lod, lod, format!("LOD {lod}")));
                }
                theme::line(ui);
                ui.checkbox(&mut self.options.shadows, "Shadows");
                let found = self.tabs.get(self.active).map_or([false; 4], |t| {
                    let extras = &t.view.loaded.scene.extras;
                    [!extras.lights.is_empty(), !extras.locators.is_empty(), !extras.physics.is_empty(), !t.view.bones().is_empty()]
                });
                let o = &mut self.options;
                let toggles =
                    [("Lights", &mut o.lights), ("Locators", &mut o.locators), ("Physics", &mut o.physics), ("Skeletons", &mut o.skeleton)];
                for ((label, value), found) in toggles.into_iter().zip(found) {
                    let response = ui.add_enabled(found, egui::Checkbox::new(value, label));
                    response.on_disabled_hover_text("The open file contains none");
                }
                let tab = self.tabs.get_mut(self.active);
                let has_damage = |t: &Tab| t.view.loaded.scene.models.iter().any(|m| m.model.meshes.iter().any(|m| m.damaged.is_some()));
                let possible = tab.as_ref().is_some_and(|t| has_damage(t));
                let mut damaged = tab.as_ref().is_some_and(|t| t.view.loaded.damaged);
                let response = ui.add_enabled(possible, egui::Checkbox::new(&mut damaged, "Damage Model"));
                if response.on_hover_text("The parts as they look after a heavy crash").on_disabled_hover_text("The open file contains none").changed()
                    && let Some(tab) = tab
                {
                    tab.view.loaded.damaged = damaged;
                    self.upload = true;
                }
                theme::line(ui);
                ui.checkbox(&mut self.options.wireframe, "Wireframe");
                ui.checkbox(&mut self.options.normals, "Normals");
                ui.checkbox(&mut self.options.boxes, "Bounding Boxes");
                ui.checkbox(&mut self.options.pivots, "Pivots").on_hover_text("Where the parts have their own zero point");
                ui.checkbox(&mut self.options.before, "Before My Changes").on_hover_text("Blue lines show moved parts in their old place");
                let hint = "Layout for rain, dirt and snow (UV4): green fits, orange is not seen from above, red is missing";
                ui.checkbox(&mut self.options.from_above, "Weather Layout").on_hover_text(hint);
                theme::line(ui);
                ui.label(RichText::new("Split view").size(12.0).color(palette(ui).secondary));
                let before = self.split;
                ui.radio_value(&mut self.split, Split::Off, "Off");
                ui.radio_value(&mut self.split, Split::Original, "Original and changed").on_hover_text("Left the saved file, right your changes");
                ui.radio_value(&mut self.split, Split::Sides, "Top, front and side");
                let others = self.tabs.len() > 1;
                let response = ui.add_enabled(others, egui::RadioButton::new(self.split == Split::Files, "Two files"));
                if response.on_hover_text("Another open file on the left, with a list of all differences").on_disabled_hover_text("Open a second file with + first").clicked() {
                    (self.split, self.compare.open) = (Split::Files, true);
                }
                if self.split == Split::Files && ui.button("Show the Differences").clicked() {
                    self.compare.open = true;
                }
                self.redraw |= before != self.split;
                theme::line(ui);
                ui.checkbox(&mut self.show_notes, "Notes");
            });
        });
        theme::separator(ui);
        let kind = if self.settings_open { Kind::Standard } else { Kind::Ghost };
        if sized_button(ui, icon::SLIDERS_HORIZONTAL, text("Settings"), kind, vec2(0.0, COMPACT)).on_hover_text("Scene, camera and light").clicked() {
            self.settings_open = !self.settings_open;
        }
    }

    /// The paint choices stored with the car.
    fn factory_paints(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Manufacturer Colors").size(12.0).color(palette(ui).secondary));
        let Some(tab) = self.tabs.get_mut(self.active) else {
            ui.label(RichText::new("Open a car first.").size(12.0));
            return;
        };
        let View { loaded, factory, .. } = &mut tab.view;
        let paints = &loaded.scene.extras.paints;
        if paints.iter().all(|p| p.entries.is_empty()) {
            ui.label(RichText::new("The open file contains none.").size(12.0));
            return;
        }
        let before = *factory;
        egui::ScrollArea::vertical().id_salt("factory paints").max_height(220.0).show(ui, |ui| {
            ui.radio_value(factory, None, "Own color");
            for (i, paint) in paints.iter().enumerate().filter(|(_, p)| !p.entries.is_empty()) {
                ui.horizontal(|ui| {
                    ui.radio_value(factory, Some(i), format!("Paint {}", i + 1));
                    for entry in paint.entries.iter().take(6) {
                        let (rect, response) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        let [r, g, b] = entry.color.to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                        ui.painter().rect_filled(rect, 4.0, Color32::from_rgb(r, g, b));
                        response.on_hover_text(if entry.parts.is_empty() { "Chosen by material number".into() } else { entry.parts.join(", ") });
                    }
                });
            }
        });
        self.redraw |= before != *factory;
    }

    fn settings_panel(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal(|ui| {
            ui.label(strong("Settings", 14.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if sized_button(ui, icon::X, "", Kind::Ghost, vec2(26.0, 26.0)).on_hover_text("Close").clicked() {
                    self.settings_open = false;
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
            for (tab, name) in [
                (SettingsTab::Scene, "Scene"),
                (SettingsTab::Camera, "Camera"),
                (SettingsTab::Lighting, "Light"),
                (SettingsTab::Neon, "Lights"),
                (SettingsTab::Animation, "Animation"),
                (SettingsTab::Weather, "Weather"),
                (SettingsTab::Post, "Post"),
                (SettingsTab::Render, "Render"),
            ] {
                let on = self.settings_tab == tab;
                let color = if on { palette(ui).text } else { palette(ui).secondary };
                let label = egui::Label::new(RichText::new(name).size(12.0).color(color)).extend().sense(Sense::click());
                let response = egui::Frame::new().inner_margin(egui::Margin::symmetric(5, 4)).show(ui, |ui| ui.add(label)).inner;
                if on {
                    let line = response.rect.translate(vec2(0.0, 4.0));
                    ui.painter().hline(line.x_range(), line.bottom(), Stroke::new(2.0, palette(ui).accent_text));
                }
                if response.clicked() {
                    self.settings_tab = tab;
                }
            }
        });
        theme::line(ui);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 62.0).max(80.0);
            match self.settings_tab {
                SettingsTab::Scene => self.scene_settings(ui),
                SettingsTab::Camera => self.camera_settings(ui),
                SettingsTab::Lighting => {
                    let o = &mut self.options;
                    ui.checkbox(&mut o.scene_light, "Scene Light");
                    ui.checkbox(&mut o.fully_lit, "Fully Lit Scene");
                    ui.horizontal(|ui| {
                        color_button(ui, &mut o.surroundings.sun);
                        ui.label("Light color");
                    });
                    slider(ui, "Light strength", &mut o.surroundings.sun_strength, 0.0..=5.0);
                    slider(ui, "Studio lamps", &mut o.surroundings.lamps, 0.0..=2.0);
                    slider(ui, "Light Horizontal (°)", &mut o.light[0], 0.0..=360.0);
                    slider(ui, "Light Vertical (°)", &mut o.light[1], 5.0..=90.0);
                    slider(ui, "Shadow strength", &mut o.shadow, 0.0..=1.0);
                }
                SettingsTab::Neon => self.neon_settings(ui, shared),
                SettingsTab::Animation => self.animation_settings(ui, shared),
                SettingsTab::Weather => {
                    let [fog, rain, snow] = &mut self.options.weather;
                    slider(ui, "Fog", fog, 0.0..=1.0);
                    slider(ui, "Rain", rain, 0.0..=1.0);
                    slider(ui, "Falling snow", snow, 0.0..=1.0);
                    slider(ui, "Snow on the ground", &mut self.options.snow, 0.0..=1.0);
                    let hint = "Hills, frosted trees and mountains at the horizon";
                    ui.checkbox(&mut self.options.surroundings.landscape, "Winter landscape").on_hover_text(hint);
                    if self.options.scene.is_empty() {
                        ui.label(RichText::new("Weather needs a scene. Choose one under Scene.").size(12.0));
                    }
                }
                SettingsTab::Post => {
                    let [exposure, contrast, saturation, vignette] = &mut self.options.post;
                    slider(ui, "Exposure", exposure, 0.2..=4.0);
                    slider(ui, "Contrast", contrast, 0.5..=1.5);
                    slider(ui, "Saturation", saturation, 0.0..=2.0);
                    slider(ui, "Vignette", vignette, 0.0..=1.0);
                }
                SettingsTab::Render => {
                    let o = &mut self.options;
                    ui.label(strong("Shading", 13.0));
                    for (shading, name) in SHADINGS {
                        ui.radio_value(&mut o.shading, shading, name);
                    }
                    theme::line(ui);
                    slider(ui, "Shadows in corners and gaps", &mut o.contact, 0.0..=2.0);
                    ui.checkbox(&mut o.fine, "Smooth edges").on_hover_text("Draws the picture larger and scales it down. Switch it off on slow graphics cards.");
                    theme::line(ui);
                    ui.checkbox(&mut o.wireframe, "Wireframe");
                    ui.checkbox(&mut o.normals, "Normals");
                    ui.checkbox(&mut o.boxes, "Bounding Boxes");
                }
            }
            ui.add_space(12.0);
            if theme::sized_button(ui, "", "Reset viewport to defaults", Kind::Standard, vec2(ui.available_width(), 28.0)).clicked() {
                let lod = self.options.lod;
                self.options = Options { lod, ..Options::default() };
            }
        });
    }

    fn neon_settings(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            ui.label(RichText::new("Open a car first.").color(palette(ui).secondary));
            return;
        };
        match self.neon.show(ui, &mut tab.view) {
            None => {}
            Some(Outcome::Changed) => self.redraw = true,
            Some(Outcome::Saved(path, text)) => {
                shared.saved(&path);
                shared.status = text;
            }
            Some(Outcome::Written(text)) => {
                let path = tab.path.clone();
                shared.saved(&path);
                shared.status = text;
                self.open(ui.ctx(), path);
            }
            Some(Outcome::Error(e)) => shared.error(e),
        }
    }

    /// For pictures: a crash or an animation, as TORQSMITH_DEMO asks for.
    #[cfg(test)]
    pub fn demo(&mut self) {
        use torqsmith_formats::{
            animation::{Clip, Curve, Track},
            glam::{Mat4, Quat},
            model::Bone,
        };
        let what = std::env::var("TORQSMITH_DEMO").unwrap_or_default();
        if what == "split" {
            (self.split, self.redraw) = (Split::Sides, true);
        }
        if what == "files" {
            let other = PathBuf::from(std::env::var("TORQSMITH_OTHER").unwrap());
            let view = View::new(loader::load(&other, &|_| {}).unwrap(), self.options.clone());
            self.tabs.push(Tab { watch: Watch::new(&other), path: other, view, tree: Node::default(), open_nodes: HashSet::new(), motion: MotionPanel::default() });
            (self.split, self.redraw, self.compare.open) = (Split::Files, true, true);
        }
        if what == "marks" {
            (self.options.lights, self.options.locators, self.tool) = (true, true, Some(Tool::Move));
            self.tabs[self.active].view.mark = Some(crate::edit::Target::Locator(0));
        }
        if let Ok(scene) = std::env::var("TORQSMITH_SCENE") {
            self.options.choose_scene(SCENES.iter().position(|s| s.0 == scene).unwrap());
        }
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        let camera = std::env::var("TORQSMITH_CAMERA").unwrap_or_default();
        if let [yaw, pitch, distance, x, y, z] = camera.split(',').filter_map(|v| v.parse::<f32>().ok()).collect::<Vec<_>>()[..] {
            let c = &mut tab.view.camera;
            (c.yaw, c.pitch, c.distance, c.target) = (yaw.to_radians(), pitch.to_radians(), distance, Vec3::new(x, y, z));
        }
        if what == "carbon" {
            let forged = |id: &MeshId| tab.view.loaded.looks[tab.view.loaded.scene.instances[id.0].model][id.1].finish.is_carbon();
            let part = tab.view.visible().filter(forged).max_by_key(|id| tab.view.mesh(*id).indices.len());
            tab.view.selected = part;
            self.settings_open = false;
            (self.options.outline, self.options.fill) = (false, false);
        }
        let meshes = &mut tab.view.loaded.scene.models[0].model.meshes;
        if what == "damage" {
            for mesh in meshes.iter_mut() {
                let dent = |p: &Vec3| {
                    let near = (1.0 - (*p - Vec3::new(0.5, 0.7, 2.1)).length() / 0.9).max(0.0);
                    let wave = (p.x * 31.0).sin() * (p.y * 27.0).cos() * 0.05;
                    *p + (Vec3::new(-0.15, -0.05, -0.55) + wave) * near * near.sqrt()
                };
                mesh.damaged = Some((mesh.positions.iter().map(dent).collect(), mesh.normals.clone()));
            }
            tab.view.loaded.damaged = true;
            self.upload = true;
        } else if what == "uv" {
            let first = tab.view.visible().next();
            tab.view.selected = first;
            (self.show_uv, self.show_export, self.settings_tab) = (true, true, SettingsTab::Camera);
            (self.options.from_above, self.options.pivots) = (true, true);
        } else if what == "clip" {
            let (_, clip) = tab.view.loaded.scene.animations().into_iter().find(|a| a.0.ends_with("clipd")).unwrap();
            tab.motion.open_own(&mut tab.view, &crate::kit::Source::from(&clip)).unwrap();
            let pick = std::env::var("TORQSMITH_CLIP").unwrap_or_default();
            let (clip, time) = pick.split_once(',').map_or((4, 0.9), |(c, t)| (c.parse().unwrap(), t.parse().unwrap()));
            tab.motion.show_at(&mut tab.view, clip, time);
            (self.settings_tab, self.options.skeleton) = (SettingsTab::Animation, true);
        } else if what == "motion" {
            let mut bones = vec![Bone { name: "<root>".into(), parent: -1, world: Mat4::IDENTITY }];
            let mut tracks = Vec::new();
            for (i, mesh) in meshes.iter_mut().enumerate() {
                let middle = (mesh.min + mesh.max) / 2.0;
                if ["tire", "rim", "hub", "spoke"].iter().any(|w| mesh.name.contains(w)) {
                    continue;
                }
                let name = format!("body_{i}");
                mesh.bone_name.clone_from(&name);
                bones.push(Bone { name: name.clone(), parent: 0, world: Mat4::from_translation(middle) });
                let turn = |a: f32| Quat::from_rotation_x(-0.12 * a).to_array();
                let rotation = Curve { degree: 1, width: 4, knots: vec![0.0, 2.0], controls: [turn(0.0), turn(1.0)].concat() };
                tracks.push(Track { name, rotation, ..Track::default() });
            }
            tab.motion.demo(&mut tab.view, Clip { name: "suspension_test".into(), duration: 2.0, additive: false, tracks }, bones, 1.1);
            (self.settings_tab, self.options.skeleton) = (SettingsTab::Animation, true);
        }
        self.redraw = true;
    }

    fn animation_settings(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            ui.label(RichText::new("Open a car first.").color(palette(ui).secondary));
            return;
        };
        let (changed, message) = tab.motion.show(ui, &mut tab.view);
        self.redraw |= changed;
        match message {
            None => {}
            Some(Ok(text)) => shared.status = text,
            Some(Err(e)) => shared.error(e),
        }
        let bones = !tab.view.bones().is_empty() || !tab.view.posed.is_empty();
        ui.add_enabled(bones, egui::Checkbox::new(&mut self.options.skeleton, "Show the bones"));
    }

    fn scene_settings(&mut self, ui: &mut Ui) {
        let o = &mut self.options;
        ui.label(strong("Environment", 13.0));
        ui.label(RichText::new("Studio scene").size(12.0));
        let name = if o.scene.is_empty() { "None" } else { o.scene };
        egui::ComboBox::from_id_salt("studio-scene").width(ui.available_width()).selected_text(name).show_ui(ui, |ui| {
            for (i, scene) in SCENES.iter().enumerate() {
                if ui.selectable_label(o.scene == scene.0, scene.0).clicked() {
                    o.choose_scene(i);
                }
            }
            ui.selectable_value(&mut o.scene, "", "None");
        });
        let color = |ui: &mut Ui, label: &str, value: &mut [f32; 3]| {
            ui.horizontal(|ui| {
                color_button(ui, value);
                ui.label(label);
            });
        };
        if o.scene.is_empty() {
            ui.checkbox(&mut o.grid, "Show grid");
        } else {
            ui.checkbox(&mut o.ground, "Show ground");
            let mut reflective = o.reflection > 0.0;
            if ui.add_enabled(o.ground, egui::Checkbox::new(&mut reflective, "Reflective ground")).changed() {
                o.reflection = if reflective { 0.7 } else { 0.0 };
            }
            if o.ground && reflective {
                slider(ui, "Reflection strength", &mut o.reflection, 0.01..=1.0);
            }
            let s = &mut o.surroundings;
            ui.checkbox(&mut s.show_lines, "Show grid");
            egui::CollapsingHeader::new("Ground appearance").show(ui, |ui| {
                color(ui, "Ground", &mut s.ground);
                color(ui, "Grid lines", &mut s.lines);
            });
            theme::line(ui);
            ui.label(strong("Background", 13.0));
            color(ui, "Sky", &mut s.sky);
            color(ui, "Horizon", &mut s.horizon);
            if ui.checkbox(&mut (s.sky == s.horizon), "One color").clicked() {
                s.sky = if s.sky == s.horizon { s.horizon.map(|c| c * 0.4) } else { s.horizon };
            }
        }
        theme::line(ui);
        ui.label(strong("Appearance", 13.0));
        slider(ui, "Scene opacity", &mut o.opacity, 0.05..=1.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut o.single_color, "Use single color");
            color_button(ui, &mut o.color);
        });
        ui.checkbox(&mut o.structure, "Show carbon, leather and metal")
            .on_hover_text("Draws the structure of the surfaces, also when the textures of the game are not at hand");
        ui.add_enabled_ui(!o.single_color, |ui| {
            ui.horizontal(|ui| {
                ui.label("Car paint color");
                color_button(ui, &mut o.paint);
            });
        });
        ui.checkbox(&mut o.blurred_rims, "Blurred rims").on_hover_text("The disc the game shows in front of the rim while the car drives");
        ui.checkbox(&mut o.tires, "Show tires").on_hover_text(if self.game.is_some() {
            "The tire all cars of the game share, sized for each rim. For cars whose rims are stored without a real size (FH6)."
        } else {
            "A plain tire, sized for each rim. With the FH6 folder in Game Setup the tire of the game is shown. For cars whose rims are stored without a real size (FH6)."
        });
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        theme::line(ui);
        ui.label(strong("Exploded view", 13.0));
        let before = tab.view.explode;
        slider(ui, "Distance", &mut tab.view.explode, 0.0..=2.0);
        self.redraw |= before != tab.view.explode;
    }

    fn camera_settings(&mut self, ui: &mut Ui) {
        let aspect = self.aspect;
        let Some(tab) = self.tabs.get_mut(self.active) else {
            ui.label(RichText::new("Open a model first.").color(palette(ui).secondary));
            return;
        };
        let view = &mut tab.view;
        let before = view.camera.clone();
        ui.label(strong("Snap / Focus", 13.0));
        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, "", "Focus Selected", Kind::Standard).clicked() {
                view.frame_selected(aspect);
            }
            if theme::button(ui, "", "Fit All", Kind::Standard).clicked() {
                view.frame_all(aspect);
            }
            if theme::button(ui, "", "Reset Camera", Kind::Standard).clicked() {
                view.camera = Default::default();
                view.frame_all(aspect);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (name, direction) in [
                ("Front", Vec3::Z),
                ("Back", Vec3::NEG_Z),
                ("Left", Vec3::NEG_X),
                ("Right", Vec3::X),
                ("Top", Vec3::Y),
            ] {
                if theme::button(ui, "", name, Kind::Ghost).clicked() {
                    view.camera.look_from(direction);
                }
            }
        });
        theme::line(ui);
        let camera = &mut view.camera;
        slider(ui, "Zoom Sensitivity", &mut camera.zoom_speed, 0.1..=5.0);
        slider(ui, "Rotation Sensitivity", &mut camera.rotation_speed, 0.1..=5.0);
        slider(ui, "Pan Sensitivity", &mut camera.pan_speed, 0.1..=5.0);
        theme::line(ui);
        ui.checkbox(&mut camera.orthographic, "Orthographic Mode");
        slider(ui, "Field of View (°)", &mut camera.field_of_view, 10.0..=120.0);
        theme::line(ui);
        ui.label(strong("Camera Mode", 13.0));
        for (mode, label, hint) in [
            (Mode::Inspect, "Inspect", "Turns around the model"),
            (Mode::Walk, "Walk Around", "Drag to look around, W A S D to walk, Q and E for down and up, Shift is faster"),
            (Mode::Fixed, "Fixed Position", "The camera stays in its place and only looks around"),
        ] {
            ui.radio_value(&mut camera.mode, mode, label).on_hover_text(hint);
        }
        ui.add_enabled_ui(camera.mode == Mode::Inspect, |ui| {
            ui.checkbox(&mut camera.trackball, "Turn Over the Top").on_hover_text("Like a trackball: the model can also stand on its head");
            ui.checkbox(&mut camera.around_pointer, "Rotate Around the Pointer");
            ui.checkbox(&mut camera.zoom_to_pointer, "Zoom to the Pointer");
            ui.checkbox(&mut camera.inertia, "Inertia");
        });
        theme::line(ui);
        for (label, value, default) in [
            ("Own Clipping Distances", &mut camera.clip, [0.05, 100.0]),
            ("Own Zoom Limits", &mut camera.limits, [0.2, 50.0]),
        ] {
            let mut on = value.is_some();
            if ui.checkbox(&mut on, label).changed() {
                *value = on.then_some(default);
            }
            if let Some([low, high]) = value {
                ui.horizontal(|ui| {
                    ui.label("From");
                    ui.add(egui::DragValue::new(low).speed(0.01).range(0.001..=1_000.0).suffix(" m"));
                    ui.label("to");
                    ui.add(egui::DragValue::new(high).speed(0.1).range(*low + 0.01..=100_000.0).suffix(" m"));
                });
            }
        }
        self.redraw |= before != *camera;
    }

    fn change(&mut self, action: impl FnOnce(&mut View)) {
        if let Some(tab) = self.tab() {
            action(&mut tab.view);
            self.redraw = true;
        }
    }

    // ------------------------------------------------------------ page

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.keyboard(ui.ctx(), shared);
        let p = palette(ui);
        if self.panel_open {
            let frame = egui::Frame::new().fill(p.window);
            egui::Panel::left("viewer-tree").default_size(380.0).size_range(220.0..=640.0).frame(frame).show(ui, |ui| {
                self.tab_strip(ui, shared);
                self.properties(ui);
                self.tree(ui);
            });
        }
        let frame = egui::Frame::new();
        let narrow = egui::Panel::left("viewer-toggle").exact_size(20.0).resizable(false).frame(frame);
        narrow.show(ui, |ui| {
            let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, theme::RADIUS, p.subtle);
            }
            let caret = if self.panel_open { icon::CARET_LEFT } else { icon::CARET_RIGHT };
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, caret, FontId::proportional(12.0), p.text);
            if response.on_hover_text("Collapse panel").clicked() {
                self.panel_open = !self.panel_open;
            }
        });
        if self.settings_open {
            let frame = egui::Frame::new().fill(p.window).inner_margin(10);
            let side = egui::Panel::right("viewer-settings").default_size(270.0).size_range(230.0..=420.0).frame(frame);
            side.show(ui, |ui| self.settings_panel(ui, shared));
        }
        egui::CentralPanel::no_frame().show(ui, |ui| self.viewport(ui, shared));
        self.notes(ui.ctx());
        self.logos(ui.ctx(), shared);
        self.uv_window(ui.ctx());
        self.export_window(ui.ctx());
        self.ask_before_closing(ui.ctx());
    }

    fn keyboard(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if shared.dialog.is_some() {
            return;
        }
        let key = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        let shift = Modifiers::COMMAND | Modifiers::SHIFT;
        if key(shift, Key::O) {
            self.pick_folder(ctx, shared);
        } else if key(Modifiers::COMMAND, Key::O) {
            self.pick_file(ctx, shared);
        }
        if key(shift, Key::W) {
            self.close_asking(ctx, Closing::All);
        } else if key(Modifiers::COMMAND, Key::W) {
            self.close_asking(ctx, Closing::Tab(self.active));
        }
        if key(shift, Key::S) {
            self.save(ctx, shared, true);
        } else if key(Modifiers::COMMAND, Key::S) {
            self.save(ctx, shared, false);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if key(shift, Key::Z) || key(Modifiers::COMMAND, Key::Y) {
            self.change(|v| v.step(false));
        } else if key(Modifiers::COMMAND, Key::Z) {
            self.change(|v| v.step(true));
        }
        let walking = self.tabs.get(self.active).is_some_and(|t| t.view.camera.mode == Mode::Walk);
        for (letter, tool) in [(Key::G, Tool::Move), (Key::R, Tool::Turn), (Key::S, Tool::Scale)] {
            if !(walking && letter == Key::S) && key(Modifiers::NONE, letter) {
                self.tool = (self.tool != Some(tool)).then_some(tool);
            }
        }
        let aspect = self.aspect;
        if key(Modifiers::NONE, Key::F) {
            self.change(|v| if v.selected.is_some() { v.frame_selected(aspect) } else { v.frame_all(aspect) });
        }
        if key(Modifiers::NONE, Key::H) {
            self.change(View::hide_selected);
        }
        if key(Modifiers::NONE, Key::I) {
            self.change(View::isolate_selected);
        }
        if key(Modifiers::NONE, Key::U) {
            self.change(|v| v.hidden.clear());
        }
        if key(Modifiers::NONE, Key::Escape) {
            self.change(|v| v.selected = None);
        }
    }

    fn tab_strip(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let p = palette(ui);
        let (mut activate, mut close) = (None, None);
        ui.horizontal(|ui| {
            ui.set_height(32.0);
            ui.spacing_mut().item_spacing.x = 0.0;
            ScrollArea::horizontal().id_salt("viewer-tabs").max_width(ui.available_width() - 32.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, tab) in self.tabs.iter().enumerate() {
                        let (rect, response) = ui.allocate_exact_size(vec2(130.0, 32.0), Sense::click());
                        if i == self.active {
                            ui.painter().rect_filled(rect, 0.0, p.subtle);
                            let line = Rect::from_min_max(rect.left_bottom() - vec2(0.0, 2.0), rect.max);
                            ui.painter().rect_filled(line, 0.0, p.accent);
                        }
                        let title = &tab.view.loaded.scene.title;
                        let name = Rect::from_min_max(rect.min, rect.max - vec2(24.0, 0.0)).intersect(ui.clip_rect());
                        let at = rect.left_center() + vec2(8.0, 0.0);
                        ui.painter().with_clip_rect(name).text(at, Align2::LEFT_CENTER, title, FontId::proportional(11.0), p.text);
                        let cross = Rect::from_center_size(rect.right_center() - vec2(12.0, 0.0), vec2(18.0, 18.0));
                        let x = ui.interact(cross, response.id.with("close"), Sense::click());
                        if x.hovered() {
                            ui.painter().rect_filled(cross, 3.0, p.control_hover);
                        }
                        ui.painter().text(cross.center(), Align2::CENTER_CENTER, icon::X, FontId::proportional(10.0), p.text);
                        if x.on_hover_text("Close this tab").clicked() {
                            close = Some(i);
                        } else if response.on_hover_text(tab.path.display().to_string()).clicked() {
                            activate = Some(i);
                        }
                    }
                });
            });
            if sized_button(ui, icon::PLUS, "", Kind::Ghost, vec2(32.0, 32.0)).on_hover_text("Open another file").clicked() {
                self.pick_file(&ui.ctx().clone(), shared);
            }
        });
        theme::line(ui);
        if let Some(i) = activate.filter(|&i| i != self.active) {
            self.activate(i);
        }
        if let Some(i) = close {
            self.close_asking(ui.ctx(), Closing::Tab(i));
        }
    }

    fn tree(&mut self, ui: &mut Ui) {
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
            let edit = egui::TextEdit::singleline(&mut self.filter).hint_text("Filter").margin(vec2(8.0, 5.0));
            ui.add(edit.desired_width(f32::INFINITY));
            let mut meshes: HashMap<usize, Vec<MeshId>> = HashMap::new();
            for id in tab.view.listed() {
                meshes.entry(tab.view.loaded.scene.instances[id.0].model).or_default().push(id);
            }
            let mut tree = TreeView {
                view: &mut tab.view,
                open: &mut tab.open_nodes,
                meshes,
                filter: self.filter.to_lowercase(),
                changed: false,
            };
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().id_salt("viewer-parts").auto_shrink(false).show(ui, |ui| {
                let title = tree.view.loaded.scene.title.clone();
                tree.node(ui, &tab.tree, &title, "", 0);
            });
            self.redraw |= tree.changed;
        });
    }

    /// Values of the selected part, below the tree.
    fn properties(&mut self, ui: &mut Ui) {
        let (mut changed, mut material) = (None, None);
        let Some(tab) = self.tabs.get(self.active) else { return };
        let p = palette(ui);
        let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 8));
        egui::Panel::bottom("viewer-properties").frame(frame).resizable(false).show(ui, |ui| {
            egui::CollapsingHeader::new(strong("Model Properties", 14.0)).default_open(true).show_unindented(ui, |ui| {
                let Some(id) = tab.view.selected else {
                    let Some(target) = tab.view.mark else {
                        ui.label(RichText::new("Click a part in the 3D view or in the tree.").color(p.secondary));
                        return;
                    };
                    ui.label(strong(tab.view.mark_name(target), 13.0));
                    let mut edit = tab.view.edit_of(target);
                    let before = edit;
                    edit_fields(ui, &mut edit, false);
                    if edit != before {
                        changed = Some((target, edit));
                    }
                    return;
                };
                let view = &tab.view;
                let mesh = view.mesh(id);
                let instance = &view.loaded.scene.instances[id.0];
                let model = &view.loaded.scene.models[instance.model];
                let look = &view.loaded.looks[instance.model][id.1];
                ScrollArea::vertical().max_height(330.0).min_scrolled_height(330.0).show(ui, |ui| {
                    if let Some(target) = view.target() {
                        let mut edit = view.edit_of(target);
                        let before = edit;
                        edit_fields(ui, &mut edit, true);
                        if edit != before {
                            changed = Some((target, edit));
                        }
                    }
                    if instance.wheel.is_none() && model.path.to_lowercase().ends_with(".modelbin") && !model.model.materials.is_empty() {
                        ui.label(strong("Material", 12.0));
                        let list = uv_panel::materials(view, instance.model);
                        let mut now = mesh.material;
                        let text = now.and_then(|m| list.get(m)).map_or(mesh.material_name.as_str(), |m| &m.1);
                        egui::ComboBox::from_id_salt("mesh-material").width(ui.available_width()).selected_text(text).show_ui(ui, |ui| {
                            for (i, name) in &list {
                                ui.selectable_value(&mut now, Some(*i), name);
                            }
                        });
                        if now != mesh.material {
                            material = now.map(|m| (instance.model, id.1, m));
                        }
                    }
                    ui.add_space(4.0);
                    egui::Grid::new("properties").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                        let size = mesh.max - mesh.min;
                        let lods: Vec<_> = (0..6).filter(|&l| mesh.in_lod(l)).map(|l| l.to_string()).collect();
                        let rows = [
                            ("Mesh name", mesh.name.clone()),
                            ("Material name", mesh.material_name.clone()),
                            ("Surface", if look.car_paint { format!("Car paint, {}", look.finish.label().to_lowercase()) } else { look.finish.label().to_owned() }),
                            ("Textures", texture_list(view, look)),
                            ("Modelbin", model.path.clone()),
                            ("Part", instance.part.to_owned()),
                            ("Bone", mesh.bone_name.clone()),
                            ("Vertices", mesh.positions.len().to_string()),
                            ("Triangles", (mesh.indices.len() / 3).to_string()),
                            ("UV channels", mesh.uvs.len().to_string()),
                            ("Size (m)", format!("{:.3} × {:.3} × {:.3}", size.x, size.y, size.z)),
                            ("LOD", lods.join(", ")),
                        ];
                        for (label, value) in rows.into_iter().filter(|r| !r.1.is_empty()) {
                            ui.label(RichText::new(label).size(12.0).color(p.secondary));
                            ui.add(egui::Label::new(RichText::new(value).size(12.0)).wrap().selectable(true));
                            ui.end_row();
                        }
                        if let Some(texture) = &look.diffuse_texture {
                            ui.label(RichText::new("Texture").size(12.0).color(p.secondary));
                            let found = if view.loaded.scene.has_texture(texture) {
                                if view.loaded.scene.is_shared_texture(texture) { "  (from the game folder)" } else { "" }
                            } else {
                                "  (not found)"
                            };
                            let text = format!("{}{found}", file_name(texture));
                            ui.add(egui::Label::new(RichText::new(text).size(12.0)).wrap()).on_hover_text(texture);
                            ui.end_row();
                        }
                    });
                });
            });
        });
        if let Some((target, edit)) = changed {
            self.change(|v| v.set_edit(target, edit, "fields"));
        }
        if let Some((model, mesh, material)) = material {
            self.change(|v| v.set_material(model, mesh, material));
        }
    }

    fn notes(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let notes = &tab.view.loaded.warnings;
        egui::Window::new("Notes").open(&mut self.show_notes).default_width(460.0).default_height(320.0).show(ctx, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if notes.is_empty() {
                    ui.label("Everything was read without problems.");
                }
                for note in notes {
                    ui.add(egui::Label::new(note).wrap().selectable(true));
                }
            });
        });
    }

    /// Logos that only the game has, with the choice of an own picture.
    fn logos(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if !self.show_logos {
            return;
        }
        let Some(view) = self.tabs.get_mut(self.active).map(|t| &mut t.view) else { return };
        let mut action = None;
        egui::Window::new("Logos and Emblems").open(&mut self.show_logos).default_width(380.0).default_height(420.0).show(ctx, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| action = logos::list(ui, view, shared));
        });
        match action {
            Some(logos::Action::Changed) => (self.upload, self.redraw) = (true, true),
            Some(logos::Action::Show(id)) => {
                view.hidden.remove(&id);
                view.selected = Some(id);
                view.frame_selected(1.0);
                self.redraw = true;
            }
            None => {}
        }
    }

    /// Texture layout of the selected mesh.
    fn uv_window(&mut self, ctx: &egui::Context) {
        let Some(view) = self.tabs.get_mut(self.active).map(|t| &mut t.view) else { return };
        egui::Window::new("UV Maps").open(&mut self.show_uv).default_size([520.0, 640.0]).show(ctx, |ui| self.uv.show(ui, view));
    }

    fn viewport(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let p = palette(ui);
        self.options.background = if p.dark { [0x3A; 3] } else { [0xF3; 3] };
        self.options.outline = shared.settings.highlight != "fill";
        self.options.fill = shared.settings.highlight != "outline";

        let (whole, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let panes = if self.tabs.is_empty() { vec![whole] } else { self.split.panes(whole) };
        let rect = panes[0];
        let response = ui.interact(rect, ui.scope_id().with("main view"), Sense::click_and_drag());
        let size = rect.size();
        if size.x < 1.0 || size.y < 1.0 {
            return;
        }
        let [r, g, b] = self.options.background;
        ui.painter().rect_filled(whole, 0.0, if panes.len() > 1 { Color32::BLACK } else { Color32::from_rgb(r, g, b) });
        let aspect = size.x / size.y;
        let Some(tab) = self.tabs.get_mut(self.active) else {
            if self.loading.is_none() {
                theme::empty_state(
                    ui,
                    rect,
                    icon::CUBE,
                    "No model open",
                    "Drop a car ZIP, a .modelbin or an unpacked folder here, or use Open",
                    "Open is at the top of the window. You can also press Ctrl+K (Cmd+K on a Mac) and type the name of a recent file.",
                );
            }
            self.loading_overlay(ui, rect);
            return;
        };
        let view = &mut tab.view;
        if tab.motion.advance(view, ui.input(|i| i.stable_dt)) {
            self.redraw = true;
            ui.ctx().request_repaint();
        }

        let vec = |v: egui::Vec2| Vec2::new(v.x, v.y);
        if let Some(tool) = self.tool {
            let hovered = response.hover_pos().or(response.interact_pointer_pos());
            let origin = ui.input(|i| i.pointer.press_origin());
            if response.drag_started_by(egui::PointerButton::Primary)
                && let Some(axis) = origin.and_then(|p| view.handle_at(rect, tool, p))
            {
                self.drags += 1;
                self.grab = Some(Grab { axis, number: self.drags, free: None });
            }
            if !response.dragged() {
                self.grab = None;
            }
            if let Some(grab) = &mut self.grab {
                view.drag_handle(rect, tool, grab, response.drag_delta(), self.snap);
                self.redraw = true;
            } else if hovered.is_some_and(|p| view.handle_at(rect, tool, p).is_some()) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        } else {
            self.grab = None;
        }
        let drag = if self.grab.is_some() { Vec2::ZERO } else { vec(response.drag_delta()) };
        if drag != Vec2::ZERO {
            // Left and right button turn, the middle one or Shift moves.
            let pan = response.dragged_by(egui::PointerButton::Middle) || ui.input(|i| i.modifiers.shift);
            if response.drag_started() {
                let origin = ui.input(|i| i.pointer.press_origin()).map(|p| vec(p - rect.min) / vec(size));
                let surface = origin.and_then(|p| view.surface(Vec2::new(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0), aspect));
                self.pivot = surface.map(|s| s.0).filter(|_| view.camera.around_pointer);
            }
            self.spin = Vec2::ZERO;
            match (view.camera.mode, self.pivot) {
                (Mode::Fixed, _) => view.camera.look(drag),
                _ if pan => view.camera.pan(drag / size.y),
                (Mode::Walk, _) => view.camera.look(drag),
                (Mode::Inspect, Some(point)) => view.camera.orbit_around(drag, point),
                (Mode::Inspect, None) => {
                    view.camera.orbit(drag);
                    self.spin = drag;
                }
            }
            self.redraw = true;
        } else if response.dragged() {
            // Held still before letting go
            self.spin = Vec2::ZERO;
        } else if view.camera.inertia && self.spin.length() > 0.05 {
            view.camera.orbit(self.spin);
            self.spin *= (-5.0 * ui.input(|i| i.stable_dt).min(0.1)).exp();
            self.redraw = true;
            ui.ctx().request_repaint();
        }
        if view.camera.mode == Mode::Walk && response.contains_pointer() && !ui.ctx().egui_wants_keyboard_input() {
            let (keys, fast, dt) = ui.input(|i| {
                let held = |key| if i.key_down(key) && !i.modifiers.command { 1.0 } else { 0.0 };
                let side = |plus, minus| held(plus) - held(minus);
                (Vec3::new(side(Key::D, Key::A), side(Key::E, Key::Q), side(Key::W, Key::S)), i.modifiers.shift, i.stable_dt.min(0.1))
            });
            if keys != Vec3::ZERO {
                view.camera.walk(keys * dt * if fast { 6.0 } else { 2.0 });
                self.redraw = true;
                ui.ctx().request_repaint();
            }
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let amount = scroll * 0.004 + pinch.ln();
            if amount != 0.0 {
                match response.hover_pos().filter(|_| view.camera.zoom_to_pointer && view.camera.mode == Mode::Inspect) {
                    Some(p) => {
                        let p = vec(p - rect.min) / vec(size);
                        view.camera.zoom_at(amount, Vec2::new(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0), aspect);
                    }
                    None => view.camera.zoom(amount),
                }
                self.redraw = true;
            }
        }
        if response.clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let point = vec(pointer - rect.min) / vec(size);
            if let Some(direction) = cube_side(rect, view, pointer) {
                view.camera.look_from(direction);
            } else if self.neon.placing {
                if let Some((at, normal)) = view.surface(Vec2::new(point.x * 2.0 - 1.0, 1.0 - point.y * 2.0), aspect) {
                    self.neon.place(view, at, normal);
                }
            } else {
                view.mark = view.mark_at(rect, pointer);
                view.selected = if view.mark.is_some() { None } else { view.pick(Vec2::new(point.x * 2.0 - 1.0, 1.0 - point.y * 2.0), aspect) };
                reveal_in_tree(view, &mut tab.open_nodes);
            }
            self.redraw = true;
        }
        if response.secondary_clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let point = vec(pointer - rect.min) / vec(size);
            view.selected = view.pick(Vec2::new(point.x * 2.0 - 1.0, 1.0 - point.y * 2.0), aspect);
            reveal_in_tree(view, &mut tab.open_nodes);
            self.redraw = true;
        }
        if view.selected.is_some() {
            response.context_menu(|ui| {
                let Some(id) = view.selected else { return };
                let mesh = view.mesh(id);
                let model = &view.loaded.scene.models[view.loaded.scene.instances[id.0].model];
                ui.label(strong(&mesh.name, 12.0));
                for (label, value) in
                    [("Copy Mesh Name", &mesh.name), ("Copy Material Name", &mesh.material_name), ("Copy Modelbin Path", &model.path)]
                {
                    if menu_item(ui, icon::COPY, label).clicked() {
                        ui.ctx().copy_text(value.clone());
                        ui.close();
                    }
                }
                if menu_item(ui, icon::FOLDER_OPEN, shared.platform.reveal_label).clicked() {
                    (shared.platform.reveal)(&tab.path);
                    ui.close();
                }
                theme::line(ui);
                for (symbol, label, action) in [
                    (icon::CROSSHAIR, "Focus", None),
                    (icon::EYE_SLASH, "Hide", Some(View::hide_selected as fn(&mut View))),
                    (icon::CORNERS_OUT, "Isolate", Some(View::isolate_selected as fn(&mut View))),
                ] {
                    if menu_item(ui, symbol, label).clicked() {
                        match action {
                            Some(action) => action(view),
                            None => view.frame_selected(aspect),
                        }
                        self.redraw = true;
                        ui.close();
                    }
                }
                if menu_item(ui, icon::GRID_FOUR, "UV Maps").clicked() {
                    self.show_uv = true;
                    ui.close();
                }
            });
        }
        if response.double_clicked() {
            view.frame_selected(aspect);
            self.redraw = true;
        }
        for (i, pane) in panes.iter().enumerate().skip(1) {
            // The original turns together with the changed model.
            let response = ui.interact(*pane, ui.scope_id().with(("pane", i)), Sense::click_and_drag());
            if matches!(self.split, Split::Original | Split::Files) && response.dragged() {
                view.camera.orbit(vec(response.drag_delta()));
                self.redraw = true;
            }
        }
        if self.options.weather != [0.0; 3] {
            // Swathes, drops and flakes move.
            self.options.time = ui.input(|i| i.time) as f32 % 3600.0;
            ui.ctx().request_repaint();
        }
        if view.options != self.options || view.whole_model != self.whole_model {
            view.options = self.options.clone();
            view.whole_model = self.whole_model;
            view.selected = view.selected.filter(|id| view.listed().any(|l| l == *id));
            self.redraw = true;
        }
        self.upload |= std::mem::take(&mut view.reshaped);
        if self.upload {
            self.renderer.set_scene(&view.loaded);
            self.upload = false;
            self.redraw = true;
        }
        if std::mem::take(&mut self.frame_all) {
            view.frame_all(aspect);
            self.redraw = true;
        }
        self.aspect = aspect;

        let scale = ui.ctx().pixels_per_point();
        let options = view.options.clone();
        let pixels = |r: &Rect| options.pixels([(r.width() * scale).round() as u32, (r.height() * scale).round() as u32]);
        self.renderer.pane(0);
        if self.redraw || self.renderer.size() != Some(pixels(&rect)) || self.pictures.len() < panes.len() {
            self.compare.redraw = true;
            for (i, pane) in panes.iter().enumerate().rev() {
                self.renderer.pane(i);
                if self.split == Split::Files && i == 1 {
                    // The other file has a renderer of its own.
                    continue;
                }
                let camera = view.camera.clone();
                match (self.split, i) {
                    (Split::Original, 1) => view.draw_original(&mut self.renderer, pixels(pane)),
                    (Split::Sides, 1..) => {
                        view.camera.look_from([Vec3::Y, Vec3::Z, Vec3::X][i - 1]);
                        view.camera.orthographic = true;
                        view.frame_all(pane.width() / pane.height().max(1.0));
                        view.draw(&mut self.renderer, pixels(pane));
                    }
                    _ => view.draw(&mut self.renderer, pixels(pane)),
                }
                view.camera = camera;
            }
            self.redraw = false;
            let mut painter = self.gpu.renderer.write();
            let filter = wgpu::FilterMode::Linear;
            for i in 0..panes.len() {
                self.renderer.pane(i);
                let Some(result) = self.renderer.result() else { continue };
                match self.pictures.get(i) {
                    Some(id) => painter.update_egui_texture_from_wgpu_texture(&self.gpu.device, result, filter, *id),
                    None => self.pictures.push(painter.register_native_texture(&self.gpu.device, result, filter)),
                }
            }
            self.renderer.pane(0);
        }
        let titles: &[&str] = match self.split {
            Split::Off => &[],
            Split::Original => &["Changed", "Original"],
            Split::Sides => &["", "Top", "Front", "Side"],
            Split::Files => &[],
        };
        for (i, (pane, texture)) in panes.iter().zip(&self.pictures).enumerate() {
            if self.split == Split::Files && i == 1 {
                continue;
            }
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(*texture, *pane, uv, Color32::WHITE);
            if let Some(title) = titles.get(i).filter(|t| !t.is_empty()) {
                let place = pane.center_bottom() - vec2(0.0, 10.0);
                ui.painter().text(place, egui::Align2::CENTER_BOTTOM, title, egui::FontId::proportional(12.0), Color32::from_gray(210));
            }
        }
        if let Some(tool) = self.tool {
            let hovered = response.hover_pos().and_then(|p| view.handle_at(rect, tool, p));
            view.paint_handles(ui, rect, tool, self.grab.map(|g| g.axis).or(hovered));
        }
        axis_cross(ui, rect, view);
        view_cube(ui, rect, view);
        statistics(ui, rect, view);
        if self.split == Split::Files {
            self.other_file(ui, rect, panes[1], pixels(&panes[1]));
        }
        self.overlay(ui, rect);
        self.loading_overlay(ui, rect);
    }

    /// The second file next to the open one.
    fn other_file(&mut self, ui: &mut Ui, own: Rect, pane: Rect, size: [u32; 2]) {
        let Some(other) = self.compare.choose(self.active, self.tabs.iter().map(|t| t.path.as_path())) else {
            (self.split, self.redraw) = (Split::Off, true);
            return;
        };
        let camera = self.tabs[self.active].view.camera.clone();
        let view = &mut self.tabs[other].view;
        view.options = self.options.clone();
        let before = std::mem::replace(&mut view.camera, camera);
        self.compare.picture(ui, &self.gpu, view, pane, size);
        view.camera = before;
        for (rect, tab) in [(own, self.active), (pane, other)] {
            let title = &self.tabs[tab].view.loaded.scene.title;
            let place = rect.center_bottom() - vec2(0.0, 44.0);
            ui.painter().with_clip_rect(rect).text(place, Align2::CENTER_BOTTOM, title, FontId::proportional(12.0), Color32::from_gray(210));
        }
        let names: Vec<(usize, String)> = self.tabs.iter().enumerate().filter(|t| t.0 != self.active).map(|(i, t)| (i, t.view.loaded.scene.title.clone())).collect();
        let picked = self.compare.window(ui.ctx(), &self.tabs[self.active].view, &self.tabs[other].view, pane, other, &names);
        if let Some(i) = picked {
            self.compare.with = Some(self.tabs[i].path.clone());
            self.redraw = true;
        }
    }

    /// Small tool column at the top left of the 3D view.
    fn overlay(&mut self, ui: &mut Ui, rect: Rect) {
        let area = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2((rect.width() - 16.0).max(0.0), 34.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let square = vec2(32.0, 32.0);
                for (tool, symbol, hint) in [
                    (Tool::Move, icon::ARROWS_OUT_CARDINAL, "Move (G)"),
                    (Tool::Turn, icon::ARROWS_CLOCKWISE, "Rotate (R)"),
                    (Tool::Scale, icon::RESIZE, "Scale (S)"),
                ] {
                    let on = self.tool == Some(tool);
                    let kind = if on { Kind::Accent } else { Kind::Standard };
                    if sized_button(ui, symbol, "", kind, square).on_hover_text(hint).clicked() {
                        self.tool = (!on).then_some(tool);
                    }
                }
                let (symbol, hint) = if self.whole_model {
                    (icon::PACKAGE, "Selecting whole modelbins. Click to select single meshes.")
                } else {
                    (icon::HAND_POINTING, "Selecting single meshes. Click to select whole modelbins.")
                };
                if sized_button(ui, symbol, "", Kind::Standard, square).on_hover_text(hint).clicked() {
                    self.whole_model = !self.whole_model;
                }
                let kind = if self.snap { Kind::Accent } else { Kind::Standard };
                let hint = "Snap: moves by 1 cm, turns by 5° and scales by 5 %";
                if sized_button(ui, icon::GRID_FOUR, "", kind, square).on_hover_text(hint).clicked() {
                    self.snap = !self.snap;
                }
                let selected = self.tabs.get(self.active).is_some_and(|t| t.view.selected.is_some());
                ui.add_enabled_ui(selected, |ui| {
                    if sized_button(ui, icon::EYE_SLASH, "", Kind::Standard, square).on_hover_text("Hide Selected (H)").clicked() {
                        self.change(View::hide_selected);
                    }
                    if sized_button(ui, icon::CROSSHAIR, "", Kind::Standard, square).on_hover_text("Focus Selected (F)").clicked() {
                        let aspect = self.aspect;
                        self.change(|v| v.frame_selected(aspect));
                    }
                });
                // With little room the rest goes below.
                let narrow = ui.available_width() < 210.0;
                let place = if narrow { Rect::from_min_size(rect.min + vec2(8.0, 46.0), vec2(rect.width() - 16.0, 30.0)) } else { ui.available_rect_before_wrap() };
                let layout = if narrow { egui::Layout::left_to_right(egui::Align::Center) } else { egui::Layout::right_to_left(egui::Align::Center) };
                ui.scope_builder(egui::UiBuilder::new().max_rect(place).layout(layout), |ui| {
                    let kind = if self.options.upgrades { Kind::Accent } else { Kind::Standard };
                    if sized_button(ui, "", "Upgrade parts", kind, vec2(0.0, 30.0)).clicked() {
                        self.options.upgrades = !self.options.upgrades;
                    }
                    let name = SHADINGS.iter().find(|s| s.0 == self.options.shading).map_or("", |s| s.1);
                    egui::ComboBox::from_id_salt("shading").selected_text(name).show_ui(ui, |ui| {
                        for (shading, name) in SHADINGS {
                            ui.selectable_value(&mut self.options.shading, shading, name);
                        }
                    });
                });
            });
        });
    }

    fn loading_overlay(&self, ui: &mut Ui, rect: Rect) {
        let Some(text) = &self.loading else { return };
        let p = palette(ui);
        ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(130));
        let panel = Rect::from_center_size(rect.center(), vec2(360.0, 130.0));
        ui.painter().rect_filled(panel, 8.0, p.layer);
        ui.put(Rect::from_center_size(panel.center() - vec2(0.0, 28.0), vec2(36.0, 36.0)), egui::Spinner::new().size(36.0));
        let at = panel.center() + vec2(0.0, 18.0);
        ui.painter().text(at, Align2::CENTER_CENTER, "Loading", FontId::new(16.0, theme::semibold()), p.text);
        let clip = ui.painter().with_clip_rect(panel.shrink(8.0));
        clip.text(at + vec2(0.0, 24.0), Align2::CENTER_CENTER, text, FontId::proportional(12.0), p.secondary);
    }
}

const SHADINGS: [(Shading, &str); 4] = [
    (Shading::Rendered, "Rendered"),
    (Shading::Solid, "Solid"),
    (Shading::Normals, "Normal directions"),
    (Shading::Checker, "UV checker"),
];

/// Position, scale and rotation with a button that takes them back
fn edit_fields(ui: &mut Ui, edit: &mut torqsmith_formats::transform::Edit, size: bool) {
    let secondary = palette(ui).secondary;
    for (label, value, speed) in
        [("Position", &mut edit.position, 0.002), ("Scale", &mut edit.scale, 0.005), ("Rotation (Degrees)", &mut edit.rotation, 0.5)]
    {
        if label == "Scale" && !size {
            continue;
        }
        ui.label(strong(label, 12.0));
        ui.columns(3, |columns| {
            for (i, column) in columns.iter_mut().enumerate() {
                column.horizontal(|ui| {
                    ui.label(RichText::new(["X", "Y", "Z"][i]).size(11.0).color(secondary));
                    let range = if label == "Scale" { 0.001..=1000.0 } else { f32::MIN..=f32::MAX };
                    let field = egui::DragValue::new(&mut value[i]).speed(speed).range(range).max_decimals(4);
                    ui.add_sized([ui.available_width(), 24.0], field);
                });
            }
        });
    }
    ui.add_enabled_ui(!edit.is_empty(), |ui| {
        if theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Reset Transformations", Kind::Standard).clicked() {
            *edit = torqsmith_formats::transform::Edit::at(edit.pivot);
        }
    });
}

fn slider(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.label(RichText::new(label).size(12.0));
    ui.add(egui::Slider::new(value, range).max_decimals(2));
}

fn color_button(ui: &mut Ui, color: &mut [f32; 3]) {
    // The view works with colors as shown on screen, like the button.
    let mut bytes = color.map(|c| (c * 255.0).round() as u8);
    if ui.color_edit_button_srgb(&mut bytes).changed() {
        *color = bytes.map(|c| c as f32 / 255.0);
    }
}

/// Opens the folders and the model that contain the selected mesh.
fn reveal_in_tree(view: &View, open: &mut HashSet<String>) {
    let Some(id) = view.selected else { return };
    let path = &view.loaded.scene.models[view.loaded.scene.instances[id.0].model].path;
    let mut key = String::new();
    open.insert(key.clone());
    for part in path.split('/').filter(|p| !p.is_empty()) {
        key = format!("{key}/{part}");
        open.insert(key.clone());
    }
}

struct TreeView<'a> {
    view: &'a mut View,
    open: &'a mut HashSet<String>,
    /// Meshes allowed by the view options, by model.
    meshes: HashMap<usize, Vec<MeshId>>,
    filter: String,
    changed: bool,
}

impl TreeView<'_> {
    fn collect(&self, node: &Node, out: &mut Vec<MeshId>) {
        if let Some(ids) = node.model.and_then(|m| self.meshes.get(&m)) {
            out.extend(ids);
        }
        node.children.values().for_each(|child| self.collect(child, out));
    }

    fn matches(&self, node: &Node, name: &str) -> bool {
        self.filter.is_empty()
            || name.to_lowercase().contains(&self.filter)
            || node.children.iter().any(|(name, child)| self.matches(child, name))
            || node.model.is_some_and(|m| {
                let meshes = &self.view.loaded.scene.models[m].model.meshes;
                meshes.iter().any(|m| {
                    m.name.to_lowercase().contains(&self.filter) || m.material_name.to_lowercase().contains(&self.filter)
                })
            })
    }

    fn node(&mut self, ui: &mut Ui, node: &Node, name: &str, key: &str, depth: usize) {
        let mut ids = Vec::new();
        self.collect(node, &mut ids);
        if ids.is_empty() || !self.matches(node, name) {
            return;
        }
        let symbol = match (depth, node.model) {
            (_, Some(_)) => icon::CUBE,
            (0, _) => icon::FILE_ZIP,
            _ => icon::FOLDER,
        };
        let selected = self.view.whole_model && self.view.selected.is_some_and(|s| ids.contains(&s)) && node.model.is_some();
        let open = self.open.contains(key) || !self.filter.is_empty();
        let checked = ids.iter().any(|id| !self.view.hidden.contains(id));
        let row = tree_row(ui, depth, Some(open), checked, symbol, name, selected);
        if row.toggled && !self.open.remove(key) {
            self.open.insert(key.to_owned());
        }
        if row.checked {
            for id in &ids {
                if checked { self.view.hidden.insert(*id) } else { self.view.hidden.remove(id) };
            }
            self.changed = true;
        }
        if row.clicked && node.model.is_some() {
            self.view.selected = ids.first().copied();
            self.changed = true;
        }
        if !open {
            return;
        }
        for (name, child) in &node.children {
            self.node(ui, child, name, &format!("{key}/{name}"), depth + 1);
        }
        if node.model.is_some() {
            for id in ids {
                let name = self.view.mesh(id).name.clone();
                let checked = !self.view.hidden.contains(&id);
                let selected = self.view.is_selected(id);
                let row = tree_row(ui, depth + 1, None, checked, icon::POLYGON, &name, selected);
                if row.checked {
                    if checked { self.view.hidden.insert(id) } else { self.view.hidden.remove(&id) };
                    self.changed = true;
                }
                if row.clicked {
                    self.view.selected = (!selected).then_some(id);
                    self.changed = true;
                }
            }
        }
    }
}

struct RowResult {
    toggled: bool,
    checked: bool,
    clicked: bool,
}

fn write_changes(files: &[(kit::Source, Vec<u8>)]) -> Result<(), String> {
    files.iter().try_for_each(|(source, bytes)| source.write(bytes))
}

/// Arrow, check box, icon and name. `open` is None for entries without children.
fn tree_row(ui: &mut Ui, depth: usize, open: Option<bool>, checked: bool, symbol: &str, name: &str, selected: bool) -> RowResult {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let mut result = RowResult { toggled: false, checked: false, clicked: response.clicked() };
    if !ui.is_rect_visible(rect) {
        return result;
    }
    if selected || response.hovered() {
        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 1.0)), theme::RADIUS, p.subtle);
    }
    if selected {
        crate::pages::indicator(ui, rect);
    }
    let x = rect.left() + 4.0 + depth as f32 * 14.0;
    let arrow = Rect::from_center_size(pos2(x + 8.0, rect.center().y), vec2(20.0, 24.0));
    if let Some(open) = open {
        let caret = if open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
        ui.painter().text(arrow.center(), Align2::CENTER_CENTER, caret, FontId::proportional(11.0), p.text);
        result.toggled = ui.interact(arrow, response.id.with("arrow"), Sense::click()).clicked() || response.double_clicked();
    }
    let check = Rect::from_center_size(pos2(x + 30.0, rect.center().y), vec2(18.0, 18.0));
    result.checked = ui.interact(check.expand(2.0), response.id.with("check"), Sense::click()).clicked();
    if checked {
        ui.painter().rect_filled(check, 4.0, p.accent);
        ui.painter().text(check.center(), Align2::CENTER_CENTER, icon::CHECK, FontId::proportional(12.0), p.on_accent);
    } else {
        ui.painter().rect_stroke(check, 4.0, Stroke::new(1.0, p.tertiary), egui::StrokeKind::Inside);
    }
    let middle = rect.center().y;
    ui.painter().text(pos2(x + 48.0, middle), Align2::LEFT_CENTER, symbol, FontId::proportional(15.0), p.secondary);
    let clip = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    clip.text(pos2(x + 70.0, middle), Align2::LEFT_CENTER, name, FontId::proportional(12.0), p.text);
    response.on_hover_text(name);
    result
}

fn statistics(ui: &Ui, rect: Rect, view: &View) {
    let (mut meshes, mut vertices, mut triangles) = (0, 0, 0);
    for id in view.visible() {
        let mesh = view.mesh(id);
        meshes += 1;
        vertices += mesh.positions.len();
        triangles += mesh.indices.len() / 3;
    }
    let mut text = format!("Meshes: {}  |  Verts: {}  |  Tris: {}", grouped(meshes), grouped(vertices), grouped(triangles));
    if let Some(id) = view.selected {
        let finish = view.loaded.looks[view.loaded.scene.instances[id.0].model][id.1].finish;
        text += &format!("  |  {}", finish.label());
    }
    let galley = ui.painter().layout_no_wrap(text, FontId::monospace(11.0), Color32::from_white_alpha(217));
    let size = galley.size() + vec2(16.0, 8.0);
    let at = rect.left_bottom() + vec2(8.0, -8.0 - size.y);
    ui.painter().rect_filled(Rect::from_min_size(at, size), 4.0, Color32::from_black_alpha(170));
    ui.painter().galley(at + vec2(8.0, 4.0), galley, Color32::WHITE);
}

/// 184679 becomes "184,679".
fn grouped(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Turns a direction of the scene into one on the screen; the third value grows towards the viewer.
fn on_screen(view: &View, v: Vec3) -> (egui::Vec2, f32) {
    let (right, up) = view.camera.axes();
    (vec2(v.dot(right), -v.dot(up)), v.dot(view.camera.backward()))
}

fn axis_cross(ui: &Ui, rect: Rect, view: &View) {
    let center = rect.left_bottom() + vec2(80.0, -90.0);
    let axes = [
        (Vec3::X, "X", Color32::from_rgb(230, 40, 40)),
        (Vec3::Y, "Y", Color32::from_rgb(40, 150, 40)),
        (Vec3::Z, "Z", Color32::from_rgb(50, 80, 240)),
    ];
    let mut axes = axes.map(|(axis, name, color)| (on_screen(view, axis), name, color));
    axes.sort_by(|a, b| a.0.1.total_cmp(&b.0.1));
    for ((direction, _), name, color) in axes {
        ui.painter().arrow(center, direction * 36.0, Stroke::new(3.0, color));
        let grey = palette(ui).tertiary;
        ui.painter().text(center + direction * 50.0, Align2::CENTER_CENTER, name, FontId::proportional(14.0), grey);
    }
}

/// Side, its letter and two directions that span it.
const SIDES: [(Vec3, &str); 6] = [
    (Vec3::Z, "F"),
    (Vec3::NEG_Z, "B"),
    (Vec3::X, "R"),
    (Vec3::NEG_X, "L"),
    (Vec3::Y, "U"),
    (Vec3::NEG_Y, "D"),
];

fn cube_center(rect: Rect) -> egui::Pos2 {
    rect.right_bottom() - vec2(70.0, 70.0)
}

/// Corners of the visible sides on the screen, with brightness.
fn cube_sides(rect: Rect, view: &View) -> Vec<(Vec3, &'static str, Vec<egui::Pos2>, f32)> {
    let center = cube_center(rect);
    let visible = SIDES.into_iter().filter_map(|(normal, name)| {
        let (_, facing) = on_screen(view, normal);
        if facing <= 0.02 {
            return None;
        }
        let a = if normal.y.abs() > 0.5 { Vec3::X } else { Vec3::Y };
        let b = normal.cross(a);
        let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
        let points = corners.map(|(i, j)| center + on_screen(view, normal + a * i + b * j).0 * 22.0).to_vec();
        Some((normal, name, points, facing))
    });
    visible.collect()
}

fn view_cube(ui: &Ui, rect: Rect, view: &View) {
    for (_, name, points, facing) in cube_sides(rect, view) {
        let grey = (95.0 + 75.0 * facing) as u8;
        let middle = points.iter().fold(egui::Vec2::ZERO, |sum, p| sum + p.to_vec2()) / 4.0;
        let line = Stroke::new(1.0, Color32::from_gray(60));
        ui.painter().add(egui::Shape::convex_polygon(points, Color32::from_gray(grey), line));
        let font = FontId::new(10.0 + 10.0 * facing, theme::bold());
        ui.painter().text(middle.to_pos2(), Align2::CENTER_CENTER, name, font, Color32::from_gray(235));
    }
}

/// The side of the view cube under the pointer.
fn cube_side(rect: Rect, view: &View, pointer: egui::Pos2) -> Option<Vec3> {
    cube_sides(rect, view).into_iter().find(|(_, _, points, _)| inside(points, pointer)).map(|s| s.0)
}

/// Whether a point lies in a convex polygon.
fn inside(points: &[egui::Pos2], p: egui::Pos2) -> bool {
    let side = |i: usize| {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
    };
    let positive = (0..points.len()).filter(|&i| side(i) > 0.0).count();
    positive == 0 || positive == points.len()
}

/// Every texture of a surface, with a note where the game's own file is missing.
fn texture_list(view: &View, look: &torqsmith_formats::material::Look) -> String {
    let [normal, surface, alpha, glow] = look.maps.textures();
    let all = [("Color", look.diffuse_texture.as_ref()), ("Relief", normal), ("Roughness", surface), ("Alpha", alpha), ("Glow", glow)];
    let line = |(kind, path): (&str, &String)| {
        let there = view.loaded.textures.contains_key(&path.to_lowercase());
        format!("{kind}: {}{}", torqsmith_formats::scene::file_name(&path.replace('\\', "/")), if there { "" } else { " (only in the game)" })
    };
    all.into_iter().filter_map(|(kind, path)| Some(line((kind, path?)))).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_polygons() {
        assert_eq!((grouped(7), grouped(1234), grouped(1_234_567)), ("7".into(), "1,234".into(), "1,234,567".into()));
        let square = [pos2(0.0, 0.0), pos2(2.0, 0.0), pos2(2.0, 2.0), pos2(0.0, 2.0)];
        assert!(inside(&square, pos2(1.0, 1.0)) && !inside(&square, pos2(3.0, 1.0)));
    }
}
