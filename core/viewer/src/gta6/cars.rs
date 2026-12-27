//! Cars from outside the game on cars of GTA VI, and the parts of a vehicle: what the Part Editor changes and Auto Car
//! does on its own. After Vehicles.cs and PartProject.cs of Vice City Studio.

use crate::journal;
use super::{
    engine::{self, Gta, Runner},
    last_name, mods,
    vehicle_page::{self, Vehicle},
};
use crate::kit;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use torqsmith_formats::{
    glam::{EulerRot, Mat4, Quat, Vec3},
    zip_write,
};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

/// Name of the file a mod keeps its parts in
pub const FILE: &str = "torqsmith-car.json";
pub const FINISHES: [(&str, &str, &str, [u8; 3]); 21] = [
    ("paint", "Body paint", "#00", [191, 31, 26]),
    ("plastic", "Black plastic", "#07,09,0a", [23, 23, 23]),
    ("softtrim", "Soft plastic", "#2d,2c", [36, 36, 38]),
    ("metal", "Metal", "#5b,a6,27", [143, 145, 150]),
    ("chrome", "Chrome", "#0b,39,0c", [205, 209, 214]),
    ("darkmetal", "Dark metal", "#1f,18,10", [58, 59, 62]),
    ("enginemetal", "Engine metal", "#10,16,98", [124, 126, 130]),
    ("enginepaint", "Engine paint", "#a7", [30, 31, 34]),
    ("rubber", "Rubber", "#1e,09,07", [13, 13, 13]),
    ("leather", "Leather", "#2d,b6", [30, 29, 28]),
    ("fabric", "Fabric", "#25", [28, 28, 30]),
    ("carpet", "Carpet", "#25,50", [22, 22, 23]),
    ("trimleather", "Leather in the trim color", "#2e,2f,30,37,2d", [140, 117, 88]),
    ("trimcarpet", "Carpet in the trim color", "#31,32,33,34,2d", [110, 92, 70]),
    ("copper", "Copper", "#1d", [138, 86, 56]),
    ("cabin", "Leather in the car's own color", "#2f", [140, 117, 88]),
    ("lamp:clear", "Lamp glass, clear", "lamp:clear", [191, 204, 217]),
    ("lamp:amber", "Lamp glass, amber", "lamp:amber", [242, 102, 8]),
    ("lamp:red", "Lamp glass, red", "lamp:red", [166, 5, 5]),
    ("livery", "Its own picture", "livery", [200, 200, 200]),
    ("gauges", "Working gauges", "gauges", [40, 60, 70]),
];

pub fn finish_name(value: &str) -> &str {
    FINISHES.iter().find(|f| f.2 == value || f.0 == value).map_or(value, |f| f.1)
}

