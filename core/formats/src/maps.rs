//! Maps of placed objects: read, arrange and write for several games.

use crate::{Error, Result, err, games::{Info, Made}, recipes::Target, xml};
use glam::{Quat, Vec3};
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// Name of the model or block
    pub model: String,
    /// Number of the model in San Andreas and MTA
    pub id: u32,
    pub at: Vec3,
    /// Degrees around x, y and z; z is up in this program
    pub turn: Vec3,
    pub scale: f32,
}

/// Games a map can be written for, with what a model is called there
pub const GAMES: [(Target, &str, &str); 7] = [
    (Target::FiveM, "GTA 5 (FiveM)", "prop_mp_ramp_01"),
    (Target::Mta, "MTA San Andreas", "1655"),
    (Target::San, "GTA San Andreas", "1655"),
    (Target::Gmod, "Garry's Mod", "models/props_c17/oildrum001.mdl"),
    (Target::Arma, "Arma 3", "Land_BagFence_Long_F"),
    (Target::DayZ, "DayZ", "Land_Container_1Mo"),
    (Target::Minecraft, "Minecraft", "stone"),
];

/// Common models to start with
pub fn usual(game: Target) -> &'static [(&'static str, &'static str)] {
    match game {
        Target::FiveM => &[("Ramp", "prop_mp_ramp_01"), ("Steep ramp", "prop_mp_ramp_03"), ("Cone", "prop_roadcone02a"), ("Barrier", "prop_barrier_work05"), ("Concrete wall", "prop_mp_barrier_02b"), ("Container", "prop_container_01a"), ("Barrel", "prop_barrel_02a"), ("Bench", "prop_bench_01a"), ("Street lamp", "prop_streetlight_01"), ("Tree", "prop_tree_cedar_02")],
        Target::Mta | Target::San => &[("Ramp", "1655"), ("Jump", "1634"), ("Cone", "1238"), ("Road barrier", "1228"), ("Barrel", "1225"), ("Carport roof", "3458"), ("Bench", "1280"), ("Street lamp", "1226")],
        Target::Gmod => &[("Oil drum", "models/props_c17/oildrum001.mdl"), ("Crate", "models/props_junk/wood_crate001a.mdl"), ("Fence", "models/props_c17/fence01a.mdl"), ("Concrete barrier", "models/props_c17/concrete_barrier001a.mdl"), ("Container", "models/props_wasteland/cargo_container01.mdl"), ("Plate", "models/props_phx/construct/metal_plate4x4.mdl"), ("Couch", "models/props_c17/furniturecouch001a.mdl")],
        Target::Arma => &[("Sandbags", "Land_BagFence_Long_F"), ("Bunker", "Land_BagBunker_Small_F"), ("Tower", "Land_Cargo_Patrol_V1_F"), ("House", "Land_Cargo_House_V1_F"), ("Wall", "Land_HBarrier_5_F"), ("Tent", "Land_TentDome_F"), ("Wire", "Land_Razorwire_F")],
        Target::DayZ => &[("Container", "Land_Container_1Mo"), ("Barracks", "Land_Mil_Barracks1"), ("Tower", "Land_Mil_GuardTower"), ("Well", "Land_Misc_Well_Pump_Yellow")],
        Target::Minecraft => &[("Stone", "stone"), ("Planks", "oak_planks"), ("Glass", "glass"), ("Lamp", "sea_lantern"), ("Bricks", "bricks"), ("Iron", "iron_block"), ("Grass", "grass_block")],
        _ => &[],
    }
}

impl Thing {
    pub fn new(model: &str, at: Vec3) -> Self {
        Self { model: model.into(), id: model.parse().unwrap_or(0), at, turn: Vec3::ZERO, scale: 1.0 }
    }
    /// As GTA turns objects: y first, then x, then z
    pub fn quat(&self) -> Quat {
        let r = self.turn * std::f32::consts::PI / 180.0;
        Quat::from_rotation_z(r.z) * Quat::from_rotation_x(r.x) * Quat::from_rotation_y(r.y)
    }
    fn set_quat(&mut self, q: Quat) {
        let (z, x, y) = q.normalize().to_euler(glam::EulerRot::ZXY);
        self.turn = Vec3::new(x, y, z) * 180.0 / std::f32::consts::PI;
    }
}

