//! Mods for games besides Forza and GTA: files from nothing, a car made for each game, checks with solutions, packing.

pub mod ac;
pub mod ace;
pub mod acr;
pub mod arma;
pub mod beam;
pub mod check;
pub mod cyber;
pub mod drive;
pub mod gmod;
pub mod kinds;
pub mod kn5;
pub mod livery;
pub mod minecraft;
pub mod read;
pub mod repair;
pub mod scs;
pub mod sound;
pub mod templates;
pub mod tools;

use crate::{Result, car::Car, err, texture::Image, texture_write};

/// Files of a mod with their places in it
pub type Files = Vec<(String, Vec<u8>)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// Name of folders and files: small letters, digits and `_`
    pub id: String,
    pub title: String,
    pub author: String,
    pub version: String,
    pub about: String,
}

impl Default for Info {
    fn default() -> Self {
        Self { id: "my_mod".into(), title: "My Mod".into(), author: String::new(), version: "1.0".into(), about: String::new() }
    }
}

impl Info {
    pub fn check(&self) -> Result<()> {
        let good = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        if self.id.is_empty() || self.id.len() > 40 || !self.id.chars().all(good) || !self.id.starts_with(|c: char| c.is_ascii_lowercase()) {
            return err("The short name has small letters, digits and _ only, and starts with a letter");
        }
        if [&self.title, &self.author, &self.version].iter().any(|t| t.contains(['"', '\\', '\n', '{', '}'])) {
            return err("Title, author and version cannot have quotes, braces or backslashes");
        }
        Ok(())
    }
    /// A name with a capital letter for each word, for games that write names like that
    pub fn class(&self) -> String {
        self.id.split('_').filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join("_")
    }
    pub fn author(&self) -> &str {
        if self.author.trim().is_empty() { "Unknown" } else { self.author.trim() }
    }
}

#[derive(Default)]
pub struct Made {
    pub files: Files,
    pub notes: Vec<String>,
}

