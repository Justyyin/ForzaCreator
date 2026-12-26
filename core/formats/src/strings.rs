//! String tables (.str): the texts and names shown in the game.

use crate::{Error, Result, err, reader::Reader};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    pub hash: u32,
    pub key: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringTable {
    /// 0x0400 stores UTF-16, 0x0800 UTF-8.
    pub version: u16,
    pub name: String,
    pub entries: Vec<Entry>,
    /// Some games leave the twelve bytes of its head out of the size of a section.
    pub short_size: bool,
}

/// Hash of a key or table name: XOR and rotate by 7 for every character.
pub fn hash(text: &str) -> u32 {
    text.encode_utf16().fold(u32::MAX, |h, c| (h ^ c as u32).rotate_left(7))
}

impl StringTable {
    pub fn new(name: &str) -> Self {
        Self { version: 0x0400, name: name.into(), entries: Vec::new(), short_size: false }
    }

    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data);
        let short_size = has_short_size(data);
        match r.u16()? {
            version @ 0x0400 => {
                let name = fixed_name(r.bytes(128)?, 127);
                let sections = r.u16()?;
                r.skip(8)?; // section offsets
                let texts = section_utf16(&mut r)?;
                let keys = if sections >= 2 && r.remaining() > 0 { section_utf16(&mut r)? } else { Vec::new() };
                Ok(Self { version, name, entries: merge(texts, keys), short_size })
            }
            version @ 0x0800 => {
                let name = fixed_name(r.bytes(0x7E)?, 0x7D);
                r.skip(2)?;
                let count = r.u16()?;
                let mut offsets = Vec::new();
                for _ in 0..count {
                    offsets.push(r.u32()? as usize);
                }
                let mut tables = Vec::new();
                for offset in offsets.into_iter().take(2) {
                    tables.push(section_utf8(data, offset)?);
                }
                let mut tables = tables.into_iter();
                let texts = tables.next().unwrap_or_default();
                Ok(Self { version, name, entries: merge(texts, tables.next().unwrap_or_default()), short_size })
            }
            other => err(format!("Unsupported .str version 0x{other:04X}; expected 0x0400 or 0x0800")),
        }
    }

    pub fn write(&self) -> Vec<u8> {
        let utf8 = self.version == 0x0800;
        let with_keys = self.entries.iter().any(|e| !e.key.is_empty());
        let section = |text: fn(&Entry) -> &str| {
            let (mut symbols, mut data) = (Vec::new(), Vec::new());
            for entry in &self.entries {
                symbols.extend(entry.hash.to_le_bytes());
                symbols.extend((data.len() as u32).to_le_bytes());
                if utf8 {
                    data.extend(text(entry).as_bytes());
                    data.push(0);
                } else {
                    data.extend(text(entry).encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
                }
            }
            let mut out = Vec::with_capacity(12 + symbols.len() + data.len());
            let head = if self.short_size { 0 } else { 12 };
            out.extend((head + symbols.len() as u32 + data.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((self.entries.len() as u32).to_le_bytes());
            out.extend(symbols);
            out.extend(data);
            out
        };
        let texts = section(|e| &e.text);
        let keys = with_keys.then(|| section(|e| &e.key));
        let sections = 1 + u16::from(with_keys);

        let mut out = self.version.to_le_bytes().to_vec();
        let field = if utf8 { 0x7E } else { 128 };
        let ascii = self.name.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).take(field - 1);
        out.extend(ascii);
        out.resize(2 + field, 0);
        if utf8 {
            out.extend([0; 2]);
            out.extend(sections.to_le_bytes());
            let start = out.len() as u32 + 4 * sections as u32;
            out.extend(start.to_le_bytes());
            if with_keys {
                out.extend((start + texts.len() as u32).to_le_bytes());
            }
        } else {
            out.extend(sections.to_le_bytes());
            let start = 140u32;
            out.extend(start.to_le_bytes());
            out.extend(if with_keys { start + texts.len() as u32 } else { 0 }.to_le_bytes());
        }
        out.extend(texts);
        out.extend(keys.into_iter().flatten());
        out
    }

    /// Sets texts by their keys and adds those that are missing at the end.
    pub fn put<'a>(&mut self, texts: impl IntoIterator<Item = (&'a String, &'a String)>) {
        for (key, text) in texts {
            let hash = hash(key);
            match self.entries.iter_mut().find(|e| e.hash == hash) {
                Some(entry) => entry.text.clone_from(text),
                None => self.entries.push(Entry { hash, key: key.clone(), text: text.clone() }),
            }
        }
    }

    pub fn to_csv(&self) -> String {
        let quote = |s: &str| s.replace('"', "\"\"");
        let mut out = String::from("HashId,HashIdHex,KeyName,Content\r\n");
        for e in &self.entries {
            out += &format!("{},\"0x{:08X}\",\"{}\",\"{}\"\r\n", e.hash, e.hash, quote(&e.key), quote(&e.text));
        }
        out
    }
}

