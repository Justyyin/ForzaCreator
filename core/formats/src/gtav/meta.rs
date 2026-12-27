//! Data files of GTA V (`handling.meta`, `vehicles.meta`, `carcols.meta` and others): every value can be changed, and all
//! that is not changed stays as it is, spaces and comments included.

use crate::{Result, err};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// The entry it belongs to: name of the vehicle, or a number
    pub item: usize,
    pub name: String,
    /// `value`, `x`, `y`, `z`, or nothing for text between the tags
    pub part: String,
    pub value: String,
    place: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub text: String,
    pub items: Vec<String>,
    pub fields: Vec<Field>,
}

/// Tags whose text names an entry
const NAMES: [&str; 6] = ["handlingName", "modelName", "kitName", "Name", "name", "archetypeName"];

struct Tag {
    name: String,
    place: Range<usize>,
    closing: bool,
    empty: bool,
}

fn tags(text: &str) -> Result<Vec<Tag>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(start) = text[at..].find('<').map(|i| at + i) {
        let rest = &text[start..];
        if rest.starts_with("<!--") {
            let Some(end) = rest.find("-->") else { return err("A comment in the file has no end") };
            at = start + end + 3;
            continue;
        }
        let Some(end) = rest.find('>') else { return err("A tag in the file has no end") };
        let inside = &rest[1..end];
        if !inside.starts_with(['?', '!']) {
            let closing = inside.starts_with('/');
            let name = inside.trim_start_matches('/').split([' ', '\t', '\r', '\n', '/']).next().unwrap_or("").to_owned();
            out.push(Tag { name, place: start..start + end + 1, closing, empty: inside.ends_with('/') });
        }
        at = start + end + 1;
    }
    Ok(out)
}

/// Attributes of a tag with the place of their values
fn attributes(text: &str, tag: &Tag) -> Vec<(String, Range<usize>)> {
    let mut out = Vec::new();
    let mut at = tag.place.start + 1 + tag.name.len();
    while let Some(equals) = text[at..tag.place.end].find('=').map(|i| at + i) {
        let name = text[at..equals].trim().to_owned();
        let Some(quote) = text[equals + 1..tag.place.end].find('"').map(|i| equals + 2 + i) else { break };
        let Some(end) = text[quote..tag.place.end].find('"').map(|i| quote + i) else { break };
        out.push((name, quote..end));
        at = end + 1;
    }
    out
}

