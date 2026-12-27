//! What is visible in the 3D view and how it is drawn. Shared by the window, OBJ export and picture output.

use crate::{
    camera::Camera,
    edit::{Edits, Originals},
    kit::History,
    loader::Loaded,
    render::{Draw, Lamp, LineVertex, Renderer, Scenery, Shading, Studio},
};
use torqsmith_formats::{
    glam::{Mat4, Quat, Vec2, Vec3, Vec4},
    material::{Finish, Look, Maps},
    lamps,
    model::{Bone, Mesh, normal_matrix},
    neon::{Colors, Neon},
    obj,
    physics::{Definition, Shape},
    scene::placed_bounds,
    uv,
};
use std::collections::{HashMap, HashSet};

/// A mesh of a placed model: index of the instance and of the mesh in its model.
pub type MeshId = (usize, usize);

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub lod: u8,
    pub shadows: bool,
    /// Also show upgrade parts, not only the factory state.
    pub upgrades: bool,
    /// Also show helper models that are not part of the car.
    pub helpers: bool,
    /// Lines without a ground
    pub grid: bool,
    pub wireframe: bool,
    pub normals: bool,
    /// Colors the parts by their layout for rain, dirt and snow
    pub from_above: bool,
    /// Shows moved parts where the file has them
    pub before: bool,
    pub pivots: bool,
    pub boxes: bool,
    pub lights: bool,
    pub locators: bool,
    pub physics: bool,
    pub skeleton: bool,
    /// One color for everything instead of materials and textures.
    pub single_color: bool,
    /// Shows carbon, leather, metal and fabric as such
    pub structure: bool,
    /// How the brake discs are drawn, see [`DISCS`]
    pub disc: u8,
    pub color: [f32; 3],
    pub paint: [f32; 3],
    pub opacity: f32,
    pub tires: bool,
    /// Shows the discs with blurred spokes, as the game does while the car drives
    pub blurred_rims: bool,
    pub scene_light: bool,
    pub fully_lit: bool,
    /// Degrees, horizontal and vertical
    pub light: [f32; 2],
    pub background: [u8; 3],
    pub shading: Shading,
    /// Name in [`SCENES`], or empty for a background in one color
    pub scene: &'static str,
    pub ground: bool,
    pub reflection: f32,
    pub shadow: f32,
    /// Soft shadows in corners and gaps
    pub contact: f32,
    /// Draws larger than shown, for smooth edges
    pub fine: bool,
    pub surroundings: Surroundings,
    /// Fog, rain and snow, 0 to 1
    pub weather: [f32; 3],
    /// Snow that lies on the ground, 0 to 1
    pub snow: f32,
    /// Seconds, for falling rain and snow
    pub time: f32,
    /// Exposure, contrast, saturation, vignette
    pub post: [f32; 4],
    pub outline: bool,
    pub fill: bool,
    pub glass: bool,
    /// Shows only one half of the model
    pub cut: bool,
    /// Light of the placed lamps
    pub glow: bool,
}

/// Surroundings the user can change. Colors as they are shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surroundings {
    pub sky: [f32; 3],
    pub horizon: [f32; 3],
    pub ground: [f32; 3],
    pub sun: [f32; 3],
    pub sun_strength: f32,
    /// Long lamps above the car
    pub lamps: f32,
    pub lines: [f32; 3],
    pub show_lines: bool,
    /// Hills, frosted trees and mountains at the horizon
    pub landscape: bool,
    /// Direction of the light in degrees
    pub light: [f32; 2],
}

