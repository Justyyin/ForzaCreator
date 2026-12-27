//! Tables of GTA IV in text files: handling.dat, vehicles.ide and carcols.dat. Everything that is not changed stays as
//! it is, letter by letter.

/// A line with values
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    line: usize,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// Section of an .ide or of the colors; empty for the handling
    pub section: String,
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Text {
    lines: Vec<String>,
    windows: bool,
}

/// What the letters above the columns of handling.dat mean, after the Grand Theft Wiki
pub const HELP: [(&str, &str, &str); 34] = [
    ("A", "Name", "Name the car uses to find this line"),
    ("B", "Mass", "Weight in kilograms"),
    ("C", "Drag", "Resistance of the air. More makes the car slower at the top"),
    ("D", "Percent under water", "How deep the car sinks before the engine stops"),
    ("E", "Center of mass, x", "Meters to the right"),
    ("F", "Center of mass, y", "Meters to the front"),
    ("G", "Center of mass, z", "Meters up. Lower means it rolls over less"),
    ("Tt", "Power to the front", "0 is rear drive, 1 is front drive"),
    ("Tg", "Gears", "Number of gears"),
    ("Tf", "Drive force", "Strength of the engine"),
    ("Ti", "Drive inertia", "Up to 1. Higher shifts faster"),
    ("Tv", "Top speed", "Of the gears, in km/h"),
    ("Tb", "Brake force", "Strength of the brakes"),
    ("Tbb", "Brakes to the front", "Share of the front wheels, 0 to 1"),
    ("Thb", "Handbrake force", "Strength of the handbrake"),
    ("Ts", "Steering lock", "How far the wheels turn"),
    ("Wc+", "Grip, most", "Grip before the tires slide"),
    ("Wc-", "Grip, least", "Grip while the tires slide"),
    ("Wc-", "Grip, angle", "Angle with the most grip; 1 is 10 degrees"),
    ("Wcl", "Grip, along", "Seems to be unused"),
    ("Ws+", "Tire travel", "How far the tires follow the ground"),
    ("Wh", "Grip to the front", "Share of the front wheels, 0 to 1"),
    ("Sf", "Springs", "Strength of the springs"),
    ("Scd", "Damping, in", "While the springs are pressed"),
    ("Srd", "Damping, out", "While the springs come back"),
    ("Su", "Travel up", "Meters"),
    ("Sl", "Travel down", "Meters, below zero"),
    ("Sr", "Ride height", "Meters the body is raised"),
    ("Sb", "Springs to the front", "Share of the front, 0 to 1"),
    ("Dc", "Damage in crashes", "Higher is weaker"),
    ("Dw", "Damage by weapons", "Higher is weaker"),
    ("Dd", "Dents", "Higher bends more"),
    ("De", "Damage of the engine", "Higher is weaker"),
    ("Mv", "Value", "Price in dollars"),
];

const CARS: [&str; 15] = ["Model", "Textures", "Type", "Handling", "Name in the game", "Anims", "Anims 2", "Frequency", "Max number", "Wheel size front", "Wheel size rear", "Dirt", "Swankness", "Level of detail", "Flags"];

impl Text {
    pub fn read(data: &[u8]) -> Self {
        // One byte for each letter keeps files in any alphabet as they are.
        let text: String = data.iter().map(|b| *b as char).collect();
        let windows = text.contains("\r\n");
        let lines: Vec<String> = text.split('\n').map(|l| l.trim_end_matches('\r').to_owned()).collect();
        Self { lines, windows }
    }

    pub fn write(&self) -> Vec<u8> {
        self.lines.join(if self.windows { "\r\n" } else { "\n" }).chars().map(|c| c as u8).collect()
    }

    /// The values of a line: letters from one place to another
    fn spans(&self, line: usize) -> Vec<(usize, usize)> {
        let text = &self.lines[line];
        let end = text.find(['#', ';']).unwrap_or(text.len());
        let mut out = Vec::new();
        if text[..end].contains(',') {
            let mut start = 0;
            for part in text[..end].split(',') {
                let trimmed = part.trim_start();
                let from = start + part.len() - trimmed.len();
                out.push((from, from + trimmed.trim_end().len()));
                start += part.len() + 1;
            }
        } else {
            let mut from = None;
            for (i, c) in text[..end].char_indices().chain([(end, ' ')]) {
                match (c.is_whitespace(), from) {
                    (false, None) => from = Some(i),
                    (true, Some(f)) => {
                        out.push((f, i));
                        from = None;
                    }
                    _ => {}
                }
            }
        }
        out
    }

