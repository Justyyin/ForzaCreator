//! Any picture as a skin, livery or paint job for a vehicle of a game.

use super::{Game, Info, Made, ac, acr, arma, dds_of, scs};
use crate::{Result, err, gtav::textures::scaled, texture::Image};
use serde_json::json;

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// Name of the vehicle in the game
    pub vehicle: String,
    /// Texture of the model that is replaced, where the game asks for one
    pub texture: String,
    pub color: [f32; 3],
    /// Names and numbers the game adds
    pub stickers: bool,
}

/// Vehicles to start with; any other name can be entered
pub fn vehicles(game: Game) -> &'static [&'static str] {
    match game {
        Game::AssettoCorsa => &["ks_porsche_911_gt3_r_2016", "ks_porsche_911_carrera_rsr", "ks_nissan_gtr", "bmw_m3_e30", "ferrari_458", "ks_toyota_supra_mkiv"],
        Game::AcRally => &["AudiQuattroGr4", "Peugeot206"],
        Game::BeamNg => &["pickup", "etk800", "etki", "etkc", "fullsize", "coupe", "covet", "pessima", "vivace", "scintilla", "sunburst", "bastion", "roamer", "van", "us_semi"],
        Game::Truck => &["scania.s_2016", "scania.r_2016", "volvo.fh16_2012", "man.tgx_euro6", "mercedes.actros2014", "daf.xf_euro6", "renault.t", "iveco.hiway", "peterbilt.389", "peterbilt.579", "kenworth.w900", "kenworth.t680", "volvo.vnl", "freightliner.cascadia2019", "mack.anthem"],
        Game::Arma => &["C_Offroad_01_F", "C_Hatchback_01_F", "C_Hatchback_01_sport_F", "C_SUV_01_F", "C_Van_01_transport_F"],
        Game::DayZ => &["CivilianSedan", "OffroadHatchback", "Hatchback_02", "Sedan_02", "Offroad_02"],
        _ => &[],
    }
}

pub fn can(game: Game) -> bool {
    !vehicles(game).is_empty()
}

pub fn make(game: Game, info: &Info, o: &Order, picture: &Image, window: Option<&Image>) -> Result<Made> {
    info.check()?;
    let vehicle = o.vehicle.trim();
    if vehicle.is_empty() || vehicle.contains(['/', '\\', ':', '"', ' ']) || vehicle.contains("..") {
        return err("Enter the name of the vehicle as the game writes it, without spaces");
    }
    let side = picture.width.max(picture.height).next_power_of_two().clamp(256, 4096);
    let square = scaled(picture, side, side);
    let mut m = Made::default();
    match game {
        Game::AssettoCorsa => {
            ac::skin(&mut m, vehicle, &info.id, &square, o.color.map(|c| (c * 255.0) as u8))?;
            let name = o.texture.trim();
            if name.is_empty() {
                m.note("Enter the name of the texture the model uses, or the skin has no effect. The files in another skin of this car have it");
            } else {
                let name = if name.contains('.') { name.to_owned() } else { format!("{name}.dds") };
                for f in m.files.iter_mut().filter(|f| f.0.ends_with(ac::PAINT)) {
                    f.0 = f.0.replace(ac::PAINT, &name);
                }
            }
        }
        Game::AcRally => return acr::livery(info, &acr::Livery { car: vehicle.into(), stickers: o.stickers, base: o.color, ..acr::Livery::default() }, picture, window),
        Game::BeamNg => {
            let (id, car) = (&info.id, vehicle);
            let pretty = |v: serde_json::Value| serde_json::to_string_pretty(&v).expect("plain values");
            m.text(format!("vehicles/{car}/{id}/{id}.jbeam"), pretty(json!({format!("{car}_skin_{id}"): {"information": {"authors": info.author(), "name": info.title, "value": 400}, "slotType": "paint_design", "skinName": id}})));
            let key = format!("{car}.skin.{id}");
            m.text(format!("vehicles/{car}/{id}/skin.materials.json"), pretty(json!({key.clone(): {"name": key, "mapTo": key, "class": "Material", "activeLayers": 1, "version": 1.5, "Stages": [{"baseColorMap": format!("/vehicles/{car}/{id}/{id}.dds"), "metallicFactor": 0.2, "roughnessFactor": 0.35, "clearCoatFactor": 1.0, "clearCoatRoughnessFactor": 0.05}, {}, {}, {}]}})));
            m.add(format!("vehicles/{car}/{id}/{id}.dds"), dds_of(&square)?);
            m.note("In the game: vehicle configuration, Paint Design");
        }
        Game::Truck => return scs::paint_job(info, &scs::PaintJob { truck: vehicle, color: o.color, price: 5000, picture: Some(&square) }),
        Game::Arma | Game::DayZ => {
            let (id, class) = (&info.id, info.class());
            m.add(format!("@{id}/addons/{id}/data/body_co.paa"), arma::paa(&square)?);
            let (needs, extra) = if game == Game::Arma { (&["A3_Soft_F"][..], "\t\ttextureList[] = {};\n") } else { (&["DZ_Data", "DZ_Vehicles_Wheeled"][..], "") };
            m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgVehicles\n{{\n\tclass {vehicle};\n\tclass {class}: {vehicle}\n\t{{\n\t\tscope = 2;\n\t\tdisplayName = \"{}\";\n\t\thiddenSelectionsTextures[] = {{\"{id}\\data\\body_co.paa\"}};\n{extra}\t}};\n}};\n", arma::patches(info, needs, std::slice::from_ref(&class)), info.title));
            m.text(format!("@{id}/mod.cpp"), arma::mod_cpp(info));
            m.note("The picture takes the first hidden selection of the vehicle. If it has several, repeat the path once for each");
        }
        _ => return err("This game has no liveries"),
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_livery_passes_the_check() {
        let info = Info { id: "my_skin".into(), ..Info::default() };
        for game in Game::ALL.into_iter().filter(|g| can(*g)) {
            let o = Order { vehicle: vehicles(game)[0].into(), texture: "skin_00".into(), color: [0.5; 3], stickers: false };
            let m = make(game, &info, &o, &super::super::plain([9, 9, 200, 255], 300), None).unwrap();
            let bad: Vec<_> = super::super::check::check(game, &m.files).into_iter().filter(|p| p.error).collect();
            assert!(bad.is_empty() && m.files.len() > 1, "{game:?} {bad:?}");
        }
    }
}
