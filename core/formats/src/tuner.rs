//! What can be changed in each game on your own computer: where the game is, which files hold what, how intros are
//! skipped, and how a finished mod is laid out.

use crate::{Result, tune::{Group, Sheet, group_of, is_menu, is_sheet}, zip::Archive};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Title {
    Forza,
    GtaVi,
    GtaV,
    GtaIv,
    San,
    Corsa,
    Beam,
    Truck,
    Minecraft,
    Gmod,
    Arma,
    DayZ,
    Cyber,
}

/// A file that is known to hold something: end of its path (`*` stands for anything), and what is in it
pub type Known = (&'static str, &'static str);

pub struct Profile {
    pub title: Title,
    pub name: &'static str,
    /// Folders below steamapps/common and other places for games
    pub folders: &'static [&'static str],
    /// One of these is in the folder of the game.
    pub signs: &'static [&'static str],
    /// Folders in the user folder with settings of the game
    pub own: &'static [&'static str],
    /// Folders of the game that are read; empty for all
    pub inside: &'static [&'static str],
    pub known: &'static [Known],
    /// Words in the names of videos that run at the start
    pub intro: &'static [&'static str],
    /// Options for the start of the game and what they do
    pub launch: &'static [(&'static str, &'static str)],
    pub install: &'static str,
    /// What the user has to know about this game
    pub note: &'static str,
}

