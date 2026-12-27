//! Cars of San Andreas and MTA: a DFF with its TXD.

use super::{Area, Car, Design, Game, Part, Surface, livery, patterns::Finish, wheel};
use crate::kit;
use torqsmith_formats::{
    geometry::Geometry,
    glam::Mat4,
    gtasa::{dff::{self, Dff}, txd::Txd},
};
use std::{collections::BTreeSet, path::{Path, PathBuf}, sync::Arc};

pub struct SanAndreas;

/// Colors in the picture for the paints the game chooses
const SHOWN: [[u8; 3]; 4] = [[190, 24, 30], [235, 235, 235], [40, 44, 52], [150, 150, 155]];

fn area(frame: &str, m: &dff::Material) -> Area {
    let (frame, texture) = (frame.to_lowercase(), m.texture.as_deref().unwrap_or("").to_lowercase());
    let has = |words: &[&str]| words.iter().any(|w| texture.contains(w));
    if dff::LAMPS.iter().any(|l| l.0 == m.color[..3]) || has(&["vehiclelight", "headlight", "taillight"]) {
        Area::Lamps
    } else if has(&["carplate", "carpback", "plate"]) {
        Area::Plate
    } else if frame.starts_with("wheel") {
        // Rubber without a picture is nearly black.
        if has(&["tyre", "tire", "tread", "rubber"]) || m.texture.is_none() && m.color[..3].iter().all(|c| *c < 48) { Area::Tires } else { Area::Rims }
    } else if m.color[3] < 250 || frame.contains("windscreen") && m.color[3] < 255 || has(&["glass", "window"]) {
        Area::Glass
    } else if has(&["interior", "seat", "steer", "dash", "inside", "cabin", "leather"]) || ["interior", "steer", "seat", "dash"].iter().any(|w| frame.contains(w)) {
        Area::Interior
    } else if dff::PAINT.iter().any(|p| p.0 == m.color[..3]) {
        Area::Body
    } else {
        Area::Other
    }
}

/// The TXD next to a model: of the same name, or the only one in the folder
pub fn beside(path: &Path) -> Vec<PathBuf> {
    let Some(folder) = path.parent() else { return Vec::new() };
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let all: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| kit::has_extension(p, "txd")).collect();
    let named = |name: &str| all.iter().find(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == name)).cloned();
    let own = named(&stem).or_else(|| (all.len() == 1).then(|| all[0].clone()));
    // The textures all cars share
    own.into_iter().chain(named("vehicle").filter(|_| stem != "vehicle")).collect()
}

fn read_dff(path: &Path) -> Result<Dff, String> {
    Dff::read(&std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| format!("{}: {e}", kit::file_name(path)))
}

fn surfaces(dff: &Dff) -> (Vec<Surface>, Vec<(usize, usize)>) {
    let (mut surfaces, mut keys) = (Vec::new(), Vec::new());
    for atomic in &dff.atomics {
        let frame = &dff.frames[atomic.frame].name;
        for (number, m) in dff.meshes[atomic.mesh].materials.iter().enumerate() {
            if keys.contains(&(atomic.mesh, number)) {
                continue;
            }
            keys.push((atomic.mesh, number));
            let slot = dff::role(m.color);
            let paint = dff::PAINT.iter().position(|p| p.0 == m.color[..3]);
            // Marked lamps are white in the game.
            let color = paint.map_or(if slot.is_some() { [255; 3] } else { [m.color[0], m.color[1], m.color[2]] }, |i| SHOWN[i]);
            let name = format!("{frame} {}{}", number + 1, m.texture.as_ref().map(|t| format!(", {t}")).unwrap_or_default());
            surfaces.push(Surface { name, area: area(frame, m), color, alpha: m.color[3], texture: m.texture.clone(), finish: Finish::Stock, slot });
        }
    }
    (surfaces, keys)
}

