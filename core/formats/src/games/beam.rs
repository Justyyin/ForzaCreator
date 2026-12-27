//! A car for BeamNG.drive: model as Collada, materials, and nodes and beams that carry wheels, engine and steering.
//! In the game +X is left, +Y back and +Z up.

use super::{Guess, Info, Made, dds_of, drive::{Drive, Engine}, guess, plain};
use crate::{Result, car::{Car, Kind, WHEELS}, geometry::Geometry};
use glam::Vec3;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write};

fn turn(p: Vec3) -> Vec3 {
    Vec3::new(p.x, -p.z, p.y)
}

/// Letters of the wheels, in the order of [`WHEELS`]
const SHORT: [&str; 4] = ["FR", "FL", "RR", "RL"];

/// A model as Collada. Each object is one mesh with a material for each of its parts.
pub fn collada(objects: &BTreeMap<String, Vec<(String, Geometry)>>, title: &str) -> String {
    let safe = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\">\n<asset><contributor><authoring_tool>Torqsmith</authoring_tool></contributor><unit name=\"meter\" meter=\"1\"/><up_axis>Z_UP</up_axis></asset>\n");
    let mut materials: Vec<&String> = objects.values().flatten().map(|m| &m.0).collect();
    materials.sort();
    materials.dedup();
    out += "<library_effects>\n";
    for m in &materials {
        let _ = writeln!(out, "<effect id=\"{0}-effect\"><profile_COMMON><technique sid=\"common\"><lambert><diffuse><color>0.8 0.8 0.8 1</color></diffuse></lambert></technique></profile_COMMON></effect>", safe(m));
    }
    out += "</library_effects>\n<library_materials>\n";
    for m in &materials {
        let _ = writeln!(out, "<material id=\"{0}-material\" name=\"{0}\"><instance_effect url=\"#{0}-effect\"/></material>", safe(m));
    }
    out += "</library_materials>\n<library_geometries>\n";
    for (name, parts) in objects {
        let id = safe(name);
        let all = crate::car::join(parts.iter().map(|p| &p.1));
        let count = all.positions.len();
        let _ = writeln!(out, "<geometry id=\"{id}-mesh\" name=\"{id}\"><mesh>");
        let mut source = |kind: &str, axes: &[&str], values: String| {
            let n = axes.len();
            let _ = writeln!(out, "<source id=\"{id}-{kind}\"><float_array id=\"{id}-{kind}-array\" count=\"{}\">{values}</float_array><technique_common><accessor source=\"#{id}-{kind}-array\" count=\"{count}\" stride=\"{n}\">{}</accessor></technique_common></source>", count * n, axes.iter().map(|a| format!("<param name=\"{a}\" type=\"float\"/>")).collect::<String>());
        };
        let write = |list: &[Vec3]| { let mut t = String::with_capacity(list.len() * 24); for p in list { let _ = write!(t, "{:.5} {:.5} {:.5} ", p.x, p.y, p.z); } t };
        source("positions", &["X", "Y", "Z"], write(&all.positions));
        source("normals", &["X", "Y", "Z"], write(&all.normals));
        let mut uvs = String::new();
        for i in 0..count {
            let uv = all.uvs.first().and_then(|u| u.get(i)).copied().unwrap_or_default();
            let _ = write!(uvs, "{:.5} {:.5} ", uv.x, uv.y);
        }
        source("uv", &["S", "T"], uvs);
        let _ = writeln!(out, "<vertices id=\"{id}-vertices\"><input semantic=\"POSITION\" source=\"#{id}-positions\"/></vertices>");
        let mut start = 0;
        for (material, g) in parts {
            let _ = write!(out, "<triangles material=\"{}\" count=\"{}\"><input semantic=\"VERTEX\" source=\"#{id}-vertices\" offset=\"0\"/><input semantic=\"NORMAL\" source=\"#{id}-normals\" offset=\"0\"/><input semantic=\"TEXCOORD\" source=\"#{id}-uv\" offset=\"0\" set=\"0\"/><p>", safe(material), g.indices.len() / 3);
            for i in &g.indices {
                let _ = write!(out, "{} ", i + start);
            }
            out += "</p></triangles>\n";
            start += g.positions.len() as u32;
        }
        out += "</mesh></geometry>\n";
    }
    let _ = writeln!(out, "</library_geometries>\n<library_visual_scenes><visual_scene id=\"Scene\" name=\"{}\">", safe(title));
    for (name, parts) in objects {
        let id = safe(name);
        let mut used: Vec<&String> = parts.iter().map(|p| &p.0).collect();
        used.dedup();
        let binds: String = used.iter().map(|m| format!("<instance_material symbol=\"{0}\" target=\"#{0}-material\"/>", safe(m))).collect();
        let _ = writeln!(out, "<node id=\"{id}\" name=\"{id}\" type=\"NODE\"><matrix sid=\"transform\">1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1</matrix><instance_geometry url=\"#{id}-mesh\" name=\"{id}\"><bind_material><technique_common>{binds}</technique_common></bind_material></instance_geometry></node>");
    }
    out + "</visual_scene></library_visual_scenes>\n<scene><instance_visual_scene url=\"#Scene\"/></scene>\n</COLLADA>\n"
}