pub const PROFILES: [Profile; 13] = [
    Profile {
        title: Title::Forza,
        name: "Forza Horizon 6",
        folders: &["ForzaHorizon6", "Forza Horizon 6", "ForzaHorizon5", "Forza Horizon 5", "ForzaHorizon4", "Forza Horizon 4"],
        signs: &["media"],
        own: &["ForzaHorizon6", "ForzaHorizon5", "ForzaHorizon4"],
        inside: &["media", "mediapc"],
        known: &[
            ("GlobalCarAttributes.xml", "Rain, drops on glass and paint, how long water stays, backfire"),
            ("TirePhysics.xml", "Tire smoke, dirt, dust, snow and water the wheels throw up"),
            ("BreakagePhysics.xml", "Pieces of things that break"),
            ("CameraSettings.ini", "Field of view, height and distance of every camera"),
            ("CameraPhysics.xml", "Shaking, leaning, and the view at speed"),
            ("*.xaml", "Scenes of the menus: colors, sizes and places"),
            ("Stateflow/*.xml", "Which menu comes after which"),
            ("TireEffectsDefinitions.xml", "Smoke, dust, snow and water of every kind of ground"),
            ("Rendering/Particles.xml", "How many particles of all kinds there can be"),
            ("DeformableTerrain.xml", "How deep snow and sand are, and the tracks in them"),
            ("PhysicsSettings.ini", "Heat and cooling of the brakes, and more of the driving"),
            ("LightControllers.xml", "How the lamps of all cars switch: blinkers, brake light, high beam"),
            ("GameTunableSettings.ini", "Distances of names over cars, place of the display and more"),
            ("DensityValues*.xml", "How many cars drive around"),
            ("DensitySet*.xml", "Where how many cars drive around"),
            ("MapInclude*.xml", "Colors of roads and signs on the map"),
            ("Turbo_*.xml", "Sound of the turbo: how it spools up"),
            ("ShowroomPhotomode.ini", "Limits of photos in the showroom"),
            ("WalkaroundCamera.ini", "Limits of the camera around the car"),
            ("tires/*.swatchbin", "Letters and tread of the tires"),
            ("weather/*.pkfx", "Rain and snow that falls"),
            ("screenspace/*.pkfx", "Drops on the picture"),
            ("kickups/*.pkfx", "Tire smoke, dust, snow and water behind the wheels"),
            ("car/*.pkfx", "Flames and smoke of the exhaust"),
            ("*.pkfx", "A particle effect"),
            ("UI4Audio.xml", "Sounds of the menus"),
            ("Cinematics/*.xml", "Short scenes, such as at the start and when you buy a car"),
            ("HDRSkies/*.swatchbin", "Pictures of the sky"),
            ("UserConfigSelections", "Number of all particles and the quality of effects"),
        ],
        intro: &["t10", "intro", "legal", "logo", "splash", "startup"],
        launch: &[],
        install: "Copy the folder mediapc next to the .exe of the game. With the Xbox app that is the folder Content. To remove the mod, delete the files again.",
        note: "Use changed files offline. The game reads them at the start, so start it again after a change. Updates of the game can replace files.",
    },
    Profile {
        title: Title::GtaVi,
        name: "GTA 6",
        folders: &["Grand Theft Auto VI", "GTAVI", "GTA VI"],
        signs: &["gta6.exe", "gtavi.exe", "common.rpf", "data.rpf"],
        own: &[],
        inside: &[],
        known: &[("visualsettings.dat", "Rain, snow, lamps and distance"), ("weather*.xml", "Weathers"), ("timecycle/*.xml", "Light, fog and colors over the day"), ("camera*.xml", "Field of view and distance of the cameras"), ("hudcolor*", "Colors of menus and the map"), ("popcycle*", "People and traffic over the day")],
        intro: &["logo", "intro", "legal", "rockstar"],
        launch: &[],
        install: "Add the files to a mod under GTA 6, Mods. The live script goes to GTA 6, Scripts.",
        note: "Only for the story without internet. Archives that are encrypted are not opened; take the files from Files and Archives of GTA 6.",
    },
    Profile {
        title: Title::GtaV,
        name: "GTA 5 and FiveM",
        folders: &["Grand Theft Auto V", "Grand Theft Auto V Enhanced", "GTAV", "GTA V"],
        signs: &["gta5.exe", "gta5_enhanced.exe", "playgtav.exe"],
        own: &[],
        inside: &[],
        known: &[
            ("visualsettings.dat", "Rain, snow, lamps, puddles and distance"),
            ("weather.xml", "Weathers: rain, snow, wind, waves, clouds"),
            ("timecycle/w_*.xml", "Light, fog and colors of a weather over the day"),
            ("timecycle_mods_*.xml", "Looks for places and effects"),
            ("cloudkeyframes.xml", "Clouds over the day"),
            ("popcycle.dat", "People and traffic over the day"),
            ("hudcolor.dat", "Colors of the pause menu, the map and messages"),
            ("frontend.xml", "Places in the menus"),
            ("pausemenu.xml", "Entries of the pause menu"),
            ("cameras.ymt*", "Cameras; export it as XML first"),
            ("vehicleaihandlinginfo.meta", "How traffic drives"),
            ("water*.xml", "Waves"),
            ("vfx*", "Smoke, lightning, blood and water"),
            ("weapons*.meta", "Damage, range and recoil of weapons"),
            ("handling.meta", "How cars drive"),
        ],
        intro: &["rockstar_logos", "logo", "intro", "legal"],
        launch: &[],
        install: "For FiveM: put the resource into the resources folder of your server and write ensure with its name into server.cfg. For single player: put the files into a copy of update.rpf with a tool for archives.",
        note: "The archives of the game are encrypted and are not opened here. Export the files with a tool for archives, then open the folder. The live menu for FiveM needs no files at all.",
    },
    Profile {
        title: Title::GtaIv,
        name: "GTA 4",
        folders: &["Grand Theft Auto IV/GTAIV", "Grand Theft Auto IV", "GTA IV"],
        signs: &["gtaiv.exe"],
        own: &[],
        inside: &["common", "pc", "TLAD", "TBoGT", "GTAIV"],
        known: &[("visualsettings.dat", "Rain, lamps, puddles and distance"), ("timecyc*.dat", "Light and sky over the day"), ("popcycle.dat", "People and traffic"), ("hud*.dat", "Places and colors of the display"), ("frontend*.xml", "Menus"), ("weaponinfo.xml", "Weapons"), ("water.dat", "Water"), ("surface*.dat", "Ground"), ("effects/*", "Smoke and sparks"), ("handling.dat", "How cars drive"), ("cam*.dat", "Cameras"), ("loadingscreens*.dat", "Pictures and logos at the start")],
        intro: &["logo", "intro", "legal", "rockstar"],
        launch: &[],
        install: "Copy the files over those in the folder of the game. Keep the originals.",
        note: "Most values of this game are open text files.",
    },
    Profile {
        title: Title::San,
        name: "GTA San Andreas and MTA",
        folders: &["Grand Theft Auto San Andreas", "GTA San Andreas"],
        signs: &["gta_sa.exe", "gta-sa.exe"],
        own: &["GTA San Andreas User Files"],
        inside: &["data", "models", "movies", "audio", "text", "anim"],
        known: &[("timecyc.dat", "Light, sky, fog and clouds of every weather and hour"), ("timecycp.dat", "The same for the other version of the game"), ("handling.cfg", "How cars drive"), ("weapon.dat", "Weapons"), ("popcycle.dat", "People over the day"), ("surfinfo.dat", "Grip, dust and sparks of the ground"), ("water.dat", "Water"), ("particle.cfg", "Rain, smoke, sparks and splashes"), ("effects.fxp", "All effects with their sizes and times"), ("melee.dat", "Fights"), ("carcols.dat", "Colors of cars"), ("pedstats.dat", "People")],
        intro: &["logo", "gtatitles"],
        launch: &[],
        install: "Copy the files over those in the folder of the game. Keep the originals. MTA takes them from its own copy of the game.",
        note: "Most values of this game are open text files.",
    },
    Profile {
        title: Title::Corsa,
        name: "Assetto Corsa",
        folders: &["assettocorsa", "Assetto Corsa EVO", "Assetto Corsa Rally"],
        signs: &["assettocorsa.exe", "acs.exe", "assettocorsaevo.exe"],
        own: &["Assetto Corsa/cfg"],
        inside: &["system", "content/weather", "content/gui", "content/tracks", "content/sfx", "content/fonts", "extension/config", "apps"],
        known: &[("weather.ini", "Clouds, fog and lamps of a weather"), ("colorCurves.ini", "Light over the day"), ("ppfilters/*.ini", "Colors, bloom, sun rays and blur"), ("camera_*.ini", "Cameras"), ("camera.ini", "Cameras"), ("cameras*.ini", "Cameras along the track"), ("surfaces.ini", "Grip, dirt and dust of the ground"), ("graphics.ini", "Smoke, skid marks and mirrors"), ("particles.ini", "Smoke and dirt"), ("lighting.ini", "Sun of a track"), ("ext_config.ini", "Rain, lamps and materials of the graphics extension"), ("tyre_smoke*.ini", "Tire smoke"), ("audio*.ini", "Volumes")],
        intro: &["intro", "logo"],
        launch: &[],
        install: "Copy the files into the folder of the game. Managers for content take the ZIP as it is.",
        note: "Changed physics and surfaces do not work on servers that check files.",
    },
    Profile {
        title: Title::Beam,
        name: "BeamNG.drive",
        folders: &["BeamNG.drive"],
        signs: &["beamng.drive.exe", "bin64", "gameengine.zip"],
        own: &["BeamNG.drive/current/settings", "BeamNG/BeamNG.drive/current/settings"],
        inside: &["content", "lua", "ui", "art", "settings", "gameengine.zip", "core"],
        known: &[("*.jbeam", "Parts of cars: power, springs, turbo, whine and misfire sounds"), ("*particles*.json", "Smoke, dust and sparks"), ("particles.cs", "Smoke, dust and sparks"), ("groundModels.json", "Grip and dust of the ground"), ("*.level.json", "Fog, sun and clouds of a level"), ("*weather*.json", "Rain and wind"), ("*.sfxProfile*", "Volumes"), ("*.css", "Colors and sizes of menus")],
        intro: &["intro", "logo", "splash"],
        launch: &[],
        install: "Put the ZIP into the mods folder of the game. Its files take the place of the originals while the mod is on.",
        note: "Mods lie over the files of the game, so nothing of the game itself is changed.",
    },
    Profile {
        title: Title::Truck,
        name: "ETS 2 and ATS",
        folders: &["Euro Truck Simulator 2", "American Truck Simulator"],
        signs: &["base.scs", "def.scs"],
        own: &["Euro Truck Simulator 2", "American Truck Simulator"],
        inside: &[],
        known: &[("climate/*", "Sun, fog, rain and clouds"), ("weather*.sii", "How often it rains"), ("camera*.sii", "Cameras and field of view"), ("traffic*.sii", "Number of cars and how they drive"), ("economy_data.sii", "Pay, fines and prices"), ("police_data.sii", "Fines"), ("game_data.sii", "Rain, wipers, lamps and more"), ("physics.sii", "Grip and springs"), ("sound/*.sii", "Volumes of engine, turbo, gears and horn"), ("sound_data.sii", "Volumes"), ("ui/*.sii", "Menus"), ("radio*.sii", "Radio stations"), ("config.cfg", "Settings of the game")],
        intro: &["intro", "logo"],
        launch: &[("-nointro", "Starts without the videos")],
        install: "Put the .scs into the mod folder in your documents and turn it on in the mod manager of the game.",
        note: "The packages of the game itself are in a format of its own. Unpack def.scs and base.scs with the free extractor of the maker, then open the folder.",
    },
    Profile {
        title: Title::Minecraft,
        name: "Minecraft",
        folders: &[".minecraft", "minecraft"],
        signs: &["versions", "resourcepacks", "options.txt"],
        own: &[],
        inside: &["versions", "resourcepacks", "config", "options.txt"],
        known: &[("options.txt", "Field of view, brightness and volumes"), ("worldgen/biome/*", "Rain, fog color and animals of a biome"), ("dimension_type/*", "Light and height of a world"), ("loot_table*/*", "What you find"), ("particles/*", "Pictures of particles"), ("sounds.json", "Every sound and its volume"), ("shaders/*", "Effects of the picture"), ("damage_type/*", "Damage")],
        intro: &[],
        launch: &[],
        install: "Values go into a data pack, sounds and menus into a resource pack. Put the ZIP into datapacks of the world or into resourcepacks.",
        note: "Opens the .jar of the version you play. Play one world with a copy first.",
    },
    Profile {
        title: Title::Gmod,
        name: "Garry's Mod",
        folders: &["GarrysMod"],
        signs: &["garrysmod", "hl2.exe", "gmod.exe"],
        own: &[],
        inside: &["garrysmod/cfg", "garrysmod/scripts", "garrysmod/resource", "garrysmod/addons", "garrysmod/lua", "garrysmod/settings", "garrysmod/backgrounds"],
        known: &[("game_sounds*.txt", "Volumes"), ("surfaceproperties*.txt", "Grip and dust of the ground"), ("vehicles/*.txt", "How cars drive"), ("weapon_*.txt", "Weapons"), ("*scheme.res", "Colors of menus"), ("*.cfg", "Settings of the game")],
        intro: &["valve", "intro", "logo"],
        launch: &[("-novid", "Starts without the video")],
        install: "Put the folder into garrysmod/addons.",
        note: "Servers can refuse changed files.",
    },
    Profile {
        title: Title::Arma,
        name: "Arma 3",
        folders: &["Arma 3"],
        signs: &["arma3.exe", "arma3_x64.exe", "arma3launcher.exe"],
        own: &["Arma 3"],
        inside: &[],
        known: &[("config.cpp", "Everything of an addon"), ("*.hpp", "Parts of a config"), ("description.ext", "A mission"), ("*.Arma3Profile", "Field of view and settings")],
        intro: &["intro", "logo"],
        launch: &[("-skipIntro", "No scene behind the main menu"), ("-noSplash", "Starts without the logos"), ("-world=empty", "Loads no map, so the menu comes sooner")],
        install: "Put the folder with @ into the folder of the game and turn it on in the launcher.",
        note: "The .pbo of the game can be opened one by one under Arma 3 Mods. Their config is mostly binary.",
    },
    Profile {
        title: Title::DayZ,
        name: "DayZ",
        folders: &["DayZ", "DayZServer", "DayZ Server Exp"],
        signs: &["dayz_x64.exe", "dayzserver_x64.exe", "mpmissions"],
        own: &["DayZ"],
        inside: &["mpmissions"],
        known: &[("types.xml", "How much of each thing there is, and how long it stays"), ("events.xml", "Animals, infected, cars and crashes"), ("globals.xml", "Limits and times of the server"), ("economy.xml", "What the server saves"), ("cfgspawnabletypes.xml", "What is attached to things"), ("cfgweather.xml", "Rain, fog, storms and wind"), ("cfgeventspawns.xml", "Places of events"), ("cfggameplay.json", "Stamina, damage, map and more"), ("messages.xml", "Messages of the server"), ("serverDZ.cfg", "Time, light and limits of the server")],
        intro: &["intro", "logo"],
        launch: &[("-noSplash", "Starts without the logos")],
        install: "Copy the files into the folder of your mission on your server, then start it again.",
        note: "These files belong to the server. Clients take them from there.",
    },
    Profile {
        title: Title::Cyber,
        name: "Cyberpunk 2077",
        folders: &["Cyberpunk 2077"],
        signs: &["archive", "r6", "redprelauncher.exe"],
        own: &[],
        inside: &["engine/config", "r6/config", "r6/scripts", "r6/tweaks", "mods"],
        known: &[("platform/pc/*.ini", "Hidden settings: view distance, crowds, rain, blur"), ("*.ini", "Hidden settings of the engine"), ("inputUserMappings.xml", "Keys"), ("inputContexts.xml", "Keys"), ("*.yaml", "Values of things, weapons and cars"), ("*.tweak", "Values of things, weapons and cars")],
        intro: &["intro", "logo"],
        launch: &[("--launcher-skip", "Starts without the launcher"), ("-skipStartScreen", "Goes past the start screen"), ("-modded", "Turns mods on")],
        install: "Copy the files into the folder of the game.",
        note: "Values of the world are in archives that are not opened here. Put own .ini files into engine/config/platform/pc.",
    },
];

