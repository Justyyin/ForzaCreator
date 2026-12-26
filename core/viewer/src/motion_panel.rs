//! Animations in the 3D view: clips from animation files move the parts of the open car.

use crate::{
    kit::{self, Source, has_extension},
    theme::{self, Kind, palette, sized_button, strong},
    view::{MeshId, View},
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    animation::{self, Clip, Rig, Skeleton},
    glam::Mat4,
};
use std::path::{Path, PathBuf};

/// Files that belong to the open car instead of being opened on their own
pub const FILES: [&str; 4] = ["clipd", "skeld", "gr2", "gsf"];

pub fn is_animation(path: &Path) -> bool {
    FILES.iter().any(|e| has_extension(path, e))
}

pub struct MotionPanel {
    clips: Vec<Clip>,
    skeletons: Vec<Skeleton>,
    notes: Vec<String>,
    clip: usize,
    /// Skeleton that belongs to the animation. Without one, the bones of the car are used.
    skeleton: Option<usize>,
    /// A single track that moves
    only: Option<usize>,
    rig: Option<Rig>,
    /// Parts with the bone that moves them
    parts: Vec<(MeshId, usize)>,
    time: f32,
    speed: f32,
    playing: bool,
    repeat: bool,
}

impl Default for MotionPanel {
    fn default() -> Self {
        Self {
            clips: Vec::new(),
            skeletons: Vec::new(),
            notes: Vec::new(),
            clip: 0,
            skeleton: None,
            only: None,
            rig: None,
            parts: Vec::new(),
            time: 0.0,
            speed: 1.0,
            playing: false,
            repeat: true,
        }
    }
}

/// Name of a clip with the first bone it moves, because most clips have no name of their own
fn clip_label(clip: &Clip) -> String {
    match clip.tracks.iter().find(|t| !t.name.starts_with("0x") && t.name != "root") {
        Some(track) => format!("{}: {}", clip.name, track.name),
        None => clip.name.clone(),
    }
}

impl MotionPanel {
    pub fn load(&mut self, view: &mut View, name: &str, data: &[u8]) -> Result<String, String> {
        let content = animation::read(data, name).map_err(|e| format!("{name}: {e}"))?;
        let text = format!("{name}: {} animation(s), {} skeleton(s).", content.clips.len(), content.skeletons.len());
        if !content.clips.is_empty() {
            self.clip = self.clips.len();
        }
        self.clips.extend(content.clips);
        if !content.skeletons.is_empty() {
            self.skeleton = Some(self.skeletons.len());
        }
        self.skeletons.extend(content.skeletons);
        self.notes.extend(content.notes.into_iter().map(|n| format!("{name}: {n}")));
        self.connect(view);
        Ok(text)
    }

    /// Finds the bones of the chosen clip and the parts that hang on them.
    fn connect(&mut self, view: &mut View) {
        self.stop(view);
        self.only = None;
        self.rig = None;
        self.parts.clear();
        let Some(clip) = self.clips.get(self.clip) else { return };
        let models = view.loaded.scene.models.iter().filter(|m| !m.model.bones.is_empty());
        let skeletons = models.map(|m| Skeleton::of_model(&m.path, &m.model.bones));
        let found = |s: &Skeleton| Rig::new(clip, None, s).tracks.iter().flatten().count();
        let own = skeletons.max_by_key(|s| (found(s), s.bones.len())).unwrap_or_default();
        let rig = Rig::new(clip, self.skeleton.and_then(|i| self.skeletons.get(i)), &own);
        for (i, instance) in view.loaded.scene.instances.iter().enumerate() {
            for (m, mesh) in view.loaded.scene.models[instance.model].model.meshes.iter().enumerate() {
                let bone = (!mesh.bone_name.is_empty()).then(|| rig.find(&mesh.bone_name)).flatten();
                self.parts.extend(bone.map(|b| ((i, m), b)));
            }
        }
        self.rig = Some(rig);
    }

    fn stop(&mut self, view: &mut View) {
        self.playing = false;
        self.time = 0.0;
        view.moved.clear();
        view.posed.clear();
    }

