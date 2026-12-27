//! How a car drives, breaks and sounds. Every game gets these values in its own form, and they can be read from a
//! car of the game itself.

use super::{Files, check::loose};
use crate::{Result, err};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Engine {
    Four,
    FlatSix,
    Six,
    #[default]
    V8,
    V10,
    V12,
    Electric,
}

impl Engine {
    pub const ALL: [Self; 7] = [Self::Four, Self::FlatSix, Self::Six, Self::V8, Self::V10, Self::V12, Self::Electric];

    pub fn name(self) -> &'static str {
        match self {
            Self::Four => "4 cylinders",
            Self::FlatSix => "Flat 6",
            Self::Six => "6 cylinders",
            Self::V8 => "V8",
            Self::V10 => "V10",
            Self::V12 => "V12",
            Self::Electric => "Electric",
        }
    }
    /// 0 for electric
    pub fn cylinders(self) -> u32 {
        match self {
            Self::Four => 4,
            Self::FlatSix | Self::Six => 6,
            Self::V8 => 8,
            Self::V10 => 10,
            Self::V12 => 12,
            Self::Electric => 0,
        }
    }
    fn of(cylinders: u32) -> Self {
        match cylinders {
            0..=4 => Self::Four,
            5 | 6 => Self::Six,
            7..=9 => Self::V8,
            10 | 11 => Self::V10,
            _ => Self::V12,
        }
    }
}

/// Headlights and light under the car
#[derive(Clone, Debug, PartialEq)]
pub struct Lights {
    pub head: [u8; 3],
    /// 1 is usual
    pub strength: f32,
    /// Color of the light under the car
    pub neon: Option<[u8; 3]>,
    /// Neon goes through all colors
    pub changing: bool,
}

impl Default for Lights {
    fn default() -> Self {
        Self { head: [255, 247, 230], strength: 1.0, neon: None, changing: false }
    }
}

/// A place on the car in the axes of the app, with a direction
pub struct Spot {
    pub place: glam::Vec3,
    pub toward: glam::Vec3,
}

/// Where the lamps sit and the exhaust ends, from the size of the car: left and right headlight, left and right end
pub fn spots(car: &crate::car::Car) -> [Spot; 4] {
    use glam::Vec3;
    let (x, front, rear) = (car.high.x * 0.68, car.high.z * 0.93, car.low.z * 0.985);
    let (lamp, pipe) = (car.high.y * 0.5, (car.radius * 0.95).max(0.2));
    let at = |x: f32, y: f32, z: f32, d: f32| Spot { place: Vec3::new(x, y, z), toward: Vec3::new(0.0, 0.0, d) };
    [at(x, lamp, front, 1.0), at(-x, lamp, front, 1.0), at(x * 0.55, pipe, rear, -1.0), at(-x * 0.55, pipe, rear, -1.0)]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// Kilograms
    pub mass: f32,
    /// Newton meters
    pub torque: f32,
    pub idle: f32,
    pub redline: f32,
    /// Ratios of the forward gears
    pub gears: Vec<f32>,
    /// Kilometers per hour
    pub speed: f32,
    /// Share of the power on the front wheels, 0 to 1
    pub front: f32,
    /// 1 is usual for all that follow
    pub brakes: f32,
    pub grip: f32,
    pub springs: f32,
    /// Degrees
    pub steering: f32,
    /// Liters
    pub tank: f32,
    /// How easily the body bends
    pub dents: f32,
    /// How easily parts break or come off
    pub parts: f32,
    /// How easily the engine is damaged
    pub wear: f32,
    pub engine: Engine,
    /// Smoke from the exhaust; 0 is none
    pub smoke: f32,
    pub lights: Lights,
    /// Files or lines taken from a car of the game as they are
    pub own: Files,
}

impl Default for Drive {
    fn default() -> Self {
        Self {
            mass: 1500.0, torque: 400.0, idle: 900.0, redline: 7200.0, gears: vec![3.6, 2.2, 1.55, 1.2, 0.97, 0.8], speed: 260.0, front: 0.0, brakes: 1.0, grip: 1.0, springs: 1.0, steering: 35.0, tank: 65.0,
            dents: 1.0, parts: 1.0, wear: 1.0, engine: Engine::V8, smoke: 1.0, lights: Lights::default(), own: Vec::new(),
        }
    }
}

