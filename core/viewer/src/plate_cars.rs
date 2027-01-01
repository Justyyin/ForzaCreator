//! Own plates on cars of the game. In Forza Horizon 6 every car carries its plate in its own ZIP.

use crate::{app::Shared, kit::{self, Job}, placed::{self, Placed}, store, theme::{self, Kind}};
use eframe::egui::{self, ScrollArea, Ui};
use egui_phosphor::regular as icon;
use std::{collections::BTreeSet, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicUsize, Ordering}}};
use torqsmith_formats::{glam::Vec2, plates, texture::Image, tuner, zip::Archive, zip_write};

/// What is put on the cars
pub struct Plate {
    pub color: Image,
    pub normal: Image,
    pub size: Option<Vec2>,
    /// Meters
    pub round: f32,
}

type Done = Result<(usize, Vec<String>), String>;

#[derive(Default)]
pub struct Cars {
    root: Option<PathBuf>,
    list: Vec<String>,
    chosen: BTreeSet<String>,
    find: String,
    job: Option<Job<Done>>,
    count: Arc<AtomicUsize>,
    total: usize,
    searched: bool,
    told: Vec<String>,
}

fn places(root: &Path) -> [PathBuf; 2] {
    [tuner::inside(root, "mediapc/Cars"), tuner::inside(root, "media/Cars")]
}

/// Names of all cars, those of mods as well
fn cars(root: &Path) -> Vec<String> {
    let all = places(root).into_iter().filter_map(|f| std::fs::read_dir(f).ok()).flat_map(|d| d.flatten());
    let mut out: Vec<String> = all.map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.to_lowercase().ends_with(".zip") && n.matches('_').count() >= 2).collect();
    out.sort_by_key(|n| n.to_lowercase());
    out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    out
}

/// Writes cars with the plate to mediapc/Cars. A car that is there already is changed, and its old file is kept.
fn put(root: &Path, placed: &mut Placed, names: &[String], plate: &Plate, count: &AtomicUsize) -> Done {
    let [to, from] = places(root);
    std::fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
    let (mut done, mut notes) = (0, Vec::new());
    for name in names {
        let target = tuner::inside(&to, name);
        let source = if target.exists() { target.clone() } else { tuner::inside(&from, name) };
        let car = name.rsplit_once('.').map_or(name.as_str(), |n| n.0);
        let mut work = || -> Result<Vec<String>, String> {
            let archive = Archive::open(&source).map_err(|e| e.to_string())?;
            let models = archive.entries.iter().filter(|e| plates::is_plate(&e.name)).map(|e| Ok((e.name.clone(), archive.extract(e).map_err(|e| e.to_string())?))).collect::<Result<Vec<_>, String>>()?;
            if models.is_empty() {
                return Err("has no plate".into());
            }
            let (files, notes) = plates::dress(&models, car, &plate.color, &plate.normal, plate.size, plate.round).map_err(|e| e.to_string())?;
            drop(archive);
            placed.put(&target, |new| zip_write::rebuild(&source, new, &files).map_err(|e| e.to_string()))?;
            Ok(notes)
        };
        match work() {
            Ok(n) => {
                done += 1;
                notes.extend(n.into_iter().map(|n| format!("{car}: {n}")));
            }
            Err(e) => notes.push(format!("{car}: {e}")),
        }
        count.fetch_add(1, Ordering::Relaxed);
    }
    Ok((done, notes))
}

impl Cars {
    fn open(&mut self, shared: &mut Shared, folder: &Path) {
        match tuner::forza_root(folder) {
            Some((root, _)) => {
                self.list = cars(&root);
                self.chosen.clear();
                self.root = Some(root);
            }
            None => shared.error("This is not the folder of the game: neither media nor mediapc is in it."),
        }
    }