type Rgb = [u8; 3];
const fn scene(sky: Rgb, horizon: Rgb, ground: Rgb, lines: Rgb, sun: Rgb, strength: [f32; 2], light: [f32; 2]) -> Surroundings {
    const fn color(c: Rgb) -> [f32; 3] {
        [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
    }
    Surroundings {
        sky: color(sky),
        horizon: color(horizon),
        ground: color(ground),
        sun: color(sun),
        sun_strength: strength[0],
        lamps: strength[1],
        lines: color(lines),
        show_lines: false,
        landscape: false,
        light,
    }
}

/// The first two follow the pictures of the original viewer, measured color by color.
pub const SCENES: [(&str, Surroundings); 8] = [
    (
        "Dark",
        Surroundings {
            show_lines: true,
            ..scene([31, 31, 31], [31, 31, 31], [44, 44, 45], [30, 30, 31], [255, 252, 248], [1.7, 0.5], [318.0, 52.0])
        },
    ),
    ("Sunset", scene([41, 38, 52], [109, 75, 57], [38, 33, 34], [28, 24, 25], [255, 190, 128], [1.5, 0.0], [54.0, 36.0])),
    ("Day", scene([98, 140, 188], [196, 210, 222], [126, 128, 130], [104, 106, 108], [255, 249, 236], [2.4, 0.0], [320.0, 48.0])),
    ("Overcast", scene([128, 134, 142], [168, 172, 176], [98, 100, 103], [80, 82, 85], [235, 240, 250], [0.8, 0.0], [330.0, 65.0])),
    ("Night", scene([8, 10, 17], [26, 30, 43], [19, 20, 25], [12, 13, 17], [170, 190, 255], [0.9, 0.4], [20.0, 42.0])),
    ("Studio", scene([58, 58, 62], [112, 113, 118], [70, 70, 74], [54, 54, 57], [255, 252, 246], [1.6, 1.4], [315.0, 50.0])),
    (
        "Winter",
        Surroundings {
            landscape: true,
            ..scene([92, 150, 214], [190, 212, 232], [96, 92, 88], [80, 78, 76], [255, 244, 226], [2.5, 0.0], [300.0, 27.0])
        },
    ),
    (
        "Dark Studio",
        Surroundings {
            show_lines: true,
            ..scene([17, 17, 21], [15, 15, 18], [19, 19, 22], [33, 33, 37], [235, 238, 255], [1.5, 0.35], [318.0, 58.0])
        },
    ),
];

impl Options {
    /// Size of the picture to draw for a place of this size on the screen
    pub fn pixels(&self, shown: [u32; 2]) -> [u32; 2] {
        const MOST: f32 = 9.0e6;
        let area = (shown[0] as f32 * shown[1] as f32).max(1.0);
        let more = if self.fine { (MOST / area).sqrt().clamp(1.0, 2.0) } else { 1.0 };
        shown.map(|s| (s as f32 * more).round() as u32)
    }

    pub fn choose_scene(&mut self, index: usize) {
        // Snow belongs to the winter scene, but can be added to every other one.
        let was_winter = std::mem::replace(&mut self.scene, SCENES[index].0) == "Winter";
        self.surroundings = SCENES[index].1;
        if self.scene == "Winter" {
            self.snow = 1.0;
        } else if was_winter {
            self.snow = 0.0;
        }
        self.light = self.surroundings.light;
    }

    fn studio(&self, ground_height: f32) -> Option<Studio> {
        let s = &self.surroundings;
        (!self.scene.is_empty()).then(|| Studio {
            sky: s.sky,
            horizon: s.horizon,
            ground: s.ground,
            sun: s.sun,
            sun_strength: s.sun_strength,
            lamps: s.lamps,
            show_ground: self.ground,
            ground_height,
            reflection: self.reflection,
            shadow: self.shadow,
            post: self.post,
            weather: [self.weather[0], self.weather[1], self.weather[2], self.time],
            snow: self.snow,
            landscape: s.landscape,
            contact: self.contact,
            grid: [s.lines[0], s.lines[1], s.lines[2], if s.show_lines { 1.0 } else { 0.0 }],
        })
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            lod: 0,
            shadows: false,
            upgrades: false,
            helpers: false,
            grid: true,
            wireframe: false,
            normals: false,
            from_above: false,
            before: false,
            pivots: false,
            boxes: false,
            lights: false,
            locators: false,
            physics: false,
            skeleton: false,
            single_color: false,
            structure: true,
            disc: 0,
            color: [0.5; 3],
            paint: [0.62, 0.05, 0.07],
            opacity: 1.0,
            tires: true,
            blurred_rims: false,
            scene_light: true,
            fully_lit: false,
            light: SCENES[0].1.light,
            background: [0x3A; 3],
            shading: Shading::Rendered,
            scene: SCENES[0].0,
            ground: true,
            reflection: 0.7,
            contact: 1.0,
            fine: true,
            shadow: 0.85,
            surroundings: SCENES[0].1,
            weather: [0.0; 3],
            snow: 0.0,
            time: 0.0,
            post: [1.0, 1.0, 1.0, 0.0],
            outline: true,
            fill: false,
            glass: true,
            cut: false,
            glow: true,
        }
    }
}

pub struct View {
    /// Another number for every opened file and every change of its meshes
    pub id: usize,
    pub loaded: Loaded,
    pub options: Options,
    pub camera: Camera,
    /// Switched off by the user in the tree.
    pub hidden: HashSet<MeshId>,
    pub selected: Option<MeshId>,
    /// Chosen light or locator, while no part is selected
    pub mark: Option<crate::edit::Target>,
    /// The whole model of the selected mesh counts as selected.
    pub whole_model: bool,
    /// Changes that are not saved yet
    pub edits: Edits,
    pub(crate) originals: Originals,
    /// Texture layouts or materials changed: the graphics card needs them again
    pub reshaped: bool,
    /// New colors for lamps of the car, by group
    pub own_colors: std::collections::BTreeMap<usize, Vec3>,
    /// Lights placed by the user
    pub neon: Vec<Neon>,
    /// Lights the user adds to lamp models
    pub lamp_sets: Vec<lamps::Set>,
    /// Lamps of a page of its own
    pub more_lamps: Vec<Lamp>,
    /// Hides all placed lights.
    pub quiet: bool,
    /// Shows a single placed model.
    pub only: Option<usize>,
    /// Lines of a page of its own
    pub marks: Vec<LineVertex>,
    /// Parts an animation has moved, in the space of their model
    pub moved: HashMap<MeshId, Mat4>,
    /// Bones as the animation has them: place and parent
    pub posed: Vec<(Vec3, Option<Vec3>)>,
    /// Exploded view: how far the parts move apart
    pub explode: f32,
    pub history: History<Edits>,
    /// Paint of the factory, by its place in the list of the car
    pub factory: Option<usize>,
}