impl Made {
    pub fn text(&mut self, path: impl Into<String>, text: impl Into<String>) {
        self.files.push((path.into(), text.into().into_bytes()));
    }
    pub fn add(&mut self, path: impl Into<String>, data: Vec<u8>) {
        self.files.push((path.into(), data));
    }
    pub fn note(&mut self, text: impl Into<String>) {
        self.notes.push(text.into());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Game {
    AssettoCorsa,
    AcRally,
    AcEvo,
    BeamNg,
    Truck,
    Minecraft,
    GarrysMod,
    Arma,
    DayZ,
    Cyberpunk,
}

pub struct About {
    pub title: &'static str,
    /// Where the finished mod belongs
    pub place: &'static str,
    /// Ending of the finished mod; empty for a folder
    pub ending: &'static str,
    /// What a converted car can do in the game
    pub car: &'static str,
    /// What needs a tool of the maker, or does not work
    pub limits: &'static str,
    pub links: &'static [(&'static str, &'static str)],
}

impl Game {
    pub const ALL: [Self; 10] = [Self::AssettoCorsa, Self::AcRally, Self::AcEvo, Self::BeamNg, Self::Truck, Self::Minecraft, Self::GarrysMod, Self::Arma, Self::DayZ, Self::Cyberpunk];

    pub fn about(self) -> About {
        match self {
            Self::AssettoCorsa => About {
                title: "Assetto Corsa",
                place: "Unpack it into the folder assettocorsa, or drag the .zip into the launcher you use.",
                ending: "zip",
                car: "A complete car: model (.kn5), collision, skins, menu entry and physics to start from.",
                limits: "The physics are sensible values from the size of the car, not those of the real one. Engine sound needs FMOD Studio 1.08 or the sound of another car. Protected cars of others stay closed.",
                links: &[("Model files", "https://sites.google.com/site/hagn99/assettocorsa/modding/kn5-files")],
            },
            Self::AcRally => About {
                title: "Assetto Corsa Rally",
                place: "Documents/My Games/acr/Liveries. The folder of the car is made by the game when it starts the first time. Start the game again after copying.",
                ending: "zip",
                car: "",
                limits: "The game officially reads own liveries since update 0.6. New cars need cooked files of Unreal Engine 5 and are not made here.",
                links: &[("Folders and files of a livery", "https://www.awesome-simracing.com/how-to/ac-rally-liveries"), ("Install guide", "https://www.ai-livery.com/guides/assetto-corsa-rally")],
            },
            Self::AcEvo => About {
                title: "Assetto Corsa EVO",
                place: "Saved Games/ACE/mods",
                ending: "kspkg",
                car: "The car as a mod for Assetto Corsa. The SDK of the game, or a car converter for Windows, turns it into one for EVO; both need the installed game.",
                limits: "Packages are opened, changed and packed here. The step from an Assetto Corsa car to one of EVO copies parts from the installed game and is not done here.",
                links: &[("The SDK of the game", "https://www.overtake.gg/news/assetto-corsa-evo-opens-the-gates-to-modding-with-new-sdk-toolset.4550/")],
            },
            Self::BeamNg => About {
                title: "BeamNG.drive",
                place: "The mods folder in the user folder of the game",
                ending: "zip",
                car: "A car that drives: model (.dae), materials, body of nodes and beams, wheels, engine, gearbox and steering.",
                limits: "The body is a simple frame. It drives and bends, but how it feels and breaks has to be tuned in the game.",
                links: &[("JBeam", "https://docs.beamng.com/modding/vehicle/sections/"), ("Skins", "https://docs.beamng.com/modding/vehicle/sections/skins/")],
            },
            Self::Truck => About {
                title: "Euro Truck Simulator 2 / American Truck Simulator",
                place: "Documents/Euro Truck Simulator 2/mod or Documents/American Truck Simulator/mod, then switch it on in the mod manager",
                ending: "scs",
                car: "The model in the open text form of SCS (.pim, .pit) with materials and textures.",
                limits: "Paint jobs, engines and gearboxes are ready for the game. New 3D models go once through the free conversion tools of SCS for Windows.",
                links: &[("Paint jobs", "https://modding.scssoft.com/wiki/Documentation/Engine/Units/accessory_paint_job_data"), ("Conversion tools", "https://modding.scssoft.com/wiki/Documentation/Tools/Conversion_Tools"), ("Mod manager", "https://modding.scssoft.com/wiki/Documentation/Engine/Mod_manager")],
            },
            Self::Minecraft => About {
                title: "Minecraft",
                place: "Java: data packs into saves/<world>/datapacks, resource packs into resourcepacks. Bedrock: open the .mcaddon.",
                ending: "zip",
                car: "Java: the car as a building of colored blocks. Bedrock: a car of small cubes you can ride.",
                limits: "Mods in Java code for Forge, NeoForge or Fabric need their own build tools and are not made here.",
                links: &[("Pack format", "https://minecraft.wiki/w/Pack_format")],
            },
            Self::GarrysMod => About {
                title: "Garry's Mod",
                place: "garrysmod/addons, as a folder or .gma",
                ending: "gma",
                car: "A car in the spawn menu that drives with the physics of the jeep and shows the model right away, without a compiler. The sources for the model builder of the game come with it.",
                limits: "Real .mdl models with own collision are made by the model builder that comes with the game on Windows, as does the program for the Workshop.",
                links: &[("Addon files", "https://developer.valvesoftware.com/wiki/GMA"), ("Textures", "https://developer.valvesoftware.com/wiki/VTF_(Valve_Texture_Format)")],
            },
            Self::Arma => About {
                title: "Arma 3",
                place: "The folder @name into the Arma 3 folder, then switch it on in the launcher",
                ending: "zip",
                car: "Model (.p3d) with view, geometry, memory points and wheels, textures (.paa), model.cfg and config.cpp, packed as .pbo.",
                limits: "The model is the editable kind. The game loads it from an unbinarized .pbo; for a release, pack it with the free tools of the game, which also sign it. Driving needs tuning.",
                links: &[("Model format", "https://community.bistudio.com/wiki/P3D_File_Format_-_MLOD"), ("Cars", "https://community.bistudio.com/wiki/Arma_3_Cars_Config_Guidlines")],
            },
            Self::DayZ => About {
                title: "DayZ",
                place: "The folder @name into the DayZ folder and on the server, started with -mod=@name",
                ending: "zip",
                car: "The car as a placeable object, with model, textures and config.",
                limits: "A car you can drive needs a skeleton, animations and physics made with the tools of the game. New looks and other engines for the cars of the game are made here.",
                links: &[("Vehicle mods", "https://stardz-team.github.io/DayZ-Modding-Wiki/en/08-tutorials/10-vehicle-mod"), ("Vehicle settings", "https://community.bistudio.com/wiki/DayZ:Vehicle_Configuration")],
            },
            Self::Cyberpunk => About {
                title: "Cyberpunk 2077",
                place: "The folder of the game; the places inside the .zip are right already",
                ending: "zip",
                car: "The car as .glb in parts, with the entry for the game, texts and a list of the next steps.",
                limits: "Finished .archive files need a free archive editor. Tweaks, scripts and console mods are ready for the game; players need the usual script loaders.",
                links: &[("Frameworks", "https://wiki.redmodding.org/cyberpunk-2077-modding/modding-know-how/frameworks"), ("A new car from A to Z", "https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/vehicles/boe6s-guide-new-car-from-a-to-z/create-base-files")],
            },
        }
    }

    /// A converted car as a mod
    pub fn car(self, car: &Car, info: &Info) -> Result<Made> {
        info.check()?;
        if let Some(d) = &car.drive {
            d.check()?;
        }
        let mut made = match self {
            Self::AssettoCorsa => ac::car(car, info)?,
            Self::AcRally => return err("Assetto Corsa Rally takes liveries, but no new cars yet"),
            Self::AcEvo => {
                let mut made = ac::car(car, info)?;
                made.note("This is the car for Assetto Corsa. Open it in a car converter or the SDK of the game to get the one for EVO");
                made
            }
            Self::BeamNg => beam::car(car, info)?,
            Self::Truck => scs::car(car, info)?,
            Self::Minecraft => minecraft::car(car, info)?,
            Self::GarrysMod => gmod::car(car, info)?,
            Self::Arma => arma::car(car, info, false)?,
            Self::DayZ => arma::car(car, info, true)?,
            Self::Cyberpunk => cyber::car(car, info)?,
        };
        made.notes.splice(0..0, car.notes.iter().cloned());
        Ok(made)
    }

    /// The finished mod: ending and content
    pub fn pack(self, files: &Files, info: &Info) -> Result<(String, Vec<u8>)> {
        info.check()?;
        if files.is_empty() {
            return err("The mod has no files yet");
        }
        Ok(match self {
            Self::GarrysMod => ("gma".into(), gmod::gma(files, info)?),
            Self::AcEvo if !files.iter().any(|f| f.0.to_lowercase().ends_with(".kn5")) => ("kspkg".into(), ace::pack(files)?),
            Self::Arma | Self::DayZ => ("zip".into(), zip(&arma::packed(files, info)?)?),
            Self::Minecraft if files.iter().any(|f| f.0.contains("_bp/")) && files.iter().all(|f| f.0.contains("_bp/") || f.0.contains("_rp/")) => ("mcaddon".into(), zip(files)?),
            _ => (self.about().ending.replace("kspkg", "zip"), zip(files)?),
        })
    }
}

/// A plain ZIP in memory
pub fn zip(files: &Files) -> Result<Vec<u8>> {
    use std::io::Write;
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, data) in files {
        if name.len() > 65_000 || data.len() > u32::MAX as usize / 2 {
            return err(format!("{name} is too large for a ZIP"));
        }
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let mut packer = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        packer.write_all(data)?;
        let small = packer.finish()?;
        let (method, body) = if small.len() < data.len() { (8u16, &small) } else { (0, data) };
        let mut head = Vec::new();
        head.extend(20u16.to_le_bytes());
        head.extend(0x0800u16.to_le_bytes());
        head.extend(method.to_le_bytes());
        head.extend(0u16.to_le_bytes());
        head.extend(0x5A21u16.to_le_bytes());
        for v in [crc.sum(), body.len() as u32, data.len() as u32] {
            head.extend(v.to_le_bytes());
        }
        head.extend((name.len() as u16).to_le_bytes());
        head.extend(0u16.to_le_bytes());
        let at = out.len() as u32;
        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(name.as_bytes());
        out.extend(body);
        list.extend(b"PK\x01\x02");
        list.extend(20u16.to_le_bytes());
        list.extend(&head);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (at, size, count) = (out.len() as u32, list.len() as u32, u16::try_from(files.len()).map_err(|_| crate::Error("Too many files for a ZIP".into()))?);
    out.extend(list);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0; 2]);
    Ok(out)
}

