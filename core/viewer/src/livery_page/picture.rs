//! Pictures of the user on a livery: placing, moving on the car and what the game makes of them.
//! This file is under the GNU Affero General Public License 3.0, see core/livery/LICENSE.

use super::*;

impl LiveryPage {
    /// Hands the pictures of the project to everything that draws.
    pub(super) fn own_pictures(&mut self) {
        let shown = self.project.pictures.iter().map(|(id, own)| {
            let built = self.built.as_ref().filter(|b| self.as_game && b.0 == *own);
            let picture = built.map_or_else(|| own.picture.clone(), |b| Arc::new(b.1.picture.clone()));
            self.logo_textures.remove(id);
            (*id, picture)
        });
        Arc::make_mut(&mut self.library).own.extend(shown.collect::<Vec<_>>());
        self.revision += 1;
    }

    pub(super) fn place_picture(&mut self, shared: &mut Shared, path: &Path) {
        let own = image::open(path).map_err(|e| format!("{}: {e}", kit::file_name(path))).and_then(|p| Own::new(p).map_err(|e| e.0));
        match own {
            Ok(own) => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                self.insert_picture(&name, own, 0.35);
                self.preview.shown = true;
                self.preview.placing = true;
                self.tool = Tool::Select;
                shared.status = if self.preview.has_car() {
                    "Click on the car to put the picture there, or drag it on the drawing area.".into()
                } else {
                    "Open a car to see the picture on it.".into()
                };
            }
            Err(e) => shared.error(e),
        }
    }

    /// Puts a picture in the middle of the shown side. `share` is its part of the length of the side.
    pub(super) fn insert_picture(&mut self, name: &str, own: Own, share: f64) {
        let id = own::insert(&mut self.project.pictures, own);
        let mut car = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        self.preview.outline(self.side).iter().flatten().for_each(|p| car = (car.0.min(*p), car.1.max(*p)));
        let (middle, length) = if car.0.is_finite() { ((car.0 + car.1) / 2.0, (car.1 - car.0).max_element() * share) } else { (self.center, 256.0) };
        let mut layer = Layer::shape(0, [255; 4]);
        layer.name = name.into();
        layer.kind = Kind::Shape { shape: 0, logo: Some(id), color: [255; 4], mask: false };
        let base: Spot = self.section().into_iter().chain([0]).collect();
        layer.transform = Transform::from_matrix(above(&self.project.root, &base).inverse() * own::placed(middle, length).matrix());
        self.own_pictures();
        self.add(layer);
    }

    /// Moves what is chosen to a place on the car.
    pub(super) fn put(&mut self, shared: &mut Shared, side: usize, at_place: DVec2) {
        let Some((low, high)) = self.bounds(true).filter(|_| !self.selected.is_empty()) else {
            shared.status = "Choose a layer or picture first, then click on the car.".into();
            return;
        };
        let step = at_place - (low + high) / 2.0;
        if side == self.side {
            self.transform_selected(DAffine2::from_translation(step));
            return self.changed("");
        }
        if !self.is_car() {
            // A vinyl group lies on one side as a whole.
            (self.side, self.fit) = (side, true);
            self.revision += 1;
            return;
        }
        let Some(target) = self.project.root.children().iter().position(|c| c.section == Some(side)) else {
            shared.status = "The livery has no layers for this side.".into();
            return;
        };
        let root = &self.project.root;
        let moved: Vec<Layer> = self
            .selected
            .iter()
            .filter_map(|spot| at(root, spot).map(|l| (l, above(root, spot))))
            .map(|(l, above)| Layer { transform: Transform::from_matrix(DAffine2::from_translation(step) * above * l.transform.matrix()), ..l.clone() })
            .collect();
        for spot in std::mem::take(&mut self.selected).into_iter().rev() {
            if let (Some(last), Some(list)) = (spot.last().copied(), siblings(&mut self.project.root, &spot)) {
                list.remove(last);
            }
        }
        let back = above(&self.project.root, &[target, 0]).inverse();
        if let Some(Layer { kind: Kind::Group(children), .. }) = at_mut(&mut self.project.root, &[target]) {
            for mut layer in moved {
                layer.transform = Transform::from_matrix(back * layer.transform.matrix());
                children.push(layer);
                self.selected.insert(vec![target, children.len() - 1]);
            }
        }
        (self.side, self.fit) = (side, true);
        self.changed("");
    }

    /// How a picture gets into the game
    pub(super) fn picture_settings(&mut self, ui: &mut Ui, shared: &mut Shared, spot: &Spot) {
        let id = match at(&self.project.root, spot).map(|l| &l.kind) {
            Some(Kind::Shape { logo: Some(id), .. }) if *id >= own::FIRST => *id,
            _ => return,
        };
        let Some(own) = self.project.pictures.get(&id).cloned() else { return };
        if let Some((for_which, job)) = &self.building
            && let Some(done) = job.poll()
        {
            let for_which = for_which.clone();
            self.building = None;
            match done.and_then(|r| r) {
                Ok(built) => {
                    self.built = Some((for_which, built));
                    if self.as_game {
                        self.own_pictures();
                    }
                }
                Err(e) => shared.error(e),
            }
        }
        if self.building.is_none() && self.built.as_ref().is_none_or(|b| b.0 != own) {
            let picture = own.clone();
            self.building = Some((own.clone(), kit::Job::start(ui.ctx(), move || picture.build().map_err(|e| e.0))));
        }
        theme::line(ui);
        ui.label(strong("In the game", 13.0));
        caption(ui, "The games know no pictures, only shapes. For them this one is built from squares when you export; the project keeps the original.", 11.0);
        let mut new = own.clone();
        ui.add(egui::Slider::new(&mut new.colors, 2..=48).text("Colors"));
        ui.add(egui::Slider::new(&mut new.most, 50..=2900).text("Most shapes"));
        match self.built.as_ref().filter(|b| b.0 == own) {
            Some((_, built)) => drop(caption(ui, format!("{} shapes. The game allows 1000 on front, back, spoiler and windows, 3000 on the other sides.", built.layers.len()), 11.0)),
            None => drop(ui.add(egui::Spinner::new().size(14.0))),
        }
        if ui.checkbox(&mut self.as_game, "Show it as the game will").changed() {
            self.own_pictures();
        }
        if kit::command(ui, icon::SQUARES_FOUR, "Turn into shapes", "Replaces the picture by its shapes, to change them one by one", self.built.as_ref().is_some_and(|b| b.0 == own)) {
            let layer = at(&self.project.root, spot).cloned();
            if let (Some(layer), Some((_, built))) = (layer, &self.built) {
                let group = own::shapes(&layer, built);
                if let Some(place) = at_mut(&mut self.project.root, spot) {
                    *place = group;
                }
                self.changed("");
            }
        } else if new != own {
            self.project.pictures.insert(id, new);
            self.changed("picture settings");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forzacreator_livery::create;

    #[test]
    fn a_picture_is_placed_and_moves_to_another_side() {
        let mut page = LiveryPage { project: create::livery(&create::GAMES[0], 1, [0; 8]).unwrap(), side: 3, ..LiveryPage::default() };
        let picture = image::RgbaImage::from_fn(60, 30, |x, _| image::Rgba([if x < 30 { 250 } else { 10 }, 0, 90, 255]));
        page.insert_picture("Test", Own::new(picture.into()).unwrap(), 0.3);
        let (low, high) = page.bounds(true).unwrap();
        assert!((high - low).distance(DVec2::new(256.0, 128.0)) < 1e-6, "{low} {high}");
        assert_eq!(page.color_at(DVec2::new(-60.0, 0.0)), Some([250, 0, 90, 255]));
        let platform = crate::Platform { reveal_label: "Show", reveal: |_| {}, open: |_| {} };
        let mut shared = Shared::new(&egui::Context::default(), platform, crate::store::Settings::default(), String::new());
        page.put(&mut shared, 2, DVec2::new(500.0, -40.0));
        assert_eq!((page.side, page.on_side(3)[0].count(), page.on_side(2)[0].count()), (2, 0, 1));
        let (low, high) = page.bounds(true).unwrap();
        assert!(((low + high) / 2.0).distance(DVec2::new(500.0, -40.0)) < 1e-6);
        let game = own::for_game(&page.project).unwrap();
        assert!(game.livery.as_ref().unwrap().0.write(&game).is_ok());
    }
}
