//! Resources for FiveM: `fxmanifest.lua`, the models in `stream` and the data files in `data`; and the script that paints a car.

use crate::{Result, err};

/// How the game is told about a data file, by the name of the file
const DATA: &[(&str, &str)] = &[
    ("handling", "HANDLING_FILE"),
    ("vehiclelayouts", "VEHICLE_LAYOUTS_FILE"),
    ("vehicles", "VEHICLE_METADATA_FILE"),
    ("carcols", "CARCOLS_FILE"),
    ("carvariations", "VEHICLE_VARIATION_FILE"),
    ("contentunlocks", "CONTENT_UNLOCKING_META_FILE"),
    ("dlctext", ""),
    ("weaponcomponents", "WEAPONCOMPONENTSINFO_FILE"),
    ("weaponarchetypes", "WEAPON_METADATA_FILE"),
    ("weaponanimations", "WEAPON_ANIMATIONS_FILE"),
    ("pedpersonality", "PED_PERSONALITY_FILE"),
    ("weapons", "WEAPONINFO_FILE"),
    ("weapon", "WEAPONINFO_FILE"),
    ("peds", "PED_METADATA_FILE"),
];
/// Files the game streams
pub const STREAMED: [&str; 11] = ["yft", "ytd", "ydr", "ydd", "ytyp", "ymap", "ybn", "ycd", "ynv", "ypt", "ymt"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resource {
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: String,
    /// File names with their data; the end decides where each goes.
    pub files: Vec<(String, Vec<u8>)>,
    /// Name, whether it runs on the server, and text
    pub scripts: Vec<(String, bool, String)>,
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 60 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn quoted(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\").replace('\'', "\\'")
}

/// The kind of a data file, `None` when it is not known
pub fn data_kind(file: &str) -> Option<&'static str> {
    let stem = file.to_lowercase();
    DATA.iter().find(|d| stem.contains(d.0)).map(|d| d.1).filter(|d| !d.is_empty())
}

impl Resource {
    /// All files of the resource with their paths in it
    pub fn build(&self) -> Result<Vec<(String, Vec<u8>)>> {
        if !valid_name(&self.name) {
            return err("The name of a resource has letters, digits, - and _ only");
        }
        if self.files.is_empty() && self.scripts.is_empty() {
            return err("There is nothing in the resource yet");
        }
        let mut manifest = String::from("fx_version 'cerulean'\ngame 'gta5'\n\n");
        for (key, value) in [("author", &self.author), ("description", &self.description), ("version", &self.version)] {
            if !value.is_empty() {
                manifest += &format!("{key} '{}'\n", quoted(value));
            }
        }
        let (mut out, mut files, mut kinds): (Vec<(String, Vec<u8>)>, Vec<String>, String) = Default::default();
        for (name, data) in &self.files {
            let end = name.rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase());
            let safe = !name.is_empty() && !name.contains(['/', '\\', ':', '\'', '"']) && !name.starts_with('.');
            if !safe {
                return err(format!("\"{name}\" is no name for a file"));
            }
            let path = if STREAMED.contains(&end.as_str()) { format!("stream/{name}") } else { format!("data/{name}") };
            if out.iter().any(|o| o.0.eq_ignore_ascii_case(&path)) {
                return err(format!("{name} is there twice"));
            }
            if end == "ytyp" {
                kinds += &format!("data_file 'DLC_ITYP_REQUEST' '{path}'\n");
            } else if path.starts_with("data/") {
                files.push(path.clone());
                if let Some(kind) = data_kind(name) {
                    kinds += &format!("data_file '{kind}' '{path}'\n");
                }
            }
            out.push((path, data.clone()));
        }
        if !files.is_empty() {
            manifest += &format!("\nfiles {{\n{}}}\n", files.iter().map(|f| format!("    '{f}',\n")).collect::<String>());
        }
        if !kinds.is_empty() {
            manifest += &format!("\n{kinds}");
        }
        for (server, key) in [(false, "client_scripts"), (true, "server_scripts")] {
            let of: Vec<_> = self.scripts.iter().filter(|s| s.1 == server).collect();
            if of.is_empty() {
                continue;
            }
            manifest += &format!("\n{key} {{\n");
            for (name, _, text) in of {
                let path = format!("{}.lua", name.trim_end_matches(".lua"));
                if !valid_name(path.trim_end_matches(".lua")) || path == "fxmanifest.lua" || out.iter().any(|o| o.0.eq_ignore_ascii_case(&path)) {
                    return err(format!("\"{name}\" is taken or is no name for a script"));
                }
                manifest += &format!("    '{path}',\n");
                out.push((path, text.clone().into_bytes()));
            }
            manifest += "}\n";
        }
        out.insert(0, ("fxmanifest.lua".into(), manifest.into_bytes()));
        Ok(out)
    }
}

