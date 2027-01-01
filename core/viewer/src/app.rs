//! The window: title bar, navigation, search, status bar and dialogs around the pages.

use crate::{
    Platform,
    backup_page::{self, BackupPage},
    assistant_page::AssistantPage,
    bake_page::BakePage,
    batch_page::BatchPage,
    blender,
    bxml_page::BxmlPage,
    carbin_page::CarbinPage,
    colors_page::ColorsPage,
    convert_page::ConvertPage,
    creator_page::CreatorPage,
    database_pages::{BrowserPage, CarsPage, Shop},
    animation_page::AnimationPage,
    merge_page::MergePage,
    save_page::SavePage,
    data::{self, NAVIGATION, Nav, Page, SHORTCUTS},
    fxb_page::FxbPage,
    kit::{Job, ToolPage},
    lights_page::LightsPage,
    livery_page::LiveryPage,
    markdown,
    materials_page::{ExtractorPage, ShadersPage},
    modelbin_page::ModelbinPage,
    neon_page::NeonPage,
    pages::{self, keys},
    physics_page::PhysicsPage,
    project_page::ProjectPage,
    recovery::{self, Recovery},
    scene_xml_page::SceneXmlPage,
    store::{self, Settings},
    vault::Vault,
    strings_page::StringsPage,
    validator_page::ValidatorPage,
    wheel_page::WheelPage,
    swatch_page::SwatchPage,
    update::Updater,
    theme::{self, Kind, button, caption, palette, strong},
    viewer_page::ViewerPage,
    zip_page::{self, ZipPage},
};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Key, Layout, Modifiers, Rect, RichText, ScrollArea, Sense, Stroke, Ui,
    UiBuilder, pos2, vec2,
};
use egui_phosphor::regular as icon;
use crate::{auto_car::Target as Maker, studio::any::Any};
use torqsmith_formats::games::Game;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const TITLE_BAR: f32 = 42.0;
const STATUS_BAR: f32 = 26.0;
const MENU: f32 = 236.0;
const MENU_COMPACT: f32 = 48.0;
/// Below this width the menu shows only icons.
const NARROW: f32 = 1100.0;

pub enum Dialog {
    About,
    Welcome { hide: bool },
    Changelog,
    Shortcuts { filter: String },
    Discord,
    Licenses,
    Update,
    Error(String),
    /// Unsaved work of an earlier run
    Recover(Vec<recovery::Entry>),
    OpenWith { path: PathBuf, info: String, choice: usize },
}

pub struct Picture(egui::TextureHandle);

impl Picture {
    fn load(ctx: &egui::Context, name: &str, png: &[u8]) -> Self {
        let icon = eframe::icon_data::from_png_bytes(png).expect("built-in picture");
        let size = [icon.width as usize, icon.height as usize];
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
        let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..Default::default() };
        Self(ctx.load_texture(name, image, options))
    }
    pub fn paint(&self, ui: &Ui, rect: Rect) {
        egui::Image::new(&self.0).paint_at(ui, rect);
    }
}

