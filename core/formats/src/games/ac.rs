//! A car for Assetto Corsa: model, collision, data files, skins and the entry in the menu.

use super::{Guess, Info, Made, dds, dds_of, drive::{Drive, Engine, spots}, guess, kn5::{Kn5, Material, Node, Property}, plain};
use crate::{Result, car::{Car, Kind, Paint, bounds, split}, geometry::Geometry, texture::Image};
use glam::{Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet};

/// Texture the skins replace
pub const PAINT: &str = "body_paint.dds";

pub(super) fn material(p: &Paint) -> Material {
    let texture = match (&p.kind, &p.picture) {
        (Kind::Paint, _) => PAINT.to_owned(),
        (_, Some(t)) => format!("{t}.dds"),
        _ => color_name(p.color),
    };
    let value = |name: &str, value: f32| Property { name: name.into(), value, more: [0.0; 9] };
    let (diffuse, specular, power, reflection) = match p.kind {
        Kind::Paint | Kind::Coat => (0.35, 0.6, 180.0, Some((0.05, 5.0, 0.5))),
        Kind::Chrome => (0.15, 1.0, 250.0, Some((0.6, 1.0, 0.9))),
        Kind::Metal => (0.3, 0.6, 80.0, Some((0.1, 3.0, 0.3))),
        Kind::Glass => (0.1, 1.0, 250.0, Some((0.05, 5.0, 0.6))),
        Kind::Lamp => (0.4, 0.8, 120.0, Some((0.05, 5.0, 0.4))),
        Kind::Rubber => (0.35, 0.05, 5.0, None),
        Kind::Plain => (0.4, 0.15, 20.0, None),
    };
    let mut properties = vec![value("ksAmbient", diffuse), value("ksDiffuse", diffuse), value("ksSpecular", specular), value("ksSpecularEXP", power), value("ksEmissive", 0.0), value("ksAlphaRef", 0.0)];
    if let Some((c, e, most)) = reflection {
        properties.extend([value("fresnelC", c), value("fresnelEXP", e), value("isAdditive", 0.0), value("fresnelMaxLevel", most)]);
    }
    Material {
        name: p.name.clone(),
        shader: if reflection.is_some() { "ksPerPixelReflection" } else { "ksPerPixel" }.into(),
        blend: u8::from(p.kind == Kind::Glass),
        properties,
        textures: vec![("txDiffuse".into(), 0, texture)],
        ..Material::default()
    }
}

fn color_name(c: [u8; 3]) -> String {
    format!("color_{:02x}{:02x}{:02x}.dds", c[0], c[1], c[2])
}

pub(super) fn model(car: &Car, info: &Info) -> Result<Kn5> {
    let mut textures: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let body = car.paints.iter().find(|p| p.kind == Kind::Paint).map_or([180, 20, 20], |p| p.color);
    textures.insert(PAINT.into(), dds(&plain([body[0], body[1], body[2], 255], 64), 71)?);
    for p in car.paints.iter().filter(|p| p.kind != Kind::Paint) {
        if let Some(image) = p.picture.as_ref().and_then(|t| car.pictures.get(t)) {
            let name = format!("{}.dds", p.picture.as_ref().expect("has one"));
            if let std::collections::btree_map::Entry::Vacant(place) = textures.entry(name) {
                place.insert(dds_of(image)?);
            }
        } else {
            let [r, g, b] = p.color;
            let alpha = if p.kind == Kind::Glass { p.alpha } else { 255 };
            textures.entry(color_name(p.color)).or_insert(dds(&plain([r, g, b, alpha], 16), 77)?);
        }
    }
    // Names the game looks for: what turns, steers and moves with the suspension
    let short = ["RF", "LF", "RR", "LR"];
    let (mut fixed, mut wheels): (Vec<Node>, [Vec<Node>; 4]) = (Vec::new(), Default::default());
    for ((part, number), g) in car.meshes() {
        let paint = &car.paints[number];
        let clear = paint.kind == Kind::Glass;
        for (i, mut g) in split(&g, 65_535).into_iter().enumerate() {
            let name = format!("{}_{}{}", part.to_uppercase(), paint.name, if i > 0 { format!("_{i}") } else { String::new() });
            let wheel = crate::car::WHEELS.iter().position(|w| *w == part);
            if let Some(w) = wheel {
                g.positions.iter_mut().for_each(|p| *p -= car.places[w]);
                wheels[w].push(Node::mesh(name, g, number, clear));
            } else {
                fixed.push(Node::mesh(name, g, number, clear));
            }
        }
    }
    // Glass is drawn last, or what is behind it is missing.
    fixed.sort_by_key(|n| n.mesh.as_ref().is_some_and(|m| m.transparent));
    let mut children = vec![Node::group("BODY", Vec3::ZERO, fixed), Node::group("COCKPIT_HR", Vec3::ZERO, Vec::new()), Node::group("STEER_HR", Vec3::new(0.36, car.high.y * 0.62, 0.35), Vec::new())];
    for (i, list) in wheels.into_iter().enumerate() {
        children.push(Node::group(format!("WHEEL_{}", short[i]), car.places[i], list));
        children.push(Node::group(format!("SUSP_{}", short[i]), car.places[i], Vec::new()));
    }
    Ok(Kn5 { version: 5, textures: textures.into_iter().collect(), materials: car.paints.iter().map(material).collect(), root: Some(Node::group(format!("{}.kn5", info.id), Vec3::ZERO, children)) })
}

