//! Assetto Corsa, BeamNG, the truck games, Garry's Mod, Arma, DayZ and Cyberpunk.

use super::{Ask::*, In, Need, Recipe, clean, number, recipes, token};
use crate::{Result, err, games::{Made, arma, scs}};
use serde_json::{Value, json};
use std::fmt::Write;

const NONE: Need = Need::Nothing;

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).expect("plain values")
}

fn round(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}

/// Numbers of a row from a place on
fn numbers(r: &[String], from: usize, count: usize) -> Result<Vec<f32>> {
    (from..from + count).map(|k| number(r, k, "each part after the name")).collect()
}

fn addon(i: &In, mut m: Made) -> Result<Made> {
    let id = &i.info.id;
    for f in &mut m.files {
        f.0 = format!("{id}/{}", f.0);
    }
    m.text(format!("{id}/addon.json"), pretty(&json!({"title": i.info.title, "type": "servercontent", "tags": ["fun"], "ignore": ["*.psd"]})));
    m.note(format!("Put the folder {id} into garrysmod/addons"));
    Ok(m)
}

/// An Arma or DayZ mod of one folder with a config
fn arma_mod(i: &In, config: String, mut files: Vec<(String, Vec<u8>)>, needs: &[&str]) -> Made {
    let (id, mut m) = (&i.info.id, Made::default());
    files.insert(0, ("config.cpp".into(), (arma::patches(i.info, needs, &[]) + &config).into_bytes()));
    m.files = files.into_iter().map(|f| (format!("@{id}/addons/{id}/{}", f.0), f.1)).collect();
    m.text(format!("@{id}/mod.cpp"), arma::mod_cpp(i.info));
    m.note(format!("Pack the folder addons/{id} to {id}.pbo. Export with \"As a finished mod\" does it"));
    m
}

pub const CORSA: &[Recipe] = recipes! {
    "Race server", "Everything a server needs: track, cars, times and rules", NONE, [
        "track" "Track" "Folder of the track" Text("ks_nordschleife"),
        "layout" "Layout" "Folder of the layout, - for none" Text("nordschleife"),
        "cars" "Cars" "Folder of the car, skin, and for a fixed place the SteamID" Lines("ks_porsche_911_gt3_r_2016, 00_racing_911\nks_porsche_911_gt3_r_2016, 00_racing_911"),
        "practice" "Practice" "Minutes, 0 is none" Number(0.0, 600.0, 15.0),
        "qualify" "Qualifying" "Minutes, 0 is none" Number(0.0, 600.0, 10.0),
        "laps" "Laps of the race" "" Number(0.0, 500.0, 5.0),
        "damage" "Damage" "Percent" Number(0.0, 100.0, 50.0),
        "fuel" "Fuel" "Percent of the usual use" Number(0.0, 500.0, 100.0),
        "tyres" "Wear of tyres" "Percent of the usual wear" Number(0.0, 500.0, 100.0),
        "air" "Air" "Degrees" Number(0.0, 36.0, 22.0),
        "port" "Port" "Open it in your router" Number(1024.0, 65000.0, 9600.0),
    ] => |i| {
        let rows = i.rows("cars", 1)?;
        let mut entries = String::new();
        let mut cars: Vec<String> = Vec::new();
        for (n, r) in rows.iter().enumerate() {
            let car = token(&r[0], "folder of a car")?;
            if !cars.iter().any(|c| c == car) { cars.push(car.into()); }
            let _ = write!(entries, "[CAR_{n}]\nMODEL={car}\nSKIN={}\nSPECTATOR_MODE=0\nDRIVERNAME=\nTEAM=\nGUID={}\nBALLAST=0\nRESTRICTOR=0\n\n", r.get(1).map_or("", |s| s), r.get(2).map_or("", |s| s));
        }
        let (layout, port) = (i.get("layout"), i.whole("port"));
        let mut cfg = format!("[SERVER]\nNAME={}\nCARS={}\nTRACK={}\nCONFIG_TRACK={}\nSUN_ANGLE=16\nMAX_CLIENTS={}\nRACE_OVER_TIME=120\nALLOWED_TYRES_OUT=2\nUDP_PORT={port}\nTCP_PORT={port}\nHTTP_PORT={}\nPASSWORD=\nADMIN_PASSWORD=\nLOOP_MODE=1\nREGISTER_TO_LOBBY=0\nPICKUP_MODE_ENABLED=1\nSLEEP_TIME=1\nCLIENT_SEND_INTERVAL_HZ=18\nFUEL_RATE={}\nDAMAGE_MULTIPLIER={}\nTYRE_WEAR_RATE={}\nABS_ALLOWED=1\nTC_ALLOWED=1\nAUTOCLUTCH_ALLOWED=1\nSTABILITY_ALLOWED=0\nTYRE_BLANKETS_ALLOWED=1\nVOTING_QUORUM=70\nVOTE_DURATION=20\nKICK_QUORUM=85\nBLACKLIST_MODE=1\n\n", i.info.title, cars.join(";"), token(&i.get("track"), "folder of a track")?, if layout == "-" { "" } else { &layout }, rows.len(), port - 1519, i.whole("fuel"), i.whole("damage"), i.whole("tyres"));
        for (key, name, minutes) in [("PRACTICE", "Practice", i.whole("practice")), ("QUALIFY", "Qualify", i.whole("qualify"))] {
            if minutes > 0 { let _ = write!(cfg, "[{key}]\nNAME={name}\nTIME={minutes}\nIS_OPEN=1\n\n"); }
        }
        if i.whole("laps") > 0 { let _ = write!(cfg, "[RACE]\nNAME=Race\nLAPS={}\nWAIT_TIME=60\nIS_OPEN=1\n\n", i.whole("laps")); }
        let _ = write!(cfg, "[DYNAMIC_TRACK]\nSESSION_START=96\nRANDOMNESS=1\nSESSION_TRANSFER=80\nLAP_GAIN=20\n\n[WEATHER_0]\nGRAPHICS=3_clear\nBASE_TEMPERATURE_AMBIENT={}\nBASE_TEMPERATURE_ROAD=8\nVARIATION_AMBIENT=1\nVARIATION_ROAD=1\n", i.whole("air"));
        let mut m = Made::default();
        m.text("server/cfg/server_cfg.ini", cfg);
        m.text("server/cfg/entry_list.ini", entries);
        m.note("The folder server belongs into the folder of the game. Set ADMIN_PASSWORD yourself before others can join");
        Ok(m)
    };
    "Grip of the ground", "Grip, dust and shaking of road, grass, sand and kerbs of a track", NONE, [
        "track" "Track" "Folder of the track, with /layout if it has one" Text("my_track"),
        "list" "Ground" "Name in the model, grip, dust, shaking, counts as track" Lines("ROAD, 0.98, 0, 0, yes\nKERB, 0.93, 0, 1, yes\nGRASS, 0.6, 0.1, 0.5, no\nSAND, 0.45, 1, 0.3, no"),
    ] => |i| {
        let mut out = String::new();
        for (n, r) in i.rows("list", 5)?.iter().enumerate() {
            let v = numbers(r, 1, 3)?;
            let key = token(&r[0], "name of ground")?.to_uppercase();
            let _ = write!(out, "[SURFACE_{n}]\nKEY={key}\nFRICTION={:.3}\nDAMPING={}\nWAV={}\nWAV_PITCH={}\nFF_EFFECT={}\nDIRT_ADDITIVE={:.3}\nIS_VALID_TRACK={}\nBLACK_FLAG_TIME=0\nSIN_HEIGHT=0\nSIN_LENGTH=0\nIS_PITLANE={}\nVIBRATION_GAIN={:.2}\nVIBRATION_LENGTH={}\n\n", v[0].clamp(0.0, 2.0), if r[4] == "no" { "0.1" } else { "0" }, match key.as_str() { "KERB" => "kerb.wav", "GRASS" => "grass.wav", "SAND" => "sand.wav", _ => "" }, if v[2] > 0.0 { "1.3" } else { "0" }, if key == "KERB" { "1" } else { "NULL" }, v[1], i32::from(r[4] != "no"), i32::from(key == "PITLANE"), v[2], if v[2] > 0.0 { "1.5" } else { "0" });
        }
        let mut m = Made::default();
        m.text(format!("content/tracks/{}/data/surfaces.ini", token(&i.get("track"), "folder of a track")?), out);
        m.note("The names are the letters behind the number in the meshes of the model, such as 1ROAD");
        Ok(m)
    };
    "Lamps for a track", "Light at night. Needs the extension for lights and weather (CSP)", NONE, [
        "track" "Track" "Folder of the track" Text("my_track"),
        "list" "Lamps" "x, y (up), z" Lines("10, 6, 20\n30, 6, 20"),
        "color" "Color" "" Color([255, 214, 170]),
        "power" "Brightness" "" Number(0.1, 50.0, 5.0),
        "range" "Reaches" "Meters" Number(2.0, 300.0, 40.0),
        "spot" "Width" "Degrees, 360 shines everywhere" Number(10.0, 360.0, 140.0),
        "always" "By day too" "" Switch(false),
    ] => |i| {
        let c = i.color("color").map(|c| f32::from(c) / 255.0);
        let mut out = String::from("[INCLUDE: common/conditions.ini]\n\n");
        for (n, r) in i.rows("list", 3)?.iter().enumerate() {
            let p = numbers(r, 0, 3)?;
            let _ = write!(out, "[LIGHT_{}_{n}]\nACTIVE=1\nPOSITION={:.3},{:.3},{:.3}\nDIRECTION=0,-1,0\nSPOT={}\nSPOT_SHARPNESS=0.4\nRANGE={:.1}\nRANGE_GRADIENT_OFFSET=0.2\nCOLOR={:.3},{:.3},{:.3},{:.2}\n{}FADE_AT=400\nFADE_SMOOTH=50\n\n", i.info.class(), p[0], p[1], p[2], i.whole("spot"), i.num("range"), c[0], c[1], c[2], i.num("power"), if i.on("always") { "" } else { "CONDITION=NIGHT_SMOOTH\n" });
        }
        let mut m = Made::default();
        m.text(format!("content/tracks/{}/extension/ext_config.ini", token(&i.get("track"), "folder of a track")?), out);
        m.note("If the track has an ext_config.ini already, add the lines to it");
        Ok(m)
    };
};