pub(crate) fn has_alpha(image: &Image) -> bool {
    image.rgba.iter().skip(3).step_by(4).any(|a| *a != 255)
}

/// Bytes of all sizes of a picture, packed: 71 is DXT1, 77 DXT5, 80 BC4
pub(crate) fn levels(image: &Image, format: u32) -> Result<(u32, Vec<Vec<u8>>)> {
    let made = texture_write::encode(image, format, true)?;
    let block = if matches!(format, 71 | 80) { 8 } else { 16 };
    let (mut at, mut out) = (0, Vec::new());
    for m in 0..made.mips {
        let size = ((image.width >> m).max(1).div_ceil(4) * (image.height >> m).max(1).div_ceil(4)) as usize * block;
        out.push(made.data[at..at + size].to_vec());
        at += size;
    }
    Ok((made.mips, out))
}

/// A DDS with the old head, which every game reads
pub fn dds(image: &Image, format: u32) -> Result<Vec<u8>> {
    let (mips, data) = levels(image, format)?;
    let code: &[u8; 4] = match format { 71 => b"DXT1", 77 => b"DXT5", 80 => b"ATI1", _ => return err("This form of texture has no old head") };
    let mut out = b"DDS ".to_vec();
    let mut head = vec![124, 0x000A_1007, image.height, image.width, data[0].len() as u32, 0, mips];
    head.extend([0; 11]);
    head.extend([32, 4, u32::from_le_bytes(*code), 0, 0, 0, 0, 0]);
    head.extend([0x0040_1008, 0, 0, 0, 0]);
    head.iter().for_each(|v| out.extend(v.to_le_bytes()));
    data.iter().for_each(|d| out.extend(d));
    Ok(out)
}