/// Copies in a row: each one is moved and turned a bit further.
pub fn row(t: &Thing, count: usize, step: Vec3, turn: f32) -> Vec<Thing> {
    let (mut out, mut at, mut z) = (Vec::new(), t.at, 0.0f32);
    for _ in 0..count.min(5000) {
        at += Quat::from_rotation_z(z.to_radians()) * step;
        z += turn;
        out.push(Thing { at, turn: t.turn + Vec3::Z * z, ..t.clone() });
    }
    out
}

/// A ring around a place; all look outwards
pub fn ring(t: &Thing, count: usize, radius: f32) -> Vec<Thing> {
    let count = count.clamp(1, 5000);
    (0..count).map(|k| {
        let a = k as f32 * std::f32::consts::TAU / count as f32;
        Thing { at: t.at + Vec3::new(a.cos(), a.sin(), 0.0) * radius, turn: t.turn + Vec3::Z * (a.to_degrees() + 90.0), ..t.clone() }
    }).collect()
}

/// Least and most of all places
pub fn bounds(all: &[Thing]) -> Option<(Vec3, Vec3)> {
    let first = all.first()?.at;
    Some(all.iter().fold((first, first), |(a, b), t| (a.min(t.at), b.max(t.at))))
}

/// Reads a map of MTA (`.map`), San Andreas (`.ipl`), GTA 5 (`.ymap.xml`) or DayZ (`.json`).
pub fn read(name: &str, data: &[u8]) -> Result<Vec<Thing>> {
    let text = crate::gtasa::latin(data);
    let lower = name.to_lowercase();
    let mut out = Vec::new();
    if lower.ends_with(".ipl") {
        if data.starts_with(b"bnry") {
            return err("This .ipl is a binary one of the archives. Only those with text are read");
        }
        let mut inside = false;
        for line in text.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty()) {
            if line.eq_ignore_ascii_case("inst") { inside = true; continue; }
            if line.eq_ignore_ascii_case("end") { inside = false; continue; }
            let p: Vec<&str> = line.split(',').map(str::trim).collect();
            if !inside || p.len() < 10 { continue; }
            let n: Vec<f32> = p[3..10].iter().filter_map(|v| v.parse().ok()).collect();
            let (Ok(id), 7) = (p[0].parse::<u32>(), n.len()) else { continue };
            let mut t = Thing { model: p[1].into(), id, at: Vec3::new(n[0], n[1], n[2]), turn: Vec3::ZERO, scale: 1.0 };
            t.set_quat(Quat::from_xyzw(n[3], n[4], n[5], n[6]).conjugate());
            out.push(t);
        }
    } else if lower.ends_with(".json") {
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| Error(format!("{name}: {e}")))?;
        for o in v["Objects"].as_array().into_iter().flatten() {
            let n = |k: &str, i: usize| o[k][i].as_f64().unwrap_or(0.0) as f32;
            out.push(Thing { model: o["name"].as_str().unwrap_or("").into(), id: 0, at: Vec3::new(n("pos", 0), n("pos", 2), n("pos", 1)), turn: Vec3::new(n("ypr", 1), n("ypr", 2), -n("ypr", 0)), scale: o["scale"].as_f64().unwrap_or(1.0) as f32 });
        }
    } else {
        // both XML forms are simple enough to go by their tags
        xml::parse(&text).map_err(|e| Error(format!("{name}: {e}")))?;
        let value = |tag: &str, key: &str| tag.split_once(&format!(" {key}=\"")).and_then(|t| t.1.split('"').next()).map(str::to_owned);
        let number = |tag: &str, key: &str| value(tag, key).and_then(|v| v.parse::<f32>().ok());
        if text.contains("<CMapData") {
            for item in text.split("<Item type=\"CEntityDef\"").skip(1) {
                let tag = |name: &str| item.split_once(&format!("<{name} ")).map(|t| format!(" {}", t.1.split('>').next().unwrap_or("")));
                let (Some(p), Some(model)) = (tag("position"), item.split_once("<archetypeName>").and_then(|t| t.1.split('<').next())) else { continue };
                let mut t = Thing::new(model, Vec3::new(number(&p, "x").unwrap_or(0.0), number(&p, "y").unwrap_or(0.0), number(&p, "z").unwrap_or(0.0)));
                if let Some(r) = tag("rotation") {
                    let v = |k| number(&r, k).unwrap_or(0.0);
                    let q = Quat::from_xyzw(v("x"), v("y"), v("z"), v("w"));
                    if q.length_squared() > 0.5 { t.set_quat(q.conjugate()); }
                }
                t.scale = tag("scaleXY").and_then(|s| number(&s, "value")).unwrap_or(1.0);
                out.push(t);
            }
        } else {
            for tag in text.split("<object").skip(1).map(|t| t.split('>').next().unwrap_or("")) {
                let n = |k: &str| number(tag, k).unwrap_or(0.0);
                let Some(model) = value(tag, "model") else { continue };
                let mut t = Thing::new(&model, Vec3::new(n("posX"), n("posY"), n("posZ")));
                t.turn = Vec3::new(n("rotX"), n("rotY"), n("rotZ"));
                t.scale = number(tag, "scale").unwrap_or(1.0);
                out.push(t);
            }
        }
    }
    if out.is_empty() { err(format!("{name}: no objects were found in it")) } else { Ok(out) }
}