/// Reads a model with the textures beside it and in `extra`.
pub fn read(path: &Path, extra: &[PathBuf]) -> Result<Car, String> {
    let dff = read_dff(path)?;
    let (surfaces, keys) = surfaces(&dff);
    let mut car = Car { title: kit::file_name(path), path: path.into(), surfaces, ..Car::default() };
    let files = beside(path);
    if files.is_empty() && extra.is_empty() {
        car.notes.push("There is no TXD with textures next to the model.".into());
    }
    let wanted: BTreeSet<String> = car.surfaces.iter().filter_map(|s| s.texture.as_ref()).map(|t| t.to_lowercase()).collect();
    for file in files.iter().chain(extra) {
        let txd = std::fs::read(file).map_err(|e| e.to_string()).and_then(|d| Txd::read(&d).map_err(|e| e.to_string()));
        let txd = match txd {
            Ok(txd) => txd,
            Err(e) => {
                car.notes.push(format!("{}: {e}", kit::file_name(file)));
                continue;
            }
        };
        for entry in txd.entries().into_iter().flatten() {
            let name = entry.name.to_lowercase();
            if !car.pictures.contains_key(&name) && let Ok(image) = txd.picture(&name) {
                car.pictures.insert(name, Arc::new(image));
            }
        }
    }
    let missing: Vec<&String> = wanted.iter().filter(|w| !car.pictures.contains_key(*w)).collect();
    if !missing.is_empty() {
        let names = missing.iter().take(6).map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
        car.notes.push(format!("{} textures are not in these files: {names}. The ones all cars share are in models/generic/vehicle.txd of the game; add it here.", missing.len()));
    }
    // Wheels appear at every place; the triangles stay around their frame.
    let placed = dff.placed();
    let mut seen = std::collections::HashMap::<(usize, usize), usize>::new();
    for p in placed {
        let index = seen.entry((p.mesh, p.copy)).or_insert(0);
        *index += 1;
        let surface = keys.iter().position(|k| *k == (p.mesh, p.material)).unwrap_or(0);
        if car.surfaces.is_empty() {
            car.surfaces.push(Surface { name: "Model".into(), area: Area::Other, color: [200; 3], alpha: 255, texture: None, finish: Finish::Stock, slot: None });
        }
        let wheel = p.name.to_lowercase().starts_with("wheel");
        // The place of a wheel is found from its corners, so that a new one can stand there.
        let mut geometry = p.geometry;
        let local = dff.pieces(p.mesh).into_iter().find(|x| x.1 == p.material).map(|x| x.0);
        let place = if wheel { local.as_ref().and_then(|l| placement(l, &geometry)) } else { None };
        if let (Some(_), Some(local)) = (place, local) {
            geometry = local;
        }
        car.parts.push(Part { name: p.name, surface, geometry, place: place.unwrap_or(Mat4::IDENTITY), hidden: p.hidden, wheel: wheel && place.is_some() });
    }
    if car.parts.is_empty() {
        return Err("The model has no triangles".into());
    }
    Ok(car)
}

/// The placement that brings one copy of a mesh to the other
fn placement(from: &Geometry, to: &Geometry) -> Option<Mat4> {
    use torqsmith_formats::glam::{Mat3, Vec3};
    let a = &from.positions;
    let base = |p: &[Vec3], i: usize, j: usize, k: usize| Mat3::from_cols(p[j] - p[i], p[k] - p[i], (p[j] - p[i]).cross(p[k] - p[i]));
    let far = |i: usize| (0..a.len()).max_by(|x, y| a[*x].distance(a[i]).total_cmp(&a[*y].distance(a[i])));
    if a.len() < 3 || a.len() != to.positions.len() {
        return None;
    }
    let j = far(0)?;
    let area = |k: usize| (a[j] - a[0]).cross(a[k] - a[0]).length();
    let k = (0..a.len()).max_by(|x, y| area(*x).total_cmp(&area(*y)))?;
    if area(k) < 1e-8 {
        return None;
    }
    let turn = base(&to.positions, 0, j, k) * base(a, 0, j, k).inverse();
    let place = Mat4::from_translation(to.positions[0] - turn * a[0]) * Mat4::from_mat3(turn);
    place.is_finite().then_some(place)
}

