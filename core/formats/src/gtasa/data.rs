//! Text files of San Andreas: vehicles, what they weigh and how they drive, and their colors.
//! A changed line keeps its place; every other line stays as it is, comments included.

/// Meaning of the values of a car in `handling.cfg`, in their order: name, short help
pub const HANDLING: [(&str, &str); 36] = [
    ("Identifier", "Name the vehicle list refers to"),
    ("Mass", "Weight in kg"),
    ("Turn mass", "Resistance against turning"),
    ("Drag", "Air resistance"),
    ("Center of mass X", "Right (+) or left (-)"),
    ("Center of mass Y", "Front (+) or rear (-)"),
    ("Center of mass Z", "Up (+) or down (-)"),
    ("Percent submerged", "How deep it sinks before it floats, 10 to 120"),
    ("Traction multiplier", "Grip of the tires"),
    ("Traction loss", "Grip while sliding"),
    ("Traction bias", "Grip in front (1) or behind (0)"),
    ("Gears", "Number of gears, 1 to 5"),
    ("Top speed", "In km/h"),
    ("Acceleration", "Power of the engine"),
    ("Engine inertia", "How slowly the engine revs up"),
    ("Drive", "F front, R rear, 4 all wheels"),
    ("Engine", "P petrol, D diesel, E electric"),
    ("Brakes", "How strongly it brakes"),
    ("Brake bias", "Brakes in front (1) or behind (0)"),
    ("ABS", "Not used by the game"),
    ("Steering lock", "Largest angle of the wheels, 10 to 40"),
    ("Suspension force", "How stiff the springs are"),
    ("Suspension damping", "How fast bouncing stops"),
    ("High speed damping", "Damping at speed"),
    ("Suspension upper limit", "How far the wheels go up"),
    ("Suspension lower limit", "How far the wheels hang down"),
    ("Suspension bias", "Springs in front (1) or behind (0)"),
    ("Anti-dive", "Keeps the nose up while braking"),
    ("Seat offset", "Distance to the seat when getting in"),
    ("Collision damage", "How easily it is damaged"),
    ("Value", "Price in dollars"),
    ("Model flags", "Hexadecimal"),
    ("Handling flags", "Hexadecimal"),
    ("Front lights", "0 long, 1 small, 2 big, 3 tall"),
    ("Rear lights", "0 long, 1 small, 2 big, 3 tall"),
    ("Animation group", "How people get in"),
];

/// Model flags of `handling.cfg`, by bit
pub const MODEL_FLAGS: [&str; 32] = [
    "Van", "Bus", "Low", "Big", "Reverse bonnet", "Hanging boot", "Tailgate boot", "Noswing boot", "No doors", "Tandem seats", "Sit in boat", "Convertible", "No exhaust", "Double exhaust", "No first person look behind", "Force door check",
    "Front axle not tilted", "Front axle solid", "Front axle McPherson", "Front axle reversed", "Rear axle not tilted", "Rear axle solid", "Rear axle McPherson", "Rear axle reversed", "Bike", "Helicopter", "Plane", "Boat", "Bounce panels", "Double rear wheels", "Force ground clearance", "Hatchback",
];

/// Handling flags of `handling.cfg`, by bit
pub const HANDLING_FLAGS: [&str; 29] = [
    "One gear boost", "Two gears boost", "No player roll", "Neutral handling", "No handling flag 5", "Steer rear wheels", "Handbrake steers rear", "Alternative steering", "Narrow front wheels", "Narrow rear wheels", "Front wheels a bit narrow", "Front wheels wide", "Rear wheels a bit narrow", "Rear wheels wide",
    "Hydraulic geometry", "Hydraulic installed", "Hydraulic not installed", "Nitro installed", "Nitro not installed", "Halogen lights", "Processes rear wheels first", "Can use hydraulics", "Low rider", "Street racer", "Reserved", "Swinging chassis", "Reserved 2", "Off road ability", "Off road ability 2",
];