/// The shape cars bump into each other with: a box that leaves the ground free
fn collider(car: &Car) -> Result<Vec<u8>> {
    let (low, high) = (car.low, car.high);
    let low = Vec3::new(low.x * 0.95, car.radius * 0.7, low.z * 0.97);
    let (top, high) = (high.y * 0.85, Vec3::new(high.x * 0.95, high.y * 0.6, high.z * 0.97));
    let mut g = Geometry { uvs: vec![Vec::new()], ..Geometry::default() };
    for (y, by) in [(low.y, 1.0), (high.y, 1.0), (top, 0.55)] {
        for (x, z) in [(low.x, low.z), (high.x, low.z), (high.x, high.z), (low.x, high.z)] {
            let p = Vec3::new(x * by, y, z * by);
            g.positions.push(p);
            g.normals.push(Vec3::new(p.x, 0.2, p.z).normalize_or(Vec3::Y));
            g.uvs[0].push(Vec2::ZERO);
        }
    }
    for ring in [0u32, 4] {
        for i in 0..4 {
            let (a, b) = (ring + i, ring + (i + 1) % 4);
            g.indices.extend([a, a + 4, b, b, a + 4, b + 4]);
        }
    }
    g.indices.extend([0, 1, 2, 0, 2, 3, 8, 10, 9, 8, 11, 10]);
    let m = Material { name: "GL".into(), shader: "GL".into(), ..Material::default() };
    Kn5 { version: 5, textures: Vec::new(), materials: vec![m], root: Some(Node::group("collider.kn5", Vec3::ZERO, vec![Node::mesh("COLLIDER", g, 0, false)])) }.write()
}