impl Title {
    pub fn profile(self) -> &'static Profile {
        PROFILES.iter().find(|p| p.title == self).expect("every game has a profile")
    }
}

/// Whether a path ends like a pattern: `*` stands for anything.
fn fits(pattern: &str, path: &str) -> bool {
    let (pattern, path) = (pattern.to_lowercase(), format!("/{}", path.to_lowercase()));
    // Without a folder in the pattern only the name counts.
    let path = if pattern.contains('/') { path.as_str() } else { path.rsplit('/').next().unwrap_or(&path) };
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let starts: Vec<usize> = if pattern.contains('/') { path.match_indices('/').map(|m| m.0 + 1).collect() } else { vec![0] };
    let rest: Vec<&str> = parts.collect();
    starts.into_iter().any(|s| {
        let Some(mut left) = path[s..].strip_prefix(first) else { return false };
        let Some((last, middle)) = rest.split_last() else { return left.is_empty() };
        for m in middle {
            let Some(at) = left.find(m) else { return false };
            left = &left[at + m.len()..];
        }
        left.ends_with(last)
    })
}

impl Profile {
    /// What is known about a file
    pub fn about(&self, path: &str) -> Option<&'static str> {
        self.known.iter().find(|k| fits(k.0, path)).map(|k| k.1)
    }

    pub fn is_game(&self, folder: &Path) -> bool {
        std::fs::read_dir(folder).is_ok_and(|entries| {
            entries.flatten().any(|e| self.signs.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()))
        })
    }

    /// Where a file of the game goes in the mod. `inner` is the place inside an archive of the game.
    pub fn place(&self, path: &str, inner: Option<&str>) -> String {
        let path = path.replace('\\', "/");
        match self.title {
            Title::Forza => {
                let small = path.to_lowercase();
                let rest = ["mediapc/", "media/"].iter().find_map(|r| {
                    let at = small.match_indices(r).map(|m| m.0).find(|m| *m == 0 || small.as_bytes()[m - 1] == b'/')?;
                    Some(path[at + r.len()..].to_owned())
                });
                let file = path.rsplit('/').next().unwrap_or(&path);
                match (rest, file.to_lowercase().as_str()) {
                    (Some(rest), _) => format!("mediapc/{rest}"),
                    (None, "camerasettings.ini" | "cameraphysics.xml") => format!("mediapc/camera/{file}"),
                    (None, "globalcarattributes.xml") => format!("mediapc/Cars/_library/{file}"),
                    (None, f) if f.ends_with("lightcontrollers.xml") => format!("mediapc/Cars/_library/{file}"),
                    (None, "particles.xml" | "deformableterrain.xml") => format!("mediapc/Rendering/{file}"),
                    (None, "gametunablesettings.ini") => format!("mediapc/GameTunableSettings/{file}"),
                    (None, f) if f.starts_with("densityvalues") || f.starts_with("densityset") => format!("mediapc/OpenWorld/Brio/AIDensities/{file}"),
                    (None, f) if f.starts_with("mapinclude") => format!("mediapc/UI/MapProfiles/MapIncludes/{file}"),
                    (None, "ui4audio.xml") => format!("mediapc/Audio/{file}"),
                    (None, "tirephysics.xml" | "breakagephysics.xml" | "physicssettings.ini" | "tireeffectsdefinitions.xml") => format!("mediapc/Physics/{file}"),
                    // An archive of the menus that was opened on its own
                    (None, _) if ["scenes/", "resources/", "controls/", "mapprofiles/", "textures/"].iter().any(|r| small.starts_with(r)) => format!("mediapc/UI/{path}"),
                    (None, f) if f.ends_with(".xaml") => format!("mediapc/UI/Scenes/{file}"),
                    _ => file.to_owned(),
                }
            }
            // These lie over the game with the paths inside of its archives.
            Title::Beam | Title::Truck | Title::Minecraft => inner.map_or(path, |i| i.replace('\\', "/")),
            _ => path,
        }
    }

    /// Files a mod needs besides the changed ones
    pub fn extra(&self, name: &str, files: &[String]) -> Vec<(String, Vec<u8>)> {
        let clean: String = name.chars().filter(|c| !c.is_control() && *c != '"').collect();
        match self.title {
            Title::Truck => vec![("manifest.sii".into(), format!("SiiNunit\n{{\nmod_package : .package_name\n{{\n\tpackage_version: \"1.0\"\n\tdisplay_name: \"{clean}\"\n\tauthor: \"\"\n\tcategory[]: \"other\"\n\tdescription_file: \"description.txt\"\n}}\n}}\n").into_bytes()), ("description.txt".into(), format!("{clean}\n").into_bytes())],
            Title::Minecraft => {
                // Data packs and resource packs count their versions on their own; a range keeps both open.
                let text = serde_json::json!({ "pack": { "description": clean, "pack_format": 15, "supported_formats": [15, 9999], "min_format": 15, "max_format": 9999 } });
                vec![("pack.mcmeta".into(), serde_json::to_vec_pretty(&text).unwrap_or_default())]
            }
            Title::Gmod if !files.is_empty() => vec![("addon.json".into(), serde_json::to_vec_pretty(&serde_json::json!({ "title": clean, "type": "effects", "tags": ["fun"], "ignore": [] })).unwrap_or_default())],
            _ => Vec::new(),
        }
    }

    pub fn package(&self) -> &'static str {
        if self.title == Title::Truck { "scs" } else { "zip" }
    }
}

