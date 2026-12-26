//! Livery: vinyl groups of the games. The format and the editing follow Forza Livery Studio by Arstz.
//! This file is under the GNU Affero General Public License 3.0, see core/livery/LICENSE.

use crate::{
    app::Shared,
    kit::{self, History, ToolPage},
    livery_car::CarPreview,
    theme::{self, Kind as Look, caption, palette, strong},
};
use eframe::egui::{self, Color32, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::codec::Guid;
use forzacreator_livery::{
    Kind, Layer, Project, Transform, car, game, image as trace,
    own::{self, Built, Own},
    project,
    shapes::{Library, PAGES},
};
use glam::{DAffine2, DVec2};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

mod arrange;
mod drawing;
mod picture;
mod tools;
use arrange::{Guide, Moving, Side};
use drawing::{Curve, Groups, Net};
use tools::{NewLivery, SaveDialog, Tool};

/// Place in the tree: numbers of the children from the top
type Spot = Vec<usize>;

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Move,
    /// Corner, with the opposite one standing still
    Scale(usize),
    Turn,
}

struct Tracing {
    path: PathBuf,
    colors: usize,
    detail: u32,
}

pub struct LiveryPage {
    project: Project,
    history: History<Project>,
    file: Option<PathBuf>,
    library: Arc<Library>,
    /// Side of the car that is drawn
    side: usize,
    preview: CarPreview,
    /// Counts the changes
    revision: u64,
    searched: bool,
    selected: BTreeSet<Spot>,
    open: BTreeSet<Spot>,
    /// Middle of the view and points for one unit
    center: DVec2,
    zoom: f64,
    fit: bool,
    drag: Option<Drag>,
    drags: u32,
    page: u16,
    color: [u8; 4],
    tracing: Option<Tracing>,
    creating: Option<NewLivery>,
    saving: Option<SaveDialog>,
    tool: Tool,
    /// Points of the outline being drawn
    outline: Vec<DVec2>,
    logo_textures: HashMap<u32, Option<egui::TextureHandle>>,
    /// Copied layers with their place in the picture
    copied: Vec<Layer>,
    copied_pictures: own::Pictures,
    /// Shapes the chosen picture becomes in the game, with the settings they were made for
    built: Option<(Own, Built)>,
    building: Option<(Own, kit::Job<Result<Built, String>>)>,
    /// Pictures look as the game will show them.
    as_game: bool,
    guide: Option<Guide>,
    moving: Option<Moving>,
    /// Moved layers stop at the edges of others
    snap: bool,
    /// Width of drawn lines
    width: f64,
    /// Drawn outlines and lines get round corners
    smooth: bool,
    /// Drawn line or outline whose points are being moved, and the point under the pointer
    editing: Option<(Spot, Option<usize>)>,
    /// Help line being moved
    help_line: Option<usize>,
    show_lines: bool,
    groups: Groups,
    net: Net,
    #[cfg(test)]
    demo_picture: Option<Own>,
}

impl Default for LiveryPage {
    fn default() -> Self {
        let project = Project::default();
        Self {
            history: History::new(&project),
            project,
            file: None,
            library: Arc::new(Library::simple()),
            side: 0,
            preview: CarPreview::new(),
            revision: 0,
            searched: false,
            selected: BTreeSet::new(),
            open: BTreeSet::new(),
            center: DVec2::ZERO,
            zoom: 1.0,
            fit: true,
            drag: None,
            drags: 0,
            page: 1,
            color: [230, 230, 235, 255],
            tracing: None,
            creating: None,
            saving: None,
            tool: Tool::Select,
            outline: Vec::new(),
            logo_textures: HashMap::new(),
            copied: Vec::new(),
            copied_pictures: own::Pictures::new(),
            built: None,
            building: None,
            as_game: false,
            guide: None,
            moving: None,
            snap: true,
            width: 8.0,
            smooth: false,
            editing: None,
            help_line: None,
            show_lines: true,
            groups: Groups::default(),
            net: Net::default(),
            #[cfg(test)]
            demo_picture: None,
        }
    }
}

fn at<'a>(root: &'a Layer, spot: &[usize]) -> Option<&'a Layer> {
    spot.iter().try_fold(root, |layer, i| layer.children().get(*i))
}
fn at_mut<'a>(root: &'a mut Layer, spot: &[usize]) -> Option<&'a mut Layer> {
    spot.iter().try_fold(root, |layer, i| if let Kind::Group(children) = &mut layer.kind { children.get_mut(*i) } else { None })
}
fn siblings<'a>(root: &'a mut Layer, spot: &[usize]) -> Option<&'a mut Vec<Layer>> {
    let (_, parent) = spot.split_last()?;
    if let Kind::Group(children) = &mut at_mut(root, parent)?.kind { Some(children) } else { None }
}
/// Placement of everything above a layer
fn above(root: &Layer, spot: &[usize]) -> DAffine2 {
    let mut layer = root;
    let mut place = root.transform.matrix();
    for i in spot.iter().take(spot.len().saturating_sub(1)) {
        let Some(next) = layer.children().get(*i) else { break };
        place *= next.transform.matrix();
        layer = next;
    }
    place
}

impl LiveryPage {
    fn load(&mut self, shared: &mut Shared, path: &Path) {
        let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        let result = if kit::has_extension(path, "3so") {
            read(path).and_then(|d| project::read(&d).map_err(|e| e.0))
        } else {
            let file = if path.is_dir() { ["C_livery", "C_group", "data"].iter().map(|n| path.join(n)).find(|p| p.is_file()).unwrap_or(path.join("C_group")) } else { path.to_owned() };
            let header = std::fs::read(file.with_file_name("header")).ok();
            read(&file).and_then(|d| car::open(&d, header).map_err(|e| e.0))
        };
        match result {
            Ok(project) => {
                shared.status = match &project.livery {
                    Some(livery) => {
                        format!("{} livery for car {}: {} layers.", livery.0.game(), livery.0.car, project.root.count())
                    }
                    None => format!("{} layers.", project.root.count()),
                };
                self.start(project, Some(path));
            }
            Err(e) => shared.error(e),
        }
    }

    /// Shows another project.
    fn start(&mut self, project: Project, path: Option<&Path>) {
        // The first side with something on it
        self.side = if project.livery.is_some() { project.root.children().iter().position(|c| c.count() > 0).unwrap_or(0) } else { 0 };
        self.revision += 1;
        self.history = History::new(&project);
        self.project = project;
        self.as_game = false;
        self.own_pictures();
        self.file = path.filter(|p| kit::has_extension(p, "3so")).map(Path::to_owned);
        self.selected.clear();
        self.open.clear();
        self.outline.clear();
        self.fit = true;
        if let Some(livery) = &self.project.livery
            && self.library.game != livery.0.game()
        {
            Arc::make_mut(&mut self.library).game = livery.0.game().into();
            self.logo_textures.clear();
        }
        self.preview_paint();
    }

    fn save(&mut self, shared: &mut Shared, elsewhere: bool) {
        let old = self.file.clone().filter(|_| !elsewhere);
        let Some(path) = old.or_else(|| kit::pick_save(&format!("{}.3so", self.project.name), "Livery project", "3so")) else { return };
        match project::write(&self.project).map_err(|e| e.0).and_then(|d| kit::write_file(&path, &d)) {
            Ok(()) => {
                shared.saved(&path);
                self.history.dirty = false;
                self.file = Some(path);
            }
            Err(e) => shared.error(e),
        }
    }