/// A text file whose lines can be changed one by one
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Text {
    pub lines: Vec<String>,
    /// Lines end as on Windows
    windows: bool,
}

impl Text {
    /// Reads any bytes; letters outside ASCII are kept as Latin-1.
    pub fn read(data: &[u8]) -> Self {
        let text: String = data.iter().map(|b| *b as char).collect();
        Self { windows: text.contains("\r\n"), lines: text.split('\n').map(|l| l.trim_end_matches('\r').to_owned()).collect() }
    }

    pub fn write(&self) -> Vec<u8> {
        let end = if self.windows { "\r\n" } else { "\n" };
        self.lines.join(end).chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect()
    }
}

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

fn values(line: &str) -> Vec<String> {
    line.split('#').next().unwrap_or("").split(',').map(|v| v.trim().to_owned()).collect()
}

/// Lines of cars in `handling.cfg`: number of the line and its values. Lines for bikes, boats and planes are left out.
pub fn handling(text: &Text) -> Vec<(usize, Vec<String>)> {
    let own = |l: &str| l.trim_start().starts_with(|c: char| c.is_ascii_alphanumeric());
    text.lines.iter().enumerate().filter(|(_, l)| own(l)).map(|(i, l)| (i, words(l))).filter(|(_, w)| w.len() >= HANDLING.len()).collect()
}

/// What is wrong with a value of `handling.cfg`
pub fn handling_problem(column: usize, value: &str) -> Option<&'static str> {
    let good = match column {
        0 => !value.is_empty() && value.len() < 14 && value.bytes().all(|b| b.is_ascii_graphic()),
        15 => matches!(value, "F" | "R" | "4"),
        16 => matches!(value, "P" | "D" | "E"),
        31 | 32 => u32::from_str_radix(value, 16).is_ok(),
        11 => value.parse::<u8>().is_ok_and(|g| (1..=5).contains(&g)),
        19 | 30 | 33..=35 => value.parse::<i64>().is_ok(),
        _ => value.parse::<f32>().is_ok_and(f32::is_finite),
    };
    (!good).then_some(match column {
        0 => "13 letters at most, no spaces",
        11 => "A number from 1 to 5",
        15 => "F, R or 4",
        16 => "P, D or E",
        31 | 32 => "A hexadecimal number",
        _ => "A number",
    })
}

pub fn set_handling(text: &mut Text, line: usize, values: &[String]) {
    text.lines[line] = values.join("\t");
}

/// A vehicle from `vehicles.ide`
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Vehicle {
    pub line: usize,
    pub id: u32,
    pub model: String,
    pub textures: String,
    /// car, bike, heli …
    pub kind: String,
    pub handling: String,
    pub name: String,
    /// All values of the line
    pub values: Vec<String>,
}

/// Lines between `section` and `end`
fn section<'a>(text: &'a Text, name: &'a str) -> impl Iterator<Item = (usize, &'a str)> {
    let mut inside = false;
    text.lines.iter().enumerate().filter_map(move |(i, l)| {
        let l = l.trim();
        if !inside {
            inside = l.eq_ignore_ascii_case(name);
            return None;
        }
        if l.eq_ignore_ascii_case("end") {
            inside = false;
            return None;
        }
        (!l.is_empty() && !l.starts_with('#')).then_some((i, l))
    })
}

