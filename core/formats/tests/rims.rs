//! A made-up wheel goes through the whole Wheel Maker.

use forzacreator_formats::{
    builder::{self, Game, Object, Options, Wheel},
    bundle::{OwnedBundle, tag},
    codec::Guid,
    geometry::Geometry,
    glam::{Quat, Vec2, Vec3},
    model,
    rim::{self, ao, build, decal, fit, library},
    texture::{Image, Texture},
    texture_write,
    zip::Archive,
    zip_write,
};
use std::{path::PathBuf, sync::{Arc, atomic::AtomicBool}};

/// Ring between two circles, as part of a wheel around X
fn ring(name: &str, steps: usize, a: (f32, f32), b: (f32, f32), outward: Vec3) -> Geometry {
    let mut g = Geometry { name: name.into(), material: name.into(), uvs: vec![Vec::new()], ..Geometry::default() };
    for i in 0..=steps {
        let angle = i as f32 / steps as f32 * std::f32::consts::TAU;
        for (x, r) in [a, b] {
            g.positions.push(Vec3::new(x, r * angle.cos(), r * angle.sin()));
            g.normals.push(if outward == Vec3::ZERO { Vec3::new(0.0, angle.cos(), angle.sin()) } else { outward });
            g.uvs[0].push(Vec2::new(i as f32 / steps as f32, if x == a.0 && r == a.1 { 0.0 } else { 1.0 }));
        }
        if i < steps {
            let n = i as u32 * 2;
            g.indices.extend([n, n + 1, n + 2, n + 1, n + 3, n + 2]);
        }
    }
    g
}

/// 46 cm across, 20 cm wide, with the spokes near the front
fn wheel() -> Vec<Geometry> {
    let mut parts = vec![
        ring("barrel", 96, (0.0, 0.23), (0.2, 0.23), Vec3::ZERO),
        ring("spokes", 96, (0.03, 0.03), (0.03, 0.22), Vec3::NEG_X),
        ring("center cap", 24, (0.02, 0.0), (0.02, 0.03), Vec3::NEG_X),
    ];
    for k in 0..5 {
        let mut lug = ring("lug", 8, (0.02, 0.0), (0.02, 0.006), Vec3::NEG_X);
        let turn = Quat::from_rotation_x(k as f32 * 1.2566);
        lug.positions.iter_mut().for_each(|p| *p += turn * Vec3::Y * 0.055);
        parts.push(lug);
    }
    parts
}

fn stock(folder: &std::path::Path, name: &str) -> library::Info {
    let mut objects = Vec::new();
    for (material, path) in [("rim", "wheelpaint"), ("lug", "metal/chrome"), ("center_cap", "badge"), ("wheel_badge2", "badge2")] {
        let mut object = Object::new(Geometry { name: "wheel".into(), material: material.into(), ..wheel()[1].clone() });
        object.material_path = Some(path.into());
        object.lods = vec![0, 1, 2, 3];
        objects.push(object);
    }
    let mut blur = Object::new(Geometry { name: "BlurDisc".into(), material: "blur".into(), ..wheel()[1].clone() });
    blur.lods = vec![5];
    objects.push(blur);
    let measured = Wheel::measure(objects.iter().flat_map(|o| &o.geometry.positions)).unwrap();
    let options = Options { wheel: Some(measured), shadows: false, ..Options::new(Game::Fh6) };
    let modelbin = builder::build(&objects, &options).unwrap().write().unwrap();
    let grey = Texture { width: 512, height: 512, mips: 1, cube: false, layers: 1, depth: 1, format: 61, details: None, data: vec![99; 512 * 512] };
    let texture = texture_write::swatchbin(&grey, Guid::random()).unwrap();
    std::fs::write(folder.join("m"), modelbin).unwrap();
    std::fs::write(folder.join("t"), texture).unwrap();
    let path = folder.join(format!("{name}.zip"));
    let files = [(folder.join("m"), format!("scene/{name}_wheelLF.modelbin")), (folder.join("t"), "Textures/AO/wheel_ao.swatchbin".into())];
    zip_write::create(&path, &files).unwrap();
    library::scan(folder).into_iter().find(|i| i.name == name).unwrap()
}

