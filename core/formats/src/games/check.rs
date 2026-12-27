//! Looks through a mod for what stops it in the game, and says how to repair it.

use super::{Files, Game, gmod, kn5::Kn5};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// The game does not take it; otherwise it works, but not as it should
    pub error: bool,
    pub title: String,
    pub file: String,
    pub cause: String,
    pub solution: String,
}

struct List(Vec<Problem>);

impl List {
    fn add(&mut self, error: bool, title: &str, file: &str, cause: impl Into<String>, solution: impl Into<String>) {
        self.0.push(Problem { error, title: title.into(), file: file.into(), cause: cause.into(), solution: solution.into() });
    }
    fn error(&mut self, title: &str, file: &str, cause: impl Into<String>, solution: impl Into<String>) {
        self.add(true, title, file, cause, solution);
    }
    fn warn(&mut self, title: &str, file: &str, cause: impl Into<String>, solution: impl Into<String>) {
        self.add(false, title, file, cause, solution);
    }
}

fn ending(name: &str) -> String {
    name.rsplit('/').next().unwrap_or(name).rsplit_once('.').map_or(String::new(), |p| p.1.to_lowercase())
}

fn is_text(name: &str) -> bool {
    matches!(ending(name).as_str(), "ini" | "lut" | "json" | "mcmeta" | "sii" | "sui" | "mat" | "lua" | "cpp" | "hpp" | "cfg" | "c" | "sqf" | "yaml" | "yml" | "xl" | "reds" | "jbeam" | "pc" | "mcfunction" | "vmt" | "rvmat" | "lang" | "py" | "js" | "txt")
}

/// JSON as BeamNG writes it: comments are allowed, and commas can be missing or too many.
pub fn loose(text: &str) -> Result<Value, String> {
    let (mut out, mut chars) = (String::with_capacity(text.len() + 64), text.char_indices().peekable());
    let mut last = ' ';
    while let Some((at, c)) = chars.next() {
        match c {
            '/' if text[at..].starts_with("//") => while chars.peek().is_some_and(|n| n.1 != '\n') { chars.next(); },
            '/' if text[at..].starts_with("/*") => {
                chars.next();
                let mut before = ' ';
                for (_, n) in chars.by_ref() {
                    if before == '*' && n == '/' {
                        break;
                    }
                    before = n;
                }
            }
            ',' => {}
            _ if c.is_whitespace() => {}
            ':' => { out.push(':'); last = ':'; }
            '}' | ']' => { out.push(c); last = c; }
            _ => {
                if !matches!(last, ' ' | ':' | '{' | '[') {
                    out.push(',');
                }
                if c == '"' {
                    out.push(c);
                    while let Some((_, n)) = chars.next() {
                        out.push(n);
                        if n == '\\' {
                            if let Some((_, n)) = chars.next() { out.push(n); }
                        } else if n == '"' {
                            break;
                        }
                    }
                } else if matches!(c, '{' | '[') {
                    out.push(c);
                } else {
                    let mut word = c.to_string();
                    while let Some((_, n)) = chars.peek().copied().filter(|n| !n.1.is_whitespace() && !matches!(n.1, ',' | ':' | '{' | '}' | '[' | ']' | '"' | '/')) {
                        word.push(n);
                        chars.next();
                    }
                    let word = word.trim_start_matches('+');
                    // Numbers may start or end with a point here.
                    match word.parse::<f64>() {
                        Ok(n) if n.is_finite() && word.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '.')) => out += &n.to_string(),
                        _ => out += word,
                    }
                }
                last = 'v';
                if matches!(c, '{' | '[') { last = c; }
            }
        }
    }
    serde_json::from_str(&out).map_err(|e| e.to_string())
}