/// What all pages share.
/// The game, the archive that is read now, and the result
type Listing = (&'static str, Arc<Mutex<String>>, Job<Result<usize, String>>);

pub struct Shared {
    pub platform: Platform,
    pub settings: Settings,
    pub status: String,
    pub dialog: Option<Dialog>,
    pub logo: Picture,
    pub discord: Picture,
    pub graphics: String,
    pub updater: Updater,
    /// The open car database
    pub shop: Shop,
    pub thumbnails: crate::thumbnails::Thumbnails,
    /// Photos the game took of the cars in the garage
    pub photos: crate::thumbnails::Thumbnails,
    /// The last errors, for a bug report
    pub errors: Vec<String>,
    /// A bug report that waits for the picture of the window
    pub report: Option<crate::report::Waiting>,
    /// List of game files being made: the game, the archive it reads, and the result
    pub listing: Option<Listing>,
    /// Number of files in the lists that exist
    pub lists: HashMap<&'static str, Option<usize>>,
    /// For 3D views in the pages; missing in tests
    pub gpu: Option<eframe::egui_wgpu::RenderState>,
    /// Page to show next, with a file for it.
    next: Option<(Page, Option<PathBuf>)>,
    /// More files to open, one after the other
    queue: Vec<(Page, PathBuf)>,
    open: Option<PathBuf>,
    saved: Option<PathBuf>,
}

impl Shared {
    pub fn new(ctx: &egui::Context, platform: Platform, settings: Settings, graphics: String) -> Self {
        Self {
            platform,
            settings,
            status: "Ready".into(),
            dialog: None,
            logo: Picture::load(ctx, "logo", include_bytes!("../assets/logo.png")),
            discord: Picture::load(ctx, "discord", include_bytes!("../assets/discord_logo.png")),
            graphics,
            updater: Updater::default(),
            gpu: None,
            shop: Shop::default(),
            thumbnails: Default::default(),
            photos: Default::default(),
            errors: Vec::new(),
            report: None,
            listing: None,
            lists: HashMap::new(),
            next: None,
            queue: Vec::new(),
            open: None,
            saved: None,
        }
    }
    pub fn go(&mut self, page: Page) {
        self.next = Some((page, None));
    }
    pub fn open_in(&mut self, page: Page, path: PathBuf) {
        if !path.exists() {
            self.status = format!("{} no longer exists.", path.display());
            self.settings.recent.retain(|r| r.path != path);
            self.save();
            return;
        }
        self.remember(&path, page);
        self.next = Some((page, Some(path)));
    }
    /// Opens a file as soon as the ones before it are open.
    pub fn later(&mut self, page: Page, path: PathBuf) {
        self.queue.push((page, path));
    }
    /// Opens a file in the tool that fits; asks when several do.
    pub fn open_path(&mut self, path: PathBuf) {
        self.open = Some(path);
    }
    pub fn pick_any_file(&mut self) {
        let dialog = rfd::FileDialog::new()
            .add_filter("Forza", data::EXTENSIONS)
            .add_filter("All files", &["*"]);
        if let Some(file) = dialog.pick_file() {
            self.open_path(file);
        }
    }
    pub fn remember(&mut self, path: &Path, page: Page) {
        self.settings.add_recent(path, page);
        self.save();
    }
    pub fn save(&mut self) {
        if let Err(e) = self.settings.save() {
            self.status = format!("The settings could not be saved: {e}");
        }
    }
    pub fn error(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.errors.push(format!("{} UTC: {text}", crate::report::time_text()));
        if self.errors.len() > 200 {
            self.errors.remove(0);
        }
        self.dialog = Some(Dialog::Error(text));
    }
    /// Reports a written file; the status bar offers to show it.
    pub fn saved(&mut self, path: &Path) {
        self.status = format!("Saved {}", path.display());
        self.saved = Some(path.to_owned());
        if self.settings.vault_log
            && let Some(vault) = Vault::open(&self.settings.vault)
            && let Err(e) = vault.log(store::now(), &format!("Saved `{}`", path.display()))
        {
            self.status = format!("Saved, but not noted in Obsidian. {e}");
        }
    }
    pub fn open_url(&self, url: &str) {
        (self.platform.open)(url.as_ref());
    }
}

pub struct App {
    shared: Shared,
    page: Page,
    history: Vec<Page>,
    /// The entry of the page has to be scrolled into view
    show_in_menu: bool,
    closed_groups: HashSet<&'static str>,
    pane_open: bool,
    search: String,
    focus_search: bool,
    viewer: ViewerPage,
    /// The same viewer in the menus of the other games, each with its own open files
    more_viewers: HashMap<Page, ViewerPage>,
    /// Editors, created when they are first used and kept while the app runs
    tools: HashMap<Page, Box<dyn ToolPage>>,
    docs: pages::Docs,
    connected: Option<(&'static str, PathBuf)>,
    connected_checked: f64,
    /// A new version was found and is announced as soon as no other window is open.
    update_waiting: bool,
    recovery: Recovery,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, platform: Platform, file: Option<PathBuf>) -> Result<Self, String> {
        let gpu = cc.wgpu_render_state.as_ref().ok_or("no graphics device")?.clone();
        #[cfg(target_os = "macos")]
        crate::vibrancy::install(cc);
        crate::report::remember_crashes();
        let mut app = Self::with(&cc.egui_ctx, platform, Settings::load(), gpu, file);
        let left = recovery::left_behind();
        if !left.is_empty() {
            app.shared.dialog = Some(Dialog::Recover(left));
        }
        blender::listen(&cc.egui_ctx);
        app.shared.updater.check_on_start(&cc.egui_ctx, &mut app.shared.settings);
        Ok(app)
    }

    /// The app without a window of its own, for pictures of the pages too
    pub fn with(ctx: &egui::Context, platform: Platform, settings: Settings, gpu: eframe::egui_wgpu::RenderState, file: Option<PathBuf>) -> Self {
        theme::install_fonts(ctx);
        theme::apply(ctx, &settings.theme, &settings.accent);
        let info = gpu.adapter.get_info();
        let graphics = format!("{:?}, {}", info.backend, info.name);
        let mut shared = Shared::new(ctx, platform, settings, graphics);
        shared.gpu = Some(gpu.clone());
        match file {
            Some(file) => shared.open = Some(file),
            None if shared.settings.welcome_hidden_for != env!("CARGO_PKG_VERSION") => shared.dialog = Some(Dialog::About),
            None => {}
        }
        Self {
            shared,
            page: Page::Home,
            history: Vec::new(),
            show_in_menu: true,
            closed_groups: NAVIGATION
                .iter()
                .filter_map(|n| match n {
                    Nav::Group { title, .. } => Some(*title),
                    _ => None,
                })
                .collect(),
            pane_open: true,
            search: String::new(),
            focus_search: false,
            viewer: ViewerPage::new(gpu, Page::Viewer),
            more_viewers: HashMap::new(),
            tools: HashMap::new(),
            docs: Default::default(),
            connected: None,
            connected_checked: f64::NEG_INFINITY,
            update_waiting: false,
            recovery: Recovery::default(),
        }
    }

    /// Starts with a page instead of the welcome window; for pictures.
    #[cfg(test)]
    pub fn show_page(&mut self, page: Page, file: Option<PathBuf>) {
        self.shared.dialog = match std::env::var("TORQSMITH_DIALOG").as_deref() {
            Ok("welcome") => Some(Dialog::Welcome { hide: false }),
            Ok("about") => Some(Dialog::About),
            Ok("changelog") => Some(Dialog::Changelog),
            _ => None,
        };
        self.shared.next = Some((page, file));
    }

    /// For pictures: does what a user would do next.
    #[cfg(test)]
    pub fn act(&mut self, page: Page, what: &str) {
        if let Some(viewer) = self.viewer_of(page) {
            viewer.demo();
        }
        if let Some(tool) = tool(&mut self.tools, page) {
            tool.demo(what);
        }
    }

    /// The 3D viewer of a page, if the page is one
    fn viewer_of(&mut self, page: Page) -> Option<&mut ViewerPage> {
        if page == Page::Viewer {
            return Some(&mut self.viewer);
        }
        let gpu = self.shared.gpu.as_ref().filter(|_| data::OTHER_VIEWERS.contains(&page))?;
        Some(self.more_viewers.entry(page).or_insert_with(|| ViewerPage::new(gpu.clone(), page)))
    }

    fn navigate(&mut self, page: Page) {
        if page != self.page {
            self.history.push(self.page);
            self.page = page;
        }
        self.show_in_menu = true;
        // The menu shows where the page belongs.
        for entry in NAVIGATION {
            if let Nav::Group { title, pages, .. } = entry
                && pages.contains(&page)
            {
                self.open_group(title);
            }
        }
        self.connected_checked = f64::NEG_INFINITY;
    }

    /// Opens a group of the menu and closes the others, so that the list stays short.
    fn open_group(&mut self, title: &'static str) {
        self.closed_groups = NAVIGATION.iter().filter_map(|n| if let Nav::Group { title, .. } = n { Some(*title) } else { None }).filter(|t| *t != title).collect();
        // Its section has to be open as well.
        let mut section = "";
        for entry in NAVIGATION {
            match entry {
                Nav::Section(name) => section = name,
                Nav::Group { title: t, .. } if *t == title => break,
                _ => {}
            }
        }
        self.shared.settings.folded.retain(|f| f != section);
    }

    /// Carries out what the pages asked for.
    fn requests(&mut self, ctx: &egui::Context) {
        crate::report::poll(ctx, &mut self.shared);
        if let Some((page, file)) = blender::request() {
            self.shared.open_in(page, file);
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if self.shared.next.is_none() && !self.shared.queue.is_empty() {
            let (page, file) = self.shared.queue.remove(0);
            self.shared.next = Some((page, Some(file)));
        }
        if let Some(path) = self.shared.open.take() {
            match data::tools_for(&path) {
                [] => {
                    self.shared.status = format!(
                        "No tool opens {} files yet.",
                        path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default()
                    );
                }
                [page] => self.shared.open_in(*page, path),
                _ => {
                    let info = zip_page::describe(&path);
                    self.shared.dialog = Some(Dialog::OpenWith { path, info, choice: 0 });
                }
            }
        }
        if let Some((page, file)) = self.shared.next.take() {
            self.navigate(page);
            if let Some(file) = file {
                if let Some(viewer) = self.viewer_of(page) {
                    viewer.open(ctx, file);
                } else if let Some(tool) = tool(&mut self.tools, page) {
                    tool.open(ctx, &mut self.shared, file);
                }
            }
        }
    }

    fn drop_files(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for file in files {
            let fits = data::tools_for(&file).contains(&self.page);
            match self.page {
                // Files dropped on the Zip Viewer may also be meant for a new archive.
                Page::Zip => {
                    if let Some(tool) = tool(&mut self.tools, Page::Zip) {
                        tool.open(ctx, &mut self.shared, file);
                    }
                }
                page if fits => self.shared.open_in(page, file),
                _ => self.shared.open_path(file),
            }
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("drop")));
            let screen = ctx.content_rect();
            painter.rect_filled(screen, 0.0, Color32::from_black_alpha(100));
            let panel = Rect::from_center_size(screen.center(), vec2(320.0, 130.0));
            let accent = Color32::from_rgb(0x5C, 0xC8, 0xFF);
            painter.rect(panel, 8.0, Color32::from_gray(0x2C), Stroke::new(2.0, accent), egui::StrokeKind::Inside);
            let c = panel.center();
            painter.text(c - vec2(0.0, 22.0), Align2::CENTER_CENTER, icon::DOWNLOAD_SIMPLE, FontId::proportional(34.0), Color32::WHITE);
            let text = "Drop to open in the right tool";
            painter.text(c + vec2(0.0, 26.0), Align2::CENTER_CENTER, text, FontId::new(16.0, theme::semibold()), Color32::WHITE);
        }
    }

    // ------------------------------------------------------------ title bar

    fn title_panel(&mut self, ui: &mut Ui, color: Color32) {
        let top = egui::Panel::top("title").exact_size(TITLE_BAR).resizable(false).show_separator_line(false);
        top.frame(egui::Frame::new().fill(color)).show(ui, |ui| self.title_bar(ui));
    }

    fn title_bar(&mut self, ui: &mut Ui) {
        let frame = cfg!(windows);
        let p = palette(ui);
        let bar = ui.max_rect();
        if frame {
            ui.set_max_width(bar.width() - FRAME_BUTTONS);
        }
        // The Mac's window buttons lie inside this bar unless the sidebar reaches up to the top.
        let mac = window_buttons(ui) && bar.left() < 80.0;
        drag_window(ui, bar, "title-bar");
        ui.horizontal_centered(|ui| {
            ui.add_space(if mac { 80.0 } else { 6.0 });
            ui.add_enabled_ui(!self.history.is_empty(), |ui| {
                if theme::sized_button(ui, icon::ARROW_LEFT, "", Kind::Ghost, vec2(40.0, 32.0)).on_hover_text("Back").clicked()
                    && let Some(page) = self.history.pop()
                {
                    self.page = page;
                }
            });
            self.game_status(ui);
            ui.label(RichText::new(self.page.tool().title).font(FontId::new(13.0, theme::semibold())).color(p.text));
            if self.viewer_of(self.page).is_some() {
                ui.add_space(12.0);
                let viewer = if self.page == Page::Viewer { Some(&mut self.viewer) } else { self.more_viewers.get_mut(&self.page) };
                viewer.expect("just made").commands(ui, &mut self.shared);
            }
        });
        if frame {
            own_frame(ui, bar);
        }
    }

    fn game_status(&mut self, ui: &mut Ui) {
        let mode = self.shared.settings.status_display.clone();
        if mode == "Hidden" {
            return;
        }
        let now = ui.input(|i| i.time);
        if now - self.connected_checked > 30.0 {
            self.connected = self.shared.settings.connected_game();
            self.connected_checked = now;
        }
        let p = palette(ui);
        let (text, color) = match &self.connected {
            Some((id, path)) if mode == "Full" => {
                let name = data::GAMES.iter().find(|g| g.0 == *id).map_or(*id, |g| g.1);
                (format!("Connected: {name} ({})", path.display()), p.success)
            }
            Some((id, _)) => (format!("Connected: {id}"), p.success),
            None => ("Not connected".into(), p.critical),
        };
        let galley = ui.painter().layout_no_wrap(text, FontId::proportional(11.0), color);
        let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 26.0, 24.0), Sense::click());
        ui.painter().circle_filled(rect.left_center() + vec2(9.0, 0.0), 3.5, color);
        ui.painter().galley(pos2(rect.left() + 18.0, rect.center().y - galley.size().y / 2.0), galley, color);
        if response.on_hover_text("Show which games are set up").clicked() {
            self.shared.go(Page::Setup);
        }
    }

    // ------------------------------------------------------------ navigation

    fn compact(&self, width: f32) -> bool {
        self.shared.settings.navigation == "Compact" || width < NARROW || !self.pane_open
    }

    fn navigation(&mut self, ui: &mut Ui, compact: bool) {
        let p = palette(ui);
        ui.spacing_mut().item_spacing.y = 0.0;
        if ui.max_rect().top() < 1.0 && window_buttons(ui) {
            let bar = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 30.0));
            drag_window(ui, bar, "sidebar-top");
            ui.add_space(26.0);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            ui.add_space(4.0);
            if theme::sized_button(ui, icon::LIST, "", Kind::Ghost, vec2(40.0, 36.0)).clicked() {
                self.pane_open = !self.pane_open;
                if self.pane_open && self.shared.settings.navigation == "Compact" {
                    self.shared.settings.navigation = "Expanded".into();
                    self.shared.save();
                }
            }
            if !compact {
                let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                self.shared.logo.paint(ui, rect);
                let at = pos2(rect.right() + 10.0, rect.center().y);
                theme::brand(ui, at, 14.0, p.text, p.accent_text, true);
            }
        });
        ui.add_space(4.0);
        self.search_box(ui, compact);
        ui.add_space(6.0);

        let footer = 2.0 * NAV_ROW + 13.0;
        let height = ui.available_height() - footer;
        ScrollArea::vertical().max_height(height).auto_shrink(false).show(ui, |ui| {
            let mut folded = false;
            for entry in NAVIGATION {
                match entry {
                    Nav::Section(_) if compact => {
                        folded = false;
                        ui.add_space(5.0);
                        theme::line(ui);
                        ui.add_space(5.0);
                    }
                    Nav::Section(title) => {
                        folded = self.shared.settings.folded.iter().any(|f| f == title);
                        if nav_section(ui, title, !folded).clicked() {
                            if folded {
                                self.shared.settings.folded.retain(|f| f != title);
                            } else {
                                self.shared.settings.folded.push((*title).into());
                            }
                            self.shared.save();
                        }
                    }
                    _ if folded => {}
                    Nav::Item(page) => self.page_item(ui, *page, page.tool().title, 0, compact),
                    Nav::Group { title, icon: symbol, hint, pages } => {
                        let inside = pages.contains(&self.page);
                        let open = !self.closed_groups.contains(title);
                        let response = nav_item(ui, symbol, title, 0, compact, compact && inside, Some(open));
                        let response = response.on_hover_text(*hint);
                        if compact {
                            self.beside(&response, title, pages);
                            continue;
                        }
                        if response.clicked() {
                            if open {
                                self.closed_groups.insert(title);
                            } else {
                                self.open_group(title);
                            }
                        }
                        if open {
                            pages.iter().for_each(|page| self.page_item(ui, *page, data::short_title(title, *page), 1, compact));
                        }
                    }
                }
            }
        });

        theme::line(ui);
        ui.add_space(4.0);
        if nav_item(ui, icon::DISCORD_LOGO, "Discord", 0, compact, false, None).clicked() {
            self.shared.dialog = Some(Dialog::Discord);
        }
        let selected = matches!(self.page, Page::Settings | Page::Setup) || data::IN_SETTINGS.contains(&self.page);
        let response = nav_item(ui, icon::GEAR, "Settings", 0, compact, selected, None);
        if !compact {
            let at = response.rect.right_center() - vec2(12.0, 0.0);
            let version = format!("v{} (BETA)", env!("CARGO_PKG_VERSION"));
            ui.painter().text(at, Align2::RIGHT_CENTER, version, FontId::proportional(10.0), p.secondary);
        }
        if response.clicked() {
            self.shared.go(Page::Settings);
        }
    }

    /// Menu with pages to the right of an entry
    fn beside(&mut self, response: &egui::Response, group: &str, pages: &[Page]) {
        egui::Popup::menu(response).align(egui::RectAlign::RIGHT_START).show(|ui| {
            for page in pages {
                if theme::menu_item(ui, page.tool().icon, data::short_title(group, *page)).clicked() {
                    self.shared.go(*page);
                    ui.close();
                }
            }
        });
    }

    fn page_item(&mut self, ui: &mut Ui, page: Page, title: &str, level: usize, compact: bool) {
        let tool = page.tool();
        let response = nav_item(ui, tool.icon, title, level, compact, self.page == page, None);
        if self.page == page && std::mem::take(&mut self.show_in_menu) && !ui.clip_rect().contains_rect(response.rect) {
            response.scroll_to_me(Some(egui::Align::Center));
        }
        if response.clicked() {
            self.shared.go(page);
        }
        response.context_menu(|ui| {
            let pinned = self.shared.settings.favourites.contains(&page);
            let label = if pinned { "Remove from favourites" } else { "Pin to favourites" };
            if theme::menu_item(ui, icon::STAR, label).clicked() {
                self.shared.settings.toggle_favourite(page);
                self.shared.save();
                ui.close();
            }
        });
    }

    fn top_navigation(&mut self, ui: &mut Ui) {
        ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(40.0);
                for entry in NAVIGATION {
                    match entry {
                        Nav::Section(_) => {
                            ui.separator();
                        }
                        Nav::Item(page) => {
                            let tool = page.tool();
                            let kind = if *page == self.page { Kind::Standard } else { Kind::Ghost };
                            if button(ui, tool.icon, tool.title, kind).clicked() {
                                self.shared.go(*page);
                            }
                        }
                        Nav::Group { title, icon: symbol, pages, .. } => {
                            theme::menu(ui, symbol, title, 32.0, |ui| {
                                for page in *pages {
                                    if theme::menu_item(ui, page.tool().icon, data::short_title(title, *page)).clicked() {
                                        self.shared.go(*page);
                                        ui.close();
                                    }
                                }
                            });
                        }
                    }
                }
                if button(ui, icon::GEAR, "Settings", Kind::Ghost).clicked() {
                    self.shared.go(Page::Settings);
                }
            });
        });
    }

    fn search_box(&mut self, ui: &mut Ui, compact: bool) {
        if compact {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let response = theme::sized_button(ui, icon::MAGNIFYING_GLASS, "", Kind::Ghost, vec2(40.0, 36.0));
                if response.on_hover_text("Search tools and files").clicked() || self.focus_search {
                    // The list needs room for text.
                    self.pane_open = true;
                    self.focus_search = true;
                    if self.shared.settings.navigation == "Compact" {
                        self.shared.settings.navigation = "Expanded".into();
                    }
                }
            });
            return;
        }
        let hint = keys("Search tools and files (Ctrl+K)");
        let response = ui
            .horizontal(|ui| {
                ui.add_space(12.0);
                let edit = egui::TextEdit::singleline(&mut self.search).hint_text(hint).margin(vec2(10.0, 7.0));
                ui.add(edit.desired_width(MENU - 24.0).id(Id::unique("search")))
            })
            .inner;
        if std::mem::take(&mut self.focus_search) {
            response.request_focus();
        }
        let entered = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let popup = egui::Popup::from_response(&response)
            .open(response.has_focus() || entered)
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
            .width(380.0);
        let mut chosen: Option<Found> = None;
        let found = self.find();
        popup.show(|ui| {
            ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for item in &found {
                    if search_row(ui, item).clicked() {
                        chosen = Some(item.clone());
                    }
                }
                if found.is_empty() {
                    ui.label("Nothing found");
                }
            });
        });
        // A click on a row takes the focus away first; the popup of the last frame still delivers it.
        if entered {
            chosen = found.into_iter().next();
        }
        if let Some(item) = chosen {
            self.search.clear();
            response.surrender_focus();
            match item.target {
                Target::Page(page) => self.shared.go(page),
                Target::Recent(path, page) => self.shared.open_in(page, path),
                Target::OpenFile => self.shared.pick_any_file(),
                Target::Shortcuts => self.shared.dialog = Some(Dialog::Shortcuts { filter: String::new() }),
                Target::Changelog => self.shared.dialog = Some(Dialog::Changelog),
            }
        }
    }

    fn find(&self) -> Vec<Found> {
        let query = self.search.to_lowercase();
        let matches = |text: &str| {
            let text = text.to_lowercase();
            query.split_whitespace().all(|w| text.contains(w))
        };
        let commands = [
            ("Open a file...", "Pick any file; it opens in the tool that fits it", icon::FILE_ARROW_UP, Target::OpenFile),
            ("Keyboard shortcuts", "Every shortcut on one page (F1)", icon::KEYBOARD, Target::Shortcuts),
            ("Change log", "What changed in every version", icon::CLOCK_COUNTER_CLOCKWISE, Target::Changelog),
        ];
        let mut found: Vec<Found> = commands
            .into_iter()
            .filter(|c| matches(&format!("{} {}", c.0, c.1)))
            .map(|(title, detail, icon, target)| Found { title: title.into(), detail: detail.into(), icon, target })
            .collect();
        let mut tools = data::search(&query);
        tools.sort_by_key(|t| !self.shared.settings.favourites.contains(&t.page));
        found.extend(tools.into_iter().map(|t| {
            let favourite = if self.shared.settings.favourites.contains(&t.page) { "  (favourite)" } else { "" };
            Found { title: format!("{}{favourite}", t.title), detail: t.description.into(), icon: t.icon, target: Target::Page(t.page) }
        }));
        let limit = if query.is_empty() { 5 } else { 8 };
        let recent = self.shared.settings.recent.iter().filter(|r| matches(&r.path.to_string_lossy())).take(limit);
        let recent: Vec<Found> = recent
            .map(|r| Found {
                title: r.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                detail: format!("Recent  ·  {}  ·  {}", r.page.tool().title, r.path.parent().unwrap_or(Path::new("")).display()),
                icon: icon::CLOCK_COUNTER_CLOCKWISE,
                target: Target::Recent(r.path.clone(), r.page),
            })
            .collect();
        found.truncate(16);
        found.extend(recent);
        found
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        ui.horizontal_centered(|ui| {
            ui.add_space(12.0);
            let tool = self.page.tool();
            let title = if self.page == Page::Setup { "Game folders" } else { tool.title };
            ui.label(RichText::new(tool.icon).size(12.0));
            ui.label(strong(title, 11.0));
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                let hint = keys("Ctrl+K search  ·  F1 shortcuts  ·  drop a file anywhere to open it");
                ui.label(RichText::new(hint).size(11.0).color(p.tertiary));
                if let Some(path) = &self.shared.saved
                    && theme::link(ui, self.shared.platform.reveal_label, 11.0).clicked()
                {
                    (self.shared.platform.reveal)(path);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&self.shared.status).size(11.0).color(p.secondary)).truncate());
                });
            });
        });
    }

    // ------------------------------------------------------------ dialogs

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.shared.dialog.take() else { return };
        let wide = matches!(dialog, Dialog::About | Dialog::Welcome { .. });
        let id = Id::unique("dialog");
        let style = ctx.style_of(ctx.theme());
        let mut frame = egui::Frame::popup(&style).corner_radius(12).inner_margin(if wide { 0 } else { 24 });
        frame.shadow = egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(100) };
        let shared = &mut self.shared;
        let mut keep = true;
        let modal = egui::Modal::new(id).frame(frame).show(ctx, |ui| match &mut dialog {
            Dialog::About => keep = !about(ui, shared),
            Dialog::Welcome { hide } => keep = !welcome(ui, shared, hide),
            Dialog::Changelog => {
                keep = !window(ui, "Change Logs", 640.0, |ui| {
                    ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.6).show(ui, |ui| {
                        caption(ui, "First Torqsmith, then the versions of ForzaTech Studio EXT for Windows it is based on.", 12.0);
                        markdown::show(ui, data::CHANGELOG);
                    });
                });
            }
            Dialog::Shortcuts { filter } => keep = !window(ui, "Keyboard shortcuts", 560.0, |ui| shortcuts(ui, filter)),
            Dialog::Discord => {
                keep = !window(ui, "Discord", 360.0, |ui| {
                    let (label, url) = ("Paris Club — discord.gg/fh5", "https://discord.gg/fh5");
                    let size = vec2(ui.available_width(), 32.0);
                    if theme::sized_button(ui, icon::DISCORD_LOGO, label, Kind::Standard, size).clicked() {
                        shared.open_url(url);
                    }
                });
            }
            Dialog::Update => {
                ui.set_width(480.0);
                ui.label(strong("Update", 20.0));
                ui.add_space(4.0);
                keep = !pages::update_actions(ui, shared);
            }
            Dialog::Licenses => keep = !window(ui, "Third-party licenses", 640.0, licenses),
            Dialog::Error(text) => {
                keep = !window(ui, "This did not work", 460.0, |ui| {
                    ui.add(egui::Label::new(text.as_str()).wrap().selectable(true));
                });
            }
            Dialog::Recover(entries) => keep = !backup_page::recover_dialog(ui, shared, entries),
            Dialog::OpenWith { path, info, choice } => {
                ui.set_width(440.0);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                ui.label(strong(format!("Open {name} with"), 20.0));
                caption(ui, info.as_str(), 12.0);
                ui.add_space(6.0);
                let tools = data::tools_for(path);
                for (i, page) in tools.iter().enumerate() {
                    let tool = page.tool();
                    ui.radio_value(choice, i, format!("{}  -  {}", tool.title, tool.description));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let half = vec2((ui.available_width() - 8.0) / 2.0, 32.0);
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    if theme::sized_button(ui, "", "Open", Kind::Accent, half).clicked() || enter {
                        shared.open_in(tools[*choice], path.clone());
                        keep = false;
                    }
                    keep &= !theme::sized_button(ui, "", "Cancel", Kind::Standard, half).clicked();
                });
            }
        });
        let closed = modal.should_close() || !keep;
        if closed {
            // The start window is followed by the news of this version.
            if matches!(dialog, Dialog::About) {
                self.shared.dialog = Some(Dialog::Welcome { hide: false });
            }
        } else if self.shared.dialog.is_none() {
            self.shared.dialog = Some(dialog);
        }
    }
}

