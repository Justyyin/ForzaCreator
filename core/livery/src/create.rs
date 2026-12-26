//! New liveries without one of the game as a template, and the file "header" next to them.

use crate::{Project, Result, car::{Livery, SECTIONS, Shared, boundary}, err, paint};
use std::sync::Arc;

#[derive(Debug)]
pub struct Game {
    pub code: &'static str,
    /// Version of the file "header"
    pub header: u32,
    /// Version of the artwork
    pub livery: u32,
    /// Records of paint; FH6 has a table instead
    paints: usize,
}

pub const GAMES: [Game; 8] = [
    Game { code: "FH6", header: 7, livery: 19, paints: 0 },
    Game { code: "FH5", header: 6, livery: 18, paints: 34 },
    Game { code: "FH4", header: 4, livery: 17, paints: 34 },
    Game { code: "FM7", header: 2, livery: 7, paints: 30 },
    Game { code: "FH3", header: 1, livery: 6, paints: 30 },
    Game { code: "FM6", header: 0, livery: 5, paints: 30 },
    Game { code: "FH2", header: 0, livery: 5, paints: 20 },
    Game { code: "FM5", header: 0, livery: 2, paints: 20 },
];

pub fn game(code: &str) -> Option<&'static Game> {
    GAMES.iter().find(|g| g.code == code)
}

/// An empty livery in the paint of the factory. `car` is the number the game gives the car.
pub fn livery(game: &Game, car: u32, creator: [u8; 8]) -> Result<Project> {
    if car == 0 || car > 99_999 {
        return err("Enter the number of the car");
    }
    let new = game.code == "FH6";
    let early = game.livery <= 7;
    let tagged = game.livery != 2;
    let sides = if new { SECTIONS.len() } else { 6 };
    let mut raw = b"vlrc".to_vec();
    for v in [if new { 2 } else { 1 }, 0, 0, car, 0] {
        raw.extend(v.to_le_bytes());
    }
    raw.extend(vec![0; if new { 2 } else { 1 }]);
    raw.extend(b"yrvl");
    raw.extend(game.livery.to_le_bytes());
    raw.extend(creator);
    if !early {
        raw.extend([1, 0, 0, 0, 0]);
    } else if tagged {
        raw.extend(if game.livery >= 6 { &[1u8, 0, 0, 0, 0][..] } else { &[0; 4] });
    }
    let mut artwork = b"gyvl".to_vec();
    artwork.extend([0; 8]);
    artwork.extend(1f32.to_le_bytes());
    artwork.extend([0; 5]);
    for side in 0..sides {
        if side > 0 {
            boundary(&mut artwork, if early || game.code == "FH5" { 0.0 } else { crate::car::EMPTY_ANGLES[side] });
        }
        artwork.extend([0; 6]);
    }
    raw.extend((artwork.len() as u32).to_le_bytes());
    raw.extend(artwork);
    let tag = |raw: &mut Vec<u8>| if tagged { raw.extend(b"yrvl") };
    tag(&mut raw);
    raw.extend(vec![0; if new { 12 } else { 7 } * 4]);
    if new {
        paint::new_table(&mut raw);
    } else {
        tag(&mut raw);
        paint::new_block(&mut raw, game.paints);
    }
    tag(&mut raw);
    if new || game.code == "FH5" {
        raw.extend([0; 4]);
    }
    let livery = Livery::parse(raw, None)?;
    Ok(Project { pictures: Default::default(), name: "New livery".into(), root: livery.root(), paint: livery.paint(), livery: Some(Shared(Arc::new(livery))), ..Project::default() })
}

pub struct Header<'a> {
    pub name: &'a str,
    pub layers: u32,
    /// Number of the car, or none for a vinyl group
    pub car: Option<u32>,
    pub creator: [u8; 8],
    /// Year, month, day, hour, minute, second
    pub date: [u16; 6],
    /// New random number
    pub id: [u8; 16],
}

/// The file "header" of a new draft as the game writes it into its saves
pub fn header(game: &Game, h: &Header) -> Vec<u8> {
    let units: Vec<u16> = h.name.encode_utf16().take(64).collect();
    let mut out = game.header.to_le_bytes().to_vec();
    out.extend((units.len() as u32).to_le_bytes());
    units.iter().for_each(|u| out.extend(u.to_le_bytes()));
    out.extend([0; 4]); // no description: a draft
    out.extend(h.date[0].to_le_bytes());
    out.extend([h.date[1] as u8, 0]);
    // Day of the week, day, hour, minute, second and thousandths
    let [year, month, day, hour, minute, second] = h.date;
    let (y, m) = if month < 3 { (i32::from(year) - 1, month + 12) } else { (i32::from(year), month) };
    let week = (i32::from(day) + 13 * (i32::from(m) + 1) / 5 + y + y / 4 - y / 100 + y / 400 + 6).rem_euclid(7);
    for v in [week as u16, day, hour, minute, second, 0] {
        out.extend(v.to_le_bytes());
    }
    let kind: u32 = if h.car.is_some() && game.code != "FH6" { 3 } else { 2 };
    out.extend(kind.to_le_bytes());
    out.extend(h.creator);
    out.extend([0; 4]); // name of the creator
    let livery = h.car.is_some();
    let car = h.car.unwrap_or(0).to_le_bytes();
    let count = h.layers.to_le_bytes();
    if game.header <= 1 {
        out.extend([0; 12]);
        out.extend([0xFF; 4]);
        out.extend(vec![1; game.header as usize]);
        out.extend(count);
        if livery {
            out.extend(car);
        }
        out.extend(if game.header == 0 { [0xFF; 8] } else { h.id[..8].try_into().expect("eight bytes") });
        if livery && matches!(game.code, "FM5" | "FH2" | "FH3") {
            out.extend([0; 2]);
            out.extend(car);
            out.extend([0xFF; 8]);
        }
        return out;
    }
    let mut section = [0; 28];
    section[0] = u8::from(game.code == "FH5" && !livery);
    out.extend(section);
    out.extend(match game.header { 2 => &[1u8][..], 7 => &[1, 2, 0, 0, 0, 0, 0, 0, 0], _ => &[1, 2, 0, 0, 0] });
    out.extend(count);
    if livery || game.header == 7 {
        out.extend(car);
    }
    out.extend(h.id);
    match (game.code, livery) {
        ("FM7", _) => {
            out.extend(vec![0; if livery { 7 } else { 11 }]);
            out.push(1);
            out.extend(count);
            if livery {
                out.extend(car);
            }
            out.extend([0; 16]);
        }
        ("FH4", true) => out.extend([0; 18]),
        ("FH4", false) => {
            out.extend([0; 2]);
            out.extend(count);
            out.extend([0; 16]);
        }
        ("FH5", true) => out.extend(vec![0; if h.layers == 0 { 16 } else { 14 }]),
        _ => {}
    }
    out
}