/// Braces that do not match: line of the first one
fn braces(text: &str) -> Option<(usize, char)> {
    let (mut open, mut quoted, mut line) = (Vec::new(), false, 1);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => { line += 1; quoted = false; }
            '"' => quoted = !quoted,
            '/' if !quoted && chars.peek() == Some(&'/') => while chars.peek().is_some_and(|n| *n != '\n') { chars.next(); },
            '/' if !quoted && chars.peek() == Some(&'*') => { let mut b = ' '; for n in chars.by_ref() { if n == '\n' { line += 1; } let end = b == '*' && n == '/'; b = n; if end { break; } } }
            '{' | '(' | '[' if !quoted => open.push((line, c)),
            '}' | ')' | ']' if !quoted => {
                let want = match c { '}' => '{', ')' => '(', _ => '[' };
                if open.pop().map(|o| o.1) != Some(want) {
                    return Some((line, c));
                }
            }
            _ => {}
        }
    }
    open.first().copied()
}

pub fn check(game: Game, files: &Files) -> Vec<Problem> {
    let mut l = List(Vec::new());
    if files.is_empty() {
        l.error("The mod is empty", "", "It has no files yet", "Start from a template, convert a car or add files");
        return l.0;
    }
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let texts: BTreeMap<&str, String> = files.iter().filter(|f| is_text(&f.0)).map(|f| (f.0.as_str(), String::from_utf8_lossy(&f.1).into_owned())).collect();
    for (name, data) in files {
        if let Some(other) = seen.insert(name.to_lowercase(), name) {
            l.error("Two files with one name", name, format!("Windows cannot tell it from {other}"), "Rename or remove one of them");
        }
        if data.is_empty() {
            l.warn("Empty file", name, "It has no content", "Fill it or remove it");
        }
        if name.chars().any(|c| matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
            l.error("Name Windows cannot store", name, "It has one of the signs : * ? \" < > |", "Rename the file");
        }
        let good = match ending(name).as_str() {
            "dds" => data.starts_with(b"DDS "),
            "png" => data.starts_with(b"\x89PNG"),
            "jpg" | "jpeg" => data.starts_with(&[0xFF, 0xD8]),
            "glb" => data.starts_with(b"glTF"),
            "vtf" => data.starts_with(b"VTF\0"),
            "paa" => data.len() > 2 && data[1] == 0xFF || data.starts_with(&[0x44, 0x44]) || data.starts_with(&[0x88, 0x88]) || data.starts_with(&[0x55, 0x15]),
            _ => true,
        };
        if !good && !data.is_empty() {
            l.error("Not the file its name says", name, "The content belongs to another kind of file", "Open the picture or model in its program and save it in the right form. Renaming is not enough");
        }
        if ending(name) == "dds" && data.len() > 20 {
            let side = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
            if !side(12).is_power_of_two() || !side(16).is_power_of_two() {
                l.warn("Texture with odd sides", name, format!("It has {} x {} pixels", side(16), side(12)), "Use sides of 256, 512, 1024, 2048 or 4096 pixels");
            }
        }
    }
    let json = |l: &mut List, name: &str| -> Option<Value> {
        let text = texts.get(name)?;
        match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
            Ok(v) => Some(v),
            Err(e) => {
                l.error("JSON cannot be read", name, e.to_string(), "Look at the line named here: often a comma or a quote is missing or too much");
                None
            }
        }
    };
    let pair = |l: &mut List, name: &str| {
        if let Some((line, c)) = texts.get(name).and_then(|t| braces(t)) {
            l.error("Braces do not match", name, format!("The {c} in line {line} has no partner"), "Close or remove it");
        }
    };
    let has = |path: &str| seen.contains_key(&path.to_lowercase().replace('\\', "/"));
    match game {
        Game::AssettoCorsa | Game::AcEvo => corsa(&mut l, files, &texts, &has, &json),
        Game::AcRally => rally(&mut l, files, &texts, &json),
        Game::BeamNg => beam(&mut l, files, &texts, &has),
        Game::Truck => truck(&mut l, files, &texts, &has, &pair),
        Game::Minecraft => minecraft(&mut l, files, &texts, &json),
        Game::GarrysMod => {
            for (name, _) in files {
                if !gmod::taken(name) && !name.starts_with("source/") && !matches!(name.as_str(), "addon.json" | "Update.md" | "Error.md") {
                    l.warn("Left out of the addon", name, "The game takes only known files in folders such as lua, materials, models and sound", "Move the file, or leave it if it is only a note");
                }
                if name != &name.to_lowercase() && gmod::taken(name) {
                    l.warn("Capital letters in a path", name, "Servers on Linux do not find such files", "Write the path in small letters");
                }
                if ending(name) == "lua" {
                    lua(&mut l, name, &texts[name.as_str()]);
                }
                if ending(name) == "vmt" {
                    let text = &texts[name.as_str()];
                    pair(&mut l, name);
                    if let Some(t) = text.to_lowercase().split("$basetexture\"").nth(1).and_then(|t| t.split('"').nth(1).map(str::to_owned)) && !has(&format!("materials/{t}.vtf")) {
                        l.warn("Texture not in the mod", name, format!("materials/{t}.vtf is missing here"), "Add it. If it comes with the game, everything is fine");
                    }
                }
            }
            if let Some(v) = json(&mut l, "addon.json") && v["title"].as_str().is_none_or(str::is_empty) {
                l.error("Addon without a title", "addon.json", "gmpublish does not take it", "Add \"title\"");
            }
        }
        Game::Arma | Game::DayZ => {
            let configs: Vec<&&str> = texts.keys().filter(|n| n.to_lowercase().ends_with("config.cpp")).collect();
            if configs.is_empty() {
                l.error("No config.cpp", "", "The game does not know what is in the addon", "Start from a template, or add a config.cpp with CfgPatches");
            }
            for name in texts.keys().filter(|n| matches!(ending(n).as_str(), "cpp" | "hpp" | "cfg" | "rvmat" | "c" | "sqf")) {
                pair(&mut l, name);
            }
            for name in configs {
                let text = &texts[*name];
                if !text.contains("CfgPatches") {
                    l.error("Addon is not signed on", name, "class CfgPatches is missing", "Add CfgPatches with units, weapons and requiredAddons");
                }
                let folder = name.rsplit_once('/').map_or("", |p| p.0);
                let id = folder.rsplit('/').next().unwrap_or("");
                for path in text.split('"').skip(1).step_by(2).filter(|p| matches!(ending(&p.replace('\\', "/")).as_str(), "p3d" | "paa" | "rvmat")) {
                    let path = path.trim_start_matches('\\').replace('\\', "/");
                    if let Some(rest) = path.strip_prefix(&format!("{id}/")) && !has(&format!("{folder}/{rest}")) {
                        l.error("File of the config is missing", name, format!("{path} is not in the addon"), "Add the file or correct the path");
                    }
                }
            }
            if game == Game::DayZ && !files.iter().any(|f| f.0.to_lowercase().ends_with("mod.cpp")) {
                l.warn("No mod.cpp", "", "The launcher shows the mod without name and author", "Add a mod.cpp beside the folder addons");
            }
        }
        Game::Cyberpunk => {
            for (name, text) in &texts {
                match ending(name).as_str() {
                    "yaml" | "yml" | "xl" => if let Some(n) = text.lines().position(|t| t.trim_start_matches(' ').starts_with('\t')) {
                        l.error("Tab in a YAML file", name, format!("Line {} starts with a tab", n + 1), "Use spaces to move lines in");
                    },
                    "reds" => pair(&mut l, name),
                    "lua" => lua(&mut l, name, text),
                    "json" => { json(&mut l, name); }
                    _ => {}
                }
            }
            for (name, _) in files {
                let known = ["r6/", "bin/x64/plugins/", "archive/pc/mod/", "red4ext/", "mods/", "engine/", "archive_project/"].iter().any(|p| name.to_lowercase().starts_with(p));
                if !known && !name.ends_with(".md") {
                    l.warn("Place the game does not read", name, "Mods belong into r6, archive/pc/mod, bin/x64/plugins, red4ext or mods", "Move the file");
                }
            }
            if files.iter().any(|f| f.0.starts_with("archive_project/")) {
                l.warn("The model needs one more step", "archive_project", "The game reads .archive files, which need an archive editor", "Follow NEXT STEPS.md in this folder");
            }
        }
    }
    l.0.sort_by_key(|p| !p.error);
    l.0
}

