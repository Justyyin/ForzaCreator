//! Parts of the livery page: help lines, lines and outlines whose points can be moved later, own groups, and the net of the car.
//! This file is under the GNU Affero General Public License 3.0, see core/livery/LICENSE.

use super::*;
use forzacreator_livery::{Result, fill, sides};
use serde_json::{Value, json};

/// Fields in the project file. Other programs ignore them.
const CURVE: &str = "forzacreator_path";
const LINES: &str = "forzacreator_guides";

// ---------------------------------------------------------------- curves

/// Points a line or an outline was drawn with, in the space of its group
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Curve {
    pub points: Vec<DVec2>,
    /// A line with a width instead of a filled outline
    line: bool,
    width: f64,
    smooth: bool,
    tolerance: f64,
}

/// Leaves out points that change nothing.
fn thin(points: &[DVec2], line: bool, tolerance: f64) -> Vec<DVec2> {
    let mut out = fill::simplify(points, tolerance);
    if line && let Some(end) = points.last() {
        // The function treats its points as closed, so the way back is left out again.
        if let Some(at) = out.iter().rposition(|p| p == end) {
            out.truncate(at + 1);
        }
    }
    out
}

impl Curve {
    pub fn new(points: &[DVec2], line: bool, width: f64, smooth: bool, tolerance: f64) -> Self {
        Self { points: thin(points, line, tolerance), line, width, smooth, tolerance }
    }

    /// The shapes, in a group that remembers the points
    pub fn layer(&self, color: [u8; 4]) -> Result<Layer> {
        let round = if self.smooth { thin(&fill::smooth(&self.points, !self.line), self.line, self.tolerance) } else { self.points.clone() };
        let mut layer = if self.line { fill::stroke(&round, self.width, color)? } else { fill::polygon(&round, color)? };
        self.store(&mut layer);
        Ok(layer)
    }

    fn store(&self, layer: &mut Layer) {
        let points: Vec<[f64; 2]> = self.points.iter().map(|p| p.to_array()).collect();
        let raw = layer.raw.get_or_insert_with(|| json!({}));
        raw[CURVE] = json!({"points": points, "line": self.line, "width": self.width, "smooth": self.smooth, "tolerance": self.tolerance});
    }

    pub fn of(layer: &Layer) -> Option<Self> {
        let Kind::Group(_) = layer.kind else { return None };
        let v = layer.raw.as_ref()?.get(CURVE)?;
        let points = v["points"].as_array()?.iter().map(|p| Some(DVec2::new(p[0].as_f64()?, p[1].as_f64()?))).collect::<Option<Vec<_>>>()?;
        let curve = Self {
            points,
            line: v["line"].as_bool()?,
            width: v["width"].as_f64()?,
            smooth: v["smooth"].as_bool()?,
            tolerance: v["tolerance"].as_f64().filter(|t| *t > 0.0)?,
        };
        (curve.points.len() >= curve.least()).then_some(curve)
    }

    fn least(&self) -> usize {
        if self.line { 2 } else { 3 }
    }
}

fn color_of(layer: &Layer) -> Option<[u8; 4]> {
    match &layer.kind {
        Kind::Shape { color, .. } => Some(*color),
        _ => layer.children().iter().find_map(color_of),
    }
}

/// Distance from a point to a piece of a line
fn away(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let line = b - a;
    let t = ((p - a).dot(line) / line.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + line * t)
}

impl LiveryPage {
    /// Draws the shapes of a curve again. Returns false when the points make no shape.
    fn redraw_curve(&mut self, spot: &Spot, curve: &Curve, step: &str) -> bool {
        let Some(layer) = at_mut(&mut self.project.root, spot) else { return false };
        let Ok(new) = curve.layer(color_of(layer).unwrap_or(self.color)) else { return false };
        layer.kind = new.kind;
        curve.store(layer);
        self.changed(step);
        true
    }