// ------------------------------------------------------------ files of the game

#[derive(Clone, Debug, PartialEq)]
pub enum At {
    File(PathBuf),
    /// Archive and the name in it
    Inside(PathBuf, String),
}

impl At {
    pub fn read(&self) -> Result<Vec<u8>> {
        match self {
            Self::File(p) => std::fs::read(p).map_err(|e| crate::Error(format!("{}: {e}", p.display()))),
            Self::Inside(p, name) => {
                let archive = Archive::open(p)?;
                let entry = archive.find(name).ok_or_else(|| crate::Error(format!("{name} is not in {}", p.display())))?;
                archive.extract(entry)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum What {
    Values,
    Menu,
    Sound,
    Picture,
    Video,
    /// Compiled particles
    Effect,
    /// Materials of the instruments
    Material,
    /// Short scenes
    Scene,
}

/// A file of the game that can be changed
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// From the folder of the game on
    pub path: String,
    pub at: At,
    pub size: u64,
    pub what: What,
    pub about: Option<&'static str>,
    pub group: Option<Group>,
}

impl Found {
    pub fn file(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
    /// Opened without asking, because its name says that it holds something to change
    pub fn wanted(&self) -> bool {
        matches!(self.what, What::Values | What::Menu) && self.size < 4 << 20 && (self.about.is_some() || self.group.is_some())
    }
}

/// What a file holds, by its name and folder
pub fn what(path: &str) -> Option<What> {
    let low = path.to_lowercase();
    let ends = |list: &[&str]| list.iter().any(|e| low.ends_with(e));
    Some(if ends(&[".bk2", ".bik", ".mpg", ".usm", ".webm", ".ogv", ".mp4"]) {
        What::Video
    } else if ends(&[".bank", ".wav", ".ogg"]) {
        What::Sound
    } else if ends(&[".pkfx"]) {
        What::Effect
    } else if ends(&[".materialbin"]) {
        // Everything else of the materials has pages of its own.
        if !["gauge", "label_ch1", "digitalscreen", "needle"].iter().any(|w| low.rsplit('/').next().is_some_and(|f| f.contains(w))) {
            return None;
        }
        What::Material
    } else if ends(&[".xml"]) && low.contains("cinematics/") {
        What::Scene
    } else if ends(&[".swatchbin", ".dds", ".png", ".jpg", ".jpeg", ".tga", ".svg"]) {
        if !is_menu(path) && !low.contains("/background") && !low.contains("loading") && !["hdrskies", "/tires/", "particles/", "moon", "stars", "smoke", "/fire"].iter().any(|w| low.contains(w)) {
            return None;
        }
        What::Picture
    } else if is_sheet(path) {
        if is_menu(path) { What::Menu } else { What::Values }
    } else {
        return None;
    })
}

/// The files of a game that can be changed. `go` tells how many were seen, and ends the search with `false`.
pub fn search(profile: &Profile, root: &Path, go: &mut dyn FnMut(usize) -> bool) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let mut open: Vec<(PathBuf, String, usize)> = Vec::new();
    let add = |path: String, at: At, size: u64, out: &mut Vec<Found>| {
        if let Some(what) = what(&path) {
            let file = path.rsplit('/').next().unwrap_or(&path);
            out.push(Found { about: profile.about(&path), group: group_of(file), path, at, size, what });
        }
    };
    let whole = profile.inside.is_empty() || !profile.is_game(root);
    let starts: Vec<&str> = if whole { vec![""] } else { profile.inside.to_vec() };
    for start in starts {
        // Names of folders differ in large and small letters between copies.
        let mut at = root.to_owned();
        let mut there = true;
        for part in start.split('/').filter(|p| !p.is_empty()) {
            let found = std::fs::read_dir(&at).ok().and_then(|d| d.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part)));
            match found {
                Some(e) => at = e.path(),
                None => there = false,
            }
        }
        if there {
            let name = at.strip_prefix(root).unwrap_or(&at).to_string_lossy().replace('\\', "/");
            open.push((at, name, 0));
        }
    }
    let mut seen = 0;
    while let Some((path, name, deep)) = open.pop() {
        if path.is_dir() {
            for e in std::fs::read_dir(&path).into_iter().flatten().flatten() {
                let file = e.file_name().to_string_lossy().into_owned();
                // Links could lead in circles.
                if !file.starts_with('.') && deep < 14 && e.file_type().is_ok_and(|t| !t.is_symlink()) {
                    open.push((e.path(), if name.is_empty() { file } else { format!("{name}/{file}") }, deep + 1));
                }
            }
            continue;
        }
        seen += 1;
        if seen % 200 == 0 && !go(seen) {
            break;
        }
        let low = name.to_lowercase();
        // Thousands of cars with models only
        let car = profile.title == Title::Forza && low.contains("/cars/") && !low.contains("_library");
        if [".zip", ".scs", ".jar"].iter().any(|e| low.ends_with(e)) && !car {
            if let Ok(archive) = Archive::open(&path) {
                for e in archive.entries.iter().filter(|e| !e.name.ends_with('/') && matches!(e.method, 0 | 8 | 21)) {
                    add(format!("{name}/{}", e.name), At::Inside(path.clone(), e.name.clone()), u64::from(e.size), &mut out);
                }
            }
        } else if let Ok(data) = path.metadata() {
            add(name, At::File(path), data.len(), &mut out);
        }
    }
    out.sort_by(|a, b| a.about.is_none().cmp(&b.about.is_none()).then(a.path.cmp(&b.path)));
    out
}

/// A place in a folder, with the capital and small letters of what is there already. On Linux two folders could arise otherwise.
pub fn inside(root: &Path, path: &str) -> PathBuf {
    let mut at = root.to_owned();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        let exact = at.join(part);
        let found = if exact.exists() { None } else { std::fs::read_dir(&at).ok().and_then(|d| d.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))) };
        at = found.map_or(exact, |e| e.path());
    }
    at
}