/// Move, turn in degrees and size about the middle of a part
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Pose {
    pub shift: [f32; 3],
    pub turn: [f32; 3],
    pub size: [f32; 3],
}
impl Default for Pose {
    fn default() -> Self {
        Self { shift: [0.0; 3], turn: [0.0; 3], size: [1.0; 3] }
    }
}
impl Pose {
    pub fn matrix(&self, middle: Vec3) -> Mat4 {
        let [x, y, z] = self.turn.map(f32::to_radians);
        Mat4::from_translation(middle + Vec3::from(self.shift)) * Mat4::from_quat(Quat::from_euler(EulerRot::YXZ, y, x, z)) * Mat4::from_scale(Vec3::from(self.size)) * Mat4::from_translation(-middle)
    }
    /// The same on the other side of the car
    pub fn mirrored(&self) -> Self {
        let ([x, y, z], [a, b, c]) = (self.shift, self.turn);
        Self { shift: [-x, y, z], turn: [a, -b, -c], size: self.size }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Source {
    /// A file, or an entry of the game
    pub from: String,
    pub pieces: Vec<String>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    /// A piece of the vehicle is named by it, a new part hangs on it.
    pub bone: String,
    pub label: String,
    /// None: a piece the vehicle has
    pub source: Option<Source>,
    pub hidden: bool,
    pub pose: Pose,
    pub finish: Option<String>,
    /// Belongs to a whole new body
    pub whole: bool,
    /// Not a piece but the place a lamp shines from
    pub lamp: bool,
    pub middle: [f32; 3],
    /// Where a new part was put first
    pub fit: [f32; 16],
}

impl Part {
    fn fit(&self) -> Mat4 {
        if self.fit == [0.0; 16] { Mat4::IDENTITY } else { Mat4::from_cols_array(&self.fit) }
    }
    pub fn place(&self) -> Mat4 {
        self.pose.matrix(Vec3::from(self.middle)) * self.fit()
    }
    pub fn changed(&self) -> bool {
        self.source.is_some() || self.hidden || self.pose != Pose::default()
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub vehicle: Vehicle,
    pub parts: Vec<Part>,
    pub seats: f32,
    /// The paint of new parts stays clean and of one color.
    pub clean: bool,
    /// Texture a converted car's own picture goes into, and its store
    pub picture: Option<(String, String)>,
    /// Files the last save wrote
    pub files: Vec<String>,
}

pub fn friendly(bone: &str) -> String {
    let words = [
        ("lf", "front left"), ("rf", "front right"), ("lr", "rear left"), ("rr", "rear right"), ("l", "left"), ("r", "right"), ("f", "front"), ("dside", "driver side"), ("pside", "passenger side"), ("bonnet", "hood"), ("boot", "trunk"), ("bodyshell", "body shell"), ("hi", "high beam"),
        ("taillight", "tail light"), ("brakelight", "brake light"), ("reversinglight", "reversing light"), ("platelight", "plate light"), ("steeringwheel", "steering wheel"), ("int", "interior"), ("ext", "exterior"),
    ];
    match bone {
        "plate_r" => return "Rear license plate".into(),
        "plate_f" => return "Front license plate".into(),
        _ => {}
    }
    let text: Vec<&str> = bone.split('_').filter(|w| !w.is_empty()).map(|w| words.iter().find(|x| x.0 == w).map_or(w, |x| x.1)).collect();
    let text = text.join(" ");
    let mut letters = text.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

pub const GROUPS: [&str; 7] = ["Bodywork", "Exhaust and engine", "Lights", "Glass", "Interior", "Suspension and joints", "Places of lamps"];

pub fn group(part: &Part) -> usize {
    if part.lamp {
        return 6;
    }
    let b = part.bone.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| b.contains(w));
    if has(&["deform_", "lookat", "_target", "spacer_", "suspension", "sus_", "hub_", "strut", "shock", "drive_shaft", "driveshaft", "axle", "caliper", "wheel_", "wheel ", "link_", "steer_", "pushrod", "archliner"]) {
        5
    } else if has(&["exhaust", "engine", "turbo", "manifold", "intake", "fuel"]) {
        1
    } else if has(&["light", "indicator", "lamp"]) {
        2
    } else if has(&["window", "windscreen", "glass"]) {
        3
    } else if has(&["seat", "steering", "dash", "pedal", "gear", "interior", "needle", "speedo", "belt", "visor", "radio", "vent", "knob", "button", "carpet", "doorcard", "dials"]) {
        4
    } else {
        0
    }
}

/// Kind of a lamp by its bone, and whether a converted car brings its own of it
pub fn lamp_kind(bone: &str) -> (&'static str, bool) {
    let kinds = [
        ("headlight_hi", "highbeam", true), ("headlight", "headlight", true), ("drlight", "drlight", true), ("foglight", "foglight", true), ("indicator", "indicator", true), ("marker", "marker", true), ("taillight", "taillight", true), ("brakelight", "brakelight", true),
        ("reversinglight", "reversinglight", true), ("platelight", "platelight", false), ("exhaust", "exhaust", true), ("plate_", "plate", false), ("overheat", "overheat", false), ("neon", "neon", false), ("bootlight", "boot", false),
    ];
    let b = bone.to_lowercase();
    kinds.iter().find(|k| b.starts_with(k.0)).map_or(("other", false), |k| (k.1, k.2))
}

/// The same part on the other side
pub fn other_side(bone: &str) -> Option<String> {
    let pairs = [("l", "r"), ("lf", "rf"), ("lr", "rr"), ("lm", "rm"), ("dside", "pside")];
    let mut words: Vec<&str> = bone.split('_').collect();
    for word in words.iter_mut().skip(1) {
        if let Some(p) = pairs.iter().find_map(|p| if *word == p.0 { Some(p.1) } else if *word == p.1 { Some(p.0) } else { None }) {
            *word = p;
            return Some(words.join("_"));
        }
    }
    None
}

fn flat(m: Mat4) -> Value {
    json!(m.to_cols_array())
}

impl Project {
    pub fn converted(&self) -> bool {
        self.parts.iter().any(|p| p.whole && !p.hidden)
    }

    fn models(&self) -> Vec<&String> {
        [&self.vehicle.high, &self.vehicle.medium, &self.vehicle.low].into_iter().flatten().collect()
    }

    /// The plan for part-build
    pub fn plan(&self, folder: &Path) -> Value {
        let mut edits: BTreeMap<&str, Value> = BTreeMap::new();
        let stock = |p: &&Part| p.source.is_none() && !p.lamp;
        let covered = |bone: &str| self.parts.iter().any(|p| p.source.is_some() && !p.hidden && p.bone == bone);
        let gone: Vec<&str> = self.parts.iter().filter(stock).filter(|p| p.hidden && !covered(&p.bone)).map(|p| p.bone.as_str()).collect();
        for p in self.parts.iter().filter(stock).filter(|p| p.changed() && !(p.hidden && !covered(&p.bone))) {
            let e = edits.entry(&p.bone).or_insert_with(|| json!({ "bones": [p.bone] }));
            if p.hidden { e["remove"] = json!(true) } else { e["matrix"] = flat(p.place()) }
        }
        let mut livery = false;
        for p in self.parts.iter().filter(|p| !p.hidden) {
            let Some(source) = &p.source else { continue };
            livery |= p.finish.as_deref() == Some("livery");
            let mut add = json!({ "from": source.from, "fromBones": source.pieces, "matrix": flat(p.place()), "bone": p.bone });
            match &p.finish {
                Some(look) => add["look"] = json!(look),
                None => add["ownLook"] = json!(true),
            }
            if p.whole {
                add["whole"] = json!(true);
            }
            let e = edits.entry(&p.bone).or_insert_with(|| json!({ "bones": [p.bone] }));
            match e["add"].as_array_mut() {
                Some(list) => list.push(add),
                None => e["add"] = json!([add]),
            }
        }
        let mut all: Vec<Value> = edits.into_values().collect();
        if !gone.is_empty() {
            all.insert(0, json!({ "bones": gone, "remove": true }));
        }
        let lights: Vec<Value> = self.parts.iter().filter(|p| p.lamp && p.changed()).map(|p| if p.hidden { json!({ "bone": p.bone, "off": true }) } else { json!({ "bone": p.bone, "matrix": flat(p.place()) }) }).collect();
        let empty = if self.converted() { self.vehicle.parts.clone() } else { Vec::new() };
        let mut plan = json!({ "models": [{ "entries": self.models(), "edits": all, "lights": lights }], "empty": empty, "clean": self.clean, "seats": self.seats, "leaveOut": true });
        if let Some((texture, store)) = self.picture.as_ref().filter(|_| livery) {
            plan["livery"] = json!({ "texture": texture, "size": 2048, "textureOut": picture_file(folder, store, texture) });
        }
        plan
    }

    /// Puts a converted car on: the vehicle keeps its wheels and what holds them.
    pub fn put(&mut self, split: &Split) {
        self.parts.retain(|p| p.source.is_none());
        let bones: Vec<String> = self.parts.iter().filter(|p| !p.lamp).map(|p| p.bone.clone()).collect();
        let body = ["bodyshell", "chassis", "body"].into_iter().find(|b| bones.iter().any(|x| x == b)).unwrap_or("bodyshell").to_owned();
        let starts = |names: &[&str]| names.iter().find_map(|n| bones.iter().filter(|b| b.starts_with(n)).min_by_key(|b| b.len())).cloned();
        for p in &mut self.parts {
            p.pose = Pose::default();
            let b = &p.bone;
            let keep = p.lamp || group(p) == 5 && !b.starts_with("deform") && !b.contains("liner") && !b.starts_with("strut_female") && !b.starts_with("strut_male");
            p.hidden = !keep;
        }
        // The car as it is sold, and stock parts for which a mod left nothing
        let own: Vec<&str> = split.parts.iter().filter(|p| p.upgrade.is_none()).filter_map(|p| p.unit.as_deref()).collect();
        let fits = |n: i64| split.upgrades.iter().any(|u| u.n == n && u.original && u.kind != "kit" && u.kind != "body" && !own.contains(&u.kind.as_str()) && u.takes.iter().all(|t| !own.contains(&t.as_str())));
        for part in split.parts.iter().filter(|p| p.upgrade.is_none_or(fits)) {
            let on = part.on.clone().unwrap_or_else(|| body.clone());
            let look = match part.finish.as_str() {
                "glass" => {
                    let words: Vec<&str> = on.split('_').collect();
                    let window = match words[..] {
                        ["door", "dside", "f", ..] => "window_lf",
                        ["door", "dside", "r", ..] => "window_lr",
                        ["door", "pside", "f", ..] => "window_rf",
                        ["door", "pside", "r", ..] => "window_rr",
                        _ => "windscreen",
                    };
                    starts(&[window, "windscreen", "window"]).unwrap_or_else(|| "#55".into())
                }
                f => FINISHES.iter().find(|x| x.0 == f).map_or("#07,09,0a", |x| x.2).into(),
            };
            let label = format!("{}, {}", if part.name.is_empty() { friendly(&on) } else { part.name.clone() }, finish_name(&part.finish).to_lowercase());
            self.parts.push(Part { bone: on, label, source: Some(Source { from: part.file.clone(), pieces: Vec::new() }), finish: Some(look), whole: true, ..Part::default() });
        }
        self.seats = split.seats;
        self.clean = true;
        self.place_lamps(&split.lights);
        if self.picture.is_none() && self.parts.iter().any(|p| p.finish.as_deref() == Some("livery")) {
            self.picture = Some(new_texture());
        }
    }

    /// Lamps shine from where the new car has them; those it does not have go out.
    fn place_lamps(&mut self, lights: &[Light]) {
        if lights.is_empty() {
            return;
        }
        let side = |x: f32| if x.abs() < 0.12 { 0 } else { x.signum() as i32 };
        let half = self.parts.iter().filter(|p| p.lamp).map(|p| p.middle[2].abs()).fold(1.0, f32::max);
        let end = |z: f32| if z.abs() < half * 0.3 { 0 } else { z.signum() as i32 };
        let mut used = vec![false; lights.len()];
        for p in self.parts.iter_mut().filter(|p| p.lamp) {
            let (kind, outside) = lamp_kind(&p.bone);
            if !outside {
                continue;
            }
            let at = Vec3::from(p.middle);
            // A high beam shines from the head light, and a brake light from the tail light, when the car has no other.
            let instead: &[&str] = match kind {
                "highbeam" | "drlight" => &["headlight"],
                "brakelight" => &["taillight"],
                "taillight" => &["brakelight"],
                "reversinglight" => &["reverselight", "taillight"],
                "indicator" => &["marker"],
                _ => &[],
            };
            let find = |k: &str, again: bool| {
                let fits = |(i, l): &(usize, &Light)| l.kind == k && (again || !used[*i]) && (kind == "exhaust" || side(l.at[0]) == side(at.x) && end(l.at[2]) == end(at.z));
                lights.iter().enumerate().filter(fits).min_by(|a, b| Vec3::from(a.1.at).distance(at).total_cmp(&Vec3::from(b.1.at).distance(at))).map(|f| f.0)
            };
            let own = find(kind, false);
            let found = own.or_else(|| (side(at.x) != 0).then(|| instead.iter().find_map(|k| find(k, true))).flatten());
            match found {
                Some(i) => {
                    used[i] |= own.is_some();
                    p.pose.shift = (Vec3::from(lights[i].at) - at).to_array();
                }
                None if kind == "exhaust" && !lights.iter().any(|l| l.kind == "exhaust") => {}
                None => p.hidden = true,
            }
        }
    }
}

/// A key no texture of the game has, and the store it belongs into
pub fn new_texture() -> (String, String) {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let random = RandomState::new().build_hasher().finish() & 0xFF_FFFF_FFFF;
    let key = format!("564353{random:010x}");
    (key, format!("data/ttdb/vehicles/ttdb_vehicles_loose_{}_1.ttpf", random % 2))
}

pub fn picture_file(folder: &Path, store: &str, texture: &str) -> PathBuf {
    folder.join(store).join(format!("{texture}.new.png"))
}

// ---------------------------------------------------------------- converting

#[derive(Clone, Deserialize, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Donor {
    pub name: String,
    pub off: f32,
    pub other_doors: bool,
}

#[derive(Clone, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Material {
    pub name: String,
    pub triangles: usize,
    pub finish: String,
    pub guess: String,
    pub wheel: bool,
    pub colour: Option<Vec<f32>>,
}

#[derive(Clone, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SplitPart {
    pub name: String,
    pub file: String,
    pub finish: String,
    pub on: Option<String>,
    pub unit: Option<String>,
    pub upgrade: Option<i64>,
}

