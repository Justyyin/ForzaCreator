//! Readable names for cars and engines. Only for the window, never written into a database.

use std::{collections::HashMap, sync::OnceLock};

struct Entry {
    id: i64,
    name: &'static str,
    year: Option<i64>,
    /// Second entry of a car that only exists for the opening drive
    opening: bool,
}

fn list() -> &'static HashMap<String, Entry> {
    static LIST: OnceLock<HashMap<String, Entry>> = OnceLock::new();
    LIST.get_or_init(|| {
        let read = |line: &'static str| {
            let mut parts = line.split('\t');
            let (media, id, name) = (parts.next()?, parts.next()?.parse().ok()?, parts.next()?);
            let year = parts.next().and_then(|y| y.parse().ok());
            Some((media.to_lowercase(), Entry { id, name, year, opening: parts.next().is_some() }))
        };
        include_str!("names.tsv").lines().filter_map(read).collect()
    })
}

const MAKES: &[(&str, &str)] = &[
    ("ACU", "Acura"), ("AH", "Austin-Healey"), ("ALF", "Alfa Romeo"), ("APO", "Apollo"), ("ARI", "Ariel"), ("AST", "Aston Martin"),
    ("AUD", "Audi"), ("AZM", "Autozam"), ("BEN", "Bentley"), ("BUI", "Buick"), ("CAD", "Cadillac"), ("CAN", "Can-Am"),
    ("CHE", "Chevrolet"), ("CHR", "Chrysler"), ("DAT", "Datsun"), ("DEL", "DeLorean"), ("DET", "De Tomaso"), ("DOD", "Dodge"),
    ("EXO", "Exomotive"), ("FER", "Ferrari"), ("FIA", "Fiat"), ("FOR", "Ford"), ("FUN", "Funco"), ("GMA", "Gordon Murray"),
    ("HEN", "Hennessey"), ("HOL", "Holden"), ("HON", "Honda"), ("HYU", "Hyundai"), ("JAG", "Jaguar"), ("JEE", "Jeep"),
    ("JIM", "Jimco"), ("KOE", "Koenigsegg"), ("LAM", "Lamborghini"), ("LAN", "Lancia"), ("LEX", "Lexus"), ("LIN", "Lincoln"),
    ("LOT", "Lotus"), ("LR", "Land Rover"), ("LUC", "Lucid"), ("MAS", "Maserati"), ("MAZ", "Mazda"), ("MCL", "McLaren"),
    ("MER", "Mercedes-Benz"), ("MEY", "Meyers Manx"), ("MIN", "Mini"), ("MIT", "Mitsubishi"), ("NIS", "Nissan"), ("NOB", "Noble"),
    ("OPE", "Opel"), ("PAG", "Pagani"), ("PEE", "Peel"), ("PEN", "Penhall"), ("PEU", "Peugeot"), ("PLY", "Plymouth"),
    ("POL", "Polaris"), ("PON", "Pontiac"), ("POR", "Porsche"), ("RAD", "Radical"), ("REL", "Reliant"), ("REN", "Renault"),
    ("RIM", "Rimac"), ("RIV", "Rivian"), ("SAL", "Saleen"), ("SHE", "Shelby"), ("SUB", "Subaru"), ("TOY", "Toyota"),
    ("ULT", "Ultima"), ("VIP", "SRT"), ("VOL", "Volvo"), ("VW", "Volkswagen"), ("WUL", "Wuling"), ("ZEN", "Zenvo"),
];

/// "ExigeWTA" becomes "Exige WTA"
fn spaced(word: &str) -> String {
    let letters: Vec<char> = word.chars().collect();
    let mut out = String::new();
    for (i, c) in letters.iter().enumerate() {
        let before = i.checked_sub(1).map(|b| letters[b]);
        let starts = before.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            || before.is_some_and(|b| b.is_ascii_uppercase()) && letters.get(i + 1).is_some_and(char::is_ascii_lowercase);
        if c.is_ascii_uppercase() && starts {
            out.push(' ');
        }
        out.push(*c);
    }
    out
}

/// The name in the game, or one made from the file name for cars that are not known
pub fn friendly(media: &str) -> String {
    if let Some(entry) = list().get(&media.to_lowercase()) {
        return entry.name.into();
    }
    let mut parts: Vec<&str> = media.split('_').collect();
    if parts.len() > 1 && parts.last().is_some_and(|p| (1..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit())) {
        parts.pop();
    }
    let make = MAKES.iter().find(|m| m.0 == parts[0]).map_or(parts[0], |m| m.1);
    std::iter::once(make.to_owned()).chain(parts[1..].iter().map(|p| spaced(p))).collect::<Vec<_>>().join(" ")
}

/// Name and year of a car by its number, where only that is known
pub fn by_number(id: i64) -> Option<(&'static str, Option<i64>)> {
    static LIST: OnceLock<HashMap<i64, &'static Entry>> = OnceLock::new();
    let entry = LIST.get_or_init(|| list().values().filter(|e| !e.opening).map(|e| (e.id, e)).collect()).get(&id)?;
    Some((entry.name, entry.year))
}

/// The year the game shows, where the database has another one
pub fn year(id: i64, media: &str, stored: i64) -> i64 {
    list().get(&media.to_lowercase()).filter(|e| e.id == id).and_then(|e| e.year).unwrap_or(stored)
}

pub fn is_opening_drive(id: i64, media: &str) -> bool {
    list().get(&media.to_lowercase()).is_some_and(|e| e.id == id && e.opening)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_readable() {
        assert_eq!(friendly("AST_DB5Vantage_64"), "Aston Martin DB5");
        assert_eq!(friendly("LOT_MyExigeWTA_18"), "Lotus My Exige WTA");
        assert_eq!(friendly("XYZ"), "XYZ");
        assert_eq!(year(4221, "TOY_Scallop_26", 1), 2026);
        assert!(is_opening_drive(4260, "NIS_GTRNISMOID_24") && !is_opening_drive(1, "NIS_GTRNISMOID_24"));
    }
}
