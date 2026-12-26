//! Everything opened by the user: models, their placement and a texture lookup.

use crate::{
    Error, Result,
    bundle::{OwnedBundle, tag},
    carbin::{self, CarModel, CarScene},
    colors, err,
    inspect::{Kind, inspect},
    lamps,
    lights::{Lights, Placement, Presets},
    geometry::Geometry,
    material::{Look, Material, Parameter, Value},
    model::{self, Mesh, Model, bounds},
    neon,
    physics::{Definition, Physics},
    texture::Texture,
    tires::{self, NORMALIZED_RIM, WheelSize},
    xml,
    zip::Archive,
};
use glam::{Mat4, Vec2, Vec3};
use std::{
    sync::Mutex,
    collections::HashMap,
    path::{Path, PathBuf},
};

/// One modelbin.
pub struct SceneModel {
    pub path: String,
    pub location: Location,
    pub model: Model,
}

/// Where a file of the scene is stored.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Location {
    File(PathBuf),
    /// Archive and the name inside it
    Zip(PathBuf, String),
}

/// Things besides the models that belong to a car.
#[derive(Default)]
pub struct Extras {
    pub lights: Vec<Placement>,
    /// Lamps of the car by part
    pub own_lamps: Vec<neon::Own>,
    /// Lamps whose lights can be copied
    pub lamps: Vec<lamps::Donor>,
    /// The light file and the one with its settings
    pub light_files: [Option<Location>; 2],
    pub locators: Vec<(String, Mat4)>,
    /// File and place in it, for every light and every locator
    pub light_places: Vec<(Location, usize)>,
    pub locator_places: Vec<(Location, usize)>,
    pub physics: Vec<Definition>,
    /// Paints the factory offers
    pub paints: Vec<colors::Group>,
}

/// A model at its place. A wheel, for example, appears four times.
#[derive(Debug, Clone)]
pub struct Instance {
    pub model: usize,
    pub transform: Mat4,
    pub part: &'static str,
    /// Belongs to the car as it leaves the factory, as opposed to an upgrade part.
    pub stock: bool,
    /// Shadow or distance model, or not used by the car at all.
    pub helper: bool,
    /// Entry in the car's list of models
    pub entry: Option<usize>,
    /// Placement as the car file has it, without the estimated size of wheels
    pub base: Mat4,
    /// A tire: the instance of the wheel it sits on
    pub wheel: Option<usize>,
    /// A rim opened on its own: shown in a real size, saved as it is stored
    pub loose: bool,
}

enum Source {
    Zip { archive: usize, entry: usize },
    File(PathBuf),
}

#[derive(Default)]
pub struct Scene {
    pub title: String,
    pub models: Vec<SceneModel>,
    pub instances: Vec<Instance>,
    pub car: Option<CarScene>,
    pub car_location: Option<Location>,
    pub extras: Extras,
    /// Paths of all textures, sorted.
    pub textures: Vec<String>,
    pub warnings: Vec<String>,
    archives: Vec<(PathBuf, Archive)>,
    /// By normalized path, with the name as written in the file.
    sources: HashMap<String, (String, Source)>,
    base_materials: HashMap<String, Material>,
    /// Folder of the game, for textures and materials all cars share
    game: Option<PathBuf>,
    /// Files of the game that were looked up
    shared: Mutex<HashMap<String, Option<Location>>>,
    /// Wheels stored without their real size
    wheels: Vec<(usize, WheelSize)>,
}

impl Instance {
    fn plain(model: usize, helper: bool) -> Self {
        Self { model, transform: Mat4::IDENTITY, part: "", stock: true, helper, entry: None, base: Mat4::IDENTITY, wheel: None, loose: false }
    }
}

impl Scene {
    /// Opens a car ZIP, a modelbin, a swatchbin or DDS file, or an unpacked folder.
    pub fn open(path: &Path, progress: &dyn Fn(&str)) -> Result<Self> {
        // The car file alone shows nothing; its models lie around it.
        let around = path.parent().filter(|_| path.is_file() && has_extension(&path.to_string_lossy(), "carbin"));
        let path = around.unwrap_or(path);
        let mut scene = Scene {
            title: path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned(),
            ..Default::default()
        };
        if path.is_dir() {
            scene.add_folder(path, path, 0)?;
            scene.load_content(progress)?;
        } else {
            let mut head = Vec::new();
            {
                use std::io::Read;
                std::fs::File::open(path)?.take(4).read_to_end(&mut head)?;
            }
            if has_extension(&scene.title, "zip") || head == b"PK\x03\x04" {
                scene.add_archive(path, Archive::open(path)?);
                scene.load_content(progress)?;
            } else {
                scene.open_file(path)?;
            }
        }
        if scene.models.is_empty() && scene.textures.is_empty() {
            let reason = scene.warnings.first().map(|w| format!(" First problem: {w}")).unwrap_or_default();
            return err(format!("No models or textures found in \"{}\".{reason}", scene.title));
        }
        Ok(scene)
    }

