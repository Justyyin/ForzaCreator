//! Values of text files of a game (XML, BXML, .ini, .dat): found by their names, sorted by what they do, and made
//! stronger or weaker. Everything that is not changed stays as it is, byte for byte.

use crate::{Result, bxml, err, xml};
use std::{collections::BTreeMap, ops::Range};

/// What a value does in the game
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Group {
    Rain,
    Drops,
    WaterStay,
    Splash,
    Snow,
    SnowSpray,
    SnowDepth,
    Water,
    Fog,
    Lightning,
    Wind,
    Light,
    Headlights,
    Colors,
    Fov,
    Camera,
    Shake,
    TireSmoke,
    Dirt,
    DirtSpray,
    Smoke,
    Backfire,
    ExhaustSmoke,
    BrakeHeat,
    WheelBlur,
    Animation,
    Damage,
    Traffic,
    Loot,
    Grip,
    Drive,
    TurboSound,
    Whine,
    BackfireSound,
    EngineSound,
    Sound,
    Menu,
    MenuSpeed,
    Hud,
    Other,
}

/// A group with its texts: name, what it is, what more of it does, and what less does
pub struct About {
    pub group: Group,
    pub name: &'static str,
    pub about: &'static str,
    pub more: &'static str,
    pub less: &'static str,
}

const fn about(group: Group, name: &'static str, about: &'static str, more: &'static str, less: &'static str) -> About {
    About { group, name, about, more, less }
}

/// Every group in the order of the page
pub const GROUPS: [About; 40] = [
    about(Group::Rain, "Rain", "How much rain falls and how large its drops are", "Dense, heavy rain", "A drizzle; 0 stops it"),
    about(Group::Drops, "Drops on the car and glass", "Drops on the paint, the windshield and the camera", "More and larger drops", "Clear glass; 0 removes them"),
    about(Group::WaterStay, "How long water stays", "Time until drops and wetness are gone from the car", "The car stays wet for longer", "It dries at once"),
    about(Group::Splash, "Water spray", "Water the wheels throw up on wet roads and in puddles", "High fountains behind the car", "Hardly any spray"),
    about(Group::Snow, "Snow", "How much snow falls and how large the flakes are", "Thick snowfall", "Single flakes; 0 stops it"),
    about(Group::SnowSpray, "Snow thrown up", "Snow the wheels throw up, and the cloud behind the car", "A large cloud of snow", "The snow stays on the ground"),
    about(Group::SnowDepth, "Deep snow and tracks", "How deep snow and sand lie, and how deep the wheels cut into them", "Knee-deep, with real trenches", "A thin layer"),
    about(Group::Water, "Puddles and water", "Puddles, wet roads, waves and rivers", "Deeper puddles, higher waves", "Dry roads, calm water"),
    about(Group::Fog, "Fog and clouds", "Fog, haze and clouds", "Thick fog, short view", "A clear view"),
    about(Group::Lightning, "Lightning", "Flashes and thunderstorms", "More and brighter flashes", "Hardly any flashes"),
    about(Group::Wind, "Wind", "How strong wind moves trees, rain and snow", "A storm", "No wind"),
    about(Group::Light, "Sun, sky and light", "Brightness of sun, moon, sky, lamps of the city and shadows", "Brighter", "Darker"),
    about(Group::Headlights, "Headlights and lamps", "Brightness and reach of the lamps of cars", "Lamps that light up the road", "Weak lamps"),
    about(Group::Colors, "Colors and picture", "Saturation, contrast, bloom, blur and dark edges", "A stronger effect", "A plain picture"),
    about(Group::Fov, "Field of view", "How much the camera sees, in degrees", "Wider", "Narrower"),
    about(Group::Camera, "Camera", "Place and movement of the cameras", "", ""),
    about(Group::Shake, "Camera shake", "How much the camera shakes at speed, on bumps and in crashes", "More shaking", "A calm camera; 0 stops it"),
    about(Group::TireSmoke, "Tire smoke", "Smoke of spinning and sliding tires", "Thick clouds in every drift", "Hardly any smoke"),
    about(Group::Dirt, "Dirt on the car", "How fast the car gets dirty, and how dirty", "Dirty after a few meters", "The car stays clean"),
    about(Group::DirtSpray, "Dirt and dust thrown up", "Dirt, mud, gravel and dust behind the wheels", "A large cloud behind the car", "Little dust"),
    about(Group::Smoke, "Smoke, sparks and particles", "Other smoke, sparks, debris and all particles together", "More of everything. Costs frames", "Fewer particles, more frames"),
    about(Group::Backfire, "Backfire", "Flames from the exhaust when you lift or shift", "More often, larger and longer", "Rare and small; 0 stops it"),
    about(Group::ExhaustSmoke, "Exhaust smoke", "Smoke and heat from the exhaust", "Thick smoke", "Clean exhaust"),
    about(Group::BrakeHeat, "Glowing brakes", "How hot the brakes get and how they cool down", "They glow sooner", "They stay dark"),
    about(Group::WheelBlur, "Blur of the wheels", "How much turning wheels blur", "Strong blur", "Every spoke stays sharp; 0 turns it off"),
    about(Group::Animation, "Animations", "Speed and strength of movements", "Faster or stronger", "Slower or weaker"),
    about(Group::Damage, "Damage", "Dents, scratches and what breaks", "Breaks sooner", "Takes more"),
    about(Group::Traffic, "Traffic and people", "How many cars and people are around", "Full streets", "Empty streets"),
    about(Group::Loot, "Loot and prizes", "How much there is to find, and what you get", "More", "Less"),
    about(Group::Grip, "Grip and tires", "How tires hold the road", "More grip", "More sliding"),
    about(Group::Drive, "Engine and suspension", "Power, brakes, steering and springs", "Stronger", "Weaker"),
    about(Group::TurboSound, "Turbo sound", "Whistle of the turbo, blow-off valve and flutter", "Loud turbo", "Quiet turbo; 0 is silent"),
    about(Group::Whine, "Gear whine", "Whine of the gearbox, the differential and the supercharger", "A racing gearbox", "A quiet gearbox; 0 is silent"),
    about(Group::BackfireSound, "Misfire sound", "Pops and bangs when you lift or shift", "Loud bangs", "Quiet pops; 0 is silent"),
    about(Group::EngineSound, "Engine sound", "How loud engine and exhaust are", "Louder", "Quieter"),
    about(Group::Sound, "Volumes", "How loud sounds are", "Louder", "Quieter; 0 is silent"),
    about(Group::Menu, "Menus", "Sizes and places in menus", "", ""),
    about(Group::MenuSpeed, "Menu animations", "How long menus take to open, slide and fade", "Slow, calm menus", "Menus are there at once"),
    about(Group::Hud, "Display while playing", "Speedometer, map and messages", "Larger", "Smaller"),
    about(Group::Other, "Other values", "Values whose names do not say what they do. Change one at a time and look in the game", "", ""),
];

impl Group {
    pub fn about(self) -> &'static About {
        GROUPS.iter().find(|a| a.group == self).expect("every group has its texts")
    }
    pub fn name(self) -> &'static str {
        self.about().name
    }
    /// Whether one slider for the whole group makes sense
    pub fn scales(self) -> bool {
        !matches!(self, Self::Fov | Self::Camera | Self::Menu | Self::Other)
    }
}

const WHEELS: &[&str] = &["tire", "tires", "tyre", "tyres", "wheel", "wheels", "skid", "burnout", "drift", "slip"];
const THROWN: &[&str] = &["kick", "kickup", "spray", "throw", "thrown", "trail", "trails", "plume", "roost", "splash", "wheel", "wheels", "tire", "tires", "tyre", "tyres", "rooster"];
const LASTS: &[&str] = &["duration", "lifetime", "life", "dry", "drying", "evaporate", "evaporation", "fade", "decay", "persist", "persistence", "stay", "time", "linger"];
/// Words of values about sound
const LOUD: &[&str] = &["volume", "gain", "sound", "audio", "pitch", "level", "db", "loudness"];
/// Two things that say together what a value does. They come before single words.
const PAIRS: [(Group, &[&str], &[&str]); 20] = [
    (Group::BrakeHeat, &["brake", "brakes", "disc", "rotor"], &["heat", "cool", "cooling", "temperature", "temp", "glow", "hot"]),
    (Group::WheelBlur, &["wheel", "wheels", "rim", "rims"], &["blur"]),
    (Group::Hud, &["hud", "minimap", "speedometer"], &["scale", "size", "width", "height", "opacity", "alpha"]),
    (Group::Whine, &["whine"], &["volume", "gain", "sound", "audio", "pitch", "level", "db", "coef", "gear", "gearbox", "transmission"]),
    (Group::TurboSound, &["turbo", "supercharger", "blowoff", "bov", "hiss", "wastegate", "flutter"], LOUD),
    (Group::BackfireSound, &["backfire", "afterfire", "misfire", "pop", "crackle"], LOUD),
    (Group::EngineSound, &["engine", "exhaust", "intake"], LOUD),
    (Group::Shake, &["camera", "cam"], &["shake", "shaking", "sway", "jolt", "vibration"]),
    (Group::SnowDepth, &["snow", "sand", "deform", "deformable"], &["depth", "deep", "displacement", "track", "tracks", "trench", "terrain"]),
    (Group::SnowSpray, &["snow"], THROWN),
    (Group::Splash, &["water", "puddle", "puddles", "wet", "rain"], &["spray", "splash", "kickup", "wheel", "wheels", "tire", "tires", "tyre", "tyres", "roost"]),
    (Group::WaterStay, &["drop", "drops", "droplet", "droplets", "raindrop", "raindrops", "wet", "wetness", "windshield", "windscreen", "water", "moisture"], LASTS),
    (Group::ExhaustSmoke, &["exhaust", "tailpipe", "muffler"], &["smoke", "steam", "heat", "vapor", "vapour", "haze"]),
    (Group::TireSmoke, &["smoke"], WHEELS),
    (Group::DirtSpray, &["dirt", "mud", "gravel", "sand", "dust", "grass"], THROWN),
    (Group::DirtSpray, &["dust"], &["particle", "particles", "cloud", "clouds", "emitter", "emission"]),
    (Group::Drops, &["rain", "water"], &["windshield", "windscreen", "glass", "lens", "body", "paint"]),
    (Group::Loot, &["loot", "item", "drop"], &["nominal", "chance", "rolls", "weight"]),
    (Group::Camera, &["camera", "cam"], &["distance", "height", "offset", "position", "pitch"]),
    (Group::Sound, &["sound", "audio", "music", "sfx", "radio"], &["volume", "gain", "level", "db"]),
];
/// Words that tell the group. The first match counts.
const WORDS: [(Group, &[&str]); 27] = [
    (Group::Drops, &["windshield", "windscreen", "wiper", "wipers", "droplet", "droplets", "lens"]),
    (Group::WaterStay, &["evaporation", "evaporate", "drying"]),
    (Group::Whine, &["whine"]),
    (Group::TurboSound, &["hiss", "blowoff", "bov"]),
    (Group::Backfire, &["backfire", "backfires", "afterfire", "misfire", "flame", "flames", "antilag"]),
    (Group::ExhaustSmoke, &["exhaust", "tailpipe"]),
    (Group::Snow, &["snow", "snowfall", "snowflake", "snowflakes", "blizzard", "flake", "flakes", "frost", "hail"]),
    (Group::Lightning, &["lightning", "thunder"]),
    (Group::Rain, &["rain", "rainfall", "raindrop", "raindrops", "rainstorm", "precipitation", "drizzle", "storm"]),
    (Group::Splash, &["splash", "splashes", "spray"]),
    (Group::Water, &["puddle", "puddles", "wet", "wetness", "water", "wave", "waves", "ocean", "ripple", "ripples"]),
    (Group::Fog, &["fog", "haze", "mist", "cloud", "clouds", "volumetric"]),
    (Group::Wind, &["wind", "gust", "gusts"]),
    (Group::Fov, &["fov"]),
    (Group::Shake, &["shake", "sway"]),
    (Group::Headlights, &["headlight", "headlights", "taillight", "taillights", "brakelight", "brakelights", "lamp", "lamps", "beam", "highbeam", "lowbeam"]),
    (Group::DirtSpray, &["dust", "gravel", "roost", "kickup"]),
    (Group::Dirt, &["dirt", "mud", "dirty", "grime"]),
    (Group::Smoke, &["smoke", "debris", "particle", "particles", "spark", "sparks", "burnout", "breakage", "skid", "skidmark", "skidmarks"]),
    (Group::Damage, &["damage", "deformation", "deform", "dent", "scratch", "scratches", "armor", "armour", "hitpoints"]),
    (Group::Animation, &["animation", "animations", "anim", "anims", "animspeed", "clip"]),
    (Group::Colors, &["saturation", "contrast", "vignette", "tint", "tone", "gamma", "grade", "colorgrade", "desaturation", "blur", "dof", "bloom", "noise", "aberration"]),
    (Group::Light, &["sun", "moon", "sky", "light", "lights", "ambient", "exposure", "shadow", "shadows", "star", "stars", "corona", "coronas", "emissive", "flare", "flares", "godrays", "lightray", "lightrays"]),
    (Group::Traffic, &["traffic", "ped", "peds", "population", "drivatar", "drivatars", "pedestrian", "pedestrians", "parked"]),
    (Group::Loot, &["nominal", "loot", "reward", "rewards", "payout", "credits"]),
    (Group::Grip, &["grip", "friction", "traction", "tire", "tyre", "tires", "tyres"]),
    (Group::Drive, &["torque", "engine", "turbo", "brake", "brakes", "steering", "suspension", "damper", "dampers", "spring", "springs", "gear", "gears", "gearbox", "horsepower", "drivetrain"]),
];
/// Words of values that say how much there is
const AMOUNT: [&str; 52] = [
    "number", "num", "count", "amount", "density", "rate", "intensity", "strength", "scale", "size", "alpha", "opacity", "max", "min", "speed", "length", "lifetime", "life", "duration", "multiplier", "mult", "factor",
    "level", "radius", "spawn", "frequency", "probability", "chance", "coverage", "volume", "power", "brightness", "range", "emission", "weight", "width", "value", "per", "streak", "particles", "drops", "quantity",
    "time", "gain", "nominal", "height", "distance", "amplitude", "emissive", "mass", "coef", "loudness",
];
/// Words of values that must not be made larger or smaller with the others
const FIXED: [&str; 30] = [
    "id", "index", "version", "threshold", "color", "colour", "angle", "enable", "enabled", "use", "is", "has", "hash", "type", "seed", "lod", "priority", "r", "g", "b", "red", "green", "blue", "dir", "direction", "flags", "flag", "mode", "slot", "layer",
];
/// Here a larger value means less time
const QUICK: [&str; 7] = ["dry", "drying", "evaporate", "evaporation", "fade", "decay", "falloff"];
/// Places and sizes of menus
const LAYOUT: [&str; 16] = ["margin", "padding", "width", "height", "minwidth", "minheight", "maxwidth", "maxheight", "fontsize", "cornerradius", "opacity", "borderthickness", "strokethickness", "blurradius", "canvas.left", "canvas.top"];

