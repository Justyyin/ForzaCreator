//! Files of GTA V as FiveM uses them: models (YFT, YDR, YDD), textures (YTD), data files (META) and archives without
//! encryption. Locked files stay locked; nothing here opens the archives of the game itself.

pub mod auto;
pub mod fivem;
pub mod meta;
pub mod model;
pub mod rpf;
pub mod rsc;
pub mod textures;

/// The hash the game gives names
pub fn joaat(name: &str) -> u32 {
    let mut h = 0u32;
    for b in name.bytes().map(|b| b.to_ascii_lowercase()) {
        h = h.wrapping_add(u32::from(b));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}
