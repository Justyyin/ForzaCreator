//! Paint of a livery: colors and finishes of body, wheels, windows and so on.

use crate::Project;
use serde_json::{Value, json};

/// Marks a color that is not one of the factory's
const OWN: u32 = u32::MAX;
const GLASS: u64 = 0x9582_FD1B_A2FF_F9A4;
const BODY: u64 = 0xF7DB_E8A7_C839_A675;
const RIMS: u64 = 0xDCE6_592B_FA0D_FA78;

/// Materials in the order of the games before FH6; the second one is the livery itself.
const SLOTS: [u64; 16] = [
    BODY, 0, 0x6AC1_E9D8_7FE5_D953, 0x1E5F_F0F5_0C74_1122, 0xCD48_1102_53EE_319A, 0xA549_5E0A_43DF_55B9, RIMS, GLASS,
    0x48E5_B276_1192_2B17, 0x4FD9_5FB5_F29A_1C11, 0x115F_3B8D_0531_FAE2, 0x0650_6BFF_10D8_BBBA, 0x496F_92FA_5A6A_AA57,
    0x78D4_34B9_676B_AFE1, 0x23E6_ED8F_EF16_F8E0, 0x9A88_3D63_6B6F_3798,
];

/// What the page offers, with the materials that change together
pub const PARTS: [(&str, &[u64]); 7] = [
    (
        "Body",
        &[
            BODY, 0x48E5_B276_1192_2B17, 0x496F_92FA_5A6A_AA57, 0xE3AE_F60D_5E23_4B88, 0xE3AE_F90D_5E23_50A1, 0xBF98_CB3A_A933_37A4,
            0xBF98_CE3A_A933_3CBD, 0xBF98_CD3A_A933_3B0A, 0xBF98_C83A_A933_328B, 0xBF98_C73A_A933_30D8, 0xBF98_CA3A_A933_35F1,
            0xBF98_C93A_A933_343E, 0xBF98_C43A_A933_2BBF, 0xBF98_C33A_A933_2A0C, 0x471A_5FA4_8162_5396,
        ],
    ),
    ("Hood", &[0x6AC1_E9D8_7FE5_D953, 0x4FD9_5FB5_F29A_1C11, 0x78D4_34B9_676B_AFE1]),
    ("Mirrors", &[0x1E5F_F0F5_0C74_1122, 0x115F_3B8D_0531_FAE2, 0x23E6_ED8F_EF16_F8E0]),
    (
        "Wing",
        &[
            0xCD48_1102_53EE_319A, 0x0650_6BFF_10D8_BBBA, 0x9A88_3D63_6B6F_3798, 0xBCEA_13C2_8AA2_6965, 0x6E38_1097_2EA4_DBF4,
            0xB0C1_63FF_8ADE_48FD,
        ],
    ),
    (
        "Rims",
        &[
            RIMS, 0x6963_CFB9_E5C0_4BBE, 0x6963_D0B9_E5C0_4D71, 0xA11B_BB56_6844_0C18, 0xC3F4_EEFF_7A11_DBCD, 0xE20A_AE21_D705_36F7,
            0xE20A_AF21_D705_38AA, 0xB892_5E45_0764_DE78, 0x15ED_B686_9EFC_7F22, 0x2407_D33B_E191_E83D, 0x564D_F80B_F320_D318,
            0x818B_B1EF_6C70_4F11, 0x6613_B1E8_FA7A_E743, 0x3A3C_BDA8_CF17_E711, 0xC338_EA21_477F_D950, 0x0F15_80E7_14EA_9063,
            0x874E_9585_EAB6_EF64,
        ],
    ),
    ("Brake calipers", &[0xA549_5E0A_43DF_55B9]),
    ("Windows", &[GLASS]),
];
/// Sides of the livery in the paint table of FH6
const PANELS: [u64; 11] = [
    0x4FF3_746D_9B05_5F1D, 0xE00E_033E_6A20_B977, 0xE00E_023E_6A20_B7C4, 0xE00E_053E_6A20_BCDD, 0xE00E_043E_6A20_BB2A, 0xE00D_FF3E_6A20_B2AB,
    0xE00D_FE3E_6A20_B0F8, 0xE00E_013E_6A20_B611, 0xE00E_003E_6A20_B45E, 0xE00D_FB3E_6A20_ABDF, 0xE00D_FA3E_6A20_AA2C,
];