/// Blocks of Lua that do not close. Strings and comments are skipped.
fn lua(l: &mut List, name: &str, text: &str) {
    let (mut depth, mut word) = (0i32, String::new());
    let mut rest = text;
    // `for` and `while` have a `do` of their own.
    let mut waits = 0;
    let mut done = |w: &mut String| {
        match w.as_str() {
            "function" | "if" | "repeat" => depth += 1,
            "for" | "while" => { depth += 1; waits += 1; }
            "do" if waits > 0 => waits -= 1,
            "do" => depth += 1,
            "end" | "until" => depth -= 1,
            _ => {}
        }
        w.clear();
    };
    while let Some(c) = rest.chars().next() {
        let mut step = c.len_utf8();
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
            rest = &rest[step..];
            continue;
        }
        done(&mut word);
        let long = |t: &str| -> Option<usize> {
            let equals = t.strip_prefix('[')?.bytes().take_while(|b| *b == b'=').count();
            t[1 + equals..].starts_with('[').then_some(equals)
        };
        if let Some(n) = rest.strip_prefix("--").and_then(long).map(|n| (n, 2)).or_else(|| long(rest).map(|n| (n, 0))) {
            let close = format!("]{}]", "=".repeat(n.0));
            step = rest.find(&close).map_or(rest.len(), |i| i + close.len()).max(n.1);
        } else if rest.starts_with("--") {
            step = rest.find('\n').unwrap_or(rest.len());
        } else if c == '"' || c == '\'' {
            let mut escaped = false;
            step = rest[1..].char_indices().find(|(_, n)| { let end = !escaped && (*n == c || *n == '\n'); escaped = !escaped && *n == '\\'; end }).map_or(rest.len(), |(i, n)| 1 + i + n.len_utf8());
        }
        rest = &rest[step..];
    }
    done(&mut word);
    if depth != 0 {
        l.error("Lua block is not closed", name, if depth > 0 { format!("{depth} \"end\" missing") } else { format!("{} \"end\" too many", -depth) }, "Look for the function, if or loop without its end");
    }
}

