//! Mods for Cyberpunk 2077 that need no closed tools: tweaks, scripts, and a car prepared for an archive editor.

use super::{Info, Made};
use crate::{Result, car::{Car, Kind, WHEELS, split}, geometry::Geometry};
use glam::Vec3;
use serde_json::{Value, json};

/// Objects with their material as one GLB. Pictures are PNG.
pub fn glb(objects: &[(String, usize, Geometry)], car: &Car) -> Result<Vec<u8>> {
    let mut bin: Vec<u8> = Vec::new();
    let (mut views, mut accessors, mut meshes, mut nodes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut view = |bytes: &[u8], target: Option<u32>| {
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut v = json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()});
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        bin.extend(bytes);
        views.push(v);
        views.len() - 1
    };
    for (name, material, g) in objects {
        let n = g.positions.len();
        let (low, high) = crate::car::bounds(g.positions.iter());
        let floats = |l: &[Vec3]| l.iter().flat_map(|p| p.to_array()).flat_map(f32::to_le_bytes).collect::<Vec<_>>();
        let normals: Vec<Vec3> = (0..n).map(|i| g.normals.get(i).copied().unwrap_or(Vec3::Y).normalize_or(Vec3::Y)).collect();
        let uvs: Vec<u8> = (0..n).flat_map(|i| { let u = g.uvs.first().and_then(|u| u.get(i)).copied().unwrap_or_default(); [u.x, 1.0 - u.y] }).flat_map(f32::to_le_bytes).collect();
        let first = accessors.len();
        accessors.push(json!({"bufferView": view(&floats(&g.positions), Some(34962)), "componentType": 5126, "count": n, "type": "VEC3", "min": low.to_array(), "max": high.to_array()}));
        accessors.push(json!({"bufferView": view(&floats(&normals), Some(34962)), "componentType": 5126, "count": n, "type": "VEC3"}));
        accessors.push(json!({"bufferView": view(&uvs, Some(34962)), "componentType": 5126, "count": n, "type": "VEC2"}));
        accessors.push(json!({"bufferView": view(&g.indices.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<_>>(), Some(34963)), "componentType": 5125, "count": g.indices.len(), "type": "SCALAR"}));
        meshes.push(json!({"name": name, "primitives": [{"attributes": {"POSITION": first, "NORMAL": first + 1, "TEXCOORD_0": first + 2}, "indices": first + 3, "material": material}]}));
        nodes.push(json!({"name": name, "mesh": meshes.len() - 1}));
    }
    let used: Vec<&String> = car.pictures.keys().filter(|t| car.paints.iter().any(|p| p.picture.as_ref() == Some(*t))).collect();
    let mut images = Vec::new();
    for t in &used {
        images.push(json!({"name": t, "mimeType": "image/png", "bufferView": view(&car.pictures[*t].to_png()?, None)}));
    }
    let materials: Vec<Value> = car.paints.iter().map(|p| {
        let (metal, rough) = match p.kind { Kind::Paint => (0.4, 0.3), Kind::Chrome => (1.0, 0.05), Kind::Metal => (0.9, 0.35), Kind::Glass | Kind::Lamp => (0.0, 0.05), Kind::Coat => (0.2, 0.25), _ => (0.0, 0.8) };
        let c = p.color.map(|c| (f64::from(c) / 255.0).powf(2.2));
        let picture = p.picture.as_ref().and_then(|t| used.iter().position(|u| *u == t));
        let mut pbr = json!({"metallicFactor": metal, "roughnessFactor": rough, "baseColorFactor": [c[0], c[1], c[2], f64::from(p.alpha) / 255.0]});
        if let Some(i) = picture {
            pbr["baseColorFactor"] = json!([1, 1, 1, 1]);
            pbr["baseColorTexture"] = json!({"index": i});
        }
        json!({"name": p.name, "pbrMetallicRoughness": pbr, "alphaMode": if p.kind == Kind::Glass { "BLEND" } else { "OPAQUE" }})
    }).collect();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let mut root = json!({"asset": {"version": "2.0", "generator": "Torqsmith"}, "scene": 0, "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}], "nodes": nodes, "meshes": meshes, "materials": materials, "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": bin.len()}]});
    if !images.is_empty() {
        root["textures"] = (0..images.len()).map(|i| json!({"source": i})).collect();
        root["images"] = Value::Array(images);
    }
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for v in [2, 28 + text.len() + bin.len(), text.len()] {
        out.extend((v as u32).to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend(text);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(bin);
    Ok(out)
}

/// Handling and gears as records. Speeds count in units of 3.865 km/h.
fn records(id: &str, d: &super::drive::Drive) -> (String, String) {
    const BASE: &str = "Vehicle.VehicleEngineData_4_SuperSport";
    let (mut own, mut gears) = (String::new(), format!("  vehEngineData:\n    $base: {BASE}\n    gears:\n"));
    // The base has seven gears after the one for driving back.
    for i in 1..8 {
        gears += &format!("      - !remove {BASE}_inline{i}\n");
    }
    let speeds = d.speeds();
    for (i, top) in speeds.iter().enumerate() {
        let low = if i == 0 { 0.0 } else { speeds[i - 1] * 0.85 };
        own += &format!("Vehicle.{id}_gear_{0}:\n  $base: {BASE}_inline{1}\n  minSpeed: {2:.2}\n  maxSpeed: {3:.2}\n  minEngineRPM: {4:.0}\n  maxEngineRPM: {5:.0}\n\n", i + 1, (i + 1).min(7), low / 3.865, top / 3.865, if i == 0 { d.idle } else { d.redline * 0.5 }, d.redline);
        gears += &format!("      - !append Vehicle.{id}_gear_{}\n", i + 1);
    }
    let grip = d.grip;
    let preset = |name: &str, line: u8| format!("      {name}:\n        $base: Vehicle.v_sport1_rayfield_caliburn_inline{line}\n        frictionMulLateral: {grip:.2}\n        frictionMulLongitudinal: {grip:.2}\n");
    let drive = format!("  vehDriveModelData:\n    $base: Vehicle.VehicleDriveModelData_TurboR_VTech\n    total_mass: {0:.0}\n    chassis_mass: {0:.0}\n    maxWheelTurnDeg: {1:.0}\n    wheelSetup:\n      $base: Vehicle.v_sport1_rayfield_caliburn_inline1\n{2}{3}", d.mass, d.steering, preset("backPreset", 3), preset("frontPreset", 2));
    (own, drive + &gears)
}

pub fn car(car: &Car, info: &Info) -> Result<Made> {
    let mut made = Made::default();
    let id = &info.id;
    let source = format!("archive_project/{id}/source");
    let mut groups: std::collections::BTreeMap<String, Vec<(String, usize, Geometry)>> = std::collections::BTreeMap::new();
    for ((part, paint), g) in car.meshes() {
        let wheel = WHEELS.iter().position(|w| *w == part);
        let list = groups.entry(if wheel.is_some() { part.to_owned() } else if car.paints[paint].kind == Kind::Glass { format!("{part}_glass") } else { part.to_owned() }).or_default();
        for mut g in split(&g, 65_000) {
            // Wheels turn around their own middle.
            if let Some(w) = wheel {
                g.positions.iter_mut().for_each(|p| *p -= car.places[w]);
            }
            list.push((format!("submesh_{:02}_LOD_1", list.len()), paint, g));
        }
    }
    for (part, objects) in &groups {
        made.add(format!("{source}/raw/{id}/{part}.glb"), glb(objects, car)?);
    }
    let d = super::guess(car).drive;
    let (own, values) = records(id, &d);
    let author = info.author().to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    made.text(format!("{source}/resources/r6/tweaks/{id}/{id}.yaml"), format!("# {0}\n{1}Vehicle.{id}:\n  $base: Vehicle.v_sport2_quadra_type66\n  displayName: LocKey(\"{id}_name\")\n  entityTemplatePath: {author}\\{id}\\{id}.ent\n  appearanceName: {id}_default\n{2}\nVehicle.vehicle_list.list:\n  - !append Vehicle.{id}\n", info.title, own, values));
    made.text(format!("{source}/raw/{id}/localization/en-us.json.txt"), serde_json::to_string_pretty(&json!([{"femaleVariant": info.title, "maleVariant": "", "primaryKey": "0", "secondaryKey": format!("{id}_name")}])).expect("plain values"));
    made.text(format!("{source}/resources/{id}.archive.xl"), format!("localization:\n  onscreens:\n    en-us: {author}\\{id}\\localization\\en-us.json\n"));
    made.text(format!("archive_project/{id}/NEXT STEPS.md"), format!("# {0}\n\nThe game reads models from `.archive` files, which an archive editor writes.\n\n1. Install an archive editor, the loader for records and the loader for archives; https://wiki.redmodding.org has all three.\n2. Make a new project named `{id}` in the archive editor and copy `source` into it.\n3. Add the `.ent`, `.app` and meshes of a car of the game (for example `v_sport2_quadra_type66`) to the project, move them to `{author}\\{id}` and rename them to `{id}`.\n4. Import each `.glb` in `raw/{id}` over the mesh of the same part. Every object is one submesh.\n5. Give the materials their textures. They are inside the `.glb`.\n6. Make `en-us.json` in the archive editor with the text from `localization`.\n7. Pack and install. In the console of Cyber Engine Tweaks:\n\n```lua\nGame.GetVehicleSystem():EnablePlayerVehicle('Vehicle.{id}', true, false)\n```\n", info.title));
    made.note("Weight, grip, steering, gears and speed are in the record. Damage, sound, smoke and moving parts come from the car of the game it is based on");
    made.note("The models still have to go into an archive. NEXT STEPS.md inside the mod says how");
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glb_is_whole() {
        let car = crate::car::tests::sample();
        let objects: Vec<_> = car.meshes().into_iter().map(|((n, p), g)| (n.to_owned(), p, g)).collect();
        let data = glb(&objects, &car).unwrap();
        assert_eq!(u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize, data.len());
        let size = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
        let root: Value = serde_json::from_slice(&data[20..20 + size]).unwrap();
        assert_eq!((root["meshes"].as_array().unwrap().len(), root["images"].as_array().unwrap().len()), (objects.len(), 1));
    }
}