pub fn next_id() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl View {
    pub fn new(loaded: Loaded, options: Options) -> Self {
        let (edits, history) = (Edits::default(), History::new(&Edits::default()));
        let mut view = Self {
            id: next_id(),
            loaded,
            options,
            camera: Camera::default(),
            hidden: HashSet::new(),
            selected: None,
            mark: None,
            whole_model: false,
            edits,
            originals: Originals::default(),
            reshaped: false,
            own_colors: Default::default(),
            neon: Vec::new(),
            lamp_sets: Vec::new(), more_lamps: Vec::new(),
            quiet: false,
            only: None,
            marks: Vec::new(),
            moved: HashMap::new(),
            posed: Vec::new(),
            explode: 0.0,
            history,
            factory: None,
        };
        // Some files only have lower levels of detail.
        view.options.lod = (0..6).find(|&lod| view.has_lod(lod)).unwrap_or(0);
        view
    }

    pub fn mesh(&self, (instance, mesh): MeshId) -> &Mesh {
        &self.loaded.scene.models[self.loaded.scene.instances[instance].model].model.meshes[mesh]
    }

    /// Meshes that the current options allow, whether switched on or not.
    pub fn listed(&self) -> impl Iterator<Item = MeshId> {
        let scene = &self.loaded.scene;
        scene.instances.iter().enumerate().filter(|(_, i)| self.instance_listed(i)).flat_map(move |(n, instance)| {
            let meshes = &scene.models[instance.model].model.meshes;
            meshes.iter().enumerate().filter(|(_, m)| self.mesh_listed(m)).map(move |(i, _)| (n, i))
        })
    }

    fn instance_listed(&self, instance: &torqsmith_formats::scene::Instance) -> bool {
        (instance.wheel.is_none() || self.options.tires) && (instance.stock || self.options.upgrades) && (!instance.helper || self.options.helpers)
    }

    fn mesh_listed(&self, mesh: &Mesh) -> bool {
        mesh.in_lod(self.options.lod)
            && (!mesh.shadow || self.options.shadows)
            && (!mesh.is_proxy() || self.options.helpers)
    }

    /// Whether the mesh belongs into the picture right now; the selected one always does.
    fn drawn(&self, id: MeshId) -> bool {
        self.is_selected(id) || (self.options.blurred_rims || !self.mesh(id).is_blur()) && !self.is_blank(id)
    }

    /// A logo or sticker whose picture is missing. Without its outline it would only be a plain patch.
    fn is_blank(&self, (instance, mesh): MeshId) -> bool {
        let model = self.loaded.scene.instances[instance].model;
        let look = &self.loaded.looks[model][mesh];
        let there = |t: &Option<String>| t.as_ref().is_some_and(|t| self.loaded.textures.contains_key(&t.to_lowercase()));
        let flat = self.mesh((instance, mesh)).indices.len() <= 12;
        look.maps.alpha.is_some() && !there(&look.maps.alpha) && !there(&look.diffuse_texture) && look.finish != Finish::Screw && (look.badge || flat)
    }

    /// Pictures of logos and stickers that only the game has: part, material, texture and whether it is a mask.
    pub fn missing_logos(&self) -> Vec<(MeshId, String, String, bool)> {
        let scene = &self.loaded.scene;
        let mut list: Vec<(MeshId, String, String, bool)> = Vec::new();
        for (i, instance) in scene.instances.iter().enumerate().filter(|(_, i)| !i.helper) {
            for (k, mesh) in scene.models[instance.model].model.meshes.iter().enumerate().filter(|(_, m)| m.in_lod(0) && !m.shadow) {
                let look = &self.loaded.looks[instance.model][k];
                // The color picture is enough; its transparency is the outline.
                let (texture, mask) = match (&look.diffuse_texture, &look.maps.alpha) {
                    _ if !look.badge => continue,
                    (Some(color), _) => (color.to_lowercase(), false),
                    (None, Some(alpha)) => (alpha.to_lowercase(), true),
                    _ => continue,
                };
                let missing = self.loaded.own.contains(&texture) || !self.loaded.textures.contains_key(&texture);
                if missing && list.iter().all(|l| l.2 != texture) {
                    list.push(((i, k), mesh.material_name.clone(), texture, mask));
                }
            }
        }
        list
    }

    /// The wheels of the car with a name, as they stand
    pub fn wheels(&self) -> Vec<(usize, &'static str)> {
        let scene = &self.loaded.scene;
        let tires = scene.instances.iter().filter(|i| i.stock || self.options.upgrades).filter_map(|i| i.wheel);
        let mut list: Vec<(usize, Vec3)> = tires.map(|w| (w, scene.instances[w].base.w_axis.truncate())).collect();
        let middle = list.iter().map(|w| w.1.z).sum::<f32>() / list.len().max(1) as f32;
        list.sort_by(|a, b| (b.1.z > middle).cmp(&(a.1.z > middle)).then(a.1.x.total_cmp(&b.1.x)));
        let name = |at: &Vec3| match (at.z > middle, at.x < 0.0) {
            (true, true) => "Front left",
            (true, false) => "Front right",
            (false, true) => "Rear left",
            (false, false) => "Rear right",
        };
        let loose = |w: usize| scene.instances[w].loose;
        list.iter().map(|(w, at)| (*w, if loose(*w) { "Rim" } else { name(at) })).collect()
    }

    /// Shows one wheel alone, with its tire and brake, from outside.
    /// Returns the horizontal angle of a light that falls on its face.
    pub fn show_wheel(&mut self, wheel: usize, aspect: f32) -> f32 {
        let scene = &self.loaded.scene;
        let center = scene.instances[wheel].base.w_axis.truncate();
        let belongs = |i: usize| {
            let instance = &scene.instances[i];
            let path = scene.models[instance.model].path.to_lowercase();
            let at = instance.base.w_axis.truncate();
            let brake = ["rotor", "caliper", "brake"].iter().any(|w| path.contains(w));
            i == wheel || instance.wheel == Some(wheel) || brake && (at - center).length() < 0.45
        };
        let kept: HashSet<usize> = (0..scene.instances.len()).filter(|i| belongs(*i)).collect();
        let others = scene.instances.iter().enumerate().filter(|(i, _)| !kept.contains(i));
        self.hidden = others.flat_map(|(i, instance)| (0..scene.models[instance.model].model.meshes.len()).map(move |k| (i, k))).collect();
        // The face of a rim lies at its zero point and looks away from the car.
        let out = -scene.instances[wheel].base.x_axis.truncate().normalize_or(Vec3::X);
        self.selected = None;
        self.camera.look_from((out + Vec3::new(0.0, 0.10, 0.42 * out.x.signum())).normalize());
        self.frame_all(aspect);
        (-out.x).atan2(-out.z).to_degrees().rem_euclid(360.0) - 30.0
    }

    pub fn has_lod(&self, lod: u8) -> bool {
        let scene = &self.loaded.scene;
        scene.instances.iter().filter(|i| self.instance_listed(i)).any(|i| {
            scene.models[i.model].model.meshes.iter().any(|m| m.in_lod(lod) && !m.shadow && !m.is_proxy())
        })
    }

    pub fn visible(&self) -> impl Iterator<Item = MeshId> {
        self.listed().filter(|id| self.only.map_or_else(|| !self.hidden.contains(id), |only| only == id.0))
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        placed_bounds(self.visible().map(|id| (self.mesh(id), self.transform(id))))
    }

    pub fn frame_all(&mut self, aspect: f32) {
        if let Some(bounds) = self.bounds() {
            self.camera.frame(bounds, aspect);
        }
    }

    pub fn is_selected(&self, id: MeshId) -> bool {
        self.selected.is_some_and(|s| if self.whole_model { s.0 == id.0 } else { s == id })
    }

    pub fn frame_selected(&mut self, aspect: f32) {
        let selected = self.visible().filter(|&id| self.is_selected(id));
        if let Some(bounds) = placed_bounds(selected.map(|id| (self.mesh(id), self.transform(id)))) {
            self.camera.frame(bounds, aspect);
        }
    }

    pub fn hide_selected(&mut self) {
        let ids: Vec<MeshId> = self.visible().filter(|&id| self.is_selected(id)).collect();
        self.hidden.extend(ids);
    }

    pub fn isolate_selected(&mut self) {
        if self.selected.is_some() {
            let ids: Vec<MeshId> = self.visible().filter(|&id| !self.is_selected(id)).collect();
            self.hidden.extend(ids);
        }
    }

    /// `all_lods` adds the other levels of detail of the parts that are shown.
    pub fn export_items(&self, only_selected: bool, all_lods: bool) -> Vec<obj::Item> {
        let mut shown: Vec<MeshId> = self.visible().collect();
        if all_lods {
            let scene = &self.loaded.scene;
            let whole: HashSet<usize> = shown.iter().filter(|id| !only_selected || self.is_selected(**id)).map(|id| id.0).collect();
            let more = (0..scene.instances.len()).filter(|i| whole.contains(i)).flat_map(|i| {
                let meshes = &scene.models[scene.instances[i].model].model.meshes;
                meshes.iter().enumerate().filter(|(_, m)| !m.shadow && !m.is_proxy()).map(move |(k, _)| (i, k))
            });
            shown = more.filter(|id| !self.hidden.contains(id)).collect();
        }
        shown
            .into_iter()
            .filter(|id| self.loaded.scene.instances[id.0].wheel.is_none())
            .filter(|&id| !only_selected || all_lods || self.is_selected(id))
            .map(|id| obj::Item {
                model: self.loaded.scene.instances[id.0].model,
                mesh: id.1,
                transform: {
                    let instance = &self.loaded.scene.instances[id.0];
                    if instance.loose { self.placed(id) * instance.transform.inverse() } else { self.placed(id) }
                },
            })
            .collect()
    }

    pub fn draw(&self, renderer: &mut Renderer, size: [u32; 2]) {
        let options = &self.options;
        let mut lines = if options.grid && (options.scene.is_empty() || !options.ground) { grid() } else { Vec::new() };
        self.extra_lines(&mut lines);
        let draws: Vec<Draw> = self
            .visible()
            .filter(|&id| self.drawn(id))
            .filter(|id| options.glass || !self.loaded.looks[self.loaded.scene.instances[id.0].model][id.1].transparent)
            .map(|id| {
                let model = self.loaded.scene.instances[id.0].model;
                let look = &self.loaded.looks[model][id.1];
                let mesh = self.mesh(id);
                let transform = self.transform(id);
                let selected = self.is_selected(id);
                let place = |p: Vec3| transform.transform_point3(p);
                if options.boxes {
                    box_lines(mesh.min, mesh.max, place, [1.0, 0.75, 0.2, 0.9], &mut lines);
                }
                if options.from_above && !mesh.shadow {
                    // Green: rain, dirt and snow fit. Orange: another layout. Red: missing.
                    let color = match uv::from_above(mesh) {
                        uv::FromAbove::Good => [0.3, 0.85, 0.4, 0.55],
                        uv::FromAbove::Wrong => [1.0, 0.6, 0.15, 0.7],
                        uv::FromAbove::Missing => [1.0, 0.2, 0.2, 0.7],
                    };
                    mesh_lines(mesh, place, color, &mut lines);
                }
                if options.before {
                    let before = &self.loaded.scene.instances[id.0];
                    let old = before.wheel.map_or(before.transform, |_| transform);
                    if old != transform {
                        mesh_lines(mesh, |p| old.transform_point3(p), [0.3, 0.55, 1.0, 0.6], &mut lines);
                    }
                }
                if options.pivots {
                    let at = place(Vec3::ZERO);
                    for (way, color) in [(Vec3::X, [1.0, 0.3, 0.3, 1.0]), (Vec3::Y, [0.3, 1.0, 0.3, 1.0]), (Vec3::Z, [0.35, 0.5, 1.0, 1.0])] {
                        push_line(at, at + transform.transform_vector3(way).normalize_or_zero() * 0.06, color, &mut lines);
                    }
                }
                if options.normals {
                    let turn = normal_matrix(transform);
                    let step = (mesh.positions.len() / 4_000).max(1);
                    for (p, n) in mesh.positions.iter().zip(&mesh.normals).step_by(step) {
                        let start = place(*p);
                        let end = start + (turn * *n).normalize_or_zero() * 0.02;
                        push_line(start, end, [0.3, 0.8, 1.0, 0.9], &mut lines);
                    }
                }
                if selected && options.outline {
                    // A little closer to the eye, so the surface itself does not cover the lines.
                    let eye = self.camera.eye();
                    let near = |p: Vec3| place(p).lerp(eye, 0.002);
                    for (a, b) in outline(mesh, transform.inverse().transform_point3(eye)) {
                        push_line(near(a), near(b), [1.0, 0.16, 0.16, 1.0], &mut lines);
                    }
                }

                let glass = look.transparent && !options.single_color;
                let color = if options.single_color {
                    options.color
                } else if let Some(paint) = self.factory_paint(model, mesh, look.car_paint) {
                    paint.to_array()
                } else if look.car_paint {
                    options.paint
                } else {
                    match look.color.or(look.fallback.filter(|_| !glass)) {
                        Some(c) => shown(c),
                        None if glass => [0.25, 0.29, 0.32],
                        None => [0.7; 3],
                    }
                };
                let own = look.diffuse_texture.as_ref().is_some_and(|t| self.loaded.own.contains(&t.to_lowercase()));
                let tint = look.color.filter(|_| !look.car_paint && !own).map_or([1.0; 3], shown);
                let plain = options.single_color || !options.structure;
                let alpha = options.opacity * if glass { look.alpha } else { 1.0 };
                let shiny = glass || (look.car_paint && !options.single_color);
                Draw {
                    geometry: (model, id.1),
                    transform,
                    center: place((mesh.min + mesh.max) / 2.0),
                    color: [color[0], color[1], color[2], alpha],
                    specular: if shiny { [0.5, 80.0] } else { [0.18, 32.0] },
                    texture: look
                        .diffuse_texture
                        .as_ref()
                        .filter(|_| !options.single_color)
                        .map(|t| t.to_lowercase()),
                    tint,
                    cut_out: own,
                    shade: self.loaded.shade.get(&(model, id.1)).filter(|_| !plain).cloned(),
                    disc: if options.disc == 0 { disc_of(look) } else { options.disc },
                    // A colored picture is not bare metal.
                    finish: if plain { Finish::Plain } else if own { Finish::Painted } else { look.finish },
                    // Tires and brake discs are drawn around their axis.
                    radii: match look.finish {
                        Finish::Tire | Finish::Rotor => radii(mesh),
                        _ => [0.0; 2],
                    },
                    maps: if plain { Maps::default() } else { look.maps.clone() },
                    selected: selected && options.fill,
                    transparent: alpha < 1.0,
                }
            })
            .collect();
        let [horizontal, vertical] = options.light.map(f32::to_radians);
        let mode = if options.fully_lit { 2.0 } else if options.scene_light { 1.0 } else { 0.0 };
        let light = [
            vertical.cos() * horizontal.sin(),
            -vertical.sin(),
            vertical.cos() * horizontal.cos(),
            mode,
        ];
        if options.wireframe {
            renderer.build_edges(&self.loaded);
        }
        let (min, max) = self.bounds().unwrap_or((Vec3::NEG_ONE, Vec3::ONE));
        let scenery = Scenery {
            background: options.background,
            studio: options.studio(if min.y.abs() < 0.05 { 0.0 } else { min.y }),
            shading: options.shading,
            middle: (min + max) / 2.0,
            radius: (max - min).length() / 2.0,
            light,
            lines,
            lamps: self.lamps(),
            wireframe: options.wireframe,
            cut: options.cut,
        };
        renderer.draw(&self.camera, size, draws, scenery);
    }

    fn factory_paint(&self, model: usize, mesh: &Mesh, body: bool) -> Option<Vec3> {
        let scene = &self.loaded.scene;
        let group = scene.extras.paints.get(self.factory?)?;
        let material = mesh.material.and_then(|m| scene.models[model].model.materials.get(m));
        let base = material.and_then(|m| m.base.as_deref()).unwrap_or("").replace('\\', "/");
        let text = format!("{} {} {} {base}", mesh.name, mesh.material_name, material.map_or("", |m| &m.name));
        group.paint(&text.to_lowercase(), mesh.material, body)
    }

    /// Draws the files as they are saved, without the changes of the user.
    pub fn draw_original(&mut self, renderer: &mut Renderer, size: [u32; 2]) {
        let edits = std::mem::take(&mut self.edits);
        self.draw(renderer, size);
        self.edits = edits;
    }

    fn lamps(&self) -> Vec<Lamp> {
        if !self.options.glow || self.quiet {
            return Vec::new();
        }
        let on = self.neon.iter().filter(|n| n.on);
        let each = on.flat_map(|n| {
            n.points().into_iter().map(|(place, color)| Lamp {
                place: place.to_array(),
                reach: n.reach,
                color: color.to_array(),
                strength: n.brightness,
                direction: n.shine.normalize_or(Vec3::NEG_Y).to_array(),
                bundle: n.bundle,
            })
        });
        let extras = &self.loaded.scene.extras;
        let sets = self.lamp_sets.iter().filter_map(|set| Some((set, set.donor(&extras.lamps)?)));
        let new = sets.flat_map(|(set, donor)| {
            lamps::placed(set, donor, &extras.lights).into_iter().map(|(_, kind, place)| Lamp {
                place: place.position.truncate().to_array(),
                reach: if set.rear { 0.8 } else { 4.0 },
                color: set.color.unwrap_or(lamp_color(kind)).to_array(),
                strength: set.strength,
                direction: (Quat::from_vec4(place.rotation) * Vec3::Z).normalize_or(Vec3::Z).to_array(),
                bundle: if set.rear { 0.0 } else { 0.6 },
            })
        });
        each.chain(new).chain(self.more_lamps.iter().copied()).collect()
    }

    /// Place of a point of the view on the model, with the direction the surface faces.
    pub fn surface(&self, point: Vec2, aspect: f32) -> Option<(Vec3, Vec3)> {
        let id = self.pick(point, aspect)?;
        let (origin, direction) = self.camera.ray(point, aspect);
        let place = self.transform(id);
        let mesh = self.mesh(id);
        let hits = mesh.indices.as_chunks::<3>().0.iter().filter_map(|t| {
            let [a, b, c] = t.map(|i| place.transform_point3(mesh.positions[i as usize]));
            hit_triangle(origin, direction, a, b, c).map(|d| (d, (b - a).cross(c - a).normalize_or(Vec3::Y)))
        });
        let (distance, normal) = hits.min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some((origin + direction * distance, if normal.dot(direction) > 0.0 { -normal } else { normal }))
    }

    /// Distance from a point to the closest surface in a direction
    pub fn along(&self, origin: Vec3, direction: Vec3) -> Option<f32> {
        let mut best = f32::INFINITY;
        for id in self.visible() {
            let inverse = self.transform(id).inverse();
            if !inverse.is_finite() {
                continue;
            }
            let (o, d) = (inverse.transform_point3(origin), inverse.transform_vector3(direction));
            let mesh = self.mesh(id);
            if hits_box(o, d, mesh.min, mesh.max) {
                let corners = mesh.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| mesh.positions[i as usize]));
                best = corners.filter_map(|[a, b, c]| hit_triangle(o, d, a, b, c)).fold(best, f32::min);
            }
        }
        best.is_finite().then_some(best)
    }

    /// Bones of the car: the model with the largest skeleton.
    pub fn bones(&self) -> &[Bone] {
        self.loaded.scene.models.iter().map(|m| m.model.bones.as_slice()).max_by_key(|b| b.len()).unwrap_or(&[])
    }

    /// Lights, locators, collision shapes and bones.
    fn extra_lines(&self, lines: &mut Vec<LineVertex>) {
        let (options, extras) = (&self.options, &self.loaded.scene.extras);
        if options.lights {
            for light in (0..extras.lights.len()).map(|i| self.light(i)) {
                let turn = |r: Vec4| Quat::from_vec4(r).normalize();
                let normal = Mat4::from_rotation_translation(turn(light.rotation), light.position.truncate());
                let damaged = Mat4::from_rotation_translation(turn(light.damage_rotation), light.damage_position.truncate());
                pyramid(normal, 0.04, 0.12, [0.55, 0.8, 1.0, 1.0], lines);
                pyramid(damaged, 0.04, 0.12, [0.3, 0.5, 0.7, 0.75], lines);
            }
        }
        lines.extend(&self.marks);
        for neon in self.neon.iter().filter(|n| n.on && !self.quiet) {
            if neon.dots {
                // Small stars where the game shows a glowing dot
                for (at, color) in neon.points() {
                    let bright = color.lerp(Vec3::ONE, 0.35).extend(1.0).to_array();
                    for way in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(0.7, 0.7, 0.0), Vec3::new(0.7, -0.7, 0.0), Vec3::new(0.0, 0.7, 0.7), Vec3::new(0.0, 0.7, -0.7)] {
                        push_line(at - way * 0.009, at + way * 0.009, bright, lines);
                    }
                }
                continue;
            }
            for (i, (a, b)) in neon.lines().into_iter().enumerate() {
                let c = if neon.colors == Colors::One || i % 2 == 0 { neon.color[0] } else { neon.color[1] };
                let bright = c.lerp(Vec3::ONE, 0.55).extend(1.0).to_array();
                if a == b {
                    box_lines(a - 0.015, a + 0.015, |p| p, bright, lines);
                } else {
                    // Several lines next to each other look like a tube.
                    for offset in [Vec3::ZERO, Vec3::Y * 0.004, Vec3::NEG_Y * 0.004, Vec3::X * 0.004, Vec3::NEG_X * 0.004] {
                        push_line(a + offset, b + offset, bright, lines);
                    }
                }
            }
        }
        if options.locators {
            for place in (0..extras.locators.len()).map(|i| self.locator(i)) {
                pyramid(place, 0.025, 0.0625, [0.78, 0.58, 0.38, 1.0], lines);
            }
        }
        if options.physics {
            for definition in &extras.physics {
                collision(definition, lines);
            }
        }
        if options.skeleton {
            let bones = self.bones();
            let place = |b: &Bone| b.world.w_axis.truncate();
            let parent = |b: &Bone| usize::try_from(b.parent).ok().and_then(|p| bones.get(p)).map(place);
            let still = || bones.iter().map(|b| (place(b), parent(b))).collect();
            for (at, parent) in if self.posed.is_empty() { still() } else { self.posed.clone() } {
                box_lines(Vec3::splat(-0.01), Vec3::splat(0.01), |p| at + p, [1.0, 0.55, 0.15, 1.0], lines);
                if let Some(parent) = parent {
                    push_line(parent, at, [1.0, 0.75, 0.3, 1.0], lines);
                }
            }
        }
    }

    /// The closest visible mesh under a point of the view, see [`Camera::ray`].
    pub fn pick(&self, point: Vec2, aspect: f32) -> Option<MeshId> {
        self.pick_triangle(point, aspect).map(|hit| hit.0)
    }

    /// The part, the corners of its triangle and their shares in the point
    pub fn pick_triangle(&self, point: Vec2, aspect: f32) -> Option<(MeshId, [u32; 3], [f32; 3])> {
        let (origin, direction) = self.camera.ray(point, aspect);
        let mut best = (f32::INFINITY, None);
        for id in self.visible().filter(|id| self.drawn(*id) && self.loaded.scene.instances[id.0].wheel.is_none()) {
            let inverse = self.transform(id).inverse();
            if !inverse.is_finite() {
                continue;
            }
            // Distances stay comparable because the direction is not normalized again.
            let (o, d) = (inverse.transform_point3(origin), inverse.transform_vector3(direction));
            let mesh = self.mesh(id);
            if !hits_box(o, d, mesh.min, mesh.max) {
                continue;
            }
            for t in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
                if let Some((distance, u, v)) = hit_inside(o, d, a, b, c).filter(|t| t.0 < best.0) {
                    best = (distance, Some((id, *t, [1.0 - u - v, u, v])));
                }
            }
        }
        best.1
    }
}