/// The editor of a page; None while it only exists in the Windows version.
pub fn tool(tools: &mut HashMap<Page, Box<dyn ToolPage>>, page: Page) -> Option<&mut Box<dyn ToolPage>> {
    use std::collections::hash_map::Entry;
    Some(match tools.entry(page) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => entry.insert(match page {
            Page::Zip => Box::<ZipPage>::default(),
            Page::Swatchbin => Box::<SwatchPage>::default(),
            Page::Bxml => Box::<BxmlPage>::default(),
            Page::CarSceneXml => Box::<SceneXmlPage>::default(),
            Page::StringTables => Box::<StringsPage>::default(),
            Page::ManufacturerColors => Box::<ColorsPage>::default(),
            Page::Carbin => Box::<CarbinPage>::default(),
            Page::Physics => Box::<PhysicsPage>::default(),
            Page::Lights => Box::<LightsPage>::default(),
            Page::ModelbinEditor => Box::<ModelbinPage>::default(),
            Page::ModelbinCreator => Box::<CreatorPage>::default(),
            Page::Conversion => Box::<ConvertPage>::default(),
            Page::MaterialExtractor => Box::<ExtractorPage>::default(),
            Page::MaterialsShaders => Box::<ShadersPage>::default(),
            Page::DbCars => Box::<CarsPage>::default(),
            Page::DbBrowser => Box::<BrowserPage>::default(),
            Page::DbMerge => Box::<MergePage>::default(),
            Page::DbSave => Box::<SavePage>::default(),
            Page::AnimationSwap => Box::<AnimationPage>::default(),
            Page::Assistant => Box::<AssistantPage>::default(),
            Page::ForzaTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::Forza)),
            Page::GtaTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::GtaVi)),
            Page::VTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::GtaV)),
            Page::IvTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::GtaIv)),
            Page::SaTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::San)),
            Page::AcTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::Corsa)),
            Page::BeamTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::Beam)),
            Page::TruckTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::Truck)),
            Page::MinecraftTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::Minecraft)),
            Page::GmodTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::Gmod)),
            Page::ArmaTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::Arma)),
            Page::DayzTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::DayZ)),
            Page::CyberTuner => Box::new(crate::games::GameTuner::new(torqsmith_formats::tuner::Title::Cyber)),
            Page::Telemetry => Box::<crate::telemetry_page::TelemetryPage>::default(),
            Page::MenuCreator => Box::<crate::games::MenuPage>::default(),
            Page::ModMaker => Box::<crate::games::MakerPage>::default(),
            Page::MapMaker => Box::<crate::games::MapPage>::default(),
            Page::SaMotion => Box::<crate::gtasa::MotionPage>::default(),
            Page::ForzaMods => Box::<crate::forza_mods::ForzaMods>::default(),
            Page::Project => Box::<ProjectPage>::default(),
            Page::Bake => Box::<BakePage>::default(),
            Page::Batch => Box::<BatchPage>::default(),
            Page::Backups => Box::<BackupPage>::default(),
            Page::Neon => Box::<NeonPage>::default(),
            Page::LampGlass => Box::<crate::glass_page::GlassPage>::default(),
            Page::PersonConverter => Box::<crate::person_page::PersonPage>::default(),
            Page::PlateDesigner => Box::<crate::plate_design::PlateDesign>::default(),
            Page::GraphicsFiles => Box::<crate::graphics_page::GraphicsPage>::default(),
            Page::LicensePlate => Box::<crate::plate_page::PlatePage>::default(),
            Page::DisplayLights => Box::<crate::display_page::DisplayPage>::default(),
            Page::InteriorPaint => Box::<crate::interior_page::InteriorPage>::default(),
            Page::RimPaint => Box::new(crate::interior_page::InteriorPage::rims()),
            Page::Livery => Box::<LiveryPage>::default(),
            Page::WheelMaker => Box::<WheelPage>::default(),
            Page::Fxb => Box::<FxbPage>::default(),
            Page::GtaSetup => Box::<crate::gta6::SetupPage>::default(),
            Page::GtaStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::GtaViewer, &Any::Vice)),
            Page::SaCharacters => Box::<crate::gtasa::CharactersPage>::default(),
            Page::SaMods => Box::<crate::gtasa::ModsPage>::default(),
            Page::GtaAuto => Box::<crate::gta6::AutoPage>::default(),
            Page::GtaParts => Box::<crate::gta6::PartsPage>::default(),
            Page::GtaArchives => Box::<crate::gta6::ArchivePage>::default(),
            Page::GtaVehicles => Box::<crate::gta6::VehiclePage>::default(),
            Page::GtaMaker => Box::<crate::gta6::MakerPage>::default(),
            Page::GtaCharacters => Box::<crate::gta6::CharacterPage>::default(),
            Page::GtaFiles => Box::<crate::gta6::FilesPage>::default(),
            Page::GtaScripts => Box::<crate::gta6::ScriptsPage>::default(),
            Page::GtaSwap => Box::<crate::gta6::SwapPage>::default(),
            Page::GtaMods => Box::<crate::gta6::ModsPage>::default(),
            Page::SaStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::SaViewer, &crate::studio::sa::SanAndreas)),
            Page::SaConvert => Box::<crate::gtasa::ConvertPage>::default(),
            Page::SaArchives => Box::<crate::gtasa::ArchivePage>::default(),
            Page::SaTextures => Box::<crate::gtasa::TexturesPage>::default(),
            Page::SaHandling => Box::<crate::gtasa::HandlingPage>::default(),
            Page::SaMta => Box::<crate::gtasa::MtaPage>::default(),
            Page::VStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::VViewer, &crate::studio::v::FiveM).or(&Any::Gta(Maker::Five))),
            Page::VFiles => Box::<crate::gtav::FilesPage>::default(),
            Page::VTextures => Box::<crate::gtav::YtdPage>::default(),
            Page::VMeta => Box::<crate::gtav::MetaPage>::default(),
            Page::VFiveM => Box::<crate::gtav::FiveMPage>::default(),
            Page::VAuto => Box::new(crate::auto_car::AutoCar::new(crate::auto_car::Target::Five)),
            Page::IvAuto => Box::new(crate::auto_car::AutoCar::new(crate::auto_car::Target::Four)),
            Page::IvStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::IvViewer, &crate::studio::iv::Four).or(&Any::Gta(Maker::Four))),
            Page::IvArchives => Box::<crate::gtaiv::ArchivePage>::default(),
            Page::IvTextures => Box::<crate::gtaiv::WtdPage>::default(),
            Page::IvData => Box::<crate::gtaiv::DataPage>::default(),
            Page::AcStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::AcViewer, &crate::studio::ac::Corsa).or(&Any::Game(Game::AssettoCorsa))),
            Page::ModdingTools => Box::<crate::games::ToolsPage>::default(),
            Page::CarConverter => Box::<crate::games::Hub>::default(),
            Page::AcMods => Box::new(crate::games::GamePage::new(Game::AssettoCorsa)),
            Page::AcRally => Box::new(crate::games::GamePage::new(Game::AcRally)),
            Page::AcEvo => Box::new(crate::games::GamePage::new(Game::AcEvo)),
            Page::EvoStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::AcViewer, &Any::Game(Game::AcEvo))),
            Page::BeamMods => Box::new(crate::games::GamePage::new(Game::BeamNg)),
            Page::BeamStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::BeamViewer, &Any::Game(Game::BeamNg))),
            Page::TruckMods => Box::new(crate::games::GamePage::new(Game::Truck)),
            Page::TruckStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::TruckViewer, &Any::Game(Game::Truck))),
            Page::MinecraftMods => Box::new(crate::games::GamePage::new(Game::Minecraft)),
            Page::MinecraftStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::MinecraftViewer, &Any::Game(Game::Minecraft))),
            Page::GmodMods => Box::new(crate::games::GamePage::new(Game::GarrysMod)),
            Page::GmodStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::GmodViewer, &Any::Game(Game::GarrysMod))),
            Page::ArmaMods => Box::new(crate::games::GamePage::new(Game::Arma)),
            Page::ArmaStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::ArmaViewer, &Any::Game(Game::Arma))),
            Page::DayzMods => Box::new(crate::games::GamePage::new(Game::DayZ)),
            Page::DayzStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::DayzViewer, &Any::Game(Game::DayZ))),
            Page::CyberMods => Box::new(crate::games::GamePage::new(Game::Cyberpunk)),
            Page::CyberStudio => Box::new(crate::studio::page::StudioPage::new(page, Page::CyberViewer, &Any::Game(Game::Cyberpunk))),
            Page::ModValidator => Box::<ValidatorPage>::default(),
            _ => return None,
        }),
    })
}