    /// For pictures
    #[cfg(test)]
    pub fn demo(&mut self) {
        self.searched = true;
        self.root = Some("/Games/ForzaHorizon6".into());
        self.list = ["ACU_NSX_22", "BMW_M3_21", "NIS_SkylineGTR_00", "POR_911TurboS_23", "TOY_Supra_20"].map(|n| format!("{n}.zip")).to_vec();
        self.chosen = [self.list[2].clone(), self.list[3].clone()].into();
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared, plate: impl FnOnce() -> Plate) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result.and_then(|r| r) {
                Ok((n, notes)) => {
                    self.told = notes;
                    shared.status = format!("Your plate is on {n} cars. Start the game again to see it.");
                    // The notes stay out of the folder of the game.
                    let text: Vec<String> = self.chosen.iter().map(|c| format!("- Own license plate: {c}")).collect();
                    crate::journal::made(&store::folder().join("Plates/Cars"), &text);
                }
                Err(e) => shared.error(e),
            }
        }
        if !std::mem::replace(&mut self.searched, true)
            && let Some((_, root)) = shared.settings.connected_game()
        {
            self.open(shared, &root);
        }
        kit::heading(ui, "Forza Horizon 6");
        theme::caption(ui, "Each car has its own plate. Tick cars, and they go into the folder mediapc of your game with your plate. The files of the game stay as they are.", 11.0);
        if theme::button(ui, icon::FOLDER_OPEN, "Folder of the game", Kind::Standard).clicked()
            && let Some(folder) = rfd::FileDialog::new().pick_folder()
        {
            self.open(shared, &folder);
        }
        let Some(root) = self.root.clone() else { return };
        theme::caption(ui, root.display().to_string(), 11.0);
        if self.list.is_empty() {
            theme::caption(ui, "No cars were found in media/Cars.", 12.0);
            return;
        }
        let mut placed = Placed::of("Plates");
        if self.job.is_some() {
            ui.add(egui::ProgressBar::new(self.count.load(Ordering::Relaxed) as f32 / self.total.max(1) as f32).text(format!("{} of {}", self.count.load(Ordering::Relaxed), self.total)));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let n = self.chosen.len();
            if ui.add_enabled_ui(n > 0, |ui| theme::button(ui, icon::CHECK, &format!("Put on {n} cars"), Kind::Accent)).inner.clicked() {
                let (names, plate, count, root) = (self.chosen.iter().cloned().collect::<Vec<_>>(), plate(), self.count.clone(), root.clone());
                (self.total, self.told) = (n, Vec::new());
                count.store(0, Ordering::Relaxed);
                self.job = Some(Job::start(ui.ctx(), move || put(&root, &mut Placed::of("Plates"), &names, &plate, &count)));
            }
            if placed.any(&root) && theme::button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Take out", Kind::Ghost).on_hover_text("Removes all cars this page has made and puts replaced ones back").clicked() {
                match placed.take_out(&root) {
                    Ok(n) => shared.status = format!("{n} cars are as before."),
                    Err(e) => shared.error(e),
                }
            }
        });
        let size: u64 = self.chosen.iter().filter_map(|c| std::fs::metadata(tuner::inside(&places(&root)[1], c)).ok()).map(|m| m.len()).sum();
        if size > 0 {
            theme::caption(ui, format!("Needs {:.1} GB of space", size as f64 / 1e9), 11.0);
        }
        for t in self.told.iter().take(6) {
            theme::caption(ui, t, 11.0);
        }
        theme::caption(ui, placed::RULES, 11.0);
        kit::search_field(ui, &mut self.find, "Search cars");
        let find = self.find.to_lowercase();
        let shown: Vec<&String> = self.list.iter().filter(|c| c.to_lowercase().contains(&find)).collect();
        ui.horizontal(|ui| {
            if ui.small_button(format!("Tick all {}", shown.len())).clicked() {
                self.chosen.extend(shown.iter().map(|c| (*c).clone()));
            }
            if ui.small_button("None").clicked() {
                self.chosen.clear();
            }
        });
        ScrollArea::vertical().id_salt("plate cars").auto_shrink(false).show_rows(ui, 24.0, shown.len(), |ui, rows| {
            for car in &shown[rows] {
                let mut on = self.chosen.contains(*car);
                let name = car.rsplit_once('.').map_or(car.as_str(), |c| c.0).replace('_', " ");
                if ui.checkbox(&mut on, name).changed() {
                    if on { self.chosen.insert((*car).clone()); } else { self.chosen.remove(*car); }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use torqsmith_formats::{builder::{self, Game, Object, Options}, glam::{Mat4, Vec3}};

    #[test]
    fn cars_of_the_game_get_a_plate_and_lose_it() {
        let root = std::env::temp_dir().join(format!("torqsmith-plates-{}", std::process::id()));
        let keep = root.join("keep");
        let game = root.join("game");
        let mut old = plates::slab(Vec2::new(0.33, 0.165), 0.01, Vec3::NEG_Z, Vec3::X, 1.0, "plate_base");
        old.transform(Mat4::from_translation(Vec3::new(0.0, 0.4, -2.2)));
        let model = builder::build(&[Object::new(old)], &Options::new(Game::Fh6)).unwrap().write().unwrap();
        for (folder, name) in [("media/Cars", "AAA_One_20"), ("media/Cars", "BBB_Two_21"), ("mediapc/Cars", "BBB_Two_21"), ("media/Cars", "CCC_None_22")] {
            std::fs::create_dir_all(game.join(folder)).unwrap();
            let mut files = vec![("other.txt".to_owned(), folder.as_bytes().to_vec())];
            if name != "CCC_None_22" {
                files.push(("Scene/Exterior/plate/PlateJPN_a.modelbin".into(), model.clone()));
            }
            zip_write::create_from(&game.join(folder).join(format!("{name}.zip")), files).unwrap();
        }
        let names = cars(&game);
        assert_eq!(names.len(), 3);
        let before = std::fs::read(game.join("mediapc/Cars/BBB_Two_21.zip")).unwrap();
        let picture = Image { width: 64, height: 32, rgba: vec![200; 64 * 32 * 4] };
        let plate = Plate { color: picture.clone(), normal: picture, size: Some(Vec2::new(0.52, 0.11)), round: 0.006 };
        // Twice: the first state is what comes back.
        for _ in 0..2 {
            let (done, notes) = put(&game, &mut Placed::at(keep.clone()), &names, &plate, &AtomicUsize::new(0)).unwrap();
            assert!(done == 2 && notes == ["CCC_None_22: has no plate"], "{notes:?}");
        }
        let made = Archive::open(&game.join("mediapc/Cars/AAA_One_20.zip")).unwrap();
        assert!(made.entries.iter().any(|e| e.name.ends_with("own_plate_diff.swatchbin")));
        let new = made.entries.iter().find(|e| plates::is_plate(&e.name)).unwrap();
        assert!((plates::place(&made.extract(new).unwrap()).unwrap().unwrap().size.x - 0.52).abs() < 0.003);
        drop(made);
        assert_eq!(Placed::at(keep).take_out(&game), Ok(2));
        assert!(!game.join("mediapc/Cars/AAA_One_20.zip").exists() && game.join("media/Cars/AAA_One_20.zip").exists());
        assert_eq!(std::fs::read(game.join("mediapc/Cars/BBB_Two_21.zip")).unwrap(), before);
        std::fs::remove_dir_all(root).unwrap();
    }
}