/// Torque at a share of the redline, as a share of the most
const CURVE: [(f32, f32); 10] = [(0.0, 0.35), (0.14, 0.5), (0.28, 0.78), (0.42, 0.93), (0.56, 1.0), (0.69, 0.99), (0.83, 0.93), (0.97, 0.8), (1.0, 0.75), (1.08, 0.5)];

impl Drive {
    /// Turns per minute and newton meters
    pub fn curve(&self) -> Vec<(f32, f32)> {
        CURVE.iter().map(|(r, t)| {
            let share = if self.engine == Engine::Electric { if *r < 0.4 { 1.0 } else { (0.4 / r).min(1.0) } } else { *t };
            ((r * self.redline / 50.0).round() * 50.0, (share * self.torque).round())
        }).collect()
    }
    /// Kilowatts
    pub fn power(&self) -> f32 {
        self.curve().iter().map(|(r, t)| r * t / 9549.0).fold(0.0, f32::max)
    }
    /// Ratio of the last gear wheel, so that the longest gear reaches the top speed at the redline
    pub fn last(&self, radius: f32) -> f32 {
        let top = self.gears.last().copied().unwrap_or(1.0).max(0.1);
        (self.redline / 60.0 * std::f32::consts::TAU * radius * 3.6 / (self.speed.max(20.0) * top)).clamp(1.0, 12.0)
    }
    /// Top speed of every gear in kilometers per hour
    pub fn speeds(&self) -> Vec<f32> {
        let top = self.gears.last().copied().unwrap_or(1.0);
        self.gears.iter().map(|g| self.speed * top / g.max(0.1)).collect()
    }
    pub fn driven(&self) -> &'static str {
        if self.front < 0.05 { "RWD" } else if self.front > 0.95 { "FWD" } else { "AWD" }
    }
    /// What cannot work
    pub fn check(&self) -> Result<()> {
        let all = [(self.mass, 50.0, 60_000.0, "weight"), (self.torque, 1.0, 20_000.0, "torque"), (self.idle, 0.0, 5_000.0, "idle speed"), (self.redline, 1_000.0, 25_000.0, "redline"), (self.speed, 20.0, 600.0, "top speed"), (self.front, 0.0, 1.0, "power to the front"), (self.steering, 5.0, 80.0, "steering angle"), (self.tank, 1.0, 2_000.0, "tank")];
        if let Some(bad) = all.iter().find(|a| !(a.1..=a.2).contains(&a.0)) {
            return err(format!("The {} has to be between {} and {}", bad.3, bad.1, bad.2));
        }
        if self.idle >= self.redline || self.gears.is_empty() || self.gears.len() > 12 || self.gears.iter().any(|g| !(0.1..=20.0).contains(g)) {
            return err("The idle speed is below the redline, and there are 1 to 12 gears with ratios from 0.1 to 20");
        }
        Ok(())
    }
}

fn number(text: &str) -> Option<f32> {
    let end = text.trim_start().find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))).unwrap_or(text.trim_start().len());
    text.trim_start()[..end].parse().ok().filter(|v: &f32| v.is_finite())
}

/// `key = value` below `[section]`
fn ini(text: &str) -> BTreeMap<(String, String), String> {
    let (mut section, mut out) = (String::new(), BTreeMap::new());
    for line in text.lines().map(|l| l.split(';').next().unwrap_or("").trim()) {
        if let Some(name) = line.strip_prefix('[') {
            section = name.trim_end_matches(']').to_uppercase();
        } else if let Some((k, v)) = line.split_once('=') {
            out.insert((section.clone(), k.trim().to_uppercase()), v.trim().to_owned());
        }
    }
    out
}

fn text(data: &[u8]) -> String {
    String::from_utf8_lossy(data).into_owned()
}

/// Names of the cars these files describe; one file of GTA has hundreds.
pub fn names(files: &Files) -> Vec<String> {
    let mut out: Vec<String> = found(files).into_iter().map(|f| f.0).collect();
    out.dedup();
    out
}

/// The values of one car, and what was left as it is
pub fn take(files: &Files, name: &str) -> Result<Drive> {
    let all = found(files);
    match all.into_iter().find(|f| f.0.eq_ignore_ascii_case(name)) {
        Some(f) => Ok(f.1),
        None => err("No values of a car were found. Choose the data folder, handling file, .jbeam, config or vehicle script of a car"),
    }
}