/// Finishes all games know, by the names of their materials
pub const FINISHES: [(u32, &str); 45] = [
    (1, "Normal"), (2, "Semi gloss"), (3, "Matte"), (4, "Metallic"), (6, "Carbon fiber, matte"), (7, "Carbon fiber, polished"),
    (8, "Kevlar, matte"), (9, "Kevlar, polished"), (12, "Chrome"), (13, "Gold"), (14, "Aluminum, brushed"), (16, "Aluminum, polished"),
    (17, "Aluminum, semi gloss"), (20, "Camo desert, matte"), (21, "Camo desert, polished"), (22, "Camo snow, matte"), (23, "Camo snow, polished"),
    (24, "Camo woodland, matte"), (25, "Camo woodland, polished"), (26, "Brass, brushed"), (27, "Brass, polished"), (28, "Brass, semi gloss"),
    (31, "Copper, brushed"), (32, "Copper, polished"), (33, "Copper, semi gloss"), (36, "Digital camo desert, matte"),
    (37, "Digital camo desert, polished"), (38, "Digital camo snow, matte"), (39, "Digital camo snow, polished"), (40, "Digital camo woodland, matte"),
    (41, "Digital camo woodland, polished"), (42, "Spy shot, swirl"), (43, "Spy shot, triangles"), (44, "Steel, brushed"), (46, "Steel, polished"),
    (47, "Steel, semi gloss"), (50, "Two tone, matte"), (51, "Two tone, polished"), (52, "Two tone, semi gloss"), (53, "Wood, dark"),
    (56, "Wood, light"), (59, "Wood, medium"), (64, "Zinc"), (66, "Damascus"), (68, "Galvanized"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    pub hash: u64,
    /// Main and second color; without one the factory's is used
    pub colors: [Option<[u8; 3]>; 2],
    pub finish: u32,
    selector: u32,
}

impl Material {
    pub(crate) fn entry(&self) -> Value {
        let color = |c: Option<[u8; 3]>| {
            let [r, g, b] = c.unwrap_or_default();
            json!({"enabled": c.is_some(), "bgra": [b, g, r, if c.is_some() { 255 } else { 0 }]})
        };
        json!({
            "material_hash": format!("{:016x}", self.hash), "primary": color(self.colors[0]), "secondary": color(self.colors[1]),
            "manufacturer_selector": self.selector, "finish": self.finish,
        })
    }
    pub(crate) fn change(&mut self, saved: &Value) {
        let color = |v: &Value| {
            let c = |i: usize| v["bgra"][i].as_u64().unwrap_or(0).min(255) as u8;
            (v["enabled"] == true).then(|| [c(2), c(1), c(0)])
        };
        self.colors = [color(&saved["primary"]), color(&saved["secondary"])];
        let number = |v: &Value, old: u32| v.as_u64().and_then(|v| u32::try_from(v).ok()).unwrap_or(old);
        self.selector = number(&saved["manufacturer_selector"], self.selector);
        self.finish = number(&saved["finish"], self.finish);
    }
}

/// Where a material stands in the file
#[derive(Debug, Clone, Copy)]
struct Place {
    at: usize,
    /// Starts with its number, as in FH6
    named: bool,
}

const NAMED: usize = 27;
const RECORD: usize = 40;

fn u32_at(raw: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?))
}