type Json<'a> = dyn Fn(&mut List, &str) -> Option<Value> + 'a;

fn corsa(l: &mut List, files: &Files, texts: &BTreeMap<&str, String>, has: &dyn Fn(&str) -> bool, json: &Json) {
    let car = |n: &str| { let mut p = n.split('/'); (p.next() == Some("content") && p.next() == Some("cars")).then(|| p.next().map(str::to_owned)).flatten() };
    let cars: BTreeSet<String> = files.iter().filter_map(|f| car(&f.0)).collect();
    for id in &cars {
        let folder = format!("content/cars/{id}");
        let inside = |p: &str| files.iter().any(|f| f.0.starts_with(&format!("{folder}/{p}")));
        // A folder with skins only belongs to a car that is installed.
        if !inside("data") && !files.iter().any(|f| f.0.starts_with(&folder) && f.0.ends_with(".kn5")) {
            continue;
        }
        if !inside("data/") && !has(&format!("{folder}/data.acd")) {
            l.error("Car without data", &folder, "The folder data or data.acd is missing", "Convert the car again, or add the data files");
        }
        for (file, what) in [("collider.kn5", "The car has no shape for crashes and falls through the ground"), ("ui/ui_car.json", "The car is not shown in the menu")] {
            if !has(&format!("{folder}/{file}")) {
                l.error("File of the car is missing", &format!("{folder}/{file}"), what, "Add it, or convert the car again");
            }
        }
        if !inside("skins/") {
            l.error("Car without a skin", &folder, "The game needs one folder in skins at least", "Add a skin");
        }
        if !files.iter().any(|f| f.0.starts_with(&format!("{folder}/sfx/")) && f.0.ends_with(".bank")) {
            l.warn("Car without sound", &folder, "There is no sound bank under sfx", "Add the .bank and GUIDs.txt of a sound you may use");
        }
        for need in ["car.ini", "engine.ini", "drivetrain.ini", "suspensions.ini", "tyres.ini", "brakes.ini", "aero.ini", "lods.ini"] {
            if inside("data/") && !has(&format!("{folder}/data/{need}")) {
                l.error("Data file is missing", &format!("{folder}/data/{need}"), "The game stops while it loads the car", "Add it from a car converted here");
            }
        }
        if let Some(text) = texts.get(format!("{folder}/data/lods.ini").as_str()) {
            for file in text.lines().filter_map(|t| t.trim().strip_prefix("FILE=")).filter(|f| !has(&format!("{folder}/{f}"))) {
                l.error("Model is missing", &format!("{folder}/data/lods.ini"), format!("{file} is not in the folder of the car"), "Correct FILE or add the model");
            }
        }
    }
    for (name, data) in files.iter().filter(|f| ending(&f.0) == "kn5") {
        match Kn5::read(data) {
            Err(e) => l.error("Model cannot be read", name, e.to_string(), "Export it again. Models that others protected stay closed"),
            Ok(model) => {
                for m in &model.materials {
                    for t in m.textures.iter().filter(|t| !t.2.is_empty() && !model.textures.iter().any(|x| x.0 == t.2)) {
                        l.warn("Material without its texture", name, format!("{} asks for {}", m.name, t.2), "Add the texture to the model");
                    }
                }
                if name.ends_with("collider.kn5") { continue; }
                let nodes: Vec<String> = model.meshes().into_iter().map(|m| m.0).collect();
                for wheel in ["WHEEL_LF", "WHEEL_RF", "WHEEL_LR", "WHEEL_RR"].iter().filter(|w| name.starts_with("content/cars/") && !nodes.iter().any(|n| n.contains(**w))) {
                    l.warn("Wheel is missing", name, format!("No mesh hangs on {wheel}, so this wheel is not seen"), "Name the part wheel_lf, wheel_rf, wheel_lr or wheel_rr in the model and convert it again");
                }
            }
        }
    }
    for (name, text) in texts {
        match ending(name).as_str() {
            "ini" => for (n, line) in text.lines().enumerate() {
                let t = line.split(';').next().unwrap_or("").trim();
                if !t.is_empty() && !t.contains('=') && !(t.starts_with('[') && t.ends_with(']')) {
                    l.error("Line the game cannot read", name, format!("Line {}: {t}", n + 1), "Write NAME=value or [SECTION]");
                }
            },
            "lut" => for (n, line) in text.lines().enumerate() {
                let t = line.split(';').next().unwrap_or("").trim();
                if !t.is_empty() && !t.split_once('|').is_some_and(|(a, b)| a.trim().parse::<f32>().is_ok() && b.trim().parse::<f32>().is_ok()) {
                    l.error("Point the game cannot read", name, format!("Line {}: {t}", n + 1), "Write two numbers with | between them");
                }
            },
            "json" => { json(l, name); }
            _ => {}
        }
    }
}