/// The material of the game for a surface
fn material(old: Option<&dff::Material>, was: Option<&Surface>, now: &Surface) -> dff::Material {
    let mut m = old.cloned().unwrap_or(dff::Material { color: [255; 4], texture: None, mask: None, light: [1.0; 3], reflection: 0.0, specular: 0.0 });
    if let Some(slot) = now.slot {
        if let Some(mark) = dff::PAINT.iter().chain(&dff::LAMPS).find(|p| p.1 == slot) {
            m.color = [mark.0[0], mark.0[1], mark.0[2], now.alpha];
        }
    } else if was.is_none_or(|w| w.color != now.color || w.alpha != now.alpha || w.slot.is_some()) {
        m.color = [now.color[0], now.color[1], now.color[2], now.alpha];
    }
    m.texture = now.texture.clone();
    if now.finish != Finish::Stock {
        let (reflection, specular, _) = now.finish.shine();
        (m.reflection, m.specular) = (reflection, specular);
        m.light = if now.finish == Finish::Chrome { [0.9, 1.0, 0.6] } else { [1.0, specular, 1.0] };
        m.texture = now.finish.picture_name().or_else(|| was.map_or(now.texture.clone(), |w| if w.texture != now.texture { now.texture.clone() } else { w.texture.clone() }));
    }
    m
}

