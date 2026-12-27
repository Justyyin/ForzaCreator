//! Everything besides cars: objects, tracks, characters, clothes, weapons, blocks and looks, for each game.

use super::{Game, Info, Made, ac, arma, beam, cyber, dds_of, gmod, minecraft, plain, scs};
use crate::{Result, car::{Car, Kind as Paint, split}, err, geometry::Geometry, gtav::textures::scaled, texture::Image};
use glam::Vec3;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Area {
    Model,
    Character,
    Look,
    Item,
}

impl Area {
    pub const ALL: [Self; 4] = [Self::Model, Self::Character, Self::Look, Self::Item];
    pub fn title(self) -> &'static str {
        ["Models and worlds", "Characters and clothes", "Colors and looks", "Weapons and items"][self as usize]
    }
}

/// What the user chose
pub struct Input<'a> {
    pub info: &'a Info,
    pub model: Option<&'a Car>,
    /// A picture, or a color or pattern as a picture
    pub picture: &'a Image,
    /// The thing of the game the mod builds on, as the game calls it
    pub base: &'a str,
}

pub struct Kind {
    pub area: Area,
    pub title: &'static str,
    pub about: &'static str,
    pub model: bool,
    pub picture: bool,
    /// Question and usual answers for `base`
    pub base: Option<(&'static str, &'static [&'static str])>,
    make: fn(&Input) -> Result<Made>,
}

macro_rules! kinds {
    ($($area:ident $title:literal, $about:literal, $($need:ident)+ $(, $ask:literal [$($base:literal),+])? => $make:expr);* $(;)?) => {
        &[$(Kind { area: Area::$area, title: $title, about: $about, model: kinds!(@model $($need)+), picture: kinds!(@picture $($need)+), base: kinds!(@base $($ask [$($base),+])?), make: $make }),*]
    };
    (@model model $($r:ident)*) => { true };
    (@model $a:ident $($r:ident)*) => { false };
    (@picture model picture) => { true };
    (@picture picture) => { true };
    (@picture $($a:ident)*) => { false };
    (@base) => { None };
    (@base $ask:literal [$($base:literal),+]) => { Some(($ask, &[$($base),+])) };
}

pub fn of(game: Game) -> &'static [Kind] {
    match game {
        Game::AssettoCorsa => kinds! {
            Model "Track", "A model becomes a track with road, start, pits and timing", model => ac_track;
            Model "Object for a track", "A .kn5 to place on a track", model => ac_object;
            Character "Driver suit", "A suit for the driver, chosen by a skin of the car", picture, "Car" ["ks_porsche_911_carrera_rsr", "ks_mazda_mx5_cup", "abarth500"] => |i| ac_driver(i, "driver_suit", "2016_Suit_DIFF.dds", "SUIT");
            Character "Driver helmet", "A helmet for the driver, chosen by a skin of the car", picture, "Car" ["ks_porsche_911_carrera_rsr", "ks_mazda_mx5_cup", "abarth500"] => |i| ac_driver(i, "driver_helmet", "HELMET_2012.dds", "HELMET");
        },
        Game::AcRally | Game::AcEvo => &[],
        Game::BeamNg => kinds! {
            Model "Prop", "Any model as an object that falls, rolls and gets pushed", model => |i| beam_prop(i, false);
            Model "Object for maps", "A model with materials for the World Editor", model => beam_static;
            Character "Figure", "A character as a soft body, like the dummy for crash tests", model => |i| beam_prop(i, true);
        },
        Game::Truck => kinds! {
            Model "Cabin accessory", "A model to stand in the cabin", model, "Truck" ["scania.s_2016", "volvo.fh16_2012", "peterbilt.389", "kenworth.w900"] => |i| truck_part(i, true);
            Model "Part outside", "A model to mount on the truck", model, "Truck" ["scania.s_2016", "volvo.fh16_2012", "peterbilt.389", "kenworth.w900"] => |i| truck_part(i, false);
        },
        Game::Minecraft => kinds! {
            Model "Item from a model", "Java: a model of small cubes to hold in the hand", model => java_item;
            Model "Building", "Java: a model as a building of colored blocks", model => |i| { let mut m = minecraft::car(model(i)?, i.info)?; m.files.retain(|f| f.0.contains("_datapack/")); m.notes.clear(); m.note(format!("In the game: /function {}:small or /function {0}:large", i.info.id)); Ok(m) };
            Character "Player skin for Java", "Everybody without an own skin gets this one. 64 x 64 pixels", picture => |i| java_look(i, "entity/player/wide/steve", 64);
            Character "Skin pack for Bedrock", "A skin to choose in the menu. 64 x 64 pixels", picture => bedrock_skin;
            Character "Creature from a model", "Bedrock: a model that walks around", model => bedrock_creature;
            Look "Look of a creature", "Java: a new skin for a creature of the game", picture, "Creature" ["zombie/zombie", "skeleton/skeleton", "creeper/creeper", "villager/villager", "iron_golem/iron_golem"] => |i| java_look(i, &format!("entity/{}", i.base), 0);
            Look "Look of a block", "Java: a new picture for a block of the game", picture, "Block" ["stone", "iron_block", "oak_planks", "glass", "dirt", "white_concrete"] => |i| java_look(i, &format!("block/{}", i.base), 64);
            Look "Look of an item", "Java: a new picture for an item of the game", picture, "Item" ["diamond_sword", "iron_ingot", "apple", "bow", "elytra"] => |i| java_look(i, &format!("item/{}", i.base), 64);
            Look "Painting", "Java: a new painting for the wall", picture => java_painting;
        },
        Game::GarrysMod => kinds! {
            Model "Object", "Any model in the spawn menu, with weight and collision", model => |i| gmod_object(i, false);
            Character "Figure", "A character that stands in the world and turns to the player", model => |i| gmod_object(i, true);
            Character "Look for players", "A picture on the bodies of all players", picture => gmod_player;
            Item "Weapon with a model", "A weapon that shows your model in the hand", model => gmod_weapon;
            Look "Look of a prop", "A picture for a prop of the game", picture, "Model" ["models/props_c17/oildrum001.mdl", "models/props_junk/wood_crate001a.mdl", "models/props_borealis/bluebarrel001.mdl"] => gmod_look;
        },
        Game::Arma => kinds! {
            Model "Object", "A model as an object for the editor and Zeus", model => arma_object;
            Character "Uniform and soldier", "A uniform with your picture, and a soldier who wears it", picture => arma_uniform;
            Character "Helmet", "A helmet with your picture", picture, "Helmet" ["H_HelmetB", "H_HelmetIA", "H_PilotHelmetFighter_B"] => |i| arma_item(i, "A3_Characters_F", 1);
            Character "Vest", "A vest with your picture", picture, "Vest" ["V_PlateCarrier1_rgr", "V_TacVest_khk", "V_BandollierB_khk"] => |i| arma_item(i, "A3_Characters_F", 1);
            Item "Look of a weapon", "A weapon with your picture", picture, "Weapon" ["arifle_MX_F", "arifle_Katiba_F", "arifle_TRG21_F", "srifle_EBR_F"] => |i| arma_item(i, "A3_Weapons_F", 2);
            Look "Flag", "A flag with your picture", picture => arma_flag;
        },
        Game::DayZ => kinds! {
            Model "Object", "A model to place on the map", model => |i| arma::car(model(i)?, i.info, true);
            Character "Clothes", "Clothes with your picture", picture, "Clothes" ["TShirt_ColorBase", "Hoodie_ColorBase", "Jeans_ColorBase", "BomberJacket_ColorBase"] => |i| dayz_item(i, "DZ_Characters", 3);
            Item "Look of an item", "A backpack, tent or tool with your picture", picture, "Item" ["TaloonBag_ColorBase", "MountainBag_ColorBase", "SeaChest"] => |i| dayz_item(i, "DZ_Data", 3);
        },
        Game::Cyberpunk => kinds! {
            Model "Object", "A model prepared for the game", model => cyber_object;
            Character "Clothes", "A piece of clothing: records, factory and models", model, "Kind" ["Items.GenericInnerChestClothing", "Items.GenericOuterChestClothing", "Items.GenericHeadClothing", "Items.GenericFaceClothing", "Items.GenericLegClothing", "Items.GenericFootClothing"] => cyber_clothes;
            Item "Version of a weapon", "A weapon of the game under a name of its own, to change its values", nothing, "Weapon" ["Items.Preset_Lexington_Default", "Items.Preset_Unity_Default", "Items.Preset_Katana_Default"] => cyber_weapon;
        },
    }
}

pub fn make(kind: &Kind, input: &Input) -> Result<Made> {
    input.info.check()?;
    if kind.model && input.model.is_none() {
        return err("Open a model first");
    }
    if kind.base.is_some() && (input.base.is_empty() || input.base.contains("..") || !input.base.chars().all(|c| c.is_ascii_alphanumeric() || "_./-".contains(c))) {
        return err("Enter the name as the game writes it, without spaces");
    }
    let mut m = (kind.make)(input)?;
    if kind.model {
        m.notes.extend(input.model.into_iter().flat_map(|c| &c.notes).filter(|n| !n.to_lowercase().contains("wheel")).cloned());
    }
    Ok(m)
}

fn model<'a>(i: &Input<'a>) -> Result<&'a Car> {
    i.model.ok_or_else(|| crate::Error("Open a model first".into()))
}