/// Whether the Mac's window buttons are on top of the app.
fn window_buttons(ui: &Ui) -> bool {
    cfg!(target_os = "macos") && !ui.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

/// Space for the buttons on the right of the title bar under Windows
const FRAME_BUTTONS: f32 = 138.0;

/// Windows shows no title bar of its own: minimize, maximize and close, and edges that change the size.
fn own_frame(ui: &mut Ui, bar: Rect) {
    use egui::{CursorIcon, ResizeDirection as To, ViewportCommand as Do};
    let p = palette(ui);
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    let buttons = [(icon::MINUS, "Minimize", Do::Minimized(true)), (if maximized { icon::COPY } else { icon::SQUARE }, if maximized { "Restore" } else { "Maximize" }, Do::Maximized(!maximized)), (icon::X, "Close", Do::Close)];
    let width = FRAME_BUTTONS / 3.0;
    for (i, (symbol, name, act)) in buttons.into_iter().enumerate() {
        let rect = Rect::from_min_size(pos2(bar.right() - FRAME_BUTTONS + i as f32 * width, bar.top()), vec2(width, 32.0));
        let response = ui.interact(rect, Id::unique(("frame", i)), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        let (fill, text) = match (response.hovered(), i) {
            (true, 2) => (Color32::from_rgb(0xC4, 0x2B, 0x1C), Color32::WHITE),
            (true, _) => (p.subtle, p.text),
            _ => (Color32::TRANSPARENT, p.text),
        };
        ui.painter().rect_filled(rect, 0.0, fill);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, symbol, FontId::proportional(13.0), text);
        if response.clicked() {
            ui.ctx().send_viewport_cmd(act);
        }
    }
    let all = ui.ctx().content_rect();
    let Some(at) = ui.input(|i| i.pointer.latest_pos()).filter(|at| !maximized && all.contains(*at)) else { return };
    const EDGE: f32 = 5.0;
    let (left, right) = (at.x < all.left() + EDGE, at.x > all.right() - EDGE);
    let (top, bottom) = (at.y < all.top() + EDGE, at.y > all.bottom() - EDGE);
    let (to, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (To::NorthWest, CursorIcon::ResizeNwSe),
        (_, true, _, true) => (To::SouthEast, CursorIcon::ResizeNwSe),
        (_, true, true, _) => (To::NorthEast, CursorIcon::ResizeNeSw),
        (true, _, _, true) => (To::SouthWest, CursorIcon::ResizeNeSw),
        (true, ..) => (To::West, CursorIcon::ResizeHorizontal),
        (_, true, ..) => (To::East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (To::North, CursorIcon::ResizeVertical),
        (_, _, _, true) => (To::South, CursorIcon::ResizeVertical),
        _ => return,
    };
    ui.ctx().set_cursor_icon(cursor);
    if ui.input(|i| i.pointer.primary_pressed()) {
        ui.ctx().send_viewport_cmd(Do::BeginResize(to));
    }
}

/// Lets an area move the window, as the title bar would.
fn drag_window(ui: &Ui, area: Rect, id: &str) {
    if !cfg!(any(target_os = "macos", windows)) {
        return;
    }
    let drag = ui.interact(area, Id::unique(id), Sense::click_and_drag());
    if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
}

#[derive(Clone)]
enum Target {
    Page(Page),
    Recent(PathBuf, Page),
    OpenFile,
    Shortcuts,
    Changelog,
}

#[derive(Clone)]
struct Found {
    title: String,
    detail: String,
    icon: &'static str,
    target: Target,
}

fn search_row(ui: &mut Ui, item: &Found) -> egui::Response {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS, p.subtle);
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, item.icon, FontId::proportional(16.0), p.text);
    let x = rect.left() + 38.0;
    painter.text(pos2(x, rect.top() + 14.0), Align2::LEFT_CENTER, &item.title, FontId::proportional(14.0), p.text);
    painter.text(pos2(x, rect.top() + 31.0), Align2::LEFT_CENTER, &item.detail, FontId::proportional(11.0), p.secondary);
    response
}