fn rally(l: &mut List, files: &Files, texts: &BTreeMap<&str, String>, json: &Json) {
    let mut folders: BTreeMap<&str, Vec<&(String, Vec<u8>)>> = BTreeMap::new();
    for f in files {
        folders.entry(f.0.rsplit_once('/').map_or("", |p| p.0)).or_default().push(f);
    }
    for (folder, list) in folders {
        let depth = folder.split('/').filter(|p| !p.is_empty()).count();
        if depth != 2 {
            l.error("Wrong folder", folder, "A livery lies in <car>/<name>", "Move the files so that the first folder is the car and the second the livery");
            continue;
        }
        if folder.rsplit('/').next().is_some_and(|n| n.starts_with('_')) {
            l.error("The game skips this livery", folder, "Its folder starts with _", "Rename the folder");
        }
        let of = |n: &str| list.iter().find(|f| f.0.ends_with(&format!("/{n}")));
        for need in ["body_livery_albedo.dds", "livery.json"] {
            if of(need).is_none() {
                l.error("File of the livery is missing", &format!("{folder}/{need}"), "The game needs it", "Make the livery again or add the file");
            }
        }
        if of("icon.png").is_none() {
            l.warn("No icon", folder, "The list in the game shows an empty picture", "Add icon.png with 48 x 48 pixels");
        }
        for (name, data) in list.iter().filter(|f| f.0.ends_with(".dds")) {
            if data.len() > 32 << 20 {
                l.error("Texture too large", name, format!("{} MB, 32 are allowed", data.len() >> 20), "Save it as DXT5 with 4096 pixels at most");
            }
        }
        if list.iter().map(|f| f.1.len()).sum::<usize>() > 150 << 20 {
            l.error("Livery too large", folder, "All files together may have 150 MB", "Make the textures smaller");
        }
    }
    for name in texts.keys().filter(|n| n.ends_with(".json")) {
        if texts[name].starts_with('\u{feff}') {
            l.error("Hidden sign at the start", name, "The file starts with a BOM, which the game does not read", "Save it as UTF-8 without BOM");
        }
        json(l, name);
    }
    let cars: BTreeSet<&str> = files.iter().filter_map(|f| f.0.split('/').next()).collect();
    for car in cars {
        let count = files.iter().filter(|f| f.0.starts_with(&format!("{car}/"))).filter_map(|f| f.0.split('/').nth(1)).collect::<BTreeSet<_>>().len();
        if count > 25 {
            l.warn("Too many liveries", car, format!("{count} liveries, the game shows 25 for each car"), "Remove some");
        }
    }
}