pub fn write(car: &Car, design: &Design, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let say = |e: torqsmith_formats::Error| e.to_string();
    let mut dff = read_dff(&car.path)?;
    let (_, keys) = surfaces(&dff);
    let mut pictures = design.pictures.clone();
    let put = |pictures: &mut std::collections::BTreeMap<String, Arc<torqsmith_formats::texture::Image>>, finish: Finish| {
        if let Some(name) = finish.picture_name() && let Some(image) = finish.picture() {
            pictures.entry(name).or_insert_with(|| Arc::new(image));
        }
    };
    for (i, (mesh, number)) in keys.iter().enumerate() {
        let (was, now) = (&car.surfaces[i], &design.surfaces[i]);
        if was != now {
            put(&mut pictures, now.finish);
            let new = material(dff.meshes[*mesh].materials.get(*number), Some(was), now);
            dff.set_material(*mesh, *number, &new).map_err(say)?;
        }
    }
    if let Some(image) = design.livery(car, 1) {
        let bounds = car.bounds();
        for atomic in dff.atomics.clone() {
            let frame = dff.frames[atomic.frame].name.to_lowercase();
            if frame.starts_with("wheel") {
                continue;
            }
            let on = |n: usize| {
                let i = keys.iter().position(|k| *k == (atomic.mesh, n));
                i.is_some_and(|i| car.surfaces[i].area == Area::Body && car.surfaces[i].slot.is_none_or(|s| s == "Color 1"))
            };
            let mut materials = dff.meshes[atomic.mesh].materials.clone();
            if !(0..materials.len()).any(on) {
                continue;
            }
            let place = dff.world_view(atomic.frame);
            let pieces: Vec<_> = dff.pieces(atomic.mesh).into_iter().map(|(g, n)| if on(n) { (livery::unwrap(&g, place, bounds), n) } else { (g, n) }).collect();
            for (n, m) in materials.iter_mut().enumerate().filter(|m| on(m.0)) {
                let _ = n;
                // White, so that the game puts no paint over the picture
                (m.color, m.texture, m.mask) = ([255, 255, 255, m.color[3]], Some(livery::PICTURE.into()), None);
            }
            dff.replace(atomic.mesh, &pieces, &materials).map_err(say)?;
        }
        pictures.insert(livery::PICTURE.into(), Arc::new(image));
    }
    if let Some(wheel) = &design.wheel {
        let size = wheel::places(car).first().ok_or("The car has no wheel to replace")?.1;
        let atomic = dff.atomics.iter().find(|a| dff.frames[a.frame].name.to_lowercase().starts_with("wheel")).cloned().ok_or("The car has no wheel to replace")?;
        let materials: Vec<_> = wheel.surfaces.iter().map(|s| {
            put(&mut pictures, if s.texture.is_none() { s.finish } else { Finish::Stock });
            material(None, None, s)
        }).collect();
        dff.replace(atomic.mesh, &wheel.fitted(size), &materials).map_err(say)?;
        pictures.extend(wheel.pictures.iter().map(|(n, p)| (n.clone(), p.clone())));
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let model = folder.join(kit::file_name(&car.path));
    kit::write_file(&model, &dff.write())?;
    let mut out = vec![model];
    let own = beside(&car.path).into_iter().find(|p| !p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("vehicle")));
    let mut txd = match &own {
        Some(path) => Txd::read(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(say)?,
        None => Txd::new(),
    };
    if !pictures.is_empty() || own.is_some() {
        for (name, image) in &pictures {
            txd.set(name, image).map_err(|e| format!("{name}: {e}"))?;
        }
        let name = own.as_deref().map(kit::file_name).unwrap_or_else(|| format!("{}.txd", car.path.file_stem().unwrap_or_default().to_string_lossy()));
        let path = folder.join(name);
        kit::write_file(&path, &txd.write())?;
        out.push(path);
    }
    Ok(out)
}

/// Handling, sound and neon for the game, and a resource for MTA with the same and headlights
fn drive(car: &Car, design: &Design, folder: &Path, made: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    use torqsmith_formats::games::{drive::line_sa, sound};
    let d = &design.drive;
    d.check().map_err(|e| e.to_string())?;
    let stem = car.path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    // The number the car has in the game, or that of the Infernus
    let model = torqsmith_formats::gtasa::data::vehicle_id(&stem).unwrap_or(411);
    let (client, server) = torqsmith_formats::gtasa::mta::car_scripts(model, d);
    let find = |end: &str| made.iter().find(|p| kit::has_extension(p, end)).map(|p| kit::file_name(p));
    let (dff, txd) = (find("dff").unwrap_or_default(), find("txd"));
    let load = format!("local MODEL = {model}\naddEventHandler('onClientResourceStart', resourceRoot, function()\n{}    local dff = engineLoadDFF('car.dff')\n    if dff then engineReplaceModel(dff, MODEL) end\nend)\n\n", if txd.is_some() { "    local txd = engineLoadTXD('car.txd')\n    if txd then engineImportTXD(txd, MODEL) end\n" } else { "" });
    let meta = format!("<meta>\n    <info author=\"\" name=\"{stem}\" version=\"1.0.0\" type=\"script\" />\n    <script src=\"server.lua\" type=\"server\" />\n    <script src=\"load.lua\" type=\"client\" />\n    <script src=\"client.lua\" type=\"client\" />\n    <file src=\"car.dff\" />\n{}    <file src=\"engine.wav\" />\n</meta>\n", if txd.is_some() { "    <file src=\"car.txd\" />\n" } else { "" });
    let place = folder.join("mta").join(&stem);
    std::fs::create_dir_all(&place).map_err(|e| e.to_string())?;
    let copy = |name: &str| std::fs::read(folder.join(name)).map_err(|e| e.to_string());
    let mut all = vec![(folder.join(format!("{stem}_handling.txt")), format!("; Put this line in the place of the old one in data/handling.cfg\r\n{}\r\n", line_sa(&stem, d)).into_bytes())];
    all.extend([("meta.xml", meta.into_bytes()), ("server.lua", server.into_bytes()), ("load.lua", load.into_bytes()), ("client.lua", client.into_bytes()), ("engine.wav", sound::engine(d)), ("car.dff", copy(&dff)?)].map(|(n, data)| (place.join(n), data)));
    if let Some(txd) = txd {
        all.push((place.join("car.txd"), copy(&txd)?));
    }
    // The same sound and neon for the game itself
    let (low, high) = car.bounds();
    let script = torqsmith_formats::gtasa::moon::car(model, &stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>(), d, [(high.x - low.x) / 2.0, (high.z - low.z) / 2.0]);
    all.extend(script.into_iter().map(|(name, data)| (folder.join("moonloader").join(name), data)));
    for (path, data) in &all {
        std::fs::create_dir_all(path.parent().expect("has one")).map_err(|e| e.to_string())?;
        kit::write_file(path, data)?;
    }
    Ok(all.into_iter().map(|f| f.0).collect())
}

impl Game for SanAndreas {
    fn title(&self) -> &'static str {
        "GTA San Andreas & MTA"
    }
    fn hint(&self) -> &'static str {
        "Open a .dff. The .txd next to it is read with it."
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["dff"]
    }
    fn can_reshape(&self) -> bool {
        true
    }
    fn drives(&self) -> &'static str {
        "The game gets a line for handling.cfg, and a script in the folder moonloader with neon and the engine sound; it needs a loader for Lua scripts in the game, and the game's own engine is still heard under it. MTA gets a resource in the folder mta with handling, engine sound, headlights and neon. Dents and smoke are made by the game."
    }
    fn read(&self, path: &Path, extra: &[PathBuf]) -> Result<Car, String> {
        read(path, extra)
    }
    fn write(&self, car: &Car, design: &Design, _extra: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String> {
        let mut out = write(car, design, folder)?;
        if design.drive != Default::default() {
            out.extend(drive(car, design, folder, &out)?);
        }
        Ok(out)
    }
}