#[derive(Clone, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Light {
    pub kind: String,
    pub at: [f32; 3],
}

#[derive(Clone, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Upgrade {
    pub n: i64,
    pub kind: String,
    pub takes: Vec<String>,
    pub original: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Split {
    pub parts: Vec<SplitPart>,
    pub lights: Vec<Light>,
    pub upgrades: Vec<Upgrade>,
    pub seats: f32,
    pub warnings: Vec<String>,
}

fn list<T: serde::de::DeserializeOwned>(v: &Value) -> Vec<T> {
    v.as_array().into_iter().flatten().filter_map(|x| serde_json::from_value(x.clone()).ok()).collect()
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Any car as a glTF the converter takes, and what was told of it
pub fn to_gltf(run: &Runner, path: &Path) -> Result<(PathBuf, Vec<String>), String> {
    let ends = |e: &str| kit::has_extension(path, e);
    if ["glb", "gltf", "obj"].iter().any(|e| ends(e)) {
        return Ok((path.into(), Vec::new()));
    }
    let name: String = path.file_stem().unwrap_or_default().to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let folder = Gta::now().work().join("parts/models");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let out = folder.join(format!("{name}.glb"));
    let target = path_text(&out);
    let fivem = if ends("yft") { Some(path.to_owned()) } else if path.is_dir() { engine::files_in(path).into_iter().find(|f| kit::has_extension(f, "yft") && !path_text(f).to_lowercase().ends_with("_hi.yft")) } else { None };
    if let Some(yft) = fivem {
        run.say("Reading the FiveM car");
        run.core(&["fivem-car", &path_text(&yft), "--out", &target])?;
        return Ok((out, vec![format!("{} is a car for FiveM", kit::file_name(&yft))]));
    }
    let zip = if path.is_dir() {
        // Cars of Forza are read as archives; an unpacked one is packed first.
        run.say("Packing the folder");
        let files = engine::files_in(path);
        if !files.iter().any(|f| kit::has_extension(f, "carbin")) {
            return Err("No car was found in this folder. It needs a Forza car with its .carbin, or a FiveM car with its .yft.".into());
        }
        let read = |f: &PathBuf| Ok((path_text(f.strip_prefix(path).expect("below it")).replace('\\', "/"), std::fs::read(f)?));
        let all = files.iter().map(read).collect::<Result<Vec<_>, std::io::Error>>().map_err(|e| e.to_string())?;
        let zip = folder.join(format!("{name}.zip"));
        zip_write::create_from(&zip, all).map_err(|e| e.to_string())?;
        zip
    } else {
        path.to_owned()
    };
    run.say("Reading the car");
    match run.core(&["forza-car", &path_text(&zip), "--out", &target]) {
        Ok(told) => {
            let changed = told["forza"]["modified"].as_array().map_or(0, Vec::len);
            Ok((out, vec![format!("A car of Forza, with {changed} files changed by its mod")]))
        }
        Err(forza) => {
            // Packs for Need for Speed are archives too.
            let cars = run.core(&["nfs-cars", &path_text(&zip)]).map_err(|_| forza)?;
            let car = cars["cars"][0]["name"].as_str().or(cars["cars"][0].as_str()).ok_or("No car was found in this pack")?.to_owned();
            run.core(&["nfs-car", &path_text(&zip), &car, "--out", &target])?;
            Ok((out, vec![format!("{car}, from a pack for Need for Speed")]))
        }
    }
}

pub fn donors(run: &Runner, model: &Path) -> Result<Vec<Donor>, String> {
    run.say("Looking for the most similar car of the game");
    Ok(list(&run.core(&["car-donors", &path_text(model), "--game", &Gta::now().game])?["donors"]))
}

pub fn materials(run: &Runner, model: &Path, turns: u8) -> Result<Vec<Material>, String> {
    run.say("Reading the materials");
    let mut arguments = vec!["car-materials".to_owned(), path_text(model)];
    if turns > 0 {
        arguments.extend(["--yaw".into(), turns.to_string()]);
    }
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    Ok(list(&run.core(&words)?["materials"]))
}

pub fn split(run: &Runner, model: &Path, donor: &Vehicle, fit: &str, turns: u8, finishes: &BTreeMap<String, String>) -> Result<Split, String> {
    let entry = donor.high.as_ref().or(donor.medium.as_ref()).or(donor.low.as_ref()).ok_or("This vehicle has no model")?;
    let glb = path_text(&engine::model(run, entry)?);
    run.say(format!("Fitting the car onto {}", donor.name));
    let out = Gta::now().work().join("parts/cars").join(format!("{}-on-{}", kit::file_name(model), donor.name));
    let (model, out, turns, finishes) = (path_text(model), path_text(&out), turns.to_string(), serde_json::to_string(finishes).map_err(|e| e.to_string())?);
    let node = run.core(&["car-split", &model, "--game", &Gta::now().game, "--entry", entry, "--donor-glb", &glb, "--fit", fit, "--yaw", &turns, "--finishes", &finishes, "--out", &out])?;
    let warnings = node["fit"]["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str().map(str::to_owned)).collect();
    Ok(Split { parts: list(&node["parts"]), lights: list(&node["lights"]), upgrades: list(&node["forza"]["upgrades"]), seats: node["seats"]["down"].as_f64().unwrap_or(0.0) as f32, warnings })
}

/// A vehicle in pieces: its glTF, and a project with every piece and lamp
pub fn open(run: &Runner, vehicle: &Vehicle) -> Result<(PathBuf, Project), String> {
    let entry = vehicle.high.as_ref().or(vehicle.medium.as_ref()).or(vehicle.low.as_ref()).ok_or("This vehicle has no model")?;
    let whole = path_text(&vehicle_page::assemble(run, entry, None)?);
    run.say(format!("Reading the parts of {}", vehicle.name));
    let glb = Gta::now().work().join("vehicles/pieces").join(format!("{}.glb", vehicle.name));
    std::fs::create_dir_all(glb.parent().expect("has one")).map_err(|e| e.to_string())?;
    let node = run.core(&["part-scene", "--game", &Gta::now().game, &whole, "--entry", entry, "--vehicle", &vehicle.name, "--out", &path_text(&glb)])?;
    Ok((glb, project_of(vehicle, &node)))
}

fn project_of(vehicle: &Vehicle, scene: &Value) -> Project {
    let point = |v: &Value| std::array::from_fn::<f32, 3, _>(|i| v[i].as_f64().unwrap_or(0.0) as f32);
    let mut parts = Vec::new();
    for p in scene["pieces"].as_array().into_iter().flatten().filter(|p| p["wheel"] != true) {
        let (a, b, bone) = (point(&p["min"]), point(&p["max"]), p["name"].as_str().unwrap_or_default());
        parts.push(Part { bone: bone.into(), label: friendly(bone), middle: std::array::from_fn(|i| (a[i] + b[i]) / 2.0), ..Part::default() });
    }
    for l in scene["lights"].as_array().into_iter().flatten() {
        let bone = l["bone"].as_str().unwrap_or_default();
        parts.push(Part { bone: bone.into(), label: friendly(bone), lamp: true, middle: point(&l["at"]), ..Part::default() });
    }
    Project { vehicle: vehicle.clone(), parts, ..Project::default() }
}

/// Builds the models of a project into its mod. Gives what could not be done.
pub fn save(run: &Runner, project: &mut Project, folder: &Path) -> Result<Vec<String>, String> {
    let kept = |p: &Part| p.source.as_ref().is_some_and(|s| Path::new(&s.from).is_absolute());
    if let Some(p) = project.parts.iter().find(|p| kept(p) && !Path::new(&p.source.as_ref().expect("checked").from).is_file()) {
        return Err(format!("The file of {} is gone: {}", p.label, p.source.as_ref().expect("checked").from));
    }
    let build = Gta::now().work().join("parts").join(format!("build-{}", crate::view::next_id()));
    std::fs::create_dir_all(&build).map_err(|e| e.to_string())?;
    let result = build_into(run, project, folder, &build);
    // Only this program puts files there.
    let _ = std::fs::remove_dir_all(&build);
    result
}

fn build_into(run: &Runner, project: &mut Project, folder: &Path, build: &Path) -> Result<Vec<String>, String> {
    let plan = build.join("plan.json");
    std::fs::write(&plan, project.plan(build).to_string()).map_err(|e| e.to_string())?;
    run.say("Building the models");
    let node = run.core(&["part-build", "--game", &Gta::now().game, "--plan", &path_text(&plan), "--out", &path_text(build)])?;
    std::fs::remove_file(&plan).map_err(|e| e.to_string())?;
    let mut notes = Vec::new();
    for e in node["entries"].as_array().into_iter().flatten() {
        let name = last_name(e["entry"].as_str().unwrap_or("")).to_owned();
        notes.extend(e["notes"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|n| format!("{name}: {n}")));
    }
    // The parts from outside are kept with the mod, so that it can be opened again.
    let sources = folder.join("vcs-sources");
    let mut new = project.clone();
    for part in &mut new.parts {
        let Some(source) = part.source.as_mut().filter(|s| Path::new(&s.from).is_absolute()) else { continue };
        let from = PathBuf::from(&source.from);
        if from.starts_with(&sources) {
            continue;
        }
        let of = kit::file_name(from.parent().unwrap_or(Path::new("")));
        let to = sources.join(of).join(kit::file_name(&from));
        std::fs::create_dir_all(to.parent().expect("has one")).and_then(|()| std::fs::copy(&from, &to)).map_err(|e| e.to_string())?;
        source.from = path_text(&to);
    }
    let made = engine::files_in(build);
    let names: Vec<String> = made.iter().map(|f| path_text(f.strip_prefix(build).expect("below it")).replace('\\', "/")).collect();
    for old in project.files.iter().filter(|f| !names.contains(f) && !f.contains("..")) {
        let _ = std::fs::remove_file(folder.join(old));
    }
    for (file, name) in made.iter().zip(&names) {
        let to = folder.join(name);
        std::fs::create_dir_all(to.parent().expect("has one")).map_err(|e| e.to_string())?;
        kit::write_file(&to, &std::fs::read(file).map_err(|e| e.to_string())?)?;
    }
    new.files = names;
    let mut text = new.clone();
    for source in text.parts.iter_mut().filter_map(|p| p.source.as_mut()) {
        if let Ok(inside) = Path::new(&source.from).strip_prefix(folder) {
            source.from = path_text(inside);
        }
    }
    kit::write_file(&folder.join(FILE), serde_json::to_string_pretty(&text).map_err(|e| e.to_string())?.as_bytes())?;
    *project = new;
    Ok(notes)
}

/// The car a mod changes
pub fn saved(folder: &Path) -> Option<Project> {
    let mut project: Project = serde_json::from_str(&std::fs::read_to_string(folder.join(FILE)).ok()?).ok()?;
    for source in project.parts.iter_mut().filter_map(|p| p.source.as_mut()) {
        if source.from.starts_with("vcs-sources") && !source.from.contains("..") {
            source.from = path_text(&folder.join(&source.from));
        }
    }
    Some(project)
}

// ---------------------------------------------------------------- everything at once

/// What Auto Car did, for the page and for Update.md and Error.md
#[derive(Clone, Default, Debug)]
pub struct Report {
    pub done: Vec<String>,
    /// What is wrong, and what helps
    pub problems: Vec<(String, String)>,
    pub folder: PathBuf,
}

impl Report {
    pub fn write(&self) {
        journal::update(&self.folder, &self.done.iter().map(|d| format!("- Auto Car: {d}")).collect::<Vec<_>>());
        let list: Vec<_> = self.problems.iter().map(|(p, s)| journal::Entry::new(false, p, "", "Auto Car found it while building or checking the car", s)).collect();
        journal::errors(&self.folder, &list, false);
    }
}

#[derive(Clone)]
pub struct Order {
    pub path: PathBuf,
    pub name: String,
    /// None: the most similar one
    pub donor: Option<String>,
    pub fit: String,
    pub turns: u8,
    pub finishes: BTreeMap<String, String>,
    pub install: bool,
}

/// From a car of any kind to a checked mod
pub fn auto(run: &Runner, order: &Order) -> Result<Report, String> {
    let report = journal::quiet(|| built(run, order))?;
    report.write();
    Ok(report)
}

fn built(run: &Runner, order: &Order) -> Result<Report, String> {
    let now = Gta::now();
    if !mods::valid_name(&order.name) {
        return Err("The name of a mod has letters, digits, - and _ only".into());
    }
    let folder = now.mod_folder(&order.name);
    if folder.is_dir() && !folder.join(FILE).is_file() && std::fs::read_dir(&folder).is_ok_and(|mut f| f.next().is_some()) {
        return Err(format!("{} is another mod already. Choose another name.", order.name));
    }
    let mut report = Report { folder: folder.clone(), ..Report::default() };
    let (model, told) = to_gltf(run, &order.path)?;
    report.done.push(format!("Read {}", kit::file_name(&order.path)));
    report.done.extend(told);
    let vehicles = vehicle_page::all(run, false)?;
    let name = match &order.donor {
        Some(name) => name.clone(),
        None => {
            let best = donors(run, &model)?.into_iter().next().ok_or("No car of the game was found to put it on")?;
            if best.other_doors {
                report.problems.push((format!("{} has another number of doors", best.name), "Choose a vehicle with the same doors under Goes on, or accept that some doors do not open.".into()));
            }
            best.name
        }
    };
    let vehicle = vehicles.iter().find(|v| v.name == name).ok_or_else(|| format!("{name} is not in the game"))?;
    report.done.push(format!("It takes the place of {name}"));
    let parts = split(run, &model, vehicle, &order.fit, order.turns, &order.finishes)?;
    report.problems.extend(parts.warnings.iter().map(|w| (w.clone(), "Try another way under How it fits, or turn the car.".to_owned())));
    let (_, mut project) = open(run, vehicle)?;
    if let Some(old) = saved(&folder) {
        (project.files, project.picture) = (old.files, old.picture);
    }
    project.put(&parts);
    let (on, lamps) = (project.parts.iter().filter(|p| p.whole).count(), project.parts.iter().filter(|p| p.lamp && !p.hidden).count());
    report.done.push(format!("{on} parts put on and {lamps} lamps placed"));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    for note in save(run, &mut project, &folder)? {
        report.problems.push((note, "Open the car in the Part Editor. Replace the part, give it another finish, or take it off.".into()));
    }
    report.done.push("Models built for near, middle and far".into());
    match mods::package(run, &folder, &order.name) {
        Ok(()) => report.done.push("The mod passes the check".into()),
        Err(e) => report.problems.push((e, "Update the list of names in the GTA 6 Setup and build again. If another mod changes the same car, switch it off in the Mod Manager.".into())),
    }
    if order.install && report.problems.iter().all(|p| !p.0.contains("check")) {
        match mods::install(run, &folder) {
            Ok(n) => report.done.push(format!("{n} is installed")),
            Err(e) => report.problems.push((e, "See the folders in the GTA 6 Setup. The mod itself is finished and can be installed later.".into())),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        let scene = json!({
            "pieces": [
                { "name": "bodyshell", "min": [-1, 0, -2], "max": [1, 1, 2] }, { "name": "windscreen", "min": [0, 0, 0], "max": [0, 0, 0] }, { "name": "hub_lf", "min": [0, 0, 0], "max": [0, 0, 0] },
                { "name": "door_dside_f", "min": [0, 0, 0], "max": [0, 0, 0] }, { "name": "wheel lf", "wheel": true },
            ],
            "lights": [{ "bone": "headlight_l", "at": [0.7, 0.5, -2.0] }, { "bone": "headlight_r", "at": [-0.7, 0.5, -2.0] }, { "bone": "foglight_l", "at": [0.7, 0.2, -2.0] }, { "bone": "interiorlight", "at": [0, 1, 0] }],
        });
        project_of(&Vehicle { name: "vitello".into(), high: Some("levels.rpf/vitello_hi.zft".into()), parts: vec!["levels.rpf/vitello_wing.zdr".into()], ..Vehicle::default() }, &scene)
    }

    #[test]
    fn a_converted_car_becomes_a_plan() {
        let mut p = project();
        assert_eq!(p.parts.len(), 8);
        let part = |name: &str, finish: &str, on: Option<&str>, upgrade| SplitPart { name: name.into(), file: format!("/x/{name}.glb"), finish: finish.into(), on: on.map(str::to_owned), upgrade, unit: upgrade.map(|_| "bonnet".to_owned()) };
        let split = Split {
            parts: vec![part("body", "paint", None, None), part("glass", "glass", Some("door_dside_f"), None), part("hood", "paint", None, Some(0)), part("kit", "paint", None, Some(1)), part("skin", "livery", None, None)],
            lights: vec![Light { kind: "headlight".into(), at: [0.8, 0.6, -1.9] }, Light { kind: "headlight".into(), at: [-0.8, 0.6, -1.9] }],
            upgrades: vec![Upgrade { n: 0, kind: "bonnet".into(), original: true, ..Upgrade::default() }, Upgrade { n: 1, kind: "kit".into(), original: true, ..Upgrade::default() }],
            ..Split::default()
        };
        p.put(&split);
        let plan = p.plan(Path::new("/build"));
        let model = &plan["models"][0];
        // The body is replaced, the suspension stays, and the stock hood is on while the kit is not.
        let text = model["edits"].to_string();
        assert!(text.contains("body.glb") && text.contains("hood.glb") && !text.contains("kit.glb") && !text.contains("hub_lf"));
        let glass = model["edits"].as_array().unwrap().iter().find(|e| e["bones"][0] == "door_dside_f").unwrap();
        assert_eq!(glass["add"][0]["look"], "windscreen");
        assert_eq!(glass["remove"], true);
        let lights = model["lights"].as_array().unwrap();
        assert_eq!(lights.len(), 3, "{lights:?}");
        assert!((lights[0]["matrix"][12].as_f64().unwrap() - 0.1).abs() < 1e-5);
        assert!(lights.iter().any(|l| l["bone"] == "foglight_l" && l["off"] == true));
        assert_eq!(plan["empty"][0], "levels.rpf/vitello_wing.zdr");
        assert!(plan["livery"]["textureOut"].as_str().unwrap().contains(".new.png"));
    }

    #[test]
    fn poses_and_names() {
        let pose = Pose { shift: [1.0, 0.0, 0.0], turn: [0.0, 90.0, 0.0], size: [2.0; 3] };
        let at = pose.matrix(Vec3::ONE).transform_point3(Vec3::new(1.0, 1.0, 2.0));
        assert!(at.distance(Vec3::new(4.0, 1.0, 1.0)) < 1e-5, "{at}");
        assert_eq!(pose.mirrored().shift, [-1.0, 0.0, 0.0]);
        assert_eq!((other_side("door_dside_f").as_deref(), other_side("headlight_l").as_deref(), other_side("bonnet")), (Some("door_pside_f"), Some("headlight_r"), None));
        assert_eq!((friendly("door_dside_f").as_str(), friendly("bonnet").as_str()), ("Door driver side front", "Hood"));
        let (key, store) = new_texture();
        assert!(key.len() == 16 && store.contains(if u8::from_str_radix(&key[15..], 16).unwrap() % 2 == 0 { "_0_1" } else { "_1_1" }));
        assert!(!project().parts.iter().any(Part::changed));
    }
}