pub const BEAM: &[Recipe] = recipes! {
    "Ready tuned car", "A configuration for a car of the game, with parts and values", NONE, [
        "car" "Car" "Folder in vehicles" Text("etk800"),
        "parts" "Parts" "Slot, part. Names as the parts menu shows them with Show names of parts" Lines("etk800_bumper_F, etk800_bumper_F_sport"),
        "vars" "Values" "Variable, value. Empty lines are fine" Lines("$tirepressure_F, 32"),
        "paint" "Color" "" Color([30, 60, 120]),
        "metal" "Metallic" "" Number(0.0, 1.0, 0.8),
    ] => |i| {
        let car = i.get("car");
        token(&car, "folder of a car")?;
        let pairs = |key: &str| -> Vec<(String, String)> { i.get(key).lines().filter_map(|l| l.split_once(',')).map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned())).collect() };
        let parts: serde_json::Map<_, _> = pairs("parts").into_iter().map(|(a, b)| (a, json!(b))).collect();
        let vars: serde_json::Map<_, _> = pairs("vars").into_iter().filter_map(|(a, b)| Some((a, json!(round(b.parse().ok()?))))).collect();
        let c = i.color("paint").map(|c| round(f32::from(c) / 255.0));
        let mut m = Made::default();
        m.text(format!("vehicles/{car}/{}.pc", i.info.id), pretty(&json!({"format": 2, "model": car, "mainPartName": car, "parts": parts, "vars": vars, "paints": [{"baseColor": [c[0], c[1], c[2], 1.0], "metallic": round(i.num("metal")), "roughness": 0.35, "clearcoat": 1.0, "clearcoatRoughness": 0.05}]})));
        m.text(format!("vehicles/{car}/info_{}.json", i.info.id), pretty(&json!({"Configuration": i.info.title, "Config Type": "Custom", "Description": i.info.about})));
        m.note("Pack it as .zip and put it into the folder mods of your user folder");
        Ok(m)
    };
    "Time trial", "A way with checkpoints on a map of the game", NONE, [
        "map" "Map" "Folder in levels" Text("gridmap_v2"),
        "car" "Car" "Folder in vehicles" Text("etk800"),
        "start" "Start" "x, y, z" Text("0, 0, 101"),
        "list" "Checkpoints" "x, y, z and how wide" Lines("60, 0, 101, 8\n120, 40, 101, 8\n0, 80, 101, 8"),
        "laps" "Laps" "" Number(1.0, 50.0, 1.0),
    ] => |i| {
        let (map, car, id) = (i.get("map"), i.get("car"), &i.info.id);
        token(&map, "folder of a map")?;
        token(&car, "folder of a car")?;
        let start: Vec<f32> = i.get("start").split(',').filter_map(|v| v.trim().parse().ok()).collect();
        if start.len() != 3 { return err("Start: three numbers with commas between them"); }
        let mut prefab = format!("//--- OBJECT WRITE BEGIN ---\n$ThePrefab = new SimGroup() {{\n   canSave = \"1\";\n   canSaveDynamicFields = \"1\";\n      groupPosition = \"0 0 0\";\n\n   new BeamNGVehicle(scenario_player0) {{\n      JBeam = \"{car}\";\n      dataBlock = \"default_vehicle\";\n      position = \"{} {} {}\";\n      rotation = \"1 0 0 0\";\n      canSave = \"1\";\n      canSaveDynamicFields = \"1\";\n   }};\n", start[0], start[1], start[2]);
        let mut way = Vec::new();
        for (n, r) in i.rows("list", 4)?.iter().enumerate() {
            let v = numbers(r, 0, 4)?;
            let name = format!("{id}_wp{}", n + 1);
            let _ = write!(prefab, "   new BeamNGWaypoint({name}) {{\n      drawDebug = \"0\";\n      directionalWaypoint = \"0\";\n      position = \"{} {} {}\";\n      scale = \"{3} {3} {3}\";\n      rotationMatrix = \"1 0 0 0 1 0 0 0 1\";\n      canSave = \"1\";\n      canSaveDynamicFields = \"1\";\n   }};\n", v[0], v[1], v[2], v[3].max(1.0));
            way.push(name);
        }
        prefab += "};\n//--- OBJECT WRITE END ---\n";
        let mut m = Made::default();
        let base = format!("levels/{map}/scenarios/{id}/{id}");
        m.text(format!("{base}.json"), pretty(&json!([{"name": i.info.title, "description": i.info.about, "difficulty": 20, "authors": i.info.author(), "lapCount": i.whole("laps"), "lapConfig": way, "vehicles": {"scenario_player0": {"playerUsable": true, "startFocus": true}}, "prefabs": [format!("{base}.prefab")]}])));
        m.text(format!("{base}.prefab"), prefab);
        m.note("Pack it as .zip and put it into the folder mods of your user folder. It is listed under Scenarios");
        m.note("Places are shown by the world editor of the game (F11)");
        Ok(m)
    };
    "World values", "Gravity, time of day and speed of time", NONE, [
        "gravity" "Gravity" "-9.81 is the earth, -1.62 the moon" Number(-50.0, 10.0, -9.81),
        "time" "Time of day" "Hour" Number(0.0, 24.0, 19.0),
        "runs" "Time goes on" "" Switch(false),
        "slow" "Speed of the game" "1 is real time" Number(0.01, 1.0, 1.0),
    ] => |i| {
        // the game counts from noon: 0 is 12 o'clock, 0.5 is midnight
        let time = ((i.num("time") - 12.0) / 24.0).rem_euclid(1.0);
        let mut m = Made::default();
        m.text(format!("lua/ge/extensions/{}.lua", i.info.id), format!("local M = {{}}\n\nlocal function set()\n  core_environment.setGravity({:.3})\n  local t = core_environment.getTimeOfDay()\n  if t then\n    t.time = {time:.4}\n    t.play = {}\n    core_environment.setTimeOfDay(t)\n  end\n  simTimeAuthority.set({:.3})\nend\n\nM.onClientStartMission = set\nM.onExtensionLoaded = function() if getMissionFilename() ~= '' then set() end end\n\nreturn M\n", i.num("gravity"), i.on("runs"), i.num("slow")));
        m.text(format!("scripts/{}/modScript.lua", i.info.id), format!("setExtensionUnloadMode('{0}', 'manual')\nload('{0}')\n", i.info.id));
        m.note("Pack it as .zip and put it into the folder mods of your user folder");
        Ok(m)
    };
};