/// A picture as DDS, with transparency only where it has some
pub fn dds_of(image: &Image) -> Result<Vec<u8>> {
    dds(image, if has_alpha(image) { 77 } else { 71 })
}

pub(crate) fn plain(color: [u8; 4], size: u32) -> Image {
    Image { width: size, height: size, rgba: color.repeat((size * size) as usize) }
}

/// Sizes of a car and how it drives. What the user did not set is guessed from the size.
pub struct Guess {
    pub drive: drive::Drive,
    pub length: f32,
    pub width: f32,
    pub height: f32,
    pub wheelbase: f32,
    pub track_front: f32,
    pub track_rear: f32,
    pub radius: f32,
    pub tire_width: f32,
}

/// Weight of a car of this size
pub fn weight(car: &Car) -> f32 {
    let size = car.high - car.low;
    (size.x * size.y * size.z * 135.0).clamp(600.0, 3500.0).round()
}

pub fn guess(car: &Car) -> Guess {
    let size = car.high - car.low;
    let tire = car.pieces.iter().filter(|p| p.part == "wheel" && p.wheel == 1).map(|p| crate::car::bounds(p.geometry.positions.iter())).map(|b| b.1.x - b.0.x).fold(0.0, f32::max);
    let p = &car.places;
    Guess {
        drive: car.drive.clone().unwrap_or_else(|| drive::Drive { mass: weight(car), ..drive::Drive::default() }),
        length: size.z,
        width: size.x,
        height: size.y,
        wheelbase: car.wheelbase(),
        track_front: (p[1].x - p[0].x).abs(),
        track_rear: (p[3].x - p[2].x).abs(),
        radius: car.radius,
        tire_width: if tire > 0.1 { tire.min(0.4) } else { 0.22 },
    }
}

/// Reads simple files field by field.
pub(crate) struct Read<'a> {
    pub data: &'a [u8],
    pub at: usize,
}