fn found(files: &Files) -> Vec<(String, Drive)> {
    let named = |end: &'static str| files.iter().filter(move |f| f.0.to_lowercase().ends_with(end));
    let mut out = Vec::new();
    if let Some(car) = corsa(files) {
        out.push(car);
    }
    for (_, data) in named(".meta") {
        out.extend(meta(&text(data)));
    }
    for (_, data) in named(".cfg").chain(named(".dat")) {
        out.extend(lines(&data.iter().map(|b| *b as char).collect::<String>()));
    }
    let beams: Vec<_> = named(".jbeam").collect();
    if let Some(d) = jbeam(&beams) {
        out.push(("BeamNG car".into(), d));
    }
    for (name, data) in named(".cpp").chain(named(".txt")) {
        let t = text(data);
        if t.contains("enginePower") {
            out.extend(config(&t));
        } else if t.contains("\"vehicle\"") && t.contains("horsepower") {
            out.push((name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned(), script(&t)));
        }
    }
    out
}

/// Data folder of Assetto Corsa. Engine, gearbox, brakes, electronics and sound are taken over unchanged.
fn corsa(files: &Files) -> Option<(String, Drive)> {
    let get = |name: &str| files.iter().find(|f| f.0.to_lowercase().replace('\\', "/").rsplit('/').next() == Some(name)).map(|f| ini(&text(&f.1)));
    let (car, engine, gears) = (get("car.ini")?, get("engine.ini")?, get("drivetrain.ini")?);
    let of = |i: &BTreeMap<(String, String), String>, s: &str, k: &str| i.get(&(s.into(), k.into())).and_then(|v| number(v));
    let mut d = Drive::default();
    d.mass = of(&car, "BASIC", "TOTALMASS").map_or(d.mass, |m| (m - 75.0).max(100.0));
    d.tank = of(&car, "FUEL", "MAX_FUEL").unwrap_or(d.tank);
    d.redline = of(&engine, "ENGINE_DATA", "LIMITER").filter(|v| *v > 1000.0).unwrap_or(d.redline);
    d.idle = of(&engine, "ENGINE_DATA", "MINIMUM").unwrap_or(d.idle);
    let curve = engine.get(&("HEADER".into(), "POWER_CURVE".into())).cloned().unwrap_or_else(|| "power.lut".into()).to_lowercase();
    if let Some(f) = files.iter().find(|f| f.0.to_lowercase().replace('\\', "/").rsplit('/').next() == Some(curve.as_str())) {
        let boost: f32 = (0..4).filter_map(|i| of(&engine, &format!("TURBO_{i}"), "MAX_BOOST")).sum();
        let most = text(&f.1).lines().filter_map(|l| number(l.split_once('|')?.1)).fold(0.0, f32::max);
        if most > 0.0 {
            d.torque = most * (1.0 + boost);
        }
    }
    let count = of(&gears, "GEARS", "COUNT").unwrap_or(0.0) as usize;
    let list: Vec<f32> = (1..=count.min(12)).filter_map(|i| of(&gears, "GEARS", &format!("GEAR_{i}"))).collect();
    if !list.is_empty() {
        d.gears = list;
    }
    d.front = match gears.get(&("TRACTION".into(), "TYPE".into())).map(String::as_str) {
        Some("FWD") => 1.0,
        Some(t) if t.starts_with("AWD") => of(&gears, "AWD", "FRONT_SHARE").map_or(0.4, |s| (s / 100.0).clamp(0.06, 0.94)),
        _ => 0.0,
    };
    if let Some(last) = of(&gears, "GEARS", "FINAL").filter(|v| *v > 0.1) {
        let radius = get("tyres.ini").and_then(|t| of(&t, "REAR", "RADIUS")).unwrap_or(0.33);
        d.speed = (d.redline / 60.0 * std::f32::consts::TAU * radius * 3.6 / (last * d.gears.last().copied().unwrap_or(1.0))).clamp(40.0, 600.0);
    }
    // These fit every car. Suspension, tires and sizes belong to the model and are made for it.
    d.own = files.iter().filter_map(|f| {
        let path = f.0.replace('\\', "/");
        let name = path.rsplit('/').next()?.to_lowercase();
        let sound = path.to_lowercase().contains("sfx/");
        (sound || ["engine.ini", "drivetrain.ini", "brakes.ini", "electronics.ini", "damage.ini", "sounds.ini"].contains(&name.as_str()) || name.ends_with(".lut") || name.starts_with("ctrl_")).then(|| (if sound { format!("sfx/{}", path.rsplit('/').next().unwrap_or("")) } else { format!("data/{name}") }, f.1.clone()))
    }).collect();
    let title = car.get(&("INFO".into(), "SCREEN_NAME".into())).cloned().unwrap_or_else(|| "Assetto Corsa car".into());
    Some((title, d))
}