pub const TRUCK: &[Recipe] = recipes! {
    "Radio stations", "Your own stations in the radio of the truck", NONE, [
        "list" "Stations" "Address of the stream, name, kind of music, language, kbit" Lines("https://stream.example.com/rock.mp3, My Rock, Rock, EN, 128"),
    ] => |i| {
        let rows = i.rows("list", 5)?;
        let mut out = format!("SiiNunit\n{{\nlive_stream_def : .live_streams\n{{\n\tstream_data: {}\n", rows.len());
        for (n, r) in rows.iter().enumerate() {
            if !r[0].starts_with("http://") && !r[0].starts_with("https://") { return err(format!("{}: an address starts with https://", r[0])); }
            if r.iter().any(|p| p.contains('|')) { return err("Stations: no | inside"); }
            let _ = writeln!(out, "\tstream_data[{n}]: \"{}|{}|{}|{}|{}|0\"", r[0], r[1], r[2], r[3], number(r, 4, "the last part")?.max(0.0) as i32);
        }
        out += "}\n}\n";
        let mut m = Made::default();
        m.text("live_streams.sii", out);
        m.note("This is no mod for the mod manager: put the file into Documents/Euro Truck Simulator 2 or American Truck Simulator, in place of the old one");
        Ok(m)
    };
    "Freight", "New goods with weight and pay", NONE, [
        "name" "Name" "" Text("Game Consoles"),
        "bodies" "Trailers" "One kind on each line: curtainside, dryvan, refrigerated, flatbed, container, dumper" Lines("curtainside\ndryvan"),
        "mass" "Weight of one" "kg" Number(1.0, 60000.0, 500.0),
        "volume" "Room for one" "Cubic meters" Number(0.01, 200.0, 2.0),
        "pay" "Pay" "For one and each km" Number(0.001, 50.0, 0.12),
        "fragile" "Breaks easily" "0 to 1" Number(0.0, 1.0, 0.6),
        "valuable" "Valuable" "Needs the skill" Switch(true),
        "adr" "Danger class" "0 is none" Number(0.0, 9.0, 0.0),
        "chance" "How often" "1 is usual" Number(0.1, 10.0, 1.0),
        "out" "Sent by" "Names of companies, as in def/company" Lines("tradeaux\nlkwlog"),
        "in" "Taken by" "Names of companies" Lines("posped\ntradeaux"),
    ] => |i| {
        let (id, mut m) = (scs::token(&i.info.id).trim_end_matches('_').to_owned(), Made::default());
        scs::manifest(&mut m, i.info, "cargo_pack")?;
        let mut c = format!("cargo_data : cargo.{id}\n{{\n\tname: \"{}\"\n\tfragility: {:.2}\n\tmass: {:.1}\n\tvolume: {:.3}\n\tunit_reward_per_km: {:.4}\n\tunit_load_time: 1\n\tprob_coef: {:.2}\n", i.get("name"), i.num("fragile"), i.num("mass"), i.num("volume"), i.num("pay"), i.num("chance"));
        if i.on("valuable") { c += "\tvaluable: true\n"; }
        if i.whole("adr") > 0 { let _ = writeln!(c, "\tadr_class: {}", i.whole("adr")); }
        for (n, r) in i.rows("bodies", 1)?.iter().enumerate() { let _ = writeln!(c, "\tbody_types[{n}]: {}", token(&r[0], "kind of trailer")?); }
        if i.num("fragile") >= 0.7 { c += "\tgroup[]: fragile\n"; }
        m.text(format!("def/cargo/{id}.sii"), c + "}\n");
        m.text(format!("def/cargo.{id}.sii"), format!("SiiNunit\n{{\n@include \"cargo/{id}.sii\"\n}}\n"));
        for (key, side) in [("out", "out"), ("in", "in")] {
            for r in i.rows(key, 1)? {
                m.text(format!("def/company/{}/{side}/{id}.sii", token(&r[0], "company")?), format!("SiiNunit\n{{\ncargo_def : .{id}\n{{\n\tcargo: cargo.{id}\n}}\n}}\n"));
            }
        }
        m.note("New goods show up after some days in the game, when the market has changed");
        Ok(m)
    };
    "Words of the game", "Other names for companies, goods and menus", NONE, [
        "language" "Language" "" Choice(&[("en_gb", "English"), ("de_de", "German"), ("fr_fr", "French"), ("es_es", "Spanish"), ("it_it", "Italian"), ("pl_pl", "Polish"), ("tr_tr", "Turkish"), ("ru_ru", "Russian")]),
        "list" "Words" "Key = text, as in the files of locale" Lines("quit_game = See you soon"),
    ] => |i| {
        let all: Vec<(String, String)> = i.get("list").lines().filter_map(|l| l.split_once('=')).map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned())).filter(|p| !p.0.is_empty()).collect();
        if all.is_empty() { return err("Words: write lines such as key = text"); }
        let mut m = Made::default();
        scs::manifest(&mut m, i.info, "other")?;
        let body: String = all.iter().map(|(k, v)| format!("\tkey[]: \"{k}\"\n\tval[]: \"{v}\"\n")).collect();
        m.text(format!("locale/{}/local_module.{}.sii", i.get("language"), scs::token(&i.info.id)), format!("SiiNunit\n{{\nlocalization_db : .localization\n{{\n{body}}}\n}}\n"));
        Ok(m)
    };
};

