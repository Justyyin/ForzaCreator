//! Swatchbin Editor: look at textures, replace them, make new ones and save them in other formats.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, Job, Source, ToolPage, Watch},
    theme::{self, COMPACT, Kind, button, palette, strong},
};
use eframe::egui::{self, Color32, Key, Modifiers, Rect, ScrollArea, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    codec::Guid,
    scene::{Location, Scene, file_name},
    texture::{Image, Texture},
    texture_write::{self, FORMATS},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

struct Shown {
    texture: Texture,
    image: Image,
    handle: egui::TextureHandle,
}

/// A picture that becomes a swatchbin.
struct Import {
    path: PathBuf,
    texture: Picture,
    format: u32,
    srgb: bool,
    mips: bool,
    /// Replaces the shown texture instead of making a new one
    replace: bool,
    /// Runs while the picture is compressed, with the place it is written to
    job: Option<(Source, Job<Result<(), String>>)>,
}

enum Picture {
    Plain(Image),
    /// A DDS file keeps its format.
    Ready(Texture),
}

type Thumbnails = Job<Vec<((usize, usize), Option<Image>)>>;

pub struct SwatchPage {
    import: Option<Import>,
    grid: bool,
    thumbnails: HashMap<(usize, usize), Option<egui::TextureHandle>>,
    loading: Option<Thumbnails>,
    sources: Vec<Scene>,
    /// Source and texture index.
    selected: (usize, usize),
    shown: Option<Result<Shown, String>>,
    /// Side of a cube, picture of a list or slice of a volume
    picture: u32,
    zoom: f32,
    fit: bool,
    filter: String,
    /// The last picture that was put into a texture, and what is watched for changes
    live: Option<Live>,
    /// The open file, which another program may write
    watch: Option<(PathBuf, Watch)>,
}

/// A picture that is put into its texture again whenever it is saved
struct Live {
    picture: PathBuf,
    watch: Watch,
    target: Source,
    guid: Guid,
    format: u32,
    mips: bool,
    inside: Option<u32>,
    job: Option<Job<Result<(), String>>>,
}

impl Default for SwatchPage {
    fn default() -> Self {
        Self { import: None, grid: false, thumbnails: HashMap::new(), loading: None, sources: Vec::new(), selected: (0, 0), shown: None, picture: 0, zoom: 1.0, fit: true, filter: String::new(), live: None, watch: None }
    }
}

impl ToolPage for SwatchPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.page(ui, shared);
    }
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.add(shared, path);
    }
}

/// Extensions of the pictures that become textures
pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "tga", "bmp", "webp", "dds"];

/// Format and sRGB that fit the name of a picture
fn format_by_name(path: &Path) -> (u32, bool) {
    let name = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    if ["nrml", "normal", "_nrm", "_nor"].iter().any(|n| name.contains(n)) { (83, false) } else { (98, true) }
}

/// Makes a texture from a picture file. Without a format the name decides. Also returns a short text about it.
pub fn picture_to_swatchbin(path: &Path, format: Option<u32>, mips: bool, guid: Guid) -> Result<(Vec<u8>, String), String> {
    let texture = match read_picture(path)? {
        Picture::Ready(texture) => texture,
        Picture::Plain(image) => {
            let (wanted, srgb) = format.map_or_else(|| format_by_name(path), |f| (f, format_by_name(path).1));
            let format = FORMATS.iter().find(|f| f.0 == wanted).map_or(98, |f| if srgb { f.1 } else { f.0 });
            texture_write::encode(&image, format, mips).map_err(|e| e.to_string())?
        }
    };
    let text = format!("{} x {}, {}", texture.width, texture.height, texture.format_name());
    Ok((texture_write::swatchbin(&texture, guid).map_err(|e| e.to_string())?, text))
}