/// Menu entry. `group` tells whether a group is open; None for pages.
fn nav_item(ui: &mut Ui, symbol: &str, title: &str, level: usize, compact: bool, selected: bool, group: Option<bool>) -> egui::Response {
    let p = palette(ui);
    let (space, response) = ui.allocate_exact_size(vec2(ui.available_width(), NAV_ROW), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, title));
    let rect = space.shrink2(vec2(8.0, 1.0));
    if selected {
        ui.painter().rect_filled(rect, theme::RADIUS, p.accent);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS, p.subtle);
    }
    let text = if selected { p.on_accent } else { p.text };
    let indent = if compact { 0.0 } else { level as f32 * 18.0 };
    let at = pos2(rect.left() + 16.0 + indent, rect.center().y);
    ui.painter().text(at, Align2::CENTER_CENTER, symbol, FontId::proportional(16.0), if selected { text } else { p.accent });
    if compact {
        return response.on_hover_text(title);
    }
    let x = rect.left() + 32.0 + indent;
    ui.painter().text(pos2(x, rect.center().y), Align2::LEFT_CENTER, title, FontId::proportional(13.0), text);
    if let Some(open) = group {
        let caret = if open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
        ui.painter().text(rect.right_center() - vec2(12.0, 0.0), Align2::CENTER_CENTER, caret, FontId::proportional(11.0), p.secondary);
    }
    response
}