pub const GMOD: &[Recipe] = recipes! {
    "Persons and enemies", "Own entries in the NPC list of the menu", NONE, [
        "list" "Persons" "Name, kind, model, life, weapon" Lines("Guard, npc_combine_s, models/combine_super_soldier.mdl, 200, weapon_ar2\nFriend, npc_citizen, models/humans/group03/male_07.mdl, 150, weapon_smg1"),
        "category" "List" "" Text("My Persons"),
    ] => |i| {
        let mut out = String::new();
        for (n, r) in i.rows("list", 5)?.iter().enumerate() {
            let _ = write!(out, "list.Set(\"NPC\", \"{}_{n}\", {{\n    Name = \"{}\",\n    Class = \"{}\",\n    Category = \"{}\",\n    Model = \"{}\",\n    Health = {},\n    Weapons = {{ \"{}\" }}\n}})\n\n", i.info.id, r[0], token(&r[1], "kind")?, i.get("category"), token(&r[2], "model")?, number(r, 3, "the life")?.max(1.0) as i32, token(&r[4], "weapon")?);
        }
        let mut m = Made::default();
        m.text(format!("lua/autorun/{}.lua", i.info.id), out);
        addon(i, m)
    };
    "Game mode", "Teams, weapons and points, to build on", NONE, [
        "one" "First team" "" Text("Red"),
        "two" "Second team" "" Text("Blue"),
        "weapons" "Weapons" "One on each line" Lines("weapon_pistol\nweapon_smg1\nweapon_crowbar"),
        "speed" "Speed" "" Number(50.0, 2000.0, 260.0),
        "life" "Life" "" Number(1.0, 1000.0, 100.0),
        "wait" "Back after" "Seconds" Number(0.0, 60.0, 4.0),
        "win" "Points to win" "" Number(1.0, 1000.0, 25.0),
    ] => |i| {
        let id = &i.info.id;
        let weapons: Vec<String> = i.rows("weapons", 1)?.iter().map(|r| Ok(format!("\"{}\"", token(&r[0], "weapon")?))).collect::<Result<_>>()?;
        let base = format!("gamemodes/{id}");
        let mut m = Made::default();
        m.text(format!("{base}/{id}.txt"), format!("\"{id}\"\n{{\n\t\"base\"\t\t\"base\"\n\t\"title\"\t\t\"{}\"\n\t\"maps\"\t\t\"^gm_\"\n\t\"menusystem\"\t\"1\"\n}}\n", i.info.title));
        m.text(format!("{base}/gamemode/shared.lua"), format!("GM.Name = \"{}\"\nGM.Author = \"{}\"\nDeriveGamemode(\"base\")\n\nteam.SetUp(1, \"{}\", Color(220, 70, 60))\nteam.SetUp(2, \"{}\", Color(70, 120, 230))\n", i.info.title, i.info.author(), i.get("one"), i.get("two")));
        m.text(format!("{base}/gamemode/cl_init.lua"), "include(\"shared.lua\")\n\nhook.Add(\"HUDPaint\", \"TeamPoints\", function()\n    for n = 1, 2 do\n        draw.SimpleText(team.GetName(n) .. \": \" .. team.GetScore(n), \"DermaLarge\", ScrW() / 2 + (n == 1 and -20 or 20), 20, team.GetColor(n), n == 1 and TEXT_ALIGN_RIGHT or TEXT_ALIGN_LEFT)\n    end\nend)\n");
        m.text(format!("{base}/gamemode/init.lua"), format!("AddCSLuaFile(\"cl_init.lua\")\nAddCSLuaFile(\"shared.lua\")\ninclude(\"shared.lua\")\n\nlocal weapons = {{ {} }}\nlocal speed, life, wait, win = {}, {}, {:.1}, {}\n\nfunction GM:PlayerInitialSpawn(ply)\n    ply:SetTeam(team.NumPlayers(1) <= team.NumPlayers(2) and 1 or 2)\nend\n\nfunction GM:PlayerSpawn(ply)\n    ply:SetModel(ply:Team() == 1 and \"models/player/group03/male_07.mdl\" or \"models/player/police.mdl\")\n    ply:SetupHands()\n    ply:SetRunSpeed(speed)\n    ply:SetWalkSpeed(speed * 0.7)\n    ply:SetMaxHealth(life)\n    ply:SetHealth(life)\n    self:PlayerLoadout(ply)\nend\n\nfunction GM:PlayerLoadout(ply)\n    for _, name in ipairs(weapons) do ply:Give(name) end\n    ply:GiveAmmo(200, \"Pistol\", true)\n    ply:GiveAmmo(200, \"SMG1\", true)\nend\n\n-- no harm inside a team\nfunction GM:PlayerShouldTakeDamage(ply, attacker)\n    return not (attacker:IsPlayer() and attacker ~= ply and attacker:Team() == ply:Team())\nend\n\nfunction GM:PlayerDeath(victim, _, attacker)\n    victim.BackAt = CurTime() + wait\n    if IsValid(attacker) and attacker:IsPlayer() and attacker ~= victim then\n        attacker:AddFrags(1)\n        team.AddScore(attacker:Team(), 1)\n        if team.GetScore(attacker:Team()) >= win then\n            PrintMessage(HUD_PRINTCENTER, team.GetName(attacker:Team()) .. \" wins!\")\n            team.SetScore(1, 0)\n            team.SetScore(2, 0)\n        end\n    end\nend\n\nfunction GM:PlayerDeathThink(ply)\n    if CurTime() >= (ply.BackAt or 0) then ply:Spawn() end\nend\n", weapons.join(", "), i.whole("speed"), i.whole("life"), i.num("wait"), i.whole("win")));
        addon(i, m)
    };
    "Tool for the tool gun", "A tool that changes what you aim at", NONE, [
        "title" "Name" "" Text("Painter"),
        "does" "What it does" "" Choice(&[("color", "Gives it a color"), ("size", "Makes it bigger or smaller"), ("fire", "Sets it on fire"), ("weight", "Changes its weight"), ("float", "Takes its gravity away")]),
        "value" "Value" "Size, weight or seconds of fire" Number(0.1, 5000.0, 2.0),
        "color" "Color" "" Color([90, 160, 255]),
    ] => |i| {
        let (c, v, id) = (i.color("color"), i.num("value"), &i.info.id);
        let (on, off) = match i.get("does").as_str() {
            "color" => (format!("ent:SetColor(Color({}, {}, {}))", c[0], c[1], c[2]), "ent:SetColor(color_white)".to_owned()),
            "size" => (format!("ent:SetModelScale({:.2}, 0.3)", v.min(20.0)), "ent:SetModelScale(1, 0.3)".into()),
            "fire" => (format!("ent:Ignite({v:.1})"), "ent:Extinguish()".into()),
            "weight" => (format!("if IsValid(phys) then phys:SetMass({v:.1}) end"), "if IsValid(phys) then phys:SetMass(50) end".into()),
            _ => ("if IsValid(phys) then phys:EnableGravity(false) phys:Wake() end".into(), "if IsValid(phys) then phys:EnableGravity(true) phys:Wake() end".into()),
        };
        let part = |name: &str, what: &str| format!("function TOOL:{name}(trace)\n    local ent = trace.Entity\n    if not IsValid(ent) or ent:IsPlayer() then return false end\n    if CLIENT then return true end\n    local phys = ent:GetPhysicsObject()\n    {what}\n    return true\nend\n\n");
        let mut m = Made::default();
        m.text(format!("lua/weapons/gmod_tool/stools/{id}.lua"), format!("TOOL.Category = \"Torqsmith\"\nTOOL.Name = \"#tool.{id}.name\"\n\nif CLIENT then\n    language.Add(\"tool.{id}.name\", \"{}\")\n    language.Add(\"tool.{id}.desc\", \"{}\")\n    language.Add(\"tool.{id}.0\", \"Left: change. Right: put back.\")\nend\n\n{}{}function TOOL.BuildCPanel(panel)\n    panel:Help(\"{1}\")\nend\n", i.get("title"), i.info.about.replace(['"', '\\', '\n'], " "), part("LeftClick", &on), part("RightClick", &off)));
        addon(i, m)
    };
    "Players", "Speed, jump, life and damage for all players", NONE, [
        "walk" "Walk" "200 is usual" Number(10.0, 3000.0, 200.0),
        "run" "Run" "400 is usual" Number(10.0, 5000.0, 500.0),
        "jump" "Jump" "200 is usual" Number(0.0, 3000.0, 260.0),
        "life" "Life" "" Number(1.0, 10000.0, 100.0),
        "gravity" "Gravity" "1 is usual" Number(0.05, 5.0, 1.0),
        "fall" "Damage by falling" "1 is usual" Number(0.0, 10.0, 1.0),
        "shots" "Damage by shots" "1 is usual" Number(0.0, 20.0, 1.0),
    ] => |i| {
        let id = &i.info.id;
        let mut m = Made::default();
        m.text(format!("lua/autorun/server/{id}.lua"), format!("hook.Add(\"PlayerSpawn\", \"{id}\", function(ply)\n    -- after the game mode has set its own values\n    timer.Simple(0, function()\n        if not IsValid(ply) then return end\n        ply:SetWalkSpeed({})\n        ply:SetRunSpeed({})\n        ply:SetJumpPower({})\n        ply:SetMaxHealth({4})\n        ply:SetHealth({4})\n        ply:SetGravity({:.2})\n    end)\nend)\n\nhook.Add(\"EntityTakeDamage\", \"{id}\", function(target, info)\n    if not target:IsPlayer() then return end\n    if info:IsFallDamage() then\n        info:ScaleDamage({5:.2})\n    elseif info:IsBulletDamage() then\n        info:ScaleDamage({6:.2})\n    end\nend)\n", i.whole("walk"), i.whole("run"), i.whole("jump"), i.num("gravity"), i.whole("life"), i.num("fall"), i.num("shots")));
        addon(i, m)
    };
    "Own sounds", "Sounds for scripts and the sound list, or in place of one of the game", Need::Files { ends: &["wav", "mp3", "ogg"], one: false, free: false }, [
        "replace" "In place of" "Path of a sound of the game with the same ending, - for none" Text("-"),
        "volume" "Volume" "" Number(0.0, 1.0, 1.0),
        "level" "Carries" "Decibel, 75 is usual" Number(0.0, 140.0, 75.0),
    ] => |i| {
        let (id, mut m, mut list, old) = (&i.info.id, Made::default(), String::new(), i.get("replace"));
        for (name, d) in i.files {
            let file = clean(name);
            let stem = file.rsplit_once('.').map_or(file.as_str(), |s| s.0);
            m.add(format!("sound/{id}/{file}"), d.clone());
            let _ = writeln!(list, "sound.Add({{ name = \"{id}.{stem}\", channel = CHAN_AUTO, volume = {:.2}, level = {}, pitch = 100, sound = \"{id}/{file}\" }})", i.num("volume"), i.whole("level"));
        }
        if old != "-" {
            token(&old, "path of a sound")?;
            let end = old.rsplit('.').next().unwrap_or("").to_lowercase();
            let Some((_, d)) = i.files.iter().find(|f| f.0.to_lowercase().ends_with(&format!(".{end}"))) else { return err(format!("In place of: none of your files ends with .{end}")) };
            m.add(format!("sound/{}", old.trim_start_matches("sound/")), d.clone());
        }
        m.text(format!("lua/autorun/{id}_sounds.lua"), list);
        m.note(".wav has to be 16 bit with 44100 or 22050 Hz");
        addon(i, m)
    };
};