    /// Like [`Scene::open`] for texture tools: models are left out, so large car files open at once.
    pub fn open_textures(path: &Path) -> Result<Self> {
        let title = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        let mut scene = Scene { title, ..Default::default() };
        if path.is_dir() {
            scene.add_folder(path, path, 0)?;
        } else if has_extension(&scene.title, "zip") {
            scene.add_archive(path, Archive::open(path)?);
        } else {
            let data = std::fs::read(path)?;
            if inspect(&data) == Kind::MaybeEncrypted {
                return err(encrypted_message(&scene.title));
            }
            Texture::parse(&data)?;
            let name = scene.title.clone();
            scene.sources.insert(normalize(&name), (name.clone(), Source::File(path.to_owned())));
            scene.textures.push(name);
        }
        scene.textures.sort();
        if scene.textures.is_empty() {
            return err(format!("No textures found in \"{}\"", scene.title));
        }
        Ok(scene)
    }

    /// A scene of plain objects, one model for each. Their materials get a color by name.
    pub fn from_objects(title: &str, objects: Vec<Geometry>, location: &Path) -> Self {
        let mut scene = Self { title: title.into(), ..Self::default() };
        let mut model = Model::default();
        for (number, g) in objects.into_iter().enumerate() {
            let known = model.materials.iter().position(|m| m.name == g.material);
            let material = known.unwrap_or_else(|| {
                model.materials.push(material_by_name(&g.material));
                model.materials.len() - 1
            });
            let (min, max) = bounds(&g.positions);
            model.meshes.push(Mesh {
                number,
                name: g.name,
                transparent: model.materials[material].look("", false, None).transparent,
                material_name: g.material,
                material: Some(material),
                lod_flags: 0x7F,
                shadow: false,
                bone_name: String::new(),
                damaged: None,
                uvs: g.uvs.iter().map(|uv| uv.iter().map(|p| Vec2::new(p.x, 1.0 - p.y)).collect()).collect(),
                positions: g.positions,
                normals: g.normals,
                colors: g.colors,
                indices: g.indices,
                min,
                max,
            });
        }
        scene.models.push(SceneModel { path: title.into(), location: Location::File(location.to_owned()), model });
        scene.instances.push(Instance::plain(0, false));
        scene
    }

    fn open_file(&mut self, path: &Path) -> Result<()> {
        if ["obj", "fbx", "glb", "gltf"].iter().any(|e| has_extension(&self.title, e)) {
            *self = Self::from_objects(&self.title, crate::import::load(path)?, path);
            return Ok(());
        }
        let data = std::fs::read(path)?;
        let name = self.title.clone();
        match inspect(&data) {
            Kind::Bundle | Kind::Dds => {}
            Kind::MaybeEncrypted => return err(encrypted_message(&name)),
            Kind::Empty => return err(format!("\"{name}\" is empty")),
            _ => {
                return err(format!(
                    "\"{name}\" cannot be opened. Supported: car ZIP, modelbin, swatchbin, DDS and unpacked folders"
                ));
            }
        }
        if has_extension(&name, "swatchbin") || has_extension(&name, "dds") {
            Texture::parse(&data)?; // report errors right away
            self.sources.insert(normalize(&name), (name.clone(), Source::File(path.to_owned())));
            self.textures.push(name);
            return Ok(());
        }
        let model = model::parse(&data)?;
        self.push_model(name, Location::File(path.to_owned()), model);
        self.add_loose(0, false);
        // Textures next to the model, as in an unpacked car folder.
        if let Some(folder) = path.parent() {
            let _ = self.add_folder(folder, folder, 0);
        }
        self.sources.retain(|key, _| !key.ends_with(".modelbin") && !key.ends_with(".carbin"));
        Ok(())
    }