/// The folder of Forza that has mediapc in it, and whether mediapc is there. `None` if this is not the game.
pub fn forza_root(chosen: &Path) -> Option<(PathBuf, bool)> {
    let named = |p: &Path, name: &str| p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name));
    // The user may have chosen media or mediapc itself; the Xbox app puts the game into Content.
    let root = if named(chosen, "media") || named(chosen, "mediapc") { chosen.parent()?.to_owned() } else { chosen.to_owned() };
    [root.clone(), inside(&root, "Content")].into_iter().find(|r| inside(r, "media").is_dir() || inside(r, "mediapc").is_dir()).map(|r| {
        let there = inside(&r, "mediapc").is_dir();
        (r, there)
    })
}

/// Forza takes a file of mediapc before the same one of media, so only that one counts.
pub fn in_use(found: Vec<Found>) -> Vec<Found> {
    let forza = Title::Forza.profile();
    let loose = |f: &Found| f.path.to_lowercase().split('/').any(|p| p == "mediapc");
    let place = |f: &Found| forza.place(&f.path.split('/').map(|p| if p.to_lowercase().ends_with(".zip") { &p[..p.len() - 4] } else { p }).collect::<Vec<_>>().join("/"), None).to_lowercase();
    let taken: std::collections::HashSet<String> = found.iter().filter(|f| loose(f)).map(place).collect();
    // Files that stand alone have no place, and all of them stay.
    found.into_iter().filter(|f| loose(f) || !f.path.contains('/') || !taken.contains(&place(f))).collect()
}