#[test]
fn wheels_of_any_direction_and_size_fit() {
    for (turn, scale) in [(Quat::IDENTITY, 1.0), (Quat::from_euler(forzacreator_formats::glam::EulerRot::XYZ, 0.3, 1.2, -0.4), 100.0)] {
        let mut model = wheel();
        for g in &mut model {
            g.positions.iter_mut().for_each(|p| *p = turn * *p * scale + Vec3::new(3.0, -2.0, 5.0));
            g.normals.iter_mut().for_each(|n| *n = turn * *n);
        }
        let parts = rim::from_model(model);
        assert_eq!(parts.iter().map(|p| p.zone.as_str()).take(4).collect::<Vec<_>>(), ["inner_rim", "rim", "center_cap", "lug"]);
        let done = fit::fit(&parts, fit::Axis::Auto, false).unwrap();
        assert!((done.source_lip / scale - 0.23).abs() < 1e-3, "{}", done.source_lip);
        assert!((done.max_radius - fit::STOCK_LIP).abs() < 1e-3 && (done.width_to_diameter - 0.2 / 0.46).abs() < 0.01);
        // The spokes lie at the front, the barrel fills the width.
        assert!(done.parts[1].positions.iter().all(|p| (p.x - 0.15).abs() < 0.01), "{:?}", done.parts[1].positions[0]);
        let flipped = fit::fit(&parts, fit::Axis::Auto, true).unwrap();
        assert!(flipped.parts[1].positions[0].x > 0.8);
    }
}

#[test]
fn one_mesh_is_split_into_its_pieces() {
    let mut whole = Geometry::default();
    for g in wheel() {
        let offset = whole.positions.len() as u32;
        whole.positions.extend(g.positions);
        whole.normals.extend(g.normals);
        whole.indices.extend(g.indices.iter().map(|i| i + offset));
    }
    let done = fit::fit(&rim::from_model(vec![whole]), fit::Axis::X, false).unwrap();
    let pieces = fit::split(&done.parts);
    let count = |zone: &str| pieces.iter().filter(|p| p.zone == zone).count();
    assert_eq!((pieces.len(), count("lug"), count("rim")), (8, 5, 1), "{:?}", pieces.iter().map(|p| &p.zone).collect::<Vec<_>>());
}

