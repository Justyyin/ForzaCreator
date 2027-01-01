//! Minecraft: data packs and resource packs for Java 1.21 and later.

use super::{Ask::*, In, Need, Recipe, clean, number, recipes};
use crate::{Result, err, games::{Made, minecraft as mc}};
use serde_json::{Value, json};

const NONE: Need = Need::Nothing;

/// A name with the space of the game in front, if it has none
fn named(text: &str) -> Result<String> {
    let t = text.to_lowercase();
    let good = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./".contains(c)) && !p.contains("..");
    match t.split_once(':') {
        None if good(&t) => Ok(format!("minecraft:{t}")),
        Some((a, b)) if good(a) && good(b) => Ok(t),
        _ => err(format!("\"{text}\" is no name of the game, such as diamond_sword")),
    }
}

/// The mod with one or two packs. Paths start with `d/` or `r/`.
struct Packs<'a> {
    i: &'a In<'a>,
    m: Made,
}

impl<'a> Packs<'a> {
    fn new(i: &'a In<'a>) -> Self {
        Self { i, m: Made::default() }
    }
    fn at(&self, path: &str) -> String {
        let (kind, rest) = path.split_at(2);
        format!("{}_{}/{rest}", self.i.info.id, if kind == "d/" { "datapack" } else { "resourcepack" })
    }
    fn json(&mut self, path: &str, v: &Value) {
        let at = self.at(path);
        self.m.text(at, serde_json::to_string_pretty(v).expect("plain values"));
    }
    fn text(&mut self, path: &str, t: String) {
        let at = self.at(path);
        self.m.text(at, t);
    }
    fn add(&mut self, path: &str, d: Vec<u8>) {
        let at = self.at(path);
        self.m.add(at, d);
    }
    fn done(mut self) -> Made {
        let id = &self.i.info.id;
        for (end, formats, place) in [("datapack", mc::DATA, "the folder datapacks of your world, then /reload"), ("resourcepack", mc::RESOURCE, "the folder resourcepacks, then choose it in the options")] {
            let folder = format!("{id}_{end}/");
            if self.m.files.iter().any(|f| f.0.starts_with(&folder)) {
                self.m.files.insert(0, (format!("{folder}pack.mcmeta"), mc::mcmeta(&self.i.info.title, formats).into_bytes()));
                self.m.notes.push(format!("{id}_{end} belongs into {place}"));
            }
        }
        self.m
    }
}

const MOBS: &[(&str, &str)] = &[("zombie", "Zombie"), ("skeleton", "Skeleton"), ("creeper", "Creeper"), ("spider", "Spider"), ("enderman", "Enderman"), ("pillager", "Pillager"), ("iron_golem", "Iron golem"), ("wither_skeleton", "Wither skeleton"), ("cow", "Cow"), ("pig", "Pig"), ("sheep", "Sheep"), ("chicken", "Chicken")];

