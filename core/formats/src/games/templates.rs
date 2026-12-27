//! Mods to start from. Each one works as it is and can be changed in the editor.

use super::{Game, Info, Made, ac, acr, arma, dds_of, gmod, minecraft, plain, scs};
use crate::Result;
use serde_json::json;

pub struct Template {
    pub title: &'static str,
    pub about: &'static str,
    pub make: fn(&Info) -> Result<Made>,
}

macro_rules! templates {
    ($($title:literal, $about:literal => $make:expr),* $(,)?) => { &[$(Template { title: $title, about: $about, make: $make }),*] };
}

fn pretty(v: &serde_json::Value) -> String {
    serde_json::to_string_pretty(v).expect("plain values")
}

pub fn of(game: Game) -> &'static [Template] {
    match game {
        Game::AssettoCorsa => templates! {
            "Skin", "A skin for a car. Rename the folder of the car, and give the textures the names they have in its model" => |i| {
                let mut m = Made::default();
                ac::skin(&mut m, "ks_porsche_911_carrera_rsr", &i.id, &plain([200, 30, 30, 255], 1024), [200, 30, 30])?;
                m.note("The texture has to have the name the model of the car uses. Open its .kn5 here to see the names");
                Ok(m)
            },
            "App", "A window in the game with speed and gear, in Python" => |i| {
                let mut m = Made::default();
                m.text(format!("apps/python/{0}/{0}.py", i.id), APP.replace("TITLE", &i.title));
                m.note("Switch it on in the settings of the game under General, UI Modules");
                Ok(m)
            },
            "Weather", "A weather with its own colors and fog" => |i| {
                let mut m = Made::default();
                m.text(format!("content/weather/{}/weather.ini", i.id), format!("[LAUNCHER]\r\nNAME={}\r\nTEMPERATURE_COEFF=0.0\r\n\r\n[CLOUDS]\r\nCOVER=0.3\r\nCUTOFF=0.5\r\nCOLOR=0.9\r\nWIDTH=9\r\nHEIGHT=4\r\nRADIUS=6\r\nNUMBER=40\r\nBASE_SPEED_MULT=0.0015\r\n\r\n[FOG]\r\nCOLOR=0.34,0.45,0.6\r\nBLEND=0.8\r\nDISTANCE=9000\r\n", i.title));
                m.text(format!("content/weather/{}/colorCurves.ini", i.id), "[HEADER]\r\nVERSION=3\r\n\r\n[HORIZON]\r\nLOW=75,110,180,3.4\r\nHIGH=60,100,170,3.4\r\n\r\n[SKY]\r\nLOW=25,70,150,3.2\r\nHIGH=20,60,150,3.2\r\n\r\n[SUN]\r\nLOW=255,150,70,14\r\nHIGH=255,235,210,22\r\n\r\n[AMBIENT]\r\nLOW=130,150,200,8\r\nHIGH=140,165,210,10\r\n");
                Ok(m)
            },
        },
        Game::AcRally => templates! {
            "Livery", "One color for the whole car. Rename the first folder to your car, as the game made it" => |i| acr::livery(i, &acr::Livery { car: "AudiQuattroGr4".into(), ..acr::Livery::default() }, &plain([225, 225, 230, 255], 64), None),
        },
        Game::AcEvo => &[],
        Game::BeamNg => templates! {
            "Skin", "A paint design for a car of the game" => |i| {
                let mut m = Made::default();
                let (id, car) = (&i.id, "pickup");
                m.text(format!("vehicles/{car}/{id}/{id}.jbeam"), pretty(&json!({format!("{car}_skin_{id}"): {"information": {"authors": i.author(), "name": i.title, "value": 400}, "slotType": "paint_design", "skinName": id}})));
                m.text(format!("vehicles/{car}/{id}/skin.materials.json"), pretty(&json!({format!("{car}.skin.{id}"): {"name": format!("{car}.skin.{id}"), "mapTo": format!("{car}.skin.{id}"), "class": "Material", "activeLayers": 1, "version": 1.5, "Stages": [{"baseColorMap": format!("/vehicles/{car}/{id}/{id}.dds"), "metallicFactor": 0.2, "roughnessFactor": 0.35, "clearCoatFactor": 1.0}, {}, {}, {}]}})));
                m.add(format!("vehicles/{car}/{id}/{id}.dds"), dds_of(&plain([30, 90, 200, 255], 1024))?);
                m.note("pickup is the Gavril D-Series. For another car, change its name in folders and files. The picture has the layout of the skin template of the car");
                Ok(m)
            },
            "Extension", "A script that runs with the game, in Lua" => |i| {
                let mut m = Made::default();
                m.text(format!("scripts/{}/modScript.lua", i.id), format!("load('{0}')\nsetExtensionUnloadMode('{0}', 'manual')\n", i.id));
                m.text(format!("lua/ge/extensions/{}.lua", i.id), format!("-- {}\nlocal M = {{}}\n\nlocal function onExtensionLoaded()\n  log('I', '{1}', 'loaded')\nend\n\nlocal function onVehicleSpawned(id)\n  local vehicle = be:getObjectByID(id)\n  if vehicle then\n    log('I', '{1}', 'spawned ' .. tostring(vehicle:getJBeamFilename()))\n  end\nend\n\nM.onExtensionLoaded = onExtensionLoaded\nM.onVehicleSpawned = onVehicleSpawned\n\nreturn M\n", i.title, i.id));
                Ok(m)
            },
            "App for the screen", "A small window that shows the speed" => |i| {
                let mut m = Made::default();
                let name: String = i.class().replace('_', "");
                let tag: String = name.chars().enumerate().flat_map(|(n, c)| if c.is_uppercase() && n > 0 { vec!['-', c.to_ascii_lowercase()] } else { vec![c.to_ascii_lowercase()] }).collect();
                m.text(format!("ui/modules/apps/{name}/app.json"), pretty(&json!({"name": i.title, "author": i.author(), "version": i.version, "description": i.about, "directive": name[..1].to_lowercase() + &name[1..], "domElement": format!("<{tag}></{tag}>"), "css": {"width": "160px", "height": "80px", "min-width": "100px", "min-height": "50px"}, "types": ["ui.apps.categories.unknown"]})));
                m.text(format!("ui/modules/apps/{name}/app.js"), format!("angular.module('beamng.apps').directive('{}', [function () {{\n  return {{\n    template: '<div style=\"width:100%;height:100%;font-size:2em;text-align:center;color:white;background:rgba(0,0,0,0.4)\">{{{{ speed }}}} km/h</div>',\n    replace: true,\n    restrict: 'EA',\n    link: function (scope) {{\n      var streams = ['electrics'];\n      StreamsManager.add(streams);\n      scope.$on('$destroy', function () {{ StreamsManager.remove(streams); }});\n      scope.speed = 0;\n      scope.$on('streamsUpdate', function (event, data) {{\n        if (!data.electrics) return;\n        scope.$evalAsync(function () {{ scope.speed = Math.round(data.electrics.wheelspeed * 3.6); }});\n      }});\n    }}\n  }};\n}}]);\n", name[..1].to_lowercase() + &name[1..]));
                m.add(format!("ui/modules/apps/{name}/app.png"), plain([70, 74, 80, 255], 64).to_png()?);
                Ok(m)
            },
        },
        Game::Truck => templates! {
            "Paint job for ETS2", "A color of your own for the Scania S. Change the folder for another truck" => |i| scs::paint_job(i, &scs::PaintJob { truck: "scania.s_2016", color: [0.05, 0.2, 0.5], price: 5000, picture: None }),
            "Paint job for ATS", "A color of your own for the Peterbilt 389" => |i| scs::paint_job(i, &scs::PaintJob { truck: "peterbilt.389", color: [0.4, 0.02, 0.02], price: 5000, picture: None }),
            "Engine for ETS2", "An engine with 1000 hp for the Scania S" => |i| engine(i, "scania.s_2016"),
            "Engine for ATS", "An engine with 1000 hp for the Peterbilt 389" => |i| engine(i, "peterbilt.389"),
            "Gearbox for ETS2", "Twelve gears with a long last one, for the Scania S" => |i| gearbox(i, "scania.s_2016"),
            "Gearbox for ATS", "Twelve gears with a long last one, for the Peterbilt 389" => |i| gearbox(i, "peterbilt.389"),
        },
        Game::Minecraft => templates! {
            "Data pack", "Java: a function, a recipe and an advancement" => |i| {
                let mut m = Made::default();
                let (id, p) = (&i.id, format!("{}_datapack", i.id));
                m.text(format!("{p}/pack.mcmeta"), minecraft::mcmeta(&i.title, minecraft::DATA));
                m.text(format!("{p}/data/minecraft/tags/function/load.json"), pretty(&json!({"values": [format!("{id}:load")]})));
                m.text(format!("{p}/data/{id}/function/load.mcfunction"), format!("tellraw @a {{\"text\":\"{} is ready\",\"color\":\"gray\"}}\n", i.title));
                m.text(format!("{p}/data/{id}/function/boost.mcfunction"), "effect give @s minecraft:speed 30 3 true\nplaysound minecraft:entity.firework_rocket.launch player @s\n");
                m.text(format!("{p}/data/{id}/recipe/saddle.json"), pretty(&json!({"type": "minecraft:crafting_shaped", "category": "misc", "pattern": ["LLL", "I I"], "key": {"L": "minecraft:leather", "I": "minecraft:iron_ingot"}, "result": {"id": "minecraft:saddle", "count": 1}})));
                m.text(format!("{p}/data/{id}/advancement/first_ride.json"), pretty(&json!({"display": {"icon": {"id": "minecraft:minecart"}, "title": i.title, "description": "Ride something", "frame": "task"}, "criteria": {"ride": {"trigger": "minecraft:started_riding"}}, "rewards": {"function": format!("{id}:boost")}})));
                m.note("The form of recipes is the one since 1.21.2");
                Ok(m)
            },
            "Resource pack", "Java: a new look for a block and an item" => |i| {
                let mut m = Made::default();
                let p = format!("{}_resourcepack", i.id);
                m.text(format!("{p}/pack.mcmeta"), minecraft::mcmeta(&i.title, minecraft::RESOURCE));
                m.add(format!("{p}/pack.png"), plain([90, 96, 106, 255], 128).to_png()?);
                m.add(format!("{p}/assets/minecraft/textures/block/iron_block.png"), plain([150, 155, 165, 255], 16).to_png()?);
                m.add(format!("{p}/assets/minecraft/textures/item/iron_ingot.png"), plain([170, 175, 185, 255], 16).to_png()?);
                Ok(m)
            },
            "Bedrock add-on", "A new item with a recipe, for all platforms with Bedrock" => |i| {
                let mut m = Made::default();
                let id = &i.id;
                minecraft::addon(&mut m, i)?;
                m.text(format!("{id}_bp/items/{id}.json"), pretty(&json!({"format_version": "1.21.0", "minecraft:item": {"description": {"identifier": format!("{id}:key"), "menu_category": {"category": "items"}}, "components": {"minecraft:icon": id, "minecraft:display_name": {"value": i.title}, "minecraft:max_stack_size": 1}}})));
                m.text(format!("{id}_bp/recipes/{id}.json"), pretty(&json!({"format_version": "1.21.0", "minecraft:recipe_shaped": {"description": {"identifier": format!("{id}:key")}, "tags": ["crafting_table"], "pattern": ["I", "S"], "key": {"I": {"item": "minecraft:iron_ingot"}, "S": {"item": "minecraft:stick"}}, "unlock": [{"item": "minecraft:iron_ingot"}], "result": {"item": format!("{id}:key")}}})));
                m.text(format!("{id}_rp/textures/item_texture.json"), pretty(&json!({"resource_pack_name": id, "texture_name": "atlas.items", "texture_data": {id: {"textures": format!("textures/items/{id}")}}})));
                m.add(format!("{id}_rp/textures/items/{id}.png"), plain([190, 195, 205, 255], 16).to_png()?);
                Ok(m)
            },
        },
        Game::GarrysMod => templates! {
            "Weapon", "A weapon with script, ready to change" => |i| gmod_lua(i, format!("lua/weapons/{}/shared.lua", i.id), WEAPON),
            "Object", "An object that glows and reacts when used" => |i| gmod_lua(i, format!("lua/entities/{}.lua", i.id), OBJECT),
            "Speedometer", "Shows the speed while you drive" => |i| gmod_lua(i, format!("lua/autorun/client/{}.lua", i.id), SPEED),
            "Material", "A texture of your own for the material tool" => |i| {
                let mut m = addon(i, "effects");
                m.add(format!("materials/{0}/{0}.vtf", i.id), gmod::vtf(&plain([140, 145, 155, 255], 512))?);
                m.text(format!("materials/{0}/{0}.vmt", i.id), format!("\"VertexLitGeneric\"\n{{\n\t\"$basetexture\" \"{0}/{0}\"\n\t\"$phong\" \"1\"\n\t\"$phongexponent\" \"30\"\n\t\"$phongboost\" \"1\"\n\t\"$phongfresnelranges\" \"[0.2 0.6 1]\"\n}}\n", i.id));
                m.text(format!("lua/autorun/{}.lua", i.id), format!("list.Add(\"OverrideMaterials\", \"{0}/{0}\")\nif SERVER then\n    AddCSLuaFile()\n    resource.AddFile(\"materials/{0}/{0}.vmt\")\nend\n", i.id));
                Ok(m)
            },
        },
        Game::Arma => templates! {
            "New look for a car", "The offroader of the game with your own texture" => |i| {
                let mut m = Made::default();
                let (id, class) = (&i.id, i.class());
                m.add(format!("@{id}/addons/{id}/data/body_co.paa"), arma::paa(&plain([60, 65, 72, 255], 1024))?);
                m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgVehicles\n{{\n\tclass C_Offroad_01_F;\n\tclass {class}: C_Offroad_01_F\n\t{{\n\t\tauthor = \"{}\";\n\t\tscope = 2;\n\t\tdisplayName = \"{}\";\n\t\thiddenSelectionsTextures[] = {{\"{id}\\data\\body_co.paa\",\"{id}\\data\\body_co.paa\"}};\n\t\ttextureList[] = {{}};\n\t}};\n}};\n", arma::patches(i, &["A3_Soft_F_Offroad_01"], std::slice::from_ref(&class)), i.author(), i.title));
                m.text(format!("@{id}/mod.cpp"), arma::mod_cpp(i));
                Ok(m)
            },
            "Script", "A function that runs at the start of every mission" => |i| {
                let mut m = Made::default();
                let (id, class) = (&i.id, i.class());
                m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgFunctions\n{{\n\tclass {class}\n\t{{\n\t\ttag = \"{class}\";\n\t\tclass Main\n\t\t{{\n\t\t\tfile = \"{id}\\functions\";\n\t\t\tclass start {{postInit = 1;}};\n\t\t}};\n\t}};\n}};\n", arma::patches(i, &["A3_Functions_F"], &[])));
                m.text(format!("@{id}/addons/{id}/functions/fn_start.sqf"), format!("// Runs on every computer with a screen\nif (!hasInterface) exitWith {{}};\nsystemChat \"{} is running\";\n[] spawn {{\n\twhile {{true}} do {{\n\t\tprivate _car = vehicle player;\n\t\tif (_car != player) then {{hintSilent format [\"%1 km/h\", round abs speed _car]}};\n\t\tsleep 0.5;\n\t}};\n}};\n", i.title));
                m.text(format!("@{id}/mod.cpp"), arma::mod_cpp(i));
                Ok(m)
            },
        },
        Game::DayZ => templates! {
            "New look for a car", "The Olga of the game with your own texture" => |i| {
                let mut m = Made::default();
                let (id, class) = (&i.id, i.class());
                m.add(format!("@{id}/addons/{id}/data/body_co.paa"), arma::paa(&plain([60, 65, 72, 255], 1024))?);
                m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgVehicles\n{{\n\tclass CivilianSedan;\n\tclass {class}: CivilianSedan\n\t{{\n\t\tscope = 2;\n\t\tdisplayName = \"{}\";\n\t\thiddenSelections[] = {{\"camoGround\",\"camoMale\"}};\n\t\thiddenSelectionsTextures[] = {{\"{id}\\data\\body_co.paa\",\"{id}\\data\\body_co.paa\"}};\n\t}};\n}};\n", arma::patches(i, &["DZ_Data", "DZ_Vehicles_Wheeled"], std::slice::from_ref(&class)), i.title));
                m.text(format!("@{id}/mod.cpp"), arma::mod_cpp(i));
                m.note("Compare the names in hiddenSelections with the config of the car in the game. Add the car to types.xml and events.xml of the mission so that it appears on a server");
                Ok(m)
            },
            "Script", "Runs when the mission starts and writes to the log" => |i| {
                let mut m = Made::default();
                let (id, class) = (&i.id, i.class());
                m.text(format!("@{id}/addons/{id}/config.cpp"), format!("{}\nclass CfgMods\n{{\n\tclass {class}\n\t{{\n\t\tdir = \"{id}\";\n\t\tname = \"{}\";\n\t\tauthor = \"{}\";\n\t\ttype = \"mod\";\n\t\tdependencies[] = {{\"Mission\"}};\n\t\tclass defs\n\t\t{{\n\t\t\tclass missionScriptModule\n\t\t\t{{\n\t\t\t\tvalue = \"\";\n\t\t\t\tfiles[] = {{\"{id}/scripts/5_Mission\"}};\n\t\t\t}};\n\t\t}};\n\t}};\n}};\n", arma::patches(i, &["DZ_Data"], &[]), i.title, i.author()));
                m.text(format!("@{id}/addons/{id}/scripts/5_Mission/{id}.c"), format!("modded class MissionServer\n{{\n\toverride void OnInit()\n\t{{\n\t\tsuper.OnInit();\n\t\tPrint(\"[{class}] server started\");\n\t}}\n\n\toverride void InvokeOnConnect(PlayerBase player, PlayerIdentity identity)\n\t{{\n\t\tsuper.InvokeOnConnect(player, identity);\n\t\tif (identity) Print(\"[{class}] \" + identity.GetName() + \" joined\");\n\t}}\n}};\n"));
                m.text(format!("@{id}/mod.cpp"), arma::mod_cpp(i));
                Ok(m)
            },
        },
        Game::Cyberpunk => templates! {
            "Tweak", "Changes values of the game with TweakXL" => |i| {
                let mut m = Made::default();
                m.text(format!("r6/tweaks/{0}/{0}.yaml", i.id), format!("# {}\n# A second Type-66 with a name of its own\nVehicle.{}:\n  $base: Vehicle.v_sport2_quadra_type66_player\n\nVehicle.vehicle_list.list:\n  - !append Vehicle.{1}\n", i.title, i.id));
                m.note(format!("Needs TweakXL. In the console of Cyber Engine Tweaks: Game.GetVehicleSystem():EnablePlayerVehicle('Vehicle.{}', true, false)", i.id));
                Ok(m)
            },
            "Script", "Changes the game with redscript" => |i| {
                let mut m = Made::default();
                m.text(format!("r6/scripts/{0}/{0}.reds", i.id), format!("// {}\nmodule {}\n\n@wrapMethod(PlayerPuppet)\nprotected cb func OnGameAttached() -> Bool {{\n    let result: Bool = wrappedMethod();\n    FTLog(\"[{0}] loaded\");\n    return result;\n}}\n", i.title, i.class().replace('_', "")));
                m.note("Needs redscript");
                Ok(m)
            },
            "Console mod", "A window and a key for Cyber Engine Tweaks, in Lua" => |i| {
                let mut m = Made::default();
                m.text(format!("bin/x64/plugins/cyber_engine_tweaks/mods/{}/init.lua", i.id), CONSOLE.replace("TITLE", &i.title).replace("ID", &i.id));
                m.note("Needs Cyber Engine Tweaks. Bind the key in its settings");
                Ok(m)
            },
            "REDmod", "The folder for mods the launcher of the game lists" => |i| {
                let mut m = Made::default();
                m.text(format!("mods/{}/info.json", i.id), pretty(&json!({"name": i.id, "description": i.title, "version": i.version, "customSounds": []})));
                m.text(format!("mods/{0}/tweaks/base/gameplay/static_data/database/{0}.tweak", i.id), format!("// {}\n// Write values here as in tools/redmod/tweaks of the game\n", i.title));
                m.note("Start redMod deploy of the game after copying");
                Ok(m)
            },
        },
    }
}

fn addon(i: &Info, kind: &str) -> Made {
    let mut m = Made::default();
    m.text("addon.json", pretty(&json!({"title": i.title, "type": kind, "tags": ["fun"], "ignore": ["*.md"]})));
    m
}

fn gmod_lua(i: &Info, path: String, text: &str) -> Result<Made> {
    let mut m = addon(i, "tool");
    m.text(path, text.replace("TITLE", &i.title).replace("AUTHOR", i.author()).replace("NAME", &i.id));
    Ok(m)
}

fn engine(i: &Info, truck: &str) -> Result<Made> {
    i.check()?;
    let mut m = Made::default();
    scs::manifest(&mut m, i, "truck")?;
    let (id, short) = (scs::token(&i.id), truck.rsplit('.').next().unwrap_or(truck));
    m.text(format!("def/vehicle/truck/{truck}/engine/{id}.sii"), format!("SiiNunit\n{{\naccessory_engine_data : {id}.{short}.engine\n{{\n\tname: \"{}\"\n\tprice: 60000\n\tunlock: 0\n\ticon: \"engine_01\"\n\tinfo[]: \"1000 @@hp@@ (736@@kw@@)\"\n\tinfo[]: \"4800 @@nm@@\"\n\ttorque: 4800\n\tvolume: 16.4\n\trpm_idle: 550\n\trpm_limit: 2300\n\trpm_limit_neutral: 2200\n\trpm_range_low_gear: (900, 1500)\n\trpm_range_high_gear: (900, 1400)\n\trpm_range_power_boost: (300, 100)\n\tresistance_torque: 250.0\n\ttorque_curve[]: (300, 0)\n\ttorque_curve[]: (440, 0.5)\n\ttorque_curve[]: (900, 1)\n\ttorque_curve[]: (1400, 1)\n\ttorque_curve[]: (1900, 0.77)\n\ttorque_curve[]: (2400, 0.5)\n\ttorque_curve[]: (2600, 0)\n\tdefaults[]: \"/def/vehicle/truck/{truck}/sound/exterior.sii\"\n\tdefaults[]: \"/def/vehicle/truck/{truck}/sound/interior.sii\"\n}}\n}}\n", i.title));
    m.note("The names of the two sound files differ between trucks. Compare them with an engine of this truck in def.scs, or the truck is silent");
    Ok(m)
}

fn gearbox(i: &Info, truck: &str) -> Result<Made> {
    i.check()?;
    let mut m = Made::default();
    scs::manifest(&mut m, i, "truck")?;
    let (id, short) = (scs::token(&i.id), truck.rsplit('.').next().unwrap_or(truck));
    let gears: String = [11.73, 9.21, 7.09, 5.57, 4.35, 3.41, 2.70, 2.12, 1.63, 1.28, 1.00, 0.70].iter().enumerate().map(|(n, r)| format!("\tratios_forward[{n}]: {r}\n")).collect();
    m.text(format!("def/vehicle/truck/{truck}/transmission/{id}.sii"), format!("SiiNunit\n{{\naccessory_transmission_data : {id}.{short}.transmission\n{{\n\tname: \"{}\"\n\tprice: 20000\n\tunlock: 0\n\ticon: \"transmission_generic\"\n\tdifferential_ratio: 2.4\n\tretarder: 3\n\tratios_reverse[0]: -13.0\n\tratios_reverse[1]: -10.2\n{gears}}}\n}}\n", i.title));
    Ok(m)
}

const APP: &str = r#"# TITLE
import ac
import acsys

speed = 0
gear = 0


def acMain(version):
    global speed, gear
    window = ac.newApp("TITLE")
    ac.setSize(window, 200, 110)
    speed = ac.addLabel(window, "")
    ac.setPosition(speed, 10, 35)
    ac.setFontSize(speed, 28)
    gear = ac.addLabel(window, "")
    ac.setPosition(gear, 10, 72)
    ac.setFontSize(gear, 20)
    return "TITLE"


def acUpdate(delta):
    ac.setText(speed, "{:.0f} km/h".format(ac.getCarState(0, acsys.CS.SpeedKMH)))
    number = ac.getCarState(0, acsys.CS.Gear)
    ac.setText(gear, "Gear " + ("R" if number == 0 else "N" if number == 1 else str(number - 1)))
"#;

const WEAPON: &str = r#"SWEP.PrintName = "TITLE"
SWEP.Author = "AUTHOR"
SWEP.Instructions = "Left click shoots"
SWEP.Category = "Torqsmith"
SWEP.Spawnable = true
SWEP.UseHands = true
SWEP.ViewModel = "models/weapons/c_pistol.mdl"
SWEP.WorldModel = "models/weapons/w_pistol.mdl"
SWEP.Primary.ClipSize = 18
SWEP.Primary.DefaultClip = 54
SWEP.Primary.Automatic = false
SWEP.Primary.Ammo = "Pistol"
SWEP.Secondary.ClipSize = -1
SWEP.Secondary.DefaultClip = -1
SWEP.Secondary.Automatic = false
SWEP.Secondary.Ammo = "none"

function SWEP:PrimaryAttack()
    if not self:CanPrimaryAttack() then return end
    self:SetNextPrimaryFire(CurTime() + 0.12)
    self:EmitSound("Weapon_Pistol.Single")
    self:ShootBullet(20, 1, 0.01)
    self:TakePrimaryAmmo(1)
end

function SWEP:SecondaryAttack()
end
"#;

const OBJECT: &str = r#"AddCSLuaFile()

ENT.Type = "anim"
ENT.Base = "base_gmodentity"
ENT.PrintName = "TITLE"
ENT.Author = "AUTHOR"
ENT.Category = "Torqsmith"
ENT.Spawnable = true

if SERVER then
    function ENT:Initialize()
        self:SetModel("models/props_c17/oildrum001.mdl")
        self:PhysicsInit(SOLID_VPHYSICS)
        self:SetMoveType(MOVETYPE_VPHYSICS)
        self:SetSolid(SOLID_VPHYSICS)
        self:SetUseType(SIMPLE_USE)
        local body = self:GetPhysicsObject()
        if IsValid(body) then body:Wake() end
    end

    function ENT:Use(user)
        user:ChatPrint("You used TITLE")
    end
else
    function ENT:Draw()
        self:DrawModel()
        local light = DynamicLight(self:EntIndex())
        if light then
            light.pos = self:GetPos()
            light.r, light.g, light.b = 120, 170, 255
            light.brightness = 2
            light.decay = 1000
            light.size = 200
            light.dietime = CurTime() + 0.2
        end
    end
end
"#;

const SPEED: &str = r#"-- TITLE by AUTHOR
hook.Add("HUDPaint", "NAME", function()
    local player = LocalPlayer()
    local car = IsValid(player) and player:GetVehicle()
    if not IsValid(car) then return end
    local speed = math.Round(car:GetVelocity():Length() * 0.0254 * 3.6)
    draw.SimpleTextOutlined(speed .. " km/h", "DermaLarge", ScrW() - 40, ScrH() - 60, color_white, TEXT_ALIGN_RIGHT, TEXT_ALIGN_BOTTOM, 1, color_black)
end)
"#;

const CONSOLE: &str = r#"-- TITLE
local open = false

registerForEvent("onOverlayOpen", function() open = true end)
registerForEvent("onOverlayClose", function() open = false end)

local function Repair()
    local player = Game.GetPlayer()
    local car = player and Game.GetMountedVehicle(player)
    if car then
        car:GetVehiclePS():ForcePersistentStateChanged()
        print("[ID] " .. tostring(car:GetDisplayName()))
    end
end

registerHotkey("ID_car", "Name of the car", Repair)

registerForEvent("onDraw", function()
    if not open then return end
    if ImGui.Begin("TITLE") then
        if ImGui.Button("Name of the car") then Repair() end
    end
    ImGui.End()
end)
"#;
