//! Before and after: what a change does, in the same moment and from the same side. Sketches with a real 3D car, not the picture of the game.

use super::{spots::{Parts, Spots}, *};
use crate::{car_stage, loader::{self, Loaded}, stage::Stage, view::{SCENES, View}};
use eframe::{egui::{Rect, Sense, Stroke, StrokeKind, pos2}, egui_wgpu};
use torqsmith_formats::{geometry::Geometry, glam::{Vec2, Vec3}, light_logic::{Behaviour, Headlights, Tail}, texture::Image, tune::Skin};

/// What is drawn with the car
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Look {
    Effect(Group),
    Lamps,
    Chase,
    Hood,
}

/// Cars of the game on this computer
fn cars(game: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = ["media/Cars", "mediapc/Cars"].iter().flat_map(|f| std::fs::read_dir(tuner::inside(game, f)).into_iter().flatten().flatten().map(|e| e.path())).filter(|p| kit::has_extension(p, "zip") && kit::file_name(p).matches('_').count() >= 2).collect();
    out.sort_by_key(|p| kit::file_name(p).to_lowercase());
    out.dedup_by_key(|p| kit::file_name(p).to_lowercase());
    out
}

/// The file that remembers which car is shown
fn chosen() -> PathBuf {
    store::folder().join("preview_car.txt")
}

/// The car of last time, or one of the game
fn usual_car(game: Option<&Path>) -> Option<PathBuf> {
    let last = std::fs::read_to_string(chosen()).ok().map(|t| PathBuf::from(t.trim()));
    if let Some(p) = last.filter(|p| p.exists()) {
        return Some(p);
    }
    let list = cars(game?);
    list.iter().find(|p| kit::file_name(p).starts_with("POR_911")).or(list.first()).cloned()
}

pub(super) struct Preview {
    stages: [Stage; 2],
    pub look: Look,
    pub playing: bool,
    /// Seconds of the scene
    time: f64,
    job: Option<Job<Result<(Loaded, Loaded), String>>>,
    spots: Spots,
    /// Cars of the game, once they were looked for
    cars: Option<Vec<PathBuf>>,
    find: String,
    /// Points of the body where drops can lie, with the direction they look to
    skin: Vec<(Vec3, Vec3)>,
    soft: Option<egui::TextureHandle>,
    night: Option<bool>,
    own: bool,
}

impl Default for Preview {
    fn default() -> Self {
        Self { stages: Default::default(), look: Look::Effect(Group::Rain), playing: true, time: 2.4, job: None, spots: Spots::usual(Vec3::ZERO, Vec3::ONE), cars: None, find: String::new(), skin: Vec::new(), soft: None, night: None, own: false }
    }
}

/// A number between 0 and 1 that is always the same for the same two
fn chance(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B).wrapping_add(0x27D4_EB2F);
    x = (x ^ x >> 15).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ x >> 12).wrapping_mul(0x297A_2D39);
    (x ^ x >> 15) as f32 / u32::MAX as f32
}

fn spread(a: u32, b: u32) -> f32 {
    chance(a, b) * 2.0 - 1.0
}

/// A bit of smoke, dirt, water or fire
#[derive(Clone, Copy, Debug)]
pub(super) struct Bit {
    at: Vec3,
    size: f32,
    color: [f32; 4],
    /// Adds light instead of covering
    light: bool,
    /// Long ones, such as rain
    tail: Vec3,
}