/// The finished mod
pub fn write(game: Target, all: &[Thing], info: &Info) -> Result<Made> {
    info.check()?;
    if all.is_empty() {
        return err("There is nothing on the map yet");
    }
    let named = !matches!(game, Target::Mta | Target::San);
    for t in all {
        if !t.at.is_finite() || !t.turn.is_finite() || !t.scale.is_finite() {
            return err(format!("{}: a place is no number", t.model));
        }
        if named && (t.model.is_empty() || !t.model.chars().all(|c| c.is_ascii_alphanumeric() || "_-./:".contains(c)) || t.model.contains("..")) {
            return err(format!("\"{}\" is no name for a model", t.model));
        }
        if !named && t.id == 0 {
            return err(format!("{}: this game needs the number of the model", t.model));
        }
    }
    let (id, mut m) = (&info.id, Made::default());
    let safe = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    match game {
        Target::FiveM => {
            let list: String = all.iter().map(|t| format!("    {{ model = `{}`, at = vector3({:.3}, {:.3}, {:.3}), turn = vector3({:.2}, {:.2}, {:.2}) }},\n", t.model, t.at.x, t.at.y, t.at.z, t.turn.x, t.turn.y, t.turn.z)).collect();
            let lua = format!("-- Objects are made when you come near and go when you leave\nlocal far = 250.0\nlocal objects = {{\n{list}}}\n\nlocal function make(o)\n    if not IsModelInCdimage(o.model) then\n        if not o.told then print('A model of the map was not found: ' .. o.model) end\n        o.told = true\n        return\n    end\n    RequestModel(o.model)\n    local wait = GetGameTimer() + 3000\n    while not HasModelLoaded(o.model) do\n        if GetGameTimer() > wait then return end\n        Citizen.Wait(0)\n    end\n    local e = CreateObjectNoOffset(o.model, o.at.x, o.at.y, o.at.z, false, false, false)\n    SetEntityRotation(e, o.turn.x, o.turn.y, o.turn.z, 2, true)\n    FreezeEntityPosition(e, true)\n    SetModelAsNoLongerNeeded(o.model)\n    return e\nend\n\nCitizen.CreateThread(function()\n    while true do\n        local me = GetEntityCoords(PlayerPedId())\n        for _, o in ipairs(objects) do\n            local near = #(me - o.at) < far\n            if near and not o.entity then\n                o.entity = make(o)\n            elseif not near and o.entity then\n                DeleteEntity(o.entity)\n                o.entity = nil\n            end\n        end\n        Citizen.Wait(1000)\n    end\nend)\n\nAddEventHandler('onResourceStop', function(name)\n    if name ~= GetCurrentResourceName() then return end\n    for _, o in ipairs(objects) do if o.entity then DeleteEntity(o.entity) end end\nend)\n");
            let r = crate::gtav::fivem::Resource { name: id.clone(), author: info.author().into(), description: info.title.clone(), version: info.version.clone(), files: vec![], scripts: vec![("client".into(), false, lua)] };
            m.files = r.build()?.into_iter().map(|f| (format!("{id}/{}", f.0), f.1)).collect();
            m.text(format!("for_a_map_editor/{id}.ymap.xml"), ymap(all, id));
            m.note(format!("Put the folder {id} into resources of your server and write ensure {id} into server.cfg"));
            m.note("The .ymap.xml is the same map for map editors. They turn it into a .ymap for the plain game");
            if all.iter().any(|t| t.scale != 1.0) { m.note("The size counts in the .ymap.xml only; scripts of the game cannot change it"); }
        }
        Target::Mta => {
            let list: String = all.iter().enumerate().map(|(k, t)| format!("    <object id=\"object ({})\" model=\"{}\" interior=\"0\" dimension=\"0\" collisions=\"true\" scale=\"{}\" posX=\"{:.4}\" posY=\"{:.4}\" posZ=\"{:.4}\" rotX=\"{:.3}\" rotY=\"{:.3}\" rotZ=\"{:.3}\" />\n", k + 1, t.id, t.scale, t.at.x, t.at.y, t.at.z, t.turn.x, t.turn.y, t.turn.z)).collect();
            m.text(format!("{id}/meta.xml"), format!("<meta>\n    <info name=\"{}\" author=\"{}\" version=\"{}\" type=\"map\" />\n    <map src=\"{id}.map\" dimension=\"0\" />\n</meta>\n", safe(&info.title), safe(info.author()), safe(&info.version)));
            m.text(format!("{id}/{id}.map"), format!("<map>\n{list}</map>\n"));
            m.note(format!("Put the folder {id} into mods/deathmatch/resources of your server, then: refresh, start {id}"));
        }
        Target::San => {
            let mut out = String::from("inst\n");
            for t in all {
                let q = t.quat().conjugate();
                let name = if t.model.parse::<u32>().is_ok() { "dummy" } else { &t.model };
                let _ = writeln!(out, "{}, {name}, 0, {:.4}, {:.4}, {:.4}, {:.6}, {:.6}, {:.6}, {:.6}, -1", t.id, t.at.x, t.at.y, t.at.z, q.x, q.y, q.z, q.w);
            }
            m.text(format!("{id}/data/maps/{id}.ipl"), out + "end\n");
            m.text(format!("{id}/gta.dat"), format!("IPL DATA\\MAPS\\{}.IPL\n", id.to_uppercase()));
            m.note(format!("Put the folder {id} into modloader of the game"));
            m.note("Sizes cannot be changed in this game");
        }
        Target::Gmod => {
            // 1 meter is about 39.37 units; places here are units of the game already
            let list: String = all.iter().map(|t| format!("    {{ \"{}\", Vector({:.2}, {:.2}, {:.2}), Angle({:.2}, {:.2}, {:.2}), {:.3} }},\n", t.model, t.at.x, t.at.y, t.at.z, t.turn.y, t.turn.z, t.turn.x, t.scale)).collect();
            m.text(format!("{id}/lua/autorun/server/{id}.lua"), format!("-- Objects of this map. An empty name makes them on every map.\nlocal map = \"\"\nlocal objects = {{\n{list}}}\n\nlocal function make()\n    if map ~= \"\" and game.GetMap() ~= map then return end\n    for _, o in ipairs(objects) do\n        local e = ents.Create(\"prop_physics\")\n        if IsValid(e) then\n            e:SetModel(o[1])\n            e:SetPos(o[2])\n            e:SetAngles(o[3])\n            e:SetModelScale(o[4])\n            e:Spawn()\n            if o[4] ~= 1 then e:Activate() end\n            local phys = e:GetPhysicsObject()\n            if IsValid(phys) then phys:EnableMotion(false) end\n        end\n    end\nend\n\nhook.Add(\"InitPostEntity\", \"{id}\", make)\nhook.Add(\"PostCleanupMap\", \"{id}\", make)\n"));
            m.note(format!("Put the folder {id} into garrysmod/addons. Write the name of your map into the second line of the script"));
        }
        Target::Arma => {
            let list: String = all.iter().enumerate().map(|(k, t)| format!("    [\"{}\", [{:.3}, {:.3}, {:.3}], {:.2}, {:.2}, {:.2}, {:.3}]{}\n", t.model, t.at.x, t.at.y, t.at.z, (-t.turn.z).rem_euclid(360.0), t.turn.x, t.turn.y, t.scale, if k + 1 < all.len() { "," } else { "" })).collect();
            m.text(format!("{id}.sqf"), format!("// Call in init.sqf of your mission: execVM \"{id}.sqf\";\nif (!isServer) exitWith {{}};\n{{\n    _x params [\"_class\", \"_place\", \"_dir\", \"_pitch\", \"_bank\", \"_size\"];\n    private _o = createVehicle [_class, [0, 0, 0], [], 0, \"CAN_COLLIDE\"];\n    _o setDir _dir;\n    if (_pitch != 0 || _bank != 0) then {{ [_o, _pitch, _bank] call BIS_fnc_setPitchBank; }};\n    _o setPosASL _place;\n    if (_size != 1) then {{ _o setObjectScale _size; }};\n    _o enableSimulationGlobal false;\n}} forEach [\n{list}];\n"));
            m.note("Copy the file into the folder of your mission. The height counts from the sea");
        }
        Target::DayZ => {
            let list: Vec<_> = all.iter().map(|t| serde_json::json!({"name": t.model, "pos": [t.at.x, t.at.z, t.at.y], "ypr": [-t.turn.z, t.turn.x, t.turn.y], "scale": t.scale, "enableCEPersistency": false})).collect();
            m.text(format!("custom/{id}.json"), serde_json::to_string_pretty(&serde_json::json!({"Objects": list})).expect("plain values"));
            m.note(format!("Put the folder custom into mpmissions/your mission of the server. In cfggameplay.json write \"./custom/{id}.json\" into objectSpawnersArr"));
            m.note("enableCfgGameplayFile = 1; has to be in serverDZ.cfg");
        }
        Target::Minecraft => {
            let list: String = all.iter().map(|t| format!("setblock ~{} ~{} ~{} {}\n", t.at.x.round() as i32, t.at.z.round() as i32, -t.at.y.round() as i32, if t.model.contains(':') { t.model.clone() } else { format!("minecraft:{}", t.model) })).collect();
            m.text(format!("{id}/pack.mcmeta"), crate::games::minecraft::mcmeta(&info.title, crate::games::minecraft::DATA));
            m.text(format!("{id}/data/{id}/function/build.mcfunction"), list);
            m.note(format!("Put the folder {id} into datapacks of your world. /function {id}:build builds it where you stand"));
        }
        _ => return err("Maps cannot be written for this game"),
    }
    Ok(m)
}