/// Opens files that hold values. What cannot be read comes back as a sentence.
pub fn open(files: &[Found]) -> (Vec<(Found, Sheet)>, Vec<String>) {
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for f in files {
        match f.at.read().and_then(|d| Sheet::read(&f.path, &d)) {
            Ok(s) if s.values.is_empty() && s.colors.is_empty() => problems.push(format!("{}: there is nothing to change in it", f.path)),
            Ok(s) => out.push((f.clone(), s)),
            Err(e) => problems.push(format!("{}: {e}", f.path)),
        }
    }
    (out, problems)
}

/// The container of a video, by its first bytes
pub fn video(data: &[u8]) -> Option<&'static str> {
    match data {
        [b'K', b'B', b'2', ..] => Some("bk2"),
        [b'B', b'I', b'K', ..] => Some("bik"),
        [0, 0, 1, 0xBA | 0xB3, ..] => Some("mpg"),
        [b'C', b'R', b'I', b'D', ..] => Some("usm"),
        [0x1A, 0x45, 0xDF, 0xA3, ..] => Some("webm"),
        [b'O', b'g', b'g', b'S', ..] => Some("ogv"),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some("mp4"),
        _ => None,
    }
}

/// What a particle effect is for, by its name and folder
pub fn effect_group(path: &str) -> Group {
    let low = path.to_lowercase();
    let file = low.rsplit('/').next().unwrap_or("");
    let has = |w: &[&str]| w.iter().any(|w| file.contains(w));
    let thrown = low.contains("kickup") || low.contains("surface");
    match () {
        () if has(&["backfire", "exhaust_fire", "flame"]) => Group::Backfire,
        () if has(&["exhaust"]) => Group::ExhaustSmoke,
        () if low.contains("screen") && has(&["rain", "drop", "water"]) => Group::Drops,
        () if thrown && has(&["snow", "ice"]) => Group::SnowSpray,
        () if thrown && has(&["water", "rain", "wet", "puddle", "splash"]) => Group::Splash,
        () if has(&["smoke"]) && (thrown || has(&["tyre", "tire"])) => Group::TireSmoke,
        () if thrown || has(&["dust", "dirt", "gravel", "mud", "sand"]) => Group::DirtSpray,
        () if has(&["rain", "precipitation", "storm"]) => Group::Rain,
        () if has(&["snow", "blizzard"]) => Group::Snow,
        () if has(&["splash", "spray"]) => Group::Splash,
        () if has(&["fog", "mist", "cloud"]) => Group::Fog,
        () if has(&["lightning"]) => Group::Lightning,
        () => Group::Smoke,
    }
}

/// A scene that is over at once, in place of one with this content
pub fn empty_scene(old: &[u8]) -> Result<Vec<u8>> {
    let text = crate::xml::decode_text(old)?;
    let name = text.find("<Cinematic").and_then(|c| text[c..].split(" Name=\"").nth(1)).and_then(|n| n.split('"').next()).ok_or_else(|| crate::Error("This is no scene the game plays".into()))?;
    let common = "ReferenceFile=\"\" CinematicStartTime=\"0.000000\" ObjectStartTime=\"0.000000\" ObjectEndTime=\"-1.000000\"";
    let zero = ["PosX", "PosY", "PosZ", "Pitch", "Yaw", "Roll"].map(|n| format!("{n}=\"0.000000\"")).join(" ");
    let rest = ["PivotX", "PivotY", "PivotZ", "RotationX", "RotationY", "RotationZ"].map(|n| format!("{n}=\"0.000000\"")).join(" ");
    let place = format!("{zero} ScaleX=\"1.000000\" ScaleY=\"1.000000\" ScaleZ=\"1.000000\" {rest} RotationW=\"1.000000\"");
    Ok(format!(
        "<Cinematic Version=\"2\" Name=\"{name}\" IsSharedLibrary=\"0\">\r\n  <Scene Version=\"2\" Name=\"Scene\" {common} Space=\"track:Scene\" {place}>\r\n    <Group Version=\"2\" Name=\"SceneRoot\" {common} Space=\"\" {place} />\r\n  </Scene>\r\n  <Timeline Version=\"2\" duration=\"0.031250\" looping=\"0\"/>\r\n  <Loops Version=\"2\"/>\r\n  <Bookmarks Version=\"2\"/>\r\n</Cinematic>\r\n"
    ).into_bytes())
}