/// Data files. Every number can be changed in the editor; the sizes come from the model.
pub fn data(g: &Guess, title: &str, id: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut ini = |name: &str, sections: &[(&str, &[(&str, String)])]| {
        let text: String = sections.iter().map(|(s, list)| format!("[{s}]\r\n{}\r\n", list.iter().map(|(k, v)| format!("{k}={v}\r\n")).collect::<String>())).collect();
        out.push((name.into(), text));
    };
    macro_rules! list { ($($k:ident = $v:expr),* $(,)?) => { &[$((stringify!($k), $v.to_string())),*][..] } }
    let d = &g.drive;
    let (limit, last) = (d.redline.round(), d.last(g.radius));
    let (up, down) = ((limit * 0.96).round(), (limit * 0.56).round());
    let (cg, front) = (g.height * 0.38, 0.48);
    let f3 = |v: f32| format!("{v:.3}");
    let half = g.width / 2.0;
    ini("car.ini", &[
        ("HEADER", list! { VERSION = 2 }),
        ("INFO", list! { SCREEN_NAME = title, SHORT_NAME = title.chars().take(18).collect::<String>() }),
        ("BASIC", list! { GRAPHICS_OFFSET = format!("0.0,{:.3},{:.3}", -cg, -(0.5 - front) * g.wheelbase), GRAPHICS_PITCH_ROTATION = 0.0, TOTALMASS = g.drive.mass + 75.0, INERTIA = format!("{:.3},{:.3},{:.3}", g.width * 0.9, g.height * 1.1, g.length * 0.95) }),
        ("GRAPHICS", list! {
            DRIVEREYES = format!("0.36,{:.3},-0.10", g.height * 0.82 - cg), ONBOARD_EXPOSURE = 28, OUTBOARD_EXPOSURE = 33, ON_BOARD_PITCH_ANGLE = -5.0, MIRROR_POSITION = format!("0.0,{:.3},0.45", g.height * 0.85 - cg), VIRTUAL_MIRROR_ENABLED = 1, USE_ANIMATED_SUSPENSIONS = 0, SHAKE_MUL = 1.0,
            FUEL_LIGHT_MIN_LITERS = 8, BUMPER_CAMERA_POS = format!("0.0,{:.3},{:.3}", 0.1, g.length * 0.45), BUMPER_CAMERA_PITCH = 0, BONNET_CAMERA_POS = format!("0.0,{:.3},0.5", g.height * 0.8 - cg), BONNET_CAMERA_PITCH = -3, CHASE_CAMERA_PITCH = 0 }),
        ("CONTROLS", list! { FFMULT = 2.0, STEER_ASSIST = 1.0, STEER_LOCK = 450, STEER_RATIO = format!("{:.2}", 450.0 / d.steering.clamp(15.0, 70.0)), LINEAR_STEER_ROD_RATIO = 0.003 }),
        ("FUEL", list! { CONSUMPTION = 0.003, FUEL = format!("{:.0}", (d.tank * 0.5).max(1.0)), MAX_FUEL = format!("{:.0}", d.tank) }),
        ("FUELTANK", list! { POSITION = "0,-0.1,-1.2" }),
        ("RIDE", list! { PICKUP_FRONT_HEIGHT = f3(-cg + 0.12), PICKUP_REAR_HEIGHT = f3(-cg + 0.12) }),
        ("PIT_STOP", list! { TYRE_CHANGE_TIME_SEC = 10, FUEL_LITER_TIME_SEC = 0.6, BODY_REPAIR_TIME_SEC = 20, ENGINE_REPAIR_TIME_SEC = 2, SUSP_REPAIR_TIME_SEC = 30 }),
        ("RULES", list! { MIN_HEIGHT = 0.05 }),
    ]);
    ini("engine.ini", &[
        ("HEADER", list! { VERSION = 1, POWER_CURVE = "power.lut", COAST_CURVE = "FROM_COAST_REF" }),
        ("ENGINE_DATA", list! { ALTITUDE_SENSITIVITY = 0.1, INERTIA = 0.14, LIMITER = limit, LIMITER_HZ = 30, MINIMUM = d.idle.round() }),
        ("COAST_REF", list! { RPM = limit, TORQUE = 80, NON_LINEARITY = 0 }),
        ("DAMAGE", list! { TURBO_BOOST_THRESHOLD = 2.0, TURBO_DAMAGE_K = 5, RPM_THRESHOLD = (limit * 1.05).round(), RPM_DAMAGE_K = d.wear }),
    ]);
    let numbers: Vec<String> = (1..=d.gears.len()).map(|i| format!("GEAR_{i}")).collect();
    let mut gears = vec![("COUNT", d.gears.len().to_string()), ("GEAR_R", "-3.4".into())];
    gears.extend(numbers.iter().zip(&d.gears).map(|(n, g)| (n.as_str(), g.to_string())));
    gears.push(("FINAL", format!("{last:.3}")));
    ini("drivetrain.ini", &[
        ("HEADER", list! { VERSION = 3 }),
        ("TRACTION", list! { TYPE = d.driven() }),
        ("GEARS", &gears),
        ("DIFFERENTIAL", list! { POWER = 0.35, COAST = 0.25, PRELOAD = 20 }),
        ("GEARBOX", list! { CHANGE_UP_TIME = 120, CHANGE_DN_TIME = 180, AUTO_CUTOFF_TIME = 150, SUPPORTS_SHIFTER = 1, VALID_SHIFT_RPM_WINDOW = 800, CONTROLS_WINDOW_GAIN = 0.4, INERTIA = 0.02 }),
        ("AWD", list! { FRONT_SHARE = (d.front * 100.0).round(), FRONT_DIFF_POWER = 0.05, FRONT_DIFF_COAST = 0, FRONT_DIFF_PRELOAD = 0, CENTRE_DIFF_POWER = 0.1, CENTRE_DIFF_COAST = 0.1, CENTRE_DIFF_PRELOAD = 10, REAR_DIFF_POWER = 0.3, REAR_DIFF_COAST = 0.2, REAR_DIFF_PRELOAD = 20 }),
        ("CLUTCH", list! { MAX_TORQUE = (d.torque * 2.2).round() }),
        ("AUTOCLUTCH", list! { UPSHIFT_PROFILE = "NONE", DOWNSHIFT_PROFILE = "DOWNSHIFT_PROFILE", USE_ON_CHANGES = 1, MIN_RPM = 1300, MAX_RPM = 2500, FORCED_ON = 0 }),
        ("DOWNSHIFT_PROFILE", list! { POINT_0 = 50, POINT_1 = 200, POINT_2 = 300 }),
        ("AUTOBLIP", list! { ELECTRONIC = 1, POINT_0 = 50, POINT_1 = 150, POINT_2 = 200, LEVEL = 0.7 }),
        ("DAMAGE", list! { RPM_WINDOW_K = 100.0 * d.wear }),
        ("AUTO_SHIFTER", list! { UP = up, DOWN = down, SLIP_THRESHOLD = 0.95, GAS_CUTOFF_TIME = 0.2 }),
    ]);
    // Double wishbones that keep the wheel nearly upright, measured from the middle of the wheel
    let r = g.radius;
    let arms = |track: f32, front: bool| {
        let base = -(cg - r);
        let steer = if front { 0.11 } else { 0.10 };
        let l = [
            ("TYPE", "DWB".to_owned()), ("BASEY", f3(base)), ("TRACK", f3(track)), ("ROD_LENGTH", "0.06".into()), ("HUB_MASS", "36".into()), ("RIM_OFFSET", "0".into()), ("TOE_OUT", if front { "0.0001" } else { "-0.0004" }.into()), ("STATIC_CAMBER", if front { "-1.2" } else { "-1.5" }.into()),
            ("SPRING_RATE", format!("{:.0}", g.drive.mass * d.springs * if front { 28.0 } else { 32.0 })), ("PROGRESSIVE_SPRING_RATE", "0".into()), ("BUMP_STOP_RATE", "80000".into()), ("BUMPSTOP_UP", "0.06".into()), ("BUMPSTOP_DN", "0.08".into()), ("PACKER_RANGE", "0.14".into()),
            ("DAMP_BUMP", format!("{:.0}", g.drive.mass * 2.0)), ("DAMP_FAST_BUMP", format!("{:.0}", g.drive.mass * 1.2)), ("DAMP_FAST_BUMPTHRESHOLD", "0.12".into()), ("DAMP_REBOUND", format!("{:.0}", g.drive.mass * 3.6)), ("DAMP_FAST_REBOUND", format!("{:.0}", g.drive.mass * 2.2)), ("DAMP_FAST_REBOUNDTHRESHOLD", "0.12".into()),
            ("WBCAR_TOP_FRONT", "0.38,0.13,0.10".into()), ("WBCAR_TOP_REAR", "0.38,0.12,-0.16".into()), ("WBCAR_BOTTOM_FRONT", "0.44,-0.11,0.15".into()), ("WBCAR_BOTTOM_REAR", "0.44,-0.11,-0.17".into()),
            ("WBTYRE_TOP", "0.10,0.14,-0.02".into()), ("WBTYRE_BOTTOM", "0.07,-0.12,0.01".into()), ("WBCAR_STEER", format!("0.42,-0.05,{steer}")), ("WBTYRE_STEER", format!("0.08,-0.05,{steer}")),
        ];
        l.to_vec()
    };
    let (fa, ra) = (arms(g.track_front, true), arms(g.track_rear, false));
    ini("suspensions.ini", &[
        ("HEADER", list! { VERSION = 2 }),
        ("BASIC", list! { WHEELBASE = f3(g.wheelbase), CG_LOCATION = front }),
        ("ARB", list! { FRONT = format!("{:.0}", g.drive.mass * 18.0), REAR = format!("{:.0}", g.drive.mass * 9.0) }),
        ("FRONT", &fa),
        ("REAR", &ra),
        ("GRAPHICS_OFFSETS", list! { WHEEL_LF = 0, SUSP_LF = 0, WHEEL_RF = 0, SUSP_RF = 0, WHEEL_LR = 0, SUSP_LR = 0, WHEEL_RR = 0, SUSP_RR = 0 }),
        ("DAMAGE", list! { MIN_VELOCITY = 15, GAIN = 0.0004 * d.parts, MAX_DAMAGE = (0.05 * d.parts).min(0.2), DEBUG_LOG = 0 }),
    ]);
    let tire = |name: &str, short: &str, grip: f32, rear: bool| -> Vec<(&'static str, String)> {
        let grip = if rear { grip + 0.01 } else { grip };
        vec![
            ("NAME", name.into()), ("SHORT_NAME", short.into()), ("WIDTH", f3(g.tire_width)), ("RADIUS", format!("{r:.4}")), ("RIM_RADIUS", format!("{:.4}", r * 0.72)), ("ANGULAR_INERTIA", "1.6".into()), ("DAMP", "500".into()), ("RATE", "290000".into()), ("DY0", f3(grip)), ("DY1", "-0.05".into()), ("DX0", f3(grip + 0.02)), ("DX1", "-0.05".into()),
            ("WEAR_CURVE", "tyre_wear.lut".into()), ("SPEED_SENSITIVITY", "0.0035".into()), ("RELAXATION_LENGTH", "0.09".into()), ("ROLLING_RESISTANCE_0", "10".into()), ("ROLLING_RESISTANCE_1", "0.0006".into()), ("ROLLING_RESISTANCE_SLIP", "4000".into()), ("FLEX", "0.0011".into()), ("CAMBER_GAIN", "0.12".into()),
            ("DCAMBER_0", "1.1".into()), ("DCAMBER_1", "-13".into()), ("FRICTION_LIMIT_ANGLE", "8.5".into()), ("XMU", "0.28".into()), ("PRESSURE_STATIC", "27".into()), ("PRESSURE_SPRING_GAIN", "8000".into()), ("PRESSURE_FLEX_GAIN", "0.55".into()), ("PRESSURE_RR_GAIN", "0.55".into()), ("PRESSURE_D_GAIN", "0.004".into()), ("PRESSURE_IDEAL", "32".into()),
            ("FZ0", format!("{:.0}", g.drive.mass * 9.81 / 4.0)), ("LS_EXPY", "0.83".into()), ("LS_EXPX", "0.88".into()), ("DX_REF", f3(grip + 0.02)), ("DY_REF", f3(grip)), ("FLEX_GAIN", "0.03".into()), ("FALLOFF_LEVEL", "0.85".into()), ("FALLOFF_SPEED", "2".into()), ("CX_MULT", "1.03".into()), ("RADIUS_ANGULAR_K", "0.01".into()), ("BRAKE_DX_MOD", "0.05".into()),
        ]
    };
    let heat = |name: &str| vec![("SURFACE_TRANSFER", "0.014".to_owned()), ("PATCH_TRANSFER", "0.00027".into()), ("CORE_TRANSFER", "0.00015".into()), ("INTERNAL_CORE_TRANSFER", "0.0022".into()), ("FRICTION_K", "0.04".into()), ("ROLLING_K", "0.18".into()), ("PERFORMANCE_CURVE", name.to_owned()), ("GRAIN_GAMMA", "1".into()), ("GRAIN_GAIN", "0.2".into()), ("BLISTER_GAMMA", "1".into()), ("BLISTER_GAIN", "0.2".into()), ("COOL_FACTOR", "1.6".into()), ("SURFACE_ROLLING_K", "0.9".into())];
    let (f0, r0, f1, r1, h) = (tire("Street", "ST", 1.22 * d.grip, false), tire("Street", "ST", 1.22 * d.grip, true), tire("Semislicks", "SM", 1.36 * d.grip, false), tire("Semislicks", "SM", 1.36 * d.grip, true), heat("tyre_temp.lut"));
    ini("tyres.ini", &[
        ("HEADER", list! { VERSION = 10 }), ("COMPOUND_DEFAULT", list! { INDEX = 0 }), ("VIRTUALKM", list! { USE_LOAD = 1 }), ("ADDITIONAL1", list! { BLANKETS_TEMP = 80, PRESSURE_TEMPERATURE_GAIN = 0.16, CAMBER_TEMP_SPREAD_K = 1.4 }), ("EXPLOSION", list! { TEMPERATURE = 350 }),
        ("FRONT", &f0), ("REAR", &r0), ("THERMAL_FRONT", &h), ("THERMAL_REAR", &h), ("FRONT_1", &f1), ("REAR_1", &r1), ("THERMAL_FRONT_1", &h), ("THERMAL_REAR_1", &h),
    ]);
    ini("brakes.ini", &[("HEADER", list! { VERSION = 1 }), ("DATA", list! { MAX_TORQUE = format!("{:.0}", g.drive.mass * 1.45 * d.brakes), FRONT_SHARE = 0.65, HANDBRAKE_TORQUE = 1600, COCKPIT_ADJUSTABLE = 0, ADJUST_STEP = 0.5 })]);
    let area = g.width * g.height * 0.85;
    ini("aero.ini", &[
        ("HEADER", list! { VERSION = 2 }),
        ("SLIPSTREAM", list! { EFFECT_GAIN_MULT = 1.0, SPEED_FACTOR_MULT = 1.0 }),
        ("WING_0", list! { NAME = "BODY", CHORD = 1, SPAN = f3(area), POSITION = "0,0,0", LUT_AOA_CL = "wing_body_CL.lut", LUT_GH_CL = "", CL_GAIN = 0.1, LUT_AOA_CD = "wing_body_CD.lut", LUT_GH_CD = "", CD_GAIN = 1.0, ANGLE = 0, ZONE_FRONT_CL = 0, ZONE_FRONT_CD = 0.0004, ZONE_REAR_CL = 0, ZONE_REAR_CD = 0.0004, ZONE_LEFT_CL = 0, ZONE_LEFT_CD = 0, ZONE_RIGHT_CL = 0, ZONE_RIGHT_CD = 0 }),
    ]);
    ini("electronics.ini", &[
        ("HEADER", list! { VERSION = 1 }),
        ("ABS", list! { SLIP_RATIO_LIMIT = 0.12, CURVE = "", PRESENT = 1, ACTIVE = 1, RATE_HZ = 250 }),
        ("TRACTION_CONTROL", list! { SLIP_RATIO_LIMIT = 0.12, CURVE = "", PRESENT = 1, ACTIVE = 1, RATE_HZ = 200, MIN_SPEED_KMH = 15 }),
    ]);
    let nose = g.length / 2.0;
    ini("colliders.ini", &[("COLLIDER_0", list! { CENTRE = format!("0,{:.3},{:.3}", -cg + 0.16, nose - 0.45), SIZE = format!("{:.2},0.05,0.5", half * 1.6), GROUND_ENABLE = 1 }), ("COLLIDER_1", list! { CENTRE = format!("0,{:.3},0", -cg + 0.14), SIZE = format!("{:.2},0.05,{:.2}", half * 1.4, g.wheelbase * 0.55), GROUND_ENABLE = 1 })]);
    ini("lods.ini", &[("COCKPIT_HR", list! { DISTANCE_SWITCH = 6 }), ("LOD_0", list! { FILE = format!("{id}.kn5"), IN = 0, OUT = 1000 })]);
    ini("cameras.ini", &[("CAMERA_0", list! { POSITION = format!("{:.2},{:.2},{:.2}", half + 0.6, 0.3, 1.8), FORWARD = "-0.35,-0.1,-0.93", UP = "0,1,0", FOV = 56, EXPOSURE = 33, EXTERNAL_SOUND = 1 })]);
    ini("dash_cam.ini", &[("DASH_CAM", list! { POS = format!("0,{:.3},0.2", g.height * 0.8 - cg), EXP = 28 })]);
    ini("driver3d.ini", &[("MODEL", list! { NAME = "driver", POSITION = "0,0,0" }), ("STEER_ANIMATION", list! { NAME = "steer.ksanim", LOCK = 360 }), ("HIDE_OBJECT_0", list! { NAME = "STEER_HR" })]);
    ini("lights.ini", &[("HEADER", list! { VERSION = 3 }), ("BRAKE_DISC_GRAPHICS", list! { DISC_LF = "", DISC_RF = "" })]);
    ini("sounds.ini", &[("BACKFIRE", list! { MAXGAS = 0.4, MINRPM = (limit * 0.48).round(), MAXRPM = 15000, TRIGGERGAS = 0.8 }), ("SKIDS", list! { ENTRY_POINT = 0.7, PITCH_BASE = 0.8, PITCH_GAIN = 0.6 }), ("ENGINE", list! { POSITION = "FRONT" })]);
    ini("mirrors.ini", &[("MIRROR_0", list! { NAME = "" })]);
    ini("damage.ini", &[("HEADER", list! { VERSION = 1 }), ("DAMAGE", list! { INITIAL_LEVEL = 0 })]);
    ini("ai.ini", &[
        ("HEADER", list! { VERSION = 3 }), ("GEARS", list! { UP = up, DOWN = down, SLIP_THRESHOLD = 0.9, GAS_CUTOFF_TIME = 0.3 }), ("PEDALS", list! { GASGAIN = 1.8, BRAKE_HINT = 0.95, TRAIL_HINT = 0.5 }),
        ("STEER", list! { STEER_GAIN = 1.5 }), ("LOOKAHEAD", list! { BASE = 12, GAS_BRAKE_LOOKAHEAD = 10 }), ("ULTRA_GRIP", list! { VALUE = 1.2 }),
    ]);
    ini("setup.ini", &[
        ("DISPLAY_METHOD", list! { SHOW_CLICKS = 1 }), ("GEARS", list! { USE_GEARSET = 0 }),
        ("PRESSURE_LF", list! { SHOW_CLICKS = 0, TAB = "TYRES", NAME = "Pressure LF", MIN = 15, MAX = 40, STEP = 1, POS_X = 0, POS_Y = 1, HELP = "HELP_LF_PRESSURE" }),
        ("PRESSURE_RF", list! { SHOW_CLICKS = 0, TAB = "TYRES", NAME = "Pressure RF", MIN = 15, MAX = 40, STEP = 1, POS_X = 1, POS_Y = 1, HELP = "HELP_RF_PRESSURE" }),
        ("PRESSURE_LR", list! { SHOW_CLICKS = 0, TAB = "TYRES", NAME = "Pressure LR", MIN = 15, MAX = 40, STEP = 1, POS_X = 0, POS_Y = 2, HELP = "HELP_LR_PRESSURE" }),
        ("PRESSURE_RR", list! { SHOW_CLICKS = 0, TAB = "TYRES", NAME = "Pressure RR", MIN = 15, MAX = 40, STEP = 1, POS_X = 1, POS_Y = 2, HELP = "HELP_RR_PRESSURE" }),
        ("FUEL", list! { SHOW_CLICKS = 0, TAB = "GENERIC", NAME = "Fuel", MIN = 1, MAX = 65, STEP = 1, POS_X = 0.5, POS_Y = 0, HELP = "HELP_FUEL" }),
    ]);
    let lut = |points: &[(f32, f32)]| points.iter().map(|(a, b)| format!("{a}|{b}\r\n")).collect::<String>();
    out.push(("power.lut".into(), lut(&d.curve())));
    out.push(("tyre_wear.lut".into(), lut(&[(0.0, 100.0), (100.0, 98.0), (400.0, 95.0), (1000.0, 88.0)])));
    out.push(("tyre_temp.lut".into(), lut(&[(0.0, 0.85), (40.0, 0.93), (70.0, 0.99), (80.0, 1.0), (100.0, 1.0), (120.0, 0.97), (160.0, 0.88)])));
    out.push(("wing_body_CL.lut".into(), lut(&[(-15.0, 0.0), (0.0, 0.0), (15.0, 0.0)])));
    out.push(("wing_body_CD.lut".into(), lut(&[(-15.0, 0.36), (0.0, 0.34), (15.0, 0.36)])));
    out
}