fn beam(l: &mut List, files: &Files, texts: &BTreeMap<&str, String>, has: &dyn Fn(&str) -> bool) {
    let mut nodes: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut parts = Vec::new();
    for (name, text) in texts.iter().filter(|t| matches!(ending(t.0).as_str(), "jbeam" | "json" | "pc")) {
        let folder = name.rsplit_once('/').map_or("", |p| p.0);
        match loose(text) {
            Err(e) => l.error("File cannot be read", name, e, "Look for a quote or bracket that is missing"),
            Ok(v) if ending(name) == "jbeam" => {
                for (part, content) in v.as_object().into_iter().flatten() {
                    for need in ["information", "slotType"] {
                        if content.get(need).is_none() {
                            l.error("Part is not complete", name, format!("{part} has no {need}"), format!("Add {need}"));
                        }
                    }
                    for row in content["nodes"].as_array().into_iter().flatten().filter_map(Value::as_array) {
                        nodes.entry(folder).or_default().extend(row.first().and_then(Value::as_str).map(str::to_owned));
                    }
                    parts.push((*name, folder, part.clone(), content.clone()));
                }
            }
            Ok(v) if name.ends_with("materials.json") => for (key, m) in v.as_object().into_iter().flatten() {
                for path in m["Stages"].as_array().into_iter().flatten().filter_map(Value::as_object).flatten().filter_map(|s| s.1.as_str()).filter(|p| p.contains('/') && p.contains('.')) {
                    let path = path.trim_start_matches('/');
                    if files.iter().any(|f| f.0.starts_with(folder)) && path.starts_with(folder) && !has(path) {
                        l.error("Texture is missing", name, format!("{key} asks for {path}"), "Add the texture or correct the path");
                    }
                }
            },
            Ok(_) => {}
        }
    }
    for (name, folder, part, v) in &parts {
        // Parts that hang on a car of the game use nodes that are not here.
        let whole = v["slotType"] == "main";
        let known = nodes.get(folder);
        for (key, count) in [("beams", 2), ("triangles", 3), ("hydros", 2)] {
            let bad: BTreeSet<&str> = v[key].as_array().into_iter().flatten().filter_map(Value::as_array).skip(1).flat_map(|r| r.iter().take(count)).filter_map(Value::as_str).filter(|n| known.is_none_or(|k| !k.contains(*n))).collect();
            if whole && !bad.is_empty() {
                l.error("Node is missing", name, format!("{key} of {part} use {}", bad.into_iter().take(6).collect::<Vec<_>>().join(", ")), "Add the nodes or remove the rows");
            }
        }
        if whole && v.get("refNodes").is_none() {
            l.error("The car has no direction", name, format!("{part} has no refNodes"), "Add refNodes with ref, back, left and up");
        }
    }
    let vehicles: BTreeSet<&str> = parts.iter().filter(|p| p.3["slotType"] == "main").map(|p| p.1).collect();
    for folder in vehicles {
        if !has(&format!("{folder}/info.json")) {
            l.error("No info.json", folder, "The car is not in the menu", "Add info.json with Name, Brand and default_pc");
        }
        if !files.iter().any(|f| f.0.starts_with(folder) && f.0.ends_with(".pc")) {
            l.warn("No configuration", folder, "There is no .pc file", "Save one in the game, or add one");
        }
    }
    for (name, _) in files {
        let first = name.split('/').next().unwrap_or("");
        if !["vehicles", "levels", "lua", "scripts", "ui", "art", "gameplay", "settings", "mod_info", "assets", "core", "trackEditor"].contains(&first) && !name.ends_with(".md") {
            l.warn("Place the game does not read", name, "The first folder has to be one of the game, such as vehicles, lua or ui", "Move the file");
        }
        if name.starts_with("scripts/") && name.ends_with(".lua") {
            lua(l, name, &texts[name.as_str()]);
        }
    }
}