    fn add_folder(&mut self, root: &Path, folder: &Path, depth: usize) -> Result<()> {
        const MAX_DEPTH: usize = 12;
        const MAX_FILES: usize = 50_000;
        for entry in std::fs::read_dir(folder)?.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && depth < MAX_DEPTH {
                let _ = self.add_folder(root, &path, depth + 1); // unreadable subfolders are left out
            } else if kind.is_file() {
                let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                if is_relevant(&name) && self.sources.len() < MAX_FILES {
                    self.register(name, Source::File(path));
                }
            }
        }
        Ok(())
    }

    fn add_archive(&mut self, path: &Path, archive: Archive) {
        let index = self.archives.len();
        let names: Vec<_> = archive.entries.iter().map(|e| e.name.clone()).enumerate().collect();
        self.archives.push((path.to_owned(), archive));
        for (entry, name) in names {
            if is_relevant(&name) {
                self.register(name, Source::Zip { archive: index, entry });
            }
        }
    }

    fn register(&mut self, name: String, source: Source) {
        if has_extension(&name, "swatchbin") {
            self.textures.push(name.clone());
        }
        self.sources.insert(normalize(&name), (name, source));
    }

    fn location(&self, source: &Source) -> Location {
        match source {
            Source::File(path) => Location::File(path.clone()),
            Source::Zip { archive, entry } => {
                let (path, archive) = &self.archives[*archive];
                Location::Zip(path.clone(), archive.entries[*entry].name.clone())
            }
        }
    }

    fn read(&self, source: &Source) -> Result<Vec<u8>> {
        match source {
            Source::File(path) => Ok(std::fs::read(path)?),
            Source::Zip { archive, entry } => {
                let archive = &self.archives[*archive].1;
                archive.extract(&archive.entries[*entry])
            }
        }
    }

    fn keys(&self, extension: &str) -> Vec<String> {
        let mut keys: Vec<_> = self.sources.keys().filter(|k| has_extension(k, extension)).cloned().collect();
        keys.sort();
        keys
    }

    fn load_content(&mut self, progress: &dyn Fn(&str)) -> Result<()> {
        self.textures.sort();
        let keys = self.keys("modelbin");
        for (i, key) in keys.iter().enumerate() {
            progress(&format!("{}/{}  {}", i + 1, keys.len(), file_name(key)));
            let (name, source) = &self.sources[key];
            let (name, location) = (name.clone(), self.location(source));
            let loaded = self.read(source).and_then(|data| match inspect(&data) {
                Kind::MaybeEncrypted => err(encrypted_message(file_name(key))),
                _ => model::parse(&data),
            });
            match loaded {
                Ok(model) => self.push_model(name, location, model),
                Err(e) => self.warnings.push(format!("{}: {e}", file_name(key))),
            }
        }

        for key in self.keys("carbin") {
            match self.read(&self.sources[&key].1).and_then(|data| carbin::parse(&data)) {
                // Some cars have several scenes (e.g. a low detail one); the largest is the car.
                Ok(car) if self.car.as_ref().is_none_or(|c| c.models.len() < car.models.len()) => {
                    self.car_location = Some(self.location(&self.sources[&key].1));
                    self.car = Some(car);
                }
                Ok(_) => {}
                Err(e) => self.warnings.push(format!("{}: {e}", file_name(&key))),
            }
        }
        self.load_extras();
        self.place_models();
        Ok(())
    }

    /// Lights, locators and collision shapes. A file that cannot be read is only noted.
    fn load_extras(&mut self) {
        let mut keys: Vec<_> = self.sources.keys().filter(|k| is_extra(k) && file_name(k) != MASKS).cloned().collect();
        keys.sort();
        for key in keys {
            let result = self.read(&self.sources[&key].1).and_then(|data| {
                if has_extension(&key, "xml") {
                    let found = locators(&data)?;
                    let file = self.location(&self.sources[&key].1);
                    self.extras.locator_places.extend((0..found.len()).map(|i| (file.clone(), i)));
                    self.extras.locators.extend(found);
                } else if file_name(&key) == PAINTS {
                    let bundle = OwnedBundle::parse(&data)?;
                    if let Some(blob) = bundle.blobs.iter().find(|b| b.tag == tag::MANUFACTURER_COLORS) {
                        self.extras.paints = colors::Colors::parse(blob)?.groups;
                    }
                } else if file_name(&key).contains("physics") {
                    self.extras.physics.extend(Physics::parse(&data)?.definitions);
                } else {
                    let presets = file_name(&key).contains("preset");
                    self.extras.light_files[usize::from(presets)] = Some(self.location(&self.sources[&key].1));
                    if presets {
                        return Ok(());
                    }
                    let lights = Lights::parse(&data)?.lights;
                    let file = self.location(&self.sources[&key].1);
                    self.extras.light_places.extend((0..lights.len()).map(|i| (file.clone(), i)));
                    self.extras.lights.extend(lights.iter().map(|l| l.placement));
                }
                Ok(())
            });
            if let Err(e) = result {
                self.warnings.push(format!("{}: {e}", file_name(&key)));
            }
        }
        if let [Some(lights), Some(presets)] = &self.extras.light_files {
            let read = |l: &Location| self.sources.values().find(|s| self.location(&s.1) == *l).and_then(|s| self.read(&s.1).ok());
            let lights = read(lights).and_then(|d| Lights::parse(&d).ok());
            if let (Some(lights), Some(presets)) = (lights, read(presets).and_then(|d| Presets::parse(&d).ok())) {
                self.extras.own_lamps = neon::own_lamps(&lights, &presets);
                self.extras.lamps = lamps::donors(&lights, &presets);
            }
        }
    }

    fn push_model(&mut self, path: String, location: Location, model: Model) {
        self.warnings.extend(model.warnings.iter().map(|w| format!("{}: {w}", file_name(&path))));
        for base in model.materials.iter().filter_map(|m| m.base.clone()) {
            let key = normalize(&base);
            if !self.base_materials.contains_key(&key)
                && let Some(material) =
                    self.find_source(&base).and_then(|s| self.read(s).ok()).and_then(|d| Material::parse(&d).ok())
            {
                self.base_materials.insert(key, material);
            }
        }
        self.models.push(SceneModel { path, location, model });
    }

    fn place_models(&mut self) {
        let mut used = vec![false; self.models.len()];
        if let Some(car) = self.car.take() {
            let mut missing = 0;
            for (entry, part) in car.models.iter().enumerate() {
                let Some(model) = self.find_model(&part.path) else {
                    missing += 1;
                    continue;
                };
                used[model] = true;
                let base = self.placement(part, model);
                let own = part.transform.is_finite() && !part.transform.abs_diff_eq(Mat4::IDENTITY, 1e-4);
                let transform = if own && !part.on_root_bone() { base * self.wheel_scale(&car, part, model) } else { base };
                self.instances.push(Instance {
                    model,
                    transform,
                    part: part.part,
                    stock: part.stock,
                    helper: part.is_helper() || is_proxy(&part.path),
                    // Parts on the root bone ignore the placement in the car file.
                    entry: (!part.on_root_bone()).then_some(entry),
                    base,
                    wheel: None,
                    loose: false,
                });
                if let Some(size) = self.wheel_size(&car, part, model) {
                    self.wheels.push((self.instances.len() - 1, size));
                }
            }
            if missing > 0 {
                self.warnings.push(format!(
                    "{missing} parts of the car are not in this file, for example shared parts from the game's library"
                ));
            }
            self.car = Some(car);
        }
        let has_car = !self.instances.is_empty();
        for (model, used) in used.into_iter().enumerate() {
            if !used {
                let helper = has_car || is_proxy(&self.models[model].path);
                self.add_loose(model, helper);
            }
        }
    }

    /// Same rules as the original viewer: a model's own transform is its full placement in the car;
    /// models without one sit at the rest pose of their bone.
    fn placement(&self, part: &CarModel, model: usize) -> Mat4 {
        if part.on_root_bone() {
            return Mat4::IDENTITY;
        }
        let own = part.transform;
        if own.is_finite() && !own.abs_diff_eq(Mat4::IDENTITY, 1e-4) {
            return own;
        }
        let own_bones = &self.models[model].model.bones;
        let bones = if own_bones.is_empty() {
            self.models.iter().map(|m| &m.model.bones).find(|b| !b.is_empty()).unwrap_or(own_bones)
        } else {
            own_bones
        };
        let bone = bones
            .iter()
            .find(|b| !part.bone_name.trim().is_empty() && b.name.eq_ignore_ascii_case(&part.bone_name))
            .or_else(|| bones.get(usize::try_from(part.bone_id).ok()?));
        bone.map(|b| b.world).filter(|m| m.is_finite()).unwrap_or(Mat4::IDENTITY)
    }

    /// FH6 stores rims 1 m wide for an 11 inch wheel; the real size is in the encrypted car database.
    /// As in the original viewer it is estimated from the brake rotor behind the rim.
    fn wheel_size(&self, car: &CarScene, part: &CarModel, model: usize) -> Option<WheelSize> {
        if !part.path.to_ascii_lowercase().contains("wheel") || !(0.12..0.16).contains(&self.radius(model)) {
            return None;
        }
        let rotor = car.models.iter().find(|m| {
            m.bone_name.eq_ignore_ascii_case(&part.bone_name) && m.path.to_ascii_lowercase().contains("rotor")
        });
        let radius = rotor.and_then(|r| self.find_model(&r.path)).map(|m| self.radius(m));
        let offset = rotor.map(|r| (r.transform.w_axis.x - part.transform.w_axis.x).abs());
        Some(WheelSize::estimate(radius, offset))
    }

    /// A model without a car. Rims are stored 1 m wide, so they get the size of a common 20 inch wheel.
    fn add_loose(&mut self, model: usize, helper: bool) {
        self.instances.push(Instance::plain(model, helper));
        let points = || self.models[model].model.meshes.iter().filter(|m| !m.shadow).flat_map(|m| &m.positions);
        let (min, max) = points().fold((f32::MAX, f32::MIN), |r, p| (r.0.min(p.x), r.1.max(p.x)));
        if helper || !(0.13..0.15).contains(&self.radius(model)) || !(0.85..1.15).contains(&(max - min)) || min < -0.15 {
            return;
        }
        let size = WheelSize { rim_radius: 10.0 * tires::INCH, rim_width: 0.26 };
        let radial = size.rim_radius / NORMALIZED_RIM;
        // It stands on the ground beside the ones before it.
        let place = Vec3::new(0.0, size.tire_radius(), self.wheels.len() as f32 * -0.85);
        let base = Mat4::from_translation(place);
        let at = self.instances.len() - 1;
        let instance = &mut self.instances[at];
        instance.transform = base * Mat4::from_scale(Vec3::new(size.rim_width, radial, radial));
        (instance.base, instance.loose, instance.part) = (base, true, "Rim");
        self.wheels.push((at, size));
    }

    fn wheel_scale(&self, car: &CarScene, part: &CarModel, model: usize) -> Mat4 {
        self.wheel_size(car, part, model).map_or(Mat4::IDENTITY, |size| {
            let radial = size.rim_radius / NORMALIZED_RIM;
            Mat4::from_scale(Vec3::new(size.rim_width, radial, radial))
        })
    }

    /// Puts tires on the wheels: the model of the game, or a plain one. They are only shown and never saved.
    pub fn add_tires(&mut self, game: Option<&Path>) {
        if self.wheels.is_empty() {
            return;
        }
        let shared = game.and_then(tires::find).and_then(|path| match tires::load(&path) {
            Ok(model) => Some((path, model)),
            Err(e) => {
                self.warnings.push(format!("Tires: {e}. A plain tire is shown."));
                None
            }
        });
        let (path, template) = shared.unwrap_or_else(|| {
            let mut scene = Self::from_objects("tire", vec![tires::plain()], Path::new("tire"));
            (PathBuf::from("tire"), scene.models.remove(0).model)
        });
        let mut sizes: Vec<(WheelSize, usize)> = Vec::new();
        for (wheel, size) in std::mem::take(&mut self.wheels) {
            let known = sizes.iter().find(|s| s.0 == size).map(|s| s.1);
            let model = known.unwrap_or_else(|| {
                let mut model = template.clone();
                for mesh in &mut model.meshes {
                    mesh.positions.iter_mut().for_each(|p| *p = size.fit(*p));
                    mesh.normals.iter_mut().for_each(|n| *n = size.fit_normal(*n));
                    mesh.damaged = None;
                    (mesh.min, mesh.max) = bounds(&mesh.positions);
                }
                self.models.push(SceneModel { path: "tire".into(), location: Location::File(path.clone()), model });
                sizes.push((size, self.models.len() - 1));
                self.models.len() - 1
            });
            let (transform, part, stock) = (self.instances[wheel].base, self.instances[wheel].part, self.instances[wheel].stock);
            self.instances.push(Instance { transform, part, stock, wheel: Some(wheel), ..Instance::plain(model, false) });
        }
    }

    /// Largest distance from the wheel axis (X).
    fn radius(&self, model: usize) -> f32 {
        let points = self.models[model].model.meshes.iter().filter(|m| !m.shadow).flat_map(|m| &m.positions);
        points.map(|p| p.y.hypot(p.z)).fold(0.0, f32::max)
    }

    fn find_model(&self, path: &str) -> Option<usize> {
        let wanted = normalize(path);
        if wanted.is_empty() {
            return None;
        }
        let same = |m: &SceneModel| paths_match(&normalize(&m.path), &wanted);
        self.models
            .iter()
            .position(same)
            .or_else(|| self.models.iter().position(|m| file_name(&normalize(&m.path)) == file_name(&wanted)))
    }

    /// By full path, then by path ending, then by file name alone.
    fn find_source(&self, path: &str) -> Option<&Source> {
        let wanted = normalize(path);
        if let Some((_, source)) = self.sources.get(&wanted) {
            return Some(source);
        }
        let mut keys: Vec<_> = self.sources.keys().filter(|k| file_name(k) == file_name(&wanted)).collect();
        keys.sort();
        let best = keys.iter().find(|k| paths_match(k, &wanted)).or(keys.first())?;
        self.sources.get(*best).map(|(_, source)| source)
    }

    /// Files with animations and skeletons that come with the car
    pub fn animations(&self) -> Vec<(String, Location)> {
        let keys = ["clipd", "skeld", "gr2"].into_iter().flat_map(|e| self.keys(e));
        keys.map(|k| (self.sources[&k].0.clone(), self.location(&self.sources[&k].1))).collect()
    }

    /// The file Masks.xml of the car, for liveries
    pub fn livery_masks(&self) -> Option<Result<xml::Node>> {
        let data = self.read(self.find_source(MASKS)?);
        Some(data.and_then(|d| if crate::bxml::is_bxml(&d) { crate::bxml::parse(&d) } else { xml::parse(&xml::decode_text(&d)?) }))
    }

    /// Reads textures and materials the car does not bring along from the game.
    pub fn use_game(&mut self, game: Option<&Path>) {
        self.game = game.map(Path::to_owned);
        self.shared = Mutex::default();
        let bases: Vec<String> = self.models.iter().flat_map(|m| &m.model.materials).filter_map(|m| m.base.clone()).collect();
        for base in bases {
            let key = normalize(&base);
            if !self.base_materials.contains_key(&key)
                && let Some(material) = self.of_game(&base).and_then(|l| read_location(&l).ok()).and_then(|d| Material::parse(&d).ok())
            {
                self.base_materials.insert(key, material);
            }
        }
    }

    fn of_game(&self, path: &str) -> Option<Location> {
        let root = self.game.as_ref()?;
        let key = normalize(path);
        if let Some(known) = self.shared.lock().ok()?.get(&key) {
            return known.clone();
        }
        // Paths of the game start in its folder "media".
        let bare = key.trim_start_matches("game:/").trim_start_matches('/');
        let places = [bare.to_owned(), format!("media/{bare}")];
        let found = places.iter().find_map(|p| crate::assets::locate(root, p)).map(|(file, entry)| match entry {
            Some(entry) => Location::Zip(file, entry),
            None => Location::File(file),
        });
        self.shared.lock().ok()?.insert(key, found.clone());
        found
    }

    pub fn has_texture(&self, path: &str) -> bool {
        self.find_source(path).is_some() || self.of_game(path).is_some()
    }
    /// The texture comes from the folder of the game and not from the opened file.
    pub fn is_shared_texture(&self, path: &str) -> bool {
        self.find_source(path).is_none() && self.of_game(path).is_some()
    }

    pub fn texture_location(&self, path: &str) -> Option<Location> {
        self.find_source(path).map(|s| self.location(s)).or_else(|| self.of_game(path))
    }

    pub fn load_texture(&self, path: &str) -> Result<Texture> {
        let data = match self.find_source(path) {
            Some(source) => self.read(source)?,
            None => read_location(&self.of_game(path).ok_or_else(|| Error(format!("Texture not in this file: {path}")))?)?,
        };
        if inspect(&data) == Kind::MaybeEncrypted {
            return err(encrypted_message(file_name(path)));
        }
        Texture::parse(&data)
    }

    /// Parts of the car the player can exchange
    pub fn kits(&self) -> &[crate::carbin::Kit] {
        self.car.as_ref().map_or(&[], |c| &c.kits)
    }

    /// Shows other versions of some parts: numbers of kits with their options.
    pub fn wear(&mut self, chosen: &std::collections::BTreeMap<usize, usize>) {
        let Some(car) = &self.car else { return };
        for (kit, option) in chosen {
            let Some((kit, option)) = car.kits.get(*kit).and_then(|k| Some((k, k.options.get(*option)?))) else { continue };
            for instance in &mut self.instances {
                // A tire belongs to its wheel, which has the entry.
                if let Some(entry) = instance.entry.filter(|e| kit.options.iter().any(|o| o.models.contains(e))) {
                    instance.stock = option.models.contains(&entry);
                }
            }
        }
    }

    /// Texture with the baked shadows of a model, as the car names it
    pub fn shade_of(&self, model: &str) -> Option<String> {
        let wanted = normalize(model);
        let car = self.car.as_ref()?;
        car.models.iter().find(|m| !m.shade.is_empty() && paths_match(&normalize(&m.path), &wanted)).map(|m| m.shade.clone())
    }

    pub fn look(&self, model: usize, mesh: &Mesh) -> Look {
        let materials = &self.models[model].model.materials;
        let fallback = Material { name: mesh.material_name.clone(), ..Default::default() };
        let material = mesh.material.and_then(|i| materials.get(i)).unwrap_or(&fallback);
        let base = material.base.as_ref().and_then(|b| self.base_materials.get(&normalize(b)));
        let mut look = material.look(&mesh.name, mesh.transparent, base);
        // The bare metal of a rim is turned on a lathe.
        if !look.badge && file_name(&self.models[model].path).to_ascii_lowercase().contains("wheel") {
            use crate::material::Finish;
            let made = material.base.as_deref().unwrap_or("").to_ascii_lowercase();
            // Nuts and caps of hard plastic have a satin shine.
            if look.finish == Finish::Plain && made.ends_with("plastic.materialbin") {
                look.finish = Finish::Painted;
                look.maps.roughness.get_or_insert(0.3);
            }
            if look.finish == Finish::Metal && made.ends_with("aluminum.materialbin") {
                look.finish = Finish::Machined;
            }
        }
        look
    }
}