/// Light in color, neon and smoke for the graphics extension of the game
fn extension(car: &Car, d: &Drive) -> String {
    let spots = spots(car);
    let color = |c: [u8; 3], strength: f32| format!("{:.3}, {:.3}, {:.3}, {strength:.1}", f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0);
    let head = &spots[0].place;
    let mut t = format!("[LIGHT_EXTRA_1]\r\n; headlights, left and right\r\nPOSITION = {:.3}, {:.3}, {:.3}\r\nMIRROR = {:.3}\r\nDIRECTION = 0, -0.05, 1\r\nCOLOR = {}\r\nSPOT = 60\r\nSPOT_SHARPNESS = 0.4\r\nRANGE = 45\r\nBIND_TO_HEADLIGHTS = 1\r\n\r\n", 0.0, head.y, head.z, head.x, color(d.lights.head, 12.0 * d.lights.strength));
    if let Some(neon) = d.lights.neon {
        for (i, z) in [car.high.z * 0.45, 0.0, car.low.z * 0.45].iter().enumerate() {
            t += &format!("[LIGHT_EXTRA_{}]\r\n; neon\r\nPOSITION = 0, 0.15, {z:.3}\r\nMIRROR = {:.3}\r\nDIRECTION = 0, -1, 0\r\nCOLOR = {}\r\nSPOT = 170\r\nSPOT_SHARPNESS = 0.1\r\nRANGE = 1.6\r\nBIND_TO_HEADLIGHTS = 1\r\nAFFECTS_TRACK = 1\r\n\r\n", i + 2, car.high.x * 0.55, color(neon, 8.0));
        }
    }
    t
}