fn truck(l: &mut List, files: &Files, texts: &BTreeMap<&str, String>, has: &dyn Fn(&str) -> bool, pair: &dyn Fn(&mut List, &str)) {
    if !has("manifest.sii") {
        l.error("No manifest.sii", "", "The mod manager shows the mod without a name", "Add manifest.sii in the first folder of the mod");
    }
    for (name, text) in texts.iter().filter(|t| matches!(ending(t.0).as_str(), "sii" | "sui")) {
        pair(l, name);
        if ending(name) == "sii" && !text.trim_start_matches('\u{feff}').trim_start().starts_with("SiiNunit") {
            l.error("Definition cannot be read", name, "It does not start with SiiNunit", "Put everything into SiiNunit { ... }. Files the game wrote have to be decoded first");
        }
        for line in text.lines().map(str::trim) {
            // Such as `accessory_paint_job_data : name.truck.paint_job`
            if let Some((_, unit)) = line.split_once(" : ").filter(|p| !p.0.contains([':', '"', ' '])) {
                for part in unit.trim_end_matches(['{', ' ']).split('.').filter(|p| p.len() > 12 && !unit.starts_with('.')) {
                    l.error("Name is too long", name, format!("{part} has {} letters", part.len()), "Names between two points have 12 letters at most");
                }
            }
            for path in line.split('"').skip(1).step_by(2).filter(|p| p.starts_with('/') && ending(p) == "tobj") {
                if !has(path.trim_start_matches('/')) {
                    l.warn("Texture not in the mod", name, format!("{path} is missing here"), "Add it. If it comes with the game, everything is fine");
                }
            }
        }
    }
    for (name, data) in files.iter().filter(|f| ending(&f.0) == "tobj") {
        if data.len() > 48 && data.starts_with(&1_890_650_625u32.to_le_bytes()) {
            let path = String::from_utf8_lossy(&data[48..]).trim_start_matches('/').to_owned();
            if !has(&path) {
                l.error("Texture is missing", name, format!("{path} is not in the mod"), "Add the .dds or correct the path");
            }
        }
    }
    if files.iter().any(|f| ending(&f.0) == "pim") {
        l.warn("The model needs one more step", "", "The game does not read .pim and .pit", "Run the free conversion tools of the game on this folder and use what comes out");
    }
}