/// Finishes the game knows for its paint
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaintKind {
    Normal,
    Metallic,
    Pearl,
    Matte,
    Metal,
    Chrome,
}

/// How a car looks in the game, as far as a script can set it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub first: Option<([u8; 3], PaintKind)>,
    pub second: Option<([u8; 3], PaintKind)>,
    pub rims: Option<[u8; 3]>,
    pub trim: Option<[u8; 3]>,
    pub dashboard: Option<[u8; 3]>,
    pub headlights: Option<[u8; 3]>,
    /// 0 none, 1 black, 2 dark smoke, 3 light smoke
    pub windows: Option<u8>,
    /// Light under the car, and whether it goes through all colors
    pub neon: Option<([u8; 3], bool)>,
    pub plate: Option<String>,
}

/// Some colors of the game with their numbers, close to how they look. For parts that take a number only.
const COLORS: &[(u8, [u8; 3])] = &[
    (0, [13, 17, 22]), (1, [28, 29, 33]), (3, [69, 75, 79]), (4, [153, 157, 160]), (5, [194, 196, 198]), (27, [192, 14, 26]), (35, [73, 17, 29]), (38, [247, 134, 22]), (53, [21, 92, 45]), (55, [102, 184, 31]), (64, [71, 87, 143]), (70, [11, 156, 241]), (88, [255, 207, 32]), (92, [152, 210, 35]), (96, [34, 27, 25]),
    (99, [172, 153, 117]), (107, [223, 213, 178]), (111, [255, 255, 246]), (112, [234, 234, 234]), (135, [242, 31, 153]), (145, [98, 18, 118]),
];

/// The number of the color that comes nearest
pub fn nearest(color: [u8; 3]) -> u8 {
    let far = |c: [u8; 3]| (0..3).map(|i| (i32::from(c[i]) - i32::from(color[i])).pow(2)).sum::<i32>();
    COLORS.iter().min_by_key(|c| far(c.1)).expect("has some").0
}