/// Pull of the engine in GTA V and IV for a car like this
pub fn force(d: &Drive) -> f32 {
    (0.33 * d.torque / 400.0 * 1500.0 / d.mass).clamp(0.03, 2.0)
}

/// Values of GTA V. The whole entry is kept.
fn meta(t: &str) -> Vec<(String, Drive)> {
    let mut out = Vec::new();
    for item in t.split("<Item type=\"CHandlingData\"").skip(1) {
        let of = |tag: &str| item.split_once(&format!("<{tag} value=\"")).and_then(|v| number(v.1));
        let Some(name) = item.split_once("<handlingName>").and_then(|n| n.1.split_once('<')).map(|n| n.0.trim().to_owned()) else { continue };
        let mut d = Drive { mass: of("fMass").unwrap_or(1500.0), ..Drive::default() };
        d.torque = of("fInitialDriveForce").map_or(d.torque, |f| f / 0.33 * 400.0 * d.mass / 1500.0);
        d.speed = of("fInitialDriveMaxFlatVel").map_or(d.speed, |v| (v * 1.32).clamp(40.0, 600.0));
        d.front = of("fDriveBiasFront").unwrap_or(0.0).clamp(0.0, 1.0);
        d.brakes = of("fBrakeForce").unwrap_or(1.0);
        d.grip = of("fTractionCurveMax").map_or(1.0, |v| v / 2.55);
        d.springs = of("fSuspensionForce").map_or(1.0, |v| v / 2.4);
        d.steering = of("fSteeringLock").unwrap_or(35.0);
        d.tank = of("fPetrolTankVolume").filter(|v| *v >= 1.0).unwrap_or(65.0);
        (d.parts, d.dents, d.wear) = (of("fCollisionDamageMult").unwrap_or(1.0), of("fDeformationDamageMult").map_or(1.0, |v| v / 0.8), of("fEngineDamageMult").map_or(1.0, |v| v / 1.5));
        gears(&mut d, of("nInitialDriveGears"));
        // The item with its end, at the depth it stands in
        let mut depth = 1i32;
        let mut end = item.len();
        let mut at = 0;
        while let Some(i) = item[at..].find('<') {
            let rest = &item[at + i..];
            let close = rest.find('>').unwrap_or(rest.len());
            if rest.starts_with("</Item") {
                depth -= 1;
            } else if rest.starts_with("<Item") && !rest[..close].ends_with('/') {
                depth += 1;
            }
            at += i + close.max(1);
            if depth == 0 {
                end = (at + 1).min(item.len());
                break;
            }
        }
        d.own = vec![("handling.meta".into(), format!("<Item type=\"CHandlingData\"{}", &item[..end]).into_bytes())];
        out.push((name, d));
    }
    out
}

/// So many gears, spread evenly
pub fn gears(d: &mut Drive, count: Option<f32>) {
    if let Some(n) = count.map(|c| c as usize).filter(|c| (1..=12).contains(c) && *c != d.gears.len()) {
        d.gears = (0..n).map(|i| if n == 1 { 1.0 } else { 3.6 * (0.8f32 / 3.6).powf(i as f32 / (n - 1) as f32) }).map(|g| (g * 100.0).round() / 100.0).collect();
    }
}