fn read_location(location: &Location) -> Result<Vec<u8>> {
    match location {
        Location::File(path) => Ok(std::fs::read(path)?),
        Location::Zip(path, name) => {
            let archive = Archive::open(path)?;
            let entry = archive.find(name).ok_or_else(|| Error(format!("{name} is no longer in the archive")))?;
            archive.extract(entry)
        }
    }
}

/// Bounds of placed meshes.
pub fn placed_bounds<'a>(meshes: impl Iterator<Item = (&'a Mesh, Mat4)>) -> Option<(Vec3, Vec3)> {
    let mut corners = Vec::new();
    for (mesh, transform) in meshes {
        for i in 0..8 {
            let pick = |bit: usize, lo: f32, hi: f32| if i >> bit & 1 == 0 { lo } else { hi };
            corners.push(transform.transform_point3(Vec3::new(
                pick(0, mesh.min.x, mesh.max.x),
                pick(1, mesh.min.y, mesh.max.y),
                pick(2, mesh.min.z, mesh.max.z),
            )));
        }
    }
    (!corners.is_empty()).then(|| bounds(&corners))
}

fn encrypted_message(name: &str) -> String {
    format!(
        "\"{name}\" appears to be encrypted (TransformIT). Files taken directly from the game folder \
         must be decrypted with an external tool first"
    )
}