/// A script that gives every car of a model its look when a player gets in, and on /paintjob
pub fn paint_script(model: &str, look: &Look) -> String {
    let mut lines = String::new();
    let mut add = |line: String| lines += &format!("    {line}\n");
    let rgb = |c: [u8; 3]| format!("{}, {}, {}", c[0], c[1], c[2]);
    let kind = |k: PaintKind| k as u8;
    add("SetVehicleModKit(vehicle, 0)".into());
    if let Some((color, k)) = look.first {
        add(format!("SetVehicleModColor_1(vehicle, {}, 0, 0)", kind(k)));
        add(format!("SetVehicleCustomPrimaryColour(vehicle, {})", rgb(color)));
    }
    if let Some((color, k)) = look.second {
        add(format!("SetVehicleModColor_2(vehicle, {}, 0)", kind(k)));
        add(format!("SetVehicleCustomSecondaryColour(vehicle, {})", rgb(color)));
    }
    if let Some(color) = look.rims {
        add("local pearl = GetVehicleExtraColours(vehicle)".into());
        add(format!("SetVehicleExtraColours(vehicle, pearl, {})", nearest(color)));
    }
    if let Some(color) = look.trim {
        add(format!("SetVehicleInteriorColour(vehicle, {})", nearest(color)));
    }
    if let Some(color) = look.dashboard {
        add(format!("SetVehicleDashboardColour(vehicle, {})", nearest(color)));
    }
    if let Some(color) = look.headlights {
        add("ToggleVehicleMod(vehicle, 22, true)".into());
        add(format!("SetVehicleXenonLightsCustomColor(vehicle, {})", rgb(color)));
    }
    if let Some((color, _)) = look.neon {
        add("for side = 0, 3 do SetVehicleNeonLightEnabled(vehicle, side, true) end".into());
        add(format!("SetVehicleNeonLightsColour(vehicle, {})", rgb(color)));
    }
    if let Some(tint) = look.windows {
        add(format!("SetVehicleWindowTint(vehicle, {tint})"));
    }
    if let Some(plate) = &look.plate {
        let plate: String = plate.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ').take(8).collect();
        add(format!("SetVehicleNumberPlateText(vehicle, '{}')", plate.to_uppercase()));
    }
    let mut out = format!(
        "-- Look of {model}. Rims, trim and dashboard take the nearest color of the game.\n\nlocal model = GetHashKey('{}')\nlocal painted = {{}}\n\nlocal function paint(vehicle)\n{lines}end\n\nCreateThread(function()\n    while true do\n        local vehicle = GetVehiclePedIsIn(PlayerPedId(), false)\n        if vehicle ~= 0 and not painted[vehicle] and GetEntityModel(vehicle) == model then\n            painted[vehicle] = true\n            paint(vehicle)\n        end\n        Wait(500)\n    end\nend)\n\nRegisterCommand('paintjob', function()\n    local vehicle = GetVehiclePedIsIn(PlayerPedId(), false)\n    if vehicle ~= 0 and GetEntityModel(vehicle) == model then\n        paint(vehicle)\n    end\nend, false)\n",
        quoted(model)
    );
    if look.neon.is_some_and(|n| n.1) {
        out += &format!("\n-- The light under the car goes through all colors.\nCreateThread(function()\n    while true do\n        local wait, vehicle = 500, GetVehiclePedIsIn(PlayerPedId(), false)\n        if vehicle ~= 0 and GetEntityModel(vehicle) == GetHashKey('{}') then\n            local t = GetGameTimer() / 1000\n            local function part(shift) return math.floor(127 + 127 * math.sin(t + shift)) end\n            SetVehicleNeonLightsColour(vehicle, part(0), part(2.1), part(4.2))\n            wait = 50\n        end\n        Wait(wait)\n    end\nend)\n", quoted(model));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resource_tells_the_game_about_its_files() {
        let file = |n: &str| (n.to_owned(), vec![1u8]);
        let r = Resource { name: "cars".into(), author: "It's me".into(), files: vec![file("a.yft"), file("a.ytd"), file("handling.meta"), file("vehiclelayouts.meta"), file("p.ytyp"), file("readme.txt")], scripts: vec![("paint".into(), false, "x".into())], ..Resource::default() };
        let made = r.build().unwrap();
        let manifest = String::from_utf8(made[0].1.clone()).unwrap();
        for part in ["author 'It\\'s me'", "data_file 'HANDLING_FILE' 'data/handling.meta'", "'VEHICLE_LAYOUTS_FILE' 'data/vehiclelayouts.meta'", "'DLC_ITYP_REQUEST' 'stream/p.ytyp'", "client_scripts {\n    'paint.lua'", "'data/readme.txt'"] {
            assert!(manifest.contains(part), "{part}\n{manifest}");
        }
        assert!(!manifest.contains("stream/a.yft") && made.iter().any(|f| f.0 == "stream/a.yft"));
        assert!(Resource { files: vec![file("../a.yft")], ..r.clone() }.build().is_err());
        assert!(Resource { files: vec![file("a.yft"), file("A.yft")], ..r }.build().is_err());
    }

    #[test]
    fn a_look_becomes_a_script() {
        let look = Look { first: Some(([1, 2, 3], PaintKind::Matte)), rims: Some([250, 200, 30]), plate: Some("ab-12'34 567".into()), neon: Some(([9, 8, 7], true)), ..Look::default() };
        let text = paint_script("mycar", &look);
        assert!(text.contains("SetVehicleModColor_1(vehicle, 3, 0, 0)") && text.contains("Colour(vehicle, 1, 2, 3)") && text.contains("pearl, 88)") && text.contains("'AB1234 5'") && text.contains("LightsColour(vehicle, 9, 8, 7)") && text.contains("part(2.1)"), "{text}");
        assert!(!text.contains("Secondary"));
    }
}
