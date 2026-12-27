//! Command line: the same functions without a window, for scripts and tests.

use crate::{
    loader,
    render::{Renderer, headless_device},
    view::{Options, SCENES, View},
};
use torqsmith_formats::obj;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const HELP: &str = "\
Torqsmith

  torqsmith [FILE]                       open the window
  torqsmith --info FILE                  list models, meshes and textures
  torqsmith --export-obj OUT.obj FILE    export the visible model with MTL and PNG textures
  torqsmith --render OUT.png FILE [SCENE]  save a picture of the 3D view
  torqsmith --extract FOLDER FILE.zip    unpack a car archive

FILE is a car ZIP, a .modelbin, .swatchbin, .dds or an unpacked folder.";

pub enum Outcome {
    Exit(ExitCode),
    Window(Option<PathBuf>),
}

pub fn run(arguments: &[OsString]) -> Outcome {
    let command = arguments.first().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
    // The GTA VI engine runs as a process of its own: it may stop in the middle of its work without harm to the window.
    if let engine @ ("--gta6-core" | "--gta6-archives") = command.as_str() {
        let rest = arguments[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect();
        let code = if engine == "--gta6-core" { torqsmith_gta6::core(rest) } else { torqsmith_gta6::archives(rest) };
        return Outcome::Exit(ExitCode::from(code.clamp(0, 255) as u8));
    }
    let result = match (command.as_str(), &arguments[arguments.len().min(1)..]) {
        ("--help" | "-h", _) => {
            println!("{HELP}");
            Ok(())
        }
        ("--version" | "-V", _) => {
            println!("Torqsmith {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ("--info", [file]) => info(file.as_ref()),
        ("--export-obj", [out, file]) => export(out.as_ref(), file.as_ref()),
        ("--render", [out, file]) => render(out.as_ref(), file.as_ref(), None),
        ("--render", [out, file, scene]) => render(out.as_ref(), file.as_ref(), scene.to_str()),
        ("--extract", [out, file]) => extract(out.as_ref(), file.as_ref()),
        // Finder may pass "-psn_…" when it starts an app.
        (c, _) if c.starts_with("--") => Err(format!("Wrong arguments.\n\n{HELP}")),
        _ => return Outcome::Window(arguments.first().filter(|_| !command.starts_with('-')).map(PathBuf::from)),
    };
    Outcome::Exit(match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    })
}

fn open(file: &Path) -> Result<View, String> {
    let loaded = loader::load(file, &|_| {}).map_err(|e| e.to_string())?;
    for warning in &loaded.warnings {
        eprintln!("Note: {warning}");
    }
    let mut view = View::new(loaded, Options::default());
    view.options.single_color = false;
    Ok(view)
}

fn info(file: &Path) -> Result<(), String> {
    let view = open(file)?;
    let scene = &view.loaded.scene;
    println!("{}", scene.title);
    if let Some(car) = &scene.car {
        println!("Car {} (id {}), {:?}, {} parts", car.media_name, car.ordinal, car.series, car.models.len());
    }
    for instance in &scene.instances {
        let model = &scene.models[instance.model];
        let kind = match (instance.helper, instance.stock) {
            (true, _) => "helper",
            (_, true) => "stock",
            _ => "upgrade",
        };
        let p = instance.transform.w_axis;
        println!("\n{} [{} {kind}] at {:.3} {:.3} {:.3}", model.path, instance.part, p.x, p.y, p.z);
        for mesh in &model.model.meshes {
            println!(
                "  {:32} {:7} vertices {:7} triangles  LOD flags {:#04x}  {}",
                mesh.name,
                mesh.positions.len(),
                mesh.indices.len() / 3,
                mesh.lod_flags,
                mesh.material_name
            );
        }
    }
    for path in &scene.textures {
        match scene.load_texture(path) {
            Ok(t) => println!("{path}  {} x {}  {}", t.width, t.height, t.format_name()),
            Err(e) => println!("{path}  {e}"),
        }
    }
    Ok(())
}

fn export(out: &Path, file: &Path) -> Result<(), String> {
    let view = open(file)?;
    let summary = obj::export(&view.loaded.scene, &view.export_items(false, false), out, view.options.paint)
        .map_err(|e| e.to_string())?;
    for warning in &summary.warnings {
        eprintln!("Note: {warning}");
    }
    println!(
        "{}: {} meshes, {} vertices, {} triangles, {} textures",
        out.display(),
        summary.meshes,
        summary.vertices,
        summary.triangles,
        summary.textures
    );
    Ok(())
}

fn render(out: &Path, file: &Path, scene: Option<&str>) -> Result<(), String> {
    let numbers = |name: &str| -> Vec<f32> {
        std::env::var(name).unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).collect()
    };
    let size = match numbers("TORQSMITH_SIZE")[..] {
        [w, h] => [w.clamp(64.0, 8192.0) as u32, h.clamp(64.0, 8192.0) as u32],
        _ => [1280, 800],
    };
    let mut view = open(file)?;
    if view.visible().next().is_none() {
        return Err("The file has no visible model".into());
    }
    view.frame_all(size[0] as f32 / size[1] as f32);
    if let [disc] = numbers("TORQSMITH_DISC")[..] {
        view.options.disc = disc as u8;
    }
    // One of the wheels alone, counted from 0
    let mut turned = None;
    if let [wheel] = numbers("TORQSMITH_WHEEL")[..]
        && let Some((wheel, _)) = view.wheels().get(wheel as usize)
    {
        turned = Some(view.show_wheel(*wheel, size[0] as f32 / size[1] as f32));
    }
    // Degrees around and above the car, distance, and the point to look at
    if let [yaw, pitch, distance, x, y, z] = numbers("TORQSMITH_CAMERA")[..] {
        view.camera.yaw = yaw.to_radians();
        view.camera.pitch = pitch.to_radians();
        view.camera.distance = distance;
        view.camera.target = torqsmith_formats::glam::Vec3::new(x, y, z);
    }
    if let Some(name) = scene {
        // "Night:0.3,0.8,0" adds fog, rain and snow.
        let (name, weather) = name.split_once(':').unwrap_or((name, ""));
        for (slot, value) in view.options.weather.iter_mut().zip(weather.split(',').filter_map(|v| v.parse().ok())) {
            *slot = value;
        }
        view.options.time = 7.3;
        if let Some(layout) = std::env::var_os("TORQSMITH_LAYOUT") {
            let text = fs::read_to_string(&layout).map_err(|e| e.to_string())?;
            view.neon = torqsmith_formats::neon::from_json(&text).map_err(|e| e.to_string())?;
        }
        let index = SCENES.iter().position(|s| s.0.eq_ignore_ascii_case(name));
        view.options.choose_scene(index.ok_or("Unknown scene")?);
        if let Some(light) = turned {
            view.options.light[0] = light;
        }
        if view.options.scene == "Dark Studio" {
            view.options.paint = [0.74, 0.75, 0.80];
            view.options.reflection = 0.0;
        }
    }
    let (device, queue) = headless_device()?;
    let mut renderer = Renderer::new(&device, &queue);
    renderer.set_scene(&view.loaded);
    // Drawn twice as large for smooth edges
    view.draw(&mut renderer, size.map(|s| s * 2));
    let picture = renderer.read_image()?;
    let picture = if picture.width == size[0] * 2 { loader::half_size(&picture) } else { picture };
    let png = picture.to_png().map_err(|e| e.to_string())?;
    fs::write(out, png).map_err(|e| format!("{}: {e}", out.display()))
}

fn extract(out: &Path, file: &Path) -> Result<(), String> {
    let archive = torqsmith_formats::zip::Archive::open(file).map_err(|e| e.to_string())?;
    let (mut written, mut failed) = (0, 0);
    for entry in &archive.entries {
        let result = target_path(out, &entry.name).and_then(|path| {
            let data = archive.extract(entry).map_err(|e| e.to_string())?;
            fs::create_dir_all(path.parent().unwrap_or(out)).map_err(|e| e.to_string())?;
            fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))
        });
        match result {
            Ok(()) => written += 1,
            Err(e) => {
                eprintln!("{e}");
                failed += 1;
            }
        }
    }
    println!("{written} files unpacked, {failed} failed");
    if failed == 0 { Ok(()) } else { Err("Not all files could be unpacked".into()) }
}

/// Keeps entries such as "../../file" inside the chosen folder.
pub fn target_path(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let mut path = folder.to_owned();
    for part in name.split('/').filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." || part.contains(':') {
            return Err(format!("Unsafe file name skipped: {name}"));
        }
        path.push(part);
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_names_stay_in_the_folder() {
        let folder = Path::new("/tmp/out");
        assert_eq!(target_path(folder, "/a/./b.bin").unwrap(), Path::new("/tmp/out/a/b.bin"));
        assert!(target_path(folder, "a/../../b").is_err());
        assert!(target_path(folder, "C:/b").is_err());
    }
}