    /// Groups for the sides, if this is the livery of a whole car
    fn is_car(&self) -> bool {
        self.project.livery.is_some()
    }

    /// Number of the group that holds the shown side
    fn section(&self) -> Option<usize> {
        let sides = self.project.root.children();
        self.is_car().then(|| sides.iter().position(|c| c.section == Some(self.side)))?
    }

    fn is_shown(&self, spot: &[usize]) -> bool {
        !self.is_car() || spot.first().copied() == self.section()
    }

    /// Layers of a side of the car. A vinyl group lies on the chosen side.
    fn on_side(&self, side: usize) -> Vec<Layer> {
        let root = &self.project.root;
        if self.is_car() {
            root.children().iter().filter(|c| c.section == Some(side)).cloned().collect()
        } else if side == self.side {
            root.children().to_vec()
        } else {
            Vec::new()
        }
    }

    /// Writes C_livery into a folder. The rest of the livery stays as it was opened.
    fn export_car(&self, shared: &mut Shared, livery: &car::Livery) {
        let project = match own::for_game(&self.project) {
            Ok(project) => project,
            Err(e) => return shared.error(e.0),
        };
        let data = match livery.write(&project) {
            Ok(data) => data,
            Err(e) => return shared.error(e.0),
        };
        let Some(folder) = rfd::FileDialog::new().set_title("Folder for C_livery and header").pick_folder() else { return };
        let result = kit::write_file(&folder.join("C_livery"), &data).and_then(|()| match &self.project.header {
            Some(header) => kit::write_file(&folder.join("header"), &car::header(header, livery.total(), project.root.count() as u32)),
            None => Ok(()),
        });
        match result {
            Ok(()) => {
                shared.saved(&folder.join("C_livery"));
                if self.project.header.is_none() {
                    shared.status = "Saved C_livery. There was no file \"header\" next to the opened livery, so keep the one of the game.".into();
                }
            }
            Err(e) => shared.error(e),
        }
    }

    /// Writes C_group and header into a folder, as the game keeps them.
    fn export(&self, shared: &mut Shared) {
        if let Some(livery) = &self.project.livery {
            return self.export_car(shared, &livery.0);
        }
        let Some(folder) = rfd::FileDialog::new().set_title("Folder for C_group and header").pick_folder() else { return };
        let result = own::for_game(&self.project).and_then(|p| Ok((game::write(&p)?, p.root.count()))).map_err(|e| e.0).and_then(|(data, count)| {
            kit::write_file(&folder.join("C_group"), &data)?;
            let header = self.project.header.clone().unwrap_or_else(|| {
                let (year, month, ..) = forzacreator_formats::zip_write::civil_time(std::time::SystemTime::now());
                game::draft_header(&self.project.name, count, (year as u16, month as u8), Guid::random().0)
            });
            kit::write_file(&folder.join("header"), &header)
        });
        match result {
            Ok(()) => shared.saved(&folder.join("C_group")),
            Err(e) => shared.error(e),
        }
    }

    fn changed(&mut self, step: &str) {
        self.history.changed(&self.project, step);
        self.revision += 1;
    }

    fn add(&mut self, layer: Layer) {
        let mut spot: Spot = self.section().into_iter().collect();
        if let Some(Layer { kind: Kind::Group(children), .. }) = at_mut(&mut self.project.root, &spot) {
            children.push(layer);
            spot.push(children.len() - 1);
            self.selected = BTreeSet::from([spot]);
        }
        self.changed("");
    }

    fn remove_selected(&mut self) {
        // From the end, so the numbers before stay right
        for spot in std::mem::take(&mut self.selected).into_iter().rev() {
            if let (Some(last), Some(list)) = (spot.last().copied(), siblings(&mut self.project.root, &spot))
                && last < list.len()
            {
                list.remove(last);
            }
        }
        self.changed("");
    }

    fn duplicate(&mut self) {
        let mut new = BTreeSet::new();
        for spot in self.selected.clone().into_iter().rev() {
            let Some(mut copy) = at(&self.project.root, &spot).cloned() else { continue };
            copy.transform.position += DVec2::new(12.0, -12.0);
            if let (Some(last), Some(list)) = (spot.last().copied(), siblings(&mut self.project.root, &spot)) {
                list.insert(last + 1, copy);
                let mut place = spot.clone();
                *place.last_mut().expect("not empty") += 1;
                new.insert(place);
            }
        }
        self.selected = new;
        self.changed("");
    }

    /// Selected layers with one parent become a group.
    fn group(&mut self) {
        let Some(first) = self.selected.first().cloned() else { return };
        let parent = &first[..first.len() - 1];
        if self.selected.len() < 2 || self.selected.iter().any(|s| s.len() != first.len() || !s.starts_with(parent)) {
            return;
        }
        let numbers: Vec<usize> = self.selected.iter().filter_map(|s| s.last().copied()).collect();
        if let Some(list) = siblings(&mut self.project.root, &first) {
            let mut inside: Vec<Layer> = numbers.iter().rev().map(|i| list.remove(*i)).collect();
            inside.reverse();
            list.insert(numbers[0], Layer::group("Group", inside));
        }
        self.selected = BTreeSet::from([first]);
        self.changed("");
    }

    fn ungroup(&mut self) {
        let Some(spot) = self.selected.first().cloned() else { return };
        let Some(Layer { kind: Kind::Group(children), transform, .. }) = at(&self.project.root, &spot).cloned() else { return };
        let count = children.len();
        let last = spot[spot.len() - 1];
        if let Some(list) = siblings(&mut self.project.root, &spot) {
            let moved = children.into_iter().map(|mut c| {
                c.transform = Transform::from_matrix(transform.matrix() * c.transform.matrix());
                c
            });
            list.splice(last..=last, moved);
        }
        let place = |i: usize| spot[..spot.len() - 1].iter().copied().chain([last + i]).collect();
        self.selected = (0..count).map(place).collect();
        self.changed("");
    }

    /// Later layers lie on top.
    fn reorder(&mut self, up: bool) {
        let Some(spot) = self.selected.first().cloned().filter(|_| self.selected.len() == 1) else { return };
        let last = spot[spot.len() - 1];
        let Some(list) = siblings(&mut self.project.root, &spot) else { return };
        let other = if up { last + 1 } else { last.wrapping_sub(1) };
        if other < list.len() {
            list.swap(last, other);
            let mut place = spot;
            *place.last_mut().expect("not empty") = other;
            self.selected = BTreeSet::from([place]);
            self.changed("");
        }
    }

    /// Applies a change in the space of the picture to every selected layer.
    fn transform_selected(&mut self, change: DAffine2) {
        for spot in &self.selected {
            let above = above(&self.project.root, spot);
            if let Some(layer) = at_mut(&mut self.project.root, spot)
                && !layer.locked
            {
                let new = Transform::from_matrix(above.inverse() * change * above * layer.transform.matrix());
                if new.matrix().is_finite() {
                    layer.transform = new;
                }
            }
        }
    }