/// Everything in the air at a time. The same numbers give the same bits, so both pictures can be compared.
pub(super) fn bits(group: Group, factor: f32, t: f32, spots: &Spots) -> Vec<Bit> {
    let mut out = Vec::new();
    let ground = spots.min.y;
    let (wheels, front, pipes) = (spots.wheels, spots.front, &spots.pipes);
    // Each of `count` bits lives `life` seconds and then starts again with other numbers.
    let mut stream = |count: f32, life: f32, seed: u32, make: &mut dyn FnMut(u32, u32, f32) -> Option<Bit>| {
        for i in 0..(count.clamp(0.0, 2400.0) as u32) {
            let at = t / life + chance(i, seed);
            if let Some(b) = make(i, at.floor() as u32 * 31 + seed, at.fract()) {
                out.push(b);
            }
        }
    };
    // Thrown by wheels: a way up and back, falling again
    let thrown = |from: &[Vec3], i: u32, n: u32, age: f32, life: f32, up: f32, speed: f32| {
        let s = age * life;
        let start = from[i as usize % from.len()];
        start + Vec3::new(spread(i, n) * 0.5 * s, (up * (0.4 + chance(i, n + 1) * 0.6) * s - 3.2 * s * s).max(0.0), -speed * (0.6 + chance(i, n + 2) * 0.5) * s)
    };
    let fade = |a: f32| (a * 12.0).min(1.0) * (1.0 - a);
    match group {
        Group::Rain => {
            stream(420.0 * factor, 0.55, 1, &mut |i, n, a| {
                let p = Vec3::new(spread(i, n) * 5.0, ground + 4.6 * (1.0 - a), spread(i, n + 1) * 5.5);
                Some(Bit { at: p, size: 0.011, color: [0.78, 0.85, 0.95, 0.5], light: false, tail: Vec3::new(0.0, 0.32, 0.05) })
            });
            stream(160.0 * factor, 0.3, 2, &mut |i, n, a| {
                let p = Vec3::new(spread(i, n) * 4.0, ground + 0.02 + 0.07 * a, spread(i, n + 1) * 4.5);
                Some(Bit { at: p, size: 0.02 + 0.06 * a, color: [0.85, 0.9, 0.97, 0.4 * (1.0 - a)], light: false, tail: Vec3::ZERO })
            });
        }
        Group::Snow => stream(330.0 * factor, 3.6, 3, &mut |i, n, a| {
            let sway = (a * 9.0 + chance(i, n) * 6.0).sin() * 0.18;
            let p = Vec3::new(spread(i, n + 1) * 4.5 + sway, ground + 4.0 * (1.0 - a), spread(i, n + 2) * 5.0);
            Some(Bit { at: p, size: 0.022 + chance(i, n + 3) * 0.02, color: [1.0, 1.0, 1.0, 0.9], light: false, tail: Vec3::ZERO })
        }),
        Group::TireSmoke | Group::Smoke => stream(90.0 * factor, 2.6, 4, &mut |i, n, a| {
            let s = a * 2.6;
            let p = wheels[i as usize % 2] + Vec3::new(spread(i, n) * 0.45 * s, 0.1 + (0.28 + chance(i, n + 1) * 0.3) * s, -(0.35 + chance(i, n + 2) * 0.8) * s);
            Some(Bit { at: p, size: 0.16 + 0.5 * a.sqrt(), color: [0.86, 0.87, 0.89, 0.34 * fade(a)], light: false, tail: Vec3::ZERO })
        }),
        Group::ExhaustSmoke => stream(46.0 * factor, 1.5, 5, &mut |i, n, a| {
            let s = a * 1.5;
            let p = pipes[i as usize % pipes.len()] + Vec3::new(spread(i, n) * 0.16 * s, 0.22 * s, -(0.55 + chance(i, n + 1) * 0.3) * s);
            Some(Bit { at: p, size: 0.05 + 0.22 * a, color: [0.62, 0.63, 0.66, 0.34 * fade(a)], light: false, tail: Vec3::ZERO })
        }),
        Group::Dirt | Group::DirtSpray => {
            stream(80.0 * factor, 1.9, 6, &mut |i, n, a| {
                let s = a * 1.9;
                let p = wheels[i as usize % 2] + Vec3::new(spread(i, n) * 0.5 * s, 0.05 + 0.5 * s * chance(i, n + 1), -(1.0 + chance(i, n + 2)) * s);
                Some(Bit { at: p, size: 0.14 + 0.42 * a, color: [0.55, 0.42, 0.28, 0.32 * fade(a)], light: false, tail: Vec3::ZERO })
            });
            stream(130.0 * factor, 0.9, 7, &mut |i, n, a| Some(Bit { at: thrown(&wheels, i, n, a, 0.9, 3.0, 2.6), size: 0.02 + chance(i, n + 5) * 0.02, color: [0.33, 0.23, 0.14, 1.0], light: false, tail: Vec3::ZERO }));
        }
        Group::SnowSpray | Group::SnowDepth => {
            let all = [wheels, front].concat();
            stream(260.0 * factor, 1.2, 8, &mut |i, n, a| {
                let p = thrown(&all, i, n, a, 1.2, 2.8, 1.9);
                Some(Bit { at: p, size: 0.05 + 0.2 * a, color: [0.97, 0.98, 1.0, 0.5 * fade(a)], light: false, tail: Vec3::ZERO })
            });
        }
        Group::Splash | Group::Water => {
            let all = [wheels, front].concat();
            stream(300.0 * factor, 0.85, 9, &mut |i, n, a| {
                let p = thrown(&all, i, n, a, 0.85, 3.4, 2.6);
                Some(Bit { at: p, size: 0.02 + 0.05 * a, color: [0.74, 0.84, 0.95, 0.75 * fade(a)], light: false, tail: Vec3::new(0.0, 0.05, 0.06) })
            });
            stream(50.0 * factor, 1.3, 10, &mut |i, n, a| {
                let s = a * 1.3;
                let p = wheels[i as usize % 2] + Vec3::new(spread(i, n) * 0.6 * s, 0.1 + 0.45 * s, -1.7 * s);
                Some(Bit { at: p, size: 0.15 + 0.4 * a, color: [0.8, 0.87, 0.94, 0.17 * fade(a)], light: false, tail: Vec3::ZERO })
            });
        }
        Group::Backfire => {
            // A shot every 1.3 seconds; stronger ones are longer, and more of them follow.
            let (beat, strong) = (t / 1.3, factor.sqrt());
            let s = beat.fract() * 1.3;
            let life = 0.16 + 0.16 * strong;
            if factor > 0.0 && s < life + 0.25 {
                for i in 0..(46.0 * factor.min(5.0)) as u32 {
                    let n = beat.floor() as u32;
                    let a = (s - chance(i, n) * 0.2) / life;
                    if (0.0..1.0).contains(&a) {
                        let way = a * (0.35 + 0.45 * strong) * (0.5 + chance(i, n + 1));
                        let p = pipes[i as usize % pipes.len()] + Vec3::new(spread(i, n + 2) * 0.16 * a * strong, spread(i, n + 3) * 0.1 * a + 0.05 * a, -way);
                        let hot = 1.0 - a;
                        out.push(Bit { at: p, size: (0.05 + 0.1 * a) * strong.max(0.5), color: [1.0, 0.35 + 0.5 * hot, 0.1 + 0.6 * hot * hot, 0.8 * hot], light: true, tail: Vec3::ZERO });
                    }
                }
            }
        }
        Group::Headlights if factor > 0.0 => {
            for (lamp, side) in spots.heads.into_iter().zip([-1.0f32, 1.0]) {
                for (size, strength) in [(0.16, 0.9), (0.42 * factor.sqrt(), 0.34 * factor.sqrt()), (1.0 * factor.sqrt(), 0.12 * factor)] {
                    out.push(Bit { at: lamp, size, color: [1.0, 0.95, 0.84, strength.min(0.9)], light: true, tail: Vec3::ZERO });
                }
                for k in 1..6 {
                    let far = k as f32 * 0.9 * factor.sqrt().clamp(0.3, 1.6);
                    out.push(Bit { at: Vec3::new(lamp.x + side * far * 0.06, ground + 0.03, spots.max.z + far), size: 0.35 + far * 0.22, color: [1.0, 0.95, 0.82, (0.22 * factor / k as f32).min(0.6)], light: true, tail: Vec3::ZERO });
                }
            }
        }
        Group::BrakeHeat => {
            let glow = (0.5 + 0.5 * (t * 0.9).sin()) * factor;
            for p in [wheels, front].concat() {
                let out_of = if p.x > (spots.min.x + spots.max.x) / 2.0 { 0.06 } else { -0.06 };
                for (size, strength) in [(0.34, 0.35), (0.2, 0.6)] {
                    out.push(Bit { at: p + Vec3::new(out_of, 0.27, 0.0), size, color: [1.0, 0.3, 0.06, (strength * glow).min(1.0)], light: true, tail: Vec3::ZERO });
                }
            }
        }
        _ => {}
    }
    out
}

/// Whether there is a picture for a group
pub(super) fn drawn(g: Group) -> bool {
    use Group::*;
    matches!(g, Rain | Drops | WaterStay | Splash | Snow | SnowSpray | SnowDepth | Water | Fog | Lightning | Light | Headlights | TireSmoke | Dirt | DirtSpray | Smoke | Backfire | ExhaustSmoke | BrakeHeat | Traffic | Fov | Shake | Camera)
}