/// Color for lights that keep the one of the car
pub fn lamp_color(kind: lamps::Kind) -> Vec3 {
    use lamps::Kind;
    match kind {
        Kind::Low | Kind::High | Kind::Glow | Kind::Reverse => Vec3::new(1.0, 0.96, 0.88),
        Kind::OtherFront | Kind::Indicator => Vec3::new(1.0, 0.6, 0.1),
        Kind::Tail | Kind::Brake | Kind::OtherRear => Vec3::new(1.0, 0.12, 0.08),
    }
}

fn hits_box(origin: Vec3, direction: Vec3, min: Vec3, max: Vec3) -> bool {
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    for i in 0..3 {
        if direction[i].abs() < 1e-12 {
            if origin[i] < min[i] || origin[i] > max[i] {
                return false;
            }
            continue;
        }
        let (a, b) = ((min[i] - origin[i]) / direction[i], (max[i] - origin[i]) / direction[i]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    near <= far * 1.0001 + 1e-6
}

/// Möller-Trumbore, from both sides.
fn hit_triangle(origin: Vec3, direction: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    hit_inside(origin, direction, a, b, c).map(|h| h.0)
}

/// Distance, and the shares of the second and third corner
fn hit_inside(origin: Vec3, direction: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, f32, f32)> {
    let (e1, e2) = (b - a, c - a);
    let p = direction.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-14 {
        return None;
    }
    let s = origin - a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = direction.dot(q) / det;
    let t = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 1e-5).then_some((t, u, v))
}

fn push_line(a: Vec3, b: Vec3, color: [f32; 4], lines: &mut Vec<LineVertex>) {
    lines.extend([a, b].map(|p| LineVertex { position: p.to_array(), color }));
}

/// Points along Z, as lights and locators do.
fn pyramid(place: Mat4, radius: f32, height: f32, color: [f32; 4], lines: &mut Vec<LineVertex>) {
    let base = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| place.transform_point3(Vec3::new(x * radius, y * radius, 0.0)));
    let tip = place.transform_point3(Vec3::Z * height);
    for i in 0..4 {
        push_line(base[i], base[(i + 1) % 4], color, lines);
        push_line(base[i], tip, color, lines);
    }
}