    pub(super) fn curve_settings(&mut self, ui: &mut Ui, spot: &Spot) {
        let Some(curve) = at(&self.project.root, spot).and_then(Curve::of) else { return };
        let mut new = curve.clone();
        ui.label(strong(if curve.line { "Drawn line" } else { "Drawn outline" }, 13.0));
        let on = self.editing.as_ref().is_some_and(|e| e.0 == *spot);
        let look = if on { Look::Accent } else { Look::Standard };
        let hint = "Drag points. A double click on the line adds one, a right click removes one. Enter ends it";
        if theme::button(ui, icon::PATH, "Move Points", look).on_hover_text(hint).clicked() {
            self.editing = (!on).then(|| (spot.clone(), None));
        }
        if curve.line {
            kit::row(ui, 90.0, "Line width", |ui| ui.add(egui::DragValue::new(&mut new.width).range(0.1..=500.0).speed(0.1)));
        }
        ui.checkbox(&mut new.smooth, "Round");
        if new != curve {
            self.redraw_curve(spot, &new, "curve");
        }
    }

    /// Moves the points of a curve. False when none is being changed.
    pub(super) fn edit_points(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        painter: &egui::Painter,
        to_screen: &impl Fn(DVec2) -> Pos2,
        to_world: &impl Fn(Pos2) -> DVec2,
    ) -> bool {
        let Some((spot, mut held)) = self.editing.clone() else { return false };
        let ended = ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
        let curve = at(&self.project.root, &spot).filter(|l| !l.locked).and_then(Curve::of);
        let Some(mut curve) = curve.filter(|_| !ended && self.selected.len() == 1 && self.selected.contains(&spot)) else {
            self.editing = None;
            return false;
        };
        let place = above(&self.project.root, &spot) * at(&self.project.root, &spot).map_or(DAffine2::IDENTITY, |l| l.transform.matrix());
        let shown: Vec<Pos2> = curve.points.iter().map(|p| to_screen(place.transform_point2(*p))).collect();
        let near = |p: Pos2| (0..shown.len()).filter(|i| shown[*i].distance(p) < 10.0).min_by(|a, b| shown[*a].distance(p).total_cmp(&shown[*b].distance(p)));
        let before = curve.clone();
        if response.drag_started_by(egui::PointerButton::Primary) {
            held = ui.input(|i| i.pointer.press_origin()).and_then(near);
            self.drags += 1;
        }
        let pointer = response.interact_pointer_pos();
        if let (Some(i), Some(p), true) = (held, pointer, response.dragged_by(egui::PointerButton::Primary)) {
            curve.points[i] = place.inverse().transform_point2(self.on_help_lines(to_world(p)));
        } else if response.dragged() {
            let delta = response.drag_delta();
            self.center -= DVec2::new(delta.x.into(), (-delta.y).into()) / self.zoom;
        }
        if response.drag_stopped() {
            held = None;
        }
        if let Some(p) = pointer {
            if response.secondary_clicked() && curve.points.len() > curve.least() {
                if let Some(i) = near(p) {
                    curve.points.remove(i);
                }
            } else if response.double_clicked() && near(p).is_none() {
                let pieces = if curve.line { shown.len() - 1 } else { shown.len() };
                let distance = |i: &usize| away(p, shown[*i], shown[(i + 1) % shown.len()]);
                if let Some(i) = (0..pieces).filter(|i| distance(i) < 10.0).min_by(|a, b| distance(a).total_cmp(&distance(b))) {
                    curve.points.insert(i + 1, place.inverse().transform_point2(to_world(p)));
                }
            }
        }
        if curve != before && curve.points.iter().all(|p| p.is_finite()) {
            self.redraw_curve(&spot, &curve, &format!("points {}", self.drags));
        }
        let line = Stroke::new(1.5, palette(ui).accent_text);
        let mut way = shown.clone();
        if !curve.line {
            way.extend(shown.first());
        }
        painter.add(egui::Shape::line(way, line));
        let hovered = held.or_else(|| response.hover_pos().and_then(near));
        for (i, p) in shown.iter().enumerate() {
            painter.circle(*p, if hovered == Some(i) { 6.5 } else { 4.5 }, Color32::WHITE, Stroke::new(1.0, Color32::BLACK));
        }
        self.editing = Some((spot, held));
        true
    }
}