/// A plain car, until the user opens one
fn plain_car() -> (Vec<Geometry>, Vec<(String, Image)>) {
    let one = |c: [u8; 3]| Image { width: 4, height: 4, rgba: [c[0], c[1], c[2], 255].repeat(16) };
    // Side of the body from the rear to the front: length, lower edge, upper edge, half width
    let body = [(-2.2, 0.42, 0.72, 0.78), (-2.12, 0.3, 0.9, 0.86), (-1.7, 0.24, 0.96, 0.92), (-0.9, 0.2, 0.96, 0.92), (0.0, 0.2, 0.93, 0.9), (0.9, 0.2, 0.9, 0.9), (1.6, 0.24, 0.8, 0.9), (2.05, 0.28, 0.66, 0.82), (2.2, 0.36, 0.52, 0.7f32)];
    let cabin = [(-1.75, 0.9, 0.96, 0.6), (-0.95, 0.9, 1.22, 0.62), (-0.35, 0.9, 1.3, 0.62), (0.15, 0.9, 1.27, 0.6), (0.95, 0.86, 0.92, 0.62f32)];
    let hull = |name: &str, list: &[(f32, f32, f32, f32)], round: f32| {
        let mut g = Geometry { name: name.into(), material: name.into(), uvs: vec![Vec::new()], ..Geometry::default() };
        let ring = 24;
        for (z, low, high, wide) in list {
            for i in 0..ring {
                let a = i as f32 / ring as f32 * std::f32::consts::TAU;
                // Between a circle and a box
                let p = |v: f32| v.signum() * v.abs().powf(round);
                g.positions.push(Vec3::new(p(a.cos()) * wide, (low + high) / 2.0 + p(a.sin()) * (high - low) / 2.0, *z));
                g.uvs[0].push(Vec2::splat(0.5));
            }
        }
        let n = list.len() as u32;
        for s in 0..n - 1 {
            for i in 0..ring {
                let (a, b) = (s * ring + i, s * ring + (i + 1) % ring);
                g.indices.extend([a, b, a + ring, b, b + ring, a + ring]);
            }
        }
        for (s, turn) in [(0, false), (n - 1, true)] {
            for i in 1..ring - 1 {
                let t = [s * ring, s * ring + i, s * ring + i + 1];
                g.indices.extend(if turn { t } else { [t[0], t[2], t[1]] });
            }
        }
        g.normals = smooth(&g);
        g
    };
    let mut out = vec![hull("body", &body, 0.45), hull("glass", &cabin, 0.6)];
    for (x, z) in [(-0.8, -1.35), (0.8, -1.35), (-0.8, 1.32), (0.8, 1.32f32)] {
        for (name, r, half) in [("tire", 0.34f32, 0.13f32), ("rim", 0.235, 0.135)] {
            let mut g = Geometry { name: name.into(), material: name.into(), uvs: vec![Vec::new()], ..Geometry::default() };
            for side in [-half, half] {
                for i in 0..28 {
                    let a = i as f32 / 28.0 * std::f32::consts::TAU;
                    g.positions.push(Vec3::new(x + side, 0.34 + a.sin() * r, z + a.cos() * r));
                    g.uvs[0].push(Vec2::splat(0.5));
                }
            }
            for i in 0..28u32 {
                let j = (i + 1) % 28;
                g.indices.extend([i, i + 28, j, j, i + 28, j + 28]);
                if i > 0 && i < 27 {
                    g.indices.extend([0, i, i + 1, 28, 29 + i, 28 + i]);
                }
            }
            g.normals = smooth(&g);
            out.push(g);
        }
    }
    (out, vec![("body".into(), one([150, 153, 160])), ("glass".into(), one([26, 28, 33])), ("tire".into(), one([24, 24, 26])), ("rim".into(), one([176, 178, 184]))])
}

/// Normals that point away from the middle of the piece
fn smooth(g: &Geometry) -> Vec<Vec3> {
    let middle = g.positions.iter().copied().sum::<Vec3>() / g.positions.len() as f32;
    let mut out = vec![Vec3::ZERO; g.positions.len()];
    for t in g.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| g.positions[i as usize]);
        let mut n = (b - a).cross(c - a);
        if n.dot((a + b + c) / 3.0 - middle) < 0.0 {
            n = -n;
        }
        t.iter().for_each(|i| out[*i as usize] += n);
    }
    out.into_iter().map(|n| n.normalize_or(Vec3::Y)).collect()
}

fn with_alpha(c: [f32; 4], light: bool) -> Color32 {
    let [r, g, b, a] = c.map(|v| v.clamp(0.0, 1.0));
    let v = [r, g, b].map(|c| (c * a * 255.0) as u8);
    Color32::from_rgba_premultiplied(v[0], v[1], v[2], if light { 0 } else { (a * 255.0) as u8 })
}

/// What a change is set to, for both pictures
pub(super) struct Values<'a> {
    pub factor: f32,
    pub behaviour: &'a Behaviour,
    pub camera: &'a Camera,
}

impl Preview {
    fn plain(&mut self) {
        for s in &mut self.stages {
            let (objects, pictures) = plain_car();
            s.set(objects, pictures, true);
        }
        self.measure();
    }

    fn measure(&mut self) {
        let Some(view) = &self.stages[0].view else { return };
        let scene = &view.loaded.scene;
        let inner = |path: &str| path.to_lowercase().replace('\\', "/").contains("interior/");
        let meshes = || scene.instances.iter().filter(|i| !i.helper && i.stock && !inner(&scene.models[i.model].path)).flat_map(|i| scene.models[i.model].model.meshes.iter().filter(|m| !m.shadow).map(move |m| (m, i.transform)));
        self.spots = Spots::find(&Parts::of(scene));
        // Points from all over the body that look up or to the side
        let mut all = Vec::new();
        for (m, t) in meshes() {
            for i in (0..m.positions.len().min(m.normals.len())).step_by((m.positions.len() / 60).max(1)) {
                let n = t.transform_vector3(m.normals[i]).normalize_or_zero();
                let p = t.transform_point3(m.positions[i]);
                if n.y > 0.25 && p.y > self.spots.min.y + 0.35 {
                    all.push((p, n));
                }
            }
        }
        let step = (all.len() / 700).max(1);
        self.skin = all.into_iter().step_by(step).collect();
    }

    fn place_camera(&mut self) {
        let middle = (self.spots.min + self.spots.max) / 2.0;
        let front = matches!(self.look, Look::Effect(Group::Headlights));
        for s in &mut self.stages {
            s.keep_camera();
            if let Some(v) = &mut s.view {
                v.camera.target = middle - Vec3::new(0.0, 0.1, if front { -0.3 } else { 0.5 });
                v.camera.distance = (self.spots.max - self.spots.min).length() * 1.15;
                v.camera.field_of_view = 45.0;
                (v.camera.yaw, v.camera.pitch) = if front { (0.5, 0.16) } else { (std::f32::consts::PI - 0.55, 0.2) };
            }
            s.redraw();
        }
    }

    fn load(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.job = Some(Job::start(ctx, move || {
            let read = || loader::load(&path, &|_| {}).map_err(|e| format!("{}: {e}", kit::file_name(&path)));
            let (a, b) = (read()?, read()?);
            if a.scene.models.is_empty() {
                return Err("The file contains no models.".into());
            }
            let _ = std::fs::write(chosen(), path.to_string_lossy().as_bytes());
            Ok((a, b))
        }));
    }

    /// For pictures: waits for the car.
    #[cfg(test)]
    pub fn wait(&mut self, path: &Path) {
        let read = || loader::load(path, &|_| {}).unwrap();
        self.stages[0].show_loaded(read());
        self.stages[1].show_loaded(read());
        self.own = true;
        self.measure();
        self.place_camera();
        println!("{:?}", self.spots);
    }