/// Lines of `handling.cfg` of San Andreas (36 values) and `handling.dat` of GTA IV (34 and flags). The line is kept.
fn lines(t: &str) -> Vec<(String, Drive)> {
    let mut out = Vec::new();
    for line in t.lines().filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_alphanumeric())) {
        let v: Vec<&str> = line.split_whitespace().collect();
        let n = |i: usize| v.get(i).and_then(|v| v.parse::<f32>().ok());
        let mut d = Drive::default();
        if v.len() >= 36 && matches!(v[15], "F" | "R" | "4") && matches!(v[16], "P" | "D" | "E") {
            let (Some(mass), Some(speed), Some(pull)) = (n(1), n(12), n(13)) else { continue };
            (d.mass, d.speed, d.torque) = (mass, speed.clamp(20.0, 600.0), pull / 28.0 * 400.0 * mass / 1500.0);
            d.front = match v[15] { "F" => 1.0, "4" => 0.5, _ => 0.0 };
            d.brakes = n(17).unwrap_or(10.0) / 10.0;
            d.grip = n(8).unwrap_or(0.75) / 0.75;
            d.springs = n(21).unwrap_or(1.2) / 1.2;
            d.steering = n(20).unwrap_or(35.0);
            d.dents = n(29).unwrap_or(0.6) / 0.6;
            if v[16] == "E" {
                d.engine = Engine::Electric;
            }
            gears(&mut d, n(11));
            d.own = vec![("handling.cfg".into(), line.trim().as_bytes().to_vec())];
        } else if v.len() >= 34 && (1..34).all(|i| n(i).is_some()) {
            d.mass = n(1).unwrap_or(1500.0);
            d.front = n(7).unwrap_or(0.0).clamp(0.0, 1.0);
            d.torque = n(9).unwrap_or(0.14) / 0.14 * 400.0 * d.mass / 1500.0;
            d.speed = n(11).unwrap_or(150.0).clamp(20.0, 600.0);
            d.brakes = n(12).unwrap_or(0.25) / 0.25;
            d.steering = n(15).unwrap_or(35.0);
            d.grip = n(16).unwrap_or(1.2) / 1.2;
            d.springs = n(22).unwrap_or(2.0) / 2.0;
            (d.parts, d.dents, d.wear) = (n(29).unwrap_or(0.3) / 0.3, n(31).unwrap_or(1.0), n(32).unwrap_or(1.0));
            gears(&mut d, n(8));
            d.own = vec![("handling.dat".into(), line.trim().as_bytes().to_vec())];
        } else {
            continue;
        }
        out.push((v[0].to_owned(), d));
    }
    out
}

/// Engine and gearbox of BeamNG, from any of the files
fn jbeam(files: &[&(String, Vec<u8>)]) -> Option<Drive> {
    let mut d = Drive::default();
    let mut any = false;
    for part in files.iter().filter_map(|f| loose(&text(&f.1)).ok()).filter_map(|v| v.as_object().cloned()).flat_map(|o| o.into_iter().map(|p| p.1)) {
        let engine = &part["mainEngine"];
        if let Some(curve) = engine["torque"].as_array() {
            let most = curve.iter().filter_map(|r| r.get(1)?.as_f64()).fold(0.0, f64::max) as f32;
            if most > 0.0 {
                (d.torque, any) = (most, true);
            }
        }
        if let Some(v) = engine["maxRPM"].as_f64() {
            d.redline = v as f32;
        }
        if let Some(v) = engine["idleRPM"].as_f64() {
            d.idle = v as f32;
        }
        if let Some(n) = engine["soundConfigExhaust"].as_str().and_then(|name| part[name]["fundamentalFrequencyCylinderCount"].as_f64()) {
            d.engine = Engine::of(n as u32);
        }
        if let Some(list) = part["gearbox"]["gearRatios"].as_array() {
            let list: Vec<f32> = list.iter().filter_map(|g| g.as_f64()).filter(|g| *g > 0.0).map(|g| g as f32).collect();
            if !list.is_empty() {
                (d.gears, any) = (list, true);
            }
        }
        if let Some(v) = part["mainTank"]["fuelCapacity"].as_f64() {
            d.tank = v as f32;
        }
    }
    any.then_some(d)
}

/// Cars of an Arma config
fn config(t: &str) -> Vec<(String, Drive)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = t[from..].find("enginePower") {
        let at = from + i;
        // The class around it: the last one that is still open
        let mut open: Vec<&str> = Vec::new();
        let (mut name, mut rest) = ("", &t[..at]);
        while let Some(k) = rest.find(['{', '}', 'c']) {
            match rest.as_bytes()[k] {
                b'{' => open.push(std::mem::take(&mut name)),
                b'}' => { open.pop(); }
                _ if rest[k..].starts_with("class ") => name = rest[k + 6..].split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or(""),
                _ => {}
            }
            rest = &rest[k + 1..];
        }
        let title = open.iter().rev().find(|n| !n.is_empty()).copied().unwrap_or("Arma car");
        let start = t[..at].rfind(&format!("class {title}")).unwrap_or(0);
        let end = t[at..].find("enginePower").and_then(|_| t[at + 11..].find("enginePower")).map_or(t.len(), |e| at + 11 + e);
        let of = |key: &str| t[start..end].split_once(&format!("{key} =")).or_else(|| t[start..end].split_once(&format!("{key}="))).and_then(|v| number(v.1));
        let mut d = Drive::default();
        d.torque = of("peakTorque").unwrap_or(d.torque);
        d.redline = of("redRpm").unwrap_or(d.redline);
        d.idle = of("idleRpm").unwrap_or(d.idle);
        d.speed = of("maxSpeed").unwrap_or(d.speed).clamp(20.0, 600.0);
        d.tank = of("fuelCapacity").unwrap_or(d.tank);
        d.dents = of("armor").filter(|a| *a > 0.0).map_or(1.0, |a| 32.0 / a);
        if t[start..end].contains("all_limited") || t[start..end].contains("all_open") {
            d.front = 0.5;
        } else if t[start..end].contains("front_limited") || t[start..end].contains("front_open") {
            d.front = 1.0;
        }
        out.push((title.to_owned(), d));
        from = at + 11;
    }
    out
}