/// Words of a name: `RainDrop_Count2` is rain, drop, count
pub fn words(name: &str) -> Vec<String> {
    let (mut out, mut word, mut before) = (Vec::new(), String::new(), ' ');
    let letters: Vec<char> = name.chars().collect();
    for (i, &c) in letters.iter().enumerate() {
        let next_small = letters.get(i + 1).is_some_and(|n| n.is_lowercase());
        if (!c.is_alphabetic() || (c.is_uppercase() && (before.is_lowercase() || (before.is_uppercase() && next_small)))) && !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        if c.is_alphabetic() {
            word.extend(c.to_lowercase());
        }
        before = c;
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// What a name is about
pub fn group_of(name: &str) -> Option<Group> {
    let words = words(name);
    let any = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    PAIRS.iter().find(|p| any(p.1) && any(p.2)).map(|p| p.0).or_else(|| WORDS.iter().find(|w| any(w.1)).map(|w| w.0))
}

/// Whether a file belongs to the menus of a game
pub fn is_menu(name: &str) -> bool {
    let name = format!("/{}", name.to_lowercase().replace('\\', "/"));
    name.ends_with(".xaml") || name.ends_with(".css") || name.ends_with(".sui") || ["/ui/", "/gui/", "/hud/", "/menu", "hudcolor", "frontend", "/stateflow/", "clientscheme", "sourcescheme", "mapinclude", "mapprofiles"].iter().any(|w| name.contains(w))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    at: Range<usize>,
    /// As the file has it
    pub old: f64,
    pub now: f64,
    decimals: usize,
    /// A distance or an angle that is a whole number only by chance
    fine: bool,
    /// The seconds of a time such as 0:0:0.3
    clock: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    /// The elements around it, or the section of the key
    pub place: String,
    pub name: String,
    pub group: Group,
    /// The slider of the group changes it
    pub amount: bool,
    /// More of the effect means a smaller value here, as with the speed of drying
    pub inverse: bool,
    /// Set by hand, so sliders leave it alone
    pub own: bool,
    pub numbers: Vec<Number>,
}

impl Value {
    pub fn changed(&self) -> bool {
        self.numbers.iter().any(|n| n.old != n.now)
    }
    /// What the value does, read from its name
    pub fn explain(&self) -> String {
        let all = words(&self.name);
        let has = |list: &[&str]| all.iter().any(|w| list.contains(&w.as_str()));
        if let Some(c) = CAMERA_KEYS.iter().find(|c| c.0.eq_ignore_ascii_case(&self.name)) {
            return c.1.into();
        }
        let what = self.group.about().about;
        let how = if has(&["probability", "chance"]) {
            "How often it happens: 0 is never, 1 is always."
        } else if has(&["alpha", "opacity", "coverage"]) {
            "How solid it looks: 0 is invisible, 1 is solid."
        } else if self.inverse {
            if self.group == Group::Fog { "How far away it starts. A smaller value is more fog." } else { "How fast it goes away. A smaller value makes it last longer." }
        } else if has(&["duration", "lifetime", "life", "time", "linger"]) {
            "How long it lasts, mostly in seconds."
        } else if has(&["density", "count", "number", "num", "amount", "nominal", "quantity"]) {
            "How many there are. High numbers cost frames."
        } else if has(&["rate", "spawn", "emission", "frequency"]) {
            "How many appear in a second."
        } else if has(&["speed", "velocity"]) {
            "How fast it moves."
        } else if has(&["distance", "range", "radius"]) {
            "How far it reaches, mostly in meters."
        } else if has(&["size", "width", "height", "length", "scale"]) {
            "How large it is."
        } else if has(&["min"]) {
            "The least it can be."
        } else if has(&["max"]) {
            "The most it can be."
        } else if has(&["threshold"]) {
            "From where on it starts."
        } else if self.amount {
            "How strong it is."
        } else {
            "The name does not say more. Try small steps."
        };
        format!("{what}. {how}")
    }
    fn full(&self) -> String {
        if self.place.is_empty() { self.name.clone() } else { format!("{}/{}", self.place, self.name) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Coding {
    Utf8,
    Utf8Mark,
    /// Every byte is one letter
    Bytes,
    Utf16(bool),
    Bxml,
}

/// One file with its values
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub name: String,
    text: String,
    coding: Coding,
    pub values: Vec<Value>,
    pub colors: Vec<Tone>,
    pub texts: Vec<Phrase>,
    /// Camera layers to add, by section
    layers: Vec<(String, String)>,
}

/// A text that stands in a menu itself and not in the tables of texts
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    at: Range<usize>,
    pub old: String,
    pub now: String,
}

/// A color of a menu
#[derive(Clone, Debug, PartialEq)]
pub struct Tone {
    at: Range<usize>,
    form: Form,
    /// What has the color, such as Background
    pub name: String,
    pub old: [u8; 4],
    pub now: [u8; 4],
    pub own: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    /// #AARRGGBB of XAML, or #RRGGBBAA of everything else
    Hash { alpha_first: bool, digits: usize },
    Css,
    /// Four numbers with spaces
    Plain,
    /// r="1" g="2" b="3" a="4" of the map
    Map,
}

impl Tone {
    fn write(&self) -> String {
        let [r, g, b, a] = self.now;
        match self.form {
            Form::Hash { alpha_first: true, digits } if digits == 8 || a != 255 => format!("#{a:02X}{r:02X}{g:02X}{b:02X}"),
            Form::Hash { digits, .. } if digits == 8 || a != 255 => format!("#{r:02X}{g:02X}{b:02X}{a:02X}"),
            Form::Hash { .. } => format!("#{r:02X}{g:02X}{b:02X}"),
            Form::Css => format!("rgba({r}, {g}, {b}, {:.3})", f32::from(a) / 255.0),
            Form::Plain => format!("{r} {g} {b} {a}"),
            Form::Map => format!("r=\"{r}\" g=\"{g}\" b=\"{b}\" a=\"{a}\""),
        }
    }
    /// A color of the map, which has nothing to do with the look of the menus
    pub fn is_map(&self) -> bool {
        self.form == Form::Map
    }
    /// Letters keep their place in front, so they are not made transparent.
    pub fn is_text(&self) -> bool {
        let name = self.name.to_lowercase();
        ["foreground", "text", "caret", "font"].iter().any(|w| name.contains(w)) || name == "color" && self.form == Form::Css
    }
}

/// How the menus of a game are changed
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Skin {
    /// 1 as it is, 0 clear as glass
    pub solid: f32,
    /// Takes the place of every strong color
    pub accent: Option<[u8; 3]>,
    /// Light surfaces become dark ones
    pub dark: bool,
    pub text: f64,
    pub corners: f64,
    pub spacing: f64,
}

impl Default for Skin {
    fn default() -> Self {
        Self { solid: 1.0, accent: None, dark: false, text: 1.0, corners: 1.0, spacing: 1.0 }
    }
}

/// Hue from 0 to 1, saturation and lightness
pub fn hsl(c: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let (light, d) = ((high + low) / 2.0, high - low);
    if d < 1e-5 {
        return [0.0, 0.0, light];
    }
    let hue = if high == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if high == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [hue / 6.0, d / (1.0 - (2.0 * light - 1.0).abs()).max(1e-5), light]
}

pub fn rgb([h, s, l]: [f32; 3]) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let at = |n: f32| {
        let k = (h * 6.0 + n).rem_euclid(6.0);
        let v = (k - 3.0).abs() - 1.0;
        ((l + c * (v.clamp(0.0, 1.0) - 0.5)).clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [at(0.0), at(4.0), at(2.0)]
}

impl Skin {
    fn color(&self, t: &Tone) -> [u8; 4] {
        let [r, g, b, a] = t.old;
        let [mut h, mut s, mut l] = hsl([r, g, b]);
        if let Some(accent) = self.accent.filter(|_| s > 0.35 && (0.12..0.9).contains(&l)) {
            [h, s, _] = hsl(accent);
        } else if self.dark && s <= 0.35 {
            // Surfaces get dark, and the letters on them light.
            l = if t.is_text() { l.max(1.0 - l) } else { l.min(1.0 - l) * 0.9 + 0.04 };
        }
        let [r, g, b] = if self.accent.is_none() && !self.dark { [r, g, b] } else { rgb([h, s, l]) };
        let a = if t.is_text() { a } else { (f32::from(a) * self.solid).round() as u8 };
        [r, g, b, a]
    }
    fn apply(&self, sheet: &mut Sheet) {
        if *self == Self::default() {
            return;
        }
        for t in sheet.colors.iter_mut().filter(|t| !t.own && !t.is_map()) {
            t.now = self.color(t);
        }
        for v in sheet.values.iter_mut().filter(|v| v.group == Group::Menu && !v.own) {
            let factor = match v.name.to_lowercase().as_str() {
                "fontsize" | "font-size" => self.text,
                "cornerradius" | "border-radius" => self.corners,
                "margin" | "padding" => self.spacing,
                _ => continue,
            };
            v.numbers.iter_mut().for_each(|n| n.now = n.old * factor);
        }
    }
}

fn scan_colors(name: &str, text: &str) -> Vec<Tone> {
    let small = name.to_lowercase();
    let bytes = text.as_bytes();
    let mut out: Vec<Tone> = Vec::new();
    let mut add = |at: Range<usize>, form, old: [u8; 4]| {
        // The key in front: Background="#..., color: #...
        let before = text[..at.start].trim_end_matches(['"', '\'', ' ', '=', ':', '(']);
        let from = before.rfind(|c: char| !c.is_alphanumeric() && c != '-' && c != '_').map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
        let mut name = before[from..].to_owned();
        if before.ends_with('>') {
            // <Color x:Key="Shadow">#...: the key is in the tag in front.
            let tag = &before[before.rfind('<').unwrap_or(0)..];
            name = tag.split("x:Key=\"").nth(1).and_then(|k| k.split('"').next()).unwrap_or_else(|| tag.trim_matches(['<', '>'])).to_owned();
        }
        out.push(Tone { at, form, name, old, now: old, own: false });
    };
    if small.contains("hudcolor") || small.ends_with("scheme.res") {
        for (start, line) in text.split_inclusive('\n').scan(0, |at, l| { let s = *at; *at += l.len(); Some((s, l)) }) {
            let mut parts: Vec<Range<usize>> = Vec::new();
            for w in line.split(|c: char| c.is_whitespace() || c == '"' || c == ',').filter(|w| !w.is_empty()) {
                let at = w.as_ptr() as usize - line.as_ptr() as usize;
                parts.push(start + at..start + at + w.len());
            }
            if let [_, r, g, b, a] = &parts[..]
                && let [Ok(red), Ok(green), Ok(blue), Ok(alpha)] = [r, g, b, a].map(|p| text[p.clone()].parse::<u8>())
            {
                let key = text[parts[0].clone()].to_owned();
                out.push(Tone { at: r.start..a.end, form: Form::Plain, name: key, old: [red, green, blue, alpha], now: [red, green, blue, alpha], own: false });
            }
        }
        return out;
    }
    if small.contains("mapinclude") || small.contains("mapprofiles") {
        for (start, _) in text.match_indices("<Resource key=\"") {
            let tag = &text[start..start + text[start..].find('>').unwrap_or(text.len() - start)];
            let name = tag[15..].split('"').next().unwrap_or("").to_owned();
            // The four numbers stand behind each other.
            let Some(from) = tag.find(" r=\"").map(|f| f + 1) else { continue };
            let parts: Vec<&str> = tag[from..].split('"').collect();
            if let [r, red, g, green, b, blue, a, alpha, ..] = parts[..]
                && [r, g, b, a].map(str::trim) == ["r=", "g=", "b=", "a="]
                && let [Ok(red), Ok(green), Ok(blue), Ok(alpha)] = [red, green, blue, alpha].map(str::parse::<u8>)
            {
                let long: usize = parts[..8].iter().map(|p| p.len() + 1).sum();
                let old = [red, green, blue, alpha];
                out.push(Tone { at: start + from..start + from + long, form: Form::Map, name, old, now: old, own: false });
            }
        }
        return out;
    }
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let digits = bytes[i + 1..].iter().take(9).take_while(|b| b.is_ascii_hexdigit()).count();
            let next = bytes.get(i + 1 + digits).copied().unwrap_or(b' ');
            if (digits == 6 || digits == 8) && !next.is_ascii_alphanumeric() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
                let v = u32::from_str_radix(&text[i + 1..i + 1 + digits], 16).unwrap_or(0);
                let alpha_first = small.ends_with(".xaml") || small.ends_with(".xml");
                let b = v.to_be_bytes();
                let old = if digits == 6 { [b[1], b[2], b[3], 255] } else if alpha_first { [b[1], b[2], b[3], b[0]] } else { b };
                add(i..i + 1 + digits, Form::Hash { alpha_first, digits }, old);
                i += digits;
            }
        } else if bytes[i] == b'r' && (text[i..].starts_with("rgba(") || text[i..].starts_with("rgb("))
            && let Some(end) = text[i..].find(')')
        {
            let from = i + text[i..].find('(').unwrap_or(0) + 1;
            let parts: Vec<f32> = text[from..i + end].split([',', '/', ' ']).filter(|p| !p.is_empty()).filter_map(|p| p.trim().parse().ok()).collect();
            if let [r, g, b, rest @ ..] = &parts[..] {
                let old = [*r as u8, *g as u8, *b as u8, (rest.first().copied().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8];
                add(i..i + end + 1, Form::Css, old);
            }
            i += end;
        }
        i += 1;
    }
    out
}

/// Words that are written in a scene. What comes out of the tables of texts starts with a brace and is left alone.
fn scan_texts(text: &str) -> Vec<Phrase> {
    let notes: Vec<Range<usize>> = text.match_indices("<!--").map(|(at, _)| at..text[at..].find("-->").map_or(text.len(), |e| at + e)).collect();
    let mut out = Vec::new();
    for key in ["Text", "Content", "Header", "Title", "Label", "Description"] {
        for (at, found) in text.match_indices(&format!("{key}=\"")) {
            let from = at + found.len();
            let Some(to) = text[from..].find('"').map(|e| from + e) else { continue };
            let raw = &text[from..to];
            let whole = text[..at].ends_with(char::is_whitespace);
            if whole && raw.chars().any(char::is_alphabetic) && !raw.starts_with('{') && !notes.iter().any(|n| n.contains(&at)) {
                let old = raw.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&");
                out.push(Phrase { at: from..to, now: old.clone(), old });
            }
        }
    }
    out.sort_by_key(|p| p.at.start);
    out
}

/// Names of files that have values: others are not opened
pub fn is_sheet(name: &str) -> bool {
    let name = name.to_lowercase();
    [".xml", ".bxml", ".xaml", ".ini", ".dat", ".meta", ".cfg", ".txt", ".json", ".jbeam", ".sii", ".sui", ".css", ".res", ".lua", ".hpp", ".cpp", ".reds", ".yaml", ".tweak", ".properties", ".mcmeta", ".html"].iter().any(|e| name.ends_with(e)) || name.ends_with("userconfigselections")
}

/// Files whose values are known better than by their names
fn rules(file: &str, values: &mut Vec<Value>) {
    let low = |s: &str| s.to_lowercase();
    match file {
        // Every layer of the cameras has the same names; what it gets and gives says what it is for. The camera page sets them.
        "cameraphysics.xml" => {
            for v in values {
                let layer = v.place.rsplit('/').next().unwrap_or("");
                v.amount = false;
                v.group = if layer.ends_with("FOV") { Group::Fov } else if layer.ends_with("Vignette") || layer.ends_with("Tone") { Group::Colors } else if noisy(layer) { Group::Shake } else { Group::Camera };
            }
        }
        "camerasettings.ini" => values.iter_mut().for_each(|v| {
            v.amount = false;
            v.group = if v.name.ends_with("FOV") { Group::Fov } else { Group::Camera };
            v.numbers.iter_mut().for_each(|n| n.fine = true);
        }),
        // Of all numbers about particles only these mean more or less of them.
        "particles.xml" => values.iter_mut().for_each(|v| {
            v.group = Group::Smoke;
            v.amount = ["EmissionRate", "MaxBillboards", "MaxRibbonParticles", "MaxModelParticles", "GpuRenderBudget"].iter().any(|n| v.name.ends_with(n));
        }),
        "tireeffectsdefinitions.xml" => values.iter_mut().for_each(|v| {
            let place = low(&format!("{} {}", v.place, v.name));
            v.group = if place.contains("surface_smoke") || place.contains("smoke") && place.contains("trail") { Group::TireSmoke } else if place.contains("snow") { Group::SnowSpray } else if place.contains("water") { Group::Splash } else { Group::DirtSpray };
            // The last of four numbers is how thick the dust is; the first three are its color.
            v.amount = v.name.contains("RGBDepth") || v.name.contains("AmountSize");
            v.numbers.iter_mut().for_each(|n| n.fine = true);
            if v.name.contains("TyreTemperature") {
                (v.group, v.amount, v.inverse) = (Group::TireSmoke, true, true);
            }
        }),
        // All of it is about how deep wheels cut in.
        "deformableterrain.xml" => values.iter_mut().for_each(|v| {
            let words = words(&v.name);
            v.group = Group::SnowDepth;
            v.amount = words.iter().any(|w| ["depth", "height", "displacement", "deformation", "scale", "strength", "amount"].contains(&w.as_str())) && !words.iter().any(|w| ["map", "resolution", "texture"].contains(&w.as_str()));
        }),
        // Photos with the walking camera and in the showroom
        "showroomphotomode.ini" | "walkaroundcamera.ini" => values.iter_mut().for_each(|v| {
            v.amount = false;
            v.group = if v.name.to_lowercase().contains("fov") { Group::Fov } else { Group::Camera };
            v.numbers.iter_mut().for_each(|n| n.fine = true);
        }),
        // How many cars drive around, by place and kind of event
        f if f.starts_with("densityvalues") || f.starts_with("densityset") => values.iter_mut().for_each(|v| {
            let words = words(&v.name);
            v.group = Group::Traffic;
            v.amount = words.iter().any(|w| ["density", "value", "count", "max", "min", "rate", "cars", "vehicles", "traffic", "amount", "percent", "multiplier", "scale"].contains(&w.as_str()));
        }),
        // How the game finds cheaters and gives penalties is not for a mod.
        "gametunablesettings.ini" => values.retain(|v| !["cheatdetection", "penalty"].iter().any(|w| low(&v.place).contains(w))),
        _ => {}
    }
}

/// Where the amount stands in values such as MudTypeAmountSizeDepth and DustRGBDepth
fn part_of(name: &str) -> Option<usize> {
    let all = name.split_whitespace().find(|w| w.contains("Amount") || w.contains("RGBDepth"))?;
    let (mut at, mut rest) = (0, all);
    while !rest.is_empty() {
        let (long, count) = if rest.starts_with("RGB") { (3, 3) } else if rest.starts_with("Amount") { return Some(at) } else if ["Type", "Size"].iter().any(|w| rest.starts_with(w)) { (4, 1) } else { (1, 0) };
        if rest.starts_with("Depth") {
            return Some(at);
        }
        at += count;
        rest = &rest[long..];
    }
    None
}

/// Layers of the camera that shake it: noise, and knocks of a crash
fn noisy(layer: &str) -> bool {
    !layer.contains(" None ") || layer.contains("Collision") || layer.ends_with("Impulse")
}

impl Sheet {
    pub fn read(name: &str, data: &[u8]) -> Result<Self> {
        let (text, coding) = match data {
            _ if bxml::is_bxml(data) => (bxml::parse(data)?.to_document("  "), Coding::Bxml),
            [0xEF, 0xBB, 0xBF, ..] => (xml::decode_text(data)?, Coding::Utf8Mark),
            [0xFF, 0xFE, ..] => (xml::decode_text(data)?, Coding::Utf16(true)),
            [0xFE, 0xFF, ..] => (xml::decode_text(data)?, Coding::Utf16(false)),
            _ => match std::str::from_utf8(data) {
                Ok(text) if !text.contains('\0') => (text.to_owned(), Coding::Utf8),
                _ if data.contains(&0) => return err(format!("{name} is packed or encrypted. Values can only be read from an open file")),
                _ => (data.iter().map(|b| *b as char).collect(), Coding::Bytes),
            },
        };
        let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let end = file.to_lowercase();
        let mut values = if text.trim_start().starts_with('<') {
            scan_xml(&text)
        } else if end == "timecyc.dat" {
            scan_hours(&text)
        } else if [".json", ".jbeam", ".mcmeta", ".sii", ".sui", ".css", ".res", ".lua", ".hpp", ".cpp", ".yaml", ".tweak", ".reds", ".properties"].iter().any(|e| end.ends_with(e)) {
            scan_code(&text)
        } else {
            scan_lines(&text)
        };
        let of_file = group_of(file);
        let menu = is_menu(name);
        for v in &mut values {
            let all = words(&v.name);
            let has = |list: &[&str]| all.iter().any(|w| list.contains(&w.as_str()));
            if menu && v.numbers[0].clock {
                // Times of menus: 0:0:0.3
                (v.group, v.amount) = (Group::MenuSpeed, true);
                continue;
            }
            if menu && LAYOUT.contains(&v.name.to_lowercase().as_str()) {
                v.group = Group::Menu;
                continue;
            }
            // The name with what is around it, from the inside out; the name of the file comes last.
            let near = v.place.rsplit('/').find_map(group_of);
            let pair = |deep: usize| {
                let around: Vec<&str> = v.place.rsplit('/').take(deep).collect();
                let all = words(&format!("{} {}", around.join(" "), v.name));
                let any = |list: &[&str]| all.iter().any(|w| list.contains(&w.as_str()));
                PAIRS.iter().find(|p| any(p.1) && any(p.2)).map(|p| p.0)
            };
            let together = pair(1).or_else(|| pair(2));
            v.group = match (group_of(&v.name), near) {
                (Some(own), _) if PAIRS.iter().any(|p| p.0 == own) => own,
                _ if together.is_some() => together.expect("just looked at"),
                // Size of a drop on the windshield, alpha of light in the rain: the place says more.
                (Some(Group::Light | Group::Smoke | Group::Colors), Some(n)) => n,
                (Some(Group::Rain | Group::Water), Some(Group::Drops)) => Group::Drops,
                (Some(own), _) => own,
                (None, Some(n)) => n,
                (None, None) => of_file.unwrap_or(if words(file).iter().any(|w| w == "camera") { Group::Camera } else if menu { Group::Menu } else { Group::Other }),
            };
            // Smoke in the file of the tires is tire smoke.
            if v.group == Group::Smoke && of_file == Some(Group::Grip) && (all.iter().any(|w| w == "smoke") || v.place.to_lowercase().contains("smoke")) {
                v.group = Group::TireSmoke;
            }
            let only_group = !all.is_empty() && all.iter().all(|w| WORDS.iter().any(|(_, l)| l.contains(&w.as_str())));
            v.amount = v.group.scales() && !has(&FIXED) && (only_group || has(&AMOUNT) || has(&QUICK) || ["value", "val"].contains(&v.name.to_lowercase().as_str()));
            // Fog that starts closer is more fog.
            let nearer = v.group == Group::Fog && has(&["start", "near"]) && !has(&["color", "colour"]);
            v.amount |= nearer;
            v.inverse = nearer || v.group == Group::WaterStay && has(&QUICK) && !has(&["time", "duration", "delay", "life", "lifetime"]);
        }
        rules(&end, &mut values);
        let texts = if end.ends_with(".xaml") { scan_texts(&text) } else { Vec::new() };
        let colors = if menu { scan_colors(name, &text) } else { Vec::new() };
        // A line of four numbers is a color there, not four values.
        values.retain(|v| !v.numbers.iter().any(|n| colors.iter().any(|c| c.at.contains(&n.at.start))));
        Ok(Self { name: name.replace('\\', "/"), text, coding, values, colors, texts, layers: Vec::new() })
    }

    pub fn file(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or(&self.name)
    }
    pub fn changed(&self) -> bool {
        !self.layers.is_empty() || self.values.iter().any(Value::changed) || self.colors.iter().any(|c| c.old != c.now) || self.texts.iter().any(|t| t.old != t.now)
    }

    /// Back to the file as it was, except for what was set by hand
    fn rest(&mut self) {
        self.layers.clear();
        for v in self.values.iter_mut().filter(|v| !v.own) {
            v.numbers.iter_mut().for_each(|n| n.now = n.old);
        }
        self.colors.iter_mut().filter(|c| !c.own).for_each(|c| c.now = c.old);
    }

    /// Makes the amounts of each group stronger or weaker and sets the camera.
    pub fn apply(&mut self, factors: &BTreeMap<Group, f64>, camera: &Camera, skin: &Skin) {
        self.rest();
        for v in self.values.iter_mut().filter(|v| v.amount && !v.own) {
            let Some(factor) = factors.get(&v.group).filter(|f| **f != 1.0) else { continue };
            // Shares stay between nothing and everything.
            let share = words(&v.name).iter().any(|w| ["alpha", "opacity", "probability", "chance", "coverage"].contains(&w.as_str()));
            // Kind, amount, size and color in one line: only the amount grows.
            let only = part_of(&v.name);
            for (_, n) in v.numbers.iter_mut().enumerate().filter(|(i, _)| only.is_none_or(|o| o == *i)) {
                n.now = if v.inverse { n.old / factor.max(0.01) } else { n.old * factor };
                if share && (0.0..=1.0).contains(&n.old) {
                    n.now = n.now.min(1.0);
                }
            }
        }
        camera.apply(self);
        skin.apply(self);
    }

    /// The file with its changes
    pub fn write(&self) -> Result<Vec<u8>> {
        let mut edits: Vec<(&Range<usize>, String)> = self.values.iter().flat_map(|v| &v.numbers).filter(|n| n.old != n.now).map(|n| (&n.at, n.text())).chain(self.colors.iter().filter(|c| c.old != c.now).map(|c| (&c.at, c.write()))).collect();
        edits.extend(self.texts.iter().filter(|t| t.old != t.now).map(|t| (&t.at, t.now.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;"))));
        edits.sort_by_key(|e| e.0.start);
        let (mut text, mut at) = (String::with_capacity(self.text.len() + 64), 0);
        for (range, new) in edits {
            text += &self.text[at..range.start];
            text += &new;
            at = range.end;
        }
        text += &self.text[at..];
        for (section, layer) in &self.layers {
            text = add_layer(&text, section, layer)?;
        }
        Ok(match self.coding {
            Coding::Utf8 => text.into_bytes(),
            Coding::Utf8Mark => [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(),
            Coding::Bytes => text.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect(),
            Coding::Utf16(little) => std::iter::once(0xFEFF).chain(text.encode_utf16()).flat_map(|u| if little { u.to_le_bytes() } else { u.to_be_bytes() }).collect(),
            Coding::Bxml => bxml::write(&xml::parse(&text)?)?,
        })
    }

    /// What is different, one line for each value
    pub fn changes(&self) -> Vec<String> {
        let list = |n: &[Number], now: bool| n.iter().map(|n| if now { n.text() } else { n.as_it_was() }).collect::<Vec<_>>().join(" ");
        let mut out: Vec<String> = self.values.iter().filter(|v| v.changed()).map(|v| format!("`{}`: {} from {} to {}", self.file(), v.full(), list(&v.numbers, false), list(&v.numbers, true))).collect();
        out.extend(self.colors.iter().filter(|c| c.old != c.now).map(|c| format!("`{}`: color {} from {} to {}", self.file(), c.name, &self.text[c.at.clone()], c.write())));
        out.extend(self.texts.iter().filter(|t| t.old != t.now).map(|t| format!("`{}`: text \"{}\" is now \"{}\"", self.file(), t.old, t.now)));
        out.extend(self.layers.iter().map(|l| format!("`{}`: new layer in {}", self.file(), l.0)));
        out
    }
}

impl Number {
    fn as_it_was(&self) -> String {
        format!("{:.*}", self.decimals, self.old)
    }
    fn text(&self) -> String {
        // Whole numbers stay whole.
        if self.decimals == 0 && !self.fine {
            return format!("{:.0}", self.now.round());
        }
        let mut digits = self.decimals;
        while digits < 6 && (format!("{:.digits$}", self.now).parse::<f64>().unwrap_or(0.0) - self.now).abs() > self.now.abs() * 1e-3 {
            digits += 1;
        }
        format!("{:.digits$}", self.now)
    }
}

/// Numbers with nothing else between them than spaces and commas
fn numbers(text: &str, start: usize) -> Option<Vec<Number>> {
    let mut out = Vec::new();
    let time: Vec<&str> = text.trim().split(':').collect();
    if let [_, _, seconds] = time[..] && time.iter().all(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit() || b == b'.')) {
        let at = start + text.trim_end().len() - seconds.len();
        let old = seconds.parse().ok()?;
        return Some(vec![Number { at: at..at + seconds.len(), old, now: old, decimals: seconds.split_once('.').map_or(2, |d| d.1.len()), fine: false, clock: true }]);
    }
    let mut at = 0;
    for part in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        if !part.is_empty() {
            let bare = part.strip_suffix(['f', 'F']).unwrap_or(part);
            if !bare.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) || bare.contains(['e', 'E', 'x']) {
                return None;
            }
            let old: f64 = bare.parse().ok().filter(|v: &f64| v.is_finite())?;
            out.push(Number { at: start + at..start + at + bare.len(), old, now: old, decimals: bare.split_once('.').map_or(0, |d| d.1.len()), fine: false, clock: false });
        }
        at += part.len() + text[at + part.len()..].chars().next().map_or(0, char::len_utf8);
    }
    (!out.is_empty() && out.len() <= 64).then_some(out)
}

/// Attributes that give an element its name
const NAMES: [&str; 9] = ["name", "id", "type", "key", "inputtype", "noisetype", "outputtype", "item", "weather"];

fn scan_xml(text: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    // Name of the element that was opened last, and where its text starts
    let mut open: Option<(String, usize)> = None;
    let mut at = 0;
    let value = |place: &[String], name: &str, numbers| Value { place: place.join("/"), name: name.to_owned(), group: Group::Other, amount: false, inverse: false, own: false, numbers };
    while let Some(next) = text[at..].find('<') {
        let start = at + next;
        let rest = &text[start..];
        let skip = |end: &str| rest.find(end).map_or(text.len(), |e| start + e + end.len());
        if rest.starts_with("<!--") {
            at = skip("-->");
            continue;
        } else if rest.starts_with("<![CDATA[") {
            at = skip("]]>");
            continue;
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            at = skip(">");
            continue;
        } else if rest.starts_with("</") {
            if let Some((name, from)) = open.take()
                && let Some(numbers) = numbers(&text[from..start], from)
            {
                out.push(value(&stack[..stack.len().saturating_sub(1)], &name, numbers));
            }
            stack.pop();
            at = skip(">");
            continue;
        }
        // An element with its attributes
        let bytes = text.as_bytes();
        let mut i = start + 1;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && !b"/>".contains(&bytes[i]) {
            i += 1;
        }
        let element = text[start + 1..i].to_owned();
        let mut attributes: Vec<(&str, Range<usize>)> = Vec::new();
        let mut closed = false;
        while i < bytes.len() {
            match bytes[i] {
                b'>' => {
                    i += 1;
                    break;
                }
                b'/' => {
                    closed = true;
                    i += 1;
                }
                c if c.is_ascii_whitespace() => i += 1,
                _ => {
                    let from = i;
                    while i < bytes.len() && !b"=>/".contains(&bytes[i]) && !bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    let name = &text[from..i];
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if bytes.get(i) != Some(&b'=') {
                        // Not XML as it should be; go on behind it.
                        i = i.max(from + 1);
                        continue;
                    }
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    let Some(&quote) = bytes.get(i).filter(|q| b"\"'".contains(q)) else { continue };
                    let Some(length) = text[i + 1..].find(quote as char) else { return out };
                    attributes.push((name, i + 1..i + 1 + length));
                    i += length + 2;
                }
            }
        }
        let titles: Vec<&str> = attributes.iter().filter(|a| NAMES.contains(&a.0.to_lowercase().as_str())).map(|a| &text[a.1.clone()]).filter(|t| t.parse::<f64>().is_err() && !t.is_empty() && t.len() < 80).collect();
        let label = if titles.is_empty() { element.clone() } else { format!("{element} {}", titles.join(" ")) };
        // The game changes these itself while it runs.
        let alive = attributes.iter().any(|a| a.0.eq_ignore_ascii_case("isdynamic") && &text[a.1.clone()] == "1");
        for (name, range) in &attributes {
            let small = name.to_lowercase();
            if alive || NAMES.contains(&small.as_str()) || small.starts_with("xmlns") || small.starts_with("num") && small.ends_with("layers") || small == "version" || small == "isdynamic" {
                continue;
            }
            if let Some(numbers) = numbers(&text[range.clone()], range.start) {
                if ["value", "val", "v"].contains(&small.as_str()) {
                    out.push(value(&stack, &label, numbers));
                } else {
                    stack.push(label.clone());
                    out.push(value(&stack, name, numbers));
                    stack.pop();
                }
            }
        }
        open = None;
        if !closed {
            stack.push(label);
            open = (!alive).then_some((element, i));
        }
        at = i.max(start + 1);
    }
    out
}

fn scan_lines(text: &str) -> Vec<Value> {
    let (mut out, mut section, mut at) = (Vec::new(), String::new(), 0);
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let end = ["#", ";", "//"].iter().filter_map(|c| line.find(c)).min().unwrap_or(line.len());
        let body = &line[..end];
        let trimmed = body.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            section = name.trim().to_owned();
            continue;
        }
        let from = body.len() - body.trim_start().len();
        let Some(split) = body[from..].find(|c: char| c.is_whitespace() || c == '=').map(|s| s + from) else { continue };
        let key = &body[from..split];
        if key.is_empty() || key.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) {
            continue;
        }
        let values = split + (body[split..].len() - body[split..].trim_start_matches(|c: char| c.is_whitespace() || c == '=').len());
        if let Some(numbers) = numbers(&body[values..], start + values) {
            // FollowLowCam\Spring\YRotSpringK and rain.NumberParticles
            let (place, name) = match key.rsplit_once('\\').or_else(|| key.rsplit_once('.')) {
                Some((a, b)) if !a.is_empty() && !b.is_empty() => (a.replace(['\\', '.'], "/"), b),
                _ => (section.clone(), key),
            };
            out.push(Value { place, name: name.to_owned(), group: Group::Other, amount: false, inverse: false, own: false, numbers });
        }
    }
    out
}