/// A model of San Andreas for the 3D viewer
pub fn load(path: &Path) -> Result<crate::loader::Loaded, String> {
    if kit::has_extension(path, "col") {
        let all = torqsmith_formats::gtasa::col::read(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let objects: Vec<Geometry> = all.iter().map(|c| Geometry { name: c.name.clone(), material: c.name.clone(), ..c.geometry() }).filter(|g| !g.indices.is_empty()).collect();
        if objects.is_empty() {
            return Err("The collision has no shapes".into());
        }
        let scene = torqsmith_formats::scene::Scene::from_objects(&kit::file_name(path), objects, path);
        let looks = vec![scene.models[0].model.meshes.iter().map(|m| scene.look(0, m)).collect()];
        return Ok(crate::loader::Loaded { scene, looks, textures: Default::default(), warnings: Vec::new(), own: Default::default(), shade: Default::default(), damaged: false });
    }
    let car = read(path, &[])?;
    let mut loaded = car.design().preview(&car, None);
    // The first color of the car follows the paint of the viewer.
    let shown: Vec<bool> = car.parts.iter().filter(|p| !p.hidden).map(|p| car.wears_livery(p) && car.surfaces[p.surface].slot.is_some()).collect();
    for (look, paint) in loaded.looks[0].iter_mut().zip(shown) {
        look.car_paint = paint;
    }
    loaded.warnings = car.notes;
    Ok(loaded)
}

/// A small car for tests and pictures
#[cfg(test)]
pub fn sample(folder: &Path) -> PathBuf {
    use torqsmith_formats::{glam::{Vec2, Vec3}, texture::Image};
    let block = |low: Vec3, high: Vec3| {
        let mut g = Geometry { uvs: vec![vec![]], ..Geometry::default() };
        for (axis, sign) in (0..3).flat_map(|a| [(a, -1.0f32), (a, 1.0)]) {
            let normal = Vec3::from(std::array::from_fn(|i| if i == axis { sign } else { 0.0 }));
            let (u, v) = (Vec3::AXES[(axis + 1) % 3], Vec3::AXES[(axis + 2) % 3]);
            let start = g.positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p = (normal + u * a + v * b) * 0.5 + 0.5;
                g.positions.push(low + p * (high - low));
                g.normals.push(normal);
                g.uvs[0].push(Vec2::new(a * 0.5 + 0.5, b * 0.5 + 0.5));
            }
            let order = if sign > 0.0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
            g.indices.extend(order.map(|i| start + i));
        }
        g
    };
    let ring = || {
        let mut g = Geometry { uvs: vec![vec![]], ..Geometry::default() };
        for i in 0..24u32 {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            for x in [-0.12f32, 0.12] {
                g.positions.push(Vec3::new(x, a.cos() * 0.34, a.sin() * 0.34));
                g.normals.push(Vec3::new(0.0, a.cos(), a.sin()));
                g.uvs[0].push(Vec2::new(i as f32 / 4.0, x + 0.5));
            }
            let (p, q) = (i * 2, (i + 1) % 24 * 2);
            g.indices.extend([p, q, p + 1, p + 1, q, q + 1]);
        }
        g
    };
    let disc = || {
        let mut g = Geometry { uvs: vec![vec![]], ..Geometry::default() };
        for (side, x) in [(-1.0f32, -0.1f32), (1.0, 0.1)] {
            let start = g.positions.len() as u32;
            g.positions.push(Vec3::new(x, 0.0, 0.0));
            (0..24).for_each(|i| { let a = i as f32 / 24.0 * std::f32::consts::TAU; g.positions.push(Vec3::new(x, a.cos() * 0.3, a.sin() * 0.3)); });
            g.normals.extend([Vec3::X * side; 25]);
            g.uvs[0].extend([Vec2::splat(0.5); 25]);
            (0..24u32).for_each(|i| { let (p, q) = (start + 1 + i, start + 1 + (i + 1) % 24); g.indices.extend(if side > 0.0 { [start, p, q] } else { [start, q, p] }); });
        }
        g
    };
    let part = |name: &str, parent: Option<&str>, place, pieces| dff::NewPart { name: name.into(), parent: parent.map(str::to_owned), place, pieces };
    let v = Vec3::new;
    let mut parts = vec![part("chassis", None, Vec3::ZERO, vec![
        (block(v(-0.9, 0.3, -2.1), v(0.9, 0.85, 2.1)), 0),
        (block(v(-0.72, 1.28, -1.1), v(0.72, 1.36, 0.6)), 0),
        (block(v(-0.75, 0.85, -1.2), v(0.75, 1.28, 0.8)), 1),
        (block(v(0.5, 0.55, 2.08), v(0.8, 0.75, 2.14)), 2),
        (block(v(-0.8, 0.55, 2.08), v(-0.5, 0.75, 2.14)), 3),
        (block(v(-0.6, 0.86, -0.9), v(0.6, 1.0, 0.3)), 5),
        (block(v(-0.26, 0.42, -2.14), v(0.26, 0.55, -2.08)), 6),
    ])];
    for (name, x, z) in [("wheel_rf_dummy", -0.8, 1.35), ("wheel_lf_dummy", 0.8, 1.35), ("wheel_rb_dummy", -0.8, -1.35), ("wheel_lb_dummy", 0.8, -1.35)] {
        parts.push(part(name, None, v(x, 0.34, z), vec![]));
    }
    parts.push(part("wheel", Some("wheel_rf_dummy"), Vec3::ZERO, vec![(ring(), 4), (disc(), 7)]));
    let m = |color: [u8; 4], texture: Option<&str>| dff::Material { color, texture: texture.map(str::to_owned), mask: None, light: [1.0; 3], reflection: 0.0, specular: 0.0 };
    let materials = [m([60, 255, 0, 255], None), m([40, 50, 60, 110], None), m([255, 175, 0, 255], Some("vehiclelights128")), m([0, 255, 200, 255], Some("vehiclelights128")), m([255; 4], Some("tyre")), m([120, 90, 70, 255], Some("interior")), m([255; 4], Some("carplate")), m([190, 192, 198, 255], None)];
    std::fs::create_dir_all(folder).unwrap();
    let path = folder.join("sample.dff");
    std::fs::write(&path, dff::build("sample", &parts, &materials).unwrap()).unwrap();
    let mut txd = Txd::new();
    let plain = |c: [u8; 4]| Image { width: 64, height: 64, rgba: c.repeat(64 * 64) };
    for (name, color) in [("tyre", [26, 26, 28, 255]), ("interior", [230, 220, 210, 255]), ("vehiclelights128", [240, 240, 220, 255]), ("carplate", [240, 240, 235, 255])] {
        txd.set(name, &plain(color)).unwrap();
    }
    std::fs::write(folder.join("sample.txd"), txd.write()).unwrap();
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_car_is_opened_changed_and_saved() {
        let folder = std::env::temp_dir().join(format!("torqsmith-sa-studio-{}", std::process::id()));
        let path = sample(&folder.join("in"));
        let car = read(&path, &[]).unwrap();
        assert!(car.notes.is_empty(), "{:?}", car.notes);
        let find = |area| car.surfaces.iter().position(|s| s.area == area).unwrap();
        for (area, _) in super::super::AREAS.iter().filter(|a| a.0 != Area::Other) {
            find(*area);
        }
        assert_eq!(wheel::places(&car).len(), 4);
        assert!(wheel::places(&car).iter().all(|p| (p.1[0] - 0.68).abs() < 0.02 && (p.0.w_axis.y - 0.34).abs() < 1e-3), "{:?}", wheel::places(&car));

        let mut design = car.design();
        design.surfaces[find(Area::Rims)].finish = Finish::Chrome;
        let seat = find(Area::Interior);
        (design.surfaces[seat].finish, design.surfaces[seat].color) = (Finish::Alcantara, [200, 20, 20]);
        let picture = Arc::new(torqsmith_formats::texture::Image { width: 2, height: 2, rgba: vec![255; 16] });
        design.layers.push(livery::Layer { name: "x".into(), picture: picture.clone(), side: 0, at: [0.5; 2], size: 0.4, turn: 0.0, mirror: false, strength: 1.0 });
        design.pictures.insert("tyre".into(), picture);
        let files = write(&car, &design, &folder.join("out")).unwrap();
        assert_eq!(files.len(), 2);
        let again = read(&files[0], &[]).unwrap();
        assert!(again.notes.is_empty(), "{:?}", again.notes);
        assert!(again.surfaces.iter().any(|s| s.texture.as_deref() == Some("tq_alcantara") && s.color == [200, 20, 20]));
        assert!(again.surfaces.iter().any(|s| s.texture.as_deref() == Some(livery::PICTURE)));
        assert_eq!(again.parts.len(), car.parts.len());
        assert!(load(&files[0]).unwrap().textures.len() > 3);

        // The rim of the car itself as another wheel
        let rim = folder.join("rim.obj");
        std::fs::write(&rim, "v 0 1 0\nv 0 -1 0.5\nv 0.2 -1 -0.5\nv 0.4 0 1\nvt 0 0\nvn 1 0 0\nf 1/1/1 2/1/1 3/1/1\nf 1/1/1 3/1/1 4/1/1\n").unwrap();
        let mut design = car.design();
        design.wheel = Some(Arc::new(wheel::Wheel::open(&rim).unwrap()));
        let files = write(&car, &design, &folder.join("wheel")).unwrap();
        let again = read(&files[0], &[]).unwrap();
        assert_eq!(wheel::places(&again).len(), 4);
        assert!((wheel::places(&again)[0].1[0] - 0.68).abs() < 0.02);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Writes the car to a folder, for pictures of the pages.
    #[test]
    #[ignore = "writes files"]
    fn write_the_sample() {
        let folder = PathBuf::from(std::env::var("TORQSMITH_SAMPLES").expect("the folder to write to"));
        let path = sample(&folder);
        let files: Vec<_> = ["dff", "txd"].iter().map(|e| (format!("sample.{e}"), std::fs::read(path.with_extension(e)).unwrap())).collect();
        torqsmith_formats::gtasa::img::create(&files, &folder.join("sample.img")).unwrap();
    }
}