/// Vehicle script of the Source engine
fn script(t: &str) -> Drive {
    let all = |key: &str| -> Vec<f32> {
        t.lines().filter_map(|l| { let mut p = l.split('"'); p.next()?; (p.next()? == key).then_some(())?; p.next()?; number(p.next()?) }).collect()
    };
    let one = |key: &str| all(key).first().copied();
    let mut d = Drive::default();
    d.mass = one("massoverride").unwrap_or(d.mass);
    d.redline = one("maxrpm").unwrap_or(d.redline);
    d.torque = one("horsepower").map_or(d.torque, |p| p / 2.0 * 7127.0 / d.redline.max(1.0));
    let list: Vec<f32> = all("gear").into_iter().filter(|g| *g > 0.0).collect();
    if !list.is_empty() {
        d.gears = list;
    }
    d.speed = one("maxspeed").map_or(d.speed, |v| (v * 1.609).clamp(20.0, 600.0));
    d.front = one("torquefactor").unwrap_or(0.0).clamp(0.0, 1.0);
    d.steering = one("degreesSlow").unwrap_or(d.steering);
    d
}

/// The entry of a car of GTA V with its values changed to these; everything unknown stays.
pub fn meta_with(item: &str, id: &str, d: &Drive) -> String {
    let mut t = item.to_owned();
    if let Some(a) = t.find("<handlingName>").map(|i| i + 14)
        && let Some(b) = t[a..].find('<')
    {
        t.replace_range(a..a + b, id);
    }
    for (tag, v) in values(d) {
        if let Some(a) = t.find(&format!("<{tag} value=\"")).map(|i| i + tag.len() + 9)
            && let Some(b) = t[a..].find('"')
        {
            // A value that says the same keeps its letters.
            if number(&t[a..a + b]).is_none_or(|old| (old - v).abs() > 0.002 * v.abs().max(0.01)) {
                t.replace_range(a..a + b, &if tag.starts_with('n') { format!("{v:.0}") } else { format!("{v:.6}") });
            }
        }
    }
    t
}

/// The values as GTA V names them
pub fn values(d: &Drive) -> [(&'static str, f32); 13] {
    [
        ("fMass", d.mass), ("fInitialDriveForce", force(d)), ("fInitialDriveMaxFlatVel", d.speed / 1.32), ("nInitialDriveGears", d.gears.len() as f32), ("fDriveBiasFront", d.front), ("fBrakeForce", d.brakes), ("fTractionCurveMax", 2.55 * d.grip), ("fSuspensionForce", 2.4 * d.springs),
        ("fSteeringLock", d.steering), ("fPetrolTankVolume", d.tank), ("fCollisionDamageMult", d.parts), ("fDeformationDamageMult", 0.8 * d.dents), ("fEngineDamageMult", 1.5 * d.wear),
    ]
}

/// Name of a car of GTA V whose sound fits
pub fn sound_v(e: Engine) -> &'static str {
    match e {
        Engine::Four => "sultan",
        Engine::FlatSix => "comet2",
        Engine::Six => "jester",
        Engine::V8 => "dominator",
        Engine::V10 => "vacca",
        Engine::V12 => "infernus",
        Engine::Electric => "voltic",
    }
}