/// The block of the games before FH6: its start and number of records
fn block(raw: &[u8], artwork_end: usize) -> Option<(usize, usize)> {
    let tagged = raw.get(artwork_end..artwork_end + 4)? == b"yrvl";
    let start = artwork_end + if tagged { 36 } else { 28 };
    [20, 30, 34].into_iter().map(|n| (start, n)).find(|&(start, n)| {
        let end = start + 3 + n * RECORD;
        let closed = if tagged { raw.get(end..end + 4) == Some(b"yrvl") } else { end == raw.len() };
        closed && raw[start] <= 1 && (0..n).all(|i| raw[start + 1 + i * RECORD..][..2] == [1, 1])
    })
}

fn places(raw: &[u8], artwork_end: usize) -> Vec<(u64, Place)> {
    if let Some((start, count)) = block(raw, artwork_end) {
        let used = SLOTS.iter().enumerate().take(count).filter(|(_, hash)| **hash != 0);
        return used.map(|(i, hash)| (*hash, Place { at: start + 1 + i * RECORD, named: false })).collect();
    }
    let find = |from: usize| raw.get(from..)?.windows(4).position(|w| w == b"yrvl").map(|i| i + from);
    let Some(start) = find(artwork_end + 4).map(|t| t + 4) else { return Vec::new() };
    let head = raw.get(start..start + 10).filter(|h| h[0] <= 1 && h[1] == 2);
    let count = head.map_or(0, |h| usize::from(u16::from_le_bytes([h[2], h[3]])));
    if count > 256 || start + 10 + count * NAMED > raw.len() {
        return Vec::new();
    }
    (0..count)
        .map(|i| start + 10 + i * NAMED)
        .map(|at| (u64::from_le_bytes(raw[at..at + 8].try_into().expect("eight bytes")), Place { at, named: true }))
        .filter(|(hash, _)| !PANELS.contains(hash))
        .collect()
}

impl Place {
    /// First color, second color, number of the factory paint, finish
    fn fields(self) -> [usize; 4] {
        let [a, b, c, d] = if self.named { [9, 14, 19, 23] } else { [2, 7, 27, 31] };
        [self.at + a, self.at + b, self.at + c, self.at + d]
    }
}

pub(crate) fn read(raw: &[u8], artwork_end: usize) -> Vec<Material> {
    let color = |at: usize| (raw[at] != 0).then(|| [raw[at + 3], raw[at + 2], raw[at + 1]]);
    places(raw, artwork_end)
        .into_iter()
        .map(|(hash, place)| {
            let [first, second, selector, finish] = place.fields();
            let number = |at| u32_at(raw, at).unwrap_or(0);
            Material { hash, colors: [color(first), color(second)], selector: number(selector), finish: number(finish) }
        })
        .collect()
}

/// Puts changed materials into the file.
pub(crate) fn write(raw: &mut [u8], artwork_end: usize, materials: &[Material]) {
    let old = read(raw, artwork_end);
    let positions = block(raw, artwork_end);
    for ((hash, place), old) in places(raw, artwork_end).into_iter().zip(old) {
        let Some(new) = materials.iter().find(|m| m.hash == hash).filter(|m| **m != old) else { continue };
        let [first, second, selector, finish] = place.fields();
        // The rims appear a second time at the end of the list.
        let copies = positions.filter(|(_, n)| hash == RIMS && *n == 34).map_or(0..0, |_| 30..34);
        let offsets: Vec<usize> = std::iter::once(0).chain(copies.map(|slot| (slot - 6) * RECORD)).collect();
        for offset in offsets {
            for (at, color) in [(first, new.colors[0]), (second, new.colors[1])] {
                raw[at + offset] = u8::from(color.is_some());
                if let Some([r, g, b]) = color {
                    raw[at + offset + 1..at + offset + 5].copy_from_slice(&[b, g, r, 255]);
                }
            }
            raw[selector + offset..selector + offset + 4].copy_from_slice(&new.selector.to_le_bytes());
            raw[finish + offset..finish + offset + 4].copy_from_slice(&new.finish.to_le_bytes());
        }
        if let Some((start, count)) = positions.filter(|_| hash == BODY && new.selector == OWN) {
            // The stripes of a factory paint do not belong on an own color.
            raw[start + 2 + count * RECORD] = 1;
        }
    }
}