/// The model with nothing that turns: what is no car has no wheels
fn still(car: &Car) -> Car {
    let mut c = car.clone();
    c.pieces.iter_mut().for_each(|p| p.part = "chassis");
    c
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).expect("plain values")
}

fn square(p: &Image, most: u32) -> Image {
    let side = p.width.max(p.height).next_power_of_two().clamp(16, most);
    scaled(p, side, side)
}

// ---------------------------------------------------------------- Assetto Corsa

fn ac_track(i: &Input) -> Result<Made> {
    let (car, info, mut m) = (still(model(i)?), i.info, Made::default());
    let mut kn5 = ac::model(&car, info)?;
    // The widest flat triangles are the ground. Cars start where the largest one lies.
    let mut best = (0.0f32, Vec3::ZERO, Vec3::Z);
    let mut nodes = Vec::new();
    for ((_, paint), g) in car.meshes() {
        let (mut road, mut rest) = (g.clone(), g.clone());
        (road.indices, rest.indices) = (Vec::new(), Vec::new());
        for t in g.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|k| g.positions[k as usize]);
            let n = (b - a).cross(c - a);
            let flat = n.length() > 1e-9 && n.normalize().y > 0.7;
            if flat && n.length() > best.0 {
                let side = [b - a, c - b, a - c].into_iter().max_by(|x, y| x.length().total_cmp(&y.length())).unwrap_or(Vec3::Z);
                best = (n.length(), (a + b + c) / 3.0, Vec3::new(side.x, 0.0, side.z).normalize_or(Vec3::Z));
            }
            if flat { &mut road } else { &mut rest }.indices.extend(t);
        }
        for (name, g, solid) in [("1ROAD", road, true), ("WALL", rest, false)] {
            for (n, g) in split(&g, 65_000).into_iter().enumerate().filter(|g| !g.1.indices.is_empty()) {
                let clear = car.paints[paint].kind == Paint::Glass;
                // A number in front makes the ground and walls solid.
                nodes.push(super::kn5::Node::mesh(if solid { format!("{name}_{paint}_{n}") } else { format!("1{name}_{paint}_{n}") }, g, paint, clear));
            }
        }
    }
    if best.0 <= 0.0 {
        return err("The model has no flat ground a car could stand on");
    }
    nodes.sort_by_key(|n| n.mesh.as_ref().is_some_and(|m| m.transparent));
    let (at, along) = (best.1 + Vec3::Y * 0.5, best.2);
    let across = Vec3::Y.cross(along);
    let mut spots = Vec::new();
    for n in 0..2 {
        spots.push((format!("AC_START_{n}"), at - along * (8.0 * n as f32)));
        spots.push((format!("AC_PIT_{n}"), at - along * (8.0 * n as f32) + across * 4.0));
        spots.push((format!("AC_TIME_{n}_L"), at + along * (10.0 + 40.0 * n as f32) + across * 8.0));
        spots.push((format!("AC_TIME_{n}_R"), at + along * (10.0 + 40.0 * n as f32) - across * 8.0));
    }
    spots.push(("AC_HOTLAP_START_0".into(), at - along * 20.0));
    nodes.extend(spots.into_iter().map(|(n, p)| super::kn5::Node::group(n, p, Vec::new())));
    kn5.root = Some(super::kn5::Node::group(format!("{}.kn5", info.id), Vec3::ZERO, nodes));
    let folder = format!("content/tracks/{}", info.id);
    m.add(format!("{folder}/{}.kn5", info.id), kn5.write()?);
    m.text(format!("{folder}/models.ini"), format!("[MODEL_0]\r\nFILE={}.kn5\r\nPOSITION=0,0,0\r\nROTATION=0,0,0\r\n", info.id));
    m.text(format!("{folder}/data/surfaces.ini"), "[SURFACE_0]\r\nKEY=WALL\r\nFRICTION=0.9\r\nDAMPING=0\r\nWAV=\r\nWAV_PITCH=0\r\nFF_EFFECT=NULL\r\nDIRT_ADDITIVE=0\r\nIS_VALID_TRACK=0\r\nIS_PITLANE=0\r\nBLACK_FLAG_TIME=0\r\nSIN_HEIGHT=0\r\nSIN_LENGTH=0\r\nVIBRATION_GAIN=0\r\nVIBRATION_LENGTH=0\r\n");
    let length = (car.high - car.low).length();
    m.text(format!("{folder}/ui/ui_track.json"), pretty(&json!({"name": info.title, "description": info.about, "tags": ["custom"], "geotags": [], "country": "", "city": "", "length": format!("{length:.0}"), "width": "8", "pitboxes": "2", "run": "clockwise", "author": info.author(), "version": info.version})));
    m.add(format!("{folder}/ui/preview.png"), scaled(i.picture, 355, 200).to_png()?);
    m.add(format!("{folder}/ui/outline.png"), plain([255, 255, 255, 40], 256).to_png()?);
    m.add(format!("{folder}/map.png"), plain([255, 255, 255, 40], 256).to_png()?);
    m.note("Cars start on the largest flat piece of the model. For exact places move AC_START, AC_PIT and AC_TIME in a 3D program");
    m.note("Opponents need a line to drive. Drive a lap in the game with a recorder for AI lines");
    if length < 100.0 {
        m.note(format!("The model is only {length:.0} meters long. Make it larger if the track should be"));
    }
    Ok(m)
}

