//! Repairs by itself what a mod gets wrong, the way Auto Carbin does it for cars of Forza.

use super::{Files, Game, Info, Made, check::loose, dds_of, minecraft, plain, scs};
use crate::{gtav::textures::scaled, texture::Texture};
use std::collections::BTreeSet;

fn ending(name: &str) -> String {
    name.rsplit('/').next().unwrap_or(name).rsplit_once('.').map_or(String::new(), |p| p.1.to_lowercase())
}

/// Changes the files and tells what was done. What needs a decision stays for the check to name.
pub fn repair(game: Game, info: &Info, files: &mut Files) -> Vec<String> {
    let mut done = Vec::new();
    // System files and copies of editors belong into no mod.
    let before = files.len();
    files.retain(|f| {
        let n = f.0.rsplit('/').next().unwrap_or(&f.0).to_lowercase();
        !matches!(n.as_str(), "thumbs.db" | "desktop.ini" | ".ds_store") && !n.starts_with("._") && !n.ends_with(".tmp") && !f.0.starts_with("__MACOSX/")
    });
    if files.len() < before {
        done.push(format!("{} system files taken out", before - files.len()));
    }
    for (name, data) in files.iter_mut() {
        let end = ending(name);
        let text = matches!(end.as_str(), "json" | "mcmeta" | "sii" | "lua" | "yaml" | "yml" | "xl" | "jbeam" | "pc" | "mcfunction" | "cpp" | "ini");
        if text && data.starts_with(&[0xEF, 0xBB, 0xBF]) {
            data.drain(..3);
            done.push(format!("{name}: hidden sign at the start removed"));
        }
        if matches!(end.as_str(), "yaml" | "yml" | "xl") && data.contains(&b'\t') {
            *data = String::from_utf8_lossy(data).replace('\t', "  ").into_bytes();
            done.push(format!("{name}: tabs became spaces"));
        }
        if matches!(end.as_str(), "json" | "mcmeta") && serde_json::from_slice::<serde_json::Value>(data).is_err() && !matches!(game, Game::BeamNg)
            && let Ok(v) = std::str::from_utf8(data).map_err(|e| e.to_string()).and_then(loose)
        {
            *data = serde_json::to_string_pretty(&v).unwrap_or_default().into_bytes();
            done.push(format!("{name}: commas and remarks the game cannot read were put right"));
        }
        if end == "mcfunction" {
            let old = String::from_utf8_lossy(data).into_owned();
            let new: String = old.lines().map(|l| format!("{}\n", l.trim_start().strip_prefix('/').unwrap_or(l))).collect();
            if old.lines().any(|l| l.trim_start().starts_with('/')) {
                *data = new.into_bytes();
                done.push(format!("{name}: slashes at the start of commands removed"));
            }
        }
        if end == "dds" && data.len() > 128 {
            let side = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
            let (h, w) = (side(12), side(16));
            let most = 4096;
            let fit = |v: u32| if v.is_power_of_two() { v } else { v.next_power_of_two() }.clamp(4, most);
            if (fit(w), fit(h)) != (w, h)
                && let Ok(new) = Texture::parse(data).and_then(|t| t.decode()).and_then(|p| dds_of(&scaled(&p, fit(w), fit(h))))
            {
                *data = new;
                done.push(format!("{name}: {w} x {h} pixels became {} x {}", fit(w), fit(h)));
            }
        }
    }
    let has = |files: &Files, end: &str| files.iter().any(|f| f.0.to_lowercase().ends_with(end));
    let mut made = Made::default();
    match game {
        Game::Truck if !has(files, "manifest.sii") => {
            let kind = if files.iter().any(|f| f.0.contains("/paint_job/")) { "paint_job" } else if files.iter().any(|f| f.0.starts_with("def/vehicle/truck")) { "truck" } else { "other" };
            let _ = scs::manifest(&mut made, info, kind);
            done.push("manifest.sii was missing and is written".into());
        }
        Game::GarrysMod => {
            if !has(files, "addon.json") {
                made.text("addon.json", serde_json::json!({"title": info.title, "type": "tool", "tags": ["fun"], "ignore": ["*.md"]}).to_string());
                done.push("addon.json was missing and is written".into());
            }
            small_letters(files, &mut done, |n| super::gmod::taken(n));
        }
        Game::Minecraft => {
            let packs: BTreeSet<(String, bool)> = files.iter().filter_map(|f| f.0.split_once("/data/").map(|p| (p.0.to_owned(), true)).or_else(|| f.0.split_once("/assets/").map(|p| (p.0.to_owned(), false)))).filter(|p| !p.0.contains('/')).collect();
            for (pack, data) in packs {
                if !has(files, &format!("{}/pack.mcmeta", pack.to_lowercase())) {
                    made.text(format!("{pack}/pack.mcmeta"), minecraft::mcmeta(&info.title, if data { minecraft::DATA } else { minecraft::RESOURCE }));
                    done.push(format!("{pack}/pack.mcmeta was missing and is written"));
                }
            }
            small_letters(files, &mut done, |n| n.contains("/data/") || n.contains("/assets/"));
            let mut moved = 0;
            for f in files.iter_mut() {
                let Some((pack, rest)) = f.0.split_once("/data/") else { continue };
                let mut parts: Vec<&str> = rest.split('/').collect();
                if parts.len() > 2 && let Some(new) = [("functions", "function"), ("recipes", "recipe"), ("loot_tables", "loot_table"), ("advancements", "advancement"), ("predicates", "predicate"), ("structures", "structure")].iter().find(|o| o.0 == parts[1]) {
                    parts[1] = new.1;
                    f.0 = format!("{pack}/data/{}", parts.join("/"));
                    moved += 1;
                }
            }
            if moved > 0 {
                done.push(format!("{moved} files moved into the folders of version 1.21"));
            }
        }
        Game::Arma | Game::DayZ if has(files, "config.cpp") && !has(files, "mod.cpp") => {
            made.text(format!("@{}/mod.cpp", info.id), super::arma::mod_cpp(info));
            done.push("mod.cpp was missing and is written".into());
        }
        Game::AcRally => {
            let hidden: BTreeSet<String> = files.iter().filter_map(|f| f.0.split('/').nth(1)).filter(|n| n.starts_with('_')).map(str::to_owned).collect();
            for old in hidden {
                let new = old.trim_start_matches('_').to_owned();
                if new.is_empty() || files.iter().any(|f| f.0.split('/').nth(1) == Some(&new)) {
                    continue;
                }
                files.iter_mut().for_each(|f| if f.0.split('/').nth(1) == Some(&old) { f.0 = f.0.replacen(&format!("/{old}/"), &format!("/{new}/"), 1); });
                done.push(format!("{old} is called {new} now, or the game skips it"));
            }
            let folders: BTreeSet<String> = files.iter().filter(|f| f.0.ends_with("body_livery_albedo.dds")).filter_map(|f| f.0.rsplit_once('/').map(|p| p.0.to_owned())).collect();
            for folder in folders.into_iter().filter(|d| !files.iter().any(|f| f.0 == format!("{d}/icon.png"))).collect::<Vec<_>>() {
                let paint = files.iter().find(|f| f.0 == format!("{folder}/body_livery_albedo.dds")).and_then(|f| Texture::parse(&f.1).and_then(|t| t.decode()).ok()).unwrap_or_else(|| plain([128, 128, 128, 255], 48));
                if let Ok(png) = scaled(&paint, 48, 48).to_png() {
                    made.add(format!("{folder}/icon.png"), png);
                    done.push(format!("{folder}: icon made from the paint"));
                }
            }
        }
        Game::BeamNg => {
            let folders: BTreeSet<String> = files.iter().filter(|f| f.0.ends_with(".jbeam") && std::str::from_utf8(&f.1).is_ok_and(|t| loose(t).is_ok_and(|v| v.as_object().is_some_and(|o| o.values().any(|p| p["slotType"] == "main"))))).filter_map(|f| f.0.rsplit_once('/').map(|p| p.0.to_owned())).collect();
            for folder in folders.into_iter().filter(|d| !files.iter().any(|f| f.0 == format!("{d}/info.json"))).collect::<Vec<_>>() {
                made.text(format!("{folder}/info.json"), serde_json::json!({"Name": info.title, "Author": info.author(), "Type": "Car", "Description": info.about}).to_string());
                done.push(format!("{folder}/info.json was missing and is written"));
            }
        }
        Game::AssettoCorsa | Game::AcEvo => {
            for (name, data) in files.iter_mut().filter(|f| ending(&f.0) == "ini") {
                // A lost sign in front of a remark stops the game.
                let old = String::from_utf8_lossy(data).into_owned();
                let bad = |l: &str| { let t = l.split(';').next().unwrap_or("").trim(); !t.is_empty() && !t.contains('=') && !(t.starts_with('[') && t.ends_with(']')) };
                if old.lines().any(bad) {
                    *data = old.lines().map(|l| if bad(l) { format!(";{l}\r\n") } else { format!("{l}\r\n") }).collect::<String>().into_bytes();
                    done.push(format!("{name}: lines the game cannot read became remarks"));
                }
            }
        }
        _ => {}
    }
    for f in made.files {
        if !files.iter().any(|x| x.0 == f.0) {
            files.push(f);
        }
    }
    done
}