impl Project {
    /// The material shown for a part, see [`PARTS`]
    pub fn paint(&self, part: usize) -> Option<&Material> {
        let own = |m: &&Material| PARTS[part].1.contains(&m.hash);
        self.paint.iter().filter(own).find(|m| m.colors[0].is_some()).or_else(|| self.paint.iter().find(own))
    }

    pub fn set_paint(&mut self, part: usize, colors: [Option<[u8; 3]>; 2], finish: u32) {
        for material in self.paint.iter_mut().filter(|m| PARTS[part].1.contains(&m.hash)) {
            material.colors = colors;
            let own = colors.iter().any(Option::is_some);
            material.selector = if own { OWN } else { 0 };
            material.finish = if material.hash == GLASS { 0 } else if own { finish.max(1) } else { finish };
        }
    }
}

/// The table of a new FH6 livery, with the factory's paint
pub(crate) fn new_table(out: &mut Vec<u8>) {
    let materials: Vec<u64> = PARTS.iter().flat_map(|p| p.1).copied().collect();
    out.extend(b"yrvl");
    out.extend([0, 2]);
    out.extend(((materials.len() + PANELS.len()) as u16).to_le_bytes());
    out.extend([0; 6]);
    for (hash, selector) in materials.into_iter().map(|h| (h, 0)).chain(PANELS.map(|h| (h, OWN))) {
        out.extend(hash.to_le_bytes());
        out.push(2);
        out.extend([0; 10]);
        out.extend(selector.to_le_bytes());
        out.extend([0; 4]);
    }
    out.extend((PANELS.len() as u32).to_le_bytes());
    PANELS.iter().for_each(|h| out.extend(h.to_le_bytes()));
}

/// The block of a new livery for the games before FH6
pub(crate) fn new_block(out: &mut Vec<u8>, count: usize) {
    out.push(0);
    for slot in 0..count {
        let mut record = [0u8; RECORD];
        record[..2].fill(1);
        if matches!(slot, 5..=7) || slot >= 12 {
            record[27..31].fill(0xFF);
        }
        out.extend(record);
    }
    out.extend([0, 1]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{car, create};

    #[test]
    fn paint_is_changed_and_nothing_else() {
        for game in &create::GAMES {
            let mut project = create::livery(game, 2345, [7; 8]).unwrap();
            let source = project.livery.clone().unwrap().0;
            assert_eq!((source.car, source.game(), project.paint.is_empty()), (2345, if game.code == "FM6" { "FM6" } else { game.code }, false), "{}", game.code);
            assert_eq!(car::open(&source.write(&project).unwrap(), None).unwrap().livery.unwrap().0.raw, source.raw);
            project.set_paint(0, [Some([200, 10, 20]), None], 3);
            project.set_paint(4, [Some([1, 2, 3]), Some([4, 5, 6])], 0);
            project.set_paint(6, [Some([30, 30, 30]), None], 5);
            let again = car::open(&source.write(&project).unwrap(), None).unwrap();
            assert_eq!(again.paint, project.paint, "{}", game.code);
            let body = again.paint(0).unwrap();
            assert_eq!((body.colors[0], body.finish, body.selector), (Some([200, 10, 20]), 3, OWN));
            assert_eq!((again.paint(4).unwrap().finish, again.paint(6).unwrap().finish), (1, 0));
            assert_eq!(again.paint(5).unwrap().colors, [None; 2]);
            let new = &again.livery.unwrap().0;
            assert_eq!(new.raw.len(), source.raw.len());
            let saved = crate::project::read(&crate::project::write(&project).unwrap()).unwrap();
            assert_eq!(saved.paint, project.paint);
        }
    }
}
