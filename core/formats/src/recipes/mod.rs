//! Mods made from a form: the user fills in values, and finished files come out. For every game besides Forza and GTA VI.

mod games;
mod gta;
mod minecraft;

use crate::{Result, err, games::{Files, Info, Made}, texture::Image};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Target {
    FiveM,
    Mta,
    San,
    Four,
    Corsa,
    Beam,
    Truck,
    Minecraft,
    Gmod,
    Arma,
    DayZ,
    Cyberpunk,
}

pub const TARGETS: [(Target, &str); 12] = [
    (Target::FiveM, "GTA 5 (FiveM)"),
    (Target::Mta, "MTA San Andreas"),
    (Target::San, "GTA San Andreas"),
    (Target::Four, "GTA 4"),
    (Target::Corsa, "Assetto Corsa"),
    (Target::Beam, "BeamNG.drive"),
    (Target::Truck, "ETS 2 & ATS"),
    (Target::Minecraft, "Minecraft"),
    (Target::Gmod, "Garry's Mod"),
    (Target::Arma, "Arma 3"),
    (Target::DayZ, "DayZ"),
    (Target::Cyberpunk, "Cyberpunk 2077"),
];

/// What a field takes
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    /// Least, most, usual
    Number(f32, f32, f32),
    Text(&'static str),
    /// Value and how it is called; the first is usual
    Choice(&'static [(&'static str, &'static str)]),
    Switch(bool),
    Color([u8; 3]),
    /// Several lines; the hint says what stands in each
    Lines(&'static str),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub ask: Ask,
}

/// Files of the user a recipe takes
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Need {
    Nothing,
    /// A picture; without one a plain one is used
    Picture,
    /// Endings, whether one is enough, whether it goes without
    Files { ends: &'static [&'static str], one: bool, free: bool },
}

pub struct Recipe {
    pub title: &'static str,
    pub about: &'static str,
    pub need: Need,
    pub fields: &'static [Field],
    make: fn(&In) -> Result<Made>,
}

pub type Values = BTreeMap<String, String>;

/// What the user filled in
pub struct In<'a> {
    pub info: &'a Info,
    pub values: &'a Values,
    pub picture: Option<&'a Image>,
    pub files: &'a [(String, Vec<u8>)],
    fields: &'static [Field],
}

pub fn of(target: Target) -> Vec<&'static Recipe> {
    match target {
        Target::FiveM => gta::FIVEM,
        Target::Mta => gta::MTA,
        Target::San => gta::SAN,
        Target::Four => gta::FOUR,
        Target::Corsa => games::CORSA,
        Target::Beam => games::BEAM,
        Target::Truck => games::TRUCK,
        Target::Minecraft => minecraft::ALL,
        Target::Gmod => games::GMOD,
        Target::Arma => games::ARMA,
        Target::DayZ => games::DAYZ,
        Target::Cyberpunk => games::CYBER,
    }
    .iter()
    .collect()
}

impl Recipe {
    /// The usual values of all fields
    pub fn usual(&self) -> Values {
        self.fields.iter().map(|f| (f.key.to_owned(), usual(&f.ask))).collect()
    }

    pub fn make(&self, info: &Info, values: &Values, picture: Option<&Image>, files: &[(String, Vec<u8>)]) -> Result<Made> {
        info.check()?;
        for f in self.fields {
            let v = values.get(f.key).cloned().unwrap_or_else(|| usual(&f.ask));
            let wrong = match f.ask {
                Ask::Number(a, b, _) => v.parse::<f32>().is_err() || v.parse::<f32>().is_ok_and(|v| !(a..=b).contains(&v)),
                // these end up between quotes in scripts
                Ask::Text(_) => v.trim().is_empty() || v.contains(['"', '\'', '\\', '\n', '\r', '<', '>', '{', '}', '`']),
                Ask::Lines(_) => v.contains(['"', '\'', '\\', '<', '>', '{', '}', '`']),
                Ask::Choice(list) => !list.iter().any(|c| c.0 == v),
                Ask::Switch(_) => v != "true" && v != "false",
                Ask::Color(_) => color(&v).is_none(),
            };
            if wrong {
                return err(match f.ask {
                    Ask::Number(a, b, _) => format!("{}: a number from {a} to {b}", f.label),
                    _ => format!("{}: fill it in, without quotes, brackets and backslashes", f.label),
                });
            }
        }
        if let Need::Files { ends, free, .. } = self.need {
            if files.is_empty() && !free {
                return err(format!("Choose a file first (.{})", ends.join(", .")));
            }
            if let Some(f) = files.iter().find(|f| !ends.iter().any(|e| f.0.eq_ignore_ascii_case(e) || f.0.to_lowercase().ends_with(&format!(".{e}"))) || f.0.contains(['/', '\\', '"', '\''])) {
                return err(format!("{} cannot be used here", f.0));
            }
        }
        let made = (self.make)(&In { info, values, picture, files, fields: self.fields })?;
        check(&made.files)?;
        Ok(made)
    }
}