/// JSON, units of the truck games, Lua, style sheets and configs: a name, `:` or `=` or `[] =`, and numbers
fn scan_code(text: &str) -> Vec<Value> {
    let bytes = text.as_bytes();
    let (mut out, mut stack, mut i) = (Vec::new(), Vec::<String>::new(), 0);
    // The last name, and where the text behind its sign starts
    let (mut name, mut last) = (String::new(), 0..0);
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.' || b >= 0x80;
    let number = |from: usize| -> usize {
        let mut e = from;
        while e < bytes.len() && (bytes[e].is_ascii_digit() || b"+-.".contains(&bytes[e])) {
            e += 1;
        }
        e
    };
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => i = text[i..].find('\n').map_or(bytes.len(), |n| i + n),
            b'-' if text[i..].starts_with("--") && text[..i].trim_end_matches([' ', '\t']).ends_with(['\n', ';', ',', '}']) => i = text[i..].find('\n').map_or(bytes.len(), |n| i + n),
            b'/' if bytes.get(i + 1) == Some(&b'*') => i = text[i..].find("*/").map_or(bytes.len(), |n| i + n + 2),
            b'{' => {
                stack.push(std::mem::take(&mut name));
                i += 1;
            }
            b'}' => {
                stack.pop();
                i += 1;
            }
            q @ (b'"' | b'\'') => {
                let Some(end) = text[i + 1..].find(['\n', q as char]).filter(|e| bytes[i + 1 + e] == q) else {
                    i += 1;
                    continue;
                };
                last = i + 1..i + 1 + end;
                name = text[last.clone()].to_owned();
                i += end + 2;
            }
            c if word(c) && !c.is_ascii_digit() && c != b'-' && c != b'.' => {
                let from = i;
                while i < bytes.len() && word(bytes[i]) {
                    i += 1;
                }
                last = from..i;
                name = text[from..i].to_owned();
            }
            b':' | b'=' => {
                i += 1;
                let mut at = i + (text[i..].len() - text[i..].trim_start_matches([' ', '\t', '[', '(', '{', '"']).len());
                let start = at;
                while at < bytes.len() && (bytes[at].is_ascii_digit() || b"+-.".contains(&bytes[at])) {
                    let e = number(at);
                    let gap = text[e..].len() - text[e..].trim_start_matches([' ', ',', ';', '\t']).len();
                    let more = bytes.get(e + gap).is_some_and(|b| b.is_ascii_digit() || b"+-.".contains(b)) && !text[e..e + gap].contains(';');
                    at = e;
                    if !more {
                        break;
                    }
                    at += gap;
                }
                // Units such as px may follow; a letter that belongs to the number may not.
                let clean = bytes.get(at).is_none_or(|b| !b.is_ascii_alphabetic() || text[at..].starts_with("px") || text[at..].starts_with("em") || (*b == b'f' && !bytes.get(at + 1).is_some_and(u8::is_ascii_alphanumeric)));
                if at > start && clean && !last.is_empty() && let Some(numbers) = numbers(&text[start..at], start) {
                    out.push(Value { place: stack.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("/"), name: name.clone(), group: Group::Other, amount: false, inverse: false, own: false, numbers });
                    i = at;
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// What the numbers of a line in San Andreas' timecyc.dat are, and how many belong together
const HOURS: [(&str, usize); 28] = [
    ("AmbientLight", 3), ("AmbientLightObjects", 3), ("DirectLight", 3), ("SkyTopColor", 3), ("SkyBottomColor", 3), ("SunCoreColor", 3), ("SunCoronaColor", 3), ("SunSize", 1), ("SunSpriteSize", 1), ("SunSpriteBrightness", 1),
    ("ShadowStrength", 1), ("LightShadowStrength", 1), ("PoleShadowStrength", 1), ("FarClip", 1), ("FogStart", 1), ("LightOnGround", 1), ("LowCloudsColor", 3), ("BottomCloudsColor", 3), ("WaterColor", 4),
    ("TintColor1", 4), ("TintColor2", 4), ("CloudAlpha", 1), ("HighlightMinIntensity", 1), ("WaterFogAlpha", 1), ("DirectLightMultiplier", 1), ("", 0), ("", 0), ("", 0),
];

/// Light and sky of San Andreas: a line for an hour, a comment in front of each weather
fn scan_hours(text: &str) -> Vec<Value> {
    let (mut out, mut weather, mut hour, mut at) = (Vec::new(), String::new(), 0, 0);
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        if let Some(c) = line.trim_start().strip_prefix("//") {
            let name = c.trim_matches(|c: char| c == '/' || c.is_whitespace());
            if name.bytes().any(|b| b == b'_') || name.to_uppercase() == name && name.len() > 4 {
                (weather, hour) = (name.split_whitespace().next().unwrap_or("").to_owned(), 0);
            }
            continue;
        }
        let Some(all) = numbers(line.trim_end(), start).filter(|n| n.len() >= 40) else { continue };
        hour += 1;
        let mut i = 0;
        for (name, count) in HOURS.iter().filter(|h| h.1 > 0) {
            if let Some(part) = all.get(i..i + count) {
                out.push(Value { place: format!("{weather}/line {hour}"), name: (*name).to_owned(), group: Group::Other, amount: false, inverse: false, own: false, numbers: part.to_vec() });
            }
            i += count;
        }
    }
    out
}

// ------------------------------------------------------------ camera

/// Keys of CameraSettings.ini and what they do
const CAMERA_KEYS: [(&str, &str); 22] = [
    ("FOV", "How much the camera sees, in degrees up and down. Larger is wider and feels faster."),
    ("MinFOV", "The narrowest the view can get, in degrees."),
    ("MaxFOV", "The widest the view can get, in degrees."),
    ("HeightMinAboveGround", "Lowest height of the camera above the road, in meters. Change it together with the highest height."),
    ("HeightMaxAboveGround", "Highest height of the camera above the road, in meters."),
    ("HeightOffsetGlobal", "Moves the camera up or down for every car, in meters."),
    ("RadiusOffsetGlobal", "Moves the camera away from the car or closer to it, in meters."),
    ("TargetYOffsetGlobal", "The height of the point the camera looks at, in meters."),
    ("YRotSpringK", "How fast the camera swings behind the car in a corner. Smaller shows more of the side in a drift."),
    ("YRotSpringD", "How much the swing is calmed. Larger swings over less."),
    ("HeightSpringK", "How closely the camera follows bumps. Smaller is calmer."),
    ("HeightSpringD", "How fast the camera stops moving up and down."),
    ("CamNearClip", "What is closer than this is not drawn, in meters."),
    ("CamFarClip", "What is further away than this is not drawn, in meters."),
    ("DefaultOffsetFromSteeringWheelX", "Seat to the left or right, in meters."),
    ("DefaultOffsetFromSteeringWheelY", "Seat up or down, in meters."),
    ("DefaultOffsetFromSteeringWheelZ", "Seat forward or back, in meters."),
    ("CamYOffset", "Height of the camera on the car, in meters."),
    ("CamZOffset", "Camera further forward or back, in meters."),
    ("RestHeightAboveGround", "Height of the bumper camera above the road, in meters."),
    ("BoundaryCylinderRadius", "How far you can move away from the car in photo mode, in meters."),
    ("BoundaryCeilingHeight", "How high you can go in photo mode, in meters."),
];

/// Changes of the cameras of a Forza game, in degrees and meters
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Camera {
    /// Chase cameras, cockpit, hood and bumper
    pub fov: [f64; 3],
    pub height: f64,
    pub distance: f64,
    /// Where a chase camera looks to, up and down
    pub aim: f64,
    /// Shaking and swaying, 1 as it is
    pub shake: f64,
    /// Wider with speed, 1 as it is
    pub speed: f64,
    /// Degrees a chase camera looks into the corner while the car slides
    pub drift: f64,
    /// Degrees the picture leans in a corner
    pub lean: f64,
    /// Forces and bumps that push the camera, 1 as it is
    pub push: f64,
    /// Place of the eyes in the cockpit, in meters: right, up, back
    pub seat: [f64; 3],
    /// The hood camera: up, forward in meters
    pub hood: [f64; 2],
    pub feel: Feel,
    /// Photo mode without walls: further away, higher, and deeper zoom
    pub photo: bool,
}

/// Movements of a head that the game does not have, each 0 for off to 3
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Feel {
    /// Back under power, forward under braking
    pub force: f64,
    /// A short knock when you press the throttle or the brake
    pub jolt: f64,
    /// Trembling at high speed
    pub speed: f64,
    /// Up and down with the breath, and slowly to the sides
    pub breath: f64,
    pub sway: f64,
    /// Trembling when the wheels lock
    pub abs: f64,
    /// Leaning into corners
    pub corner: f64,
}

impl Feel {
    /// Layers for the seat of the driver. On the hood everything is a fifth weaker.
    fn layers(&self, part: f64) -> Vec<String> {
        let mut out = Vec::new();
        let mut add = |by: f64, l: Layer| {
            if by != 0.0 {
                let l = Layer { by: l.by.map(|v| v * by * part), ..l };
                out.push(l.text());
            }
        };
        let spring = |k: f64, d: f64| Some((k, d));
        add(self.force, Layer { input: "Gs_Longitudinal", output: "CarSpaceXYZOffset", by: [0.0, 0.0, -0.05], range: [-1.5, 1.5], curve: Some(1.5), spring: spring(30.0, 0.9), ..Layer::default() });
        add(self.force, Layer { input: "Gs_Longitudinal", output: "CarSpaceYPROffset", by: [0.0, -1.6, 0.0], range: [-1.5, 1.5], curve: Some(1.5), spring: spring(22.0, 0.8), ..Layer::default() });
        add(self.jolt, Layer { input: "Gs_Longitudinal", output: "CarSpaceYPROffset", by: [0.0, -3.0, 0.0], range: [-2.0, 2.0], curve: Some(2.0), spring: spring(60.0, 0.45), change: true, ..Layer::default() });
        add(self.corner, Layer { input: "Gs_Lateral", output: "CameraSpaceYPROffset", by: [0.0, 0.0, 2.2], range: [-1.5, 1.5], curve: Some(1.5), spring: spring(12.0, 1.0), ..Layer::default() });
        add(self.corner, Layer { input: "Gs_Lateral", output: "CarSpaceXYZOffset", by: [-0.03, 0.0, 0.0], range: [-1.5, 1.5], curve: Some(1.5), spring: spring(12.0, 1.0), ..Layer::default() });
        add(self.speed, Layer { input: "SpeedMPH", output: "CameraSpaceYPROffset", noise: Some(("Perlin", 24.0, 3.1)), by: [0.02, 0.14, 0.04], range: [0.0, 250.0], curve: Some(220.0), ..Layer::default() });
        // Three waves of different length never repeat together.
        for (n, (often, high)) in [(0.24, 0.0035), (0.37, 0.0018), (0.11, 0.0022)].into_iter().enumerate() {
            add(self.breath, Layer { input: "ConstantOne", output: "CarSpaceXYZOffset", noise: Some(("Sin", often * std::f64::consts::TAU, n as f64 * 1.7)), by: [0.0, high, 0.0], range: [0.0, 1.0], ..Layer::default() });
        }
        add(self.sway, Layer { input: "ConstantOne", output: "CameraSpaceYPROffset", noise: Some(("Perlin", 0.3, 5.7)), by: [0.55, 0.3, 0.2], range: [0.0, 1.0], ..Layer::default() });
        add(self.abs, Layer { input: "Slip_Longitudinal", output: "CameraSpaceYPROffset", noise: Some(("Simplex", 20.0, 9.3)), by: [0.0, 0.3, 0.05], range: [-4.0, 0.0], curve: Some(2.0), ..Layer::default() });
        out
    }
}

/// One movement of `CameraPhysics.xml`
#[derive(Default)]
struct Layer {
    input: &'static str,
    output: &'static str,
    /// Kind, how often, and where it starts
    noise: Option<(&'static str, f64, f64)>,
    by: [f64; 3],
    range: [f64; 2],
    /// Little at first, everything from here on, and the same to the other side
    curve: Option<f64>,
    spring: Option<(f64, f64)>,
    /// How fast the input changes counts instead of its value
    change: bool,
}

impl Layer {
    /// The attributes in the order the game writes them
    fn text(&self) -> String {
        use std::fmt::Write;
        let mut t = format!(
            "<Layer Enabled=\"1\" LocationType=\"All\" InputType=\"{}\" NoiseType=\"{}\" OutputType=\"{}\" InputTakeDerivative=\"{}\" InputClampMin=\"{:.6}\" InputClampMax=\"{:.6}\" InputMagAttackDecay=\"0\"",
            self.input, self.noise.map_or("None", |n| n.0), self.output, u8::from(self.change), self.range[0], self.range[1]
        );
        if let Some((_, often, seed)) = self.noise {
            let _ = write!(t, " InputToNoiseFreqMapping=\"Linear\" NoiseFreq=\"{often:.6}\" NoiseSeed=\"{seed:.6}\" NoiseOutputRangeMin=\"-1.000000\" NoiseOutputRangeMax=\"1.000000\"");
        }
        if let Some(most) = self.curve {
            let _ = write!(t, " InputToParamMapping=\"ThreePoint\"");
            for (i, (x, y)) in [(0.0, 0.0), (most * 0.5, 0.6), (most, 1.0)].into_iter().enumerate() {
                let _ = write!(t, " InputToParamCurveInput{i}=\"{x:.6}\" InputToParamCurveOutput{i}=\"{y:.6}\"");
            }
            t += " InputToParamCurveMirrored=\"1\"";
        } else {
            t += " InputToParamMapping=\"Linear\"";
        }
        let _ = write!(t, " Param.x=\"{:.6}\" Param.y=\"{:.6}\" Param.z=\"{:.6}\" Param.w=\"0.000000\"", self.by[0], self.by[1], self.by[2]);
        t + &self.spring.map_or_else(|| " Sprung=\"0\" />".into(), |(k, d)| format!(" Sprung=\"1\" SpringK=\"{k:.6}\" SpringDPercent=\"{d:.6}\" />"))
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self { push: 1.0, seat: [0.0; 3], hood: [0.0; 2], feel: Feel::default(), fov: [0.0; 3], height: 0.0, distance: 0.0, aim: 0.0, shake: 1.0, speed: 1.0, drift: 0.0, lean: 0.0, photo: false }
    }
}

const CHASE: [&str; 2] = ["FollowCam", "FollowCam2"];

impl Camera {
    fn apply(&self, sheet: &mut Sheet) {
        if *self == Self::default() {
            return;
        }
        let settings = sheet.file().eq_ignore_ascii_case("CameraSettings.ini");
        let physics = sheet.file().eq_ignore_ascii_case("CameraPhysics.xml");
        if settings {
            for v in sheet.values.iter_mut().filter(|v| !v.own) {
                if self.photo {
                    let wide = match v.name.as_str() {
                        "MaxHeight" | "BoundaryCylinderRadius" | "BoundaryCeilingHeight" | "BoundaryFloorDepth" => Some(20.0),
                        "CollisionSphereRadius" | "CarBoundingBoxHorizontalExpansion" | "CarBoundingBoxVerticalExpansion" | "MinFOVPhotoMode" => Some(0.1),
                        _ => None,
                    };
                    if let Some(wide) = wide {
                        v.numbers.iter_mut().for_each(|n| n.now = n.old * wide);
                        continue;
                    }
                }
                let place = v.place.to_lowercase();
                let kind = if place.starts_with("follow") && !place.contains("split") { 0 } else if place.starts_with("cockpit") || place.starts_with("driver") { 1 } else if place.starts_with("hood") || place.starts_with("bumper") { 2 } else { continue };
                let add = match v.name.as_str() {
                    "FOV" | "MinFOV" | "MaxFOV" => self.fov[kind],
                    "TargetYOffsetGlobal" if kind == 0 => self.aim,
                    // The wheel is in front of the driver, so back is minus.
                    "DefaultOffsetFromSteeringWheelX" => self.seat[0],
                    "DefaultOffsetFromSteeringWheelY" => self.seat[1],
                    "DefaultOffsetFromSteeringWheelZ" => -self.seat[2],
                    "CamYOffset" if place.starts_with("hood") => self.hood[0],
                    "CamZOffset" if place.starts_with("hood") => self.hood[1],
                    _ => continue,
                };
                let degrees = v.name.ends_with("FOV");
                for n in &mut v.numbers {
                    n.now = if degrees { (n.old + add).clamp(10.0, 150.0) } else { n.old + add };
                }
            }
        }
        if physics {
            for v in sheet.values.iter_mut().filter(|v| !v.own && v.name.starts_with("Param.")) {
                let layer = v.place.rsplit('/').next().unwrap_or("").to_owned();
                let factor = if layer.contains("SpeedMPH") && layer.ends_with(" FOV") { self.speed } else if layer.contains("HeadTracking") || layer.ends_with("FOV") || !layer.contains("YPR") && !layer.contains("XYZ") { continue } else if noisy(&layer) { self.shake } else { self.push };
                v.numbers.iter_mut().for_each(|n| n.now = n.old * factor);
            }
            // Many cars have a camera of their own in the database. A layer moves that one as well.
            for section in CHASE {
                if self.height != 0.0 || self.distance != 0.0 {
                    sheet.layers.push((section.into(), Layer { input: "ConstantOne", output: "CarSpaceXYZOffset", by: [0.0, self.height, -self.distance], range: [0.0, 1.0], ..Layer::default() }.text()));
                }
                if self.drift != 0.0 {
                    sheet.layers.push((section.into(), Layer { input: "Slip_Lateral", output: "CameraSpaceYPROffset", by: [self.drift, 0.0, 0.0], range: [-8.0, 8.0], curve: Some(8.0), spring: Some((10.0, 1.0)), ..Layer::default() }.text()));
                }
            }
            for (section, part) in [("DriverCam", 1.0), ("Hood", 0.8)] {
                sheet.layers.extend(self.feel.layers(part).into_iter().map(|l| (section.to_owned(), l)));
            }
            if self.lean != 0.0 {
                for section in ["FollowCam", "FollowCam2", "DriverCam"] {
                    sheet.layers.push((section.into(), Layer { input: "Gs_Lateral", output: "CameraSpaceYPROffset", by: [0.0, 0.0, self.lean], range: [-1.5, 1.5], curve: Some(1.5), spring: Some((10.0, 1.0)), ..Layer::default() }.text()));
                }
            }
        }
    }
}

/// Puts a layer at the end of a section and counts it.
fn add_layer(text: &str, section: &str, layer: &str) -> Result<String> {
    let missing = || crate::Error(format!("CameraPhysics.xml has no section {section}"));
    let start = text.match_indices(&format!("<{section}")).map(|m| m.0).find(|m| text[m + section.len() + 1..].starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/')).ok_or_else(missing)?;
    let head = start + text[start..].find('>').ok_or_else(missing)?;
    if text[..head].ends_with('/') {
        return Err(missing());
    }
    let end = head + text[head..].find(&format!("</{section}>")).ok_or_else(missing)?;
    let count = text[head..end].matches("<Layer ").count() + 1;
    let mut opening = text[start..head].to_owned();
    if let Some(n) = opening.find("NumLayers=\"") {
        let from = n + 11;
        let to = from + opening[from..].find('"').ok_or_else(missing)?;
        opening.replace_range(from..to, &count.to_string());
    }
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let line = text[..end].rfind('\n').map_or(end, |l| l + 1);
    let outer = if text[line..end].trim().is_empty() { &text[line..end] } else { "" };
    let inner = text[head..end].rfind("<Layer ").map(|l| head + l).and_then(|l| text[..l].rfind('\n').map(|s| &text[s + 1..l])).filter(|i| i.trim().is_empty()).map_or_else(|| format!("{outer}  "), str::to_owned);
    let before = text[head..end - outer.len()].trim_end_matches([' ', '\t']);
    Ok(format!("{}{opening}{before}{}{inner}{layer}{ending}{outer}{}", &text[..start], if before.ends_with('\n') { "" } else { ending }, &text[end..]))
}

/// A ready setting: name, what it does, and how strong each group gets
pub type Preset = (&'static str, &'static str, &'static [(Group, f64)]);
pub const PRESETS: [Preset; 20] = [
    ("More rain", "Denser rain with more drops on the glass", &[(Group::Rain, 2.0), (Group::Drops, 1.8), (Group::Splash, 1.5)]),
    ("Storm", "Heavy rain, wind, lightning and deep puddles", &[(Group::Rain, 3.5), (Group::Drops, 3.0), (Group::WaterStay, 2.0), (Group::Splash, 2.5), (Group::Wind, 2.0), (Group::Lightning, 2.0), (Group::Water, 1.5), (Group::Fog, 1.4)]),
    ("Stays wet", "Water stays on the car for long", &[(Group::WaterStay, 4.0), (Group::Drops, 1.3)]),
    ("More snow", "Twice the flakes, and more behind the wheels", &[(Group::Snow, 2.0), (Group::SnowSpray, 1.8)]),
    ("Blizzard", "Thick snow in strong wind", &[(Group::Snow, 4.0), (Group::SnowSpray, 3.0), (Group::Wind, 2.5), (Group::Fog, 1.8)]),
    ("Dry", "Hardly any rain, no drops", &[(Group::Rain, 0.2), (Group::Drops, 0.0), (Group::WaterStay, 0.2), (Group::Water, 0.3)]),
    ("Clear air", "Less fog and haze", &[(Group::Fog, 0.3)]),
    ("Bright headlights", "Lamps that light up the road", &[(Group::Headlights, 1.8)]),
    ("Golden light", "Stronger sun and richer colors", &[(Group::Light, 1.25), (Group::Colors, 1.1)]),
    ("Drift show", "Thick tire smoke, and flames from the exhaust", &[(Group::TireSmoke, 3.0), (Group::Backfire, 2.0)]),
    ("Rally", "Dirt, mud and gravel fly", &[(Group::DirtSpray, 2.5), (Group::Dirt, 2.0), (Group::SnowSpray, 2.0), (Group::Splash, 1.8)]),
    ("Fire", "More, larger and longer backfire", &[(Group::Backfire, 2.5), (Group::ExhaustSmoke, 1.5)]),
    ("Always clean", "No dirt on the car", &[(Group::Dirt, 0.0)]),
    ("Calm camera", "No shaking", &[(Group::Shake, 0.0)]),
    ("Quick menus", "Menus open at once", &[(Group::MenuSpeed, 0.1)]),
    ("Sharp wheels", "Rims without blur", &[(Group::WheelBlur, 0.0)]),
    ("Loud turbo", "Turbo, whine and misfires are louder", &[(Group::TurboSound, 1.8), (Group::Whine, 1.5), (Group::BackfireSound, 1.6)]),
    ("Quiet gearbox", "No whine", &[(Group::Whine, 0.0)]),
    ("Empty streets", "Hardly any traffic", &[(Group::Traffic, 0.2)]),
    ("More frames", "Fewer particles everywhere", &[(Group::Smoke, 0.5), (Group::TireSmoke, 0.6), (Group::DirtSpray, 0.5), (Group::SnowSpray, 0.5), (Group::Splash, 0.6)]),
];

#[cfg(test)]
mod tests {
    use super::*;

    const CAR: &str = "<?xml version=\"1.0\"?>\r\n<GlobalCarAttributes version=\"3\">\r\n  <!-- rain 5 -->\r\n  <Rain SpawnRate=\"100\" DropSize='0.50' TerrainId=\"7\">\r\n    <Windshield><DropletCount>40</DropletCount><Color r=\"1\" g=\"1\" b=\"1\"/></Windshield>\r\n  </Rain>\r\n  <Backfire Probability=\"0.4\" Duration=\"0.25\"/>\r\n  <Training Speed=\"3\"/>\r\n</GlobalCarAttributes>\r\n";

    fn with(name: &str, text: &str, list: &[(Group, f64)], camera: Camera) -> (Sheet, String) {
        let mut s = Sheet::read(name, text.as_bytes()).unwrap();
        s.apply(&list.iter().copied().collect(), &camera, &Skin::default());
        let text = String::from_utf8(s.write().unwrap()).unwrap();
        (s, text)
    }

    /// With the folder of real camera files in TORQSMITH_CAMERA
    #[test]
    fn real_cameras() {
        let Ok(folder) = std::env::var("TORQSMITH_CAMERA") else { return };
        let read = |f: &str| std::fs::read(format!("{folder}/{f}")).unwrap();
        let calm = Camera { shake: 0.0, push: 0.5, lean: 2.0, distance: 1.0, seat: [0.01, 0.02, 0.05], hood: [0.05, 0.1], feel: Feel { force: 1.0, jolt: 1.0, speed: 1.0, breath: 1.0, sway: 1.0, abs: 1.0, corner: 1.0 }, ..Camera::default() };
        let mut s = Sheet::read("CameraPhysics.xml", &read("CameraPhysics.xml")).unwrap();
        assert_eq!(s.write().unwrap(), read("CameraPhysics.xml"));
        let mut groups: BTreeMap<String, usize> = BTreeMap::new();
        s.values.iter().for_each(|v| *groups.entry(format!("{:?}", v.group)).or_default() += 1);
        println!("{groups:?}");
        s.apply(&[(Group::Water, 5.0)].into(), &calm, &Skin::default());
        let text = String::from_utf8(s.write().unwrap()).unwrap();
        xml::parse(&text).unwrap();
        for section in ["FollowCam", "FollowCam2", "DriverCam", "Hood"] {
            let from = text.find(&format!("<{section} NumLayers=\"")).unwrap();
            let end = from + text[from..].find(&format!("</{section}>")).unwrap();
            assert!(text[from..].starts_with(&format!("<{section} NumLayers=\"{}\"", text[from..end].matches("<Layer ").count())), "{}", &text[from..from + 40]);
            println!("{section}: {}", text[from..end].matches("<Layer ").count());
        }
        let mut s = Sheet::read("CameraSettings.ini", &read("CameraSettings.ini")).unwrap();
        s.apply(&BTreeMap::new(), &calm, &Skin::default());
        println!("{:?}", s.changes());
        assert!(s.changes().len() == 5 && s.changes()[4].ends_with("to -0.05"));
    }

    #[test]
    fn files_with_rules() {
        let tire = "<D><Surface Name=\"Asphalt_Dry\"><Effect Name=\"Surface_Smoke\" MinTyreTemperatureForSmoke=\"0.02\" /><Effect Name=\"Surface_Offroad_Master\"><Attribute Name=\"DustRGBDepth\" Type=\"vec4\" Value=\"0.26, 0.17, 0.11, 0.12\" /></Effect></Surface></D>";
        let (_, text) = with("TireEffectsDefinitions.xml", tire, &[(Group::TireSmoke, 2.0), (Group::DirtSpray, 2.0)], Camera::default());
        assert!(text.contains("\"0.01\"") && text.contains("0.26, 0.17, 0.11, 0.24"), "{text}");
        let s = Sheet::read("GameTunableSettings.ini", b"CheatDetection\\MinInputsPerLap 10\nHUD\\CarLabelMaxDistance 110\n").unwrap();
        assert!(s.values.len() == 1 && s.values[0].name == "CarLabelMaxDistance");
        let (_, text) = with("DeformableTerrain.xml", "<T><Snow MaxDepth=\"0.2\" MapResolution=\"512\" /></T>", &[(Group::SnowDepth, 4.0)], Camera::default());
        assert!(text.contains("\"0.8\"") && text.contains("512"), "{text}");
    }

    #[test]
    fn names_are_understood() {
        assert_eq!(words("RainDrop_Count2"), ["rain", "drop", "count"]);
        assert_eq!(words("postfx_vignette_intensity"), ["postfx", "vignette", "intensity"]);
        assert_eq!(words("MinFOVPhotoMode"), ["min", "fov", "photo", "mode"]);
        assert_eq!(group_of("TerrainScale"), None);
        assert_eq!(group_of("Training"), None);
    }

    #[test]
    fn only_the_amount_grows() {
        for (name, at) in [("Attribute DustRGBDepth vec4", 3), ("Attribute DebrisTypeAmountSizeColour vec4", 1), ("GrassAmountSize", 0), ("MudTypeAmountSizeDepth", 1)] {
            assert_eq!(part_of(name), Some(at), "{name}");
        }
        assert_eq!(part_of("EmissionRate"), None);
    }

    #[test]
    fn map_and_words() {
        let map = "<A><Resource key=\"color_undiscovered_road_color\" r=\"128\" g=\"128\" b=\"128\" a=\"255\"/><Resource key=\"range\" max=\"3\"/></A>";
        let mut s = Sheet::read("MapIncludeMainRoads.xml", map.as_bytes()).unwrap();
        assert!(s.colors.len() == 1 && s.colors[0].is_map() && s.colors[0].name == "color_undiscovered_road_color");
        // The look of the menus leaves the map alone.
        s.apply(&BTreeMap::new(), &Camera::default(), &Skin { solid: 0.2, accent: Some([1, 2, 3]), dark: true, ..Skin::default() });
        assert!(!s.changed());
        s.colors[0].now = [255, 0, 40, 255];
        assert_eq!(String::from_utf8(s.write().unwrap()).unwrap(), map.replace("r=\"128\" g=\"128\" b=\"128\"", "r=\"255\" g=\"0\" b=\"40\""));
        let scene = "<Grid><!-- <T Text=\"old\"/> --><T Text=\"Select &amp; go\" d:Text=\"no\"/><T Text=\"{Binding A}\"/></Grid>";
        let mut s = Sheet::read("UI/A.xaml", scene.as_bytes()).unwrap();
        assert!(s.texts.len() == 1 && s.texts[0].old == "Select & go");
        s.texts[0].now = "Los <jetzt>".into();
        assert_eq!(String::from_utf8(s.write().unwrap()).unwrap(), scene.replace("Select &amp; go", "Los &lt;jetzt&gt;"));
    }

    #[test]
    fn only_wanted_values_change() {
        let (s, same) = with("GlobalCarAttributes.xml", CAR, &[], Camera::default());
        assert!(same == CAR && !s.changed());
        let (s, text) = with("GlobalCarAttributes.xml", CAR, &[(Group::Rain, 2.0), (Group::Drops, 1.5), (Group::Backfire, 3.0)], Camera::default());
        let wanted = CAR.replace("\"100\"", "\"200\"").replace("'0.50'", "'1.00'").replace(">40<", ">60<").replace("\"0.4\"", "\"1.0\"").replace("\"0.25\"", "\"0.75\"");
        assert_eq!(text, wanted);
        assert!(s.changes().iter().any(|c| c.contains("SpawnRate from 100 to 200")), "{:?}", s.changes());
    }

    #[test]
    fn own_values_stay() {
        let mut s = Sheet::read("a.xml", CAR.as_bytes()).unwrap();
        let v = s.values.iter_mut().find(|v| v.name == "SpawnRate").unwrap();
        (v.own, v.numbers[0].now) = (true, 123.0);
        s.apply(&[(Group::Rain, 9.0)].into(), &Camera::default(), &Skin::default());
        assert!(String::from_utf8(s.write().unwrap()).unwrap().contains("SpawnRate=\"123\""));
    }

    #[test]
    fn lines_and_keyframes() {
        let dat = "# rain.NumberParticles 1\nrain.NumberParticles\t\t16384\nrain.UseLitShader 1\nsnow.density 0.5 # half\ncar.headlight.day.emissive.on 20.0\n";
        let (_, text) = with("visualsettings.dat", dat, &[(Group::Rain, 2.0), (Group::Snow, 3.0)], Camera::default());
        assert_eq!(text, dat.replace("16384", "32768").replace("0.5 #", "1.5 #"));
        let cycle = "<timecycle><cycle name=\"RAIN\"><fog_density>0.1 0.2, 0.4</fog_density><sky_dir>1 2 3</sky_dir></cycle></timecycle>";
        let (_, text) = with("w_rain.xml", cycle, &[(Group::Fog, 0.5)], Camera::default());
        assert_eq!(text, cycle.replace("0.1 0.2, 0.4", "0.05 0.1, 0.2"));
    }

    #[test]
    fn camera_files() {
        let ini = "FollowLowCam\\FOV 48.5\r\nFollowLowCam\\FOVRatio 1\r\nCockpitCam\\FOV 62\r\nFollowLowCam\\TargetYOffsetGlobal 0.5\r\n";
        let camera = Camera { fov: [10.0, 5.0, 0.0], height: 0.4, distance: 1.0, speed: 0.0, lean: 2.0, ..Camera::default() };
        let (_, text) = with("mediapc/camera/CameraSettings.ini", ini, &[], camera);
        assert_eq!(text, ini.replace("48.5", "58.5").replace("62", "67"));
        let xml = "<CameraPhysics>\r\n  <FollowCam NumLayers=\"1\">\r\n    <Layer Enabled=\"1\" InputType=\"SpeedMPH\" NoiseType=\"None\" OutputType=\"FOV\" Param.x=\"12.000000\" />\r\n  </FollowCam>\r\n  <FollowCam2 NumLayers=\"0\">\r\n  </FollowCam2>\r\n  <DriverCam NumLayers=\"0\">\r\n  </DriverCam>\r\n</CameraPhysics>\r\n";
        let (_, text) = with("CameraPhysics.xml", xml, &[], camera);
        let root = xml::parse(&text).unwrap();
        let near = root.child("FollowCam").unwrap();
        assert_eq!((near.attribute("NumLayers"), near.children.len()), (Some("3"), 3));
        assert_eq!(near.children[0].attribute("Param.x"), Some("0.000000"));
        assert_eq!((near.children[1].attribute("Param.y"), near.children[1].attribute("Param.z")), (Some("0.400000"), Some("-1.000000")));
        assert_eq!(root.child("DriverCam").unwrap().attribute("NumLayers"), Some("1"));
        assert!(!text.replace("\r\n", "").contains('\n') && text.ends_with("  </DriverCam>\r\n</CameraPhysics>\r\n"), "{text}");
    }

    #[test]
    fn other_codings() {
        let node = xml::parse("<Weather><Rain Density=\"0.5\" /></Weather>").unwrap();
        let mut s = Sheet::read("weather.xml", &bxml::write(&node).unwrap()).unwrap();
        s.apply(&[(Group::Rain, 2.0)].into(), &Camera::default(), &Skin::default());
        let back = s.write().unwrap();
        assert!(bxml::is_bxml(&back) && bxml::parse(&back).unwrap().child("Rain").unwrap().attribute("Density") == Some("1.0"));
        let wide: Vec<u8> = std::iter::once(0xFEFF).chain("<a/>".encode_utf16()).flat_map(u16::to_le_bytes).collect();
        assert_eq!(Sheet::read("a.xml", &wide).unwrap().write().unwrap(), wide);
        let latin = b"caf\xE9.rain 1\n";
        assert_eq!(Sheet::read("a.dat", latin).unwrap().write().unwrap(), latin);
        assert!(Sheet::read("a.xml", b"\x01\0\x02\xFF").is_err());
    }

    #[test]
    fn broken_files_do_no_harm() {
        for cut in 0..CAR.len() {
            if CAR.is_char_boundary(cut) {
                let s = Sheet::read("a.xml", &CAR.as_bytes()[..cut]).unwrap();
                assert_eq!(s.write().unwrap(), &CAR.as_bytes()[..cut]);
            }
        }
    }

    #[test]
    fn effects_of_a_car() {
        let text = "<GlobalCarAttributes><RainDrops Lifetime=\"2.0\" EvaporationRate=\"0.50\" /><Tire><Smoke Density=\"10\" /><DirtKickup Amount=\"4\" /><SnowKickup Amount=\"5\" /><WaterSpray Amount=\"6\" /></Tire><Exhaust><Smoke Alpha=\"0.2\" /><Backfire Scale=\"1.0\" /></Exhaust><Dirt Rate=\"3\" /></GlobalCarAttributes>";
        let s = Sheet::read("GlobalCarAttributes.xml", text.as_bytes()).unwrap();
        let group = |place: &str, name: &str| s.values.iter().find(|v| v.place.ends_with(place) && v.name == name).unwrap().group;
        assert_eq!(group("RainDrops", "Lifetime"), Group::WaterStay);
        assert_eq!(group("Tire/Smoke", "Density"), Group::TireSmoke);
        assert_eq!(group("DirtKickup", "Amount"), Group::DirtSpray);
        assert_eq!(group("SnowKickup", "Amount"), Group::SnowSpray);
        assert_eq!(group("WaterSpray", "Amount"), Group::Splash);
        assert_eq!(group("Exhaust/Smoke", "Alpha"), Group::ExhaustSmoke);
        assert_eq!(group("Backfire", "Scale"), Group::Backfire);
        assert_eq!(group("Dirt", "Rate"), Group::Dirt);
        let (_, text) = with("GlobalCarAttributes.xml", text, &[(Group::WaterStay, 2.0)], Camera::default());
        assert!(text.contains("Lifetime=\"4.0\" EvaporationRate=\"0.25\""), "{text}");
        assert!(s.values.iter().all(|v| !v.explain().is_empty()));
    }

    #[test]
    fn code_of_other_games() {
        let text = "{\n // rain 9\n \"rainDrops\": 200, \"fog\": {\"density\": 0.5, \"color\": [1, 2, 3]},\n \"id\": 7\n}";
        let (_, new) = with("weather.json", text, &[(Group::Rain, 2.0), (Group::Fog, 0.5)], Camera::default());
        assert_eq!(new, text.replace("200", "400").replace("0.5", "0.25"));
        let text = "SiiNunit\n{\nsun_profile : profile.01\n{\n\tfog_density: 0.2\n\train_intensity[]: 1.0\n\tlow_elevation: -5\n}\n}\n";
        let (s, new) = with("climate.sii", text, &[(Group::Fog, 2.0)], Camera::default());
        assert_eq!(new, text.replace("0.2", "0.4"));
        assert!(s.values.iter().any(|v| v.name == "low_elevation" && v.numbers[0].old == -5.0));
        let line = (0..52).map(|i| i.to_string()).collect::<Vec<_>>().join(" ");
        let text = format!("// Amb Dir\r\n/////// EXTRASUNNY_LA\r\n{line}\r\n");
        let (s, new) = with("timecyc.dat", &text, &[(Group::Fog, 2.0)], Camera::default());
        assert_eq!(s.values.iter().find(|v| v.name == "FogStart").unwrap().numbers[0].old, 28.0);
        assert_eq!(new, text.replace(" 28 ", " 14 ").replace(" 48 ", " 96 "));
    }

    #[test]
    fn menus() {
        let text = "<Grid Background=\"#FFF0F0F0\" Margin=\"10,20,0,0\"><TextBlock Foreground=\"#101010\" FontSize=\"20\" /><DoubleAnimation Duration=\"0:0:0.40\" /><Border Background=\"#E91E63\" CornerRadius=\"4\" /></Grid>";
        let mut s = Sheet::read("UI/Scenes/A_PauseMenu.xaml", text.as_bytes()).unwrap();
        assert_eq!(s.colors.len(), 3);
        s.apply(&BTreeMap::new(), &Camera::default(), &Skin { solid: 0.5, accent: Some([0, 128, 255]), dark: true, text: 1.5, corners: 2.0, spacing: 1.0 });
        let new = String::from_utf8(s.write().unwrap()).unwrap();
        xml::parse(&new).unwrap();
        assert!(new.contains("FontSize=\"30\"") && new.contains("CornerRadius=\"8\"") && new.contains("Margin=\"10,20,0,0\""), "{new}");
        assert!(new.contains("Background=\"#80") && !new.contains("E91E63") && new.contains("Foreground=\"#EFEFEF\""), "{new}");
        for c in [[12, 200, 90], [255, 0, 0], [1, 2, 3], [250, 250, 20]] {
            assert!(rgb(hsl(c)).iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 1), "{c:?}");
        }
        s.apply(&[(Group::MenuSpeed, 0.5)].into(), &Camera::default(), &Skin::default());
        assert_eq!(String::from_utf8(s.write().unwrap()).unwrap(), text.replace("0:0:0.40", "0:0:0.20"));
        let hud = "HUD_COLOUR_PAUSE_BG 0 0 0 186\nHUD_COLOUR_RED 224 50 50 255\n";
        let mut s = Sheet::read("common/data/ui/hudcolor.dat", hud.as_bytes()).unwrap();
        s.apply(&BTreeMap::new(), &Camera::default(), &Skin { solid: 0.5, ..Skin::default() });
        assert!(String::from_utf8(s.write().unwrap()).unwrap().starts_with("HUD_COLOUR_PAUSE_BG 0 0 0 93\n"));
        let css = ".menu { background: rgba(10, 20, 30, 0.8); color: #ffffff; font-size: 14px; }";
        let mut s = Sheet::read("ui/menu.css", css.as_bytes()).unwrap();
        assert_eq!(s.write().unwrap(), css.as_bytes());
        s.apply(&BTreeMap::new(), &Camera::default(), &Skin { solid: 0.5, text: 2.0, ..Skin::default() });
        assert!(String::from_utf8(s.write().unwrap()).unwrap().contains("rgba(10, 20, 30, 0.400)"));
    }
}
