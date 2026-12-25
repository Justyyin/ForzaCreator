//! Recognises files by content, including the encrypted ones straight from the game folder.

use crate::bundle::Bundle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Empty,
    Zip,
    Bundle,
    Dds,
    Xml,
    MaybeEncrypted,
    Unknown,
}

const PROBE: usize = 4096;

pub fn inspect(data: &[u8]) -> Kind {
    let head = &data[..data.len().min(PROBE)];
    if head.is_empty() {
        return Kind::Empty;
    }
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        return Kind::Zip;
    }
    if Bundle::is_bundle(head) {
        return Kind::Bundle;
    }
    if head.starts_with(b"DDS ") {
        return Kind::Dds;
    }
    if head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head).starts_with(b"<") {
        return Kind::Xml;
    }

    // TransformIT envelope: u32 size, 16 bytes IV, u32 padding, then encrypted blocks.
    let entropy = entropy(head);
    if head.len() >= 20 {
        let size = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if size > 0 && size < data.len() && (20..=0x10_0000).contains(&(data.len() - size)) && entropy > 7.2 {
            return Kind::MaybeEncrypted;
        }
    }
    if entropy > 7.9 && data.len() > 64 { Kind::MaybeEncrypted } else { Kind::Unknown }
}

/// Shannon entropy in bits per byte. Encrypted data is close to 8.
fn entropy(data: &[u8]) -> f64 {
    let mut histogram = [0u32; 256];
    for &b in data {
        histogram[b as usize] += 1;
    }
    let len = data.len() as f64;
    histogram
        .iter()
        .filter(|&&n| n > 0)
        .map(|&n| {
            let p = n as f64 / len;
            -p * p.log2()
        })
        .sum()
}