/// Line for `handling.cfg` of San Andreas: that of the game with new values, or one made from nothing
pub fn line_sa(id: &str, d: &Drive) -> String {
    let own = d.own.iter().find(|f| f.0 == "handling.cfg").map(|f| text(&f.1));
    let base = own.unwrap_or_else(|| "NAME 1500.0 3000.0 1.8 0.0 0.0 -0.2 75 0.75 0.85 0.48 5 200.0 28.0 10.0 R P 10.0 0.52 0 35.0 1.2 0.15 0.0 0.28 -0.12 0.5 0.3 0.25 0.6 35000 2800 4000000 1 1 0".into());
    let mut v: Vec<String> = base.split_whitespace().map(str::to_owned).collect();
    v[0] = id.to_uppercase();
    let old: f32 = v[1].parse().unwrap_or(d.mass);
    let turn = v[2].parse::<f32>().unwrap_or(old * 2.0) * d.mass / old.max(1.0);
    let set = [
        (1, d.mass), (2, turn), (8, 0.75 * d.grip), (11, d.gears.len().min(5) as f32), (12, d.speed), (13, (28.0 * d.torque / 400.0 * 1500.0 / d.mass).clamp(2.0, 120.0)), (17, 10.0 * d.brakes), (20, d.steering.min(50.0)), (21, 1.2 * d.springs), (29, 0.6 * d.dents),
    ];
    for (i, n) in set {
        if v[i].parse::<f32>().is_ok_and(|o| (o - n).abs() <= 0.002 * n.abs().max(0.01)) {
            continue;
        }
        v[i] = if i == 11 { format!("{n:.0}") } else { format!("{:?}", (n * 1000.0).round() / 1000.0) };
    }
    v[15] = match d.driven() { "RWD" => "R", "FWD" => "F", _ => "4" }.into();
    if d.engine == Engine::Electric {
        v[16] = "E".into();
    } else if v[16] == "E" {
        v[16] = "P".into();
    }
    v.join(" ")
}

