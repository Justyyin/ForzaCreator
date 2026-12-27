//! Packs for Minecraft: data and resource packs for Java, add-ons for Bedrock, and a car as blocks or small cubes.

use super::{Info, Made, plain};
use crate::{Result, car::Car, texture::Image};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// First version with the folders used here, and the newest that is known: data packs and resource packs
pub const DATA: (u32, u32) = (48, 129);
pub const RESOURCE: (u32, u32) = (34, 104);

/// Text of a `pack.mcmeta` that all versions since 1.21 read
pub fn mcmeta(about: &str, (low, high): (u32, u32)) -> String {
    serde_json::to_string_pretty(&json!({"pack": {"description": about, "pack_format": low, "supported_formats": [low, high], "min_format": low, "max_format": high}})).expect("plain values")
}

/// A number like the ones the game asks for, always the same for the same mod
pub fn uuid(seed: &str) -> String {
    let h = Sha256::digest(seed.as_bytes());
    let h: Vec<String> = h.iter().enumerate().take(16).map(|(i, b)| format!("{:02x}", match i { 6 => b & 15 | 0x40, 8 => b & 63 | 0x80, _ => *b })).collect();
    format!("{}-{}-{}-{}-{}", h[..4].concat(), h[4..6].concat(), h[6..8].concat(), h[8..10].concat(), h[10..].concat())
}

/// Both folders of an add-on with their manifests
pub fn addon(made: &mut Made, info: &Info) -> Result<()> {
    let id = &info.id;
    let version: Vec<u32> = info.version.split('.').map(|v| v.parse().unwrap_or(0)).chain([0, 0, 0]).take(3).collect();
    let (data, look) = (uuid(&format!("{id} data")), uuid(&format!("{id} resources")));
    for (folder, kind, own, needs) in [("bp", "data", &data, &look), ("rp", "resources", &look, &data)] {
        made.text(format!("{id}_{folder}/manifest.json"), serde_json::to_string_pretty(&json!({
            "format_version": 2,
            "header": {"name": info.title, "description": info.about, "uuid": own, "version": version, "min_engine_version": [1, 21, 0]},
            "modules": [{"type": kind, "uuid": uuid(&format!("{id} {kind} module")), "version": version}],
            "dependencies": [{"uuid": needs, "version": version}],
            "metadata": {"authors": [info.author()]}
        })).expect("plain values"));
        made.add(format!("{id}_{folder}/pack_icon.png"), plain([90, 96, 106, 255], 128).to_png()?);
    }
    Ok(())
}

const CONCRETE: [(&str, [u8; 3]); 16] = [
    ("white", [207, 213, 214]), ("orange", [224, 97, 1]), ("magenta", [169, 48, 159]), ("light_blue", [36, 137, 199]), ("yellow", [241, 175, 21]), ("lime", [94, 169, 24]), ("pink", [214, 101, 143]), ("gray", [55, 58, 62]),
    ("light_gray", [125, 125, 115]), ("cyan", [21, 119, 136]), ("purple", [100, 32, 156]), ("blue", [45, 47, 143]), ("brown", [96, 60, 32]), ("green", [73, 91, 36]), ("red", [142, 33, 33]), ("black", [8, 10, 15]),
];

/// The surface of the car as cells of one size, counted from its lowest corner; the last value says glass.
pub(super) fn cells(car: &Car, size: f32) -> BTreeMap<[i32; 3], ([u8; 3], bool)> {
    let mut found: BTreeMap<[i32; 3], BTreeMap<(usize, [u8; 3]), f32>> = BTreeMap::new();
    for piece in &car.pieces {
        let (g, paint) = (&piece.geometry, &car.paints[piece.paint]);
        let picture = paint.picture.as_ref().and_then(|t| car.pictures.get(t));
        for t in g.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| g.positions[i as usize]);
            let area = (b - a).cross(c - a).length() / 2.0;
            let steps = (((b - a).length().max((c - a).length()).max((c - b).length()) / size * 2.5).ceil() as usize).clamp(1, 400);
            let share = area / ((steps + 1) * (steps + 2) / 2) as f32;
            for i in 0..=steps {
                for j in 0..=steps - i {
                    let (u, v) = (i as f32 / steps as f32, j as f32 / steps as f32);
                    let p = (a + (b - a) * u + (c - a) * v - car.low) / size;
                    let color = picture.map_or(paint.color, |image| {
                        let uv = |k: usize| g.uvs.first().and_then(|l| l.get(t[k] as usize)).copied().unwrap_or_default();
                        let at = uv(0) + (uv(1) - uv(0)) * u + (uv(2) - uv(0)) * v;
                        pixel(image, at.x, 1.0 - at.y)
                    });
                    // Cells keep a color of few steps, so one cell has a clear winner.
                    *found.entry([p.x, p.y, p.z].map(|v| (v - 0.001).max(0.0) as i32)).or_default().entry((piece.paint, color.map(|c| c & 0xF0 | 8))).or_default() += share + 1e-9;
                }
            }
        }
    }
    found.into_iter().map(|(at, all)| {
        let best = all.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).expect("has one").0;
        (at, (best.1, car.paints[best.0].kind == crate::car::Kind::Glass))
    }).collect()
}