// ---------------------------------------------------------------- help lines

/// Line to align layers to. It is saved with the project but never exported.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HelpLine {
    side: usize,
    /// 0 stands upright, 1 lies flat
    pub axis: usize,
    pub at: f64,
}

impl LiveryPage {
    fn all_lines(&self) -> Vec<HelpLine> {
        let list = self.project.document.as_ref().and_then(|d| d.get(LINES)).and_then(Value::as_array);
        let read = |v: &Value| {
            let at = v["at"].as_f64().filter(|v| v.is_finite())?;
            Some(HelpLine { side: v["side"].as_u64()? as usize, axis: (v["axis"].as_u64()? as usize).min(1), at })
        };
        list.into_iter().flatten().filter_map(read).collect()
    }

    /// The ones of the shown side
    pub(super) fn help_lines(&self) -> Vec<HelpLine> {
        let side = self.section().unwrap_or(0);
        self.all_lines().into_iter().filter(|l| l.side == side).collect()
    }

    fn set_help_lines(&mut self, own: &[HelpLine], step: &str) {
        let side = self.section().unwrap_or(0);
        let mut all = self.all_lines();
        all.retain(|l| l.side != side);
        all.extend(own);
        let list: Vec<Value> = all.iter().map(|l| json!({"side": l.side, "axis": l.axis, "at": l.at})).collect();
        self.project.document.get_or_insert_with(|| json!({}))[LINES] = list.into();
        self.changed(step);
    }

    pub(super) fn draw_help_lines(&self, painter: &egui::Painter, rect: Rect, to_screen: &impl Fn(DVec2) -> Pos2) {
        if !self.show_lines {
            return;
        }
        let stroke = Stroke::new(1.0, Color32::from_rgb(70, 200, 220));
        for line in self.help_lines() {
            let p = to_screen(DVec2::splat(line.at));
            if line.axis == 0 { painter.vline(p.x, rect.y_range(), stroke) } else { painter.hline(rect.x_range(), p.y, stroke) };
        }
    }

    pub(super) fn help_line_at(&self, p: Pos2, to_screen: &impl Fn(DVec2) -> Pos2) -> Option<usize> {
        let away = |l: &HelpLine| {
            let at = to_screen(DVec2::splat(l.at));
            if l.axis == 0 { (at.x - p.x).abs() } else { (at.y - p.y).abs() }
        };
        self.help_lines().iter().position(|l| self.show_lines && away(l) < 5.0)
    }

    /// A line taken out of the drawing area is removed.
    pub(super) fn move_help_line(&mut self, response: &egui::Response, rect: Rect, to_world: &impl Fn(Pos2) -> DVec2) {
        let mut lines = self.help_lines();
        let (Some(i), Some(p)) = (self.help_line.filter(|i| *i < lines.len()), response.interact_pointer_pos()) else {
            self.help_line = None;
            return;
        };
        if response.drag_stopped() {
            self.help_line = None;
            if !rect.contains(p) {
                lines.remove(i);
                self.set_help_lines(&lines, &format!("line {}", self.drags));
            }
            return;
        }
        let at = to_world(p)[lines[i].axis];
        if at != lines[i].at {
            lines[i].at = at;
            self.set_help_lines(&lines, &format!("line {}", self.drags));
        }
    }

    /// Drawn points stop at the help lines too.
    pub(super) fn on_help_lines(&self, mut p: DVec2) -> DVec2 {
        if self.snap && self.show_lines {
            for line in self.help_lines() {
                if (p[line.axis] - line.at).abs() < 6.0 / self.zoom {
                    p[line.axis] = line.at;
                }
            }
        }
        p
    }