pub const ALL: &[Recipe] = recipes! {
    "Loot", "What a creature, a block or a chest gives", NONE, [
        "of" "From" "" Choice(&[("entities", "Creature"), ("blocks", "Block"), ("chests", "Chest")]),
        "name" "Name" "As the game writes it, such as zombie, stone or simple_dungeon" Text("zombie"),
        "list" "Loot" "Item, least, most, chance in percent" Lines("diamond, 1, 2, 10\nrotten_flesh, 0, 2, 100"),
    ] => |i| {
        let name = named(&i.get("name"))?;
        let pools: Vec<Value> = i.rows("list", 4)?.iter().map(|r| {
            let (a, b, c) = (number(r, 1, "the least")?.max(0.0), number(r, 2, "the most")?, number(r, 3, "the chance")?.clamp(0.0, 100.0) / 100.0);
            Ok(json!({"rolls": 1, "entries": [{"type": "minecraft:item", "name": named(&r[0])?, "functions": [{"function": "minecraft:set_count", "count": {"type": "minecraft:uniform", "min": a.round(), "max": b.max(a).round()}}]}], "conditions": [{"condition": "minecraft:random_chance", "chance": round(c)}]}))
        }).collect::<Result<_>>()?;
        let of = i.get("of");
        let kind = match of.as_str() { "entities" => "entity", "blocks" => "block", _ => "chest" };
        let mut p = Packs::new(i);
        let (space, path) = name.split_once(':').expect("made above");
        p.json(&format!("d/data/{space}/loot_table/{of}/{path}.json"), &json!({"type": format!("minecraft:{kind}"), "pools": pools}));
        p.m.note("This replaces all that it gave before");
        Ok(p.done())
    };
    "Enchantment", "An enchantment of your own for the enchanting table and books", NONE, [
        "title" "Name" "" Text("Lightning Strike"),
        "on" "For" "" Choice(&[("#minecraft:enchantable/weapon", "Swords and axes"), ("#minecraft:enchantable/mining", "Tools"), ("#minecraft:enchantable/bow", "Bows"), ("#minecraft:enchantable/foot_armor", "Boots"), ("#minecraft:enchantable/chest_armor", "Chestplates"), ("#minecraft:enchantable/head_armor", "Helmets")]),
        "does" "What it does" "" Choice(&[("lightning", "Lightning where you hit"), ("fire", "Burning"), ("damage", "More damage"), ("speed", "Faster walking"), ("health", "More hearts"), ("poison", "Poison")]),
        "levels" "Levels" "" Number(1.0, 10.0, 3.0),
        "power" "Strength for each level" "" Number(0.1, 20.0, 1.0),
        "rare" "How often" "10 is as common as Sharpness, 1 is rare" Number(1.0, 20.0, 5.0),
    ] => |i| {
        let (power, slot) = (i.num("power"), match i.get("on").as_str() { s if s.contains("foot") => "feet", s if s.contains("chest") => "chest", s if s.contains("head") => "head", _ => "mainhand" });
        let linear = |base: f32| json!({"type": "minecraft:linear", "base": round(base), "per_level_above_first": round(base)});
        let hit = |effect: Value| json!({"minecraft:post_attack": [{"enchanted": "attacker", "affected": "victim", "effect": effect}]});
        let attribute = |what: &str, by: f32, how: &str| json!({"minecraft:attributes": [{"id": format!("{0}:{0}", i.info.id), "attribute": what, "amount": linear(by), "operation": how}]});
        let effects = match i.get("does").as_str() {
            "lightning" => hit(json!({"type": "minecraft:summon_entity", "entity": "minecraft:lightning_bolt"})),
            "fire" => hit(json!({"type": "minecraft:ignite", "duration": linear(power * 4.0)})),
            "poison" => hit(json!({"type": "minecraft:apply_mob_effect", "to_apply": "minecraft:poison", "min_duration": linear(power * 2.0), "max_duration": linear(power * 3.0), "min_amplifier": 0, "max_amplifier": 1})),
            "damage" => json!({"minecraft:damage": [{"effect": {"type": "minecraft:add", "value": linear(power)}}]}),
            "speed" => attribute("minecraft:movement_speed", power * 0.1, "add_multiplied_base"),
            _ => attribute("minecraft:max_health", power * 2.0, "add_value"),
        };
        let mut p = Packs::new(i);
        let id = &i.info.id;
        p.json(&format!("d/data/{id}/enchantment/{id}.json"), &json!({"description": i.get("title"), "supported_items": i.get("on"), "weight": i.whole("rare"), "max_level": i.whole("levels"), "min_cost": {"base": 5, "per_level_above_first": 8}, "max_cost": {"base": 40, "per_level_above_first": 8}, "anvil_cost": 2, "slots": [slot], "effects": effects}));
        for tag in ["in_enchanting_table", "tradeable", "on_random_loot"] {
            p.json(&format!("d/data/minecraft/tags/enchantment/{tag}.json"), &json!({"values": [format!("{id}:{id}")]}));
        }
        p.m.note(format!("To try it: /enchant @s {id}:{id}. A new enchantment needs the world to be opened again, /reload is not enough"));
        Ok(p.done())
    };
    "Music disc", "Your own music for the jukebox", Need::Files { ends: &["ogg"], one: true, free: false }, [
        "title" "Name of the song" "" Text("My Band - My Song"),
        "length" "Length" "Seconds" Number(1.0, 1200.0, 180.0),
        "signal" "Signal for redstone" "" Number(0.0, 15.0, 10.0),
    ] => |i| {
        let Some((_, song)) = i.file() else { return err("Choose an .ogg first") };
        let id = i.info.id.clone();
        let mut p = Packs::new(i);
        p.json(&format!("d/data/{id}/jukebox_song/{id}.json"), &json!({"sound_event": {"sound_id": format!("{id}:music.{id}")}, "description": i.get("title"), "length_in_seconds": round(i.num("length")), "comparator_output": i.whole("signal")}));
        p.text(&format!("d/data/{id}/function/disc.mcfunction"), format!("give @s minecraft:music_disc_13[minecraft:jukebox_playable=\"{id}:{id}\",minecraft:item_name=\"Music Disc\"]\n"));
        p.json(&format!("r/assets/{id}/sounds.json"), &json!({format!("music.{id}"): {"sounds": [{"name": format!("{id}:{id}"), "stream": true}]}}));
        p.add(&format!("r/assets/{id}/sounds/{id}.ogg"), song.clone());
        p.m.note(format!("You need both packs. In the game: /function {id}:disc. The .ogg has to be mono, so that it gets quieter further away"));
        Ok(p.done())
    };
    "Sounds of the game", "Your sound in the place of one of the game, or silence", Need::Files { ends: &["ogg"], one: false, free: true }, [
        "name" "Sound" "As /playsound shows it" Choice(&[("entity.creeper.primed", "Creeper hisses"), ("entity.enderman.scream", "Enderman screams"), ("entity.villager.ambient", "Villager speaks"), ("block.chest.open", "Chest opens"), ("entity.player.levelup", "Level reached"), ("entity.ghast.scream", "Ghast screams"), ("ui.button.click", "Buttons of the menu"), ("weather.rain", "Rain"), ("entity.generic.explode", "Explosion"), ("music.menu", "Music of the menu")]),
        "volume" "Volume" "" Number(0.0, 1.0, 1.0),
    ] => |i| {
        let mut p = Packs::new(i);
        let mut list = Vec::new();
        for (n, (_, d)) in i.files.iter().enumerate() {
            p.add(&format!("r/assets/{}/sounds/own{n}.ogg", i.info.id), d.clone());
            list.push(json!({"name": format!("{}:own{n}", i.info.id), "volume": round(i.num("volume").max(0.01)), "stream": i.get("name").starts_with("music")}));
        }
        if list.is_empty() {
            p.m.note("No file was chosen, so this sound is silent now");
        }
        p.json("r/assets/minecraft/sounds.json", &json!({i.get("name"): {"replace": true, "sounds": list}}));
        Ok(p.done())
    };
    "Moving picture", "A block or item whose picture moves", Need::Picture, [
        "of" "For" "" Choice(&[("block", "Block"), ("item", "Item")]),
        "name" "Name of the texture" "Such as stone, iron_block or diamond_sword" Text("iron_block"),
        "frames" "Pictures below each other" "Your picture is cut into so many" Number(2.0, 64.0, 8.0),
        "time" "Speed" "Ticks for each, 20 are a second" Number(1.0, 200.0, 3.0),
        "soft" "Soft change" "" Switch(true),
        "side" "Sharpness" "" Choice(&[("16", "16"), ("32", "32"), ("64", "64"), ("128", "128")]),
    ] => |i| {
        let (name, side, n) = (named(&i.get("name"))?, i.whole("side") as u32, i.whole("frames") as u32);
        let path = format!("r/assets/minecraft/textures/{}/{}.png", i.get("of"), name.trim_start_matches("minecraft:"));
        let mut p = Packs::new(i);
        // without a picture a light that runs over it shows that it works
        let strip = if i.picture.is_some() { i.picture(side, side * n) } else {
            let rgba = (0..side * n * side).flat_map(|k| { let (x, y, f) = (k % side, (k / side) % side, k / side / side); let on = (x + y) * n / (side * 2) == f; if on { [255, 225, 160, 255] } else { [196, 74, 52, 255] } }).collect();
            crate::texture::Image { width: side, height: side * n, rgba }
        };
        p.add(&path, strip.to_png()?);
        p.json(&format!("{path}.mcmeta"), &json!({"animation": {"frametime": i.whole("time"), "interpolate": i.on("soft")}}));
        Ok(p.done())
    };
    "Texts of the game", "Other names for items, blocks and menus", NONE, [
        "language" "Language" "" Choice(&[("en_us", "English"), ("de_de", "German"), ("fr_fr", "French"), ("es_es", "Spanish"), ("it_it", "Italian"), ("pl_pl", "Polish"), ("pt_br", "Portuguese"), ("ru_ru", "Russian")]),
        "list" "Texts" "Key = text, one on each line" Lines("item.minecraft.diamond_sword = Excalibur\nmenu.singleplayer = Play alone\nblock.minecraft.tnt = Do not touch"),
    ] => |i| {
        let all: serde_json::Map<String, Value> = i.get("list").lines().filter_map(|l| l.split_once('=')).map(|(a, b)| (a.trim().to_owned(), json!(b.trim()))).collect();
        if all.is_empty() { return err("Texts: write lines such as item.minecraft.apple = Snack"); }
        let mut p = Packs::new(i);
        p.json(&format!("r/assets/minecraft/lang/{}.json", i.get("language")), &Value::Object(all));
        Ok(p.done())
    };
    "World of your own", "A new dimension you can travel to", NONE, [
        "kind" "World" "" Choice(&[("flat", "Flat"), ("one", "One landscape"), ("islands", "Islands in the sky"), ("caves", "Only caves")]),
        "biome" "Landscape" "As the game writes it" Text("cherry_grove"),
        "light" "Light everywhere" "0 is as usual, 1 is never dark" Number(0.0, 1.0, 0.0),
        "day" "Time" "" Choice(&[("", "Day and night"), ("6000", "Always noon"), ("13000", "Always evening"), ("18000", "Always night")]),
        "beds" "Beds work" "" Switch(true),
    ] => |i| {
        let (id, biome) = (i.info.id.clone(), named(&i.get("biome"))?);
        let source = json!({"type": "minecraft:fixed", "biome": biome});
        let noise = |s: &str| json!({"type": "minecraft:noise", "settings": format!("minecraft:{s}"), "biome_source": source});
        let generator = match i.get("kind").as_str() {
            "flat" => json!({"type": "minecraft:flat", "settings": {"biome": biome, "features": true, "lakes": false, "layers": [{"block": "minecraft:bedrock", "height": 1}, {"block": "minecraft:stone", "height": 60}, {"block": "minecraft:dirt", "height": 3}, {"block": "minecraft:grass_block", "height": 1}], "structure_overrides": []}}),
            "one" => noise("overworld"),
            "islands" => noise("floating_islands"),
            _ => noise("caves"),
        };
        let mut kind = json!({"ultrawarm": false, "natural": true, "coordinate_scale": 1.0, "has_skylight": true, "has_ceiling": false, "ambient_light": round(i.num("light")), "piglin_safe": false, "bed_works": i.on("beds"), "respawn_anchor_works": false, "has_raids": true, "logical_height": 384, "min_y": -64, "height": 384, "infiniburn": "#minecraft:infiniburn_overworld", "effects": "minecraft:overworld", "monster_spawn_light_level": 0, "monster_spawn_block_light_limit": 0});
        if let Ok(t) = i.get("day").parse::<i64>() {
            kind["fixed_time"] = json!(t);
        }
        let mut p = Packs::new(i);
        p.json(&format!("d/data/{id}/dimension_type/{id}.json"), &kind);
        p.json(&format!("d/data/{id}/dimension/{id}.json"), &json!({"type": format!("{id}:{id}"), "generator": generator}));
        p.text(&format!("d/data/{id}/function/go.mcfunction"), format!("execute in {id}:{id} run spreadplayers 0 0 0 16 false @s\n"));
        p.text(&format!("d/data/{id}/function/back.mcfunction"), "execute in minecraft:overworld run spreadplayers 0 0 0 16 false @s\n".into());
        p.m.note(format!("Open the world again after adding it. Then /function {id}:go, and /function {id}:back"));
        p.m.note("Made for Java 1.21 to 1.21.10. Later versions write the kind of a dimension in another way");
        Ok(p.done())
    };
    "Strong enemy", "A creature with more life, gear and a bar on the screen", NONE, [
        "mob" "Creature" "" Choice(MOBS),
        "title" "Name" "" Text("The King"),
        "life" "Life" "20 is a player" Number(1.0, 1024.0, 200.0),
        "damage" "Damage" "" Number(0.0, 100.0, 12.0),
        "speed" "Speed" "0.25 is a zombie" Number(0.05, 1.0, 0.3),
        "size" "Size" "" Number(0.1, 16.0, 2.0),
        "hand" "In the hand" "" Text("netherite_sword"),
        "drop" "It leaves" "" Text("nether_star"),
    ] => |i| {
        let (id, hand, drop) = (i.info.id.clone(), named(&i.get("hand"))?, named(&i.get("drop"))?);
        let mut p = Packs::new(i);
        let (life, damage, speed, size) = (round(i.num("life")), round(i.num("damage")), round(i.num("speed")), round(i.num("size")));
        p.text(&format!("d/data/{id}/function/summon.mcfunction"), format!("summon minecraft:{0} ~ ~ ~ {{Tags:[\"{id}\"],CustomName:\"{1}\",PersistenceRequired:1b,DeathLootTable:\"{id}:entities/{id}\",Health:{life}f,attributes:[{{id:\"minecraft:max_health\",base:{life}}},{{id:\"minecraft:attack_damage\",base:{damage}}},{{id:\"minecraft:movement_speed\",base:{speed}}},{{id:\"minecraft:scale\",base:{size}}}],equipment:{{mainhand:{{id:\"{hand}\",count:1}}}}}}\nbossbar add {id}:bar \"{1}\"\nbossbar set {id}:bar color red\nbossbar set {id}:bar max {2}\nbossbar set {id}:bar players @a\n", i.get("mob"), i.get("title"), life as i32));
        p.text(&format!("d/data/{id}/function/tick.mcfunction"), format!("execute as @e[tag={id},limit=1] store result bossbar {id}:bar value run data get entity @s Health\nexecute at @e[tag={id},limit=1] run bossbar set {id}:bar players @a[distance=..48]\nexecute unless entity @e[tag={id}] run bossbar set {id}:bar visible false\nexecute if entity @e[tag={id}] run bossbar set {id}:bar visible true\n"));
        p.json("d/data/minecraft/tags/function/tick.json", &json!({"values": [format!("{id}:tick")]}));
        p.json(&format!("d/data/{id}/loot_table/entities/{id}.json"), &json!({"type": "minecraft:entity", "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": drop}]}]}));
        p.m.note(format!("In the game: /function {id}:summon. Made for Java 1.21.5 and later"));
        Ok(p.done())
    };
    "Groups of blocks and items", "What a tool breaks, what creatures eat, what burns", NONE, [
        "of" "Of" "" Choice(&[("block", "Blocks"), ("item", "Items"), ("entity_type", "Creatures")]),
        "name" "Group" "Such as climbable, mineable/pickaxe, beacon_base_blocks" Text("climbable"),
        "list" "Belongs to it" "One name on each line" Lines("chain\niron_bars"),
        "replace" "Only these" "All others are taken out" Switch(false),
    ] => |i| {
        let name = named(&i.get("name"))?;
        let list: Vec<String> = i.rows("list", 1)?.iter().map(|r| named(&r[0])).collect::<Result<_>>()?;
        let (space, path) = name.split_once(':').expect("made above");
        let mut p = Packs::new(i);
        p.json(&format!("d/data/{space}/tags/{}/{path}.json", i.get("of")), &json!({"replace": i.on("replace"), "values": list}));
        Ok(p.done())
    };
    "Letters", "Your own font for all texts of the game", Need::Files { ends: &["ttf", "otf"], one: true, free: false }, [
        "size" "Size" "" Number(4.0, 32.0, 10.0),
        "sharp" "Sharpness" "" Number(1.0, 16.0, 6.0),
        "down" "Lower" "Moves the letters down" Number(-10.0, 10.0, 0.5),
    ] => |i| {
        let Some((name, data)) = i.file() else { return err("Choose a font first") };
        let file = clean(name);
        let mut p = Packs::new(i);
        p.add(&format!("r/assets/{}/font/{file}", i.info.id), data.clone());
        p.json("r/assets/minecraft/font/default.json", &json!({"providers": [{"type": "minecraft:space", "advances": {" ": 4}}, {"type": "minecraft:ttf", "file": format!("{}:{file}", i.info.id), "size": round(i.num("size")), "oversample": round(i.num("sharp")), "shift": [0.0, round(i.num("down"))]}, {"type": "minecraft:reference", "id": "minecraft:include/default"}]}));
        p.m.note("Share the pack only if the licence of the font allows it");
        Ok(p.done())
    };
};

/// Short numbers in the files
fn round(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}