fn collision(definition: &Definition, lines: &mut Vec<LineVertex>) {
    const COLOR: [f32; 4] = [0.45, 1.0, 0.55, 0.9];
    let center = definition.centre;
    let cross = |p: Vec3, lines: &mut Vec<LineVertex>| {
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            push_line(p - axis * 0.015, p + axis * 0.015, COLOR, lines);
        }
    };
    for shape in &definition.shapes {
        match shape {
            Shape::Box(half) => box_lines(-*half, *half, |p| center + p, COLOR, lines),
            Shape::Sphere(radius) => {
                const STEPS: usize = 32;
                for (a, b) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
                    let at = |i: usize| {
                        let (s, c) = (i as f32 / STEPS as f32 * std::f32::consts::TAU).sin_cos();
                        center + (a * c + b * s) * *radius
                    };
                    (0..STEPS).for_each(|i| push_line(at(i), at(i + 1), COLOR, lines));
                }
            }
            Shape::ConvexHull(points) => points.iter().for_each(|p| cross(*p, lines)),
            Shape::PointCloud(points) => points.iter().for_each(|p| cross(p.truncate(), lines)),
        }
    }
    definition.children.iter().for_each(|child| collision(child, lines));
}

/// Materials hold linear light; the picture is made of colors as a screen shows them.
fn shown(color: Vec3) -> [f32; 3] {
    color.to_array().map(|c| if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 })
}