#[test]
fn a_rim_is_converted_installed_and_taken_back() {
    let folder: PathBuf = std::env::temp_dir().join(format!("forzacreator-rims-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let info = stock(&folder, "BBS_Test");
    let target = library::Stock::load(&info).unwrap();
    let parts = fit::fit(&rim::from_model(wheel()), fit::Axis::Auto, false).unwrap().parts;

    let picture = Image { width: 64, height: 32, rgba: (0..64 * 32).flat_map(|i| [200, 30, (i % 256) as u8, 255]).collect() };
    let mut settings = library::Settings { ao_samples: Some(16), hardware: build::Finish::Chrome, ..library::Settings::default() };
    settings.logo.picture = Some(Arc::new(picture));
    settings.logo.relief = decal::Relief::RaisedEdge;
    settings.engraving.picture = settings.logo.picture.clone();
    settings.engraving.center = Vec2::new(0.4, -0.3);
    let (all, notes) = library::with_patches(&parts, &settings);
    assert!(notes.is_empty() && all.len() == parts.len() + 2, "{notes:?}");

    let output = folder.join("out.zip");
    let cancel = AtomicBool::new(false);
    let package = library::convert(&all, &target, &settings, std::slice::from_ref(&info), &output, &|_| {}, &cancel).unwrap();
    assert!(package.notes.is_empty() && package.vertices > 400, "{package:?}");
    let archive = Archive::open(&output).unwrap();
    assert_eq!(archive.entries.len(), 6);
    let read = |end: &str| archive.extract(archive.entries.iter().find(|e| e.name.ends_with(end)).unwrap()).unwrap();
    let bytes = read("wheelLF.modelbin");
    let model = model::parse(&bytes).unwrap();
    assert!(model.warnings.is_empty(), "{:?}", model.warnings);
    let zones = ["inner_rim", "rim", "center_cap", "lug", "logo", "engraving"];
    // Four levels of detail each and the disc for motion blur
    assert_eq!(model.meshes.len(), zones.len() * 4 + 1);
    for zone in zones {
        assert_eq!(model.meshes.iter().filter(|m| m.material_name == zone).count(), 4, "{zone}");
    }
    let spokes = model.meshes.iter().find(|m| m.material_name == "rim").unwrap();
    let largest = spokes.positions.iter().map(|p| p.y.hypot(p.z)).fold(0.0, f32::max);
    assert!((largest - 0.22 / 0.23 * fit::STOCK_LIP).abs() < 1e-3 && (spokes.positions[0].x - 0.15).abs() < 1e-3, "{largest}");
    let bundle = OwnedBundle::parse(&bytes).unwrap();
    let chrome = bundle.blobs.iter().find(|b| b.tag == tag::MATERIAL_INSTANCE && b.name().as_deref() == Some("lug")).unwrap();
    assert!(build::resource_path(chrome).unwrap().ends_with("chrome.materialbin"));

    // The shadow of each point lies where its texture coordinates point to.
    let shadows = Texture::parse(&read("wheel_ao.swatchbin")).unwrap();
    let uv = spokes.uvs[2][spokes.uvs[2].len() / 2];
    let at = |x: f32, y: f32| shadows.data[(y * 511.0) as usize * ao::SIZE + (x * 511.0) as usize];
    assert!(at(uv.x, uv.y) > 60, "{uv} {}", at(uv.x, uv.y));
    assert_eq!(at(0.01, 0.01), 0);

    let game = folder.join("wheels");
    std::fs::create_dir_all(&game).unwrap();
    let place = game.join("BBS_Test.zip");
    std::fs::copy(&info.path, &place).unwrap();
    let backups = library::Backups(folder.join("backups"));
    backups.install(&game, "BBS_Test", &output).unwrap();
    assert_eq!(std::fs::read(&place).unwrap(), std::fs::read(&output).unwrap());
    assert_eq!(backups.undo(&game, "BBS_Test").unwrap(), "the stock rim");
    assert_eq!(std::fs::read(&place).unwrap(), std::fs::read(&info.path).unwrap());
    // The finished package also fits another rim, with its own pictures.
    let other = library::Stock::load(&stock(&folder, "OZ_Other")).unwrap();
    let moved = folder.join("moved.zip");
    assert_eq!(library::move_to(&output, &other, &moved).unwrap(), "BBS_Test");
    let archive = Archive::open(&moved).unwrap();
    assert_eq!(archive.entries.len(), 6);
    let names: Vec<&str> = archive.entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"scene/OZ_Other_wheelLF.modelbin") && names.contains(&"Textures/Decal/OZ_Other_logo_color.swatchbin"), "{names:?}");
    let entry = |name: &str| archive.extract(archive.find(name).unwrap()).unwrap();
    let bytes_moved = entry("scene/OZ_Other_wheelLF.modelbin");
    let text = String::from_utf8_lossy(&bytes_moved).to_lowercase();
    assert!(text.contains("wheels\\oz_other\\") && !text.contains("wheels\\bbs_test\\"));
    let after = model::parse(&bytes_moved).unwrap();
    assert_eq!((after.meshes.len(), &after.meshes[0].positions), (model.meshes.len(), &model.meshes[0].positions));
    let (was, is) = (Texture::parse(&read("wheel_ao.swatchbin")).unwrap(), Texture::parse(&entry("Textures/AO/wheel_ao.swatchbin")).unwrap());
    assert!(was.data == is.data && was.details != is.details);
    assert!(library::move_to(&moved, &other, &folder.join("no.zip")).is_err());

    // A rim of the game can be opened and written again.
    let again = fit::normalized(&rim::from_stock(&model)).unwrap();
    assert_eq!(again.parts.len(), zones.len());
    std::fs::remove_dir_all(folder).unwrap();
}