fn ymap(all: &[Thing], name: &str) -> String {
    let (a, b) = bounds(all).unwrap_or_default();
    let v = |tag: &str, v: Vec3| format!("  <{tag} x=\"{:.4}\" y=\"{:.4}\" z=\"{:.4}\" />\n", v.x, v.y, v.z);
    let mut out = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CMapData>\n  <name>{name}</name>\n  <parent />\n  <flags value=\"0\" />\n  <contentFlags value=\"1\" />\n{}{}{}{}  <entities>\n", v("streamingExtentsMin", a - 400.0), v("streamingExtentsMax", b + 400.0), v("entitiesExtentsMin", a - 50.0), v("entitiesExtentsMax", b + 50.0));
    for (k, t) in all.iter().enumerate() {
        let q = t.quat().conjugate();
        let _ = write!(out, "    <Item type=\"CEntityDef\">\n      <archetypeName>{}</archetypeName>\n      <flags value=\"32\" />\n      <guid value=\"{}\" />\n      <position x=\"{:.5}\" y=\"{:.5}\" z=\"{:.5}\" />\n      <rotation x=\"{:.6}\" y=\"{:.6}\" z=\"{:.6}\" w=\"{:.6}\" />\n      <scaleXY value=\"{9:.4}\" />\n      <scaleZ value=\"{9:.4}\" />\n      <parentIndex value=\"-1\" />\n      <lodDist value=\"250\" />\n      <childLodDist value=\"0\" />\n      <lodLevel>LODTYPES_DEPTH_ORPHANHD</lodLevel>\n      <numChildren value=\"0\" />\n      <priorityLevel>PRI_REQUIRED</priorityLevel>\n      <extensions />\n      <ambientOcclusionMultiplier value=\"255\" />\n      <artificialAmbientOcclusion value=\"255\" />\n      <tintValue value=\"0\" />\n    </Item>\n", t.model, crate::gtav::joaat(&format!("{name}{k}")), t.at.x, t.at.y, t.at.z, q.x, q.y, q.z, q.w, t.scale);
    }
    out + "  </entities>\n</CMapData>\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_come_back_as_they_were() {
        let info = Info::default();
        let all = vec![
            Thing { model: "1655".into(), id: 1655, at: Vec3::new(10.5, -20.25, 3.0), turn: Vec3::new(10.0, -20.0, 75.0), scale: 1.0 },
            Thing { model: "1238".into(), id: 1238, at: Vec3::new(-4.0, 2.0, 0.5), turn: Vec3::new(0.0, 0.0, -90.0), scale: 1.0 },
        ];
        for (game, end) in [(Target::Mta, ".map"), (Target::San, ".ipl"), (Target::FiveM, ".ymap.xml"), (Target::DayZ, ".json")] {
            let m = write(game, &all, &info).unwrap();
            let f = m.files.iter().find(|f| f.0.ends_with(end)).unwrap();
            let back = read(&f.0, &f.1).unwrap();
            assert_eq!(back.len(), 2, "{end}");
            for (a, b) in all.iter().zip(&back) {
                assert!(a.at.distance(b.at) < 1e-3 && a.quat().angle_between(b.quat()) < 2e-3, "{end}: {a:?} {b:?}");
            }
        }
        for (game, _, model) in GAMES {
            assert!(!write(game, &[Thing::new(model, Vec3::ONE)], &info).unwrap().files.is_empty());
            assert!(usual(game).iter().all(|u| write(game, &[Thing::new(u.1, Vec3::ZERO)], &info).is_ok()));
        }
        assert!(write(Target::San, &[Thing::new("ramp", Vec3::ZERO)], &info).is_err() && write(Target::FiveM, &[Thing::new("a` b", Vec3::ZERO)], &info).is_err());
        assert!(read("x.ipl", b"bnry").is_err() && read("x.map", b"<map></map>").is_err());
    }

    #[test]
    fn rows_and_rings() {
        let t = Thing::new("1655", Vec3::ZERO);
        let r = row(&t, 4, Vec3::X * 10.0, 90.0);
        assert!(r.len() == 4 && r[3].at.length() < 1e-3, "four turns of 90 degrees close the way: {:?}", r[3].at);
        assert!(ring(&t, 8, 5.0).iter().all(|o| (o.at.length() - 5.0).abs() < 1e-4));
    }
}