/// Small heading in the menu; a click folds what follows.
fn nav_section(ui: &mut Ui, title: &str, open: bool) -> egui::Response {
    let p = palette(ui);
    let (space, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, title));
    let color = if response.hovered() { p.text } else { p.secondary };
    let y = space.bottom() - 10.0;
    ui.painter().text(pos2(space.left() + 16.0, y), Align2::LEFT_CENTER, title, FontId::new(11.0, theme::semibold()), color);
    let caret = if open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
    ui.painter().text(pos2(space.right() - 20.0, y), Align2::CENTER_CENTER, caret, FontId::proportional(10.0), color);
    response
}

/// Height of a line in the sidebar.
const NAV_ROW: f32 = 30.0;

/// Plain dialog with a title and one button. Returns true when it was closed.
fn window(ui: &mut Ui, title: &str, width: f32, content: impl FnOnce(&mut Ui)) -> bool {
    ui.set_width(width);
    ui.label(strong(title, 20.0));
    ui.add_space(4.0);
    content(ui);
    ui.add_space(12.0);
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        theme::sized_button(ui, "", "Close", Kind::Accent, vec2(120.0, 32.0)).clicked()
    })
    .inner
}

/// Colored side of the start windows.
fn brand_side(ui: &mut Ui, shared: &Shared, rect: Rect, logo: f32, text: &str) {
    let p = palette(ui);
    theme::hero(ui, rect, egui::CornerRadius { nw: 16, sw: 16, ne: 0, se: 0 });
    let c = rect.center();
    let picture = Rect::from_center_size(c - vec2(0.0, 70.0), vec2(logo, logo));
    shared.logo.paint(ui, picture);
    let painter = ui.painter();
    let y = picture.bottom() + 40.0;
    let width = theme::brand(ui, pos2(0.0, 0.0), 28.0, Color32::WHITE, p.hero_highlight, false);
    theme::brand(ui, pos2(c.x - width / 2.0, y), 28.0, Color32::WHITE, p.hero_highlight, true);
    let grey = Color32::from_white_alpha(0xDD);
    painter.text(pos2(c.x, y + 36.0), Align2::CENTER_CENTER, text, FontId::proportional(13.0), grey);
}