pub fn usual(a: &Ask) -> String {
    match a {
        Ask::Number(_, _, v) => format!("{v}"),
        Ask::Text(t) | Ask::Lines(t) => (*t).into(),
        Ask::Choice(c) => c[0].0.into(),
        Ask::Switch(b) => b.to_string(),
        Ask::Color(c) => format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
    }
}

pub fn color(text: &str) -> Option<[u8; 3]> {
    let t = text.strip_prefix('#').filter(|t| t.len() == 6 && t.is_ascii())?;
    let v = u32::from_str_radix(t, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Last look at what comes out: nothing twice, and data files that can be read
fn check(files: &Files) -> Result<()> {
    for (i, (name, data)) in files.iter().enumerate() {
        if files[..i].iter().any(|f| f.0.eq_ignore_ascii_case(name)) {
            return err(format!("{name} would be written twice"));
        }
        let text = || String::from_utf8_lossy(data).into_owned();
        let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
        if end == "json" {
            serde_json::from_str::<serde_json::Value>(&text()).map_err(|e| crate::Error(format!("{name}: {e}")))?;
        }
        if ["xml", "meta", "map"].contains(&end.as_str()) {
            crate::xml::parse(&text()).map_err(|e| crate::Error(format!("{name}: {e}")))?;
        }
    }
    Ok(())
}

impl In<'_> {
    fn get(&self, key: &str) -> String {
        self.values.get(key).cloned().unwrap_or_else(|| self.fields.iter().find(|f| f.key == key).map(|f| usual(&f.ask)).unwrap_or_default()).trim().to_owned()
    }
    fn num(&self, key: &str) -> f32 {
        self.get(key).parse().unwrap_or(0.0)
    }
    fn whole(&self, key: &str) -> i32 {
        self.num(key).round() as i32
    }
    fn on(&self, key: &str) -> bool {
        self.get(key) == "true"
    }
    fn color(&self, key: &str) -> [u8; 3] {
        color(&self.get(key)).unwrap_or([255; 3])
    }
    /// The lines of a list, each split at commas into at least `least` parts
    fn rows(&self, key: &str, least: usize) -> Result<Vec<Vec<String>>> {
        let label = self.fields.iter().find(|f| f.key == key).map_or(key, |f| f.label);
        let rows: Vec<Vec<String>> = self.get(key).lines().filter(|l| !l.trim().is_empty()).map(|l| l.split(',').map(|p| p.trim().to_owned()).collect()).collect();
        if let Some(row) = rows.iter().find(|r| r.len() < least || r[..least].iter().any(String::is_empty)) {
            return err(format!("{label}: \"{}\" needs {least} parts with commas between them", row.join(", ")));
        }
        if rows.is_empty() { err(format!("{label}: write at least one line")) } else { Ok(rows) }
    }
    fn picture(&self, width: u32, height: u32) -> Image {
        let own = self.picture.cloned().unwrap_or_else(|| crate::games::plain([196, 74, 52, 255], 64));
        crate::gtav::textures::scaled(&own, width, height)
    }
    fn file(&self) -> Option<&(String, Vec<u8>)> {
        self.files.first()
    }
}

/// A part of a row as a number
fn number(row: &[String], at: usize, what: &str) -> Result<f32> {
    row.get(at).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).ok_or_else(|| crate::Error(format!("\"{}\": {what} has to be a number", row.join(", "))))
}