    pub fn turn_to(&mut self, look: Look) {
        if self.look != look {
            let side = |l: Look| matches!(l, Look::Effect(Group::Headlights));
            let again = side(self.look) != side(look) || [self.look, look].iter().any(|l| matches!(l, Look::Chase | Look::Hood));
            // A moment with something to see: the first flame, and the middle of braking
            (self.look, self.time) = (look, if look == Look::Effect(Group::Backfire) { 2.72 } else { 2.9 });
            if again {
                self.place_camera();
            }
        }
    }

    /// Both pictures with their titles and buttons
    pub fn show(&mut self, ui: &mut Ui, gpu: Option<&egui_wgpu::RenderState>, height: f32, v: &Values, game: Option<&Path>, shared: &mut Shared) -> bool {
        let mut hide = false;
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok((a, b)) => {
                    let [one, two] = &mut self.stages;
                    one.show_loaded(a);
                    two.show_loaded(b);
                    self.own = true;
                    self.measure();
                    self.place_camera();
                }
                Err(e) => shared.error(e),
            }
        }
        if self.stages[0].view.is_none() {
            self.plain();
            self.place_camera();
            // A real car takes its place as soon as it is read.
            if let Some(path) = usual_car(game) {
                self.load(ui.ctx(), path);
            }
        }
        let night = matches!(self.look, Look::Lamps | Look::Effect(Group::Backfire | Group::BrakeHeat | Group::Headlights | Group::Lightning));
        if self.night != Some(night) {
            self.night = Some(night);
            for s in &mut self.stages {
                s.options.choose_scene(SCENES.iter().position(|n| n.0 == if night { "Night" } else { "Overcast" }).unwrap_or(0));
                s.options.grid = false;
                s.redraw();
            }
        }
        if self.playing {
            self.time += f64::from(ui.input(|i| i.stable_dt).min(0.1));
            ui.ctx().request_repaint();
        }
        ui.horizontal(|ui| {
            ui.label(strong("Before and after", 13.0));
            if ui.button(if self.playing { icon::PAUSE } else { icon::PLAY }).on_hover_text("Stop or go on").clicked() {
                self.playing = !self.playing;
            }
            if matches!(self.look, Look::Chase | Look::Hood) {
                for (l, name) in [(Look::Chase, "Behind the car"), (Look::Hood, "Hood")] {
                    if ui.selectable_label(self.look == l, name).clicked() {
                        self.turn_to(l);
                    }
                }
            } else if ui.button("From the side").on_hover_text("Turns the camera back. Drag in a picture to turn it yourself").clicked() {
                self.place_camera();
            }
            if self.job.is_some() {
                ui.spinner();
            } else {
                theme::flyout(ui, icon::CAR, "Another car", 28.0, |ui| {
                    ui.set_width(280.0);
                    if ui.button("Open a car of mine").clicked() {
                        ui.close();
                        if let Some(path) = kit::pick("Car", &["zip", "carbin"]) {
                            self.load(ui.ctx(), path);
                        }
                    }
                    let list = self.cars.get_or_insert_with(|| game.map(cars).unwrap_or_default());
                    if list.is_empty() {
                        note(ui, "The cars of your game are listed here once the game is found or set in Settings.");
                        return;
                    }
                    kit::search_field(ui, &mut self.find, "Search a car of the game");
                    let find = self.find.to_lowercase();
                    let list: Vec<PathBuf> = list.iter().filter(|p| kit::file_name(p).to_lowercase().contains(&find)).cloned().collect();
                    let mut click = None;
                    ScrollArea::vertical().max_height(260.0).show_rows(ui, 22.0, list.len(), |ui, rows| {
                        for p in &list[rows] {
                            if ui.selectable_label(false, kit::file_name(p).trim_end_matches(".zip").replace('_', " ")).clicked() {
                                click = Some(p.clone());
                            }
                        }
                    });
                    if let Some(p) = click {
                        ui.close();
                        self.load(ui.ctx(), p);
                    }
                });
            }
            if self.own && ui.button("Plain car").clicked() {
                self.own = false;
                let _ = std::fs::write(chosen(), "");
                self.plain();
                self.place_camera();
            }
            hide = ui.button("Hide").clicked();
            note(ui, "A sketch of the change, not the picture of the game");
        });
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let half = (area.width() - 8.0) / 2.0;
        let rects = [0.0, half + 8.0].map(|x| Rect::from_min_size(area.min + vec2(x, 0.0), vec2(half, height)));
        let plain = Behaviour::default();
        let original = Camera::default();
        for (i, rect) in rects.into_iter().enumerate() {
            let now = if i == 0 { Values { factor: 1.0, behaviour: &plain, camera: &original } } else { Values { factor: v.factor, behaviour: v.behaviour, camera: v.camera } };
            self.aim(i, &now);
            let moved = ui.push_id(("preview", i), |ui| self.stages[i].show(ui, rect, gpu)).inner.is_some_and(|r| r.dragged() || r.hovered());
            if moved && !matches!(self.look, Look::Chase | Look::Hood) {
                // Both look from the same side.
                let camera = self.stages[i].view.as_ref().map(|v| v.camera.clone());
                let other = &mut self.stages[1 - i];
                if let (Some(c), Some(v)) = (camera, &mut other.view)
                    && v.camera != c
                {
                    v.camera = c;
                    other.redraw();
                }
            }
            self.over(ui, rect, i, &now);
            let p = palette(ui);
            let text = if i == 0 { "As the game has it" } else { "With your values" };
            let title = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(118.0, 20.0));
            ui.painter().rect_filled(title, 6.0, Color32::from_black_alpha(150));
            ui.painter().text(title.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(11.5), Color32::WHITE);
            ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.0, if i == 0 { p.card_stroke } else { p.accent_text.gamma_multiply(0.5) }), StrokeKind::Inside);
        }
        hide
    }

    /// Cameras of the game, for the pages about them
    fn aim(&mut self, i: usize, v: &Values) {
        let (t, c) = (self.time as f32, v.camera);
        let hood = match self.look {
            Look::Chase => false,
            Look::Hood => true,
            _ => return,
        };
        let (min, max) = (self.spots.min, self.spots.max);
        let f = &c.feel;
        let noise = |seed: f32| (t * 13.1 + seed).sin() * 0.5 + (t * 21.7 + seed * 2.0).sin() * 0.3 + (t * 7.3 + seed).cos() * 0.2;
        // The drive: straight, a corner to the right, then hard braking
        let turn = ((t * 0.7).sin()).max(0.0);
        let force = (t * 0.45).cos();
        let shake = 0.018 * c.shake as f32 + 0.02 * f.speed as f32 * f32::from(hood) + 0.02 * f.abs as f32 * f32::from(hood && force < -0.7);
        let mut at = if hood {
            Vec3::new(0.0, min.y + (max.y - min.y) * 0.86 + c.hood[0] as f32, max.z * 0.25 + c.hood[1] as f32)
        } else {
            Vec3::new(0.0, min.y + 1.75 + c.height as f32, min.z - 3.1 - c.distance as f32)
        };
        at += Vec3::new(noise(1.0), noise(4.0), 0.0) * shake;
        at.z -= force * (0.12 * c.push as f32 + if hood { 0.05 * f.force as f32 } else { 0.0 });
        if hood {
            at.y += (t * 1.6).sin() * 0.008 * f.breath as f32;
            at.x -= turn * 0.03 * f.corner as f32;
        }
        let ahead = if hood { at + Vec3::new((t * 0.5).sin() * 0.25 * f.sway as f32, -0.45, 9.0) } else { Vec3::new(0.0, min.y + 0.95 + c.aim as f32, min.z + 1.2) };
        let drift = (c.drift as f32).to_radians() * turn;
        let Some(view) = &mut self.stages[i].view else { return };
        let way = at - ahead;
        let way = Vec3::new(way.x * drift.cos() + way.z * drift.sin(), way.y, way.z * drift.cos() - way.x * drift.sin());
        let cam = &mut view.camera;
        (cam.target, cam.distance) = (ahead, way.length());
        (cam.yaw, cam.pitch) = (way.x.atan2(way.z), (way.y / way.length()).asin());
        cam.clip = Some([0.05, 80.0]);
        let wider = (0.5 - 0.5 * force) * 6.0 * (c.speed as f32 - 1.0);
        cam.field_of_view = (if hood { 62.0 + c.fov[2] as f32 } else { 58.0 + c.fov[0] as f32 } + wider).clamp(15.0, 130.0);
        self.stages[i].redraw();
    }

    /// Everything over the picture of the car
    fn over(&mut self, ui: &mut Ui, rect: Rect, i: usize, v: &Values) {
        let soft = self.soft.get_or_insert_with(|| {
            let image = egui::ColorImage::from_rgba_premultiplied([64, 64], &(0..64 * 64).flat_map(|i| {
                let d = ((i % 64) as f32 - 31.5).hypot((i / 64) as f32 - 31.5) / 31.5;
                let a = ((1.0 - d).clamp(0.0, 1.0).powf(1.4) * 255.0) as u8;
                [a; 4]
            }).collect::<Vec<_>>());
            ui.ctx().load_texture("soft", image, Default::default())
        }).id();
        let Some(view) = &self.stages[i].view else { return };
        let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let t = self.time as f32;
        let eye = view.camera.eye();
        let scale = |p: Vec3, size: f32| size / (p - eye).length().max(0.1) * rect.height() / (2.0 * (view.camera.field_of_view.to_radians() / 2.0).tan());
        let mut mesh = egui::Mesh::with_texture(soft);
        let mut puff = |at: egui::Pos2, r: f32, color: Color32| mesh.add_rect_with_uv(Rect::from_center_size(at, vec2(r, r) * 2.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
        let look = |p: Vec3| car_stage::screen(view, rect, p);
        match self.look {
            Look::Chase | Look::Hood => road(&paint, view, rect, self.spots.min.y, t),
            Look::Lamps => {
                let text = lamps(v.behaviour, t, &self.spots, &mut |p, size, color| {
                    if let Some(at) = look(p) {
                        puff(at, scale(p, size), with_alpha(color, true));
                    }
                });
                paint.add(mesh);
                paint.text(rect.left_bottom() + vec2(10.0, -10.0), egui::Align2::LEFT_BOTTOM, text, egui::FontId::proportional(12.0), Color32::from_white_alpha(210));
                return;
            }
            Look::Effect(g) => {
                let mut all = bits(g, v.factor, t, &self.spots);
                all.sort_by(|a, b| b.at.distance_squared(eye).total_cmp(&a.at.distance_squared(eye)));
                for b in all {
                    let Some(at) = look(b.at) else { continue };
                    let r = scale(b.at, b.size);
                    if b.tail != Vec3::ZERO {
                        if let Some(end) = look(b.at + b.tail) {
                            paint.line_segment([at, end], Stroke::new((r * 2.0).clamp(0.6, 4.0), with_alpha(b.color, false)));
                        }
                    } else {
                        // Small hard ones need a little more size to be seen.
                        puff(at, r.max(1.2) * if b.size < 0.05 { 1.6 } else { 1.0 }, with_alpha(b.color, b.light));
                    }
                }
                paint.add(mesh);
                self.whole(&paint, rect, g, v.factor, t, view);
                return;
            }
        }
        paint.add(mesh);
    }

    /// Effects that cover the whole picture, or lie on the car
    fn whole(&self, paint: &egui::Painter, rect: Rect, g: Group, factor: f32, t: f32, view: &View) {
        match g {
            Group::Fog => {
                // Thicker with the distance, so more at the horizon than near the car
                let most = 1.0 - (-0.9 * factor).exp();
                let mut mesh = egui::Mesh::default();
                for (y, share) in [(0.0, 0.85), (0.38, 1.0), (1.0, 0.3)] {
                    let c = with_alpha([0.78, 0.8, 0.83, most * share], false);
                    mesh.colored_vertex(pos2(rect.left(), rect.top() + rect.height() * y), c);
                    mesh.colored_vertex(pos2(rect.right(), rect.top() + rect.height() * y), c);
                }
                for i in [0, 2] {
                    mesh.add_triangle(i, i + 1, i + 2);
                    mesh.add_triangle(i + 1, i + 2, i + 3);
                }
                paint.add(mesh);
            }
            Group::Light => {
                let c = if factor >= 1.0 { with_alpha([1.0, 0.97, 0.9, (factor - 1.0) * 0.16], true) } else { Color32::from_black_alpha(((1.0 - factor) * 190.0) as u8) };
                paint.rect_filled(rect, 10.0, c);
            }
            Group::Lightning => {
                let beat = t / 1.7;
                let n = beat.floor() as u32;
                let s = beat.fract();
                // More of them means also more often.
                if chance(n, 5) < 0.45 * factor && s < 0.25 {
                    let a = (1.0 - s / 0.25) * (0.35 + 0.15 * factor).min(0.9);
                    paint.rect_filled(rect, 10.0, with_alpha([0.75, 0.82, 1.0, a * 0.6], true));
                    let mut at = pos2(rect.left() + rect.width() * (0.15 + 0.7 * chance(n, 6)), rect.top());
                    for i in 0..9 {
                        let next = at + vec2(spread(n, 10 + i) * 22.0, rect.height() * 0.055);
                        paint.line_segment([at, next], Stroke::new(1.0 + 1.2 * factor.min(3.0), with_alpha([0.95, 0.97, 1.0, a * 1.6], false)));
                        at = next;
                    }
                }
            }
            Group::Drops => {
                for i in 0..(70.0 * factor).min(420.0) as u32 {
                    let at = t / 5.0 + chance(i, 1);
                    let (n, a) = (at.floor() as u32 + 40, at.fract());
                    let run = if chance(i, n) > 0.75 { a * a * 0.5 } else { 0.0 };
                    let p = rect.min + vec2(chance(i, n + 1) * rect.width(), (chance(i, n + 2) + run) * rect.height());
                    let r = 1.5 + chance(i, n + 3) * 5.0;
                    let fade = (1.0 - a) * 0.9;
                    paint.circle(p, r, with_alpha([0.75, 0.82, 0.9, 0.2 * fade], false), Stroke::new(0.8, with_alpha([0.1, 0.12, 0.15, 0.45 * fade], false)));
                    paint.circle_filled(p - vec2(r, r) * 0.35, r * 0.28, with_alpha([1.0, 1.0, 1.0, 0.8 * fade], false));
                }
            }
            Group::WaterStay => {
                // It stops raining at 0; how long the drops stay is what the slider changes.
                let s = t % 14.0;
                let wet = if factor <= 0.0 { 0.0 } else { (1.0 - s / (4.0 * factor)).clamp(0.0, 1.0) };
                let eye = view.camera.eye();
                for (i, (p, n)) in self.skin.iter().enumerate() {
                    if chance(i as u32, 3) < wet && n.dot(eye - *p) > 0.0 && let Some(at) = car_stage::screen(view, rect, *p) {
                        let r = 1.0 + chance(i as u32, 4) * 1.6;
                        paint.circle_filled(at, r, with_alpha([0.82, 0.9, 1.0, 0.75], false));
                        paint.circle_filled(at - vec2(r, r) * 0.3, r * 0.35, Color32::WHITE);
                    }
                }
                paint.text(rect.left_bottom() + vec2(10.0, -10.0), egui::Align2::LEFT_BOTTOM, format!("{s:.0} seconds after the rain  ·  {:.0} % wet", wet * 100.0), egui::FontId::proportional(12.0), Color32::from_white_alpha(220));
            }
            Group::Traffic => {
                // Seen from above: the road with other cars
                let n = (7.0 * factor).round().min(36.0) as u32;
                let strip = Rect::from_min_size(rect.left_bottom() - vec2(-10.0, 62.0), vec2(rect.width() - 20.0, 52.0));
                paint.rect_filled(strip, 6.0, Color32::from_rgb(44, 45, 49));
                for i in 0..14 {
                    let x = strip.left() + strip.width() * (i as f32 + 0.3) / 14.0;
                    paint.line_segment([pos2(x, strip.center().y), pos2(x + 12.0, strip.center().y)], Stroke::new(1.0, Color32::from_gray(150)));
                }
                for i in 0..n {
                    let lane = i % 2;
                    let x = (chance(i, 9) + t * 0.04 * if lane == 0 { 1.0 } else { -1.0 }).rem_euclid(1.0);
                    let c = Rect::from_center_size(pos2(strip.left() + 10.0 + (strip.width() - 20.0) * x, strip.top() + if lane == 0 { 38.0 } else { 14.0 }), vec2(18.0, 9.0));
                    paint.rect_filled(c, 3.0, [Color32::from_rgb(190, 60, 54), Color32::from_gray(210), Color32::from_rgb(70, 110, 170), Color32::from_gray(90)][i as usize % 4]);
                }
            }
            _ => {}
        }
    }
}

/// A road with lines that run towards the car
fn road(paint: &egui::Painter, view: &View, rect: Rect, ground: f32, t: f32) {
    let line = |a: Vec3, b: Vec3, wide: f32, color: Color32| {
        // Parts behind the eye are left out.
        if let (Some(a), Some(b)) = (car_stage::screen(view, rect, a), car_stage::screen(view, rect, b)) {
            paint.line_segment([a, b], Stroke::new(wide, color));
        }
    };
    let start = view.camera.eye().z + 1.0;
    let run = (t * 16.0) % 6.0;
    for i in 0..11 {
        let z = (start / 6.0).ceil() * 6.0 + i as f32 * 6.0 - run;
        if z < start {
            continue;
        }
        let fade = Color32::from_white_alpha((190.0 * (1.0 - i as f32 / 12.0)) as u8);
        for x in [-2.2f32, 2.2] {
            line(Vec3::new(x, ground, z), Vec3::new(x, ground, z + 2.4), (26.0 / (z - start + 3.0)).clamp(0.8, 5.0), fade);
        }
        for x in [-5.2f32, 5.2] {
            line(Vec3::new(x, ground, z), Vec3::new(x, ground + 1.0, z), (20.0 / (z - start + 3.0)).clamp(0.8, 4.0), fade);
        }
    }
}

/// A short drive, and which lamps are on: braking hard, standing, then a turn. Returns what happens.
fn lamps(b: &Behaviour, t: f32, spots: &Spots, glow: &mut dyn FnMut(Vec3, f32, [f32; 4])) -> String {
    let round = 9.0 + b.warn_for.min(8.0);
    let s = t % round;
    let (brake, stop) = (2.5, 5.0);
    let braking = (brake..stop).contains(&s);
    let speed = if s < brake { 130.0 } else if s < stop { 130.0 * (stop - s) / (stop - brake) } else { 0.0 };
    // A lamp that is switched needs `soft` seconds until it is bright.
    let soft = b.soft.unwrap_or(0.02).max(0.005);
    let pulse = |since: f32, on: f32, off: f32| {
        let p = since.rem_euclid(on + off);
        if p < on { (p / soft).min(1.0) } else { 1.0 - ((p - on) / soft).min(1.0) }
    };
    let steady = if braking { ((s - brake) / soft).min(1.0) } else { f32::from(s >= stop && s < stop + 1.0) };
    let red = if braking && b.flash && speed > b.from_speed { pulse(s - brake, 0.5 / b.hertz, 0.5 / b.hertz) } else { steady };
    let [on, off] = b.blink.unwrap_or([0.36, 0.33]);
    let warn = b.warn && stop - brake >= b.warn_after && s >= stop && s < stop + b.warn_for.min(8.0);
    let turn = s >= round - 3.5;
    let blink = if warn { pulse(s - stop, on, off) } else if turn { pulse(s - (round - 3.5), on, off) } else { 0.0 };
    let tail = match b.tail {
        Tail::Game => 0.28,
        Tail::AlwaysOn => 0.4,
        Tail::BrakeGlow => 0.5,
    };
    let back = Vec3::new(0.0, 0.0, -0.03);
    let middle = (spots.min.x + spots.max.x) / 2.0;
    let widest = spots.tails.iter().map(|p| (p.x - middle).abs()).fold(0.01, f32::max);
    for p in &spots.tails {
        glow(*p + back, 0.085, [1.0, 0.07, 0.05, (tail + red * 0.7).min(1.0)]);
        // The outer part of a lamp is the blinker.
        let out = (p.x - middle) / widest;
        if out.abs() > 0.82 && (warn || out > 0.0) {
            glow(*p + back * 2.0, 0.09, [1.0, 0.6, 0.1, blink]);
        }
    }
    for p in &spots.third {
        glow(*p + back, 0.05, [1.0, 0.07, 0.05, red * 0.8]);
    }
    for (side, head) in [-1.0f32, 1.0].into_iter().zip(spots.heads) {
        let of: Vec<Vec3> = spots.tails.iter().copied().filter(|p| (p.x - middle) * side > widest * 0.45).collect();
        if of.is_empty() {
            continue;
        }
        let at = of.iter().copied().sum::<Vec3>() / of.len() as f32 + back;
        glow(at, 0.45, [1.0, 0.06, 0.04, red * 0.5]);
        if warn || side > 0.0 {
            glow(Vec3::new(middle + side * widest * 0.92, at.y, at.z), 0.34, [1.0, 0.5, 0.06, blink * 0.5]);
        }
        if b.headlights != Headlights::AlwaysOff {
            glow(Vec3::new(head.x, spots.min.y + 0.05, spots.max.z + 1.3), 1.0, [1.0, 0.95, 0.82, 0.12 * b.high_beam.sqrt()]);
        }
    }
    if braking { format!("Braking hard at {speed:.0} km/h") } else if warn { "Standing, warning lights on".into() } else if turn { "Turn signal".into() } else if s < brake { format!("Driving at {speed:.0} km/h") } else { "Standing".into() }
}

/// What a menu of the game is made of, with the colors of the open files
#[derive(Clone, Copy)]
struct Paint {
    surface: [u8; 4],
    accent: [u8; 4],
    letters: [u8; 4],
    text: f32,
    corners: f32,
    spacing: f32,
}

fn menu(paint: &egui::Painter, rect: Rect, p: Paint, title: &str) {
    let c = |c: [u8; 4]| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    // A road at dusk behind it
    let mut sky = egui::Mesh::default();
    for (y, c) in [(0.0, Color32::from_rgb(58, 74, 110)), (0.55, Color32::from_rgb(214, 140, 104)), (0.56, Color32::from_rgb(58, 60, 64)), (1.0, Color32::from_rgb(34, 35, 38))] {
        sky.colored_vertex(pos2(rect.left(), rect.top() + rect.height() * y), c);
        sky.colored_vertex(pos2(rect.right(), rect.top() + rect.height() * y), c);
    }
    for i in [0, 2, 4] {
        sky.add_triangle(i, i + 1, i + 2);
        sky.add_triangle(i + 1, i + 2, i + 3);
    }
    paint.add(sky);
    let at = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
    paint.add(egui::Shape::convex_polygon(vec![at(0.48, 0.56), at(0.53, 0.56), at(0.9, 1.0), at(0.14, 1.0)], Color32::from_rgb(78, 79, 84), Stroke::NONE));
    let s = (rect.height() / 210.0).min(rect.width() / 330.0);
    let gap = 6.0 * s * p.spacing;
    let round = 7.0 * s * p.corners;
    let font = |size: f32| egui::FontId::proportional((size * s * p.text).max(1.0));
    let bar = Rect::from_min_max(at(0.0, 0.0), at(1.0, 0.13));
    paint.rect_filled(bar, 0.0, c(p.surface));
    for (i, name) in ["CARS", "MAP", "FESTIVAL", "ONLINE"].into_iter().enumerate() {
        let x = at(0.06 + i as f32 * 0.17, 0.065);
        paint.text(x, egui::Align2::LEFT_CENTER, name, font(10.0), c(if i == 0 { p.accent } else { p.letters }));
    }
    let area = Rect::from_min_max(at(0.05, 0.2), at(0.95, 0.9));
    let (w, h) = ((area.width() - 2.0 * gap) / 3.0, (area.height() - gap) / 2.0);
    for (i, name) in [title, "My Cars", "Upgrades", "Paint", "Photo Mode", "Settings"].into_iter().enumerate() {
        if w < 4.0 || h < 4.0 {
            break;
        }
        let tile = Rect::from_min_size(area.min + vec2((i % 3) as f32 * (w + gap), (i / 3) as f32 * (h + gap)), vec2(w, h));
        paint.rect_filled(tile, round, c(p.surface));
        if i == 0 {
            paint.rect_stroke(tile, round, Stroke::new(2.0 * s, c(p.accent)), StrokeKind::Inside);
        }
        let inside = paint.with_clip_rect(tile);
        inside.text(tile.left_bottom() + vec2(8.0, -7.0) * s, egui::Align2::LEFT_BOTTOM, name, font(12.0), c(p.letters));
    }
}

/// Two pictures side by side with their titles
fn pair(ui: &mut Ui, height: f32, mut draw: impl FnMut(&egui::Painter, Rect, bool)) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let half = (area.width() - 8.0) / 2.0;
    for (i, text) in ["Before", "After"].into_iter().enumerate() {
        let rect = Rect::from_min_size(area.min + vec2(i as f32 * (half + 8.0), 0.0), vec2(half, height));
        draw(&ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())), rect, i == 1);
        let title = Rect::from_min_size(rect.right_bottom() - vec2(58.0, 24.0), vec2(50.0, 17.0));
        ui.painter().rect_filled(title, 5.0, Color32::from_black_alpha(150));
        ui.painter().text(title.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(10.5), Color32::WHITE);
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, palette(ui).card_stroke), StrokeKind::Inside);
    }
}