    pub(super) fn help_line_settings(&mut self, ui: &mut Ui) {
        let mut lines = self.help_lines();
        let before = lines.clone();
        egui::CollapsingHeader::new(format!("Help lines ({})", lines.len())).show(ui, |ui| {
            ui.checkbox(&mut self.show_lines, "Show");
            let side = self.section().unwrap_or(0);
            ui.horizontal(|ui| {
                for (axis, name) in [(0, "Upright"), (1, "Flat")] {
                    if theme::button(ui, icon::PLUS, name, Look::Standard).on_hover_text("Drag it in the picture. Out of the picture removes it").clicked() {
                        lines.push(HelpLine { side, axis, at: self.center[axis].round() });
                        self.show_lines = true;
                    }
                }
            });
            let mut gone = None;
            for (i, line) in lines.iter_mut().enumerate() {
                kit::row(ui, 90.0, if line.axis == 0 { "X" } else { "Y" }, |ui| {
                    ui.add(egui::DragValue::new(&mut line.at).speed(0.5).max_decimals(3));
                    if theme::sized_button(ui, icon::X, "", Look::Ghost, vec2(22.0, 22.0)).on_hover_text("Remove").clicked() {
                        gone = Some(i);
                    }
                });
            }
            if let Some(i) = gone {
                lines.remove(i);
            }
            if self.preview.has_car() {
                theme::line(ui);
                ui.checkbox(&mut self.net.shown, "Net of the car").on_hover_text("The UV layout of the livery: all triangles of the shown side");
            }
        });
        if lines != before {
            self.set_help_lines(&lines, "lines");
        }
        theme::line(ui);
    }
}

// ---------------------------------------------------------------- net of the car

/// The triangles of the shown side as lines
#[derive(Default)]
pub(super) struct Net {
    pub shown: bool,
    /// Car and side the edges belong to
    of: (u64, usize),
    /// Both ends, and whether it is an outer edge
    edges: Vec<([DVec2; 2], bool)>,
    /// Finished picture for one point of view
    drawn: Option<([u64; 3], Rect, Arc<egui::Mesh>)>,
}

/// Every edge once. Outer ones belong to a single triangle.
pub(super) fn edges(triangles: &[[DVec2; 3]]) -> Vec<([DVec2; 2], bool)> {
    let key = |p: DVec2| [(p.x * 64.0).round() as i64, (p.y * 64.0).round() as i64];
    let mut found: HashMap<[[i64; 2]; 2], ([DVec2; 2], usize)> = HashMap::new();
    for t in triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let mut name = [key(a), key(b)];
            name.sort_unstable();
            if name[0] != name[1] {
                found.entry(name).or_insert(([a, b], 0)).1 += 1;
            }
        }
    }
    found.into_values().map(|(e, n)| (e, n == 1)).collect()
}

impl LiveryPage {
    pub(super) fn draw_net(&mut self, painter: &egui::Painter, rect: Rect) {
        if !self.net.shown || !self.preview.shown {
            return;
        }
        let of = (self.preview.fitted, self.side);
        if self.net.of != of {
            self.net.edges = edges(self.preview.outline(self.side));
            (self.net.of, self.net.drawn) = (of, None);
        }
        let view = [self.center.x.to_bits(), self.center.y.to_bits(), self.zoom.to_bits()];
        if self.net.drawn.as_ref().is_none_or(|d| d.0 != view || d.1 != rect) {
            let mut mesh = egui::Mesh::default();
            let to_screen = |p: DVec2| {
                let d = (p - self.center) * self.zoom;
                pos2(rect.center().x + d.x as f32, rect.center().y - d.y as f32)
            };
            for ([a, b], outer) in &self.net.edges {
                let (a, b) = (to_screen(*a), to_screen(*b));
                if !rect.intersects(Rect::from_two_pos(a, b)) {
                    continue;
                }
                let (color, width) = if *outer { (Color32::from_gray(0xA0), 1.2) } else { (Color32::from_white_alpha(38), 0.8) };
                let side = (b - a).normalized().rot90() * width / 2.0;
                let first = mesh.vertices.len() as u32;
                [a + side, b + side, b - side, a - side].into_iter().for_each(|p| mesh.colored_vertex(p, color));
                mesh.add_triangle(first, first + 1, first + 2);
                mesh.add_triangle(first, first + 2, first + 3);
            }
            self.net.drawn = Some((view, rect, Arc::new(mesh)));
        }
        if let Some((_, _, mesh)) = &self.net.drawn {
            painter.add(egui::Shape::Mesh(mesh.clone()));
        }
    }
}