pub const ARMA: &[Recipe] = recipes! {
    "Side with soldiers", "An own side in the editor with soldiers and their gear", NONE, [
        "title" "Name" "" Text("Desert Guard"),
        "side" "Belongs to" "" Choice(&[("1", "Blue"), ("0", "Red"), ("2", "Green"), ("3", "Civil")]),
        "list" "Soldiers" "Name, weapon, magazine, vest, helmet" Lines("Rifleman, arifle_MX_F, 30Rnd_65x39_caseless_mag, V_PlateCarrier1_rgr, H_HelmetB\nGunner, LMG_Mk200_F, 200Rnd_65x39_cased_Box, V_PlateCarrier2_rgr, H_HelmetB"),
    ] => |i| {
        let (id, side) = (i.info.class(), i.get("side"));
        let (base, uniform) = match side.as_str() { "0" => ("O_Soldier_F", "U_O_CombatUniform_ocamo"), "2" => ("I_soldier_F", "U_I_CombatUniform"), "3" => ("C_man_1", "U_C_Poloshirt_blue"), _ => ("B_Soldier_F", "U_B_CombatUniform_mcam") };
        let (mut units, mut names) = (String::new(), Vec::new());
        for (n, r) in i.rows("list", 5)?.iter().enumerate() {
            let (w, m, v, h) = (token(&r[1], "weapon")?, token(&r[2], "magazine")?, token(&r[3], "vest")?, token(&r[4], "helmet")?);
            let name = format!("{id}_Soldier_{n}");
            let mags = vec![format!("\"{m}\""); 6].join(", ");
            let _ = write!(units, "\tclass {name}: {base}\n\t{{\n\t\tauthor = \"{}\";\n\t\tscope = 2;\n\t\tscopeCurator = 2;\n\t\tside = {side};\n\t\tfaction = \"{id}\";\n\t\tdisplayName = \"{}\";\n\t\tuniformClass = \"{uniform}\";\n\t\tweapons[] = {{\"{w}\", \"Throw\", \"Put\"}};\n\t\trespawnWeapons[] = {{\"{w}\", \"Throw\", \"Put\"}};\n\t\tmagazines[] = {{{mags}}};\n\t\trespawnMagazines[] = {{{mags}}};\n\t\tlinkedItems[] = {{\"{v}\", \"{h}\", \"ItemMap\", \"ItemCompass\", \"ItemWatch\", \"ItemRadio\"}};\n\t\trespawnLinkedItems[] = {{\"{v}\", \"{h}\", \"ItemMap\", \"ItemCompass\", \"ItemWatch\", \"ItemRadio\"}};\n\t}};\n", i.info.author(), r[0]);
            names.push(name);
        }
        let group: String = names.iter().enumerate().map(|(n, name)| format!("\t\t\t\t\tclass Unit{n} {{ side = {side}; vehicle = \"{name}\"; rank = \"{}\"; position[] = {{{}, -{}, 0}}; }};\n", if n == 0 { "SERGEANT" } else { "PRIVATE" }, n * 3, n * 3)).collect();
        let where_ = match side.as_str() { "0" => "East", "2" => "Indep", "3" => "Civilian", _ => "West" };
        let config = format!("class CfgFactionClasses\n{{\n\tclass {id}\n\t{{\n\t\tdisplayName = \"{}\";\n\t\tpriority = 10;\n\t\tside = {side};\n\t}};\n}};\nclass CfgVehicles\n{{\n\tclass {base};\n{units}}};\nclass CfgGroups\n{{\n\tclass {where_}\n\t{{\n\t\tclass {id}\n\t\t{{\n\t\t\tname = \"{0}\";\n\t\t\tclass Infantry\n\t\t\t{{\n\t\t\t\tname = \"Infantry\";\n\t\t\t\tclass {id}_Squad\n\t\t\t\t{{\n\t\t\t\t\tname = \"Squad\";\n\t\t\t\t\tside = {side};\n\t\t\t\t\tfaction = \"{id}\";\n{group}\t\t\t\t}};\n\t\t\t}};\n\t\t}};\n\t}};\n}};\n", i.get("title"));
        let units: Vec<String> = names;
        let mut m = arma_mod(i, String::new(), vec![], &["A3_Characters_F"]);
        m.files[0].1 = (arma::patches(i.info, &["A3_Characters_F"], &units) + &config).into_bytes();
        Ok(m)
    };
    "Weapon values", "Damage and speed of shots", NONE, [
        "list" "Shots" "Class, class it is made from, damage, speed. Both as the config viewer shows them" Lines("B_65x39_Caseless, BulletBase, 12, 800\nB_9x21_Ball, BulletBase, 6, 400"),
    ] => |i| {
        let rows = i.rows("list", 4)?;
        let (mut body, mut parents) = (String::new(), Vec::new());
        for r in &rows {
            let v = numbers(r, 2, 2)?;
            let parent = token(&r[1], "class")?;
            if !parents.contains(&parent) && !rows.iter().any(|o| o[0] == parent) { parents.push(parent); }
            let _ = write!(body, "\tclass {}: {parent}\n\t{{\n\t\thit = {:.1};\n\t\ttypicalSpeed = {:.0};\n\t}};\n", token(&r[0], "class")?, v[0].max(0.0), v[1].max(1.0));
        }
        let head: String = parents.iter().map(|p| format!("\tclass {p};\n")).collect();
        Ok(arma_mod(i, format!("class CfgAmmo\n{{\n{head}{body}}};\n"), vec![], &["A3_Weapons_F"]))
    };
    "Music and sounds", "Your own music and sounds for missions", Need::Files { ends: &["ogg"], one: false, free: false }, [
        "kind" "As" "" Choice(&[("music", "Music"), ("sound", "Sounds")]),
        "volume" "Volume" "" Number(0.1, 5.0, 1.0),
    ] => |i| {
        let id = &i.info.id;
        let (mut body, mut files, mut names) = (String::new(), Vec::new(), Vec::new());
        for (name, d) in i.files {
            let file = clean(name);
            let class = format!("{}_{}", i.info.class(), file.trim_end_matches(".ogg").replace(['.', '-'], "_"));
            let _ = write!(body, "\tclass {class}\n\t{{\n\t\tname = \"{0}\";\n\t\tsound[] = {{\"\\{id}\\{file}\", {1:.2}, 1{2}}};\n\t\ttitles[] = {{}};\n\t}};\n", name.trim_end_matches(".ogg"), i.num("volume"), if i.get("kind") == "music" { "" } else { ", 100" });
            files.push((file, d.clone()));
            names.push(class);
        }
        let (top, list) = if i.get("kind") == "music" { ("CfgMusic", "tracks") } else { ("CfgSounds", "sounds") };
        let mut m = arma_mod(i, format!("class {top}\n{{\n\t{list}[] = {{}};\n{body}}};\n"), files, &["A3_Data_F"]);
        m.note(format!("In a mission: {}", if top == "CfgMusic" { format!("playMusic \"{}\";", names[0]) } else { format!("player say3D \"{}\";", names[0]) }));
        Ok(m)
    };
    "Mission in waves", "Scripts for a mission: enemies in waves and a place to hold", NONE, [
        "title" "Name" "" Text("Hold the Hill"),
        "waves" "Waves" "" Number(1.0, 50.0, 5.0),
        "count" "Enemies in the first" "Each wave has two more" Number(1.0, 30.0, 6.0),
        "far" "They come from" "Meters" Number(50.0, 2000.0, 300.0),
        "pause" "Pause" "Seconds" Number(5.0, 600.0, 60.0),
        "class" "Enemy" "Class of a soldier" Text("O_Soldier_F"),
        "back" "Back after" "Seconds" Number(0.0, 300.0, 10.0),
    ] => |i| {
        let folder = format!("{}.Stratis", i.info.id);
        let mut m = Made::default();
        m.text(format!("{folder}/description.ext"), format!("author = \"{}\";\nonLoadName = \"{}\";\nonLoadMission = \"{1}\";\nrespawn = 3;\nrespawnDelay = {};\ndisabledAI = 1;\n\nclass Header\n{{\n\tgameType = Coop;\n\tminPlayers = 1;\n\tmaxPlayers = 16;\n}};\n", i.info.author(), i.get("title"), i.whole("back")));
        m.text(format!("{folder}/initServer.sqf"), format!("// Place a marker named \"hold\" in the editor. Enemies come from all sides.\nprivate _place = getMarkerPos \"hold\";\nif (_place isEqualTo [0, 0, 0]) exitWith {{ [\"The marker hold is missing\"] remoteExec [\"systemChat\", 0]; }};\n\nfor \"_wave\" from 1 to {} do {{\n    sleep {};\n    [format [\"Wave %1 of {0}\", _wave]] remoteExec [\"hint\", 0];\n    private _group = createGroup [east, true];\n    for \"_n\" from 1 to ({} + 2 * (_wave - 1)) do {{\n        private _from = _place getPos [{}, random 360];\n        _group createUnit [\"{}\", _from, [], 10, \"NONE\"];\n    }};\n    private _way = _group addWaypoint [_place, 20];\n    _way setWaypointType \"SAD\";\n    waitUntil {{ sleep 2; ({{ alive _x }} count units _group) == 0 }};\n}};\n\n[\"end1\", true] remoteExec [\"BIS_fnc_endMission\", 0];\n", i.whole("waves"), i.whole("pause"), i.whole("count"), i.whole("far"), token(&i.get("class"), "class")?));
        m.note("Save a mission with the same name in the editor of the game on Stratis, with your player and a marker named hold. Then copy these files into its folder");
        m.note("For another map rename the ending of the folder");
        Ok(m)
    };
};