fn is_relevant(name: &str) -> bool {
    ["modelbin", "carbin", "swatchbin", "materialbin", "clipd", "skeld", "gr2"].iter().any(|e| has_extension(name, e)) || is_extra(name)
}

/// Colors for models from 3D programs, so rubber is black and lamps are bright.
fn material_by_name(name: &str) -> Material {
    const COLORS: [(&str, [f32; 3]); 11] = [
        ("rubber", [0.016; 3]),
        ("tire", [0.016; 3]),
        ("tyre", [0.016; 3]),
        ("taillight", [0.55, 0.02, 0.03]),
        ("light", [0.92, 0.94, 0.98]),
        ("chrome", [0.85; 3]),
        ("rim", [0.52, 0.53, 0.55]),
        ("wheel", [0.52, 0.53, 0.55]),
        ("black", [0.03; 3]),
        ("interior", [0.12; 3]),
        ("plastic", [0.09; 3]),
    ];
    const DIFFUSE_COLOR: u32 = 0x53A9_46B6;
    let lower = name.to_lowercase();
    let color = COLORS.iter().find(|c| lower.contains(c.0)).map(|c| Vec3::from(c.1));
    let color = color.filter(|_| !lower.contains("carpaint"));
    let parameters = color.map(|c| Parameter { hash: DIFFUSE_COLOR, value: Value::Vector(c.extend(1.0)) });
    Material { name: name.into(), base: None, parameters: parameters.into_iter().collect() }
}