fn has_short_size(data: &[u8]) -> bool {
    let read = || -> Result<bool> {
        let start = Reader::at(data, 132).u32()? as usize;
        if start > data.len() {
            return Ok(false);
        }
        let mut r = Reader::at(data, start);
        let (size, texts, count) = (r.u32()?, r.u32()?, r.u32()?);
        Ok(u64::from(size) == u64::from(texts) + u64::from(count) * 8)
    };
    data.len() > 136 && read().unwrap_or(false)
}

fn fixed_name(bytes: &[u8], max: usize) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(max).min(max);
    bytes[..end].iter().map(|&b| if b.is_ascii() { b as char } else { '?' }).collect()
}

fn section_utf16(r: &mut Reader) -> Result<Vec<(u32, String)>> {
    r.skip(4)?; // size
    let size = r.u32()? as usize;
    let count = r.count(8)?;
    let mut symbols = Vec::with_capacity(count);
    for _ in 0..count {
        symbols.push((r.u32()?, r.u32()? as usize));
    }
    let data = r.bytes(size)?;
    let mut out = Vec::with_capacity(count);
    for (hash, offset) in symbols {
        let text = data.get(offset..).ok_or(Error("A text lies outside of the table".into()))?;
        let units = text.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|&u| u != 0);
        out.push((hash, String::from_utf16_lossy(&units.collect::<Vec<_>>())));
    }
    Ok(out)
}

fn section_utf8(data: &[u8], offset: usize) -> Result<Vec<(u32, String)>> {
    if offset > data.len() {
        return err("A table lies outside of the file");
    }
    let mut r = Reader::at(data, offset);
    r.skip(8)?; // sizes
    let count = r.count(8)?;
    let mut symbols = Vec::with_capacity(count);
    for _ in 0..count {
        symbols.push((r.u32()?, r.u32()? as usize));
    }
    let texts = &data[r.pos()..];
    let mut out = Vec::with_capacity(count);
    for (hash, offset) in symbols {
        let text = texts.get(offset..).ok_or(Error("A text lies outside of the table".into()))?;
        let end = text.iter().position(|&b| b == 0).ok_or(Error("A text is not terminated".into()))?;
        out.push((hash, String::from_utf8_lossy(&text[..end]).into_owned()));
    }
    Ok(out)
}

/// Joins texts and keys by hash. As in the original, the last text wins when a hash repeats.
fn merge(texts: Vec<(u32, String)>, keys: Vec<(u32, String)>) -> Vec<Entry> {
    let mut keys: HashMap<u32, String> = keys.into_iter().collect();
    let mut index: HashMap<u32, usize> = HashMap::new();
    let mut entries: Vec<Entry> = Vec::with_capacity(texts.len());
    for (hash, text) in texts {
        match index.get(&hash) {
            Some(&i) => entries[i].text = text,
            None => {
                index.insert(hash, entries.len());
                entries.push(Entry { hash, key: keys.remove(&hash).unwrap_or_default(), text });
            }
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_new_texts_are_kept() {
        for (version, short_size) in [(0x0400, false), (0x0800, true), (0x0400, true)] {
            let mut table = StringTable { version, short_size, ..StringTable::new("Upgrades") };
            let add = |t: &mut StringTable, k: &str, v: &str| t.put([(&k.to_owned(), &v.to_owned())]);
            add(&mut table, "A", "Straße");
            add(&mut table, "B", "two");
            add(&mut table, "A", "one");
            let back = StringTable::parse(&table.write()).unwrap();
            assert_eq!((back.entries.len(), back.entries[0].text.as_str()), (2, "one"));
            assert_eq!(back, table);
        }
    }
}