pub const DAYZ: &[Recipe] = recipes! {
    "Loot amounts", "More or less of everything, or of some things, in your types.xml", Need::Files { ends: &["xml"], one: true, free: false }, [
        "names" "Things" "Part of the name on each line, or ALL" Lines("ALL"),
        "amount" "Amount" "1 is as in the file" Number(0.0, 50.0, 2.0),
        "life" "Stays for" "1 is as in the file" Number(0.05, 20.0, 1.0),
        "back" "Comes back after" "1 is as in the file" Number(0.0, 20.0, 1.0),
    ] => |i| {
        let Some((_, data)) = i.file() else { return err("Choose types.xml first") };
        let names: Vec<String> = i.rows("names", 1)?.into_iter().map(|r| r[0].to_lowercase()).collect();
        let text = String::from_utf8_lossy(data);
        let (mut out, mut mine, mut done) = (String::new(), false, 0);
        // text between > and < belongs to the tag before
        let mut tag = String::new();
        for piece in text.split_inclusive('>') {
            let (inner, open) = piece.split_once('<').unwrap_or((piece, ""));
            let by = match tag.as_str() { "nominal" | "min" => Some(i.num("amount")), "lifetime" => Some(i.num("life")), "restock" => Some(i.num("back")), _ => None };
            match (mine, by, inner.trim().parse::<f32>()) {
                (true, Some(by), Ok(v)) => { let _ = write!(out, "{}<{open}", (v * by).round()); }
                _ => out += piece,
            }
            tag = open.trim_end_matches('>').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_owned();
            if tag == "type" {
                let name = open.split("name=\"").nth(1).and_then(|n| n.split('"').next()).unwrap_or("").to_lowercase();
                mine = names.iter().any(|n| n == "all" || name.contains(n.as_str()));
                done += usize::from(mine);
            }
        }
        if done == 0 { return err("None of these things is in the file"); }
        let mut m = Made::default();
        m.text("db/types.xml", out);
        m.note(format!("{done} things were changed. The file belongs into mpmissions/your mission/db of the server. Keep the old one"));
        Ok(m)
    };
    "Messages of the server", "Texts for all players, and a countdown to the restart", NONE, [
        "list" "Messages" "Minutes until it comes, every so many minutes (0 is once), text" Lines("1, 30, Welcome on our server\n10, 60, Read the rules on our page"),
        "restart" "Restart after" "Minutes, 0 is none" Number(0.0, 1440.0, 240.0),
    ] => |i| {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<messages>\n");
        for r in i.rows("list", 3)? {
            let v = numbers(&r, 0, 2)?;
            out += "    <message>\n";
            if v[0] > 0.0 { let _ = writeln!(out, "        <delay>{}</delay>", v[0] as i32); }
            if v[1] > 0.0 { let _ = writeln!(out, "        <repeat>{}</repeat>", v[1] as i32); }
            let _ = write!(out, "        <onconnect>0</onconnect>\n        <text>{}</text>\n    </message>\n", r[2..].join(", ").replace('&', "&amp;"));
        }
        if i.whole("restart") > 0 { let _ = write!(out, "    <message>\n        <deadline>{}</deadline>\n        <shutdown>1</shutdown>\n        <text>#name restarts in #tmin minutes</text>\n    </message>\n", i.whole("restart")); }
        let mut m = Made::default();
        m.text("db/messages.xml", out + "</messages>\n");
        m.note("The file belongs into mpmissions/your mission/db of the server");
        Ok(m)
    };
    "Weather", "Clouds, rain, fog, wind and storms of the server", NONE, [
        "clouds" "Clouds" "From 0 to 1" Number(0.0, 1.0, 0.4),
        "rain" "Most rain" "From 0 to 1" Number(0.0, 1.0, 0.3),
        "fog" "Most fog" "From 0 to 1" Number(0.0, 1.0, 0.15),
        "wind" "Most wind" "Meters a second" Number(0.0, 20.0, 10.0),
        "storm" "Lightning" "From 0 to 1" Number(0.0, 1.0, 0.5),
        "change" "Changes after" "Minutes" Number(1.0, 240.0, 20.0),
    ] => |i| {
        let s = i.whole("change") * 60;
        let part = |name: &str, now: f32, most: f32, extra: &str| format!("    <{name}>\n        <current actual=\"{now:.2}\" time=\"120\" duration=\"240\" />\n        <limits min=\"0.0\" max=\"{most:.2}\" />\n        <timelimits min=\"{}\" max=\"{s}\" />\n        <changelimits min=\"0.0\" max=\"{:.2}\" />\n{extra}    </{name}>\n", s / 2, most.max(0.05));
        let (c, r, f, w) = (i.num("clouds"), i.num("rain"), i.num("fog"), i.num("wind"));
        let mut m = Made::default();
        m.text("cfgweather.xml", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<weather reset=\"1\" enable=\"1\">\n{}{}{}{}    <windDirection>\n        <current actual=\"0.0\" time=\"120\" duration=\"240\" />\n        <limits min=\"-3.14\" max=\"3.14\" />\n        <timelimits min=\"{}\" max=\"{s}\" />\n        <changelimits min=\"0.0\" max=\"1.0\" />\n    </windDirection>\n    <storm density=\"{:.2}\" threshold=\"0.7\" timeout=\"25\" />\n</weather>\n", part("overcast", c, (c * 1.5).min(1.0), ""), part("fog", f / 2.0, f, ""), part("rain", 0.0, r, "        <thresholds min=\"0.5\" max=\"1.0\" end=\"120\" />\n"), part("windMagnitude", w / 2.0, w, ""), s / 2, i.num("storm")));
        m.note("The file belongs into mpmissions/your mission of the server");
        m.note("Rain comes only when there are more clouds than 0.5");
        Ok(m)
    };
    "Start gear", "What new players have with them", NONE, [
        "list" "Things" "Class, and how many" Lines("BandageDressing, 2\nApple, 1\nHuntingKnife, 1"),
        "full" "Not hungry, not thirsty" "" Switch(true),
    ] => |i| {
        let (id, mut list) = (&i.info.id, String::new());
        for r in i.rows("list", 2)? {
            for _ in 0..number(&r, 1, "how many")?.clamp(1.0, 50.0) as i32 { let _ = writeln!(list, "        player.GetInventory().CreateInInventory(\"{}\");", token(&r[0], "class")?); }
        }
        if i.on("full") { list += "        player.GetStatEnergy().Set(player.GetStatEnergy().GetMax());\n        player.GetStatWater().Set(player.GetStatWater().GetMax());\n"; }
        let config = format!("class CfgMods\n{{\n\tclass {}\n\t{{\n\t\tdir = \"{id}\";\n\t\tname = \"{}\";\n\t\tauthor = \"{}\";\n\t\ttype = \"mod\";\n\t\tdependencies[] = {{\"Mission\"}};\n\t\tclass defs\n\t\t{{\n\t\t\tclass missionScriptModule\n\t\t\t{{\n\t\t\t\tvalue = \"\";\n\t\t\t\tfiles[] = {{\"{id}/scripts/5_Mission\"}};\n\t\t\t}};\n\t\t}};\n\t}};\n}};\n", i.info.class(), i.info.title, i.info.author());
        let script = format!("modded class MissionServer\n{{\n    override void StartingEquipSetup(PlayerBase player, bool clothesChosen)\n    {{\n        super.StartingEquipSetup(player, clothesChosen);\n{list}    }}\n}}\n");
        Ok(arma_mod(i, config, vec![("scripts/5_Mission/start.c".into(), script.into_bytes())], &["DZ_Data"]))
    };
};