/// How brake discs can be drawn. The first one goes by the names in the file.
pub const DISCS: [&str; 5] = ["As the file says", "Smooth steel", "Drilled steel", "Slotted steel", "Drilled ceramic"];

/// The game names the kind of disc in its texture.
fn disc_of(look: &Look) -> u8 {
    let names = [look.diffuse_texture.as_ref(), look.maps.surface.as_ref(), look.maps.normal.as_ref()];
    let has = |word: &str| names.iter().flatten().any(|n| n.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase().contains(word));
    match () {
        () if has("ceramic") || has("carbon") => 4,
        () if has("drill") || has("hole") => 2,
        () if has("slot") => 3,
        () => 1,
    }
}

/// Smallest and largest distance from the axis of a wheel
fn radii(mesh: &Mesh) -> [f32; 2] {
    let all = mesh.positions.iter().map(|p| p.y.hypot(p.z));
    all.fold([f32::MAX, 0.0], |r, d| [r[0].min(d), r[1].max(d)])
}

/// 20 x 20 m on the ground, one line per meter.
fn grid() -> Vec<LineVertex> {
    const RANGE: i32 = 10;
    let color = [0.6, 0.6, 0.62, 0.28];
    let mut lines = Vec::new();
    let end = RANGE as f32;
    for i in -RANGE..=RANGE {
        let i = i as f32;
        push_line(Vec3::new(-end, 0.0, i), Vec3::new(end, 0.0, i), color, &mut lines);
        push_line(Vec3::new(i, 0.0, -end), Vec3::new(i, 0.0, end), color, &mut lines);
    }
    lines
}