/// Reads PNG, JPG, TGA, BMP, WebP or DDS.
fn read_picture(path: &Path) -> Result<Picture, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if data.starts_with(b"DDS ") {
        return Texture::parse(&data).map(Picture::Ready).map_err(|e| e.to_string());
    }
    // TGA files have no signature, so the name decides.
    let format = image::ImageFormat::from_path(path).map_err(|e| e.to_string())?;
    let picture = image::load_from_memory_with_format(&data, format).map_err(|e| format!("{}: {e}", path.display()))?;
    let picture = picture.into_rgba8();
    Ok(Picture::Plain(Image { width: picture.width(), height: picture.height(), rgba: picture.into_raw() }))
}

fn is_xbox(texture: &Texture) -> bool {
    texture.details.as_ref().is_some_and(|d| d.blob_version == (2, 0))
}

/// The picture has to go into the old texture: those of the Xbox One, and textures with several pictures.
fn stays(texture: &Texture) -> bool {
    is_xbox(texture) || texture.pictures() > 1
}

/// Names a side, picture or slice of a texture.
fn picture_name(texture: &Texture, picture: u32) -> String {
    const SIDES: [&str; 6] = ["right (+X)", "left (-X)", "top (+Y)", "bottom (-Y)", "front (+Z)", "back (-Z)"];
    if texture.cube {
        let side = SIDES[picture as usize % 6];
        return if texture.layers > 6 { format!("Cube {}, {side}", picture / 6 + 1) } else { format!("Side {side}") };
    }
    format!("{} {} of {}", if texture.depth > 1 { "Slice" } else { "Picture" }, picture + 1, texture.pictures())
}

/// Fits a picture into an existing texture.
fn into_old(old: &[u8], place: u32, picture: Picture) -> Result<Vec<u8>, String> {
    let image = match picture {
        Picture::Plain(image) => image,
        Picture::Ready(texture) => texture.decode().map_err(|e| e.to_string())?,
    };
    let size = Texture::parse(old).map(|t| (t.width, t.height)).map_err(|e| e.to_string())?;
    let picture = image::RgbaImage::from_raw(image.width, image.height, image.rgba).ok_or("The picture is damaged")?;
    let picture = if picture.dimensions() == size {
        picture
    } else {
        image::imageops::resize(&picture, size.0, size.1, image::imageops::FilterType::Lanczos3)
    };
    texture_write::replace_picture(old, place, &Image { width: size.0, height: size.1, rgba: picture.into_raw() }).map_err(|e| e.to_string())
}

/// Writes a picture as a texture into its place.
fn put(place: &Source, texture: Picture, guid: Guid, format: u32, mips: bool, inside: Option<u32>) -> Result<(), String> {
    if let Some(picture) = inside {
        return place.write(&into_old(&place.read()?, picture, texture)?);
    }
    let texture = match texture {
        Picture::Ready(texture) => texture,
        Picture::Plain(image) => texture_write::encode(&image, format, mips).map_err(|e| e.to_string())?,
    };
    place.write(&texture_write::swatchbin(&texture, guid).map_err(|e| e.to_string())?)
}

impl SwatchPage {
    /// Follows changes of other programs: the picture behind the texture, and the open file itself.
    fn follow(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if !shared.settings.live || self.import.is_some() {
            return;
        }
        if let Some(live) = &mut self.live {
            if let Some(done) = live.job.as_ref().and_then(Job::poll) {
                live.job = None;
                match done.and_then(|r| r) {
                    Ok(()) => {
                        shared.status = format!("{} was put into {} again", kit::file_name(&live.picture), live.target.label());
                        self.reread();
                    }
                    Err(e) => shared.status = e,
                }
            } else if live.job.is_none() && live.watch.changed(ctx) {
                let (picture, place) = (live.picture.clone(), live.target.clone());
                let (guid, format, mips, inside) = (live.guid, live.format, live.mips, live.inside);
                live.job = Some(Job::start(ctx, move || put(&place, read_picture(&picture)?, guid, format, mips, inside)));
            }
        }
        let open = self.sources.get(self.selected.0).and_then(|s| s.texture_location(s.textures.get(self.selected.1)?));
        let Some(Location::File(path) | Location::Zip(path, _)) = open else { return };
        if self.watch.as_ref().is_none_or(|w| w.0 != path) {
            self.watch = Some((path.clone(), Watch::new(&path)));
        }
        if self.watch.as_mut().is_some_and(|w| w.1.changed(ctx)) {
            self.reread();
        }
    }