impl<'a> Read<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.data.len());
        let Some(end) = end else { return err("The file ends too early. It is damaged") };
        let out = &self.data[self.at..end];
        self.at = end;
        Ok(out)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }
    /// Text with its length before it
    pub fn text(&mut self) -> Result<String> {
        let n = self.u32()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    /// Text up to a zero
    pub fn line(&mut self) -> Result<String> {
        let n = self.data[self.at..].iter().position(|b| *b == 0).ok_or_else(|| crate::Error("The file ends too early. It is damaged".into()))?;
        let out = String::from_utf8_lossy(&self.data[self.at..self.at + n]).into_owned();
        self.at += n + 1;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_game_gets_physics_damage_sound_and_lights() {
        let mut car = crate::car::tests::sample();
        car.drive = Some(drive::Drive { mass: 1234.0, redline: 8123.0, gears: vec![3.0, 2.0, 1.25], front: 0.4, dents: 2.0, lights: drive::Lights { neon: Some([10, 200, 250]), ..Default::default() }, ..Default::default() });
        let info = Info { id: "box_car".into(), ..Info::default() };
        for (game, wanted) in [
            (Game::AssettoCorsa, &["TOTALMASS=1309", "LIMITER=8123", "TYPE=AWD", "COUNT=3", "LIGHT_EXTRA_2", "[FLAME_1]", "RPM_DAMAGE_K=1"][..]),
            (Game::BeamNg, &["\"maxRPM\": 8123", "centerdiff", "isExhaust", "soundConfigExhaust", "POINTLIGHT", "maxOverRevDamage"]),
            (Game::GarrysMod, &["\"massoverride\"\t\"1234\"", "PhysicsCollide", "ChangePitch", "smokesprites", "DynamicLight", "ProjectedTexture"]),
            (Game::Arma, &["redRpm = 8123", "class HitEngine", "class Exhausts", "sound\\engine", "lights.sqf", "all_limited", "armor = 16;"]),
            (Game::Minecraft, &["engine.wav", "query.ground_speed", "\"max\": 20", "exhaust_l"]),
            (Game::Cyberpunk, &["total_mass: 1234", "maxEngineRPM: 8123", "gear_3"]),
        ] {
            let made = game.car(&car, &info).unwrap();
            let all: String = made.files.iter().filter(|f| f.1.len() < 400_000).map(|f| format!("{}\n{}", f.0, String::from_utf8_lossy(&f.1))).collect();
            for w in wanted {
                assert!(all.contains(w), "{game:?}: {w}");
            }
            for (name, data) in made.files.iter().filter(|f| f.0.ends_with(".json")) {
                assert!(serde_json::from_slice::<serde_json::Value>(data).is_ok(), "{name}");
            }
            let problems: Vec<_> = check::check(game, &made.files).into_iter().filter(|p| p.error).map(|p| p.title).collect();
            assert!(problems.is_empty(), "{game:?} {problems:?}");
            if game != Game::Cyberpunk {
                // Braces of configs and scripts
                for (name, data) in made.files.iter().filter(|f| [".cpp", ".lua", ".cfg", ".sqf"].iter().any(|e| f.0.ends_with(e)) || f.0.starts_with("scripts/")) {
                    let t = String::from_utf8_lossy(data);
                    assert_eq!(t.matches('{').count(), t.matches('}').count(), "{name}");
                }
            }
        }
    }

    use super::*;

    #[test]
    fn every_game_takes_the_car() {
        let car = crate::car::tests::sample();
        let info = Info { id: "test_car".into(), title: "Test Car".into(), author: "Me".into(), ..Info::default() };
        for game in Game::ALL {
            if game == Game::AcRally {
                assert!(game.car(&car, &info).is_err());
                continue;
            }
            let made = game.car(&car, &info).unwrap_or_else(|e| panic!("{game:?}: {e}"));
            let errors: Vec<_> = check::check(game, &made.files).into_iter().filter(|p| p.error).collect();
            assert!(errors.is_empty(), "{game:?}: {errors:#?}");
            let mut names: Vec<&String> = made.files.iter().map(|f| &f.0).collect();
            names.sort();
            assert!(names.windows(2).all(|w| w[0] != w[1]), "{game:?} {names:?}");
            let (ending, data) = game.pack(&made.files, &info).unwrap();
            assert!(data.len() > 1000 && !ending.is_empty());
            if ending == "zip" {
                let path = std::env::temp_dir().join(format!("torqsmith-{}-{game:?}.zip", std::process::id()));
                std::fs::write(&path, &data).unwrap();
                let zip = crate::zip::Archive::open(&path).unwrap();
                assert!(zip.entries.len() >= 2, "{game:?}");
                std::fs::remove_file(path).unwrap();
            }
        }
        assert!(Info { id: "My Car".into(), ..Info::default() }.check().is_err());
    }

    #[test]
    fn templates_have_no_errors() {
        let info = Info { id: "test_mod".into(), title: "Test".into(), ..Info::default() };
        for game in Game::ALL {
            for t in templates::of(game) {
                let made = (t.make)(&info).unwrap_or_else(|e| panic!("{}: {e}", t.title));
                let errors: Vec<_> = check::check(game, &made.files).into_iter().filter(|p| p.error).collect();
                assert!(errors.is_empty() && !made.files.is_empty(), "{game:?} {}: {errors:#?}", t.title);
            }
        }
    }
}