fn small_letters(files: &mut Files, done: &mut Vec<String>, which: impl Fn(&str) -> bool) {
    let taken: BTreeSet<String> = files.iter().map(|f| f.0.clone()).collect();
    let mut count = 0;
    for f in files.iter_mut().filter(|f| which(&f.0)) {
        // Only the part inside the pack counts.
        let from = f.0.find("/data/").or_else(|| f.0.find("/assets/")).unwrap_or(0);
        let new = format!("{}{}", &f.0[..from], f.0[from..].to_lowercase());
        if new != f.0 && !taken.contains(&new) {
            f.0 = new;
            count += 1;
        }
    }
    if count > 0 {
        done.push(format!("{count} paths written in small letters"));
    }
}

#[cfg(test)]
mod tests {
    use super::{super::check, *};

    #[test]
    fn mistakes_go_away() {
        let text = |n: &str, t: &str| (n.to_owned(), t.as_bytes().to_vec());
        let info = Info::default();
        for (game, mut files) in [
            (Game::AssettoCorsa, vec![text("content/weather/a/weather.ini", "[X]\r\nnonsense\r\n")]),
            (Game::Truck, vec![text("def/vehicle/truck/a/engine/b.sii", "SiiNunit\n{\n}\n")]),
            (Game::Minecraft, vec![text("p/data/My/functions/a.mcfunction", "/say hi\n"), text("p/data/my/tags/x.json", "{\"values\": [\"a\",], // x\n}")]),
            (Game::Cyberpunk, vec![text("r6/tweaks/a.yaml", "A:\n\tb: 1")]),
            (Game::GarrysMod, vec![text("lua/Autorun/A.lua", "print(1)")]),
            (Game::AcRally, vec![text("Car/_x/livery.json", "\u{feff}{}"), ("Car/_x/body_livery_albedo.dds".into(), dds_of(&plain([1, 2, 3, 255], 64)).unwrap())]),
        ] {
            assert!(!check::check(game, &files).is_empty());
            let done = repair(game, &info, &mut files);
            let left: Vec<_> = check::check(game, &files).into_iter().filter(|p| p.error).collect();
            assert!(!done.is_empty() && left.is_empty(), "{game:?} {done:?} {left:?}");
            assert!(repair(game, &info, &mut files).is_empty(), "{game:?}");
        }
    }
}