// ---------------------------------------------------------------- own groups

struct Saved {
    path: PathBuf,
    name: String,
    /// The layers with their picture, once they are read
    content: Option<std::result::Result<(Layer, Option<egui::TextureHandle>), String>>,
}

/// Groups the user keeps for other projects, as .3so files in the folder of the app
pub(super) struct Groups {
    folder: PathBuf,
    list: Option<Vec<Saved>>,
}

impl Default for Groups {
    fn default() -> Self {
        Self { folder: crate::store::folder().join("Livery").join("Groups"), list: None }
    }
}

impl Groups {
    fn read(&mut self) -> &mut Vec<Saved> {
        self.list.get_or_insert_with(|| {
            let files = std::fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|e| e.path());
            let mut list: Vec<Saved> = files
                .filter(|p| kit::has_extension(p, "3so"))
                .map(|path| Saved { name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), path, content: None })
                .collect();
            list.sort_by_key(|s| s.name.to_lowercase());
            list
        })
    }

    /// Writes layers under a name that is still free.
    fn keep(&mut self, name: &str, layers: Vec<Layer>) -> std::result::Result<String, String> {
        let clean: String = name.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).collect();
        let clean = if clean.trim().is_empty() { "Group".to_owned() } else { clean.trim().to_owned() };
        let names = std::iter::once(clean.clone()).chain((2..).map(|n| format!("{clean} {n}")));
        let name = names.into_iter().find(|n| !self.folder.join(format!("{n}.3so")).exists()).expect("endless");
        let project = Project { name: name.clone(), root: Layer::group("Project", layers), ..Project::default() };
        let data = project::write(&project).map_err(|e| e.0)?;
        std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
        kit::write_file(&self.folder.join(format!("{name}.3so")), &data)?;
        self.list = None;
        Ok(name)
    }
}

/// All layers of a saved group as a single one
fn load(path: &Path) -> std::result::Result<Layer, String> {
    let project = project::read(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.0)?;
    let Kind::Group(mut children) = project.root.kind else { return Err("The file is empty".into()) };
    Ok(match (children.len(), children.pop()) {
        (_, None) => return Err("The file is empty".into()),
        (1, Some(one)) => one,
        (_, Some(last)) => {
            children.push(last);
            Layer::group(&project.name, children)
        }
    })
}

impl LiveryPage {
    /// Keeps the selected layers, with their middle at the origin.
    pub(super) fn keep_group(&mut self) -> std::result::Result<String, String> {
        let (low, high) = self.bounds(true).ok_or("Select layers first.")?;
        let middle = DAffine2::from_translation(-(low + high) / 2.0);
        let root = &self.project.root;
        let mut layers = Vec::new();
        for spot in &self.selected {
            let Some(layer) = at(root, spot) else { continue };
            layers.push(Layer { transform: Transform::from_matrix(middle * above(root, spot) * layer.transform.matrix()), ..layer.clone() });
        }
        let name = if layers.len() == 1 { layers[0].name.clone() } else { "Group".into() };
        self.groups.keep(&name, layers)
    }