/// Edges of the triangles, thinned out for large meshes.
fn mesh_lines(mesh: &Mesh, place: impl Fn(Vec3) -> Vec3, color: [f32; 4], lines: &mut Vec<LineVertex>) {
    let triangles = mesh.indices.as_chunks::<3>().0;
    for t in triangles.iter().step_by((triangles.len() / 6_000).max(1)) {
        let [a, b, c] = t.map(|i| place(mesh.positions[i as usize]));
        for (from, to) in [(a, b), (b, c), (c, a)] {
            push_line(from, to, color, lines);
        }
    }
}

fn box_lines(min: Vec3, max: Vec3, place: impl Fn(Vec3) -> Vec3, color: [f32; 4], lines: &mut Vec<LineVertex>) {
    let corner = |i: usize| {
        let pick = |bit: usize| if i >> bit & 1 == 0 { min[bit] } else { max[bit] };
        place(Vec3::new(pick(0), pick(1), pick(2)))
    };
    for i in 0..8 {
        for bit in 0..3 {
            if i >> bit & 1 == 0 {
                push_line(corner(i), corner(i | 1 << bit), color, lines);
            }
        }
    }
}

/// Open edges, sharp creases and the silhouette as seen from `eye` (in the space of the mesh).
fn outline(mesh: &Mesh, eye: Vec3) -> Vec<(Vec3, Vec3)> {
    // Vertices are doubled at seams, so edges are compared by position.
    let key = |p: Vec3| p.to_array().map(|v| (v * 20_000.0).round() as i32);
    type Point = [i32; 3];
    /// Ends, normal of the first triangle, number of triangles, whether it belongs to the outline
    type Edge = (Vec3, Vec3, Vec3, u32, bool);
    let mut edges: HashMap<(Point, Point), Edge> = HashMap::new();
    for t in mesh.indices.as_chunks::<3>().0 {
        let p = t.map(|i| mesh.positions[i as usize]);
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if normal == Vec3::ZERO {
            continue;
        }
        for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
            let (ka, kb) = (key(a), key(b));
            let id = if ka < kb { (ka, kb) } else { (kb, ka) };
            let edge = edges.entry(id).or_insert((a, b, normal, 0, false));
            edge.3 += 1;
            let facing = |n: Vec3| n.dot(eye - a) > 0.0;
            edge.4 |= edge.3 > 1 && (edge.2.dot(normal) < 0.5 || facing(edge.2) != facing(normal));
        }
    }
    edges.into_values().filter(|e| e.3 == 1 || e.4).map(|e| (e.0, e.1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_has_twelve_edges() {
        let mut lines = Vec::new();
        box_lines(Vec3::ZERO, Vec3::ONE, |p| p, [1.0; 4], &mut lines);
        assert_eq!(lines.len(), 24);
        assert_eq!(grid().len(), 84);
    }

    #[test]
    fn rays_find_triangles_from_both_sides() {
        let (a, b, c) = (Vec3::ZERO, Vec3::X, Vec3::Y);
        let hit = |z: f32| hit_triangle(Vec3::new(0.2, 0.2, z), Vec3::Z * -z.signum(), a, b, c);
        assert_eq!((hit(2.0), hit(-3.0)), (Some(2.0), Some(3.0)));
        assert_eq!(hit_triangle(Vec3::new(0.8, 0.8, 1.0), Vec3::NEG_Z, a, b, c), None);
    }
}