/// Lights that shine: headlights, brake lights and neon. They hang on the nodes of the frame.
fn props(car: &Car, d: &Drive) -> Vec<Value> {
    let zero = json!({"x": 0, "y": 0, "z": 0});
    let mut out = vec![json!(["func", "mesh", "idRef:", "idX:", "idY:", "baseRotation", "rotation", "translation", "min", "max", "offset", "multiplier"])];
    let mut light = |func: &str, kind: &str, node: [&str; 3], turned: Value, color: [u8; 3], strength: f32, wide: [f32; 2], range: f32| {
        out.push(json!([func, kind, node[0], node[1], node[2], turned, zero, zero, 0, 0, 0, 1, {"lightInnerAngle": wide[0], "lightOuterAngle": wide[1], "lightBrightness": strength, "lightRange": range, "lightColor": {"r": color[0], "g": color[1], "b": color[2], "a": 255}, "lightAttenuation": {"x": 0, "y": 1, "z": 1}, "lightCastShadows": false}]));
    };
    for (node, side) in [("b01l", "b01m"), ("b01r", "b01m")] {
        light("lowhighbeam", "SPOTLIGHT", [node, side, "b02m"], json!({"x": 0, "y": 0, "z": 0}), d.lights.head, 0.6 * d.lights.strength, [40.0, 80.0], 80.0);
    }
    for (node, side) in [("b51l", "b51m"), ("b51r", "b51m")] {
        light("brakelights", "POINTLIGHT", [node, side, "b52m"], zero.clone(), [255, 20, 10], 0.25, [0.0, 180.0], 5.0);
    }
    if let Some(neon) = d.lights.neon.filter(|_| car.has_wheels || car.radius > 0.0) {
        for node in [["b10m", "b10l", "b20m"], ["b20m", "b20l", "b30m"], ["b30m", "b30l", "b40m"]] {
            light("lowhighbeam", "POINTLIGHT", node, zero.clone(), neon, 0.5, [0.0, 180.0], 2.5);
        }
    }
    out
}