    /// Reads the shown texture again from where it lies.
    fn reread(&mut self) {
        let Some(Location::File(path) | Location::Zip(path, _)) =
            self.sources.get(self.selected.0).and_then(|s| s.texture_location(s.textures.get(self.selected.1)?))
        else {
            return;
        };
        if let Ok(scene) = Scene::open_textures(&path)
            && scene.textures.len() == self.sources[self.selected.0].textures.len()
        {
            self.sources[self.selected.0] = scene;
        }
        self.thumbnails.remove(&self.selected);
        self.shown = None;
    }

    fn start_import(&mut self, shared: &mut Shared, replace: bool) {
        let filter = rfd::FileDialog::new().add_filter("Pictures", PICTURES);
        let Some(path) = filter.pick_file() else { return };
        match read_picture(&path) {
            Ok(texture) => {
                let old = self.shown.as_ref().and_then(|s| s.as_ref().ok()).filter(|_| replace).map(|s| s.texture.format);
                let known = old.and_then(|o| FORMATS.iter().find(|f| f.0 == o || f.1 == o).map(|f| (f.0, o != f.0)));
                let (format, srgb) = known.unwrap_or_else(|| format_by_name(&path));
                self.import = Some(Import { path, texture, format, srgb, mips: true, replace, job: None });
            }
            Err(e) => shared.error(e),
        }
    }