fn pixel(image: &Image, u: f32, v: f32) -> [u8; 3] {
    let at = |v: f32, n: u32| ((v.rem_euclid(1.0) * n as f32) as u32).min(n - 1);
    let p = ((at(v, image.height) * image.width + at(u, image.width)) * 4) as usize;
    [image.rgba[p], image.rgba[p + 1], image.rgba[p + 2]]
}

/// A cell, its length to the front and its color
pub(super) type Run = ([i32; 3], i32, ([u8; 3], bool));

/// Neighbors of one color along the car become one.
pub(super) fn runs(cells: &BTreeMap<[i32; 3], ([u8; 3], bool)>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (at, color) in cells {
        match out.last_mut() {
            Some(l) if l.0[..2] == at[..2] && l.0[2] + l.1 == at[2] && l.2 == *color => l.1 += 1,
            _ => out.push((*at, 1, *color)),
        }
    }
    out
}

fn java(car: &Car, info: &Info, made: &mut Made) {
    let id = &info.id;
    let nearest = |c: [u8; 3]| CONCRETE.iter().min_by_key(|k| (0..3).map(|i| (i32::from(k.1[i]) - i32::from(c[i])).pow(2)).sum::<i32>()).expect("has some").0;
    for (name, blocks) in [("small", 24.0), ("large", 64.0)] {
        let size = (car.high.z - car.low.z) / blocks;
        let named: BTreeMap<[i32; 3], ([u8; 3], bool)> = cells(car, size).into_iter().map(|(at, (c, glass))| (at, (CONCRETE.iter().find(|k| k.0 == nearest(c)).expect("same list").1, glass))).collect();
        let lines: String = runs(&named).into_iter().map(|([x, y, z], n, (c, glass))| {
            let block = if glass { format!("{}_stained_glass", nearest(c)) } else { format!("{}_concrete", nearest(c)) };
            format!("fill ~{} ~{y} ~{} ~{} ~{y} ~{} minecraft:{block}\n", x + 2, z + 2, x + 2, z + 1 + n)
        }).collect();
        made.text(format!("{id}_datapack/data/{id}/function/{name}.mcfunction"), format!("# {} as blocks. Stand where it should go.\n{lines}", info.title));
    }
    made.text(format!("{id}_datapack/pack.mcmeta"), mcmeta(&info.title, DATA));
}