fn ac_object(i: &Input) -> Result<Made> {
    let mut m = Made::default();
    m.add(format!("content/objects3D/{}.kn5", i.info.id), ac::model(&still(model(i)?), i.info)?.write()?);
    m.note(format!("Copy the .kn5 into the folder of the track and add it to its models.ini: a new section [MODEL_n] with FILE={}.kn5, POSITION=0,0,0 and ROTATION=0,0,0", i.info.id));
    m.note("On a server everybody needs the same files, or the game refuses the track");
    Ok(m)
}

fn ac_driver(i: &Input, folder: &str, file: &str, key: &str) -> Result<Made> {
    let (id, mut m) = (&i.info.id, Made::default());
    m.add(format!("content/texture/{folder}/{id}/{file}"), dds_of(&square(i.picture, 2048))?);
    let c = &i.picture.rgba;
    ac::skin(&mut m, i.base, id, &plain([c[0], c[1], c[2], 255], 64), [c[0], c[1], c[2]])?;
    m.text(format!("content/cars/{}/skins/{id}/skin.ini", i.base), format!("[driver_no_HANS]\r\n{key}=\\{id}\r\n\r\n[CREW]\r\n{key}=\\{id}\r\n"));
    m.note("The name in the first brackets has to be the driver of the car. It is in data/driver3d.ini of the car, behind NAME");
    m.note("The layout of the picture is the one of the file with the same name in content/texture");
    Ok(m)
}

// ---------------------------------------------------------------- BeamNG.drive

fn beam_prop(i: &Input, figure: bool) -> Result<Made> {
    let (car, info) = (still(model(i)?), i.info);
    let (id, mut m) = (&info.id, beam::car(&car, info)?);
    m.notes.clear();
    let folder = format!("vehicles/{id}");
    let size = car.high - car.low;
    let mass = if figure { 75.0 } else { (size.x * size.y * size.z * 120.0).clamp(1.0, 5000.0) };
    // A grid of nodes around the model, every one tied to every other nearby
    let steps = [size.x, size.z, size.y].map(|s| ((s / 0.6).ceil() as usize).clamp(1, 4));
    let each = mass / steps.iter().map(|s| s + 1).product::<usize>() as f32;
    let mut nodes = vec![json!(["id", "posX", "posY", "posZ"]), json!({"nodeWeight": (each * 1000.0).round() / 1000.0, "frictionCoef": 0.8, "nodeMaterial": if figure { "|NM_RUBBER" } else { "|NM_PLASTIC" }, "collision": true, "selfCollision": false, "group": id})];
    let mut all: Vec<(String, Vec3)> = Vec::new();
    for x in 0..=steps[0] {
        for y in 0..=steps[1] {
            for z in 0..=steps[2] {
                let part = |low: f32, s: f32, k: usize, n: usize| low + s * k as f32 / n as f32;
                // The front looks to -Y.
                let p = Vec3::new(part(car.low.x, size.x, x, steps[0]), -part(car.low.z, size.z, y, steps[1]), part(car.low.y, size.y, z, steps[2]));
                let name = format!("n{x}{y}{z}");
                nodes.push(json!([name, round(p.x), round(p.y), round(p.z)]));
                all.push((name, p));
            }
        }
    }
    nodes.push(json!({"group": ""}));
    let reach = [size.x / steps[0] as f32, size.z / steps[1] as f32, size.y / steps[2] as f32].map(|v| v * v).iter().sum::<f32>().sqrt() * 1.05;
    let stiff = if figure { mass * 900.0 } else { (mass * 4000.0).clamp(20_000.0, 4_000_000.0) };
    let mut beams = vec![json!(["id1:", "id2:"]), json!({"beamSpring": stiff.round(), "beamDamp": (stiff / 400.0).round(), "beamDeform": if figure { json!("FLT_MAX") } else { json!((mass * 250.0).max(4000.0).round()) }, "beamStrength": "FLT_MAX"})];
    for (a, x) in all.iter().enumerate() {
        beams.extend(all[a + 1..].iter().filter(|y| x.1.distance(y.1) <= reach).map(|y| json!([x.0, y.0])));
    }
    let [lx, ly, lz] = steps;
    let mut triangles = vec![json!(["id1:", "id2:", "id3:"])];
    let mut side = |f: &dyn Fn(usize, usize) -> String, a: usize, b: usize, turned: bool| {
        for u in 0..a {
            for v in 0..b {
                let q = [f(u, v), f(u + 1, v), f(u + 1, v + 1), f(u, v + 1)];
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let t = if turned { [t[2], t[1], t[0]] } else { t };
                    triangles.push(json!([q[t[0]], q[t[1]], q[t[2]]]));
                }
            }
        }
    };
    side(&|u, v| format!("n{u}{v}{lz}"), lx, ly, true);
    side(&|u, v| format!("n{u}{v}0"), lx, ly, false);
    side(&|u, v| format!("n{lx}{u}{v}"), ly, lz, true);
    side(&|u, v| format!("n0{u}{v}"), ly, lz, false);
    side(&|u, v| format!("n{u}0{v}"), lx, lz, false);
    side(&|u, v| format!("n{u}{ly}{v}"), lx, lz, true);
    let (my, mz) = (steps[1].min(1), steps[2].min(1));
    let part = json!({id.as_str(): {
        "information": {"authors": info.author(), "name": info.title, "value": 100},
        "slotType": "main",
        "refNodes": [["ref:", "back:", "left:", "up:"], ["n000", format!("n0{my}0"), "n100", format!("n00{mz}")]],
        "cameraExternal": {"distance": round(size.length() * 1.6 + 1.0), "distanceMin": 1, "offset": {"x": 0, "y": 0, "z": round(size.y / 2.0)}, "fov": 65},
        "flexbodies": [["mesh", "[group]:", "nonFlexMaterials"], [format!("{id}_chassis"), [id]]],
        "nodes": nodes, "beams": beams, "triangles": triangles
    }});
    for f in &mut m.files {
        if f.0 == format!("{folder}/{id}.jbeam") {
            f.1 = pretty(&part).into_bytes();
        } else if f.0 == format!("{folder}/info.json") {
            f.1 = pretty(&json!({"Name": info.title, "Author": info.author(), "Description": info.about, "Type": "Prop", "default_pc": "base"})).into_bytes();
        } else if f.0 == format!("{folder}/info_base.json") {
            f.1 = pretty(&json!({"Configuration": "Base", "Description": info.about, "Value": 100, "Weight": mass.round()})).into_bytes();
        } else if f.0 == format!("{folder}/base.pc") {
            f.1 = pretty(&json!({"format": 2, "model": id, "mainPartName": id, "parts": {}, "vars": {}})).into_bytes();
        }
    }
    m.note(format!("Weight {mass:.0} kg, from the size of the model. Change nodeWeight in the .jbeam for another one"));
    if figure {
        m.note("The figure bends as a whole. Arms and legs that move need nodes of their own");
    }
    Ok(m)
}

