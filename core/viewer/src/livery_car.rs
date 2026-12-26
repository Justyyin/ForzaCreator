//! The livery on a car, next to the drawing area of the Livery page.
//! This file is under the GNU Affero General Public License 3.0, see core/livery/LICENSE.

use crate::{
    app::Shared,
    kit::{self, Job},
    loader::{self, Loaded},
    stage::{DECAL, Stage},
    theme::{self, Kind as Style, caption, palette},
    view::SCENES,
};
use eframe::egui::{self, Color32, Rect, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{carbin::Kit, glam::Vec2, material::Look, model::Mesh, texture::Image};
use forzacreator_livery::{
    Layer,
    shapes::Library,
    sides::{Anchors, BODY, COUNT, Mask, Part, Piece, Sides},
};
use glam::{DVec2, DVec3};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

const SIZE: [usize; 2] = [2048, 1024];

/// What a car needs to wear liveries
struct Fitted {
    loaded: Loaded,
    sides: Sides,
    /// The car on the drawing area of each side
    outlines: Vec<Vec<[DVec2; 3]>>,
    kits: Vec<(usize, Kit, Vec<String>)>,
}

#[derive(Default)]
pub struct CarPreview {
    pub shown: bool,
    stage: Stage,
    loading: Option<Job<Result<Fitted, String>>>,
    title: String,
    file: Option<PathBuf>,
    /// Parts with several versions, and the chosen ones
    kits: Vec<(usize, Kit, Vec<String>)>,
    chosen: BTreeMap<usize, usize>,
    /// Another number for every car and body kit
    pub fitted: u64,
    sides: Option<Arc<Sides>>,
    outlines: Vec<Vec<[DVec2; 3]>>,
    paint: [u8; 3],
    /// A click on the car puts the chosen layers there.
    pub placing: bool,
    /// Side and place of the last click
    pub clicked: Option<(usize, DVec2)>,
    /// Layers of the pictures on the car
    painted: Vec<Option<Vec<Layer>>>,
    painting: Option<Job<Vec<(usize, Image)>>>,
    revision: u64,
}

impl CarPreview {
    pub fn new() -> Self {
        let mut preview = Self { paint: [196, 198, 202], ..Self::default() };
        preview.stage.options.choose_scene(0);
        preview
    }

    pub fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.shown = true;
        if self.file.as_ref() != Some(&path) {
            self.chosen.clear();
        }
        self.title = kit::file_name(&path);
        self.file = Some(path.clone());
        let chosen = self.chosen.clone();
        self.loading = Some(Job::start(ctx, move || {
            let mut loaded = loader::load(&path, &|_| {}).map_err(|e| e.to_string())?;
            loaded.scene.wear(&chosen);
            fit(loaded)
        }));
    }

    /// Menu with the versions of all parts of the body
    fn body_kits(&mut self, ui: &mut Ui) {
        if self.kits.is_empty() {
            return;
        }
        let mut picked = None;
        ui.menu_button(format!("{}  Body kit", icon::WRENCH), |ui| {
            ui.set_min_width(300.0);
            for (number, kit, names) in &self.kits {
                let stock = kit.options.iter().position(|o| o.stock).unwrap_or(0);
                let now = self.chosen.get(number).copied().unwrap_or(stock);
                kit::row(ui, 110.0, kit.part, |ui| {
                    egui::ComboBox::from_id_salt(("kit", *number)).width(190.0).selected_text(names.get(now).map_or("", |n| n)).show_ui(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            if ui.selectable_label(i == now, name).clicked() && i != now {
                                picked = Some((*number, i));
                            }
                        }
                    });
                });
            }
        });
        if let Some((number, option)) = picked {
            self.chosen.insert(number, option);
            if let Some(file) = self.file.clone() {
                self.open(ui.ctx(), file);
            }
        }
    }

    pub fn set_paint(&mut self, color: [u8; 3]) {
        if self.paint != color {
            self.paint = color;
            self.painted = vec![None; COUNT];
        }
    }

    pub fn is(&self, path: &std::path::Path) -> bool {
        self.file.as_deref() == Some(path)
    }

    pub fn has_car(&self) -> bool {
        self.sides.is_some()
    }

    /// The car on the drawing area of a side
    pub fn outline(&self, side: usize) -> &[[DVec2; 3]] {
        self.outlines.get(side).map_or(&[], |o| o)
    }

    /// Takes over what has been finished in the background. Returns a message for the user.
    fn receive(&mut self) -> Result<Option<&'static str>, String> {
        let mut message = None;
        if let Some(result) = self.loading.as_ref().and_then(Job::poll) {
            self.loading = None;
            let fitted = result.and_then(|r| r)?;
            if !fitted.sides.exact {
                message = Some("This car has no folder LiveryMasks. The sides are only placed roughly.");
            }
            self.outlines = fitted.outlines;
            self.kits = fitted.kits;
            self.fitted += 1;
            self.sides = Some(Arc::new(fitted.sides));
            self.painted = vec![None; COUNT];
            self.painting = None;
            self.stage.show_loaded(fitted.loaded);
        }
        if let Some(result) = self.painting.as_ref().and_then(Job::poll) {
            self.painting = None;
            for (side, image) in result? {
                self.stage.set_picture(&picture_name(side), image);
            }
        }
        Ok(message)
    }

    /// Draws the sides that have changed, in the background.
    fn update(&mut self, ctx: &egui::Context, layers: &dyn Fn(usize) -> Vec<Layer>, revision: u64, library: &Arc<Library>) {
        let Some(sides) = self.sides.clone().filter(|_| self.painting.is_none()) else { return };
        if self.revision == revision && self.painted.iter().all(Option::is_some) {
            return;
        }
        self.revision = revision;
        let mut work = Vec::new();
        for side in 0..COUNT {
            let new = layers(side);
            if self.painted[side].as_ref() != Some(&new) {
                self.painted[side] = Some(new.clone());
                if !self.outline(side).is_empty() {
                    work.push((side, new));
                }
            }
        }
        if work.is_empty() {
            return;
        }
        let (library, paint) = (library.clone(), self.paint);
        self.painting = Some(Job::start(ctx, move || paint_sides(&sides, &work, &library, paint)));
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared, layers: &dyn Fn(usize) -> Vec<Layer>, revision: u64, library: &Arc<Library>) {
        match self.receive() {
            Ok(message) => shared.status = message.map_or_else(|| std::mem::take(&mut shared.status), str::to_owned),
            Err(e) => shared.error(e),
        }
        self.update(ui.ctx(), layers, revision, library);
        ui.horizontal(|ui| {
            if theme::button(ui, icon::CAR, "Open car", Style::Standard).on_hover_text("Car ZIP, unpacked folder, modelbin or OBJ").clicked()
                && let Some(path) = kit::pick("Cars", &["zip", "modelbin", "carbin", "obj", "fbx", "glb", "gltf"])
            {
                self.open(ui.ctx(), path);
            }
            if theme::button(ui, icon::FOLDER_OPEN, "", Style::Ghost).on_hover_text("Unpacked car folder").clicked()
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.open(ui.ctx(), path);
            }
            ui.label("Paint");
            if ui.color_edit_button_srgb(&mut self.paint).changed() {
                self.painted = vec![None; COUNT];
            }
            let options = &mut self.stage.options;
            options.paint = self.paint.map(|c| f32::from(c) / 255.0);
            egui::ComboBox::from_id_salt("livery-scene").width(120.0).selected_text(if options.scene.is_empty() { "Plain" } else { options.scene }).show_ui(ui, |ui| {
                for (i, scene) in SCENES.iter().enumerate() {
                    if ui.selectable_label(options.scene == scene.0, scene.0).clicked() {
                        options.choose_scene(i);
                    }
                }
            });
            self.body_kits(ui);
            let look = if self.placing { Style::Accent } else { Style::Ghost };
            if self.has_car() && theme::button(ui, icon::HAND_POINTING, "Place", look).on_hover_text("Click on the car to put the chosen layer or picture there").clicked() {
                self.placing = !self.placing;
            }
            if theme::button(ui, icon::CORNERS_OUT, "", Style::Ghost).on_hover_text("Show the whole car").clicked() {
                self.stage.frame_all();
            }
            if self.painting.is_some() {
                ui.add(egui::Spinner::new().size(16.0));
            }
            caption(ui, &self.title, 12.0);
        });
        let rect = ui.available_rect_before_wrap();
        if self.has_car() {
            let response = self.stage.show(ui, rect, shared.gpu.as_ref());
            if self.placing && let Some(response) = response {
                let at = response.interact_pointer_pos().filter(|_| response.clicked());
                self.clicked = at.and_then(|p| self.under(crate::car_stage::plane(rect, p), rect.width() / rect.height()));
                response.on_hover_cursor(egui::CursorIcon::Crosshair);
            }
            return;
        }
        ui.painter().rect_filled(rect, 10.0, Color32::from_rgb(0x12, 0x12, 0x15));
        if self.loading.is_some() {
            ui.put(Rect::from_center_size(rect.center(), vec2(36.0, 36.0)), egui::Spinner::new().size(36.0));
        } else {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Open a car to see the livery on it", egui::FontId::proportional(14.0), palette(ui).secondary);
        }
    }

    /// The side and its place that is seen at a point of the picture
    pub fn under(&self, point: Vec2, aspect: f32) -> Option<(usize, DVec2)> {
        let (view, sides) = (self.stage.view.as_ref()?, self.sides.as_ref()?);
        let (id, corners, share) = view.pick_triangle(point, aspect)?;
        let model = view.loaded.scene.instances[id.0].model;
        let name = view.loaded.looks[model].get(id.1)?.diffuse_texture.as_ref()?;
        let side = (0..COUNT).find(|s| picture_name(*s) == *name)?;
        let uvs = view.loaded.scene.models[model].model.meshes[id.1].uvs.first()?;
        let uv = (0..3).map(|i| uvs[corners[i] as usize] * share[i]).sum::<Vec2>();
        Some((side, sides.to_layers(side, uv.as_dvec2())))
    }

    /// For pictures: waits for the car and its livery.
    #[cfg(test)]
    pub fn finish(&mut self, ctx: &egui::Context, layers: &dyn Fn(usize) -> Vec<Layer>, library: &Arc<Library>) {
        for _ in 0..3000 {
            self.receive().unwrap();
            self.update(ctx, layers, self.revision, library);
            if self.loading.is_none() && self.painting.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

fn is_glass(side: usize) -> bool {
    side >= 6
}

/// Glass only shows what is drawn on it. The other sides carry the paint of the car as well.
fn picture_name(side: usize) -> String {
    format!("{}livery {side}", if is_glass(side) { DECAL } else { "" })
}

fn paint_sides(sides: &Sides, work: &[(usize, Vec<Layer>)], library: &Library, paint: [u8; 3]) -> Vec<(usize, Image)> {
    std::thread::scope(|scope| {
        let jobs: Vec<_> = work
            .iter()
            .map(|(side, layers)| {
                scope.spawn(move || {
                    let rgba = sides.picture(*side, layers, library, SIZE, (!is_glass(*side)).then_some(paint));
                    (*side, Image { width: SIZE[0] as u32, height: SIZE[1] as u32, rgba })
                })
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    })
}

/// Sides a part shows and sides it helps to measure
fn sides_of(mesh: &Mesh, look: &Look, model: &str, part: &str) -> (u16, u16) {
    let name = mesh.name.to_ascii_lowercase();
    let model = model.to_ascii_lowercase();
    if look.car_paint {
        if ["wheel", "caliper", "rotor"].iter().any(|w| model.contains(w)) {
            return (0, 0);
        }
        if !name.contains("mirror") && (name.contains("spoiler") || name.contains("wing")) {
            return (1 << 5, 1 << 5);
        }
        if name.starts_with("trunk") {
            return (0b110, 0b110);
        }
        let measure = match part {
            "FrontBumper" => 0b1_1001,
            "RearBumper" => 0b1_1010,
            "Hood" => 0b100,
            "SideSkirts" => 0b1_1000,
            _ => BODY,
        };
        return (BODY, measure);
    }
    let window = [("glassf_", 6), ("glassr_", 7), ("glasstop_", 8), ("glassroof_", 8), ("glasslf_", 9), ("glasslr_", 9), ("glassrf_", 10), ("glassrr_", 10)];
    let side = window.iter().find(|w| look.transparent && !name.contains("int") && name.starts_with(w.0));
    side.map_or((0, 0), |w| (1 << w.1, 1 << w.1))
}

/// Places on the livery fill one picture; a mere copy of the first layout is none.
fn on_livery(places: &[Vec2], first: &[Vec2]) -> bool {
    places != first && places.iter().all(|p| p.min_element() > -0.25 && p.max_element() < 1.25)
}

/// Kits with more than one version and at least one painted part, with names for the versions
fn body(loaded: &Loaded) -> Vec<(usize, Kit, Vec<String>)> {
    let scene = &loaded.scene;
    let model = |entry: usize| scene.instances.iter().find(|i| i.entry == Some(entry)).map(|i| i.model);
    let painted = |entry: &usize| model(*entry).is_some_and(|m| loaded.looks[m].iter().any(|l| l.car_paint));
    let kits = scene.kits().iter().enumerate().filter(|(_, k)| k.options.len() > 1 && k.options.iter().flat_map(|o| &o.models).any(painted));
    kits.map(|(i, kit)| {
        let names = kit.options.iter().enumerate().map(|(n, option)| {
            let file = option.models.iter().find(|e| painted(e)).and_then(|e| model(*e)).map(|m| {
                let path = &scene.models[m].path;
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
                name.rsplit_once('.').map_or(name, |s| s.0).to_owned()
            });
            let title = if option.stock { "Stock".to_owned() } else { format!("Upgrade {}", n + 1) };
            file.map_or_else(|| format!("{title} (no own part)"), |f| format!("{title} ({f})"))
        });
        (i, kit.clone(), names.collect())
    }).collect()
}

/// Finds out which triangles of the car show which side, and gives them the pictures of the livery.
fn fit(mut loaded: Loaded) -> Result<Fitted, String> {
    let kits = body(&loaded);
    let scene = &loaded.scene;
    let factory = || scene.instances.iter().filter(|i| i.stock && !i.helper);
    let usable = |mesh: &Mesh, lod| mesh.in_lod(lod) && !mesh.shadow && !mesh.is_proxy();
    let lod = (0..6).find(|lod| factory().any(|i| scene.models[i.model].model.meshes.iter().any(|m| usable(m, *lod)))).unwrap_or(0);

    struct Found {
        mesh: (usize, usize),
        positions: Vec<DVec3>,
        normals: Vec<DVec3>,
        sides: (u16, u16),
        places: Option<Vec<DVec2>>,
    }
    let mut found: Vec<Found> = Vec::new();
    for instance in factory() {
        let model = &scene.models[instance.model];
        for (i, mesh) in model.model.meshes.iter().enumerate().filter(|(_, m)| usable(m, lod)) {
            let sides = sides_of(mesh, &loaded.looks[instance.model][i], &model.path, instance.part);
            let id = (instance.model, i);
            if sides.0 == 0 || found.iter().any(|f| f.mesh == id) {
                continue;
            }
            // Seats and other parts of a mod may wear the paint without having a place on the livery.
            if sides.0 & BODY != 0 && mesh.uvs.get(3).is_some_and(|uv| !uv.is_empty() && !on_livery(uv, &mesh.uvs[0])) {
                continue;
            }
            let places = mesh.uvs.get(3).filter(|uv| sides.0 & BODY != 0 && uv.len() == mesh.positions.len());
            found.push(Found {
                mesh: id,
                positions: mesh.positions.iter().map(|p| instance.transform.transform_point3(*p).as_dvec3()).collect(),
                normals: mesh.normals.iter().map(|n| instance.transform.transform_vector3(*n).normalize_or_zero().as_dvec3()).collect(),
                sides: if places.is_some() { (BODY | 1 << 5, sides.1) } else { sides },
                places: places.map(|uv| uv.iter().map(|p| p.as_dvec2()).collect()),
            });
        }
    }
    if found.is_empty() {
        return Err("The file has no part with car paint. Liveries need the body of a car.".into());
    }
    let parts: Vec<Part> = found
        .iter()
        .map(|f| Part {
            positions: &f.positions,
            normals: &f.normals,
            indices: &scene.models[f.mesh.0].model.meshes[f.mesh.1].indices,
            sides: f.sides.0,
            measure: f.sides.1,
            places: f.places.clone(),
        })
        .collect();

    let sides = match scene.livery_masks() {
        Some(file) => {
            let file = file.map_err(|e| e.to_string())?;
            let attribute = |side: &str, name: &str| {
                let mut value = None;
                file.walk(&mut |node| {
                    if value.is_none() && node.name.eq_ignore_ascii_case(side) {
                        value = node.attribute_any_case(name).map(str::to_owned);
                    }
                });
                value
            };
            let mask = |name: &str| {
                let image = scene.load_texture(&format!("LiveryMasks/{name}.swatchbin")).and_then(|t| t.decode()).ok()?;
                let coverage = image.rgba.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
                Some(Mask { width: image.width as usize, height: image.height as usize, coverage })
            };
            Sides::read(attribute, mask)
        }
        None => Sides::guess(&parts),
    };
    let locator = |name: &str| scene.extras.locators.iter().find(|l| l.0.eq_ignore_ascii_case(name)).map(|l| f64::from(l.1.w_axis.z));
    let axles: Vec<f64> = ["LF", "LR", "RF", "RR"].iter().filter_map(|w| locator(&format!("carLocator_wheel{w}"))).collect();
    let (back, front) = (axles.iter().copied().fold(f64::INFINITY, f64::min), axles.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    let anchors = Anchors {
        middle_of_axles: (axles.len() >= 2 && front - back >= 0.5).then_some((front + back) / 2.0),
        bumpers: locator("carLocator_bumperR").zip(locator("carLocator_bumperF")),
    };
    let placed = sides.place(&parts, &anchors);
    let mut outlines = vec![Vec::new(); COUNT];
    for piece in placed.iter().flatten() {
        outlines[piece.side].push(sides.on_layers(piece));
    }
    let ids: Vec<(usize, usize)> = found.iter().map(|f| f.mesh).collect();
    for ((model, mesh), pieces) in ids.into_iter().zip(&placed) {
        dress(&mut loaded, model, mesh, pieces);
    }
    // Until the livery is drawn the car shows its paint.
    Ok(Fitted { loaded, sides, outlines, kits })
}

/// Moves the triangles that show a side into parts of their own, which wear its picture.
fn dress(loaded: &mut Loaded, model: usize, mesh: usize, pieces: &[Piece]) {
    let meshes = &mut loaded.scene.models[model].model.meshes;
    let source = meshes[mesh].clone();
    let glass = pieces.iter().any(|p| is_glass(p.side));
    if !glass {
        let mut used: Vec<[u32; 3]> = pieces.iter().map(|p| p.corners).collect();
        used.sort_unstable();
        let rest = source.indices.as_chunks::<3>().0.iter().filter(|t| used.binary_search(t).is_err());
        meshes[mesh].indices = rest.flatten().copied().collect();
    }
    for side in 0..COUNT {
        let own: Vec<&Piece> = pieces.iter().filter(|p| p.side == side).collect();
        if own.is_empty() {
            continue;
        }
        let corners = || own.iter().flat_map(|p| p.corners.map(|v| v as usize));
        // On glass the drawing lies a little above the window.
        let lift = if glass { 0.002 } else { 0.0 };
        let part = Mesh {
            number: meshes.len(),
            name: format!("{} livery", source.name),
            positions: corners().map(|v| source.positions[v] + source.normals[v] * lift).collect(),
            normals: corners().map(|v| source.normals[v]).collect(),
            damaged: None,
            uvs: vec![own.iter().flat_map(|p| p.places.map(|v| Vec2::new(v.x as f32, v.y as f32))).collect()],
            colors: None,
            indices: (0..own.len() as u32 * 3).collect(),
            transparent: false,
            ..source.clone()
        };
        meshes.push(part);
        let look = Look { transparent: false, alpha: 1.0, car_paint: true, diffuse_texture: Some(picture_name(side)), color: None, maps: Default::default(), ..loaded.looks[model][mesh].clone() };
        loaded.looks[model].push(look);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forzacreator_formats::{geometry::Geometry, glam::Vec3, scene::Scene};
    use std::path::Path;

    #[test]
    fn triangles_move_to_their_side() {
        let body = Geometry {
            bone: None,
            name: "body".into(),
            material: "carpaint".into(),
            positions: vec![
                Vec3::new(-1.0, 0.0, -2.0), Vec3::new(-1.0, 1.0, -2.0), Vec3::new(-1.0, 0.0, 2.0),
                Vec3::new(1.0, 0.0, -2.0), Vec3::new(1.0, 1.0, -2.0), Vec3::new(1.0, 0.0, 2.0),
                Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0),
            ],
            normals: [Vec3::NEG_X, Vec3::X, Vec3::NEG_Y].iter().flat_map(|n| [*n; 3]).collect(),
            uvs: Vec::new(),
            tangents: Vec::new(),
            tangent_sets: Vec::new(),
            colors: None,
            indices: (0..9).collect(),
        };
        let load = |body: Geometry| {
            let scene = Scene::from_objects("", vec![body], Path::new(""));
            let looks = vec![scene.models[0].model.meshes.iter().map(|m| scene.look(0, m)).collect()];
            Loaded { scene, looks, textures: Default::default(), warnings: Vec::new(), own: Default::default(), shade: Default::default(), damaged: false }
        };
        let fitted = fit(load(body.clone())).unwrap();
        let meshes = &fitted.loaded.scene.models[0].model.meshes;
        // The underside keeps the paint, left and right get their pictures.
        assert_eq!(meshes.iter().map(|m| m.indices.len()).collect::<Vec<_>>(), [3, 3, 3]);
        let looks: Vec<_> = fitted.loaded.looks[0].iter().map(|l| l.diffuse_texture.as_deref()).collect();
        assert_eq!(looks, [None, Some("livery 3"), Some("livery 4")]);
        assert_eq!(fitted.outlines.iter().map(Vec::len).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0]);
        assert!(!fitted.sides.exact);
        assert!(fit(load(Geometry { material: "rubber".into(), ..body })).is_err());
    }
}