pub(super) fn bedrock(car: &Car, info: &Info, made: &mut Made) -> Result<()> {
    let id = &info.id;
    let name = format!("{id}:car");
    addon(made, info)?;
    // A block is 16 units long and stands for one meter.
    let length = car.high.z - car.low.z;
    let size = length / 40.0;
    let units = size * 16.0;
    let list = runs(&cells(car, size));
    let mut colors: Vec<([u8; 3], bool)> = list.iter().map(|r| r.2).collect();
    colors.sort_unstable();
    colors.dedup();
    let side = ((colors.len() as f32).sqrt().ceil() as u32 * 4).next_power_of_two().max(16);
    let mut picture = plain([0; 4], side);
    let spot = |i: usize| (i as u32 % (side / 4) * 4, i as u32 / (side / 4) * 4);
    for (i, (c, glass)) in colors.iter().enumerate() {
        let (x, y) = spot(i);
        for p in 0..16 {
            let at = (((y + p / 4) * side + x + p % 4) * 4) as usize;
            picture.rgba[at..at + 4].copy_from_slice(&[c[0], c[1], c[2], if *glass { 130 } else { 255 }]);
        }
    }
    let round = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
    // Models look to -Z, and +X is their left there as here once turned around.
    let cubes: Vec<_> = list.iter().map(|([x, y, z], n, color)| {
        let (u, v) = spot(colors.binary_search(color).expect("same list"));
        let face = json!({"uv": [u + 1, v + 1], "uv_size": [2, 2]});
        let (px, pz) = (car.low.x * 16.0 + *x as f32 * units, car.low.z * 16.0 + *z as f32 * units);
        json!({"origin": [round(-px - units), round(*y as f32 * units), round(-pz - *n as f32 * units)], "size": [round(units), round(units), round(units * *n as f32)], "uv": {"north": face, "south": face, "east": face, "west": face, "up": face, "down": face}})
    }).collect();
    let pretty = |v: serde_json::Value| serde_json::to_string_pretty(&v).expect("plain values");
    let (rp, bp) = (format!("{id}_rp"), format!("{id}_bp"));
    let g = super::guess(car);
    // Engine and smoke: standing, driving and fast, chosen by the speed of the car
    let electric = g.drive.engine == super::drive::Engine::Electric;
    let turns = [("idle", g.drive.idle.max(900.0)), ("drive", g.drive.redline * 0.45), ("fast", g.drive.redline * 0.85)];
    made.add(format!("{rp}/sounds/{id}/engine.wav"), super::sound::engine(&g.drive));
    let sounds: serde_json::Map<String, serde_json::Value> = turns.iter().map(|(n, r)| (format!("{id}.engine.{n}"), json!({"category": "neutral", "max_distance": 48.0, "sounds": [{"name": format!("sounds/{id}/engine"), "volume": if *n == "idle" { 0.5 } else { 0.9 }, "pitch": round((r / super::sound::RPM).clamp(0.3, 3.0))}]}))).collect();
    made.text(format!("{rp}/sounds/sound_definitions.json"), pretty(json!({"format_version": "1.14.0", "sound_definitions": sounds})));
    let animations: serde_json::Map<String, serde_json::Value> = turns.iter().map(|(n, r)| {
        let mut a = json!({"animation_length": round((super::sound::RPM / r).clamp(0.34, 3.3)), "loop": true, "sound_effects": {"0.0": {"effect": n}}});
        if g.drive.smoke > 0.0 && !electric {
            a["particle_effects"] = json!({"0.0": [{"effect": "smoke", "locator": "exhaust_l"}, {"effect": "smoke", "locator": "exhaust_r"}]});
        }
        (format!("animation.{id}.{n}"), a)
    }).collect();
    made.text(format!("{rp}/animations/{id}.animation.json"), pretty(json!({"format_version": "1.8.0", "animations": animations})));
    made.text(format!("{rp}/animation_controllers/{id}.animation_controllers.json"), pretty(json!({"format_version": "1.10.0", "animation_controllers": {format!("controller.animation.{id}.engine"): {"initial_state": "off", "states": {
        "off": {"transitions": [{"idle": "query.has_rider"}]},
        "idle": {"animations": ["idle"], "transitions": [{"off": "!query.has_rider"}, {"drive": "query.ground_speed > 1.0"}]},
        "drive": {"animations": ["drive"], "transitions": [{"off": "!query.has_rider"}, {"idle": "query.ground_speed < 0.5"}, {"fast": "query.ground_speed > 9.0"}]},
        "fast": {"animations": ["fast"], "transitions": [{"off": "!query.has_rider"}, {"drive": "query.ground_speed < 7.0"}]}
    }}}})));
    let spots = super::drive::spots(car);
    let locator = |p: glam::Vec3| json!([round(-p.x * 16.0), round(p.y * 16.0), round(-p.z * 16.0)]);
    made.text(format!("{rp}/models/entity/{id}.geo.json"), serde_json::to_string(&json!({"format_version": "1.12.0", "minecraft:geometry": [{"description": {"identifier": format!("geometry.{id}"), "texture_width": side, "texture_height": side, "visible_bounds_width": length.ceil() + 2.0, "visible_bounds_height": 4, "visible_bounds_offset": [0, 1, 0]}, "bones": [{"name": "body", "pivot": [0, 0, 0], "locators": {"exhaust_l": locator(spots[2].place), "exhaust_r": locator(spots[3].place)}, "cubes": cubes}]}]})).expect("plain values"));
    made.add(format!("{rp}/textures/entity/{id}.png"), picture.to_png()?);
    made.text(format!("{rp}/entity/{id}.entity.json"), pretty(json!({"format_version": "1.10.0", "minecraft:client_entity": {"description": {"identifier": name, "materials": {"default": "entity_alphablend"}, "textures": {"default": format!("textures/entity/{id}")}, "geometry": {"default": format!("geometry.{id}")}, "render_controllers": [format!("controller.render.{id}")], "animations": {"idle": format!("animation.{id}.idle"), "drive": format!("animation.{id}.drive"), "fast": format!("animation.{id}.fast"), "engine": format!("controller.animation.{id}.engine")}, "scripts": {"animate": ["engine"]}, "particle_effects": {"smoke": "minecraft:basic_smoke_particle"}, "sound_effects": {"idle": format!("{id}.engine.idle"), "drive": format!("{id}.engine.drive"), "fast": format!("{id}.engine.fast")}, "spawn_egg": {"base_color": "#505860", "overlay_color": "#C8CCD2"}}}})));
    made.text(format!("{rp}/render_controllers/{id}.json"), pretty(json!({"format_version": "1.8.0", "render_controllers": {format!("controller.render.{id}"): {"geometry": "Geometry.default", "materials": [{"*": "Material.default"}], "textures": ["Texture.default"]}}})));
    made.text(format!("{rp}/texts/en_US.lang"), format!("entity.{name}.name={0}\nitem.spawn_egg.entity.{name}.name={0}\n", info.title));
    let health = (40.0 / g.drive.dents.max(0.05)).round().clamp(1.0, 1000.0) as i32;
    made.text(format!("{bp}/entities/{id}.json"), pretty(json!({"format_version": "1.21.0", "minecraft:entity": {
        "description": {"identifier": name, "is_spawnable": true, "is_summonable": true},
        "components": {
            "minecraft:type_family": {"family": ["vehicle", "inanimate"]},
            "minecraft:collision_box": {"width": round(g.width), "height": round(g.height)},
            "minecraft:health": {"value": health, "max": health},
            "minecraft:movement": {"value": round((g.drive.speed / 260.0 * 0.7).clamp(0.1, 2.0))},
            "minecraft:movement.basic": {},
            "minecraft:navigation.walk": {},
            "minecraft:input_ground_controlled": {},
            "minecraft:variable_max_auto_step": {"base_value": 1.1, "controlled_value": 1.1},
            "minecraft:jump.static": {},
            "minecraft:physics": {},
            "minecraft:pushable": {"is_pushable": false, "is_pushable_by_piston": true},
            "minecraft:knockback_resistance": {"value": 1.0},
            "minecraft:damage_sensor": {"triggers": [{"cause": "fall", "deals_damage": "no"}]},
            "minecraft:persistent": {},
            "minecraft:rideable": {"seat_count": 2, "family_types": ["player"], "interact_text": "action.interact.ride.minecart", "seats": [
                {"position": [0.38, round(g.height * 0.2), 0.0], "min_rider_count": 0, "max_rider_count": 2, "lock_rider_rotation": 120},
                {"position": [-0.38, round(g.height * 0.2), 0.0], "min_rider_count": 1, "max_rider_count": 2, "lock_rider_rotation": 120}]}
        }}})));
    Ok(())
}

pub fn car(car: &Car, info: &Info) -> Result<Made> {
    let mut made = Made::default();
    java(car, info, &mut made);
    bedrock(car, info, &mut made)?;
    made.note(format!("Java: put {0}_datapack into the datapacks folder of a world, then /function {0}:small or {0}:large builds the car where you stand", info.id));
    made.note(format!("Bedrock: {0}_bp and {0}_rp together are the add-on. In the game: /summon {0}:car", info.id));
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_cover_the_car() {
        let car = crate::car::tests::sample();
        let all = cells(&car, 0.2);
        let most = all.keys().fold([0; 3], |m, a| [0, 1, 2].map(|i| m[i].max(a[i])));
        assert!((8..=9).contains(&most[0]) && (6..=7).contains(&most[1]) && (21..=22).contains(&most[2]), "{most:?}");
        assert!(all.values().any(|c| c.1) && all.values().any(|c| c.0[0] > 150 && c.0[1] < 40));
        assert_eq!(runs(&all).iter().map(|r| r.1).sum::<i32>(), all.len() as i32);
        assert_eq!(uuid("a").len(), 36);
    }
}