    /// Puts a kept group into the middle of the view.
    fn insert_group(&mut self, layer: &Layer) {
        let mut layer = layer.clone();
        let base: Spot = self.section().into_iter().chain([0]).collect();
        let place = above(&self.project.root, &base).inverse() * DAffine2::from_translation(self.center) * layer.transform.matrix();
        layer.transform = Transform::from_matrix(place);
        self.add(layer);
    }

    fn picture_of(&self, ctx: &egui::Context, name: &str, layer: &Layer) -> Option<egui::TextureHandle> {
        const SIZE: usize = 96;
        let (low, high) = self.extent(layer, |_| true)?;
        let half = DVec2::splat((high - low).max_element().max(1.0) * 0.54);
        let middle = (low + high) / 2.0;
        let rgba = sides::view(std::slice::from_ref(layer), &self.library, middle - half, middle + half, [SIZE, SIZE], [0; 4]);
        let image = egui::ColorImage::from_rgba_unmultiplied([SIZE, SIZE], &rgba);
        Some(ctx.load_texture(format!("group-{name}"), image, egui::TextureOptions::LINEAR))
    }

    pub(super) fn group_list(&mut self, ui: &mut Ui, shared: &mut Shared) {
        // One file with its picture at a time, so a long list does not stop the window.
        let next = self.groups.read().iter().position(|s| s.content.is_none());
        if let Some(i) = next {
            let (path, name) = { let s = &self.groups.read()[i]; (s.path.clone(), s.name.clone()) };
            let content = load(&path).map(|layer| { let picture = self.picture_of(ui.ctx(), &name, &layer); (layer, picture) });
            self.groups.read()[i].content = Some(content);
            ui.ctx().request_repaint();
        }
        let count = self.groups.read().len();
        egui::CollapsingHeader::new(format!("My groups ({count})")).default_open(count > 0).show(ui, |ui| {
            let some = !self.selected.is_empty();
            if kit::command(ui, icon::BOOKMARK_SIMPLE, "Keep Selection", "Keeps the selected layers for other projects", some) {
                match self.keep_group() {
                    Ok(name) => shared.status = format!("{name} is kept under My groups."),
                    Err(e) => shared.error(e),
                }
            }
            if count == 0 {
                caption(ui, "Select layers and keep them here to use them again in any project.", 11.0);
            }
            let (mut chosen, mut gone) = (None, None);
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let fit = ((ui.available_width() + 4.0) / 76.0).floor().max(1.0) as usize;
            let list = self.groups.read();
            for row in 0..list.len().div_ceil(fit) {
                ui.horizontal(|ui| for (i, saved) in list.iter().enumerate().skip(row * fit).take(fit) {
                    let (rect, response) = ui.allocate_exact_size(vec2(72.0, 86.0), Sense::click());
                    let p = palette(ui);
                    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    painter.rect_filled(rect, 6.0, if response.hovered() { p.control_hover } else { p.card });
                    if let Some(Ok((_, Some(picture)))) = &saved.content {
                        let place = Rect::from_min_size(rect.min + vec2(6.0, 4.0), vec2(60.0, 60.0));
                        painter.image(picture.id(), place, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    painter.text(rect.center_bottom() - vec2(0.0, 5.0), egui::Align2::CENTER_BOTTOM, &saved.name, egui::FontId::proportional(10.0), p.text);
                    let hint = match &saved.content {
                        Some(Err(e)) => format!("{}: {e}", saved.name),
                        Some(Ok((layer, _))) => format!("{}, {} layers. Right click to delete", saved.name, layer.count()),
                        None => saved.name.clone(),
                    };
                    response.context_menu(|ui| {
                        if theme::menu_item(ui, icon::TRASH, "Delete").clicked() {
                            gone = Some(i);
                            ui.close();
                        }
                    });
                    if response.on_hover_text(hint).clicked() && let Some(Ok((layer, _))) = &saved.content {
                        chosen = Some(layer.clone());
                    }
                });
            }
            if let Some(i) = gone {
                let path = list[i].path.clone();
                match std::fs::remove_file(&path) {
                    Ok(()) => self.groups.list = None,
                    Err(e) => shared.error(e.to_string()),
                }
            }
            if let Some(layer) = chosen {
                self.insert_group(&layer);
            }
        });
        theme::line(ui);
    }

    /// For pictures of the page
    #[cfg(test)]
    pub(super) fn demo_drawing(&mut self) {
        if std::env::var("FORZACREATOR_DEMO").as_deref() != Ok("drawing") {
            return;
        }
        let wave: Vec<DVec2> = (0..7).map(|i| DVec2::new(f64::from(i) * 60.0 - 180.0, if i % 2 == 0 { -40.0 } else { 60.0 })).collect();
        self.insert_filled(Curve::new(&wave, true, 14.0, true, 0.5).layer([210, 40, 40, 255]).unwrap());
        self.keep_group().unwrap();
        self.set_help_lines(&[HelpLine { side: 0, axis: 0, at: -180.0 }, HelpLine { side: 0, axis: 1, at: 60.0 }], "");
        self.editing = self.selected.first().cloned().map(|s| (s, None));
        self.fit = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> LiveryPage {
        let folder = std::env::temp_dir().join(format!("forzacreator-groups-{}", std::process::id()));
        LiveryPage { groups: Groups { folder, list: None }, ..LiveryPage::default() }
    }

    #[test]
    fn points_help_lines_and_groups_are_kept() {
        let mut page = page();
        let points = [DVec2::ZERO, DVec2::new(100.0, 0.0), DVec2::new(100.0, 80.0), DVec2::new(0.0, 80.0)];
        page.insert_filled(Curve::new(&points, false, 1.0, false, 0.1).layer([9, 8, 7, 255]).unwrap());
        page.transform_selected(DAffine2::from_translation(DVec2::new(10.0, 0.0)));
        page.set_help_lines(&[HelpLine { side: 0, axis: 1, at: 25.0 }], "");
        // Through the file and back
        page.project = project::read(&project::write(&page.project).unwrap()).unwrap();
        assert_eq!(page.help_lines(), [HelpLine { side: 0, axis: 1, at: 25.0 }]);
        let mut curve = Curve::of(at(&page.project.root, &[0]).unwrap()).unwrap();
        assert_eq!(curve.points.len(), 4);
        // A moved point changes the shapes and nothing else.
        let far = curve.points.iter().position(|p| p.distance(points[2]) < 1e-6).unwrap();
        curve.points[far] = DVec2::new(150.0, 120.0);
        assert!(page.redraw_curve(&vec![0], &curve, ""));
        let (low, high) = page.bounds(false).unwrap();
        assert!(low.distance(DVec2::new(10.0, 0.0)) < 0.5 && high.distance(DVec2::new(160.0, 120.0)) < 0.5, "{low} {high}");
        assert_eq!(color_of(&page.project.root), Some([9, 8, 7, 255]));
        assert_eq!(page.on_help_lines(DVec2::new(3.0, 28.0)), DVec2::new(3.0, 25.0));

        page.selected = BTreeSet::from([vec![0]]);
        let name = page.keep_group().unwrap();
        assert_ne!(page.keep_group().unwrap(), name);
        assert_eq!(page.groups.read().len(), 2);
        let layer = load(&page.groups.read()[0].path.clone()).unwrap();
        page.center = DVec2::new(1000.0, 500.0);
        page.insert_group(&layer);
        let (low, high) = page.bounds(true).unwrap();
        assert!(((low + high) / 2.0).distance(page.center) < 0.5);
        assert!(Curve::of(at(&page.project.root, &[1]).unwrap()).is_some());
        std::fs::remove_dir_all(&page.groups.folder).unwrap();
    }

    #[test]
    fn a_net_has_every_edge_once() {
        let [a, b, c, d] = [DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y];
        let found = edges(&[[a, b, c], [a, c, d]]);
        assert_eq!((found.len(), found.iter().filter(|e| e.1).count()), (5, 4));
    }
}