fn plain(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Meta {
    pub fn read(text: &str) -> Result<Self> {
        let tags = tags(text)?;
        let mut stack: Vec<usize> = Vec::new();
        // Entries lie in a list right below the top: <Item> on the third level, or the deepest list of a file that has more.
        let mut out = Self { text: text.into(), items: Vec::new(), fields: Vec::new() };
        let mut item: Option<(usize, usize)> = None;
        let mut path: Vec<String> = Vec::new();
        for (i, tag) in tags.iter().enumerate() {
            if tag.closing {
                let Some(open) = stack.pop() else { return err("The tags of the file do not fit together") };
                if tags[open].name != tag.name {
                    return err(format!("<{}> ends as </{}>", tags[open].name, tag.name));
                }
                path.pop();
                if open + 1 == i {
                    let place = tags[open].place.end..tag.place.start;
                    out.field(&item, &path, &tag.name, "", place);
                }
                if item.is_some_and(|it| it.1 > stack.len()) {
                    item = None;
                }
                continue;
            }
            if tag.name.eq_ignore_ascii_case("item") && item.is_none() {
                out.items.push(String::new());
                item = Some((out.items.len() - 1, stack.len() + 1));
            }
            for (name, place) in attributes(text, tag) {
                if name != "type" && name != "content" {
                    out.field(&item, &path, &tag.name, &name, place);
                }
            }
            if !tag.empty {
                stack.push(i);
                path.push(tag.name.clone());
            } else if item.is_some_and(|it| it.1 > stack.len()) {
                item = None;
            }
        }
        if !stack.is_empty() {
            return err(format!("<{}> has no end", tags[stack[0]].name));
        }
        for (i, name) in out.items.iter_mut().enumerate().filter(|n| n.1.is_empty()) {
            *name = format!("Entry {}", i + 1);
        }
        Ok(out)
    }

    fn field(&mut self, item: &Option<(usize, usize)>, path: &[String], tag: &str, part: &str, place: Range<usize>) {
        let value = plain(self.text[place.clone()].trim());
        let number = match item {
            Some((i, depth)) => {
                if part.is_empty() && path.len() == *depth && NAMES.contains(&tag) && self.items[*i].is_empty() {
                    self.items[*i].clone_from(&value);
                }
                *i
            }
            None => {
                // Values outside of every entry
                match self.items.iter().position(|n| n == "General") {
                    Some(i) => i,
                    None => {
                        self.items.push("General".into());
                        self.items.len() - 1
                    }
                }
            }
        };
        let deep = item.map_or(1, |i| i.1).min(path.len());
        let above: Vec<&str> = path[deep..].iter().map(String::as_str).filter(|p| !p.eq_ignore_ascii_case("item")).collect();
        let name = if above.is_empty() { tag.to_owned() } else { format!("{} / {tag}", above.join(" / ")) };
        self.fields.push(Field { item: number, name, part: part.into(), value, place });
    }

    /// Changes one value.
    pub fn set(&mut self, field: usize, value: &str) -> Result<()> {
        let old = &self.fields[field];
        if old.value.parse::<f64>().is_ok() && value.trim().parse::<f64>().is_err() {
            return err(format!("{} needs a number", old.name));
        }
        if matches!(old.value.as_str(), "true" | "false") && !matches!(value.trim(), "true" | "false") {
            return err(format!("{} is true or false", old.name));
        }
        let mut text = self.text.clone();
        text.replace_range(old.place.clone(), &escaped(value));
        *self = Self::read(&text)?;
        Ok(())
    }

    pub fn of(&self, item: usize) -> impl Iterator<Item = (usize, &Field)> {
        self.fields.iter().enumerate().filter(move |f| f.1.item == item)
    }
}

/// What some values of `handling.meta` do
pub const HELP: &[(&str, &str)] = &[
    ("fMass", "Weight in kg"),
    ("fInitialDragCoeff", "Air resistance; more lowers the top speed"),
    ("fPercentSubmerged", "How deep it sinks before it floats"),
    ("vecCentreOfMassOffset", "Center of mass: right, front and up in meters"),
    ("vecInertiaMultiplier", "Resistance against turning about each axis"),
    ("fDriveBiasFront", "0 rear drive, 1 front drive, between: all wheels"),
    ("nInitialDriveGears", "Number of gears"),
    ("fInitialDriveForce", "Power of the engine"),
    ("fDriveInertia", "How fast the engine revs up"),
    ("fClutchChangeRateScaleUpShift", "How fast it shifts up"),
    ("fClutchChangeRateScaleDownShift", "How fast it shifts down"),
    ("fInitialDriveMaxFlatVel", "Top speed on flat ground"),
    ("fBrakeForce", "How strongly it brakes"),
    ("fBrakeBiasFront", "Brakes in front (1) or behind (0)"),
    ("fHandBrakeForce", "Strength of the handbrake"),
    ("fSteeringLock", "Largest angle of the wheels"),
    ("fTractionCurveMax", "Grip in corners"),
    ("fTractionCurveMin", "Grip while sliding"),
    ("fTractionCurveLateral", "Angle at which the grip is best"),
    ("fLowSpeedTractionLossMult", "Wheel spin when starting"),
    ("fTractionBiasFront", "Grip in front (1) or behind (0)"),
    ("fTractionLossMult", "Loss of grip off the road"),
    ("fSuspensionForce", "How stiff the springs are"),
    ("fSuspensionCompDamp", "Damping while the springs are pressed"),
    ("fSuspensionReboundDamp", "Damping while they come back"),
    ("fSuspensionUpperLimit", "How far the wheels go up"),
    ("fSuspensionLowerLimit", "How far the wheels hang down"),
    ("fSuspensionRaise", "Lifts or lowers the car"),
    ("fAntiRollBarForce", "Keeps the car level in corners"),
    ("fRollCentreHeightFront", "How much the front leans"),
    ("fRollCentreHeightRear", "How much the rear leans"),
    ("fCollisionDamageMult", "Damage from crashes"),
    ("fWeaponDamageMult", "Damage from weapons"),
    ("fDeformationDamageMult", "How much the body bends"),
    ("fEngineDamageMult", "Damage to the engine"),
    ("fPetrolTankVolume", "Fuel, for scripts that use it"),
    ("nMonetaryValue", "Price"),
];

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "<?xml version=\"1.0\"?>\r\n<CHandlingDataMgr>\r\n  <HandlingData>\r\n    <Item type=\"CHandlingData\">\r\n      <handlingName>ADDER</handlingName> <!-- <x> -->\r\n      <fMass value=\"1800.000000\" />\r\n      <vecCentreOfMassOffset x=\"0.0\" y=\"0.1\" z=\"0.2\" />\r\n      <SubHandlingData>\r\n        <Item type=\"CCarHandlingData\">\r\n          <fBackEndPopUpCarImpulseMult value=\"0.1\" />\r\n        </Item>\r\n        <Item type=\"NULL\" />\r\n      </SubHandlingData>\r\n    </Item>\r\n    <Item type=\"CHandlingData\"><handlingName>B&amp;C</handlingName></Item>\r\n  </HandlingData>\r\n</CHandlingDataMgr>";

    #[test]
    fn values_change_and_the_rest_stays() {
        let mut m = Meta::read(FILE).unwrap();
        assert_eq!(m.items, ["ADDER", "B&C"]);
        let find = |m: &Meta, name: &str, part: &str| m.fields.iter().position(|f| f.name == name && f.part == part).unwrap();
        let (mass, y) = (find(&m, "fMass", "value"), find(&m, "vecCentreOfMassOffset", "y"));
        assert_eq!(m.fields[find(&m, "SubHandlingData / fBackEndPopUpCarImpulseMult", "value")].item, 0);
        m.set(mass, "950.5").unwrap();
        m.set(y, "-0.25").unwrap();
        assert!(m.set(mass, "heavy").is_err());
        assert_eq!(m.text, FILE.replace("1800.000000", "950.5").replace("y=\"0.1\"", "y=\"-0.25\""));
        let name = m.of(1).next().unwrap().0;
        m.set(name, "X<Y").unwrap();
        assert!(m.text.contains("X&lt;Y") && m.items[1] == "X<Y");
        assert!(Meta::read("<a><b></a>").is_err() && Meta::read("<a>").is_err() && Meta::read("<a").is_err());
        let vehicles = "<CVehicleModelInfo__InitDataList><residentTxd>vehshare</residentTxd><InitDatas><Item><modelName>one</modelName><flags>A B</flags></Item></InitDatas></CVehicleModelInfo__InitDataList>";
        assert_eq!(Meta::read(vehicles).unwrap().items, ["General", "one"]);
    }
}