/// A name as games write them: letters, digits and a few signs
fn token<'a>(text: &'a str, what: &str) -> Result<&'a str> {
    if !text.is_empty() && text.len() < 100 && text.chars().all(|c| c.is_ascii_alphanumeric() || "_-.:/^@".contains(c)) && !text.contains("..") { Ok(text) } else { err(format!("\"{text}\" is no {what}")) }
}

/// A file name of the user without signs that scripts and archives do not like
fn clean(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c.to_ascii_lowercase() } else { '_' }).collect()
}

macro_rules! field {
    ($key:literal $label:literal $hint:literal $ask:expr) => { $crate::recipes::Field { key: $key, label: $label, hint: $hint, ask: $ask } };
}
macro_rules! recipes {
    ($($title:literal, $about:literal, $need:expr, [$($key:literal $label:literal $hint:literal $ask:expr),* $(,)?] => $make:expr);* $(;)?) => {
        &[$($crate::recipes::Recipe { title: $title, about: $about, need: $need, fields: &[$($crate::recipes::field!($key $label $hint $ask)),*], make: $make }),*]
    };
}
use {field, recipes};

#[cfg(test)]
mod tests {
    use super::*;

    /// Files a recipe could get
    fn given(need: Need) -> Vec<(String, Vec<u8>)> {
        let Need::Files { ends, .. } = need else { return Vec::new() };
        let data: &[u8] = match ends[0] {
            "xml" => b"<types>\n  <type name=\"Apple\"><nominal>10</nominal><min>5</min><lifetime>100</lifetime></type>\n  <type name=\"AKM\"><nominal>4</nominal><min>2</min></type>\n</types>",
            "weaponinfo.xml" => b"<weaponinfo><weapon type=\"PISTOL\"><data damage=\"1\"><damage base=\"30\"/><reload><ammo clipsize=\"17\"/></reload></data></weapon></weaponinfo>",
            "weapon.dat" => b"# x\r\n$ COLT45\tINSTANT_HIT\t45 90 346 1 3 python 17 25 0.0 0.0 0.0 1 40 1.0 1.0\r\nENDWEAPONDATA\r\n",
            "gxt" => return vec![("american.gxt".into(), gta::sample_gxt())],
            _ => b"data",
        };
        vec![(if ends[0].contains('.') { ends[0].to_owned() } else { format!("my_file.{}", ends[0]) }, data.to_vec())]
    }

    #[test]
    fn every_recipe_works_with_its_usual_values() {
        let info = Info::default();
        let out = std::env::var_os("TORQSMITH_RECIPES").map(std::path::PathBuf::from);
        let mut all = 0;
        for (t, name) in TARGETS {
            let list = of(t);
            assert!(!list.is_empty(), "{name} has none");
            for r in list {
                let m = r.make(&info, &r.usual(), None, &given(r.need)).unwrap_or_else(|e| panic!("{name}, {}: {e}", r.title));
                assert!(!m.files.is_empty() && m.files.iter().all(|f| !f.0.starts_with('/') && !f.0.contains("..")), "{name}, {}", r.title);
                for (path, data) in &m.files {
                    let text = String::from_utf8_lossy(data);
                    assert!(!text.contains("NaN") && !data.is_empty(), "{name}, {}: {path}", r.title);
                    if let Some(out) = &out {
                        let to = out.join(format!("{t:?}/{}", r.title.replace([' ', '/'], "_"))).join(path);
                        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                        std::fs::write(to, data).unwrap();
                    }
                }
                all += 1;
            }
        }
        assert!(all >= 45, "{all}");
    }

    #[test]
    fn wrong_values_are_told() {
        let info = Info::default();
        for (t, _) in TARGETS {
            for r in of(t) {
                for f in r.fields {
                    let mut v = r.usual();
                    let bad = match f.ask { Ask::Number(_, b, _) => (b + 1.0).to_string(), Ask::Text(_) => "a\" .. os.exit() .. \"".into(), Ask::Lines(_) => "x'\"".into(), _ => "zzz".into() };
                    v.insert(f.key.into(), bad);
                    let e = r.make(&info, &v, None, &given(r.need)).err().unwrap_or_else(|| panic!("{} {}", r.title, f.key));
                    assert!(e.to_string().contains(f.label), "{e}");
                }
            }
        }
    }
}