    /// Smallest rectangle around the shapes `wanted` chooses
    fn extent(&self, layer: &Layer, wanted: impl Fn(&[usize]) -> bool) -> Option<(DVec2, DVec2)> {
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        layer.walk(DAffine2::IDENTITY, &mut Vec::new(), &mut |layer, place, spot| {
            let Kind::Shape { shape, logo, .. } = &layer.kind else { return };
            if !wanted(spot) {
                return;
            }
            let mut add = |x: f64, y: f64| {
                let p = place.transform_point2(DVec2::new(x, y));
                (low, high) = (low.min(p), high.max(p));
            };
            if let Some(picture) = logo.and_then(|id| self.library.logo(id)) {
                let [x, y] = picture.half();
                [(-x, -y), (x, -y), (x, y), (-x, y)].iter().for_each(|p| add(p.0, p.1));
            } else {
                let outline = self.library.outline(if logo.is_some() { 0 } else { *shape });
                outline.vertices.iter().for_each(|v| add(v[0].into(), v[1].into()));
            }
        });
        low.is_finite().then_some((low, high))
    }

    fn bounds(&self, only_selected: bool) -> Option<(DVec2, DVec2)> {
        let chosen = |spot: &[usize]| !only_selected || (1..=spot.len()).any(|n| self.selected.contains(&spot[..n]));
        let found = self.extent(&self.project.root, |spot| self.is_shown(spot) && chosen(spot));
        let (mut low, mut high) = found.unwrap_or((DVec2::INFINITY, DVec2::NEG_INFINITY));
        if !only_selected && self.preview.shown {
            for p in self.preview.outline(self.side).iter().flatten() {
                (low, high) = (low.min(*p), high.max(*p));
            }
        }
        low.is_finite().then_some((low, high))
    }

    // ------------------------------------------------------------ canvas

    fn canvas(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 10.0, Color32::from_gray(0x1F));
        if std::mem::take(&mut self.fit) {
            let (low, high) = self.bounds(false).unwrap_or((DVec2::splat(-200.0), DVec2::splat(200.0)));
            let size = (high - low).max(DVec2::splat(1.0));
            self.center = (low + high) / 2.0;
            self.zoom = (f64::from(rect.width()) / size.x).min(f64::from(rect.height()) / size.y) * 0.86;
        }
        let (center, zoom) = (self.center, self.zoom);
        let to_screen = |p: DVec2| {
            let d = (p - center) * zoom;
            pos2(rect.center().x + d.x as f32, rect.center().y - d.y as f32)
        };
        let to_world = |p: Pos2| center + DVec2::new((p.x - rect.center().x).into(), (rect.center().y - p.y).into()) / zoom;

        // Grid and axes
        let spacing = [8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0, 1024.0].into_iter().find(|s| s * zoom > 24.0).unwrap_or(2048.0);
        let (low, high) = (to_world(rect.left_bottom()), to_world(rect.right_top()));
        for axis in 0..2 {
            for i in (low[axis] / spacing).ceil() as i64..=(high[axis] / spacing).floor() as i64 {
                let v = i as f64 * spacing;
                let color = Color32::from_gray(if i == 0 { 0x50 } else { 0x2A });
                let line = Stroke::new(1.0, color);
                if axis == 0 {
                    painter.vline(to_screen(DVec2::new(v, 0.0)).x, rect.y_range(), line);
                } else {
                    painter.hline(rect.x_range(), to_screen(DVec2::new(0.0, v)).y, line);
                }
            }
        }

        if self.preview.shown {
            // The side of the car below the layers
            let mut car = egui::Mesh::default();
            for (i, t) in self.preview.outline(self.side).iter().enumerate() {
                t.iter().for_each(|p| car.colored_vertex(to_screen(*p), Color32::from_gray(0x33)));
                car.add_triangle(i as u32 * 3, i as u32 * 3 + 1, i as u32 * 3 + 2);
            }
            painter.add(car);
        }
        self.draw_net(&painter, rect);

        self.draw_guide(&painter, false, &to_screen);

        // Pictures of the logos in use
        let mut used = BTreeSet::new();
        self.project.root.walk(DAffine2::IDENTITY, &mut Vec::new(), &mut |layer, _, spot| {
            if let Kind::Shape { logo: Some(id), .. } = &layer.kind
                && self.is_shown(spot)
            {
                used.insert(*id);
            }
        });
        let pictures: HashMap<u32, egui::TextureHandle> = used.into_iter().filter_map(|id| Some((id, self.logo_texture(ui.ctx(), id)?))).collect();

