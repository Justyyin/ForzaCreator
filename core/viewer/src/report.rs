//! Bug report: a ZIP with the version, the last errors and a picture of the window. It is only saved, never sent.

use crate::{app::Shared, store};
use eframe::egui::{self, ColorImage};
use forzacreator_formats::zip_write;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Instant, SystemTime},
};

const MAX_LOG: usize = 200_000;

fn crash_file() -> PathBuf {
    store::folder().join("Logs/crash.log")
}

/// Time in UTC, usable in file names
pub fn time_text() -> String {
    let (y, m, d, h, min, s) = zip_write::civil_time(SystemTime::now());
    format!("{y}-{m:02}-{d:02} {h:02}-{min:02}-{s:02}")
}

/// The name of the user is part of most paths and does not belong into a report.
fn without_home(text: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if home.len() > 1 => text.replace(home.trim_end_matches('/'), "~"),
        _ => text.to_owned(),
    }
}

/// Writes down crashes, so that a report can contain them after a restart.
pub fn remember_crashes() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let file = crash_file();
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
        let mut old = std::fs::read_to_string(&file).unwrap_or_default();
        if old.len() > MAX_LOG {
            old.clear();
        }
        let _ = std::fs::write(&file, format!("{old}{} UTC, version {}\n{info}\n\n", time_text(), env!("CARGO_PKG_VERSION")));
        before(info);
    }));
}

fn system(shared: &Shared) -> String {
    let games: Vec<&str> = shared.settings.game_paths.iter().filter(|g| !g.1.is_empty()).map(|g| g.0.as_str()).collect();
    format!(
        "ForzaCreator {}\nSystem: {} {}\nGraphics: {}\nProcessor cores: {}\nGames set up: {}\nCreated: {} UTC\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        shared.graphics,
        std::thread::available_parallelism().map_or(0, usize::from),
        if games.is_empty() { "none".into() } else { games.join(", ") },
        time_text(),
    )
}

pub fn create(shared: &Shared, folder: &Path, picture: Option<&ColorImage>) -> Result<PathBuf, String> {
    let parts = std::env::temp_dir().join(format!("forzacreator-report-{}", std::process::id()));
    std::fs::create_dir_all(&parts).map_err(|e| e.to_string())?;
    let mut list = Vec::new();
    let result = (|| {
        let mut add = |name: &str, data: &[u8]| {
            let path = parts.join(name);
            list.push((path.clone(), name.to_owned()));
            std::fs::write(path, data).map_err(|e| e.to_string())
        };
        add("system.txt", system(shared).as_bytes())?;
        add("errors.txt", without_home(&shared.errors.join("\n")).as_bytes())?;
        if let Ok(crashes) = std::fs::read_to_string(crash_file()) {
            add("crashes.txt", without_home(&crashes).as_bytes())?;
        }
        if let Some(picture) = picture {
            let [w, h] = picture.resolution();
            let rgba: Vec<u8> = picture.pixels().iter().flat_map(|p| p.to_array()).collect();
            let mut png = std::io::Cursor::new(Vec::new());
            let image = image::RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or("The picture is damaged")?;
            image.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
            add("window.png", png.get_ref())?;
        }
        let output = folder.join(format!("ForzaCreator bug report {}.zip", time_text()));
        zip_write::create(&output, &list).map_err(|e| e.to_string())?;
        Ok(output)
    })();
    let _ = std::fs::remove_dir_all(&parts);
    result
}

/// The picture arrives a few frames after it was asked for.
pub struct Waiting {
    picture: Arc<Mutex<Option<Arc<ColorImage>>>>,
    since: Instant,
}

impl Waiting {
    pub fn start(ctx: &egui::Context) -> Self {
        let picture = Arc::new(Mutex::new(None));
        let place = picture.clone();
        ctx.request_screenshot(move |image| *place.lock().expect("picture") = Some(image));
        Self { picture, since: Instant::now() }
    }
}

/// Waits for the picture of the window after a click on "Create bug report", then writes the report.
pub fn poll(ctx: &egui::Context, shared: &mut Shared) {
    let Some(waiting) = &shared.report else { return };
    let picture = waiting.picture.lock().expect("picture").take();
    // Without a picture after three seconds the report goes without one.
    if picture.is_none() && waiting.since.elapsed().as_secs() < 3 {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        return;
    }
    shared.report = None;
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let folder = Some(home.join("Downloads")).filter(|d| d.is_dir()).unwrap_or(home);
    match create(shared, &folder, picture.as_deref()) {
        Ok(path) => shared.saved(&path),
        Err(e) => shared.error(e),
    }
}