/// Flames of the exhaust when the gas is let go
fn flames(car: &Car, g: &Guess) -> String {
    let cg = g.height * 0.38;
    let middle = (car.places[0].z + car.places[2].z) / 2.0;
    let mut t = "[HEADER]\r\nEDIT_BIG=0\r\nEDIT_STATE=4\r\nBURN_FUEL_MULT=10\r\nFLASH_THRESHOLD=7\r\n\r\n".to_owned();
    for (i, s) in spots(car)[2..].iter().enumerate() {
        t += &format!("[FLAME_{i}]\r\nPOSITION={:.3},{:.3},{:.3}\r\nDIRECTION=0,0,-1\r\nVSCALE_START=0.2\r\nVSCALE_GAIN=0.1\r\nSIZE_START=0.04\r\nSIZE_END=0.12\r\nGROUP=0\r\n\r\n", s.place.x, s.place.y - cg, s.place.z - middle);
    }
    t
}

pub fn ui(info: &Info, g: &Guess) -> String {
    let t = g.drive.torque;
    let curve = g.drive.curve();
    let hp = |c: &(f32, f32)| f64::from(c.0 * c.1 / 9549.0 * 1.36);
    let most = curve.iter().map(hp).fold(1.0, f64::max);
    let value = serde_json::json!({
        "name": info.title, "brand": info.title.split_whitespace().next().unwrap_or("Mod"), "description": info.about, "tags": ["street", g.drive.driven().to_lowercase(), "manual"], "class": "street",
        "specs": {"bhp": format!("{most:.0}bhp"), "torque": format!("{t:.0}Nm"), "weight": format!("{:.0}kg", g.drive.mass), "topspeed": format!("{:.0}km/h", g.drive.speed), "acceleration": "-", "pwratio": format!("{:.2}kg/hp", f64::from(g.drive.mass) / most), "range": 0},
        "torqueCurve": curve.iter().map(|c| vec![format!("{:.0}", c.0), format!("{:.0}", c.1)]).collect::<Vec<_>>(),
        "powerCurve": curve.iter().map(|c| vec![format!("{:.0}", c.0), format!("{:.0}", hp(c))]).collect::<Vec<_>>(),
        "author": info.author(), "version": info.version, "year": 2024
    });
    serde_json::to_string_pretty(&value).expect("plain values")
}