/// Where the sides of a livery lie on the car
const MASKS: &str = "masks.xml";
const PAINTS: &str = "manufacturercolors.bin";

fn is_extra(name: &str) -> bool {
    let leaf = file_name(name).to_ascii_lowercase();
    leaf.ends_with(".bin") && (leaf.contains("light") || leaf.contains("physicsdefinition"))
        || leaf.ends_with(".xml") && leaf.contains("locator")
        || leaf == MASKS
        || leaf == PAINTS
}

/// Names and placements from a locators file. The game writes names such as "<root>" without escaping them.
fn locators(data: &[u8]) -> Result<Vec<(String, Mat4)>> {
    let mut quoted = false;
    let text: String = xml::decode_text(data)?
        .chars()
        .map(|c| {
            quoted ^= c == '"';
            match c {
                '<' if quoted => "&lt;".to_owned(),
                '>' if quoted => "&gt;".to_owned(),
                c => c.to_string(),
            }
        })
        .collect();
    let root = xml::parse(&text)?;
    let mut found = Vec::new();
    root.walk(&mut |node| {
        let Some(place) = node.child("SceneTransform") else { return };
        let number = |r: usize, c: usize| {
            place.attribute(&format!("value._{}{}", r + 1, c + 1)).and_then(|v| v.trim().parse().ok()).unwrap_or(0.0)
        };
        let matrix = Mat4::from_cols_array(&std::array::from_fn(|i| number(i / 4, i % 4)));
        let name = node.child("Name").and_then(|n| n.attribute("value")).unwrap_or_default();
        found.push((name.to_owned(), matrix));
    });
    Ok(found)
}