/// Height of the pictures of menus
const HIGH: f32 = 170.0;

impl GameTuner {
    /// Menu, map and start of the game, before and after
    pub(super) fn menu_preview(&mut self, ui: &mut Ui) {
        // The most used colors of each kind stand for all.
        let mut kinds: [BTreeMap<[u8; 4], (usize, [u8; 4])>; 3] = Default::default();
        for t in self.sheets.iter().flat_map(|s| &s.1.colors).filter(|t| !t.is_map() && t.old[3] > 60) {
            let [_, s, l] = torqsmith_formats::tune::hsl([t.old[0], t.old[1], t.old[2]]);
            let kind = if t.is_text() && s < 0.3 && l > 0.6 { 2 } else if s > 0.5 && (0.25..0.75).contains(&l) { 1 } else if !t.is_text() && s < 0.35 && l < 0.35 { 0 } else { continue };
            kinds[kind].entry(t.old).or_insert((0, t.now)).0 += 1;
        }
        let most = |k: usize| kinds[k].iter().max_by_key(|e| e.1.0).map(|e| (*e.0, e.1.1));
        let skin: &Skin = &self.skin;
        let [surface, accent, letters] = [(0, [22, 23, 28, 235]), (1, [255, 0, 110, 255]), (2, [255, 255, 255, 255])].map(|(k, usual)| most(k).unwrap_or((usual, usual)));
        let title = self.sheets.iter().flat_map(|s| &s.1.texts).find(|t| t.old != t.now).map_or("Race Event", |t| t.now.as_str()).to_owned();
        let parts = 1 + usize::from(self.sheets.iter().any(|s| s.1.colors.iter().any(|c| c.is_map()))) + usize::from(self.found.iter().any(|f| f.what == What::Video));
        ui.horizontal(|ui| {
            ui.label(strong("Before and after", 13.0));
            note(ui, "A sketch with your colors, not the picture of the game");
        });
        ui.columns(parts, |ui| {
        pair(&mut ui[0], HIGH, |paint, rect, after| {
            let p = if after {
                Paint { surface: surface.1, accent: accent.1, letters: letters.1, text: skin.text as f32, corners: skin.corners as f32, spacing: skin.spacing as f32 }
            } else {
                Paint { surface: surface.0, accent: accent.0, letters: letters.0, text: 1.0, corners: 1.0, spacing: 1.0 }
            };
            menu(paint, rect, p, if after { &title } else { "Race Event" });
        });
        let maps: BTreeMap<&str, ([u8; 4], [u8; 4])> = self.sheets.iter().flat_map(|s| &s.1.colors).filter(|c| c.is_map()).map(|c| (c.name.as_str(), (c.old, c.now))).collect();
        if !maps.is_empty() {
            pair(&mut ui[1], HIGH, |paint, rect, after| {
                paint.rect_filled(rect, 4.0, Color32::from_rgb(58, 74, 60));
                let at = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
                let way = |name: &str, usual: [u8; 4], wide: f32, points: &[(f32, f32)]| {
                    let c = maps.get(name).map_or(usual, |c| if after { c.1 } else { c.0 });
                    let points: Vec<_> = points.iter().map(|p| at(p.0, p.1)).collect();
                    paint.add(egui::Shape::line(points.clone(), Stroke::new(wide + 2.0, Color32::from_black_alpha(130))));
                    paint.add(egui::Shape::line(points, Stroke::new(wide, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]))));
                };
                way("color_discovered_road_color", [247, 247, 247, 255], 4.0, &[(0.0, 0.7), (0.2, 0.62), (0.4, 0.66), (0.6, 0.45), (0.8, 0.4), (1.0, 0.2)]);
                way("color_undiscovered_road_color", [128, 128, 128, 255], 3.0, &[(0.4, 0.66), (0.48, 0.85), (0.62, 0.9), (0.78, 0.78), (1.0, 0.8)]);
                way("color_unrevealed_road", [128, 128, 128, 255], 3.0, &[(0.2, 0.62), (0.24, 0.3), (0.42, 0.18), (0.6, 0.45)]);
                way("color_discovered_offroad_color", [255, 125, 80, 255], 2.5, &[(0.6, 0.45), (0.66, 0.2), (0.85, 0.08)]);
                way("color_discovered_shortcut_color", [52, 224, 183, 255], 2.0, &[(0.8, 0.4), (0.86, 0.6), (0.78, 0.78)]);
            });
        }
        // The start as a row of scenes, with a line that runs through it
        let videos: Vec<(String, Intro)> = self.found.iter().filter(|f| f.what == What::Video && self.profile.intro.iter().any(|w| f.file().to_lowercase().contains(w))).take(5).map(|f| (f.file().to_owned(), self.intros.get(&f.path).cloned().unwrap_or(Intro::Keep))).collect();
        if videos.is_empty() {
            return;
        }
        let ui = ui.last_mut().expect("at least one");
        let t = ui.input(|i| i.time) as f32;
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        pair(ui, HIGH, |paint, rect, after| {
            paint.rect_filled(rect, 4.0, Color32::from_rgb(20, 20, 23));
            let list: Vec<(&str, Color32)> = videos.iter().filter(|v| !(after && v.1 == Intro::Skip)).map(|v| match &v.1 {
                Intro::Mine(_) if after => ("Your video", Color32::from_rgb(74, 104, 150)),
                _ => (v.0.as_str(), Color32::from_rgb(66, 67, 74)),
            }).chain([("Start menu", Color32::from_rgb(60, 110, 80))]).collect();
            // A skipped video makes the whole start shorter.
            let each = (rect.height() - 30.0) / (videos.len() + 1) as f32;
            let seconds = (t * 0.9) % (videos.len() + 1) as f32;
            for (i, (name, color)) in list.iter().enumerate() {
                let b = Rect::from_min_size(rect.min + vec2(8.0, 8.0 + i as f32 * each), vec2(rect.width() - 16.0, each - 3.0));
                let on = seconds as usize == i || seconds as usize > i && i + 1 == list.len();
                paint.rect_filled(b, 4.0, if on { color.gamma_multiply(1.5) } else { *color });
                let inside = paint.with_clip_rect(b.shrink(2.0));
                inside.text(b.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, format!("{}. {name}", i + 1), egui::FontId::proportional(10.0), Color32::from_gray(225));
                if on && i + 1 < list.len() {
                    paint.hline(b.left()..=b.left() + b.width() * seconds.fract(), b.bottom() - 1.0, Stroke::new(2.0, Color32::WHITE));
                }
            }
            let gone = videos.len() + 1 - list.len();
            let text = if after && gone > 0 { format!("{gone} skipped") } else { "Start of the game".into() };
            paint.text(rect.left_bottom() + vec2(8.0, -8.0), egui::Align2::LEFT_BOTTOM, text, egui::FontId::proportional(10.0), Color32::from_gray(160));
        });
        });
        ui.add_space(6.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_is_more_and_nothing_is_nothing() {
        let size = &Spots::usual(Vec3::new(-0.9, 0.0, -2.2), Vec3::new(0.9, 1.3, 2.2));
        for g in [Group::Rain, Group::Snow, Group::TireSmoke, Group::DirtSpray, Group::SnowSpray, Group::Splash, Group::ExhaustSmoke] {
            let [none, one, three] = [0.0, 1.0, 3.0].map(|f| bits(g, f, 7.3, size));
            assert!(none.is_empty() && !one.is_empty() && three.len() > one.len() * 2, "{g:?} {} {}", one.len(), three.len());
            assert!(drawn(g) && three.iter().all(|b| b.at.is_finite() && b.at.y >= -0.01 && b.size > 0.0));
            // The same bits are in both pictures, so only the change is seen.
            assert_eq!(one[0].at, three[0].at);
        }
        // A flame comes in bursts.
        let fire = |f: f32| (0..130).map(|i| bits(Group::Backfire, f, i as f32 / 50.0, size).len()).collect::<Vec<_>>();
        assert!(fire(1.0).contains(&0) && fire(3.0).iter().sum::<usize>() > fire(1.0).iter().sum::<usize>() * 2 && fire(0.0).iter().all(|n| *n == 0));
    }

    #[test]
    fn lamps_follow_the_settings() {
        let size = &Spots::usual(Vec3::new(-0.9, 0.0, -2.2), Vec3::new(0.9, 1.3, 2.2));
        let changes = |b: &Behaviour| {
            let red: Vec<bool> = (0..250).map(|i| {
                let mut most = 0.0f32;
                lamps(b, 2.5 + i as f32 / 200.0, size, &mut |_, s, c| if s == 0.45 { most = most.max(c[3]) });
                most > 0.25
            }).collect();
            red.windows(2).filter(|w| w[0] != w[1]).count()
        };
        assert!(changes(&Behaviour::default()) <= 1);
        let quick = changes(&Behaviour { flash: true, hertz: 6.0, ..Behaviour::default() });
        assert!((12..=17).contains(&quick), "{quick}");
        assert!(lamps(&Behaviour { warn: true, ..Behaviour::default() }, 6.5, size, &mut |_, _, _| {}).contains("warning"));
    }
}