    fn import_dialog(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(import) = &mut self.import else { return };
        if let Some((target, job)) = &import.job {
            let Some(done) = job.poll() else {
                kit::dialog(ctx, "Writing texture", "", false, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Compressing the picture...");
                    });
                });
                return;
            };
            let (target, replace) = (target.clone(), import.replace);
            self.import = None;
            match done.and_then(|r| r) {
                Ok(()) => {
                    let path = match &target {
                        Source::File(path) | Source::Zip(path, _) => path.clone(),
                        Source::New(_) => return,
                    };
                    shared.saved(&path);
                    if replace {
                        // Read again from where it was written.
                        self.thumbnails.remove(&self.selected);
                        self.shown = None;
                        if let Source::Zip(path, _) = &target
                            && let Ok(scene) = Scene::open_textures(path)
                        {
                            self.sources[self.selected.0] = scene;
                        }
                    } else {
                        self.add(shared, path);
                    }
                }
                Err(e) => shared.error(e),
            }
            return;
        }
        let title = if import.replace { "Replace Texture" } else { "Create Swatchbin" };
        let shown = self.shown.as_ref().and_then(|s| s.as_ref().ok()).map(|s| &s.texture);
        let inside = shown.filter(|t| import.replace && stays(t)).map(|_| self.picture);
        let answer = kit::dialog(ctx, title, if import.replace { "Replace" } else { "Create" }, true, |ui| {
            ui.label(kit::file_name(&import.path));
            match &import.texture {
                _ if inside.is_some() => {
                    if let Some(t) = shown.filter(|t| t.pictures() > 1) {
                        ui.label(format!("{} is replaced, all others stay as they are.", picture_name(t, self.picture)));
                    }
                    ui.label("The picture gets the size, format and memory layout of the old one.");
                }
                Picture::Ready(t) => {
                    ui.label(format!("{} x {}, {}, {} mip levels", t.width, t.height, t.format_name(), t.mips));
                }
                Picture::Plain(image) => {
                    ui.label(format!("{} x {}", image.width, image.height));
                    if !image.width.is_power_of_two() || !image.height.is_power_of_two() {
                        ui.label("The game expects sides such as 512, 1024 or 2048. Other sizes may not work.");
                    }
                    for (plain, srgb, name, use_for) in FORMATS {
                        if ui.radio(import.format == plain, format!("{name}: {use_for}")).clicked() {
                            import.format = plain;
                            import.srgb &= srgb != plain;
                        }
                    }
                    let can = FORMATS.iter().any(|f| f.0 == import.format && f.1 != f.0);
                    ui.add_enabled(can, egui::Checkbox::new(&mut import.srgb, "Color picture (sRGB). Off for masks and data"));
                    ui.checkbox(&mut import.mips, "Smaller copies for the distance (mip levels)");
                }
            }
            if import.replace {
                ui.label("The texture keeps its identifier, so the game finds it. The old file is backed up first.");
            }
        });
        match answer {
            None => return,
            Some(false) => {
                self.import = None;
                return;
            }
            Some(true) => {}
        }
        let old = self.shown.as_ref().and_then(|s| s.as_ref().ok());
        let (target, guid) = if import.replace {
            let guid = old.and_then(|s| s.texture.details.as_ref()).and_then(|d| Guid::parse(&d.guid));
            let path = self.sources.get(self.selected.0).and_then(|s| Some((s, s.textures.get(self.selected.1)?)));
            let location = path.and_then(|(scene, path)| scene.texture_location(path));
            match (guid, location) {
                (Some(guid), Some(Location::File(path))) => (Source::File(path), guid),
                (Some(guid), Some(Location::Zip(path, entry))) => (Source::Zip(path, entry), guid),
                _ => {
                    self.import = None;
                    shared.error("Only a .swatchbin can be replaced. Use Create Swatchbin for other files.");
                    return;
                }
            }
        } else {
            let stem = import.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let Some(path) = kit::pick_save(&format!("{stem}.swatchbin"), "Swatchbin", "swatchbin") else { return };
            (Source::File(path), Guid::random())
        };
        let format = FORMATS.iter().find(|f| f.0 == import.format).map_or(98, |f| if import.srgb { f.1 } else { f.0 });
        let mips = import.mips;
        let texture = std::mem::replace(&mut import.texture, Picture::Plain(Image { width: 0, height: 0, rgba: Vec::new() }));
        let place = target.clone();
        self.live = Some(Live {
            watch: Watch::new(&import.path),
            picture: import.path.clone(),
            target: target.clone(),
            guid,
            format,
            mips,
            inside,
            job: None,
        });
        let job = Job::start(ctx, move || put(&place, texture, guid, format, mips, inside));
        import.job = Some((target, job));
    }

    /// Small pictures of all textures, made in the background.
    fn all_textures(&mut self, ui: &mut Ui, area: Rect) {
        const SMALL: u32 = 128;
        if let Some(done) = self.loading.as_ref().and_then(Job::poll) {
            for (id, image) in done.unwrap_or_default() {
                let handle = image.map(|i| {
                    let pixels = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
                    ui.ctx().load_texture(format!("small-{id:?}"), pixels, egui::TextureOptions::LINEAR)
                });
                self.thumbnails.insert(id, handle);
            }
            self.loading = None;
        }
        let all: Vec<(usize, usize)> =
            self.sources.iter().enumerate().flat_map(|(s, scene)| (0..scene.textures.len()).map(move |t| (s, t))).collect();
        if self.loading.is_none() {
            let wanted: Vec<_> = all.iter().filter(|id| !self.thumbnails.contains_key(*id)).take(12).copied().collect();
            let textures: Vec<_> =
                wanted.into_iter().map(|(s, t)| ((s, t), self.sources[s].load_texture(&self.sources[s].textures[t]).ok())).collect();
            if !textures.is_empty() {
                self.loading = Some(Job::start(ui.ctx(), move || {
                    let small = |t: Texture| {
                        let image = t.decode().ok()?;
                        let (w, h) = (image.width, image.height);
                        let picture = image::RgbaImage::from_raw(w, h, image.rgba)?;
                        let scale = (SMALL as f32 / w.max(h) as f32).min(1.0);
                        let size = [w, h].map(|v| ((v as f32 * scale) as u32).max(1));
                        let picture = image::imageops::thumbnail(&picture, size[0], size[1]);
                        Some(Image { width: size[0], height: size[1], rgba: picture.into_raw() })
                    };
                    textures.into_iter().map(|(id, t)| (id, t.and_then(small))).collect()
                }));
            }
        }
        let mut open = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.horizontal(|ui| {
                kit::search_field(ui, &mut self.filter, "Filter");
            });
            let filter = self.filter.to_lowercase();
            let cell = vec2(132.0, 156.0);
            let shown: Vec<_> = all.into_iter().filter(|(s, t)| self.sources[*s].textures[*t].to_lowercase().contains(&filter)).collect();
            let columns = ((ui.available_width() / (cell.x + 8.0)) as usize).max(1);
            ScrollArea::vertical().id_salt("swatch-grid").auto_shrink(false).show_rows(ui, cell.y, shown.len().div_ceil(columns), |ui, rows| {
                for row in rows {
                    ui.horizontal(|ui| {
                        for id in shown.iter().skip(row * columns).take(columns) {
                            let (rect, response) = ui.allocate_exact_size(cell, egui::Sense::click());
                            let p = palette(ui);
                            ui.painter().rect_filled(rect, 8.0, if response.hovered() { p.control_hover } else { p.card });
                            let picture = Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(120.0, 120.0));
                            if let Some(Some(handle)) = self.thumbnails.get(id) {
                                let size = handle.resolution_vec2();
                                let size = size * (120.0 / size.max_elem());
                                let at = Rect::from_center_size(picture.center(), size);
                                checkerboard(ui, at);
                                egui::Image::new(handle).paint_at(ui, at);
                            }
                            let path = &self.sources[id.0].textures[id.1];
                            let clip = ui.painter().with_clip_rect(rect.shrink(6.0).intersect(ui.clip_rect()));
                            let at = rect.left_bottom() + vec2(6.0, -14.0);
                            clip.text(at, egui::Align2::LEFT_CENTER, file_name(path), egui::FontId::proportional(11.0), p.text);
                            if response.on_hover_text(path).clicked() {
                                open = Some(*id);
                            }
                        }
                    });
                }
            });
        });
        if let Some(id) = open {
            self.grid = false;
            self.select(id);
        }
    }

    fn add(&mut self, shared: &mut Shared, path: PathBuf) {
        match Scene::open_textures(&path) {
            Ok(scene) => {
                self.sources.push(scene);
                self.select((self.sources.len() - 1, 0));
            }
            Err(e) => shared.error(e.to_string()),
        }
    }

    fn select(&mut self, id: (usize, usize)) {
        self.selected = id;
        self.picture = 0;
        self.shown = None;
        self.fit = true;
    }

    fn path(&self) -> Option<&String> {
        self.sources.get(self.selected.0)?.textures.get(self.selected.1)
    }

    fn load(&mut self, ctx: &egui::Context) {
        if self.shown.is_some() {
            return;
        }
        let Some(path) = self.path() else { return };
        let decoded = self.sources[self.selected.0].load_texture(path).and_then(|t| {
            self.picture = self.picture.min(t.pictures() - 1);
            t.decode_picture(self.picture).map(|i| (t, i))
        });
        let limit = ctx.input(|i| i.max_texture_side);
        self.shown = Some(match decoded {
            Ok((_, image)) if image.width.max(image.height) as usize > limit => {
                Err(format!("{} x {}: too large for this graphics card", image.width, image.height))
            }
            Ok((texture, image)) => {
                let size = [image.width as usize, image.height as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba);
                let handle = ctx.load_texture("swatch", pixels, egui::TextureOptions::LINEAR);
                Ok(Shown { texture, image, handle })
            }
            Err(e) => Err(e.to_string()),
        });
    }

    fn page(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.follow(&ui.ctx().clone(), shared);
        self.load(ui.ctx());
        self.import_dialog(&ui.ctx().clone(), shared);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.header(ui, shared);
            let area = ui.available_rect_before_wrap();
            if self.sources.is_empty() {
                theme::empty_state(
                    ui,
                    area,
                    icon::IMAGE,
                    "No texture open",
                    "Drag & drop a .swatchbin, .dds or car .zip here, or use Open",
                    "Open is at the top of the page. You can also drop a file anywhere on the window.",
                );
                return;
            }
            if self.grid {
                return self.all_textures(ui, area);
            }
            let split = area.left() + 400f32.min(area.width() * 0.4);
            let left = Rect::from_min_max(area.min, pos2(split - 8.0, area.bottom()));
            let right = Rect::from_min_max(pos2(split + 8.0, area.top()), area.max);
            for (rect, side) in [(left, true), (right, false)] {
                let p = palette(ui);
                ui.painter().rect_filled(rect, 4.0, p.layer_alt);
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    if side { self.information(ui) } else { self.picture(ui) }
                });
            }
        });
    }

    fn header(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let open = ui.ctx().input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O));
        theme::page_header(
            ui,
            "Swatchbin Editor",
            "View, replace and create textures (.swatchbin), for PC and Xbox One.",
            |ui| {
                if (button(ui, icon::FILE_ARROW_UP, "Open", Kind::Ghost).on_hover_text("Open a .swatchbin file").clicked() || open)
                    && let Some(file) =
                        rfd::FileDialog::new().add_filter("Textures", &["swatchbin", "dds", "zip"]).pick_file()
                {
                    shared.remember(&file, Page::Swatchbin);
                    self.add(shared, file);
                }
                if button(ui, icon::PLUS, "Create Swatchbin", Kind::Ghost).on_hover_text("Make a texture from a picture").clicked() {
                    self.start_import(shared, false);
                }
                theme::separator(ui);
                ui.add_enabled_ui(self.path().is_some(), |ui| {
                    if button(ui, icon::ARROWS_LEFT_RIGHT, "Replace Texture", Kind::Ghost)
                        .on_hover_text("Put another picture into the shown texture")
                        .clicked()
                    {
                        self.start_import(shared, true);
                    }
                    let kind = if self.grid { Kind::Standard } else { Kind::Ghost };
                    if button(ui, icon::SQUARES_FOUR, "All Textures", kind).on_hover_text("Small pictures of all open textures").clicked() {
                        self.grid = !self.grid;
                    }
                });
                ui.add_enabled_ui(matches!(self.shown, Some(Ok(_))), |ui| {
                    theme::menu(ui, icon::FLOPPY_DISK, "Save As", 32.0, |ui| {
                        for (extension, label) in [("swatchbin", "Save as PC Swatchbin"), ("dds", "Save as DDS"), ("png", "Save as PNG")] {
                            if theme::menu_item(ui, icon::IMAGE, label).clicked() {
                                self.save(shared, extension);
                                ui.close();
                            }
                        }
                    });
                });
                theme::separator(ui);
                if button(ui, icon::X, "Close All", Kind::Ghost).on_hover_text("Close every open texture").clicked() {
                    *self = Self::default();
                }
            },
        );
    }

    fn save(&self, shared: &mut Shared, extension: &str) {
        let (Some(path), Some(Ok(shown))) = (self.path(), &self.shown) else { return };
        let name = file_name(path);
        let name = name.rsplit_once('.').map_or(name, |(n, _)| n);
        let dialog = rfd::FileDialog::new().add_filter(extension.to_uppercase(), &[extension]);
        let Some(target) = dialog.set_file_name(format!("{name}.{extension}")).save_file() else { return };
        let guid = shown.texture.details.as_ref().and_then(|d| Guid::parse(&d.guid)).unwrap_or_else(Guid::random);
        let data = match extension {
            "png" => shown.image.to_png(),
            "swatchbin" => texture_write::swatchbin(&shown.texture, guid),
            _ => Ok(shown.texture.to_dds()),
        };
        match data.and_then(|d| Ok(std::fs::write(&target, d)?)) {
            Ok(()) => shared.saved(&target),
            Err(e) => shared.error(e.to_string()),
        }
    }

    fn information(&mut self, ui: &mut Ui) {
        let (mut select, mut picture) = (None, None);
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            ScrollArea::vertical().id_salt("swatch-details").auto_shrink(false).show(ui, |ui| {
                ui.label(strong("Texture Information", 20.0));
                ui.add_space(4.0);
                let path = self.path().cloned().unwrap_or_default();
                value(ui, "File Name", file_name(&path));

                field(ui, "Loaded Textures");
                let label = |source: usize, path: &str| format!("[{}] {}", self.sources[source].title, file_name(path));
                egui::ComboBox::from_id_salt("textures")
                    .width(ui.available_width())
                    .height(420.0)
                    .truncate()
                    .selected_text(label(self.selected.0, &path))
                    .show_ui(ui, |ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter").desired_width(f32::INFINITY));
                        let filter = self.filter.to_lowercase();
                        for (s, source) in self.sources.iter().enumerate() {
                            for (t, path) in source.textures.iter().enumerate() {
                                if path.to_lowercase().contains(&filter)
                                    && ui.selectable_label(self.selected == (s, t), label(s, path)).clicked()
                                {
                                    select = Some((s, t));
                                }
                            }
                        }
                    });
                gap(ui);
                let shown = match &self.shown {
                    Some(Ok(shown)) => shown,
                    Some(Err(e)) => {
                        let color = palette(ui).critical;
                        ui.add(egui::Label::new(egui::RichText::new(e).color(color)).wrap());
                        return;
                    }
                    None => return,
                };
                let t = &shown.texture;
                value(ui, "Platform", if is_xbox(t) { "Xbox One" } else { "PC" });
                gap(ui);
                pair(ui, ("Width", t.width.to_string()), ("Height", t.height.to_string()));
                pair(ui, ("Depth", t.depth.to_string()), ("Mip Levels", t.mips.to_string()));
                if t.pictures() > 1 {
                    gap(ui);
                    field(ui, "Shown Picture");
                    egui::ComboBox::from_id_salt("swatch-layer").width(ui.available_width()).selected_text(picture_name(t, self.picture)).show_ui(ui, |ui| {
                        for i in 0..t.pictures() {
                            if ui.selectable_label(i == self.picture, picture_name(t, i)).clicked() {
                                picture = Some(i);
                            }
                        }
                    });
                }
                gap(ui);
                value(ui, "DXGI Format", &format!("{} ({})", t.format_name(), t.format));
                if let Some(d) = &t.details {
                    pair(ui, ("Encoding", d.encoding.into()), ("Transcoding", d.transcoding.into()));
                    value(ui, "Color Profile", d.color_profile);
                    gap(ui);
                    field(ui, "Flags");
                    ui.add_enabled_ui(false, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut t.cube.clone(), "Cube Map");
                            ui.checkbox(&mut d.premultiplied.clone(), "Premultiplied Alpha");
                            ui.checkbox(&mut (t.depth > 1), "3D Texture");
                        });
                    });
                    gap(ui);
                    let version = |v: (u8, u8)| format!("{}.{}", v.0, v.1);
                    pair(ui, ("Bundle Version", version(d.bundle_version)), ("Blob Version", version(d.blob_version)));
                    value(ui, "Texture GUID", &d.guid);
                }
            });
        });
        if let Some(picture) = picture {
            (self.picture, self.shown) = (picture, None);
        }
        if let Some(id) = select {
            self.select(id);
        }
    }

    fn picture(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let bar = Rect::from_min_size(area.min, vec2(area.width(), 48.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(12.0, 8.0))), |ui| {
            ui.horizontal(|ui| {
                let mut zoom = self.zoom;
                if button(ui, "", "-", Kind::Standard).on_hover_text("Zoom out").clicked() {
                    zoom /= 1.25;
                }
                ui.spacing_mut().slider_width = 120.0;
                ui.add(egui::Slider::new(&mut zoom, 0.1..=10.0).logarithmic(true).show_value(false));
                if button(ui, "", "+", Kind::Standard).on_hover_text("Zoom in").clicked() {
                    zoom *= 1.25;
                }
                if zoom != self.zoom {
                    self.zoom = zoom.clamp(0.1, 10.0);
                    self.fit = false;
                }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let size = vec2(0.0, COMPACT);
                    if theme::sized_button(ui, "", "1:1", Kind::Standard, size).on_hover_text("Actual Size").clicked() {
                        (self.zoom, self.fit) = (1.0, false);
                    }
                    if theme::sized_button(ui, "", "Fit", Kind::Standard, size).on_hover_text("Fit to Window").clicked() {
                        self.fit = true;
                    }
                });
            });
        });
        let body = Rect::from_min_max(bar.left_bottom(), area.max);
        ui.painter().rect_filled(body, 0.0, Color32::from_gray(0x1A));
        let Some(Ok(shown)) = &self.shown else { return };
        let pixels = shown.handle.resolution_vec2() / ui.ctx().pixels_per_point();
        if self.fit {
            let room = body.size() - vec2(16.0, 16.0);
            self.zoom = (room.x / pixels.x).min(room.y / pixels.y).clamp(0.1, 10.0);
        }
        let size = pixels * self.zoom;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ScrollArea::both().id_salt("swatch-picture").auto_shrink(false).show(ui, |ui| {
                let space = vec2(size.x.max(body.width()), size.y.max(body.height()));
                let (rect, response) = ui.allocate_exact_size(space, egui::Sense::hover());
                let rect = Rect::from_center_size(rect.center(), size);
                checkerboard(ui, rect.intersect(ui.clip_rect()));
                egui::Image::new(&shown.handle).paint_at(ui, rect);
                let pinch = ui.input(|i| i.zoom_delta());
                if response.hovered() && pinch != 1.0 {
                    self.zoom = (self.zoom * pinch).clamp(0.1, 10.0);
                    self.fit = false;
                }
            });
        });
    }
}