    /// Moves the parts to where they are at the current time.
    fn pose(&self, view: &mut View) {
        let (Some(rig), Some(clip)) = (&self.rig, self.clips.get(self.clip)) else { return };
        let pose = rig.pose(clip, self.time, self.only);
        let motion = rig.motion(&pose);
        view.moved = self.parts.iter().filter(|p| motion[p.1] != Mat4::IDENTITY).map(|(id, bone)| (*id, motion[*bone])).collect();
        let at = |i: usize| pose[i].w_axis.truncate();
        view.posed = rig.bones.iter().enumerate().map(|(i, b)| (at(i), b.parent.filter(|p| *p < i).map(at))).collect();
    }

    /// Continues a running animation. True when the picture has to be drawn again.
    pub fn advance(&mut self, view: &mut View, seconds: f32) -> bool {
        let Some(clip) = self.clips.get(self.clip).filter(|_| self.playing) else { return false };
        self.time += seconds.min(0.25) * self.speed;
        if self.time >= clip.duration {
            if self.repeat && clip.duration > 0.0 {
                self.time %= clip.duration;
            } else {
                self.time = clip.duration;
                self.playing = false;
            }
        }
        self.pose(view);
        true
    }

    /// Shows the panel. Returns whether the picture changed, and a message.
    pub fn show(&mut self, ui: &mut Ui, view: &mut View) -> (bool, Option<Result<String, String>>) {
        let gray = palette(ui).secondary;
        let small = |t: &str| RichText::new(t).size(12.0).color(gray);
        let (mut changed, mut message) = (false, None);
        let wide = vec2(ui.available_width(), 28.0);
        let mut files: Vec<PathBuf> = Vec::new();
        if sized_button(ui, icon::FILM_STRIP, "Open animation...", Kind::Standard, wide).clicked() {
            files = kit::pick_many("Animation", &FILES);
        }
        let own = view.loaded.scene.animations();
        if !own.is_empty() {
            egui::ComboBox::from_id_salt("motion-own").width(wide.x).selected_text("From this car").show_ui(ui, |ui| {
                for (name, location) in own {
                    if ui.selectable_label(false, kit::file_name(Path::new(&name))).clicked() {
                        message = Some(self.open_own(view, &Source::from(&location)));
                        changed = true;
                    }
                }
            });
        }
        for path in files {
            message = Some(self.open(view, &path));
            changed = true;
        }
        if self.clips.is_empty() {
            ui.label(small("Supported: .clipd and .skeld of the newer games, .gr2 of the older ones. The parts of the open car move if their bones have the same names."));
        } else {
            ui.add_space(6.0);
            let before = (self.clip, self.skeleton);
            ui.label(strong("Animation Clip", 13.0));
            egui::ComboBox::from_id_salt("motion-clip").width(wide.x).selected_text(clip_label(&self.clips[self.clip])).show_ui(ui, |ui| {
                for (i, clip) in self.clips.iter().enumerate() {
                    ui.selectable_value(&mut self.clip, i, clip_label(clip));
                }
            });
            if !self.skeletons.is_empty() {
                ui.label(strong("Skeleton", 13.0));
                let name = |s: Option<usize>| s.map_or("Bones of the car", |i| self.skeletons[i].name.as_str());
                egui::ComboBox::from_id_salt("motion-bones").width(wide.x).selected_text(name(self.skeleton)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.skeleton, None, name(None));
                    for i in 0..self.skeletons.len() {
                        ui.push_id(i, |ui| ui.selectable_value(&mut self.skeleton, Some(i), name(Some(i))));
                    }
                });
            }
            if before != (self.clip, self.skeleton) {
                self.connect(view);
                changed = true;
            }
        }
        if sized_button(ui, icon::BONE, "Link skeleton...", Kind::Standard, wide).on_hover_text("A .skeld, .gr2 or _skeleton.modelbin").clicked()
            && let Some(path) = kit::pick("Skeleton", &["skeld", "gr2", "modelbin"])
        {
            message = Some(self.open(view, &path));
            changed = true;
        }
        if self.clips.get(self.clip).is_some() {
            changed |= self.player(ui, view);
        }
        if !self.notes.is_empty() {
            theme::line(ui);
            self.notes.iter().for_each(|n| {
                ui.label(small(n));
            });
        }
        (changed, message)
    }

    /// Opens a file of the car itself. Clips also get the skeleton that belongs to them.
    pub fn open_own(&mut self, view: &mut View, source: &Source) -> Result<String, String> {
        let result = source.read().and_then(|data| self.load(view, &source.name(), &data))?;
        if self.skeletons.is_empty() {
            let own = view.loaded.scene.animations().into_iter().find(|a| a.0.to_lowercase().ends_with(".skeld"));
            if let Some(source) = own.map(|a| Source::from(&a.1))
                && let Err(e) = source.read().and_then(|data| self.load(view, &source.name(), &data))
            {
                self.notes.push(e);
            }
        }
        Ok(result)
    }

    pub fn open(&mut self, view: &mut View, path: &Path) -> Result<String, String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        self.load(view, &kit::file_name(path), &data)
    }

    fn player(&mut self, ui: &mut Ui, view: &mut View) -> bool {
        let gray = palette(ui).secondary;
        let mut changed = false;
        let clip = &self.clips[self.clip];
        let duration = clip.duration.max(0.0);
        ui.label(strong("Track Filter", 13.0));
        let track = self.only.map_or("All Tracks", |i| clip.tracks[i].name.as_str());
        egui::ComboBox::from_id_salt("motion-track").width(ui.available_width()).selected_text(track).show_ui(ui, |ui| {
            changed |= ui.selectable_value(&mut self.only, None, "All Tracks").changed();
            for (i, track) in clip.tracks.iter().enumerate() {
                changed |= ui.push_id(i, |ui| ui.selectable_value(&mut self.only, Some(i), &track.name)).inner.changed();
            }
        });
        ui.add_space(6.0);
        let mut stop = false;
        ui.horizontal(|ui| {
            let (symbol, hint) = if self.playing { (icon::PAUSE, "Pause") } else { (icon::PLAY, "Play") };
            if sized_button(ui, symbol, "", Kind::Accent, vec2(34.0, 28.0)).on_hover_text(hint).clicked() {
                self.playing = !self.playing;
                if self.time >= duration {
                    self.time = 0.0;
                }
            }
            stop = sized_button(ui, icon::STOP, "", Kind::Standard, vec2(34.0, 28.0)).on_hover_text("Back to the start").clicked();
            ui.checkbox(&mut self.repeat, "Repeat");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{:.2}s / {duration:.2}s", self.time)).size(12.0).color(gray));
            });
        });
        let width = ui.available_width();
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = width;
            changed |= ui.add(egui::Slider::new(&mut self.time, 0.0..=duration.max(0.001)).show_value(false)).changed();
        });
        ui.label(RichText::new("Playback Speed").size(12.0));
        ui.add(egui::Slider::new(&mut self.speed, 0.1..=3.0).step_by(0.1).suffix("x"));

        let rig = self.rig.as_ref();
        let known = rig.map_or(0, |r| r.tracks.iter().flatten().count());
        theme::line(ui);
        // Only parts on bones that this clip really moves count, not all that hang somewhere.
        let mut moving = vec![false; rig.map_or(0, |r| r.bones.len())];
        if let Some(rig) = rig {
            for time in [0.25, 0.5, 0.75, 1.0].map(|t| t * duration) {
                for (m, moving) in rig.motion(&rig.pose(clip, time, self.only)).iter().zip(&mut moving) {
                    *moving |= !m.abs_diff_eq(Mat4::IDENTITY, 1e-4);
                }
            }
        }
        let parts = self.parts.iter().filter(|p| moving[p.1]).count();
        ui.label(format!("{known} of {} tracks have a bone. {parts} parts move.", clip.tracks.len()));
        if parts == 0 && !self.parts.is_empty() && moving.contains(&true) {
            let names = rig.map_or(Vec::new(), |r| r.bones.iter().zip(&moving).filter(|b| *b.1).map(|b| b.0.name.as_str()).take(4).collect());
            let text = format!("This clip moves {}, but no part of this car hangs on these bones. Set the bone of the parts in the Modelbin Editor.", names.join(", "));
            ui.label(RichText::new(text).size(12.0).color(gray));
        }
        if self.parts.is_empty() {
            let text = "No part of this car hangs on these bones. Link the skeleton of the car, or open the car the animation was made for.";
            ui.label(RichText::new(text).size(12.0).color(gray));
        }
        egui::CollapsingHeader::new("Bone Matching Details").show(ui, |ui| {
            ScrollArea::vertical().id_salt("motion-match").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                for (track, bone) in clip.tracks.iter().zip(rig.map(|r| r.tracks.as_slice()).unwrap_or_default()) {
                    let parts = self.parts.iter().filter(|p| Some(p.1) == *bone).count();
                    let symbol = if bone.is_some() { icon::CHECK } else { icon::X };
                    ui.label(RichText::new(format!("{symbol}  {} ({parts})", track.name)).size(12.0));
                }
            });
        });
        if stop {
            self.stop(view);
            return true;
        }
        if changed {
            self.pose(view);
        }
        changed
    }

    /// Shows a clip at a time, for pictures.
    #[cfg(test)]
    pub fn show_at(&mut self, view: &mut View, clip: usize, time: f32) {
        self.clip = clip;
        self.connect(view);
        self.time = time;
        self.pose(view);
    }

    /// Opens every part of the car that has the wanted word in its name, for pictures.
    #[cfg(test)]
    pub fn demo(&mut self, view: &mut View, clip: Clip, bones: Vec<forzacreator_formats::model::Bone>, time: f32) {
        view.loaded.scene.models[0].model.bones = bones;
        self.clips.push(clip);
        self.connect(view);
        self.time = time;
        self.pose(view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forzacreator_formats::{
        animation::{Curve, Track},
        geometry::Geometry,
        glam::Vec3,
        model::Bone,
        scene::Scene,
    };

    #[test]
    fn a_clip_moves_the_parts_on_its_bones() {
        let part = |name: &str| Geometry {
            name: name.into(),
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            indices: vec![0, 1, 2],
            ..Geometry::default()
        };
        let mut scene = Scene::from_objects("car", vec![part("door"), part("body")], Path::new("car.obj"));
        scene.models[0].model.meshes[0].bone_name = "door_LF".into();
        let looks = scene.models.iter().enumerate().map(|(i, m)| m.model.meshes.iter().map(|x| scene.look(i, x)).collect()).collect();
        let loaded = crate::loader::Loaded { scene, looks, textures: Default::default(), warnings: Vec::new(), own: Default::default(), shade: Default::default(), damaged: false };
        let mut view = View::new(loaded, Default::default());
        let position = Curve { degree: 1, width: 3, knots: vec![0.0, 2.0], controls: vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0] };
        let clip = Clip { name: "up".into(), duration: 2.0, additive: false, tracks: vec![Track { name: "boneDoorLF".into(), position, ..Track::default() }] };
        let mut panel = MotionPanel::default();
        panel.demo(&mut view, clip, vec![Bone { name: "door_LF".into(), parent: -1, world: Mat4::IDENTITY }], 0.0);
        assert_eq!((panel.parts.len(), view.moved.len()), (1, 0));
        panel.playing = true;
        for _ in 0..5 {
            assert!(panel.advance(&mut view, 0.2));
        }
        assert!(view.transform((0, 0)).w_axis.truncate().abs_diff_eq(Vec3::Y * 0.5, 1e-4));
        assert_eq!(view.transform((0, 1)), Mat4::IDENTITY);
        assert_eq!(view.placed((0, 0)), Mat4::IDENTITY, "exports keep the resting place");
        panel.repeat = false;
        (0..20).for_each(|_| {
            panel.advance(&mut view, 0.2);
        });
        assert_eq!((panel.playing, panel.time), (false, 2.0));
        panel.stop(&mut view);
        assert!(view.moved.is_empty());
    }
}