/// Sounds of the menus: what they are for, and the event they play
pub fn menu_sounds(text: &str) -> Vec<(String, String)> {
    triggers(text).into_iter().filter(|t| !t.2.is_empty()).map(|t| (t.1, t.2)).collect()
}

/// Place, name and event of every trigger that is not in a comment
fn triggers(text: &str) -> Vec<(std::ops::Range<usize>, String, String)> {
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(start) = text[at..].find('<').map(|s| at + s) {
        let rest = &text[start..];
        let end = start + if rest.starts_with("<!--") { rest.find("-->").map_or(rest.len(), |e| e + 3) } else { rest.find('>').map_or(rest.len(), |e| e + 1) };
        at = end;
        let get = |key: &str| text[start..end].split(&format!("{key}=\"")).nth(1).and_then(|v| v.split('"').next()).map(str::to_owned);
        if rest.starts_with("<UITrigger ")
            && let (Some(name), Some(event)) = (get("trigger"), get("fmodevent"))
        {
            out.push((start..end, name, event));
        }
    }
    out
}

/// Takes menu sounds out of the list, so the game plays nothing for them.
pub fn silence(text: &str, names: &std::collections::BTreeSet<String>) -> String {
    let mut out = text.to_owned();
    for (at, ..) in triggers(text).into_iter().rev().filter(|t| names.contains(&t.1)) {
        out.replace_range(at, "");
    }
    out
}

