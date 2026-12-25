//! BXML: Forza's binary form of XML, often stored with the extension .xml.

use crate::{Error, Result, err, reader::Reader, xml::Node};
use std::collections::HashMap;

const MAGIC: &[u8; 4] = b"BXML";
const MAX_DEPTH: usize = 256;

pub fn is_bxml(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// Opens BXML or normal XML; the flag tells which it was.
pub fn open(data: &[u8]) -> Result<(Node, bool)> {
    if is_bxml(data) {
        return Ok((parse(data)?, true));
    }
    Ok((crate::xml::parse(&crate::xml::decode_text(data)?)?, false))
}

pub fn parse(data: &[u8]) -> Result<Node> {
    let mut r = Reader::new(data);
    if r.bytes(4)? != MAGIC {
        return err("Not a BXML file");
    }
    let version = r.u8()?;
    if version > 2 {
        return err(format!("BXML version {version} is not supported, 2 is the highest"));
    }
    let count = r.count(2)?;
    r.skip(4)?; // size of the string table
    let mut strings = Vec::with_capacity(count);
    for _ in 0..count {
        let len = r.u16()? as usize;
        strings.push(String::from_utf8_lossy(r.bytes(len)?).into_owned());
    }
    if r.u8()? == 0 {
        return err("The BXML file has no root element");
    }
    let mut left = data.len(); // every node takes at least one byte
    read_node(&mut r, &strings, 0, &mut left)
}

fn read_node(r: &mut Reader, strings: &[String], depth: usize, left: &mut usize) -> Result<Node> {
    if depth > MAX_DEPTH || *left == 0 {
        return err("The BXML file is nested too deeply");
    }
    *left -= 1;
    let string = |r: &mut Reader| -> Result<String> {
        let index = match strings.len() {
            0..=0xFF => r.u8()? as usize,
            0x100..=0xFFFF => r.u16()? as usize,
            _ => r.u32()? as usize,
        };
        strings.get(index).cloned().ok_or_else(|| Error(format!("String {index} does not exist")))
    };
    let flags = r.u8()?;
    let mut node = Node { name: string(r)?, ..Default::default() };
    if flags & 2 != 0 {
        for _ in 0..r.u8()? {
            node.attributes.push((string(r)?, string(r)?));
        }
    }
    if flags & 4 != 0 {
        for _ in 0..r.u16()? {
            node.children.push(read_node(r, strings, depth + 1, left)?);
        }
    }
    Ok(node)
}

/// Comments and text cannot be stored in BXML and are left out, as in the Windows version.
pub fn write(root: &Node) -> Result<Vec<u8>> {
    let mut strings: Vec<&str> = Vec::new();
    root.walk(&mut |node| {
        if node.name != crate::xml::COMMENT {
            strings.push(&node.name);
            strings.extend(node.attributes.iter().flat_map(|(n, v)| [n.as_str(), v.as_str()]));
        }
    });
    // The game's tools sort by UTF-16 code units.
    strings.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    strings.dedup();
    let index: HashMap<&str, usize> = strings.iter().enumerate().map(|(i, s)| (*s, i)).collect();

    let mut table = Vec::new();
    for s in &strings {
        let len = i16::try_from(s.len()).map_err(|_| Error("A text is too long for BXML (32767 bytes)".into()))?;
        table.extend(len.to_le_bytes());
        table.extend(s.as_bytes());
    }
    let mut out = MAGIC.to_vec();
    out.push(2);
    out.extend((strings.len() as u32).to_le_bytes());
    out.extend((table.len() as u32).to_le_bytes());
    out.extend(table);
    out.push(1);
    write_node(root, &index, &mut out)?;
    Ok(out)
}

fn write_node(node: &Node, index: &HashMap<&str, usize>, out: &mut Vec<u8>) -> Result<()> {
    let put = |out: &mut Vec<u8>, text: &str| {
        let i = index[text] as u32;
        let width = match index.len() {
            0..=0xFF => 1,
            0x100..=0xFFFF => 2,
            _ => 4,
        };
        out.extend(&i.to_le_bytes()[..width]);
    };
    let children = node.elements().count();
    let has = |some: bool, bit: u8| if some { bit } else { 0 };
    out.push(1 | has(!node.attributes.is_empty(), 2) | has(children > 0, 4));
    put(out, &node.name);
    if !node.attributes.is_empty() {
        let count = u8::try_from(node.attributes.len());
        out.push(count.map_err(|_| Error(format!("<{}> has more than 255 attributes", node.name)))?);
        for (name, value) in &node.attributes {
            put(out, name);
            put(out, value);
        }
    }
    if children > 0 {
        let count = u16::try_from(children);
        let count = count.map_err(|_| Error(format!("<{}> has more than 65535 children", node.name)))?;
        out.extend(count.to_le_bytes());
        for child in node.elements() {
            write_node(child, index, out)?;
        }
    }
    Ok(())
}
