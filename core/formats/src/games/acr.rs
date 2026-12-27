//! Liveries for Assetto Corsa Rally, as the game reads them since update 0.6.

use super::{Info, Made, dds, plain};
use crate::{Result, err, gtav::textures::scaled, texture::Image};

#[derive(Clone, Debug, PartialEq)]
pub struct Livery {
    /// Folder of the car, as the game made it, such as `AudiQuattroGr4`
    pub car: String,
    /// Numbers, names and plates the game adds by itself
    pub stickers: bool,
    /// Parts the paint does not cover, also inside
    pub base: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
}

impl Default for Livery {
    fn default() -> Self {
        Self { car: String::new(), stickers: true, base: [0.8; 3], roughness: 0.35, metallic: 0.0 }
    }
}

/// `paint` is laid out like the template of the car; `window` is its banner on the windscreen.
pub fn livery(info: &Info, l: &Livery, paint: &Image, window: Option<&Image>) -> Result<Made> {
    info.check()?;
    if l.car.is_empty() || l.car.contains(['/', '\\', ':', '.']) {
        return err("Enter the folder of the car, as the game made it under Documents/My Games/acr/Liveries");
    }
    let mut made = Made::default();
    let folder = format!("{}/{}", l.car, info.id);
    let size = paint.width.max(paint.height).next_power_of_two().clamp(1024, 4096);
    if paint.width != paint.height {
        made.note("The picture is not square. It was stretched to the shape of the template");
    }
    let paint = scaled(paint, size, size);
    made.add(format!("{folder}/body_livery_albedo.dds"), dds(&paint, 77)?);
    // Without it, cars with a banner show a white window.
    let window = window.map_or_else(|| plain([0; 4], 512), |w| scaled(w, 2048, 2048));
    made.add(format!("{folder}/window_livery_albedo.dds"), dds(&window, 77)?);
    let gray = |v: f32| { let v = (v.clamp(0.0, 1.0) * 255.0) as u8; plain([v, v, v, 255], 256) };
    made.add(format!("{folder}/body_livery_roughness.dds"), dds(&gray(l.roughness), 80)?);
    made.add(format!("{folder}/body_livery_metallic.dds"), dds(&gray(l.metallic), 80)?);
    let [r, g, b] = l.base;
    made.text(format!("{folder}/livery.json"), serde_json::to_string_pretty(&serde_json::json!({
        "UseStickers": l.stickers, "BaseCoat_AlbedoColor": {"R": r, "G": g, "B": b, "A": 1.0}, "BaseCoat_Roughness": l.roughness, "BaseCoat_Metallic": l.metallic
    })).expect("plain values"));
    made.add(format!("{folder}/icon.png"), scaled(&paint, 48, 48).to_png()?);
    made.note("Compare livery.json with the one in the templates of the game: only UseStickers and BaseCoat_AlbedoColor are documented, the form of the other values is taken from them");
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_livery_has_the_names_of_the_game() {
        let info = Info { id: "red".into(), ..Info::default() };
        let l = Livery { car: "Peugeot206".into(), ..Livery::default() };
        let made = livery(&info, &l, &plain([200, 0, 0, 255], 64), None).unwrap();
        let paint = &made.files[0];
        assert_eq!((paint.0.as_str(), &paint.1[84..88], paint.1.len()), ("Peugeot206/red/body_livery_albedo.dds", &b"DXT5"[..], 128 + (0..11).map(|m| ((1024usize >> m).max(1).div_ceil(4)).pow(2) * 16).sum::<usize>()));
        assert!(made.files.iter().all(|f| f.0.starts_with("Peugeot206/red/")));
        assert!(livery(&info, &Livery::default(), &plain([0; 4], 4), None).is_err());
    }
}