/// Nodes and beams. The frame is a grid; every wheel hangs on two arms, a rod and a spring.
fn jbeam(car: &Car, info: &Info, g: &Guess, meshes: &[String]) -> Value {
    let (id, d) = (&info.id, &g.drive);
    let (low, high) = (car.low, car.high);
    let floor = (car.radius * 0.75).max(0.15);
    let mut nodes: Vec<(String, Vec3)> = Vec::new();
    let (front, rear) = ((car.places[0].z + car.places[1].z) / 2.0, (car.places[2].z + car.places[3].z) / 2.0);
    let rows = [high.z * 0.94, front, (front * 2.0 + rear) / 3.0, (front + rear * 2.0) / 3.0, rear, low.z * 0.94];
    let sides = [("l", high.x * 0.8), ("m", 0.0), ("r", low.x * 0.8)];
    let levels = [floor, (floor + high.y * 0.62) / 2.0, high.y * 0.62];
    for (r, z) in rows.iter().enumerate() {
        for (l, y) in levels.iter().enumerate() {
            for (s, x) in sides {
                nodes.push((format!("b{r}{l}{s}"), Vec3::new(x, *y, *z)));
            }
        }
    }
    for r in [2, 3] {
        for (s, x) in sides {
            nodes.push((format!("b{r}3{s}"), Vec3::new(x * 0.7, high.y * 0.95, rows[r])));
        }
    }
    let frame = nodes.len();
    // Neighbors hold each other, also across.
    let (mut beams, reach) = (Vec::new(), |a: &str, b: &str| {
        let n = |t: &str, i: usize| i32::from(t.as_bytes()[i]);
        let side = |t: &str| "lmr".find(&t[3..]).unwrap_or(0) as i32;
        (n(a, 1) - n(b, 1)).abs() <= 1 && (n(a, 2) - n(b, 2)).abs() <= 1 && (side(a) - side(b)).abs() <= 1
    });
    for a in 0..frame {
        for b in a + 1..frame {
            if reach(&nodes[a].0, &nodes[b].0) {
                beams.push(json!([nodes[a].0, nodes[b].0]));
            }
        }
    }
    // Every wheel gets its mounts on the frame and an upright with the axle.
    let (mut mounts, mut uprights, mut arms, mut springs, mut hydros, mut wheels) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut held = Vec::new();
    for (w, short) in SHORT.iter().enumerate() {
        let (p, out) = (car.places[w], if w % 2 == 1 { 1.0 } else { -1.0 });
        let s = short.to_lowercase();
        let half = (p.x.abs() * 0.5).min(0.36);
        let at = |x: f32, y: f32, z: f32| p + Vec3::new(x * out, y, z);
        for (n, v) in [("ua", at(-half, 0.12, 0.16)), ("ub", at(-half, 0.12, -0.16)), ("la", at(-half, -0.10, 0.18)), ("lb", at(-half, -0.10, -0.18)), ("rk", at(-half, 0.0, -0.12)), ("sp", at(-half * 0.7, 0.45, 0.0))] {
            let name = format!("{s}{n}");
            let mut near: Vec<(f32, &String)> = nodes[..frame].iter().map(|f| (f.1.distance(v), &f.0)).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            held.extend(near.iter().take(7).map(|f| json!([name, f.1])));
            mounts.push((name, v));
        }
        for (n, v) in [("hi", at(-0.12, 0.0, 0.0)), ("ho", at(0.05, 0.0, 0.0)), ("ht", at(-0.10, 0.13, 0.0)), ("hb", at(-0.08, -0.12, 0.0)), ("hs", at(-0.10, 0.0, -0.12))] {
            uprights.push((format!("{s}{n}"), v));
        }
        let own = ["hi", "ho", "ht", "hb", "hs"];
        for a in 0..5 {
            for b in a + 1..5 {
                held.push(json!([format!("{s}{}", own[a]), format!("{s}{}", own[b])]));
            }
        }
        for (a, b) in [("ht", "ua"), ("ht", "ub"), ("hb", "la"), ("hb", "lb")] {
            arms.push(json!([format!("{s}{a}"), format!("{s}{b}")]));
        }
        if w < 2 {
            hydros.push(json!([format!("{s}hs"), format!("{s}rk"), {"inputFactor": 0.22 * out, "inLimit": 0.0, "outLimit": 2.0, "steeringWheelLock": 450, "inRate": 2.5, "outRate": 2.5}]));
        } else {
            arms.push(json!([format!("{s}hs"), format!("{s}rk")]));
        }
        springs.push(json!([format!("{s}hb"), format!("{s}sp")]));
        wheels.push((w < 2, json!([short, format!("wheel_{short}"), format!("tire_{short}"), format!("{s}hi"), format!("{s}ho"), 9999, format!("{s}hb"), if out > 0.0 { -1 } else { 1 }])));
    }
    let list = |all: &[(String, Vec3)]| -> Vec<Value> {
        let r = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
        all.iter().map(|(n, p)| { let p = turn(*p); json!([n, r(p.x), r(p.y), r(p.z)]) }).collect()
    };
    let weight = |total: f32, count: usize| f64::from((total / count as f32 * 100.0).round() / 100.0);
    let mut node_list = vec![json!(["id", "posX", "posY", "posZ"]), json!({"collision": true, "selfCollision": true, "frictionCoef": 0.5, "nodeMaterial": "|NM_METAL", "group": format!("{id}_body"), "nodeWeight": weight(g.drive.mass * 0.72, frame)})];
    node_list.extend(list(&nodes));
    node_list.push(json!({"collision": false, "selfCollision": false, "group": "", "nodeWeight": weight(g.drive.mass * 0.10, mounts.len())}));
    node_list.extend(list(&mounts));
    node_list.push(json!({"nodeWeight": weight(g.drive.mass * 0.09, uprights.len())}));
    node_list.extend(list(&uprights));
    let spring = f64::from(g.drive.mass * 9.81 / 4.0 / 0.09 * d.springs).round();
    let mut beam_list = vec![json!(["id1:", "id2:"]), json!({"beamPrecompression": 1, "beamType": "|NORMAL", "beamLongBound": 1.0, "beamShortBound": 1.0, "beamSpring": 2_500_000, "beamDamp": 120, "beamDeform": (g.drive.mass * 38.0 / d.dents.max(0.05)).round(), "beamStrength": "FLT_MAX"})];
    beam_list.extend(beams);
    beam_list.push(json!({"beamSpring": 6_000_000, "beamDamp": 150, "beamDeform": 160_000, "beamStrength": 900_000}));
    beam_list.extend(held);
    beam_list.push(json!({"beamSpring": 8_000_000, "beamDamp": 200, "beamDeform": (90_000.0 / d.parts.max(0.05)).round(), "beamStrength": (500_000.0 / d.parts.max(0.05)).round()}));
    beam_list.extend(arms);
    beam_list.push(json!({"beamType": "|BOUNDED", "beamLongBound": 0.2, "beamShortBound": 0.2, "beamLimitSpring": spring * 20.0, "beamLimitDamp": 2500, "beamSpring": spring, "beamDamp": (spring * 0.09).round(), "beamPrecompression": 1.12, "beamDeform": 120_000, "beamStrength": 600_000}));
    beam_list.extend(springs);
    beam_list.push(json!({"beamType": "|NORMAL", "beamPrecompression": 1}));
    // Smoke and flames come out between the last nodes of the exhaust.
    if d.engine != Engine::Electric && d.smoke > 0.0 {
        beam_list.push(json!(["b30m", "b40m", {"isExhaust": "mainEngine"}]));
        beam_list.push(json!(["b40m", "b50m", {"isExhaust": "mainEngine"}]));
    }
    // A skin of triangles for the air and for other cars
    let mut triangles = vec![json!(["id1:", "id2:", "id3:"]), json!({"groundModel": "metal", "dragCoef": 9})];
    for r in 0..rows.len() - 1 {
        let q = r + 1;
        let quads = [[format!("b{r}0l"), format!("b{q}0l"), format!("b{q}2l"), format!("b{r}2l")], [format!("b{r}0r"), format!("b{r}2r"), format!("b{q}2r"), format!("b{q}0r")], [format!("b{r}2r"), format!("b{r}2l"), format!("b{q}2l"), format!("b{q}2r")], [format!("b{r}0r"), format!("b{q}0r"), format!("b{q}0l"), format!("b{r}0l")]];
        for [a, b, c, d] in quads {
            triangles.push(json!([a, b, c]));
            triangles.push(json!([a, c, d]));
        }
    }
    let mut wheel_list = vec![
        json!(["name", "hubGroup", "group", "node1:", "node2:", "nodeS", "nodeArm:", "wheelDir"]),
        json!({"hasTire": true, "hubRadius": g.radius * 0.7, "radius": g.radius, "hubWidth": g.tire_width * 0.9, "tireWidth": g.tire_width, "wheelOffset": 0.0, "numRays": 16}),
        json!({"hubTreadBeamSpring": 901_000, "hubTreadBeamDamp": 6, "hubPeripheryBeamSpring": 901_000, "hubPeripheryBeamDamp": 6, "hubSideBeamSpring": 1_351_000, "hubSideBeamDamp": 6, "hubNodeWeight": 0.45, "hubNodeMaterial": "|NM_METAL", "hubFrictionCoef": 0.5, "hubBeamDeform": 60_000, "hubBeamStrength": 260_000}),
        json!({"enableTireLbeams": true, "enableTreadReinfBeams": true, "enableTirePeripheryReinfBeams": true, "wheelSideBeamSpring": 18_000, "wheelSideBeamDamp": 25, "wheelSideBeamSpringExpansion": 281_000, "wheelSideBeamDampExpansion": 30, "wheelTreadBeamSpring": 80_000, "wheelTreadBeamDamp": 60, "wheelTreadReinfBeamSpring": 140_000, "wheelTreadReinfBeamDamp": 50, "wheelPeripheryBeamSpring": 45_000, "wheelPeripheryBeamDamp": 25, "wheelPeripheryReinfBeamSpring": 110_000, "wheelPeripheryReinfBeamDamp": 25}),
        json!({"nodeWeight": 0.16, "nodeMaterial": "|NM_RUBBER", "triangleCollision": false, "pressurePSI": 32, "dragCoef": 5, "frictionCoef": 1.0, "slidingFrictionCoef": 1.0, "treadCoef": 0.6, "noLoadCoef": 1.45 * d.grip, "loadSensitivitySlope": 0.000_17, "fullLoadCoef": 0.5 * d.grip, "softnessCoef": 0.7}),
        json!({"selfCollision": false, "collision": true}),
    ];
    for front in [true, false] {
        wheel_list.push(json!({"brakeTorque": (g.drive.mass * d.brakes * if front { 2.1 } else { 1.2 }).round(), "parkingTorque": if front { 0 } else { 1800 }, "enableABS": true, "propulsed": u8::from(if front { d.front > 0.04 } else { d.front < 0.96 })}));
        wheel_list.extend(wheels.iter().filter(|w| w.0 == front).map(|w| w.1.clone()));
    }
    let mut flex = vec![json!(["mesh", "[group]:", "nonFlexMaterials"])];
    for mesh in meshes {
        let group = SHORT.iter().find(|s| mesh.ends_with(&format!("_wheel_{s}"))).map_or_else(|| json!([format!("{id}_body")]), |s| json!([format!("wheel_{s}"), format!("tire_{s}")]));
        flex.push(json!([mesh, group]));
    }
    let curve: Vec<Value> = std::iter::once(json!(["rpm", "torque"])).chain(d.curve().into_iter().enumerate().map(|(i, (r, t))| json!([r, if i == 0 && d.engine != Engine::Electric { 0.0 } else { t }]))).collect();
    let last = f64::from((d.last(g.radius) * 100.0).round() / 100.0);
    let diff = |name: &str, input: &str, output: u8| json!(["differential", name, input, output, {"diffType": "lsd", "gearRatio": last, "lsdPreload": 60, "lsdLockCoef": 0.15, "lsdRevLockCoef": 0.08}]);
    let shaft = |wheel: &str, input: &str, output: u8| json!(["shaft", format!("wheelaxle{wheel}"), input, output, {"connectedWheel": wheel}]);
    let mut train = vec![json!(["type", "name", "inputName", "inputIndex"]), json!(["combustionEngine", "mainEngine", "dummy", 0]), json!(["frictionClutch", "clutch", "mainEngine", 1]), json!(["manualGearbox", "gearbox", "clutch", 1])];
    let (mut rear_in, mut front_in) = (("gearbox", 1), ("gearbox", 1));
    if d.driven() == "AWD" {
        train.push(json!(["differential", "centerdiff", "gearbox", 1, {"diffType": "lsd", "gearRatio": 1.0, "diffTorqueSplit": 1.0 - d.front, "lsdPreload": 30, "lsdLockCoef": 0.1}]));
        (rear_in, front_in) = (("centerdiff", 1), ("centerdiff", 2));
    }
    if d.front < 0.96 {
        train.extend([diff("differential_R", rear_in.0, rear_in.1), shaft("RL", "differential_R", 1), shaft("RR", "differential_R", 2)]);
    }
    if d.front > 0.04 {
        train.extend([diff("differential_F", front_in.0, front_in.1), shaft("FL", "differential_F", 1), shaft("FR", "differential_F", 2)]);
    }
    let gears: Vec<f64> = [-3.4, 0.0].into_iter().chain(d.gears.iter().map(|g| f64::from((g * 100.0).round() / 100.0))).collect();
    let mut engine = json!({"torque": curve, "idleRPM": d.idle, "maxRPM": d.redline, "inertia": 0.15, "friction": 18, "dynamicFriction": 0.024, "engineBrakeTorque": 50, "requiredEnergyType": "gasoline", "energyStorage": "mainTank", "revLimiterType": "soft", "torqueReactionNodes:": ["b10l", "b10r", "b12m"], "waterDamage": {"[engineGroup]:": []}, "particulates": 0.04 * d.smoke,
        "maxOverRevDamage": (1500.0 / d.wear.max(0.05)).round(), "maxTorqueRating": (d.torque * 1.6 / d.wear.max(0.3)).round(), "instantAfterFireCoef": 1.0, "sustainedAfterFireCoef": 0.75});
    // Sounds of the game, by the engines they were recorded from
    let sample = match d.engine.cylinders() { 0 => None, 1..=6 => Some(("i4p_01600cc_motorsport_02", 4)), _ => Some(("V8_cross", 8)) };
    let mut sound = [Value::Null, Value::Null];
    if let Some((name, cylinders)) = sample {
        engine["soundConfig"] = json!("soundConfig");
        engine["soundConfigExhaust"] = json!("soundConfigExhaust");
        sound = [json!({"sampleName": format!("{name}_engine"), "intakeMuffling": 1, "mainGain": -8, "onLoadGain": 1, "offLoadGain": 0.6, "maxLoadMix": 0.75, "minLoadMix": 0, "fundamentalFrequencyCylinderCount": cylinders, "eqFundamentalGain": -2}), json!({"sampleName": format!("{name}_exhaust"), "mainGain": 2, "onLoadGain": 1, "offLoadGain": 0.6, "maxLoadMix": 0.75, "minLoadMix": 0, "fundamentalFrequencyCylinderCount": cylinders, "eqFundamentalGain": -3})];
    }
    let mut out = json!({ id: {
        "information": {"authors": info.author(), "name": info.title, "value": 25_000},
        "slotType": "main",
        "slots": [["type", "default", "description"], ["paint_design", "", "Paint Design"]],
        "refNodes": [["ref:", "back:", "left:", "up:"], ["b20m", "b30m", "b20l", "b21m"]],
        "cameraExternal": {"distance": g.length * 1.35, "distanceMin": g.length * 0.6, "offset": {"x": 0.0, "y": 0.2, "z": 0.5}, "fov": 65},
        "cameraChase": {"distance": g.length * 1.4, "distanceMin": g.length * 0.6, "defaultRotation": {"x": 0, "y": -10, "z": 0}, "offset": {"x": 0.0, "y": 0.2, "z": 0.5}, "fov": 65},
        "camerasInternal": [["type", "x", "y", "z", "fov", "id1:", "id2:", "id3:", "id4:", "id5:", "id6:"], ["driver", 0.36, turn(Vec3::new(0.0, 0.0, (rows[2] + rows[3]) / 2.0)).y, high.y * 0.82, 65, "b21l", "b21r", "b31l", "b31r", "b32l", "b32r"]],
        "nodes": node_list, "beams": beam_list, "triangles": triangles, "flexbodies": flex,
        "hydros": std::iter::once(json!(["id1:", "id2:"])).chain([json!({"beamSpring": 8_000_000, "beamDamp": 200, "beamDeform": 90_000, "beamStrength": 500_000})]).chain(hydros).collect::<Vec<_>>(),
        "pressureWheels": wheel_list,
        "controller": [["fileName"], ["vehicleController", {}]],
        "vehicleController": {"automaticModes": "PRNDS", "clutchLaunchStartRPM": 1500, "clutchLaunchTargetRPM": 2800, "lowShiftDownRPM": (d.redline * 0.2).round(), "highShiftDownRPM": (d.redline * 0.48).round(), "lowShiftUpRPM": (d.redline * 0.42).round(), "highShiftUpRPM": (d.redline * 0.95).round(), "shiftLogicName": "manualGearbox"},
        "powertrain": train,
        "mainEngine": engine,
        "clutch": {"clutchFreePlay": 0.125},
        "gearbox": {"gearRatios": gears},
        "energyStorage": [["type", "name"], ["fuelTank", "mainTank"]],
        "mainTank": {"energyType": "gasoline", "fuelCapacity": d.tank, "startingFuelCapacity": (d.tank * 0.7).round()},
        "props": props(car, d)
    }});
    if sample.is_some() {
        let part = &mut out[id.as_str()];
        [part["soundConfig"], part["soundConfigExhaust"]] = sound;
    }
    out
}