fn split_dialog(ui: &mut Ui, shared: &mut Shared, side: f32, size: egui::Vec2, text: &str, content: impl FnOnce(&mut Ui, &mut Shared)) {
    let screen = ui.ctx().content_rect().size();
    let size = size.min(screen - vec2(40.0, 40.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let left = Rect::from_min_size(rect.min, vec2(side, size.y));
    brand_side(ui, shared, left, side / 2.1, text);
    let right = Rect::from_min_max(left.right_top(), rect.max).shrink2(vec2(36.0, 24.0));
    ui.scope_builder(UiBuilder::new().max_rect(right), |ui| content(ui, shared));
}

fn about(ui: &mut Ui, shared: &mut Shared) -> bool {
    let mut close = false;
    split_dialog(ui, shared, 260.0, vec2(820.0, 680.0), "Free, open source project", |ui, shared| {
        let height = ui.available_height() - 52.0;
        ScrollArea::vertical().max_height(height).auto_shrink(false).show(ui, |ui| {
            pages::copyright_text(ui, shared);
            theme::line(ui);
            ui.label(strong("Welcome", 28.0));
            for text in data::ABOUT {
                ui.add(egui::Label::new(text).wrap());
            }
            caption(ui, "Justyn, developer", 12.0);
            theme::line(ui);
            ui.label(strong("Contact", 14.0));
            ScrollArea::horizontal().show(ui, |ui| pages::contact_row(ui, shared, false));
            ui.collapsing("Legal information", pages::legal);
        });
        ui.add_space(12.0);
        let size = vec2(ui.available_width(), 32.0);
        close = theme::sized_button(ui, "", "Continue", Kind::Accent, size).clicked() || ui.input(|i| i.key_pressed(Key::Enter));
    });
    close
}

/// What changed in this version, from the change logs
fn news() -> &'static str {
    let all = data::CHANGELOG;
    let start = all.find("\n- ").map_or(0, |at| at + 1);
    let end = all[start..].find("\n## ").map_or(all.len(), |at| start + at);
    all[start..end].trim()
}

fn welcome(ui: &mut Ui, shared: &mut Shared, hide: &mut bool) -> bool {
    let (mut close, mut all) = (false, false);
    split_dialog(ui, shared, 260.0, vec2(860.0, 600.0), "Make mods for your games", |ui, shared| {
        let p = palette(ui);
        ui.horizontal(|ui| {
            let galley = ui.painter().layout_no_wrap(format!("v{}", env!("CARGO_PKG_VERSION")), FontId::new(13.0, theme::semibold()), Color32::WHITE);
            let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(20.0, 10.0), Sense::hover());
            ui.painter().rect_filled(rect, 6.0, p.control);
            ui.painter().galley(rect.min + vec2(10.0, 5.0), galley, Color32::WHITE);
            ui.label(strong("What's New", 28.0));
        });
        ui.add_space(14.0);
        // The checkbox and the button keep their place, however long the list is.
        let height = (ui.available_height() - 92.0).max(60.0);
        ScrollArea::vertical().max_height(height).auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - 14.0);
            crate::markdown::show(ui, news());
        });
        ui.add_space(8.0);
        theme::line(ui);
        ui.horizontal(|ui| {
            ui.checkbox(hide, "Don't show this again");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| all = ui.link("All change logs").clicked());
        });
        ui.add_space(4.0);
        let size = vec2(ui.available_width(), 32.0);
        close = theme::sized_button(ui, "", "OK", Kind::Accent, size).clicked() || ui.input(|i| i.key_pressed(Key::Enter));
        if close && *hide {
            shared.settings.welcome_hidden_for = env!("CARGO_PKG_VERSION").into();
            shared.save();
        }
    });
    if all {
        shared.dialog = Some(Dialog::Changelog);
    }
    close || all
}

