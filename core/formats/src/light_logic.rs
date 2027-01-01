//! How the lamps of all cars behave: `DefaultLightControllers.xml`. Lamps are switched by small programs; this builds
//! the ones for an emergency brake light, for warning lights after a stop, for LED or bulb, and for blinking.

use crate::{
    Result,
    bundle::{OwnedBundle, tag},
    err, names,
    params::{Parameters, Value},
};
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Headlights {
    /// As the game has it
    #[default]
    Game,
    AlwaysOn,
    AlwaysOff,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tail {
    #[default]
    Game,
    /// The rear lamps are lit all the time
    AlwaysOn,
    /// The brake light itself is lit at night and gets brighter when you brake
    BrakeGlow,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Behaviour {
    /// The brake light flashes under full braking
    pub flash: bool,
    /// Flashes in a second, how hard to brake (0 to 1), and from how many km/h
    pub hertz: f32,
    pub level: f32,
    pub from_speed: f32,
    /// Warning lights after an emergency stop: seconds of braking before, and how long they blink
    pub warn: bool,
    pub warn_after: f32,
    pub warn_for: f32,
    /// Seconds until a lamp is bright: 0 is an LED, 0.1 a bulb. `None` leaves it to the game
    pub soft: Option<f32>,
    pub headlights: Headlights,
    pub tail: Tail,
    /// Blinkers: seconds on and off. `None` leaves it to the game
    pub blink: Option<[f32; 2]>,
    /// Brightness of the high beam, 1 as the game has it
    pub high_beam: f32,
    /// Glowing designs on the paint stay on without the headlights
    pub glow: bool,
}

impl Default for Behaviour {
    fn default() -> Self {
        Self { flash: false, hertz: 4.0, level: 0.95, from_speed: 50.0, warn: false, warn_after: 2.0, warn_for: 8.0, soft: None, headlights: Headlights::Game, tail: Tail::Game, blink: None, high_beam: 1.0, glow: false }
    }
}

pub fn is_file(name: &str) -> bool {
    name.to_lowercase().ends_with("lightcontrollers.xml")
}

/// Places of comments, so that examples in them are left alone
fn comments(text: &str) -> Vec<Range<usize>> {
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(start) = text[at..].find("<!--").map(|s| at + s) {
        let end = text[start..].find("-->").map_or(text.len(), |e| start + e + 3);
        out.push(start..end);
        at = end;
    }
    out
}

/// The controller for a lamp, without its comments before it
fn block(text: &str, lamp: &str) -> Option<Range<usize>> {
    let hidden = comments(text);
    let sign = format!("output=\"{lamp}\"");
    text.match_indices("<LightController ").map(|m| m.0).filter(|s| !hidden.iter().any(|h| h.contains(s))).find_map(|start| {
        let head = start + text[start..].find('>')?;
        text[start..head].contains(&sign).then_some(())?;
        Some(start..start + text[start..].find("</LightController>")? + 18)
    })
}

fn line(op: &str, d: &str, rest: &str) -> String {
    format!("            <Instruction op=\"{op}\" d=\"{d}\" {rest} />\n")
}

fn controller(lamp: &str, slew: f32, sequences: &str, lines: &str) -> String {
    format!("<LightController output=\"{lamp}\" slew=\"{slew}\">\n{sequences}        <Output>\n{lines}        </Output>\n    </LightController>")
}

fn sequence(output: &str, repeat: bool, triggers: &[&str], steps: &[(String, f32)]) -> String {
    let mut out = format!("        <Sequence output=\"{output}\" loop=\"{repeat}\">\n");
    triggers.iter().for_each(|t| out += &format!("            <Trigger {t}/>\n"));
    steps.iter().for_each(|s| out += &format!("            <Step duration=\"{}\" value=\"{:?}\"/>\n", s.0, s.1));
    out + "        </Sequence>\n"
}

impl Behaviour {
    pub fn changed(&self) -> bool {
        *self != Self::default()
    }

    /// The file with this behaviour. Lamps that stay as they are keep their programs.
    pub fn apply(&self, text: &str) -> Result<String> {
        if !text.contains("<LightControllers") {
            return err("This is no file with light controllers");
        }
        // What was wrong before is told on the page; only new mistakes stop the work.
        let bare = |m: String| m.split_once(": ").map_or(m.clone(), |p| p.1.to_owned());
        let before: Vec<String> = check(text).into_iter().map(bare).collect();
        let windows = text.contains("\r\n");
        let mut text = text.replace("\r\n", "\n");
        let n = |v: f32| format!("{}", (v * 1000.0).round() / 1000.0);
        let half = n(0.5 / self.hertz.clamp(1.0, 20.0));
        // The programs count meters in a second.
        let (level, speed) = (n(self.level.clamp(0.05, 1.0)), n(self.from_speed.max(0.0) / 3.6));
        let braking = format!("input=\"BrakeAmount\" level=\"{level}\"");
        let slew = |lamp: &str, text: &str| self.soft.or_else(|| {
            let b = &text[block(text, lamp)?];
            b.split("slew=\"").nth(1)?.split('"').next()?.parse().ok()
        }).unwrap_or(0.05);
        let set = |text: &mut String, lamp: &str, sequences: &str, lines: &str| {
            let new = controller(lamp, slew(lamp, text), sequences, lines);
            match block(text, lamp) {
                Some(at) => text.replace_range(at, &new),
                // A lamp the file leaves out gets its program at the end.
                None => if let Some(end) = text.rfind("</LightControllers>") {
                    text.insert_str(end, &format!("    {new}\n"));
                },
            }
        };
        if self.flash || self.tail == Tail::BrakeGlow {
            let lamp = "Offset_BrakeLightAmount";
            let (mut sequences, mut lines) = (String::new(), String::new());
            if self.flash {
                sequences = sequence("seq3", true, &[&braking], &[(half.clone(), 1.0), (half.clone(), 0.0)]);
                lines += &line("sgc", "t5", &format!("p0=\"BrakeAmount\" c=\"{level}\""));
                lines += &line("sgc", "t6", &format!("p0=\"Speed\" c=\"{speed}\""));
                lines += &line("mul", "t5", "p0=\"t5\" p1=\"t6\"");
                lines += &line("lerp", "t7", "p0=\"Brake\" p1=\"seq3\" p2=\"t5\"");
            } else {
                lines += &line("mov", "t7", "p0=\"Brake\"");
            }
            if self.tail == Tail::BrakeGlow {
                lines += &line("mulc", "t0", "p0=\"Headlight\" c=\"0.35\"");
                lines += &line("max", "output", "p0=\"t7\" p1=\"t0\"");
            } else {
                lines += &line("mov", "output", "p0=\"t7\"");
            }
            set(&mut text, lamp, &sequences, &lines);
        }
        if self.warn {
            let (after, long) = (n(self.warn_after.max(0.1)), n(self.warn_for.max(0.5)));
            for (lamp, side) in [("Offset_RightTurnLightAmount", Some("IndicatorR")), ("Offset_LeftTurnLightAmount", Some("IndicatorL")), ("Offset_HazardLightAmount", None)] {
                let own = side.map(|s| format!("input=\"{s}\" "));
                let mut triggers: Vec<&str> = own.iter().map(String::as_str).collect();
                triggers.extend(["input=\"Hazard\" ", &braking]);
                let sequences = sequence("seq0", true, &triggers, &[("IndicatorOnTime".into(), 1.0), ("IndicatorOffTime".into(), 0.0)])
                    + &sequence("seq2", false, &[&braking], &[(after.clone(), 0.0), (long.clone(), 1.0), ("0.01".into(), 0.0)]);
                // On while the car stands on its brake
                let mut lines = line("sgc", "t3", &format!("p0=\"BrakeAmount\" c=\"{level}\""));
                lines += &line("slc", "t4", "p0=\"Speed\" c=\"1.0\"");
                lines += &line("mul", "t3", "p0=\"t3\" p1=\"t4\"");
                lines += &line("mul", "t3", "p0=\"t3\" p1=\"seq2\"");
                lines += &line("max", "t4", "p0=\"Hazard\" p1=\"t3\"");
                if let Some(s) = side {
                    lines += &line("max", "t4", &format!("p0=\"{s}\" p1=\"t4\""));
                }
                lines += &line("mul", "output", "p0=\"t4\" p1=\"seq0\"");
                set(&mut text, lamp, &sequences, &lines);
            }
        }
        match self.headlights {
            Headlights::Game => {}
            Headlights::AlwaysOn => set(&mut text, "Offset_HeadlightAmount", "", &line("movc", "output", "c=\"1.0\"")),
            Headlights::AlwaysOff => set(&mut text, "Offset_HeadlightAmount", "", &line("movc", "output", "c=\"0.0\"")),
        }
        if self.tail == Tail::AlwaysOn {
            set(&mut text, "Offset_TaillightAmount", "", &line("movc", "output", "c=\"1.0\""));
        }
        if self.glow {
            set(&mut text, "Offset_ElectroLuminescentLivery", "", &line("movc", "output", "c=\"1.0\""));
        }
        if self.high_beam != 1.0 {
            let lines = line("mulc", "t0", "p0=\"Headlight\" c=\"1.0\"") + &line("mulc", "t1", &format!("p0=\"Highbeam\" c=\"{}\"", n(2.0 * self.high_beam))) + &line("max", "output", "p0=\"t0\" p1=\"t1\"");
            set(&mut text, "Offset_HighBeamAmount", "", &lines);
        }
        if let Some([on, off]) = self.blink {
            // The running blinkers take their steps from the same time.
            let values = [("IndicatorOnTime", on), ("IndicatorOffTime", off), ("SeqIndT1", on / 3.0), ("SeqIndT2", on * 2.0 / 3.0)];
            for (name, value) in values {
                let hidden = comments(&text);
                let found = text.match_indices(&format!("<Constant name=\"{name}\" value=\"")).find(|m| !hidden.iter().any(|h| h.contains(&m.0))).map(|m| m.0 + m.1.len());
                if let Some(at) = found
                    && let Some(end) = text[at..].find('"')
                {
                    text.replace_range(at..at + end, &n(value));
                }
            }
        }
        if let Some(soft) = self.soft {
            let mut at = 0;
            while let Some(start) = text[at..].find("<LightController ").map(|s| at + s) {
                let head = start + text[start..].find('>').unwrap_or(0);
                at = head.max(start + 1);
                if comments(&text).iter().any(|h| h.contains(&start)) {
                    continue;
                }
                if let Some(value) = text[start..head].find("slew=\"").map(|s| start + s + 6)
                    && let Some(end) = text[value..].find('"')
                {
                    text.replace_range(value..value + end, &n(soft));
                }
            }
        }
        if let Some(problem) = check(&text).into_iter().find(|m| !before.contains(&bare(m.clone()))) {
            return err(problem);
        }
        Ok(if windows { text.replace('\n', "\r\n") } else { text })
    }
}

/// Mistakes in such a file that the game does not tell
pub fn check(text: &str) -> Vec<String> {
    const OPS: [&str; 20] = ["mov", "movc", "frac", "sat", "add", "addc", "sub", "mul", "mulc", "div", "mod", "min", "minc", "max", "maxc", "sg", "sgc", "sl", "slc", "madd"];
    let hidden = comments(text);
    let (mut out, mut constants, mut lamp) = (Vec::new(), BTreeMap::new(), String::new());
    let mut at = 0;
    while let Some(start) = text[at..].find('<').map(|s| at + s) {
        if let Some(h) = hidden.iter().find(|h| h.contains(&start)) {
            at = h.end;
            continue;
        }
        let Some(end) = text[start..].find('>').map(|e| start + e) else { break };
        at = end;
        let tag = &text[start + 1..end];
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        let get = |key: &str| tag.split(&format!(" {key}=\"")).nth(1).and_then(|v| v.split('"').next());
        let row = || text[..start].matches('\n').count() + 1;
        match name {
            "Constant" => _ = get("name").zip(get("value")).map(|(n, v)| constants.insert(n.to_owned(), v.to_owned())),
            "LightController" => lamp = get("output").unwrap_or("").trim_start_matches("Offset_").to_owned(),
            "Instruction" => {
                let op = get("op").unwrap_or("");
                if op != "lerp" && !OPS.contains(&op) {
                    out.push(format!("Line {}: {lamp} uses \"{op}\", which the game does not know", row()));
                }
                if let Some(c) = get("c").filter(|c| c.parse::<f32>().is_err() && !constants.contains_key(*c)) {
                    out.push(format!("Line {}: {lamp} has \"{c}\" where a number belongs, such as 1.0 for on or 0.0 for off", row()));
                }
            }
            "Step" => {
                if let Some(c) = get("duration").filter(|c| c.parse::<f32>().is_err() && !constants.contains_key(*c)) {
                    out.push(format!("Line {}: {lamp} has the time \"{c}\", which is no number and not explained at the top", row()));
                }
            }
            _ => {}
        }
    }
    out
}

/// Makes what glows in a material brighter: dials, needles, letters of switches. Returns the file and how many values changed.
pub fn instruments(file: &[u8], factor: f32) -> Result<(Vec<u8>, usize)> {
    let mut bundle = OwnedBundle::parse(file)?;
    let about = |hash: u32| names::lookup(hash).unwrap_or("").to_lowercase();
    let strength = |name: &str| name.contains("emissive") && ["intensity", "scale", "mul", "brightness", "strength", "boost"].iter().any(|w| name.contains(w)) && !name.contains("variation");
    let color = |name: &str| name.starts_with("emissivecolor");
    // One of both is enough; both together would count twice.
    let mut numbers = false;
    for pass in 0..2 {
        let mut count = 0;
        for blob in bundle.blobs.iter_mut().filter(|b| matches!(b.tag, tag::MATERIAL_PARAMETERS | tag::DEFAULT_PARAMETERS)) {
            let mut list = Parameters::read(blob)?;
            let before = count;
            for p in &mut list.list {
                let name = about(p.hash);
                match &mut p.value {
                    Value::Float(v) if pass == 0 && strength(&name) => {
                        *v *= factor;
                        count += 1;
                    }
                    Value::Color(v) | Value::Vector(v) if pass == 1 && color(&name) => {
                        *v = (v.truncate() * factor).extend(v.w);
                        count += 1;
                    }
                    _ => {}
                }
            }
            if count > before {
                list.write(blob)?;
            }
        }
        numbers |= count > 0;
        if numbers {
            return Ok((bundle.write()?, count));
        }
    }
    Ok((file.to_vec(), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "<LightControllers>\r\n<!-- <LightController output=\"Offset_BrakeLightAmount\" slew=\"9\"></LightController> -->\r\n    <Constant name=\"IndicatorOnTime\" value=\"0.36\" />\r\n    <Constant name=\"IndicatorOffTime\" value=\"0.33\" />\r\n    <LightController output=\"Offset_BrakeLightAmount\" slew=\"0.05\">\r\n        <Output>\r\n            <Instruction op=\"mov\" d=\"output\" p0=\"Brake\" />\r\n        </Output>\r\n    </LightController>\r\n    <LightController output=\"Offset_HeadlightAmount\" slew=\"0.1\">\r\n        <Output>\r\n            <Instruction op=\"mov\" d=\"output\" p0=\"Headlight\" />\r\n        </Output>\r\n    </LightController>\r\n</LightControllers>\r\n";

    #[test]
    fn instruments_glow() {
        use crate::params::Parameter;
        let file = |list: Vec<Parameter>| {
            let mut blob = Parameters::empty_blob();
            Parameters { list, ..Parameters::read(&blob).unwrap() }.write(&mut blob).unwrap();
            OwnedBundle { version: (1, 1), blobs: vec![blob] }.write().unwrap()
        };
        let p = |name: &str, value| Parameter { version: (3, 4), hash: names::find(name).unwrap(), value, ..Parameter::default() };
        let read = |data: &[u8]| Parameters::read(&OwnedBundle::parse(data).unwrap().blobs[0]).unwrap().list;
        let color = Value::Color(glam::Vec4::new(1.0, 0.5, 0.0, 1.0));
        let (new, n) = instruments(&file(vec![p("Emissive_Intensity", Value::Float(2.0)), p("EmissiveColor", color.clone())]), 10.0).unwrap();
        assert!(n == 1 && read(&new)[0].value == Value::Float(20.0) && read(&new)[1].value == color);
        let (new, n) = instruments(&file(vec![p("EmissiveColor", color)]), 4.0).unwrap();
        assert!(n == 1 && read(&new)[0].value == Value::Color(glam::Vec4::new(4.0, 2.0, 0.0, 1.0)));
    }

    #[test]
    fn lamps_get_their_programs() {
        assert_eq!(Behaviour::default().apply(FILE).unwrap(), FILE);
        let all = Behaviour { flash: true, warn: true, soft: Some(0.0), headlights: Headlights::AlwaysOn, tail: Tail::AlwaysOn, blink: Some([0.3, 0.3]), high_beam: 1.5, glow: true, ..Behaviour::default() };
        let new = all.apply(FILE).unwrap();
        crate::xml::parse(&new).unwrap();
        assert!(new.contains("<Step duration=\"0.125\" value=\"1.0\"/>") && new.contains("c=\"13.889\"") && new.contains("value=\"0.3\" />"));
        assert!(new.contains("slew=\"9\"") && !new.contains("slew=\"0.05\"") && new.contains("Offset_TaillightAmount") && new.contains("Offset_HazardLightAmount"));
        assert_eq!(new.matches("output=\"Offset_BrakeLightAmount\"").count(), 2);
        assert!(!new.replace("\r\n", "").contains('\n'));
        // A second time gives the same.
        assert_eq!(all.apply(&new).unwrap(), new);
        assert!(check(&FILE.replace("p0=\"Headlight\"", "c=\"X.0\""))[0].contains("X.0"));
        assert!(Behaviour { flash: true, ..Behaviour::default() }.apply(&FILE.replace("p0=\"Headlight\"", "c=\"X.0\"")).is_ok());
        assert!(Behaviour::default().apply("<a/>").is_err());
    }

    /// With real files in TORQSMITH_LIGHTS, separated by `|`
    #[test]
    fn real_files() {
        let Ok(list) = std::env::var("TORQSMITH_LIGHTS") else { return };
        for path in list.split('|') {
            let text = std::fs::read_to_string(path).unwrap();
            println!("{path}: {:?}", check(&text));
            let on = Behaviour { flash: true, warn: true, headlights: Headlights::AlwaysOn, ..Behaviour::default() };
            crate::xml::parse(&on.apply(&text).unwrap()).unwrap();
        }
    }
}