pub fn car(car: &Car, info: &Info) -> Result<Made> {
    let mut made = Made::default();
    let (id, g) = (&info.id, guess(car));
    let folder = format!("vehicles/{id}");
    let name = |number: usize| format!("{id}_{}", car.paints[number].name.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
    let mut objects: BTreeMap<String, Vec<(String, Geometry)>> = BTreeMap::new();
    for ((part, number), g) in car.meshes() {
        let object = WHEELS.iter().position(|w| *w == part).map_or_else(|| format!("{id}_{part}"), |w| format!("{id}_wheel_{}", SHORT[w]));
        let g = Geometry { positions: g.positions.iter().map(|p| turn(*p)).collect(), normals: g.normals.iter().map(|p| turn(*p)).collect(), ..g };
        objects.entry(object).or_default().push((format!("{}_{number}", name(number)), g));
    }
    made.text(format!("{folder}/{id}.dae"), collada(&objects, &info.title));
    let mut materials = serde_json::Map::new();
    for (number, p) in car.paints.iter().enumerate() {
        let (metal, rough) = match p.kind { Kind::Paint | Kind::Coat => (0.4, 0.3), Kind::Chrome => (1.0, 0.05), Kind::Metal => (0.9, 0.35), Kind::Glass => (0.0, 0.02), Kind::Lamp => (0.0, 0.1), Kind::Rubber => (0.0, 0.9), Kind::Plain => (0.0, 0.7) };
        let mut stage = json!({"metallicFactor": metal, "roughnessFactor": rough, "baseColorFactor": [f32::from(p.color[0]) / 255.0, f32::from(p.color[1]) / 255.0, f32::from(p.color[2]) / 255.0, 1.0]});
        if let Some(t) = p.picture.as_ref().filter(|t| car.pictures.contains_key(*t)) {
            stage["baseColorMap"] = json!(format!("/{folder}/{t}.dds"));
            stage["baseColorFactor"] = json!([1.0, 1.0, 1.0, 1.0]);
        }
        if p.kind == Kind::Paint {
            stage["baseColorFactor"] = json!([1.0, 1.0, 1.0, 1.0]);
            stage["instanceDiffuse"] = json!(true);
            stage["clearCoatFactor"] = json!(1.0);
            stage["clearCoatRoughnessFactor"] = json!(0.03);
        }
        if p.kind == Kind::Glass {
            stage["opacityFactor"] = json!(f32::from(p.alpha) / 255.0);
        }
        let key = format!("{}_{number}", name(number));
        materials.insert(key.clone(), json!({"name": key, "mapTo": key, "class": "Material", "Stages": [stage, {}, {}, {}], "activeLayers": 1, "version": 1.5, "translucent": p.kind == Kind::Glass, "translucentZWrite": false, "translucentRecvShadows": true, "castShadows": p.kind != Kind::Glass}));
    }
    let pretty = |v: &Value| serde_json::to_string_pretty(v).expect("plain values");
    made.text(format!("{folder}/main.materials.json"), pretty(&Value::Object(materials)));
    for (t, image) in &car.pictures {
        if car.paints.iter().any(|p| p.picture.as_ref() == Some(t)) {
            made.add(format!("{folder}/{t}.dds"), dds_of(image)?);
        }
    }
    let meshes: Vec<String> = objects.into_keys().collect();
    made.text(format!("{folder}/{id}.jbeam"), pretty(&jbeam(car, info, &g, &meshes)));
    let body = car.paints.iter().find(|p| p.kind == Kind::Paint).map_or([180, 20, 20], |p| p.color);
    let [r, gr, b] = body.map(|c| f32::from(c) / 255.0);
    let paint = json!({"baseColor": [r, gr, b, 1.0], "metallic": 0.4, "roughness": 0.3, "clearcoat": 1.0, "clearcoatRoughness": 0.03});
    made.text(format!("{folder}/info.json"), pretty(&json!({"Name": info.title, "Brand": "", "Author": info.author(), "Country": "", "Description": info.about, "Type": "Car", "Body Style": "Coupe", "Years": {"min": 2020, "max": 2026}, "default_pc": "base", "defaultPaintName1": "Original", "paints": {"Original": paint}})));
    made.text(format!("{folder}/info_base.json"), pretty(&json!({"Configuration": "Base", "Config Type": "Factory", "Description": info.about, "Drivetrain": g.drive.driven(), "Transmission": "Manual", "Fuel Type": "Gasoline", "Value": 25_000, "Weight": g.drive.mass})));
    made.text(format!("{folder}/base.pc"), pretty(&json!({"format": 2, "model": id, "mainPartName": id, "parts": {"paint_design": ""}, "vars": {}, "paints": [paint, paint, paint]})));
    for picture in ["default.png", "base.png"] {
        made.add(format!("{folder}/{picture}"), plain([body[0], body[1], body[2], 255], 256).to_png()?);
    }
    made.note("If the front wheels steer the wrong way, change the sign of both inputFactor values under hydros");
    made.note("Doors and panels are part of the frame and do not come off yet. Split them into slots in the .jbeam for that");
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beams_hang_on_nodes_that_exist() {
        let info = Info { id: "box".into(), ..Info::default() };
        let made = car(&crate::car::tests::sample(), &info).unwrap();
        let text = &made.files.iter().find(|f| f.0.ends_with(".jbeam")).unwrap().1;
        let all: Value = serde_json::from_slice(text).unwrap();
        let part = &all["box"];
        let nodes: Vec<(&str, Vec3)> = part["nodes"].as_array().unwrap()[1..].iter().filter_map(|n| n.as_array()).map(|n| (n[0].as_str().unwrap(), Vec3::new(n[1].as_f64().unwrap() as f32, n[2].as_f64().unwrap() as f32, n[3].as_f64().unwrap() as f32))).collect();
        let find = |n: &Value| nodes.iter().find(|x| Some(x.0) == n.as_str()).unwrap_or_else(|| panic!("{n}")).1;
        for (key, count) in [("beams", 2), ("triangles", 3), ("hydros", 2)] {
            for row in part[key].as_array().unwrap()[1..].iter().filter_map(|n| n.as_array()) {
                assert!(row[..count].iter().map(&find).collect::<Vec<_>>().windows(2).all(|w| w[0].distance(w[1]) > 0.02), "{row:?}");
            }
        }
        // Left is +X, the front at -Y.
        let left = find(&json!("flho"));
        assert!(left.x > 0.7 && left.y < -1.0 && (left.z - 0.35).abs() < 0.01);
        // Nodes too close to each other shake.
        for (i, a) in nodes.iter().enumerate() {
            assert!(nodes[i + 1..].iter().all(|b| a.1.distance(b.1) > 0.02), "{}", a.0);
        }
    }
}