pub const CYBER: &[Recipe] = recipes! {
    "Radio station", "Your own music, or a stream, in the radio. Needs the extension for radio stations", Need::Files { ends: &["mp3", "ogg", "wav", "flac"], one: false, free: true }, [
        "title" "Name" "" Text("101.9 My Station"),
        "fm" "Place in the list" "Number of the station" Number(0.0, 200.0, 101.9),
        "volume" "Volume" "" Number(0.0, 3.0, 1.0),
        "stream" "Stream" "Address, or - to use your files" Text("-"),
        "order" "In this order" "" Switch(false),
    ] => |i| {
        let stream = i.get("stream");
        let on = stream != "-";
        if on && !stream.starts_with("http") { return err("Stream: an address starts with https://"); }
        if !on && i.files.is_empty() { return err("Choose music first, or write the address of a stream"); }
        let base = format!("bin/x64/plugins/cyber_engine_tweaks/mods/radioExt/radios/{}", i.info.id);
        let order: Vec<&str> = if i.on("order") { i.files.iter().map(|f| f.0.as_str()).collect() } else { vec![] };
        let mut m = Made::default();
        m.text(format!("{base}/metadata.json"), pretty(&json!({"displayName": i.get("title"), "fm": round(i.num("fm")), "volume": round(i.num("volume")), "icon": "UIIcon.alcohol_absynth", "customIcon": {"inkAtlasPath": "", "inkAtlasPart": "", "useCustom": false}, "streamInfo": {"isStream": on, "streamURL": if on { stream.as_str() } else { "" }}, "order": order})));
        for (name, d) in i.files { m.add(format!("{base}/{name}"), d.clone()); }
        m.note("The names of the files are shown as the names of the songs");
        Ok(m)
    };
    "Places to jump to", "A window with places you can go to at once. Needs the console for scripts", NONE, [
        "list" "Places" "Name, x, y, z, direction" Lines("Home, -1378.9, 1273.9, 123.0, 90\nRoof, -1440.0, 1260.0, 180.0, 0"),
    ] => |i| {
        let mut list = String::new();
        for r in i.rows("list", 5)? {
            let v = numbers(&r, 1, 4)?;
            let _ = writeln!(list, "    {{ name = \"{}\", x = {:.3}, y = {:.3}, z = {:.3}, to = {:.1} }},", r[0], v[0], v[1], v[2], v[3]);
        }
        console(i, format!("local places = {{\n{list}}}\nlocal open = false\n\nregisterForEvent(\"onOverlayOpen\", function() open = true end)\nregisterForEvent(\"onOverlayClose\", function() open = false end)\n\nregisterForEvent(\"onDraw\", function()\n    if not open then return end\n    if ImGui.Begin(\"{}\") then\n        local player = Game.GetPlayer()\n        for _, p in ipairs(places) do\n            if ImGui.Button(p.name) and player then\n                Game.GetTeleportationFacility():Teleport(player, Vector4.new(p.x, p.y, p.z, 1), EulerAngles.new(0, 0, p.to))\n            end\n        end\n        if player then\n            local at = player:GetWorldPosition()\n            ImGui.Text(string.format(\"Here: %.1f, %.1f, %.1f\", at.x, at.y, at.z))\n        end\n    end\n    ImGui.End()\nend)\n", i.info.title))
    };
    "Weather and time", "A weather and a time that stay. Needs the console for scripts", NONE, [
        "weather" "Weather" "" Choice(&[("24h_weather_sunny", "Sunny"), ("24h_weather_light_clouds", "Some clouds"), ("24h_weather_cloudy", "Cloudy"), ("24h_weather_heavy_clouds", "Dark clouds"), ("24h_weather_fog", "Fog"), ("24h_weather_rain", "Rain"), ("24h_weather_toxic_rain", "Toxic rain"), ("24h_weather_pollution", "Smog"), ("24h_weather_sandstorm", "Sandstorm")]),
        "fade" "Comes within" "Seconds" Number(0.0, 120.0, 10.0),
        "hour" "Time" "Hour" Number(0.0, 23.0, 21.0),
        "set" "Set the time at the start" "" Switch(true),
    ] => |i| {
        let time = if i.on("set") { format!("\n    Game.GetTimeSystem():SetGameTimeByHMS({}, 0, 0)", i.whole("hour")) } else { String::new() };
        console(i, format!("local wait, done = 0, false\n\nlocal function set()\n    Game.GetWeatherSystem():SetWeather(\"{}\", {:.1}, 10){time}\nend\n\n-- some seconds after you are in the world\nregisterForEvent(\"onUpdate\", function(delta)\n    if done then return end\n    if not Game.GetPlayer() or Game.GetSystemRequestsHandler():IsPreGame() then wait = 0 return end\n    wait = wait + delta\n    if wait > 5 then\n        done = true\n        set()\n    end\nend)\n\nregisterHotkey(\"{}_set\", \"Set weather and time again\", set)\n", i.get("weather"), i.num("fade"), i.info.id))
    };
    "Gear at the start", "A key gives you weapons, clothes and money. Needs the console for scripts", NONE, [
        "list" "Things" "Name of the item, how many" Lines("Items.Preset_Lexington_Default, 1\nItems.money, 5000"),
    ] => |i| {
        let mut list = String::new();
        for r in i.rows("list", 2)? {
            let _ = writeln!(list, "    {{ \"{}\", {} }},", token(&r[0], "item")?, number(&r, 1, "how many")?.clamp(1.0, 1e9) as i32);
        }
        console(i, format!("local things = {{\n{list}}}\n\nregisterHotkey(\"{}_give\", \"Give the gear\", function()\n    if not Game.GetPlayer() then return end\n    for _, t in ipairs(things) do Game.AddToInventory(t[1], t[2]) end\nend)\n", i.info.id))
    };
};

fn console(i: &In, lua: String) -> Result<Made> {
    let mut m = Made::default();
    m.text(format!("bin/x64/plugins/cyber_engine_tweaks/mods/{}/init.lua", i.info.id), lua);
    m.note("Put the folder bin into the folder of the game. Keys are set in the console under Bindings");
    Ok(m)
}