/// Gives locators another place, by their number in the file. Everything else stays as it is, letter by letter.
pub fn move_locators(data: &[u8], places: &HashMap<usize, Mat4>) -> Result<Vec<u8>> {
    let (mark, wide) = match data {
        [0xEF, 0xBB, 0xBF, ..] => (3, false),
        [0xFF, 0xFE, ..] => (2, true),
        [0xFE, 0xFF, ..] => return err("This kind of text file cannot be written"),
        _ => (0, false),
    };
    let text = xml::decode_text(data)?;
    let (mut out, mut rest, mut number) = (String::new(), text.as_str(), 0);
    while let Some(start) = rest.find("<SceneTransform") {
        let end = start + rest[start..].find('>').ok_or_else(|| crate::Error("The file with the locators is damaged".into()))?;
        let mut tag = rest[start..end].to_owned();
        if let Some(place) = places.get(&number) {
            for (i, value) in place.to_cols_array().into_iter().enumerate() {
                let name = format!("value._{}{}=\"", i / 4 + 1, i % 4 + 1);
                let from = tag.find(&name).map(|p| p + name.len());
                let to = from.and_then(|f| Some(f + tag[f..].find('"')?));
                let (Some(from), Some(to)) = (from, to) else { return err("A locator has no complete placement") };
                tag.replace_range(from..to, &format!("{value:.6}"));
            }
        }
        out += &rest[..start];
        out += &tag;
        rest = &rest[end..];
        number += 1;
    }
    out += rest;
    let mut bytes = data[..mark].to_vec();
    if wide {
        bytes.extend(out.encode_utf16().flat_map(u16::to_le_bytes));
    } else {
        bytes.extend(out.bytes());
    }
    Ok(bytes)
}