/// Files of the vehicles from number 400 on
const VEHICLES: &str = "landstal bravura buffalo linerun peren sentinel dumper firetruk trash stretch manana infernus voodoo pony mule cheetah ambulan leviathn moonbeam esperant taxi washing bobcat mrwhoop bfinject hunter premier enforcer securica banshee predator bus rhino barracks hotknife artict1 previon coach cabbie stallion rumpo rcbandit romero packer monster admiral squalo seaspar pizzaboy tram artict2 turismo speeder reefer tropic flatbed yankee caddy solair topfun skimmer pcj600 faggio freeway rcbaron rcraider glendale oceanic sanchez sparrow patriot quad coastg dinghy hermes sabre rustler zr350 walton regina comet bmx burrito camper marquis baggage dozer maverick vcnmav rancher fbiranch virgo greenwoo jetmax hotring sandking blistac polmav boxville benson mesa rcgoblin hotrina hotrinb bloodra rnchlure supergt elegant journey bike mtbike beagle cropdust stunt petro rdtrain nebula majestic buccanee shamal hydra fcr900 nrg500 copbike cement towtruck fortune cadrona fbitruck willard forklift tractor combine feltzer remingtn slamvan blade freight streak vortex vincent bullet clover sadler firela hustler intruder primo cargobob tampa sunrise merit utility nevada yosemite windsor monstera monsterb uranus jester sultan stratum elegy raindanc rctiger flash tahoma savanna bandito freiflat streakc kart mower duneride sweeper broadway tornado at400 dft30 huntley stafford bf400 newsvan tug petrotr emperor wayfarer euros hotdog club freibox artict3 androm dodo rccam launch copcarla copcarsf copcarvg copcarru picador swatvan alpha phoenix glenshit sadlshit bagboxa bagboxb tugstair boxburg farmtr1 utiltr1";

/// Number of a vehicle of the game by the name of its file
pub fn vehicle_id(name: &str) -> Option<u32> {
    VEHICLES.split(' ').position(|v| v.eq_ignore_ascii_case(name)).map(|i| i as u32 + 400)
}

pub fn vehicles(text: &Text) -> Vec<Vehicle> {
    section(text, "cars")
        .filter_map(|(line, l)| {
            let v = values(l);
            let get = |i: usize| v.get(i).cloned().unwrap_or_default();
            Some(Vehicle { line, id: get(0).parse().ok()?, model: get(1), textures: get(2), kind: get(3), handling: get(4), name: get(5), values: v })
        })
        .collect()
}

pub fn set_vehicle(text: &mut Text, vehicle: &Vehicle) {
    let mut v = vehicle.values.clone();
    v.resize(v.len().max(6), String::new());
    for (i, new) in [vehicle.id.to_string(), vehicle.model.clone(), vehicle.textures.clone(), vehicle.kind.clone(), vehicle.handling.clone(), vehicle.name.clone()].into_iter().enumerate() {
        v[i] = new;
    }
    text.lines[vehicle.line] = v.join(", ");
}

/// A person of `peds.ide`
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ped {
    pub id: u32,
    pub model: String,
    pub textures: String,
    /// CIVMALE, COP, GANG1 …
    pub kind: String,
}

pub fn peds(text: &Text) -> Vec<Ped> {
    section(text, "peds")
        .filter_map(|(_, l)| {
            let v = values(l);
            let get = |i: usize| v.get(i).cloned().unwrap_or_default();
            Some(Ped { id: get(0).parse().ok()?, model: get(1), textures: get(2), kind: get(3) }).filter(|p| !p.model.is_empty())
        })
        .collect()
}

/// Colors of `carcols.dat`
pub fn colors(text: &Text) -> Vec<(usize, [u8; 3])> {
    section(text, "col")
        .filter_map(|(i, l)| {
            // Some lines of the game have a dot in place of a comma.
            let l = l.split('#').next()?.replace('.', ",");
            let v: Vec<u8> = l.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            Some((i, *v.first_chunk::<3>()?))
        })
        .collect()
}

pub fn set_color(text: &mut Text, line: usize, color: [u8; 3]) {
    let comment = text.lines[line].find('#').map(|i| text.lines[line][i..].to_owned()).unwrap_or_default();
    text.lines[line] = format!("{},{},{}\t{comment}", color[0], color[1], color[2]).trim_end().to_owned();
}