    pub fn tables(&self) -> Vec<Table> {
        let mut out: Vec<Table> = Vec::new();
        let (mut section, mut header) = (String::new(), Vec::new());
        for (i, line) in self.lines.iter().enumerate() {
            let plain = line.trim();
            if let Some(comment) = plain.strip_prefix([';', '#']) {
                // The last line of remarks above the values names the columns of the handling.
                let words: Vec<String> = comment.split_whitespace().map(str::to_owned).collect();
                if words.len() > 5 {
                    header = words;
                }
                continue;
            }
            if plain.is_empty() {
                continue;
            }
            if plain.eq_ignore_ascii_case("end") {
                section.clear();
                continue;
            }
            let spans = self.spans(i);
            if spans.len() == 1 && section.is_empty() && plain.bytes().all(|b| b.is_ascii_alphanumeric()) {
                section = plain.to_lowercase();
                continue;
            }
            let values: Vec<String> = spans.iter().map(|s| line[s.0..s.1].to_owned()).collect();
            // Special lines of boats and bikes begin with a sign and have other columns.
            let name = if section.is_empty() && !values[0].starts_with(|c: char| c.is_alphanumeric()) { format!("Lines with {}", &values[0]) } else { section.clone() };
            let at = out.iter().position(|t| t.section == name).unwrap_or_else(|| {
                out.push(Table { section: name.clone(), columns: Vec::new(), rows: Vec::new() });
                out.len() - 1
            });
            let table = &mut out[at];
            if table.columns.len() < values.len() {
                let known = |k: usize| match name.as_str() {
                    "cars" => CARS.get(k).map(|c| (*c).to_owned()),
                    "" if header.len() == values.len() => Some(header[k].clone()),
                    _ => None,
                };
                table.columns = (0..values.len()).map(|k| known(k).unwrap_or_else(|| format!("{}", k + 1))).collect();
            }
            table.rows.push(Row { line: i, values });
        }
        out
    }

    /// Changes one value. The rest of the line keeps its place where it can.
    pub fn set(&mut self, row: &Row, column: usize, value: &str) -> Result<(), String> {
        if value.is_empty() || value.contains([',', '#', ';', '\n', '\r']) || value.contains(char::is_whitespace) {
            return Err("This value would break the line".into());
        }
        if value.chars().any(|c| c as u32 > 255) {
            return Err("The game cannot read these letters".into());
        }
        let Some((from, to)) = self.spans(row.line).get(column).copied() else { return Err("The line has no such value".into()) };
        self.lines[row.line].replace_range(from..to, value);
        Ok(())
    }

    /// Copies a line below itself under another name, for a new car.
    pub fn duplicate(&mut self, row: &Row, name: &str) -> Result<(), String> {
        let copy = self.lines[row.line].clone();
        self.lines.insert(row.line + 1, copy);
        self.set(&Row { line: row.line + 1, values: Vec::new() }, 0, name).inspect_err(|_| {
            self.lines.remove(row.line + 1);
        })
    }
}

/// The meaning of a column; letters that stand there twice mean two things.
pub fn help(columns: &[String], column: usize) -> Option<(&'static str, &'static str)> {
    let name = columns.get(column)?;
    let before = columns[..column].iter().filter(|c| *c == name).count();
    HELP.iter().filter(|h| h.0 == name).nth(before).map(|h| (h.1, h.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_change_and_the_rest_stays() {
        let file = b"; Handling\r\n;  A      B     C    D   E   F\r\nADMIRAL  1650.0  8.5  85  0.0 0.1\r\nBANSHEE  1400.0  7.0  85  0.0 0.1 ; fast\r\n% BOAT 1 2\r\n";
        let mut text = Text::read(file);
        let tables = text.tables();
        assert_eq!((tables.len(), tables[0].rows.len(), tables[0].columns[1].as_str(), tables[1].section.as_str()), (2, 2, "B", "Lines with %"));
        assert_eq!(help(&tables[0].columns, 1).unwrap().0, "Mass");
        text.set(&tables[0].rows[1], 1, "999.5").unwrap();
        assert!(text.set(&tables[0].rows[1], 1, "a b").is_err());
        let out = String::from_utf8(text.write()).unwrap();
        assert!(out.contains("BANSHEE  999.5  7.0  85  0.0 0.1 ; fast\r\n") && out.starts_with("; Handling\r\n"));
        text.duplicate(&tables[0].rows[0], "PORSCHE").unwrap();
        assert_eq!(text.tables()[0].rows[1].values[..2], ["PORSCHE", "1650.0"]);
        assert_eq!(Text::read(file).write(), file);
    }

    #[test]
    fn vehicles_have_sections() {
        let text = Text::read(b"cars\nadmiral, admiral, car, ADMIRAL, ADMIRAL\nbanshee,\tbanshee, car, BANSHEE, BANSHEE\nend\n");
        let t = &text.tables()[0];
        assert_eq!((t.section.as_str(), t.rows.len(), t.rows[1].values[1].as_str(), t.columns[3].as_str()), ("cars", 2, "banshee", "Handling"));
    }
}