fn is_proxy(path: &str) -> bool {
    file_name(path).to_ascii_lowercase().contains("proxy")
}

fn has_extension(name: &str, extension: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case(extension))
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Lower case, forward slashes, without the "game:\" prefix.
fn normalize(path: &str) -> String {
    let path = path.trim().replace('\\', "/").to_ascii_lowercase();
    let path = path.strip_prefix("game:").unwrap_or(&path);
    path.trim_start_matches('/').to_owned()
}

fn paths_match(a: &str, b: &str) -> bool {
    let ends = |long: &str, short: &str| long.strip_suffix(short).is_some_and(|rest| rest.is_empty() || rest.ends_with('/'));
    !a.is_empty() && !b.is_empty() && (ends(a, b) || ends(b, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rim_alone_gets_a_real_size_and_a_tire() {
        let mut rim = tires::plain();
        let size = NORMALIZED_RIM / 0.2246;
        rim.positions.iter_mut().for_each(|p| (p.y, p.z) = (p.y * size, p.z * size));
        let mut scene = Scene::from_objects("rim", vec![rim], Path::new("rim"));
        scene.instances.clear();
        scene.add_loose(0, false);
        let instance = &scene.instances[0];
        assert!(instance.loose);
        // 20 inches across and standing on the ground
        let top = instance.transform.transform_vector3(Vec3::new(0.0, NORMALIZED_RIM, 0.0));
        assert!((top.y - 0.254).abs() < 1e-4);
        scene.add_tires(None);
        let tire = &scene.instances[1];
        let points = &scene.models[tire.model].model.meshes[0].positions;
        let low = points.iter().map(|p| tire.transform.transform_point3(*p).y).fold(f32::MAX, f32::min);
        assert!(tire.wheel == Some(0) && low.abs() < 0.002, "{low}");
    }
}