/// Files for the mod: changed archives are left out where the game lays mods over its files.
pub fn build(profile: &Profile, name: &str, sheets: &[(Found, Sheet)], more: Vec<(Found, Vec<u8>)>) -> Result<Vec<(String, Vec<u8>)>> {
    let mut changed: Vec<(&Found, Vec<u8>)> = Vec::new();
    for (f, s) in sheets.iter().filter(|s| s.1.changed()) {
        changed.push((f, s.write()?));
    }
    changed.extend(more.iter().map(|(f, d)| (f, d.clone())));
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    // Archives that have to be there as a whole
    let mut whole: Vec<(PathBuf, String, Vec<(String, Vec<u8>)>)> = Vec::new();
    for (f, data) in changed {
        match &f.at {
            // Forza takes single files out of a folder with the name of the archive.
            At::Inside(..) if profile.title == Title::Forza => {
                let path = f.path.split('/').map(|p| if p.to_lowercase().ends_with(".zip") { &p[..p.len() - 4] } else { p }).collect::<Vec<_>>().join("/");
                out.push((profile.place(&path, None), data));
            }
            At::Inside(archive, inner) if !matches!(profile.title, Title::Beam | Title::Truck | Title::Minecraft) => {
                let path = f.path[..f.path.len() - inner.len()].trim_end_matches('/').to_owned();
                match whole.iter_mut().find(|w| w.0 == *archive) {
                    Some(w) => w.2.push((inner.clone(), data)),
                    None => whole.push((archive.clone(), path, vec![(inner.clone(), data)])),
                }
            }
            At::Inside(_, inner) => out.push((profile.place(&f.path, Some(inner)), data)),
            At::File(_) => out.push((profile.place(&f.path, None), data)),
        }
    }
    for (archive, path, files) in whole {
        let temporary = std::env::temp_dir().join(format!("torqsmith-{}-{}", std::process::id(), archive.file_name().unwrap_or_default().to_string_lossy()));
        let made = crate::zip_write::rebuild(&archive, &temporary, &files).and_then(|()| Ok(std::fs::read(&temporary)?));
        let _ = std::fs::remove_file(&temporary);
        out.push((profile.place(&path, None), made?));
    }
    let names: Vec<String> = out.iter().map(|o| o.0.clone()).collect();
    if !out.is_empty() {
        out.extend(profile.extra(name, &names));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::{Camera, Skin};

    #[test]
    fn mediapc_is_found_or_missing() {
        let root = std::env::temp_dir().join(format!("torqsmith-mediapc-{}", std::process::id()));
        let game = root.join("FH6/Content");
        std::fs::create_dir_all(game.join("media/UI")).unwrap();
        assert!(forza_root(&root).is_none());
        for chosen in [root.join("FH6"), game.clone(), game.join("media")] {
            assert_eq!(forza_root(&chosen), Some((game.clone(), false)), "{chosen:?}");
        }
        std::fs::create_dir_all(game.join("MediaPC/camera")).unwrap();
        assert!(forza_root(&game).unwrap().1);
        let to = inside(&game, "mediapc/Camera/CameraSettings.ini");
        assert!(to.to_string_lossy().to_lowercase().ends_with("mediapc/camera/camerasettings.ini") && to.parent().unwrap().is_dir());
        std::fs::write(game.join("media/UI/a.xaml"), "<A Width=\"1\"/>").unwrap();
        std::fs::create_dir_all(game.join("MediaPC/UI")).unwrap();
        std::fs::write(game.join("MediaPC/UI/A.xaml"), "<A Width=\"2\"/>").unwrap();
        let found = in_use(search(Title::Forza.profile(), &game, &mut |_| true));
        assert!(found.len() == 1 && found[0].path.starts_with("MediaPC"), "{found:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scenes_sounds_and_effects() {
        let scene = empty_scene(b"<Cinematic Version=\"2\" Name=\"pgc1_start\" IsSharedLibrary=\"0\"><Scene/></Cinematic>").unwrap();
        assert!(crate::xml::parse(std::str::from_utf8(&scene).unwrap()).is_ok() && String::from_utf8_lossy(&scene).contains("Name=\"pgc1_start\""));
        assert!(empty_scene(b"<A/>").is_err());
        let text = "<ui4audio><!-- <UITrigger trigger=\"old\" fmodevent=\"/a\" /> --><UITrigger trigger=\"go\" fmodevent=\"/b\" /><UITrigger trigger=\"back\" fmodevent=\"/c\" /></ui4audio>";
        assert_eq!(menu_sounds(text), [("go".into(), "/b".into()), ("back".into(), "/c".into())]);
        assert_eq!(silence(text, &["go".into(), "old".into()].into()), text.replace("<UITrigger trigger=\"go\" fmodevent=\"/b\" />", ""));
        for (path, group) in [("weather/cameraattached/rain.pkfx", Group::Rain), ("screenspace/cam_screen_rain.pkfx", Group::Drops), ("kickups/tyre_smoke/surface_smoke.pkfx", Group::TireSmoke), ("kickups/surfaces/surface_snow.pkfx", Group::SnowSpray), ("car/car_exhaust_fire.pkfx", Group::Backfire), ("weather/cameraattached/snow.pkfx", Group::Snow)] {
            assert_eq!(effect_group(path), group, "{path}");
        }
    }

    #[test]
    fn patterns() {
        assert!(fits("timecycle/w_*.xml", "common/data/timecycle/w_rain.xml"));
        assert!(!fits("timecycle/w_*.xml", "common/data/w_rain.xml"));
        assert!(fits("*.xaml", "media/UI/Scenes/A.XAML") && fits("types.xml", "mpmissions/x/db/types.xml") && !fits("types.xml", "cfgspawnabletypes.xml"));
        assert!(fits("climate/*", "def/climate/default/sun.sii"));
        assert_eq!(Title::DayZ.profile().about("mpmissions/a/db/types.xml"), Some("How much of each thing there is, and how long it stays"));
    }

    #[test]
    fn every_game_is_complete() {
        for p in &PROFILES {
            assert!(!p.folders.is_empty() && !p.signs.is_empty() && !p.known.is_empty() && !p.install.is_empty() && !p.note.is_empty(), "{}", p.name);
            assert!(p.signs.iter().all(|s| *s == s.to_lowercase()), "{}", p.name);
            assert_eq!(p.title.profile().name, p.name);
        }
    }

    #[test]
    fn places_in_the_mod() {
        let p = Title::Forza.profile();
        assert_eq!(p.place("media/Cars/_library/GlobalCarAttributes.xml", None), "mediapc/Cars/_library/GlobalCarAttributes.xml");
        assert_eq!(p.place("C:\\FH6\\media\\UI\\a.xaml", None), "mediapc/UI/a.xaml");
        assert_eq!(p.place("camerasettings.ini", None), "mediapc/camera/camerasettings.ini");
        assert_eq!(p.place("Scenes/Anthem/A_PauseMenu.xaml", None), "mediapc/UI/Scenes/Anthem/A_PauseMenu.xaml");
        assert_eq!(Title::Beam.profile().place("content/vehicles/etk.zip/vehicles/etk/a.jbeam", Some("vehicles/etk/a.jbeam")), "vehicles/etk/a.jbeam");
    }

    #[test]
    fn a_whole_mod() {
        let root = std::env::temp_dir().join(format!("torqsmith-tuner-{}", std::process::id()));
        let library = root.join("media/Cars/_library");
        std::fs::create_dir_all(&library).unwrap();
        std::fs::create_dir_all(root.join("media/UI/Videos")).unwrap();
        std::fs::write(root.join("media/UI/Videos/T10_MS_Combined.bk2"), b"KB2j0000").unwrap();
        std::fs::write(library.join("GlobalCarAttributes.xml"), "<A><Rain SpawnRate=\"10\" /><Backfire Scale=\"1.0\" /></A>").unwrap();
        crate::zip_write::create_from(&root.join("media/UI/Scenes.zip"), vec![("Pause/A_Pause.xaml".into(), b"<Grid Background=\"#FF000000\" />".to_vec()), ("keep.txt".into(), b"1".to_vec())]).unwrap();
        let p = Title::Forza.profile();
        let found = search(p, &root, &mut |_| true);
        let names: Vec<&str> = found.iter().map(|f| f.path.as_str()).collect();
        assert!(names.contains(&"media/UI/Scenes.zip/Pause/A_Pause.xaml") && names.contains(&"media/UI/Videos/T10_MS_Combined.bk2"), "{names:?}");
        let wanted: Vec<Found> = found.iter().filter(|f| f.wanted()).cloned().collect();
        let (mut sheets, problems) = open(&wanted);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(sheets.len(), 2);
        for s in &mut sheets {
            s.1.apply(&[(Group::Rain, 3.0)].into(), &Camera::default(), &Skin { solid: 0.5, ..Skin::default() });
        }
        let files = build(p, "Test", &sheets, Vec::new()).unwrap();
        let text = |n: &str| files.iter().find(|f| f.0 == n).map(|f| f.1.clone()).unwrap_or_else(|| panic!("{n} in {:?}", files.iter().map(|f| &f.0).collect::<Vec<_>>()));
        assert_eq!(text("mediapc/Cars/_library/GlobalCarAttributes.xml"), b"<A><Rain SpawnRate=\"30\" /><Backfire Scale=\"1.0\" /></A>");
        assert_eq!(text("mediapc/UI/Scenes/Pause/A_Pause.xaml"), b"<Grid Background=\"#80000000\" />");
        // Other games need the whole archive.
        let files = build(Title::Cyber.profile(), "Test", &sheets, Vec::new()).unwrap();
        let zip = root.join("new.zip");
        std::fs::write(&zip, &files.iter().find(|f| f.0.ends_with("Scenes.zip")).unwrap().1).unwrap();
        let archive = Archive::open(&zip).unwrap();
        assert_eq!(archive.extract(archive.find("Pause/A_Pause.xaml").unwrap()).unwrap(), b"<Grid Background=\"#80000000\" />");
        assert_eq!(archive.extract(archive.find("keep.txt").unwrap()).unwrap(), b"1");
        std::fs::remove_dir_all(root).unwrap();
    }
}
