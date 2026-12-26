//! Logos, emblems and stickers whose pictures only the game has. A picture of the user can stand in for them.

use crate::{
    app::Shared,
    kit, loader,
    theme::{self, Kind, caption},
    view::{DISCS, MeshId, View},
};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;

pub enum Action {
    /// A picture was chosen or removed; the textures have to be sent again.
    Changed,
    Show(MeshId),
}

/// The list with a button for each picture. Pictures are kept for each mod.
pub fn list(ui: &mut Ui, view: &mut View, shared: &mut Shared) -> Option<Action> {
    let logos = view.missing_logos();
    if logos.is_empty() {
        caption(ui, "Every logo of this file is there.", 12.0);
        return None;
    }
    let text = "These pictures belong to the game and are not in the file. Set the folder of the game to see them, or choose the picture that belongs to this mod. It is kept for this mod only, is only shown here and never written into the car.";
    caption(ui, text, 12.0);
    let mut action = None;
    for (id, name, texture, mask) in logos {
        let own = view.loaded.own.contains(&texture);
        ui.push_id(&texture, |ui| {
            ui.add_space(4.0);
            if ui.link(RichText::new(&name).size(13.0)).on_hover_text(format!("Select the part\n{texture}")).clicked() {
                action = Some(Action::Show(id));
            }
            ui.horizontal(|ui| {
                if theme::button(ui, icon::IMAGE, if own { "Change" } else { "Choose a picture" }, Kind::Standard).clicked()
                    && let Some(file) = kit::pick("Pictures", &["png", "jpg", "jpeg", "tga", "bmp", "webp", "swatchbin", "dds"])
                {
                    match set(view, &texture, &file, mask) {
                        Ok(()) => action = Some(Action::Changed),
                        Err(e) => shared.error(e),
                    }
                }
                if own && theme::button(ui, icon::X, "Remove", Kind::Ghost).clicked() {
                    match std::fs::remove_file(loader::own_file(&view.loaded.scene.title, &texture)) {
                        Ok(()) => {
                            view.loaded.own.remove(&texture);
                            view.loaded.textures.remove(&texture);
                            action = Some(Action::Changed);
                        }
                        Err(e) => shared.error(e.to_string()),
                    }
                }
            });
        });
    }
    action
}

fn set(view: &mut View, texture: &str, file: &std::path::Path, mask: bool) -> Result<(), String> {
    let image = loader::read_logo(file, mask)?;
    let target = loader::own_file(&view.loaded.scene.title, texture);
    std::fs::create_dir_all(target.parent().ok_or("No folder for logos")?).map_err(|e| e.to_string())?;
    kit::write_file(&target, &image.to_png().map_err(|e| e.to_string())?)?;
    view.loaded.textures.insert(texture.to_owned(), loader::mip_chain(image));
    view.loaded.own.insert(texture.to_owned());
    Ok(())
}

pub fn disc_choice(ui: &mut Ui, disc: &mut u8) {
    ui.horizontal(|ui| {
        ui.label("Brake discs");
        egui::ComboBox::from_id_salt("discs").selected_text(DISCS[usize::from(*disc).min(DISCS.len() - 1)]).show_ui(ui, |ui| {
            for (i, name) in (0u8..).zip(DISCS) {
                ui.selectable_value(disc, i, name);
            }
        });
    })
    .response
    .on_hover_text("Used while the texture of the game is missing. It only changes the picture, not the car.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use forzacreator_formats::texture::Image;

    #[test]
    fn a_mask_comes_from_transparency_or_brightness() {
        let folder = std::env::temp_dir().join(format!("forzacreator-logo-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let read = |name: &str, rgba: Vec<u8>| {
            let file = folder.join(name);
            std::fs::write(&file, Image { width: 2, height: 1, rgba }.to_png().unwrap()).unwrap();
            let mask = loader::read_logo(&file, true).unwrap().rgba;
            (mask[0], mask[4])
        };
        assert_eq!(read("clear.png", vec![9, 9, 9, 255, 255, 255, 255, 0]), (255, 0));
        assert_eq!(read("solid.png", vec![255, 255, 255, 255, 0, 0, 0, 255]), (255, 0));
        std::fs::remove_dir_all(&folder).unwrap();
        let file = loader::own_file("Car.zip", "Game:\\Media\\x\\POR_Emblem_001_ab.swatchbin");
        assert!(file.ends_with("Logos/Car/por_emblem_001_ab.png"));
    }
}