fn round(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}

fn beam_static(i: &Input) -> Result<Made> {
    let mut m = beam::car(&still(model(i)?), i.info)?;
    let (id, old) = (&i.info.id, format!("vehicles/{}/", i.info.id));
    m.notes.clear();
    m.files.retain(|f| [".dae", ".dds", "materials.json"].iter().any(|e| f.0.ends_with(e)));
    for f in &mut m.files {
        f.0 = f.0.replace(&old, &format!("art/shapes/{id}/"));
        if f.0.ends_with(".json") {
            f.1 = String::from_utf8_lossy(&f.1).replace(&format!("/{old}"), &format!("/art/shapes/{id}/")).into_bytes();
        }
    }
    m.note("In the game: F11, Asset Browser, art/shapes. Drag the model into the map and set Collision Type to Visible Mesh");
    Ok(m)
}

// ---------------------------------------------------------------- Trucks

fn truck_part(i: &Input, inside: bool) -> Result<Made> {
    let info = i.info;
    let mut m = scs::car(&still(model(i)?), info)?;
    m.files.retain(|f| !f.0.starts_with("mod_") && f.0 != "manifest.sii");
    m.notes.clear();
    scs::manifest(&mut m, info, "tuning_parts")?;
    let (id, short) = (scs::token(&info.id), i.base.rsplit('.').next().unwrap_or(i.base));
    let (slot, key) = if inside { ("toystand", "interior_model") } else { ("f_grill", "exterior_model") };
    m.text(format!("def/vehicle/truck/{}/accessory/{slot}/{id}.sii", i.base), format!("SiiNunit\n{{\naccessory_addon_data : {id}.{short}.{slot}\n{{\n\tname: \"{}\"\n\tprice: 100\n\tunlock: 0\n\ticon: \"{id}\"\n\t{key}: \"/model/{}/{0}.pmd\"\n}}\n}}\n", info.title, info.id).replace("{0}", &info.id));
    scs::texture(&mut m, &format!("material/ui/accessory/{id}"), &scaled(i.picture, 64, 64), true)?;
    m.text(format!("material/ui/accessory/{id}.mat"), format!("effect : \"ui.rfx\" {{\n\ttexture : \"texture\" {{\n\t\tsource : \"{id}.tobj\"\n\t\tu_address : clamp_to_edge\n\t\tv_address : clamp_to_edge\n\t}}\n}}\n"));
    m.note("Put the folder model through the conversion tools of SCS once and add the .pmd, .pmg and .pim files they make");
    m.note(if inside { "Places in the cabin belong to the DLC Cabin Accessories. Without it the truck has none" } else { "f_grill is the place at the front. Change the folder and the last word of the name for another place, as in def.scs" });
    Ok(m)
}

// ---------------------------------------------------------------- Minecraft

fn java_look(i: &Input, path: &str, side: u32) -> Result<Made> {
    let (mut m, p) = (Made::default(), format!("{}_resourcepack", i.info.id));
    m.text(format!("{p}/pack.mcmeta"), minecraft::mcmeta(&i.info.title, minecraft::RESOURCE));
    m.add(format!("{p}/pack.png"), scaled(i.picture, 128, 128).to_png()?);
    let picture = if side == 0 { scaled(i.picture, 64, 64) } else if path.contains("player") { scaled(i.picture, side, side) } else { square(i.picture, side) };
    m.add(format!("{p}/assets/minecraft/textures/{path}.png"), picture.to_png()?);
    m.note("The picture needs the layout of the one in the game. You find that in the .jar of your version under assets/minecraft/textures");
    m.note("Newer versions gave some creatures other names, such as cow/temperate_cow. The checker looks at the files only, so compare the name with the .jar");
    Ok(m)
}

fn java_painting(i: &Input) -> Result<Made> {
    let (id, mut m) = (&i.info.id, Made::default());
    let (w, h) = (i.picture.width.max(1) as f32, i.picture.height.max(1) as f32);
    let fit = |a: f32| (a.clamp(1.0, 8.0)).round() as u32;
    let (bw, bh) = if w > h { (fit(3.0 * w / h), 3) } else { (3, fit(3.0 * h / w)) };
    let (rp, dp) = (format!("{id}_resourcepack"), format!("{id}_datapack"));
    m.text(format!("{rp}/pack.mcmeta"), minecraft::mcmeta(&i.info.title, minecraft::RESOURCE));
    m.add(format!("{rp}/assets/{id}/textures/painting/{id}.png"), scaled(i.picture, bw * 64, bh * 64).to_png()?);
    m.text(format!("{dp}/pack.mcmeta"), minecraft::mcmeta(&i.info.title, minecraft::DATA));
    m.text(format!("{dp}/data/{id}/painting_variant/{id}.json"), pretty(&json!({"asset_id": format!("{id}:{id}"), "width": bw, "height": bh, "title": {"text": i.info.title}, "author": {"text": i.info.author()}})));
    m.text(format!("{dp}/data/minecraft/tags/painting_variant/placeable.json"), pretty(&json!({"values": [format!("{id}:{id}")]})));
    m.note("Both packs are needed: the data pack in the world, the resource pack for the picture. Start the world again after adding it");
    Ok(m)
}

fn java_item(i: &Input) -> Result<Made> {
    let (car, id, mut m) = (still(model(i)?), &i.info.id, Made::default());
    let size = (car.high - car.low).max_element() / 24.0;
    let runs = minecraft::runs(&minecraft::cells(&car, size));
    let mut colors: Vec<([u8; 3], bool)> = runs.iter().map(|r| r.2).collect();
    colors.sort_unstable();
    colors.dedup();
    // One pixel for each color
    let side = ((colors.len() as f32).sqrt().ceil() as u32).next_power_of_two().max(16);
    let mut picture = plain([0; 4], side);
    for (n, (c, glass)) in colors.iter().enumerate() {
        picture.rgba[n * 4..n * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], if *glass { 130 } else { 255 }]);
    }
    let elements: Vec<Value> = runs.iter().map(|([x, y, z], n, color)| {
        let at = colors.binary_search(color).expect("same list") as f64;
        let unit = 16.0 / f64::from(side);
        let (u, v) = (at % f64::from(side) * unit, (at / f64::from(side)).floor() * unit);
        let face = json!({"uv": [u + unit * 0.25, v + unit * 0.25, u + unit * 0.75, v + unit * 0.75], "texture": "#0"});
        // The front looks to north, which is -Z.
        let (x, y, z) = (f64::from(20 - x), f64::from(*y), f64::from(20 - z - n));
        json!({"from": [x - 1.0, y, z], "to": [x, y + 1.0, z + f64::from(*n)], "faces": {"north": face, "south": face, "east": face, "west": face, "up": face, "down": face}})
    }).collect();
    let (rp, dp) = (format!("{id}_resourcepack"), format!("{id}_datapack"));
    m.text(format!("{rp}/pack.mcmeta"), minecraft::mcmeta(&i.info.title, minecraft::RESOURCE));
    m.add(format!("{rp}/assets/{id}/textures/item/{id}.png"), picture.to_png()?);
    let view = |r: [i32; 3], s: f64| json!({"rotation": r, "scale": [s, s, s]});
    m.text(format!("{rp}/assets/{id}/models/item/{id}.json"), serde_json::to_string(&json!({"textures": {"0": format!("{id}:item/{id}"), "particle": format!("{id}:item/{id}")}, "elements": elements, "display": {"gui": view([30, 225, 0], 0.6), "ground": view([0, 0, 0], 0.5), "fixed": view([0, 90, 0], 0.7), "thirdperson_righthand": view([75, 45, 0], 0.4), "firstperson_righthand": view([0, 45, 0], 0.4)}})).expect("plain values"));
    m.text(format!("{rp}/assets/{id}/items/{id}.json"), pretty(&json!({"model": {"type": "minecraft:model", "model": format!("{id}:item/{id}")}})));
    m.text(format!("{dp}/pack.mcmeta"), minecraft::mcmeta(&i.info.title, minecraft::DATA));
    m.text(format!("{dp}/data/{id}/function/give.mcfunction"), format!("give @s minecraft:stick[minecraft:item_model=\"{id}:{id}\",minecraft:item_name=\"{}\"]\n", i.info.title.replace('"', "'")));
    m.note(format!("In the game: /function {id}:give. Needs version 1.21.4 or newer"));
    if elements.len() > 3000 {
        m.note(format!("{} cubes are a lot for an item. A simpler model runs better", elements.len()));
    }
    Ok(m)
}