        let pointer = response.interact_pointer_pos().map(to_world);
        let mut hit: Option<Spot> = None;
        let mut mesh = egui::Mesh::default();
        let mut logos = Vec::new();
        self.project.root.walk(DAffine2::IDENTITY, &mut Vec::new(), &mut |layer, place, spot| {
            let Kind::Shape { shape, logo, color, mask } = &layer.kind else { return };
            if !self.is_shown(spot) {
                return;
            }
            if let Some((texture, picture)) = logo.and_then(|id| Some((pictures.get(&id)?, self.library.logo(id)?))) {
                painter.add(std::mem::take(&mut mesh));
                let [x, y] = picture.half();
                let corners = [(-x, y), (x, y), (x, -y), (-x, -y)].map(|(x, y)| place.transform_point2(DVec2::new(x, y)));
                let mut image = egui::Mesh::with_texture(texture.id());
                let tint = if *mask { Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, color[3]) } else { Color32::from_white_alpha(color[3]) };
                for (p, uv) in corners.iter().zip([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]) {
                    image.vertices.push(egui::epaint::Vertex { pos: to_screen(*p), uv: pos2(uv.0, uv.1), color: tint });
                }
                image.add_triangle(0, 1, 2);
                image.add_triangle(0, 2, 3);
                painter.add(image);
                let [a, b, c, d] = corners;
                if pointer.is_some_and(|p| !layer.locked && (inside(p, [a, b, c]) || inside(p, [a, c, d]))) {
                    hit = Some(spot.to_vec());
                }
                return;
            }
            let outline = self.library.outline(if logo.is_some() { 0 } else { *shape });
            let points: Vec<DVec2> =
                outline.vertices.iter().map(|v| place.transform_point2(DVec2::new(v[0].into(), v[1].into()))).collect();
            let first = mesh.vertices.len() as u32;
            let [r, g, b, a] = *color;
            for (p, v) in points.iter().zip(&outline.vertices) {
                let alpha = (f32::from(a) * v[2]) as u8;
                // Masks cut out what lies below; here they show the ground.
                let color = if *mask { Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, alpha) } else { Color32::from_rgba_unmultiplied(r, g, b, alpha) };
                mesh.colored_vertex(to_screen(*p), color);
            }
            for t in &outline.triangles {
                mesh.add_triangle(first + t[0], first + t[1], first + t[2]);
            }
            if let Some(logo) = logo {
                logos.push((to_screen(place.translation), format!("Logo {logo}")));
            }
            if let Some(p) = pointer
                && !layer.locked
                && outline.triangles.iter().any(|t| inside(p, t.map(|i| points[i as usize])))
            {
                hit = Some(spot.to_vec());
            }
        });
        painter.add(mesh);
        for (at, text) in logos {
            painter.text(at, egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(11.0), Color32::WHITE);
        }

        self.draw_guide(&painter, true, &to_screen);
        self.draw_help_lines(&painter, rect, &to_screen);

        if !self.outline.is_empty() {
            let line = Stroke::new(1.5, palette(ui).accent_text);
            let points: Vec<Pos2> = self.outline.iter().map(|p| to_screen(*p)).chain(response.hover_pos()).collect();
            painter.circle_stroke(points[0], 6.0, line);
            painter.add(egui::Shape::line(points, line));
        }
        if self.tool != Tool::Select {
            if response.dragged_by(egui::PointerButton::Middle) || response.dragged_by(egui::PointerButton::Secondary) {
                let delta = response.drag_delta();
                self.center -= DVec2::new(delta.x.into(), (-delta.y).into()) / zoom;
            }
            self.fill_input(ui, &response, shared, to_world, rect);
            return self.wheel_zoom(ui, &response, zoom, to_world);
        }

        if self.edit_points(ui, &response, &painter, &to_screen, &to_world) {
            return self.wheel_zoom(ui, &response, zoom, to_world);
        }

        // Frame with handles around the selection
        let frame = self.bounds(true).map(|(low, high)| [low, DVec2::new(high.x, low.y), high, DVec2::new(low.x, high.y)]);
        let handles = frame.map(|f| {
            let corners = f.map(to_screen);
            let top = pos2((corners[2].x + corners[3].x) / 2.0, corners[2].y.min(corners[0].y) - 26.0);
            painter.add(egui::Shape::closed_line(corners.to_vec(), Stroke::new(1.5, palette(ui).accent_text)));
            painter.line_segment([top, pos2(top.x, top.y + 26.0)], Stroke::new(1.0, palette(ui).accent_text));
            for c in corners {
                painter.rect(Rect::from_center_size(c, vec2(9.0, 9.0)), 2.0, Color32::WHITE, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Outside);
            }
            painter.circle(top, 5.5, Color32::WHITE, Stroke::new(1.0, Color32::BLACK));
            (corners, top)
        });

        let command = ui.input(|i| i.modifiers.command || i.modifiers.shift);
        if response.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin());
            let near = |p: Pos2| origin.is_some_and(|o| o.distance(p) < 10.0);
            self.drag = match handles {
                Some((_, top)) if near(top) => Some(Drag::Turn),
                Some((corners, _)) if corners.iter().any(|c| near(*c)) => corners.iter().position(|c| near(*c)).map(Drag::Scale),
                _ => hit.as_ref().map(|spot| {
                    if !(1..=spot.len()).any(|n| self.selected.contains(&spot[..n])) {
                        self.selected = BTreeSet::from([self.pick(spot)]);
                    }
                    Drag::Move
                }),
            };
            self.drags += 1;
            if !matches!(self.drag, Some(Drag::Turn | Drag::Scale(_))) {
                self.help_line = origin.and_then(|o| self.help_line_at(o, &to_screen));
                if self.help_line.is_some() {
                    self.drag = None;
                }
            }
            if self.drag == Some(Drag::Move) {
                self.start_moving();
            }
        }
        let delta = response.drag_delta();
        if self.help_line.is_some() {
            self.move_help_line(&response, rect, &to_world);
        } else if response.dragged() && delta != egui::Vec2::ZERO {
            let step = DVec2::new(delta.x.into(), (-delta.y).into()) / zoom;
            match (self.drag, frame, pointer) {
                (Some(drag), Some(frame), Some(now)) if response.dragged_by(egui::PointerButton::Primary) => {
                    let before = now - step;
                    let change = match drag {
                        Drag::Move => DAffine2::from_translation(self.snapped(step)),
                        Drag::Turn => {
                            let middle = (frame[0] + frame[2]) / 2.0;
                            let angle = (before - middle).angle_to(now - middle);
                            around(middle, DAffine2::from_angle(angle))
                        }
                        Drag::Scale(corner) => {
                            let fixed = frame[(corner + 2) % 4];
                            let (old, new) = (before - fixed, now - fixed);
                            let factor = if ui.input(|i| i.modifiers.shift) {
                                new / old
                            } else {
                                DVec2::splat(new.length() / old.length())
                            };
                            around(fixed, DAffine2::from_scale(factor.clamp(DVec2::splat(0.05), DVec2::splat(20.0))))
                        }
                    };
                    if change.is_finite() {
                        self.transform_selected(change);
                        self.changed(&format!("drag {}", self.drags));
                    }
                }
                _ => self.center -= step,
            }
        }
        if response.drag_stopped() {
            (self.drag, self.moving) = (None, None);
        }
        if response.clicked() {
            match hit {
                Some(spot) => {
                    let spot = self.pick(&spot);
                    if !command {
                        self.selected = BTreeSet::from([spot]);
                    } else if !self.selected.remove(&spot) {
                        self.selected.insert(spot);
                    }
                }
                None if !command => self.selected.clear(),
                None => {}
            }
        }
        if response.double_clicked()
            && let Some(spot) = self.selected.first().cloned()
        {
            // Into the group
            self.open.insert(spot);
        }
        self.wheel_zoom(ui, &response, zoom, to_world);
    }

    fn wheel_zoom(&mut self, ui: &Ui, response: &egui::Response, zoom: f64, to_world: impl Fn(Pos2) -> DVec2) {
        if let Some(hover) = response.hover_pos() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = f64::from((scroll * 0.004).exp() * pinch);
            if factor != 1.0 {
                let before = to_world(hover);
                self.zoom = (self.zoom * factor).clamp(0.005, 200.0);
                self.center = before + (self.center - before) * (zoom / self.zoom);
            }
        }
    }

    /// The outermost group that is not opened
    fn pick(&self, spot: &[usize]) -> Spot {
        let first = 1 + usize::from(self.is_car());
        let length = (first..spot.len()).find(|n| !self.open.contains(&spot[..*n])).unwrap_or(spot.len());
        spot[..length].to_vec()
    }

    // ------------------------------------------------------------ sides

    fn tree(&mut self, ui: &mut Ui) {
        fn rows(layer: &Layer, spot: &mut Spot, open: &BTreeSet<Spot>, out: &mut Vec<(Spot, bool)>) {
            // The last layer lies on top and comes first.
            for (i, child) in layer.children().iter().enumerate().rev() {
                spot.push(i);
                let group = matches!(child.kind, Kind::Group(_));
                out.push((spot.clone(), group));
                if group && open.contains(spot) {
                    rows(child, spot, open, out);
                }
                spot.pop();
            }
        }
        let mut list = Vec::new();
        let mut base: Spot = self.section().into_iter().collect();
        let (depth, top) = (base.len() + 1, at(&self.project.root, &base).unwrap_or(&self.project.root));
        rows(top, &mut base, &self.open, &mut list);
        ui.label(strong(format!("Layers ({})", top.count()), 15.0));
        let mut step = false;
        ui.spacing_mut().item_spacing.y = 2.0;
        ScrollArea::vertical().id_salt("layers").auto_shrink(false).show_rows(ui, 24.0, list.len(), |ui, shown| {
            for (spot, group) in &list[shown] {
                let line = egui::Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 24.0), line, |ui| {
                    ui.set_height(24.0);
                    ui.spacing_mut().interact_size.y = 20.0;
                    ui.spacing_mut().button_padding.y = 1.0;
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_space((spot.len() - depth) as f32 * 14.0);
                    let caret = if !group { "" } else if self.open.contains(spot) { icon::CARET_DOWN } else { icon::CARET_RIGHT };
                    if theme::sized_button(ui, caret, "", Look::Ghost, vec2(20.0, 20.0)).clicked() && *group && !self.open.remove(spot) {
                        self.open.insert(spot.clone());
                    }
                    let Some(layer) = at_mut(&mut self.project.root, spot) else { return };
                    let eye = if layer.visible { icon::EYE } else { icon::EYE_SLASH };
                    if theme::sized_button(ui, eye, "", Look::Ghost, vec2(20.0, 20.0)).clicked() {
                        layer.visible = !layer.visible;
                        step = true;
                    }
                    if let Kind::Shape { color, .. } = &layer.kind {
                        let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        ui.painter().rect_filled(rect, 3.0, Color32::from_rgb(color[0], color[1], color[2]));
                    }
                    let name = if *group { format!("{} ({})", layer.name, layer.count()) } else { layer.name.clone() };
                    if ui.selectable_label(self.selected.contains(spot), name).clicked() {
                        if !ui.input(|i| i.modifiers.command || i.modifiers.shift) {
                            self.selected.clear();
                        } else if self.selected.remove(spot) {
                            return;
                        }
                        self.selected.insert(spot.clone());
                    }
                });
            }
        });
        if step {
            self.changed("");
        }
    }

    fn properties(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ScrollArea::vertical().id_salt("livery-side").auto_shrink(false).show(ui, |ui| {
            let some = !self.selected.is_empty();
            let one = self.selected.first().cloned().filter(|_| self.selected.len() == 1);
            ui.spacing_mut().item_spacing.x = 0.0;
            let several = self.selected.len() > 1;
            ui.horizontal(|ui| {
                let group = one.as_ref().and_then(|s| at(&self.project.root, s)).is_some_and(|l| matches!(l.kind, Kind::Group(_)));
                if kit::command(ui, icon::COPY, "", "Duplicate (Cmd+D)", some) {
                    self.duplicate();
                }
                if kit::command(ui, icon::SELECTION_ALL, "", "Group (Cmd+G)", several) {
                    self.group();
                }
                if kit::command(ui, icon::SELECTION_SLASH, "", "Ungroup", group) {
                    self.ungroup();
                }
                if kit::command(ui, icon::ARROW_UP, "", "Bring forward", one.is_some()) {
                    self.reorder(true);
                }
                if kit::command(ui, icon::ARROW_DOWN, "", "Send backward", one.is_some()) {
                    self.reorder(false);
                }
            });
            ui.horizontal(|ui| {
                for (symbol, hint, scale) in [
                    (icon::FLIP_HORIZONTAL, "Mirror left and right", DVec2::new(-1.0, 1.0)),
                    (icon::FLIP_VERTICAL, "Mirror top and bottom", DVec2::new(1.0, -1.0)),
                ] {
                    if kit::command(ui, symbol, "", hint, some)
                        && let Some((low, high)) = self.bounds(true)
                    {
                        self.transform_selected(around((low + high) / 2.0, DAffine2::from_scale(scale)));
                        self.changed("");
                    }
                }
                let group = one.as_ref().and_then(|s| at(&self.project.root, s)).is_some_and(|l| l.children().iter().any(|c| !c.children().is_empty()));
                if kit::command(ui, icon::STACK_SIMPLE, "", "Take apart all groups inside this one", group) {
                    self.flatten();
                }
                if kit::command(ui, icon::TRASH, "", "Delete", some) {
                    self.remove_selected();
                }
            });
            if several {
                ui.horizontal(|ui| {
                    for (symbol, hint, axis, side) in [
                        (icon::ALIGN_LEFT, "Align left", 0, Side::Low),
                        (icon::ALIGN_CENTER_HORIZONTAL, "Center left and right", 0, Side::Middle),
                        (icon::ALIGN_RIGHT, "Align right", 0, Side::High),
                        (icon::ALIGN_TOP, "Align top", 1, Side::High),
                        (icon::ALIGN_CENTER_VERTICAL, "Center top and bottom", 1, Side::Middle),
                        (icon::ALIGN_BOTTOM, "Align bottom", 1, Side::Low),
                    ] {
                        if kit::command(ui, symbol, "", hint, true) {
                            self.align(axis, side);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let enough = self.selected.len() > 2;
                    for (symbol, hint, axis) in
                        [(icon::DOTS_THREE, "Equal gaps from left to right", 0), (icon::DOTS_THREE_VERTICAL, "Equal gaps from top to bottom", 1)]
                    {
                        if kit::command(ui, symbol, "", hint, enough) {
                            self.distribute(axis);
                        }
                    }
                });
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            theme::line(ui);
            if let Some(spot) = &one
                && let Some(layer) = at_mut(&mut self.project.root, spot)
            {
                let before = layer.clone();
                let width = ui.available_width();
                kit::text_field(ui, &mut layer.name, width, "Name");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut layer.visible, "Visible");
                    ui.checkbox(&mut layer.locked, "Locked");
                });
                let t = &mut layer.transform;
                for (label, value, speed) in [
                    ("X", &mut t.position.x, 0.5),
                    ("Y", &mut t.position.y, 0.5),
                    ("Width", &mut t.scale.x, 0.005),
                    ("Height", &mut t.scale.y, 0.005),
                    ("Rotation (°)", &mut t.rotation, 0.5),
                    ("Skew", &mut t.skew, 0.005),
                ] {
                    kit::row(ui, 90.0, label, |ui| ui.add(egui::DragValue::new(value).speed(speed).max_decimals(4)));
                }
                if let Kind::Shape { color, mask, shape, logo } = &mut layer.kind {
                    if logo.is_none() {
                        let mut id = *shape;
                        kit::row(ui, 90.0, "Shape", |ui| ui.add(egui::DragValue::new(&mut id).speed(0.1).range(101..=3840)))
                            .on_hover_text("Number of the shape. Place and color stay");
                        if id != *shape && forzacreator_livery::shapes::known(id) {
                            *shape = id;
                        }
                    }
                    kit::row(ui, 90.0, "Color", |ui| ui.color_edit_button_srgba_unmultiplied(color));
                    ui.checkbox(mask, "Mask").on_hover_text("Cuts out the layers below");
                    self.color = *color;
                }
                if *layer != before {
                    self.changed("properties");
                }
                self.curve_settings(ui, &spot.clone());
                self.picture_settings(ui, shared, &spot.clone());
            } else if self.selected.len() > 1 {
                ui.label(format!("{} layers selected", self.selected.len()));
                let old = self.color;
                kit::row(ui, 90.0, "Color of all", |ui| ui.color_edit_button_srgba_unmultiplied(&mut self.color));
                if old != self.color {
                    fn paint(layer: &mut Layer, new: [u8; 4]) {
                        match &mut layer.kind {
                            Kind::Group(children) => children.iter_mut().for_each(|c| paint(c, new)),
                            Kind::Shape { color, .. } => *color = new,
                            Kind::Other => {}
                        }
                    }
                    for spot in &self.selected {
                        if let Some(layer) = at_mut(&mut self.project.root, spot) {
                            paint(layer, self.color);
                        }
                    }
                    self.changed("color");
                }
            }
            theme::line(ui);
            if !some {
                self.paint(ui);
            }
            self.guide_settings(ui);
            self.help_line_settings(ui);
            self.group_list(ui, shared);
            self.shapes(ui, shared);
            self.logo_list(ui);
        });
    }

    fn shapes(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(strong("Shapes", 15.0));
        if !self.library.complete {
            caption(
                ui,
                "Only the simple shapes are built in. The exact shapes of the game come with Forza Livery Studio: choose its folder once.",
                11.0,
            );
            if theme::button(ui, icon::FOLDER_OPEN, "Folder of Forza Livery Studio", Look::Standard).clicked()
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                match Library::load(&folder) {
                    Ok(mut library) => {
                        library.game.clone_from(&self.library.game);
                        self.library = Arc::new(library);
                        self.logo_textures.clear();
                        self.revision += 1;
                        shared.settings.livery_shapes = folder.display().to_string();
                        shared.save();
                    }
                    Err(e) => shared.error(e.0),
                }
            }
        }
        let ids = self.library.ids();
        let page_name = |p: u16| PAGES.iter().find(|n| n.0 == p).map_or_else(|| format!("Letters {p}"), |n| n.1.to_owned());
        let mut pages: Vec<u16> = ids.iter().map(|i| i / 100).collect();
        pages.dedup();
        egui::ComboBox::from_id_salt("shape-page").width(ui.available_width()).selected_text(page_name(self.page)).show_ui(ui, |ui| {
            for page in pages {
                ui.selectable_value(&mut self.page, page, page_name(page));
            }
        });
        let mut chosen = None;
        let shown: Vec<u16> = ids.into_iter().filter(|i| i / 100 == self.page).collect();
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        let fit = ((ui.available_width() + 4.0) / 44.0).floor().max(1.0) as usize;
        for row in shown.chunks(fit) {
            ui.horizontal(|ui| for id in row.iter().copied() {
                let (rect, response) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                let p = palette(ui);
                ui.painter().rect_filled(rect, 6.0, if response.hovered() { p.control_hover } else { p.card });
                let outline = self.library.outline(id);
                let mut mesh = egui::Mesh::default();
                for v in &outline.vertices {
                    let at = rect.center() + vec2(v[0], -v[1]) * (30.0 / 128.0);
                    mesh.colored_vertex(at, p.text.gamma_multiply(v[2].clamp(0.0, 1.0)));
                }
                outline.triangles.iter().for_each(|t| mesh.add_triangle(t[0], t[1], t[2]));
                ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).add(mesh);
                if response.on_hover_text(self.library.name(id)).clicked() {
                    chosen = Some(id);
                }
            });
        }
        if let Some(id) = chosen {
            let mut layer = Layer::shape(id, self.color);
            layer.name = self.library.name(id);
            layer.transform.position = self.center;
            self.add(layer);
        }
    }

    fn trace_dialog(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(tracing) = &mut self.tracing else { return };
        let answer = kit::dialog(ctx, "Picture to shapes", "Create", true, |ui| {
            ui.label(kit::file_name(&tracing.path));
            caption(ui, "Builds the picture from squares of few colors. Good for logos and pixel art; photos need too many layers.", 12.0);
            ui.add(egui::Slider::new(&mut tracing.colors, 2..=24).text("Colors"));
            ui.add(egui::Slider::new(&mut tracing.detail, 16..=160).text("Detail"));
        });
        let Some(accept) = answer else { return };
        let Some(tracing) = self.tracing.take().filter(|_| accept) else { return };
        let result = image::open(&tracing.path).map_err(|e| e.to_string()).and_then(|picture| {
            let small = picture.resize(tracing.detail, tracing.detail, image::imageops::FilterType::Triangle).into_rgba8();
            trace::trace(small.as_raw(), small.width() as usize, tracing.colors, 512.0).map_err(|e| e.0)
        });
        match result {
            Ok(layers) => {
                shared.status = format!("{} layers were created. The game allows about 3000 for a vinyl group.", layers.len());
                let name = tracing.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                self.add(Layer::group(&name, layers));
                self.fit = true;
            }
            Err(e) => shared.error(e),
        }
    }
}