fn shortcuts(ui: &mut Ui, filter: &mut String) {
    let p = palette(ui);
    let hint = "Search keys or actions, for example open or hide";
    ui.add(egui::TextEdit::singleline(filter).hint_text(hint).desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)));
    let query = filter.to_lowercase();
    ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut area = "";
        for (group, shortcut, action) in SHORTCUTS {
            let shortcut = keys(shortcut);
            let text = format!("{group} {shortcut} {action}").to_lowercase();
            if !query.split_whitespace().all(|w| text.contains(w)) {
                continue;
            }
            if area != group {
                ui.add_space(8.0);
                ui.label(strong(group, 14.0));
                area = group;
            }
            ui.horizontal(|ui| {
                let galley = ui.painter().layout_no_wrap(shortcut, FontId::monospace(12.0), p.text);
                let (rect, _) = ui.allocate_exact_size(vec2(190.0, 26.0), Sense::hover());
                let key = Rect::from_min_size(rect.min + vec2(0.0, 2.0), galley.size() + vec2(16.0, 7.0));
                ui.painter().rect(key, 4.0, p.subtle, Stroke::new(1.0, p.card_stroke), egui::StrokeKind::Inside);
                ui.painter().galley(key.min + vec2(8.0, 3.5), galley, p.text);
                ui.label(action);
            });
        }
    });
}

fn licenses(ui: &mut Ui) {
    ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(egui::RichText::new(data::LICENSES).size(12.0)).wrap().selectable(true));
    });
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
        let seconds = self.shared.settings.autosave;
        if self.recovery.due(ui.input(|i| i.time), seconds) {
            self.keep_work();
        }
        // Someone who only thinks for a while should not lose the last change either.
        if seconds > 0 && !self.tools.is_empty() {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(seconds.into()));
        }
    }
    fn on_exit(&mut self) {
        // Closing the window with unsaved changes is not the end of them.
        if self.shared.settings.autosave > 0 {
            self.keep_work();
        }
        self.recovery.finish();
    }
}

impl App {
    /// Copies what is not saved yet.
    fn keep_work(&mut self) {
        let work: Vec<_> = self.tools.iter().flat_map(|(page, tool)| tool.unsaved().into_iter().map(|u| (*page, u))).collect();
        if let Err(e) = self.recovery.keep(&work) {
            self.shared.status = format!("Unsaved work could not be copied: {e}");
        }
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        theme::apply(&ctx, &self.shared.settings.theme, &self.shared.settings.accent);
        self.viewer.receive(&ctx, &mut self.shared);
        self.more_viewers.values_mut().for_each(|v| v.receive(&ctx, &mut self.shared));
        if let Some(text) = crate::journal::problem() {
            self.shared.status = text;
        }
        if self.shared.updater.poll(&self.shared.settings.skipped_version) {
            self.update_waiting = true;
        }
        // Not on top of another window
        if self.update_waiting && self.shared.dialog.is_none() {
            self.update_waiting = false;
            self.shared.dialog = Some(Dialog::Update);
        }
        self.drop_files(&ctx);
        self.requests(&ctx);
        if self.shared.dialog.is_none() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
                self.focus_search = true;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
                self.shared.dialog = Some(Dialog::Shortcuts { filter: String::new() });
            }
        }

        let p = palette(ui);
        let plain = |color| egui::Frame::new().fill(color);
        theme::backdrop(ui, ui.max_rect(), 1.0 - self.shared.settings.transparency.clamp(0.0, 0.9));
        let compact = self.compact(ctx.content_rect().width());
        // As in Mac apps the sidebar reaches up to the top; a narrow one has no room for the window buttons.
        let tall = cfg!(target_os = "macos") && !compact && self.shared.settings.navigation != "Top";
        if !tall {
            self.title_panel(ui, p.window);
        }
        if self.shared.settings.navigation == "Top" {
            let bar = egui::Panel::top("navigation-top").resizable(false).frame(plain(p.window).inner_margin(4));
            bar.show(ui, |ui| self.top_navigation(ui));
        } else {
            let side = egui::Panel::left(if compact { "navigation-compact" } else { "navigation" });
            side.exact_size(if compact { MENU_COMPACT } else { MENU })
                .resizable(false)
                .show_separator_line(false)
                .frame(plain(p.window))
                .show(ui, |ui| self.navigation(ui, compact));
        }
        if tall {
            self.title_panel(ui, Color32::TRANSPARENT);
        }
        let bottom = egui::Panel::bottom("status").exact_size(STATUS_BAR).resizable(false);
        bottom.frame(plain(Color32::TRANSPARENT)).show(ui, |ui| self.status_bar(ui));

        // Made here when the page is shown for the first time
        self.viewer_of(self.page);
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let shared = &mut self.shared;
            match self.page {
                Page::Home => pages::home(ui, shared),
                Page::Viewer => self.viewer.show(ui, shared),
                page if data::OTHER_VIEWERS.contains(&page) => self.more_viewers.get_mut(&page).expect("just made").show(ui, shared),
                Page::Tutorials => pages::docs(ui, shared, &mut self.docs),
                Page::Update => pages::update(ui, shared),
                Page::Support => pages::support(ui, shared),
                Page::Setup => pages::setup(ui, shared),
                Page::Settings => pages::settings(ui, shared),
                page => match tool(&mut self.tools, page) {
                    Some(tool) => tool.show(ui, shared),
                    None => pages::not_ready(ui, page),
                },
            }
        });
        self.dialogs(&ctx);
        // Page changes take effect in the next frame.
        if self.shared.next.is_some() || self.shared.open.is_some() || !self.shared.queue.is_empty() {
            ctx.request_repaint();
        }
    }
}