fn bedrock_skin(i: &Input) -> Result<Made> {
    let (id, mut m) = (&i.info.id, Made::default());
    let p = format!("{id}_skinpack");
    let version: Vec<u32> = i.info.version.split('.').map(|v| v.parse().unwrap_or(0)).chain([0, 0, 0]).take(3).collect();
    m.text(format!("{p}/manifest.json"), pretty(&json!({"format_version": 1, "header": {"name": i.info.title, "uuid": minecraft::uuid(&format!("{id} skins")), "version": version}, "modules": [{"type": "skin_pack", "uuid": minecraft::uuid(&format!("{id} skins module")), "version": version}]})));
    m.text(format!("{p}/skins.json"), pretty(&json!({"skins": [{"localization_name": id, "geometry": "geometry.humanoid.custom", "texture": format!("{id}.png"), "type": "free"}], "serialize_name": id, "localization_name": id})));
    m.text(format!("{p}/texts/en_US.lang"), format!("skinpack.{id}={0}\nskin.{id}.{id}={0}\n", i.info.title));
    m.add(format!("{p}/{id}.png"), scaled(i.picture, 64, 64).to_png()?);
    m.note("Zip the content of the folder and give it the ending .mcpack, or copy the folder into skin_packs of the game");
    m.note("If others do not see the skin, they have \"Only Allow Trusted Skins\" switched on");
    Ok(m)
}

fn bedrock_creature(i: &Input) -> Result<Made> {
    let mut m = Made::default();
    let car = still(model(i)?);
    minecraft::bedrock(&car, i.info, &mut m)?;
    let path = format!("{}_bp/entities/{0}.json", i.info.id);
    if let Some(f) = m.files.iter_mut().find(|f| f.0 == path) {
        let mut v: Value = serde_json::from_slice(&f.1).map_err(|e| crate::Error(e.to_string()))?;
        let c = v["minecraft:entity"]["components"].as_object_mut().expect("just written");
        for old in ["minecraft:rideable", "minecraft:input_ground_controlled", "minecraft:variable_max_auto_step"] {
            c.remove(old);
        }
        c.insert("minecraft:type_family".into(), json!({"family": ["mob"]}));
        c.insert("minecraft:movement".into(), json!({"value": 0.2}));
        c.insert("minecraft:health".into(), json!({"value": 20, "max": 20}));
        c.insert("minecraft:behavior.float".into(), json!({"priority": 0}));
        c.insert("minecraft:behavior.random_stroll".into(), json!({"priority": 6, "speed_multiplier": 1.0}));
        c.insert("minecraft:behavior.look_at_player".into(), json!({"priority": 7, "look_distance": 8}));
        c.insert("minecraft:behavior.random_look_around".into(), json!({"priority": 8}));
        f.1 = pretty(&v).into_bytes();
    }
    m.note(format!("In the game: /summon {}:car, or its spawn egg", i.info.id));
    m.note("The creature moves as one piece. Legs that walk need bones and an animation");
    Ok(m)
}

// ---------------------------------------------------------------- Garry's Mod

fn addon(i: &Input, kind: &str) -> Made {
    let mut m = Made::default();
    m.text("addon.json", pretty(&json!({"title": i.info.title, "type": kind, "tags": ["fun"], "ignore": ["source/*", "*.md"]})));
    m
}

/// Reads the triangles and draws them. `ID` is the short name.
const LOADER: &str = r#"local materials, parts