fn around(middle: DVec2, change: DAffine2) -> DAffine2 {
    DAffine2::from_translation(middle) * change * DAffine2::from_translation(-middle)
}

fn inside(p: DVec2, [a, b, c]: [DVec2; 3]) -> bool {
    let side = |a: DVec2, b: DVec2| (b - a).perp_dot(p - a);
    let s = [side(a, b), side(b, c), side(c, a)];
    s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
}

impl ToolPage for LiveryPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let name = kit::Source::New(format!("{}.3so", self.project.name));
        let source = self.file.clone().map_or(name, kit::Source::File);
        kit::unsaved([(&source, &self.history, &(|| project::write(&self.project).map_err(|e| e.0)) as _)])
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if !std::mem::replace(&mut self.searched, true) && !shared.settings.livery_shapes.is_empty() {
            match Library::load(Path::new(&shared.settings.livery_shapes)) {
                Ok(library) => self.library = Arc::new(library),
                Err(_) => shared.settings.livery_shapes.clear(),
            }
        }
        let ctx = ui.ctx().clone();
        self.trace_dialog(&ctx, shared);
        self.new_dialog(&ctx, shared);
        self.save_dialog(&ctx, shared);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            let text = "Vinyl groups and liveries of whole cars: open, change and export them. Based on Forza Livery Studio by Arstz.";
            theme::page_header(ui, "Livery", text, |ui| {
                let keys = kit::file_keys(ui);
                if theme::button(ui, icon::FILE_PLUS, "New", Look::Ghost).clicked() || keys.new {
                    self.ask_new();
                }
                if (theme::button(ui, icon::FOLDER_OPEN, "Open", Look::Ghost).on_hover_text("A .3so project, or the file C_group or C_livery of a game").clicked() || keys.open)
                    && let Some(path) = rfd::FileDialog::new().add_filter("All files", &["*"]).add_filter("Livery project", &["3so"]).pick_file()
                {
                    self.load(shared, &path);
                }
                if theme::button(ui, icon::FLOPPY_DISK, "Save", Look::Ghost).clicked() || keys.save {
                    self.save(shared, false);
                }
                if theme::button(ui, icon::FLOPPY_DISK_BACK, "Save As", Look::Ghost).clicked() || keys.save_as {
                    self.save(shared, true);
                }
                let hint = if self.is_car() {
                    "Writes C_livery and header into a folder"
                } else {
                    "Writes C_group and header for FH4, FH5 and FH6 into a folder"
                };
                if kit::command(ui, icon::EXPORT, "Export for the game", hint, self.project.root.count() > 0) {
                    self.export(shared);
                }
                if theme::button(ui, icon::GAME_CONTROLLER, "Save of the game", Look::Ghost).on_hover_text("Opens and adds liveries in saves of the Microsoft Store version and of Azimuth").clicked() {
                    self.ask_save(shared);
                }
                theme::separator(ui);
                if self.history.buttons(ui, &mut self.project) {
                    self.selected.clear();
                    self.revision += 1;
                }
                theme::separator(ui);
                if theme::button(ui, icon::IMAGE_SQUARE, "Place picture", Look::Ghost).on_hover_text("Puts any picture on the car as it is. It can be moved, turned and scaled like a shape").clicked()
                    && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "bmp", "webp", "tga"])
                {
                    self.place_picture(shared, &path);
                }
                if theme::button(ui, icon::IMAGE, "Picture to shapes", Look::Ghost).clicked()
                    && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "bmp", "webp", "tga"])
                {
                    self.tracing = Some(Tracing { path, colors: 8, detail: 64 });
                }
                for (tool, symbol, text, hint) in [
                    (Tool::Outline, icon::PEN_NIB, "Draw and fill", "Click points or draw freely. Enter, a double click or the first point closes the outline"),
                    (Tool::Line, icon::LINE_SEGMENTS, "Line", "Click points or draw freely. Enter or a double click ends the line"),
                    (Tool::Bucket, icon::PAINT_BUCKET, "Fill area", "Fills an area enclosed by other shapes with the current color"),
                    (Tool::Pipette, icon::EYEDROPPER, "Pick color", "Takes a color from the layers or the guide picture"),
                ] {
                    let look = if self.tool == tool { Look::Accent } else { Look::Ghost };
                    if theme::button(ui, symbol, text, look).on_hover_text(hint).clicked() {
                        self.tool = if self.tool == tool { Tool::Select } else { tool };
                        self.outline.clear();
                    }
                }
                if self.tool != Tool::Select {
                    ui.color_edit_button_srgba_unmultiplied(&mut self.color).on_hover_text("Color of the filling");
                    if self.tool == Tool::Line {
                        ui.add(egui::DragValue::new(&mut self.width).range(0.1..=500.0).speed(0.1).prefix("Width "));
                    }
                    if [Tool::Line, Tool::Outline].contains(&self.tool) {
                        ui.checkbox(&mut self.smooth, "Round").on_hover_text("Curves through the points instead of corners");
                    }
                }
                if theme::button(ui, icon::FRAME_CORNERS, "Guide", Look::Ghost).on_hover_text("A picture to draw over").clicked()
                    && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "bmp", "webp", "tga"])
                {
                    self.load_guide(&ui.ctx().clone(), shared, &path);
                }
                if kit::command(ui, icon::FILE_SVG, "SVG", "Writes the shown side or group as a vector picture", self.project.root.count() > 0) {
                    self.export_svg(shared);
                }
                ui.checkbox(&mut self.snap, "Snap").on_hover_text("Moved layers stop at the edges and middles of others");
                if theme::button(ui, icon::CORNERS_OUT, "Fit", Look::Ghost).on_hover_text("Show everything (F)").clicked() {
                    self.fit = true;
                }
                let look = if self.preview.shown { Look::Accent } else { Look::Ghost };
                if theme::button(ui, icon::CAR, "3D preview on the car", look).on_hover_text("Shows the livery on a car while you draw").clicked() {
                    self.preview.shown = !self.preview.shown;
                    self.fit = true;
                }
            });
            if !ui.ctx().egui_wants_keyboard_input() {
                let key = |m, k| ui.input_mut(|i| i.consume_key(m, k));
                let (none, command) = (egui::Modifiers::NONE, egui::Modifiers::COMMAND);
                if key(none, egui::Key::Delete) || key(none, egui::Key::Backspace) {
                    self.remove_selected();
                }
                if key(command, egui::Key::D) {
                    self.duplicate();
                }
                if key(command, egui::Key::G) {
                    self.group();
                }
                self.fit |= key(none, egui::Key::F);
                if key(command, egui::Key::A) {
                    self.select_all();
                }
                let (mut copy, mut cut, mut paste) = (false, false, false);
                ui.input(|i| {
                    for event in &i.events {
                        copy |= matches!(event, egui::Event::Copy);
                        cut |= matches!(event, egui::Event::Cut);
                        paste |= matches!(event, egui::Event::Paste(_));
                    }
                });
                if copy || cut {
                    self.copy(&ctx);
                }
                if cut && !self.selected.is_empty() {
                    self.remove_selected();
                }
                if paste {
                    self.paste();
                }
                for (k, step) in [
                    (egui::Key::ArrowLeft, DVec2::NEG_X),
                    (egui::Key::ArrowRight, DVec2::X),
                    (egui::Key::ArrowUp, DVec2::Y),
                    (egui::Key::ArrowDown, DVec2::NEG_Y),
                ] {
                    let far = key(egui::Modifiers::SHIFT, k);
                    if !self.selected.is_empty() && (far || key(none, k)) {
                        self.transform_selected(DAffine2::from_translation(if far { step * 10.0 } else { step }));
                        self.changed("nudge");
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label("Name");
                kit::text_field(ui, &mut self.project.name, 240.0, "Name of the livery or vinyl group");
                if self.is_car() || self.preview.shown {
                    ui.label(if self.is_car() { "Side" } else { "Shown on" });
                    let count = |i: usize| self.project.root.children().iter().filter(|c| c.section == Some(i)).map(Layer::count).sum::<usize>();
                    let label = |i: usize| if self.is_car() { format!("{} ({})", car::SECTIONS[i], count(i)) } else { car::SECTIONS[i].to_owned() };
                    let mut side = self.side;
                    let sides = self.project.livery.as_ref().map_or(car::SECTIONS.len(), |l| l.0.sides());
                    egui::ComboBox::from_id_salt("livery-side-of-car").width(170.0).selected_text(label(side)).show_ui(ui, |ui| {
                        for i in 0..sides {
                            ui.selectable_value(&mut side, i, label(i));
                        }
                    });
                    if side != self.side {
                        (self.side, self.fit) = (side, true);
                        self.revision += 1;
                        self.selected.clear();
                    }
                }
            });
            let area = ui.available_rect_before_wrap();
            let (left, right) = (area.left() + 240.0, area.right() - 270.0);
            for (i, rect) in [
                Rect::from_min_max(area.min, pos2(left, area.bottom())),
                Rect::from_min_max(pos2(left + 10.0, area.top()), pos2(right - 10.0, area.bottom())),
                Rect::from_min_max(pos2(right, area.top()), area.max),
            ]
            .into_iter()
            .enumerate()
            {
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt(("livery", i)), |ui| match i {
                    1 if self.preview.shown => {
                        let area = ui.available_rect_before_wrap();
                        let middle = area.top() + area.height() * 0.56;
                        let above = Rect::from_min_max(area.min, pos2(area.right(), middle - 5.0));
                        let below = Rect::from_min_max(pos2(area.left(), middle + 5.0), area.max);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(above).id_salt("livery-car"), |ui| {
                            let had_car = self.preview.has_car();
                            let mut preview = std::mem::take(&mut self.preview);
                            preview.show(ui, shared, &|side| self.on_side(side), self.revision, &self.library);
                            self.preview = preview;
                            if let Some((side, at)) = self.preview.clicked.take() {
                                self.put(shared, side, at);
                            }
                            self.fit |= had_car != self.preview.has_car();
                        });
                        ui.scope_builder(egui::UiBuilder::new().max_rect(below).id_salt("livery-canvas"), |ui| self.canvas(ui, shared));
                    }
                    1 => self.canvas(ui, shared),
                    _ => kit::panel(ui, |ui| {
                        ui.set_height(ui.available_height());
                        if i == 0 { self.tree(ui) } else { self.properties(ui, shared) }
                    }),
                });
            }
        });
    }

    fn open(&mut self, ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        // A car dropped here is for the preview.
        let car_folder = path.is_dir() && !["C_livery", "C_group", "data"].iter().any(|n| path.join(n).is_file());
        if car_folder || ["zip", "modelbin", "carbin", "obj", "fbx", "glb", "gltf"].iter().any(|e| kit::has_extension(&path, e)) {
            if !(self.preview.has_car() && self.preview.is(&path)) {
                self.preview.open(ctx, path);
            }
        } else if ["png", "jpg", "jpeg", "bmp", "webp", "tga"].iter().any(|e| kit::has_extension(&path, e)) {
            self.place_picture(shared, &path);
        } else {
            self.load(shared, &path);
        }
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        self.demo_drawing();
        if std::env::var("FORZACREATOR_DEMO").as_deref() == Ok("new") {
            self.ask_new();
            return;
        }
        if std::env::var("FORZACREATOR_DEMO").as_deref() == Ok("logos") {
            let library = Library::load(Path::new(&std::env::var("FORZACREATOR_SHAPES").unwrap())).unwrap();
            self.library = Arc::new(library);
            self.project.set_paint(0, [Some([30, 60, 140]), None], 3);
            for (i, id) in self.library.logos.ids("FH6").into_iter().skip(5).take(6).enumerate() {
                let mut layer = Layer::shape(0, [255; 4]);
                layer.kind = Kind::Shape { shape: 0, logo: Some(id), color: [255; 4], mask: false };
                layer.transform.position = DVec2::new(i as f64 * 160.0 - 400.0, 200.0);
                layer.transform.rotation = i as f64 * 15.0;
                self.add(layer);
            }
            self.selected.clear();
            self.fit = true;
            return;
        }
        let picture = std::env::var("FORZACREATOR_PICTURE").ok();
        if std::env::var("FORZACREATOR_DEMO").as_deref() != Ok("car") {
            return;
        }
        let ctx = egui::Context::default();
        if let Some(path) = &picture {
            use forzacreator_livery::create;
            self.project = create::livery(&create::GAMES[0], 1, [0; 8]).unwrap();
            self.side = 3;
            let own = Own::new(image::open(path).unwrap()).unwrap();
            self.demo_picture = Some(own);
        }
        self.preview.open(&ctx, std::env::var("FORZACREATOR_CAR").unwrap().into());
        self.side = 3;
        self.revision = 0;
        self.fit = true;
        let mut preview = std::mem::take(&mut self.preview);
        preview.finish(&ctx, &|side| self.on_side(side), &self.library);
        self.preview = preview;
        if let Some(own) = self.demo_picture.take() {
            for (side, share) in [(3, 0.3), (2, 0.35), (4, 0.3)] {
                self.side = side;
                self.insert_picture("Picture", own.clone(), share);
            }
            self.side = 3;
            self.selected = BTreeSet::from([vec![self.section().unwrap(), 0]]);
            let game = own::for_game(&self.project).unwrap();
            println!("{} layers in the game", game.root.count());
            let built = own.build().unwrap();
            self.built = Some((own, built));
            self.as_game = std::env::var("FORZACREATOR_AS_GAME").is_ok();
            self.own_pictures();
            self.revision += 1;
            let mut preview = std::mem::take(&mut self.preview);
            for side in [3, 2, 4] {
                let seen = (0..40).flat_map(|x| (0..40).map(move |y| (x, y))).filter_map(|(x, y)| {
                    preview.under(forzacreator_formats::glam::Vec2::new(x as f32 / 20.0 - 1.0, y as f32 / 20.0 - 1.0), 1.5)
                });
                println!("side {side} seen at {} points", seen.filter(|s| s.0 == side).count());
            }
            preview.finish(&ctx, &|side| self.on_side(side), &self.library);
            self.preview = preview;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> LiveryPage {
        let mut page = LiveryPage::default();
        for i in 0..4 {
            let mut layer = Layer::shape(101, [i, 0, 0, 255]);
            layer.transform.position.x = f64::from(i) * 100.0;
            page.add(layer);
        }
        page
    }
    #[test]
    fn layers_are_aligned_and_copied() {
        let mut page = page();
        page.select_all();
        assert_eq!(page.selected.len(), 4);
        page.align(0, Side::Low);
        assert!(places(&page).iter().all(|p| p.1.x == 0.0));
        page.history.undo(&mut page.project);
        page.selected.clear();
        page.selected.extend([vec![0], vec![1], vec![3]]);
        page.distribute(0);
        assert_eq!(places(&page).iter().map(|p| p.1.x).collect::<Vec<_>>(), [0.0, 150.0, 200.0, 300.0]);
        page.copy(&egui::Context::default());
        page.paste();
        assert_eq!((places(&page).len(), page.selected.len()), (7, 3));
        assert_eq!(places(&page)[5].1.x, 150.0);
        // A move stops where edges meet.
        page.selected = BTreeSet::from([vec![2]]);
        page.start_moving();
        let step = page.snapped(DVec2::new(34.0, 0.0));
        assert_eq!(step, DVec2::new(36.0, 0.0));
        assert_eq!(page.color_at(DVec2::new(300.0, 0.0)), Some([3, 0, 0, 255]));
    }

    fn places(page: &LiveryPage) -> Vec<(u8, DVec2)> {
        let mut out = Vec::new();
        page.project.root.walk(DAffine2::IDENTITY, &mut Vec::new(), &mut |l, p, _| {
            if let Kind::Shape { color, .. } = l.kind {
                out.push((color[0], p.translation));
            }
        });
        out
    }

    #[test]
    fn grouping_moving_and_undo() {
        let mut page = page();
        let start = places(&page);
        page.selected = BTreeSet::from([vec![1], vec![2]]);
        page.group();
        assert_eq!((places(&page), page.project.root.children().len()), (start.clone(), 3));
        page.transform_selected(around(DVec2::new(150.0, 0.0), DAffine2::from_angle(std::f64::consts::PI)));
        page.changed("");
        assert!(places(&page)[1].1.distance(DVec2::new(200.0, 0.0)) < 1e-9);
        // A single layer inside of the turned group still moves as seen on the screen.
        page.selected = BTreeSet::from([vec![1, 0]]);
        page.transform_selected(DAffine2::from_translation(DVec2::new(5.0, 7.0)));
        page.changed("");
        assert!(places(&page)[1].1.distance(DVec2::new(205.0, 7.0)) < 1e-9);
        let before = places(&page);
        page.selected = BTreeSet::from([vec![1]]);
        page.ungroup();
        assert_eq!(page.selected.len(), 2);
        for (a, b) in before.iter().zip(places(&page)) {
            assert!(a.0 == b.0 && a.1.distance(b.1) < 1e-9);
        }
        page.selected = BTreeSet::from([vec![0], vec![3]]);
        page.duplicate();
        assert_eq!((places(&page).len(), page.selected.len()), (6, 2));
        page.remove_selected();
        page.selected = BTreeSet::from([vec![0]]);
        page.reorder(true);
        assert_eq!(places(&page)[1].0, 0);
        for _ in 0..7 {
            page.history.undo(&mut page.project);
        }
        assert_eq!(places(&page), start);
    }
}