/// Shows where a texture is transparent.
fn checkerboard(ui: &Ui, rect: Rect) {
    const CELL: f32 = 12.0;
    if !rect.is_positive() {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.add_colored_rect(rect, Color32::from_gray(60));
    for y in 0..(rect.height() / CELL).ceil() as i32 {
        for x in (y % 2..(rect.width() / CELL).ceil() as i32).step_by(2) {
            let cell = Rect::from_min_size(rect.min + vec2(x as f32, y as f32) * CELL, vec2(CELL, CELL));
            mesh.add_colored_rect(cell.intersect(rect), Color32::from_gray(80));
        }
    }
    ui.painter().add(mesh);
}

fn field(ui: &mut Ui, label: &str) {
    let color = palette(ui).secondary;
    ui.label(strong(label, 14.0).color(color));
}

fn value(ui: &mut Ui, label: &str, text: &str) {
    field(ui, label);
    ui.add_space(-6.0);
    ui.add(egui::Label::new(text).wrap().selectable(true));
}

fn pair(ui: &mut Ui, a: (&str, String), b: (&str, String)) {
    ui.columns(2, |columns| {
        value(&mut columns[0], a.0, &a.1);
        value(&mut columns[1], b.0, &b.1);
    });
}

fn gap(ui: &mut Ui) {
    ui.add_space(2.0);
    theme::line(ui);
    ui.add_space(2.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_read_and_become_textures() {
        let folder = std::env::temp_dir().join(format!("forzacreator-swatch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let picture = image::RgbImage::from_fn(16, 8, |x, y| image::Rgb([(x * 16) as u8, (y * 32) as u8, 90]));
        for extension in ["png", "tga", "bmp", "jpg"] {
            let path = folder.join(format!("a.{extension}"));
            picture.save(&path).unwrap();
            let Ok(Picture::Plain(image)) = read_picture(&path) else { panic!("{extension}") };
            assert_eq!((image.width, image.height, image.rgba.len()), (16, 8, 512), "{extension}");
            let bytes = texture_write::swatchbin(&texture_write::encode(&image, 98, true).unwrap(), Guid::random()).unwrap();
            let target = folder.join(format!("{extension}.swatchbin"));
            Source::File(target.clone()).write(&bytes).unwrap();
            let scene = Scene::open_textures(&target).unwrap();
            assert_eq!(scene.texture_location(&scene.textures[0]), Some(Location::File(target)));
            assert_eq!(scene.load_texture(&scene.textures[0]).unwrap().mips, 5);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