local function Load()
    materials = { [0] = Material("ID/car"), [1] = Material("ID/glass") }
    parts = {}
    local f = file.Open("data_static/ID.dat", "rb", "GAME")
    if not f then
        ErrorNoHalt("[ID] data_static/ID.dat is missing\n")
        return
    end
    for _ = 1, f:ReadULong() do
        local part = { wheel = f:ReadULong(), glass = f:ReadULong(), middle = Vector(f:ReadFloat(), f:ReadFloat(), f:ReadFloat()) }
        local count = f:ReadULong()
        part.mesh = Mesh()
        mesh.Begin(part.mesh, MATERIAL_TRIANGLES, count / 3)
        for _ = 1, count do
            mesh.Position(Vector(f:ReadFloat(), f:ReadFloat(), f:ReadFloat()))
            mesh.TexCoord(0, f:ReadFloat(), f:ReadFloat())
            local shade = math.floor(f:ReadFloat() * 255)
            mesh.Color(shade, shade, shade, 255)
            mesh.AdvanceVertex()
        end
        mesh.End()
        parts[#parts + 1] = part
    end
    f:Close()
end

local function DrawParts(place)
    if not parts then Load() end
    cam.PushModelMatrix(place)
    for glass = 0, 1 do
        render.SetMaterial(materials[glass])
        for _, part in ipairs(parts) do
            if part.glass == glass then part.mesh:Draw() end
        end
    end
    cam.PopModelMatrix()
end
"#;

fn send(id: &str) -> String {
    format!("    resource.AddFile(\"materials/{id}/car.vmt\")\n    resource.AddFile(\"materials/{id}/glass.vmt\")\n    resource.AddFile(\"data_static/{id}.dat\")\n")
}

fn gmod_object(i: &Input, figure: bool) -> Result<Made> {
    let (car, info) = (still(model(i)?), i.info);
    let (id, mut m) = (&info.id, addon(i, if figure { "npc" } else { "model" }));
    gmod::shape(&car, info, &mut m)?;
    // Forward is -Y there, and a unit is an inch.
    let (low, high) = (car.low * 39.37, car.high * 39.37);
    let vector = |a: f32, b: f32, c: f32| format!("Vector({a:.1}, {b:.1}, {c:.1})");
    let corners = [crate::gtasa::to_game(low), crate::gtasa::to_game(high)];
    let front = crate::gtasa::to_game(Vec3::Z);
    let bounds = (corners[0].min(corners[1]), corners[0].max(corners[1]));
    let (min, max) = (vector(bounds.0.x, bounds.0.y, bounds.0.z), vector(bounds.1.x, bounds.1.y, bounds.1.z));
    let size = car.high - car.low;
    let mass = if figure { 75.0 } else { (size.x * size.y * size.z * 120.0).clamp(1.0, 5000.0) };
    let think = if figure { "\n    function ENT:Think()\n        local best, near\n        for _, p in ipairs(player.GetAll()) do\n            local far = p:GetPos():DistToSqr(self:GetPos())\n            if far < 250000 and (not near or far < near) then best, near = p, far end\n        end\n        if best then\n            local to = (best:GetPos() - self:GetPos()):Angle()\n            self:SetAngles(LerpAngle(0.2, self:GetAngles(), Angle(0, to.y - TURN, 0)))\n        end\n        self:NextThink(CurTime() + 0.05)\n        return true\n    end\n".replace("TURN", &format!("{:.0}", front.y.atan2(front.x).to_degrees())) } else { String::new() };
    let body = if figure { "self:SetMoveType(MOVETYPE_NONE)" } else { "self:PhysWake()" };
    m.text(format!("lua/entities/{id}.lua"), format!("AddCSLuaFile()\n\nENT.Type = \"anim\"\nENT.Base = \"base_anim\"\nENT.PrintName = \"{}\"\nENT.Author = \"{}\"\nENT.Category = \"Torqsmith\"\nENT.Spawnable = true\n\nlocal MIN, MAX = {min}, {max}\n\nif SERVER then\n{}\n    function ENT:Initialize()\n        self:SetModel(\"models/hunter/blocks/cube025x025x025.mdl\")\n        self:PhysicsInitBox(MIN, MAX)\n        self:SetCollisionBounds(MIN, MAX)\n        self:SetSolid(SOLID_VPHYSICS)\n        local body = self:GetPhysicsObject()\n        if IsValid(body) then body:SetMass({mass:.0}) end\n        {body}\n    end\n{think}    return\nend\n\n{}\nfunction ENT:Initialize()\n    self:SetRenderBounds(MIN, MAX)\nend\n\nfunction ENT:Draw()\n    DrawParts(self:GetWorldTransformMatrix())\nend\n", info.title, info.author(), send(id), LOADER.replace("ID", id)));
    m.note("In the spawn menu: Entities, Torqsmith. The collision is a box around the model");
    if figure {
        m.note("A player model with moving arms and legs needs a skeleton. Rig the model in Blender with the bones of ValveBiped and build it with the model builder of the game; the sources are in the folder source");
    }
    Ok(m)
}

fn gmod_weapon(i: &Input) -> Result<Made> {
    let (car, info) = (still(model(i)?), i.info);
    let (id, mut m) = (&info.id, addon(i, "weapon"));
    gmod::shape(&car, info, &mut m)?;
    let long = (car.high - car.low).max_element();
    let scale = if long > 1.2 { 0.8 / long } else { 1.0 };
    let draw = LOADER.replace("ID", id);
    m.text(format!("lua/weapons/{id}/shared.lua"), format!("SWEP.PrintName = \"{}\"\nSWEP.Author = \"{}\"\nSWEP.Category = \"Torqsmith\"\nSWEP.Spawnable = true\nSWEP.UseHands = true\nSWEP.ViewModel = \"models/weapons/c_pistol.mdl\"\nSWEP.WorldModel = \"models/weapons/w_pistol.mdl\"\nSWEP.Primary.ClipSize = 18\nSWEP.Primary.DefaultClip = 54\nSWEP.Primary.Automatic = false\nSWEP.Primary.Ammo = \"Pistol\"\nSWEP.Secondary.ClipSize = -1\nSWEP.Secondary.DefaultClip = -1\nSWEP.Secondary.Automatic = false\nSWEP.Secondary.Ammo = \"none\"\n\n-- Place in the hand: size, forward, right, up and turn\nlocal SCALE, PLACE, TURN = {scale:.3}, Vector(6, 2, -2), Angle(0, 90, 0)\n\nfunction SWEP:PrimaryAttack()\n    if not self:CanPrimaryAttack() then return end\n    self:SetNextPrimaryFire(CurTime() + 0.12)\n    self:EmitSound(\"Weapon_Pistol.Single\")\n    self:ShootBullet(20, 1, 0.01)\n    self:TakePrimaryAmmo(1)\nend\n\nfunction SWEP:SecondaryAttack()\nend\n\nif SERVER then\n    AddCSLuaFile()\n{}    return\nend\n\n{draw}\nlocal function InHand(entity)\n    local bone = entity:LookupBone(\"ValveBiped.Bip01_R_Hand\")\n    local matrix = bone and entity:GetBoneMatrix(bone)\n    if not matrix then return end\n    matrix:Translate(PLACE)\n    matrix:Rotate(TURN)\n    matrix:Scale(Vector(SCALE, SCALE, SCALE))\n    DrawParts(matrix)\nend\n\nfunction SWEP:DrawWorldModel()\n    local owner = self:GetOwner()\n    if IsValid(owner) then InHand(owner) else DrawParts(self:GetWorldTransformMatrix()) end\nend\n\nfunction SWEP:PreDrawViewModel(view)\n    render.SetBlend(0)\nend\n\nfunction SWEP:PostDrawViewModel(view)\n    render.SetBlend(1)\n    InHand(view)\nend\n", info.title, info.author(), send(id)));
    m.note("Move the model in the hand with PLACE, TURN and SCALE at the start of shared.lua");
    Ok(m)
}

fn material(i: &Input, m: &mut Made) -> Result<()> {
    let id = &i.info.id;
    m.add(format!("materials/{id}/{id}.vtf"), gmod::vtf(&square(i.picture, 2048))?);
    m.text(format!("materials/{id}/{id}.vmt"), format!("\"VertexLitGeneric\"\n{{\n\t\"$basetexture\" \"{id}/{id}\"\n\t\"$phong\" \"1\"\n\t\"$phongexponent\" \"30\"\n\t\"$phongboost\" \"1\"\n\t\"$phongfresnelranges\" \"[0.2 0.6 1]\"\n}}\n"));
    Ok(())
}

fn gmod_player(i: &Input) -> Result<Made> {
    let (id, mut m) = (&i.info.id, addon(i, "model"));
    material(i, &mut m)?;
    m.text(format!("lua/autorun/server/{id}.lua"), format!("-- {}\nresource.AddFile(\"materials/{id}/{id}.vmt\")\n\nhook.Add(\"PlayerSpawn\", \"{id}\", function(player)\n    timer.Simple(0, function()\n        if not IsValid(player) then return end\n        for n, name in ipairs(player:GetMaterials()) do\n            -- Faces and eyes stay as they are.\n            if not name:find(\"face\") and not name:find(\"eye\") and not name:find(\"facemap\") then\n                player:SetSubMaterial(n - 1, \"{id}/{id}\")\n            end\n        end\n    end)\nend)\n", i.info.title));
    Ok(m)
}

fn gmod_look(i: &Input) -> Result<Made> {
    let (id, mut m) = (&i.info.id, addon(i, "effects"));
    material(i, &mut m)?;
    m.text(format!("lua/autorun/{id}.lua"), format!("list.Add(\"OverrideMaterials\", \"{id}/{id}\")\nif CLIENT then return end\nAddCSLuaFile()\nresource.AddFile(\"materials/{id}/{id}.vmt\")\n\nhook.Add(\"OnEntityCreated\", \"{id}\", function(entity)\n    timer.Simple(0, function()\n        if IsValid(entity) and entity:GetModel() == \"{}\" then entity:SetMaterial(\"{id}/{id}\") end\n    end)\nend)\n", i.base.to_lowercase()));
    m.note("The material is in the material tool of the game as well");
    Ok(m)
}

// ---------------------------------------------------------------- Arma 3 and DayZ

fn arma_picture(i: &Input, m: &mut Made) -> Result<String> {
    let id = &i.info.id;
    m.add(format!("@{id}/addons/{id}/data/look_co.paa"), arma::paa(&square(i.picture, 2048))?);
    m.text(format!("@{id}/mod.cpp"), arma::mod_cpp(i.info));
    Ok(format!("{id}\\data\\look_co.paa"))
}

fn arma_object(i: &Input) -> Result<Made> {
    let (id, class) = (&i.info.id, i.info.class());
    let mut m = arma::car(model(i)?, i.info, true)?;
    m.notes.clear();
    m.text(format!("@{id}/addons/{id}/config.cpp"), "");
    let place = format!("@{id}/addons/{id}/config.cpp");
    m.files.retain(|f| f.0 != place);
    m.text(place, format!("{}\nclass CfgVehicles\n{{\n\tclass NonStrategic;\n\tclass Land_{class}: NonStrategic\n\t{{\n\t\tauthor = \"{}\";\n\t\tscope = 2;\n\t\tscopeCurator = 2;\n\t\tdisplayName = \"{}\";\n\t\tmodel = \"\\{id}\\{id}.p3d\";\n\t\teditorCategory = \"EdCat_Structures\";\n\t\teditorSubcategory = \"EdSubcat_Default\";\n\t\thiddenSelections[] = {{\"camo\"}};\n\t\thiddenSelectionsTextures[] = {{\"{id}\\data\\body_co.paa\"}};\n\t}};\n}};\n", arma::patches(i.info, &["A3_Structures_F"], &[format!("Land_{class}")]), i.info.author(), i.info.title));
    m.note("The collision is a box around the model. Shape your own Geometry level in Object Builder for doors and rooms");
    Ok(m)
}

fn arma_uniform(i: &Input) -> Result<Made> {
    let (id, class, mut m) = (&i.info.id, i.info.class(), Made::default());
    let path = arma_picture(i, &mut m)?;
    let (title, author) = (&i.info.title, i.info.author());
    m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgVehicles\n{{\n\tclass B_Soldier_F;\n\tclass {class}: B_Soldier_F\n\t{{\n\t\tauthor = \"{author}\";\n\t\tscope = 2;\n\t\tscopeCurator = 2;\n\t\tdisplayName = \"{title}\";\n\t\tuniformClass = \"U_{class}\";\n\t\thiddenSelections[] = {{\"Camo\"}};\n\t\thiddenSelectionsTextures[] = {{\"{path}\"}};\n\t}};\n}};\n\nclass CfgWeapons\n{{\n\tclass Uniform_Base;\n\tclass UniformItem;\n\tclass U_{class}: Uniform_Base\n\t{{\n\t\tauthor = \"{author}\";\n\t\tscope = 2;\n\t\tdisplayName = \"{title}\";\n\t\tmodel = \"\\A3\\Characters_F\\Common\\Suitpacks\\suitpack_universal_F.p3d\";\n\t\thiddenSelections[] = {{\"camo\"}};\n\t\thiddenSelectionsTextures[] = {{\"{path}\"}};\n\t\tclass ItemInfo: UniformItem\n\t\t{{\n\t\t\tuniformModel = \"-\";\n\t\t\tuniformClass = \"{class}\";\n\t\t\tcontainerClass = \"Supply40\";\n\t\t\tmass = 40;\n\t\t}};\n\t}};\n}};\n", arma::patches(i.info, &["A3_Characters_F"], std::slice::from_ref(&class))));
    m.note("The picture has the layout of the combat fatigues of NATO: a3/characters_f/blufor/data/clothing1_co.paa");
    Ok(m)
}

fn arma_item(i: &Input, needs: &str, count: usize) -> Result<Made> {
    let (id, class, mut m) = (&i.info.id, i.info.class(), Made::default());
    let list = vec![format!("\"{}\"", arma_picture(i, &mut m)?); count].join(",");
    m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgWeapons\n{{\n\tclass {};\n\tclass {class}: {1}\n\t{{\n\t\tauthor = \"{}\";\n\t\tscope = 2;\n\t\tdisplayName = \"{}\";\n\t\thiddenSelectionsTextures[] = {{{list}}};\n\t}};\n}};\n", arma::patches(i.info, &[needs], &[]), i.base, i.info.author(), i.info.title));
    m.note("The picture takes the first places of the item. How many it has says hiddenSelections of its class in the config viewer of the game");
    Ok(m)
}

fn arma_flag(i: &Input) -> Result<Made> {
    let (id, class, mut m) = (&i.info.id, i.info.class(), Made::default());
    let path = arma_picture(i, &mut m)?;
    m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgVehicles\n{{\n\tclass FlagCarrier;\n\tclass Flag_{class}: FlagCarrier\n\t{{\n\t\tauthor = \"{}\";\n\t\tscope = 2;\n\t\tscopeCurator = 2;\n\t\tdisplayName = \"{}\";\n\t\tclass EventHandlers\n\t\t{{\n\t\t\tinit = \"(_this select 0) setFlagTexture '\\{path}'\";\n\t\t}};\n\t}};\n}};\n", arma::patches(i.info, &["A3_Structures_F_Mil_Flags"], &[format!("Flag_{class}")]), i.info.author(), i.info.title));
    Ok(m)
}

fn dayz_item(i: &Input, needs: &str, count: usize) -> Result<Made> {
    let (id, class, mut m) = (&i.info.id, i.info.class(), Made::default());
    let list = vec![format!("\"{}\"", arma_picture(i, &mut m)?); count].join(",");
    m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgVehicles\n{{\n\tclass {};\n\tclass {class}: {1}\n\t{{\n\t\tscope = 2;\n\t\tdisplayName = \"{}\";\n\t\tdescriptionShort = \"{}\";\n\t\thiddenSelectionsTextures[] = {{{list}}};\n\t}};\n}};\n", arma::patches(i.info, &[needs], std::slice::from_ref(&class)), i.base, i.info.title, i.info.about.replace(['"', '\n'], " ")));
    m.text(format!("@{id}/server/types.xml"), format!("<!-- Add this to types.xml of the mission, so that the item appears on the server -->\n<type name=\"{class}\">\n    <nominal>10</nominal>\n    <lifetime>14400</lifetime>\n    <restock>0</restock>\n    <min>5</min>\n    <quantmin>-1</quantmin>\n    <quantmax>-1</quantmax>\n    <cost>100</cost>\n    <flags count_in_cargo=\"0\" count_in_hoarder=\"0\" count_in_map=\"1\" count_in_player=\"0\" crafted=\"0\" deloot=\"0\"/>\n    <category name=\"clothes\"/>\n    <usage name=\"Town\"/>\n</type>\n"));
    m.note("Clothes have three places for pictures: on the ground, on men and on women. Compare hiddenSelections in the config of the game if the item looks wrong");
    Ok(m)
}

// ---------------------------------------------------------------- Cyberpunk 2077

fn raw_model(i: &Input) -> Result<(Made, String)> {
    let (id, car, mut m) = (&i.info.id, still(model(i)?), Made::default());
    let mut objects = Vec::<(String, usize, Geometry)>::new();
    for ((_, paint), g) in car.meshes() {
        for g in split(&g, 65_000) {
            objects.push((format!("submesh_{:02}_LOD_1", objects.len()), paint, g));
        }
    }
    let source = format!("archive_project/{id}/source");
    m.add(format!("{source}/raw/{id}/{id}.glb"), cyber::glb(&objects, &car)?);
    Ok((m, source))
}

fn cyber_object(i: &Input) -> Result<Made> {
    let (mut m, _) = raw_model(i)?;
    let id = &i.info.id;
    m.text(format!("archive_project/{id}/NEXT STEPS.md"), format!("# {}\n\n1. Make a project named `{id}` in the archive editor and copy `source` into it.\n2. Add a mesh of a similar object of the game, move it to `{id}` and rename it to `{id}.mesh`.\n3. Import `raw/{id}/{id}.glb` over it. Every object is one submesh.\n4. Give the materials their textures. They are inside the `.glb`.\n5. Pack and install. Place the object with Object Spawner or Appearance Menu Mod.\n", i.info.title));
    m.note("The model still has to go into an archive. NEXT STEPS.md inside the mod says how");
    Ok(m)
}

fn cyber_clothes(i: &Input) -> Result<Made> {
    let (mut m, source) = raw_model(i)?;
    let (id, title) = (&i.info.id, &i.info.title);
    m.text(format!("{source}/resources/r6/tweaks/{id}/{id}.yaml"), format!("# {title}\nItems.{id}:\n  $base: {}\n  entityName: {id}\n  appearanceName: {id}_\n  displayName: LocKey(\"{id}_name\")\n  localizedDescription: LocKey(\"{id}_text\")\n  quality: Quality.Legendary\n", i.base));
    m.text(format!("{source}/resources/{id}.archive.xl"), format!("factories:\n  - {id}\\factory.csv\nlocalization:\n  onscreens:\n    en-us: {id}\\localization\\en-us.json\n"));
    m.text(format!("{source}/raw/{id}/factory.csv.txt"), format!("{id};{id}\\{id}_root.ent;true\n"));
    m.text(format!("{source}/raw/{id}/localization/en-us.json.txt"), pretty(&json!([{"femaleVariant": title, "maleVariant": "", "primaryKey": "0", "secondaryKey": format!("{id}_name")}, {"femaleVariant": i.info.about, "maleVariant": "", "primaryKey": "0", "secondaryKey": format!("{id}_text")}])));
    m.text(format!("archive_project/{id}/NEXT STEPS.md"), format!("# {title}\n\nNeeds an archive editor, the loader for records and the loader for archives; https://wiki.redmodding.org has all three.\n\n1. Make a project named `{id}` in the archive editor and copy `source` into it.\n2. Add a piece of clothing of the game that sits in the same place: mesh, `.app` and `.ent`. Move them to `{id}`; the root entity is `{id}_root.ent` with an appearance named `{id}_`.\n3. Import `raw/{id}/{id}.glb` over the mesh. Weights for the skeleton come from the piece of the game: transfer them in Blender first, or the clothing does not move with the body.\n4. Make `factory.csv` and `en-us.json` in the archive editor with the texts beside the model.\n5. Pack and install. In the console of Cyber Engine Tweaks:\n\n```lua\nGame.AddToInventory('Items.{id}', 1)\n```\n"));
    m.note("The model still needs a skeleton and has to go into an archive. NEXT STEPS.md inside the mod says how");
    Ok(m)
}

fn cyber_weapon(i: &Input) -> Result<Made> {
    let (id, mut m) = (&i.info.id, Made::default());
    m.text(format!("r6/tweaks/{id}/{id}.yaml"), format!("# {}\nItems.{id}:\n  $base: {}\n  quality: Quality.Legendary\n  statModifiers:\n    - !append\n      $type: ConstantStatModifier\n      statType: BaseStats.CritChance\n      modifierType: Additive\n      value: 15\n", i.info.title, i.base));
    m.note(format!("Needs the loader for tweaks. In the console of the game: Game.AddToInventory('Items.{id}', 1)"));
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_can_be_made_and_passes_the_check() {
        let mut car = crate::car::tests::sample();
        // A floor to drive on
        car.pieces.iter_mut().for_each(|p| p.geometry.positions.iter_mut().for_each(|v| v.x *= 1.2));
        let info = Info { id: "my_thing".into(), title: "My Thing".into(), about: "Test".into(), ..Info::default() };
        let mut count = 0;
        for game in Game::ALL {
            for kind in of(game) {
                let picture = plain([20, 90, 200, 255], 100);
                let input = Input { info: &info, model: Some(&car), picture: &picture, base: kind.base.map_or("", |b| b.1[0]) };
                let m = make(kind, &input).unwrap_or_else(|e| panic!("{game:?} {}: {e}", kind.title));
                let bad: Vec<_> = super::super::check::check(game, &m.files).into_iter().filter(|p| p.error).collect();
                assert!(bad.is_empty() && !m.files.is_empty(), "{game:?} {}: {bad:?}", kind.title);
                for (name, data) in &m.files {
                    assert!(!name.contains("{") && !data.is_empty(), "{name}");
                    if [".lua", ".cpp", ".sii", ".yaml", ".mcfunction"].iter().any(|e| name.ends_with(e)) {
                        assert!(!String::from_utf8_lossy(data).contains("{0}"), "{name}");
                    }
                }
                if kind.model {
                    assert!(make(kind, &Input { model: None, ..input }).is_err());
                }
                if kind.base.is_some() {
                    assert!(make(kind, &Input { base: "../x", ..input }).is_err());
                }
                count += 1;
            }
        }
        assert!(count > 30, "{count}");
    }

    #[test]
    fn a_track_has_ground_and_places() {
        let info = Info { id: "ring".into(), ..Info::default() };
        let picture = plain([90; 4], 16);
        let m = make(&of(Game::AssettoCorsa)[0], &Input { info: &info, model: Some(&crate::car::tests::sample()), picture: &picture, base: "" }).unwrap();
        let k = super::super::kn5::Kn5::read(&m.files.iter().find(|f| f.0.ends_with(".kn5")).unwrap().1).unwrap();
        let root = k.root.as_ref().unwrap();
        for need in ["AC_START_0", "AC_PIT_0", "AC_HOTLAP_START_0", "AC_TIME_0_L", "AC_TIME_0_R"] {
            assert!(root.children.iter().any(|n| n.name == need), "{need}");
        }
        assert!(k.meshes().iter().any(|m| m.0.contains("1ROAD")));
    }
}