fn minecraft(l: &mut List, files: &Files, texts: &BTreeMap<&str, String>, json: &Json) {
    if !files.iter().any(|f| f.0.ends_with("pack.mcmeta") || f.0.ends_with("manifest.json")) {
        l.error("The game does not see the pack", "", "pack.mcmeta (Java) or manifest.json (Bedrock) is missing", "Start from a template, or add the file in the first folder of the pack");
    }
    let mut ids: BTreeMap<String, &str> = BTreeMap::new();
    for (name, text) in texts {
        if matches!(ending(name).as_str(), "json" | "mcmeta") {
            let Some(v) = json(l, name) else { continue };
            if name.ends_with("pack.mcmeta") && v["pack"]["pack_format"].is_null() && v["pack"]["min_format"].is_null() {
                l.error("Pack without a format", name, "pack_format is missing", "Add the number for your version of the game");
            }
            if name.ends_with("manifest.json") {
                let all = std::iter::once(&v["header"]["uuid"]).chain(v["modules"].as_array().into_iter().flatten().map(|m| &m["uuid"]));
                for id in all {
                    let id = id.as_str().unwrap_or("").to_owned();
                    if id.len() != 36 {
                        l.error("Pack without a number of its own", name, "A uuid is missing or wrong", "Every header and module needs its own uuid");
                    } else if let Some(other) = ids.insert(id.clone(), name) {
                        l.error("One number twice", name, format!("{id} is also in {other}"), "Give one of them a new uuid");
                    }
                }
            }
        }
        if ending(name) == "mcfunction" {
            for (n, line) in text.lines().enumerate().filter(|t| t.1.trim_start().starts_with('/')) {
                l.error("Slash in a function", name, format!("Line {}: {line}", n + 1), "Remove the / at the start");
            }
            if text.lines().count() > 65_536 {
                l.warn("Very long function", name, "The game stops after 65536 commands", "Split it into several functions");
            }
        }
    }
    for (name, _) in files {
        let path = name.split_once("/data/").or_else(|| name.split_once("/assets/")).map_or(name.as_str(), |p| p.1);
        if path != path.to_lowercase() && (name.contains("/data/") || name.contains("/assets/")) {
            l.error("Capital letters in a path", name, "Java Edition takes small letters, digits, _ - and . only", "Rename the file");
        }
        for old in ["functions", "recipes", "loot_tables", "advancements"] {
            if name.contains("/data/") && path.split('/').nth(1) == Some(old) {
                l.warn("Folder of an older version", name, format!("Since 1.21 it is called {}", old.trim_end_matches('s')), "Rename the folder");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose_json_is_read() {
        let v = loose("{ // note\n \"a\": [ [\"n1\", 1.0 -2] , [\"b\" .5 +3,], ] /* x */ \"c\":{\"d\":true} \"e\":\"a//b\" }").unwrap();
        assert_eq!((v["a"][0][2].as_f64(), v["a"][1][1].as_f64(), v["c"]["d"].as_bool(), v["e"].as_str()), (Some(-2.0), Some(0.5), Some(true), Some("a//b")));
        assert!(loose("{\"a\": [1, 2}").is_err());
    }

    #[test]
    fn mistakes_get_a_solution() {
        let text = |n: &str, t: &str| (n.to_owned(), t.as_bytes().to_vec());
        for (game, files, title) in [
            (Game::AssettoCorsa, vec![text("content/cars/a/data/car.ini", "[X]\r\nnonsense\r\n")], "Line the game cannot read"),
            (Game::GarrysMod, vec![text("lua/autorun/a.lua", "function a() if x then print('end') -- end\n end")], "Lua block is not closed"),
            (Game::BeamNg, vec![text("vehicles/a/a.jbeam", "{\"a\":{\"information\":{},\"slotType\":\"main\",\"refNodes\":[],\"nodes\":[[\"id\"],[\"n1\",0,0,0]],\"beams\":[[\"id1:\",\"id2:\"],[\"n1\",\"n2\"]]}}")], "Node is missing"),
            (Game::Truck, vec![text("manifest.sii", "SiiNunit\n{\nmod_package : .package_name\n{\n}\n")], "Braces do not match"),
            (Game::Minecraft, vec![text("p/pack.mcmeta", "{\"pack\":{\"description\":\"a\"}}")], "Pack without a format"),
            (Game::Cyberpunk, vec![text("r6/tweaks/a.yaml", "A:\n\tb: 1")], "Tab in a YAML file"),
            (Game::Arma, vec![text("@a/addons/a/config.cpp", "class CfgPatches {}; model = \"\\a\\x.p3d\";")], "File of the config is missing"),
            (Game::AcRally, vec![text("Car/_x/livery.json", "{}")], "The game skips this livery"),
        ] {
            let all = check(game, &files);
            let p = all.iter().find(|p| p.title == title).unwrap_or_else(|| panic!("{game:?}: {all:#?}"));
            assert!(p.error && !p.solution.is_empty() && !p.cause.is_empty());
        }
        let mut l = List(Vec::new());
        lua(&mut l, "a", "for i = 1, 3 do while true do repeat x() until y end end local s = [[ if ]] -- [[ if\n");
        assert!(l.0.is_empty(), "{:?}", l.0);
    }
}