/// A skin: the paint as a picture, and what the menu shows
pub fn skin(made: &mut Made, id: &str, name: &str, paint: &Image, color: [u8; 3]) -> Result<()> {
    let folder = format!("content/cars/{id}/skins/{name}");
    made.add(format!("{folder}/{PAINT}"), dds_of(paint)?);
    made.add(format!("{folder}/livery.png"), plain([color[0], color[1], color[2], 255], 64).to_png()?);
    made.text(format!("{folder}/ui_skin.json"), serde_json::to_string_pretty(&serde_json::json!({"skinname": name.replace('_', " "), "drivername": "", "country": "", "team": "", "number": "0", "priority": 1})).expect("plain values"));
    Ok(())
}

pub fn car(car: &Car, info: &Info) -> Result<Made> {
    let mut made = Made::default();
    let (g, folder) = (guess(car), format!("content/cars/{}", info.id));
    made.add(format!("{folder}/{}.kn5", info.id), model(car, info)?.write()?);
    made.add(format!("{folder}/collider.kn5"), collider(car)?);
    let own = |name: &str| g.drive.own.iter().any(|f| f.0 == name);
    for (name, text) in data(&g, &info.title, &info.id) {
        // Engine, gearbox and the rest of a real car come unchanged.
        if !own(&format!("data/{name}")) {
            made.text(format!("{folder}/data/{name}"), text);
        }
    }
    let old = g.drive.own.iter().find_map(|f| f.0.strip_prefix("sfx/")?.strip_suffix(".bank").map(str::to_owned));
    for (name, data) in g.drive.own.iter().filter(|f| f.0.starts_with("data/") || f.0.starts_with("sfx/")) {
        match &old {
            // The list of sounds names the car they belong to, and the bank carries its name.
            Some(old) if name.eq_ignore_ascii_case("sfx/GUIDs.txt") => made.text(format!("{folder}/{name}"), String::from_utf8_lossy(data).replace(&format!("cars/{old}/"), &format!("cars/{}/", info.id)).replace(&format!("bank:/{old}"), &format!("bank:/{}", info.id))),
            Some(old) if *name == format!("sfx/{old}.bank") => made.add(format!("{folder}/sfx/{}.bank", info.id), data.clone()),
            _ => made.add(format!("{folder}/{name}"), data.clone()),
        }
    }
    made.text(format!("{folder}/extension/ext_config.ini"), extension(car, &g.drive));
    if !own("data/flames.ini") && g.drive.smoke > 0.0 && g.drive.engine != Engine::Electric {
        made.text(format!("{folder}/data/flames.ini"), flames(car, &g));
    }
    made.text(format!("{folder}/ui/ui_car.json"), ui(info, &g));
    let body = car.paints.iter().find(|p| p.kind == Kind::Paint).map_or([180, 20, 20], |p| p.color);
    made.add(format!("{folder}/ui/badge.png"), plain([body[0], body[1], body[2], 255], 128).to_png()?);
    let mut used = BTreeSet::new();
    for (name, c) in [("00_original", body), ("01_black", [14, 14, 16]), ("02_white", [235, 235, 235]), ("03_silver", [150, 152, 156]), ("04_blue", [20, 60, 150])] {
        if used.insert(c) {
            skin(&mut made, &info.id, name, &plain([c[0], c[1], c[2], 255], 64), c)?;
        }
    }
    let (low, high) = bounds(car.pieces.iter().flat_map(|p| &p.geometry.positions));
    if (high - low).length() > 20.0 {
        made.note("The car is longer than 20 meters. Check the size before converting");
    }
    if car.drive.is_none() {
        made.note("Physics are values to start from. Set them under Physics & sound, or take them from a car of the game");
    }
    if old.is_none() {
        made.note("The car is silent until it has an engine sound: the game plays packed sound banks only. Take a car of the game under Physics & sound, and its sound comes with it");
    } else {
        made.note("The engine sound comes from the car you chose. Do not pass it on without the permission of its maker");
    }
    made.note("Headlights in color, neon and smoke need the graphics extension most players have; without it the car shows no neon");
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_car_has_everything_the_game_looks_for() {
        let info = Info { id: "box_car".into(), title: "Box Car".into(), ..Info::default() };
        let made = car(&crate::car::tests::sample(), &info).unwrap();
        let of = |n: &str| &made.files.iter().find(|f| f.0.ends_with(n)).unwrap_or_else(|| panic!("{n}")).1;
        let model = Kn5::read(of("box_car.kn5")).unwrap();
        let meshes = model.meshes();
        for w in ["WHEEL_LF", "WHEEL_RF", "WHEEL_LR", "WHEEL_RR"] {
            assert!(meshes.iter().any(|m| m.0.contains(w)), "{w}");
        }
        // Left in the game is at +x, as here.
        let left = meshes.iter().find(|m| m.0.contains("WHEEL_LF")).unwrap();
        assert!(left.1.geometry.positions[0].x > 0.5 && left.1.geometry.positions[0].z > 0.5);
        for m in &model.materials {
            assert!(m.textures.iter().all(|t| model.textures.iter().any(|x| x.0 == t.2)), "{m:?}");
        }
        assert!(Kn5::read(of("collider.kn5")).unwrap().meshes()[0].1.geometry.positions.iter().all(|p| p.y > 0.1));
        let text = String::from_utf8(of("suspensions.ini").clone()).unwrap();
        assert!(text.contains("WHEELBASE=2.600"), "{text}");
    }
}