/// Line for `handling.dat` of GTA IV, made from one of the game because the flags at its end differ
pub fn line_iv(id: &str, d: &Drive) -> Option<String> {
    let base = text(&d.own.iter().find(|f| f.0 == "handling.dat")?.1);
    let mut v: Vec<String> = base.split_whitespace().map(str::to_owned).collect();
    if v.len() < 34 {
        return None;
    }
    v[0] = id.to_uppercase();
    for (i, n) in [(1, d.mass), (7, d.front), (8, d.gears.len() as f32), (9, 0.14 * d.torque / 400.0 * 1500.0 / d.mass), (11, d.speed), (12, 0.25 * d.brakes), (15, d.steering), (16, 1.2 * d.grip), (22, 2.0 * d.springs), (29, 0.3 * d.parts), (31, d.dents), (32, d.wear)] {
        if v[i].parse::<f32>().is_ok_and(|o| (o - n).abs() <= 0.002 * n.abs().max(0.01)) {
            continue;
        }
        v[i] = if i == 8 { format!("{n:.0}") } else { format!("{:?}", (n * 1000.0).round() / 1000.0) };
    }
    Some(v.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01 * b.abs().max(0.1)
    }

    #[test]
    fn values_of_san_andreas_and_gta_iv_come_back() {
        let sa = "; comment\nINFERNUS 1400.0 2725.3 1.5 0.0 0.0 -0.25 70 0.70 0.8 0.50 5 240.0 30.0 10.0 4 P 11.0 0.51 0 30.0 1.2 0.19 0.0 0.25 -0.10 0.5 0.4 0.37 0.72 95000 40002004 C04000 1 1 1\n";
        let files = vec![("data/handling.cfg".to_owned(), sa.as_bytes().to_vec())];
        assert_eq!(names(&files), ["INFERNUS"]);
        let d = take(&files, "infernus").unwrap();
        assert!(d.front == 0.5 && d.speed == 240.0 && d.gears.len() == 5);
        // Nothing was changed, so only the name is new.
        let line = line_sa("car", &d);
        assert_eq!(line.split(' ').skip(1).collect::<Vec<_>>(), sa.lines().nth(1).unwrap().split(' ').skip(1).collect::<Vec<_>>());
        assert_eq!(line_sa("car", &Drive { mass: 2000.0, ..d }).split(' ').nth(1), Some("2000.0"));
        let iv = String::from("ADMIRAL 1600.0 10.0 85 0.0 0.0 -0.1 0.0 5 0.14 1.0 147.0 0.22 0.65 0.3 35.0 1.15 0.97 1.22 0.14 0.12 0.47 2.0 1.2 1.8 0.12 -0.11 0.0 0.5 0.28 1.0 1.0 1.0 25000 440010 0 0");
        let d = take(&vec![("handling.dat".into(), iv.clone().into_bytes())], "ADMIRAL").unwrap();
        assert_eq!(line_iv("admiral", &d).unwrap(), iv);
        assert!(line_iv("x", &Drive::default()).is_none());
    }

    #[test]
    fn an_entry_of_gta_v_is_kept() {
        let item = "<Item type=\"CHandlingData\">\n<handlingName>COMET2</handlingName>\n<fMass value=\"1300.000000\" />\n<fInitialDriveForce value=\"0.310000\" />\n<fOther value=\"7.5\" />\n<SubHandlingData>\n<Item type=\"CCarHandlingData\"><a value=\"1\" /></Item>\n<Item type=\"NULL\" />\n</SubHandlingData>\n</Item>";
        let files = vec![("handling.meta".to_owned(), format!("<HandlingData>{item}<Item type=\"CHandlingData\"><handlingName>B</handlingName></Item></HandlingData>").into_bytes())];
        assert_eq!(names(&files), ["COMET2", "B"]);
        let d = take(&files, "COMET2").unwrap();
        assert_eq!(meta_with(&text(&d.own[0].1), "P911", &d), item.replace("COMET2", "P911"));
        assert!(meta_with(&text(&d.own[0].1), "P911", &Drive { mass: 1500.0, ..d }).contains("<fMass value=\"1500.000000\""));
    }

    #[test]
    fn cars_of_other_games_are_read() {
        let ac = vec![
            ("x/data/car.ini".to_owned(), b"[INFO]\nSCREEN_NAME=My Car\n[BASIC]\nTOTALMASS=1375 ; with driver\n[FUEL]\nMAX_FUEL=70".to_vec()),
            ("x/data/engine.ini".into(), b"[HEADER]\nPOWER_CURVE=power.lut\n[ENGINE_DATA]\nLIMITER=8000\nMINIMUM=1000\n[TURBO_0]\nMAX_BOOST=0.5".to_vec()),
            ("x/data/power.lut".into(), b"0|100\n4000|300\n".to_vec()),
            ("x/data/drivetrain.ini".into(), b"[TRACTION]\nTYPE=AWD\n[GEARS]\nCOUNT=2\nGEAR_1=3\nGEAR_2=1\nFINAL=4\n[AWD]\nFRONT_SHARE=30".to_vec()),
            ("x/sfx/GUIDs.txt".into(), b"a".to_vec()),
        ];
        let d = take(&ac, "My Car").unwrap();
        assert!(d.mass == 1300.0 && d.torque == 450.0 && d.gears == [3.0, 1.0] && close(d.front, 0.3) && d.redline == 8000.0);
        assert!(d.own.iter().any(|f| f.0 == "sfx/GUIDs.txt") && d.own.iter().any(|f| f.0 == "data/engine.ini") && !d.own.iter().any(|f| f.0 == "data/car.ini"));
        assert!(close(d.last(0.33), 4.0));
        let cpp = "class CfgVehicles { class Car; class My_Car: Car { maxSpeed = 180; class Wheels { class LF { a = 1; }; }; enginePower = 200; peakTorque = 500; redRpm = 6000; differentialType = \"all_limited\"; }; };";
        let d = take(&vec![("config.cpp".into(), cpp.into())], "My_Car").unwrap();
        assert!(d.speed == 180.0 && d.torque == 500.0 && d.front == 0.5);
        let jeep = "\"vehicle\"\n{\n\"body\" { }\n\t\"massoverride\"\t\"900\"\n\"horsepower\" \"300\"\n\"maxrpm\" \"4000\"\n\"gear\" \"3.0\"\n\"gear\" \"1.0\"\n\"maxspeed\" \"60\"\n";
        assert!({ let d = take(&vec![("a.txt".into(), jeep.into())], "a.txt").unwrap(); d.mass == 900.0 && d.gears == [3.0, 1.0] });
        assert!(take(&vec![("a.txt".into(), b"x".to_vec())], "a").is_err());
    }

    #[test]
    fn numbers_that_cannot_work_are_named() {
        assert!(Drive::default().check().is_ok());
        assert!(Drive { gears: Vec::new(), ..Drive::default() }.check().is_err() && Drive { mass: f32::NAN, ..Drive::default() }.check().is_err());
        assert!(Drive::default().power() > 150.0);
    }
}