/// Which colors a vehicle comes in: line, model, and sets of two or four numbers of colors
pub fn car_colors(text: &Text) -> Vec<(usize, String, Vec<Vec<u8>>)> {
    let read = |name: &'static str, size: usize| {
        section(text, name)
            .filter_map(move |(i, l)| {
                let v = values(l);
                let numbers: Vec<u8> = v[1..].iter().flat_map(|v| v.split_whitespace()).filter_map(|v| v.parse().ok()).collect();
                (!v[0].is_empty()).then(|| (i, v[0].clone(), numbers.chunks_exact(size).map(<[u8]>::to_vec).collect()))
            })
            .collect::<Vec<_>>()
    };
    let mut all = read("car", 2);
    all.extend(read("car4", 4));
    all
}

pub fn set_car_colors(text: &mut Text, line: usize, model: &str, sets: &[Vec<u8>]) {
    let sets: Vec<String> = sets.iter().map(|s| s.iter().map(u8::to_string).collect::<Vec<_>>().join(",")).collect();
    text.lines[line] = format!("{model}, {}", sets.join(", "));
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "LANDSTAL 1700.0 5008.3 2.5 0.0 0.0 -0.3 85 0.75 0.85 0.5 5 160.0 25.0 20.0 4 D 6.2 0.60 0 35.0 2.4 0.08 0.0 0.28 -0.14 0.5 0.25 0.27 0.23 25000 20 500002 0 1 0";

    #[test]
    fn vehicles_have_their_numbers() {
        assert_eq!(["landstal", "Infernus", "sultan", "utiltr1", "p911"].map(vehicle_id), [Some(400), Some(411), Some(560), Some(611), None]);
    }

    #[test]
    fn only_changed_lines_change() {
        let data = format!("; comment \u{e9}\r\n{LINE}\r\n! BIKE 1 2\r\n").chars().map(|c| c as u32 as u8).collect::<Vec<u8>>();
        let mut text = Text::read(&data);
        assert_eq!(text.write(), data);
        let mut cars = handling(&text);
        assert_eq!((cars.len(), cars[0].1.len()), (1, 36));
        assert!(cars[0].1.iter().enumerate().all(|(i, v)| handling_problem(i, v).is_none()));
        cars[0].1[1] = "900.0".into();
        set_handling(&mut text, cars[0].0, &cars[0].1);
        assert_eq!(handling(&text)[0].1[1], "900.0");
        assert!(text.lines[0].starts_with("; comment") && text.lines[2] == "! BIKE 1 2");
        assert!(handling_problem(11, "9").is_some() && handling_problem(15, "X").is_some() && handling_problem(31, "zz").is_some() && handling_problem(1, "NaN").is_some());
    }

    #[test]
    fn vehicles_and_colors() {
        let mut text = Text::read(b"cars\n400, landstal, landstal, car, LANDSTAL, LANDSTK, null, normal, 10, 0, 0, -1, 0.768, 0.768, 0\n#x\nend\n");
        let mut v = vehicles(&text).remove(0);
        assert_eq!((v.id, v.model.as_str(), v.handling.as_str()), (400, "landstal", "LANDSTAL"));
        v.textures = "other".into();
        set_vehicle(&mut text, &v);
        assert_eq!(text.lines[1], "400, landstal, other, car, LANDSTAL, LANDSTK, null, normal, 10, 0, 0, -1, 0.768, 0.768, 0");

        let mut text = Text::read(b"col\n0,0,0\t# 0 black\n245.245,245 # 1 white\nend\ncar\nlandstal, 4,1, 123,1\nend\ncar4\ncamper, 1,31,1,0\nend");
        assert_eq!(colors(&text).iter().map(|c| c.1).collect::<Vec<_>>(), [[0; 3], [245; 3]]);
        set_color(&mut text, 1, [1, 2, 3]);
        assert_eq!(text.lines[1], "1,2,3\t# 0 black");
        let cars = car_colors(&text);
        assert_eq!((cars[0].2.clone(), cars[1].2.clone()), (vec![vec![4, 1], vec![123, 1]], vec![vec![1, 31, 1, 0]]));
        set_car_colors(&mut text, cars[0].0, "landstal", &[vec![7, 8]]);
        assert_eq!(car_colors(&text)[0].2, [[7, 8]]);
    }
}
