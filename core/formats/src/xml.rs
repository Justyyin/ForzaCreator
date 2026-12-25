//! Small XML tree. It keeps unknown elements, attributes and comments, so editors never lose data.

use crate::{Error, Result, err};

/// Name of a node that holds a comment in its text.
pub const COMMENT: &str = "!--";
const MAX_DEPTH: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Node {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), ..Default::default() }
    }
    pub fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.attributes.push((name.into(), value.into()));
        self
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }
    /// Without regard to upper and lower case.
    pub fn attribute_any_case(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|a| a.0.eq_ignore_ascii_case(name)).map(|a| a.1.as_str())
    }
    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attributes.iter_mut().find(|a| a.0 == name) {
            Some(attribute) => attribute.1 = value,
            None => self.attributes.push((name.into(), value)),
        }
    }
    pub fn remove(&mut self, name: &str) {
        self.attributes.retain(|a| a.0 != name);
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    pub fn child_mut(&mut self, name: &str) -> Option<&mut Node> {
        self.children.iter_mut().find(|c| c.name == name)
    }
    /// The child element, added at the end when it is missing.
    pub fn child_or_new(&mut self, name: &str) -> &mut Node {
        let index = self.children.iter().position(|c| c.name == name).unwrap_or_else(|| {
            self.children.push(Node::new(name));
            self.children.len() - 1
        });
        &mut self.children[index]
    }
    /// Child elements without comments.
    pub fn elements(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter(|c| c.name != COMMENT)
    }

    /// A value that is stored as attribute or as child element.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.attribute(name).or_else(|| self.child(name).map(|c| c.text.trim()))
    }
    /// Changes a value where it is stored; new ones become attributes.
    pub fn set_value(&mut self, name: &str, value: impl Into<String>) {
        if self.attribute(name).is_none()
            && let Some(child) = self.child_mut(name)
        {
            child.text = value.into();
        } else {
            self.set(name, value);
        }
    }

    /// This node and everything below it.
    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Node)) {
        visit(self);
        self.children.iter().for_each(|c| c.walk(visit));
    }
    pub fn count(&self) -> usize {
        1 + self.elements().map(Node::count).sum::<usize>()
    }

    /// Text with a declaration line and the given indentation.
    pub fn to_document(&self, indent: &str) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        self.write(&mut out, indent, 0);
        out
    }
    pub fn to_text(&self, indent: &str) -> String {
        let mut out = String::new();
        self.write(&mut out, indent, 0);
        out
    }

    fn write(&self, out: &mut String, indent: &str, depth: usize) {
        out.extend(std::iter::repeat_n(indent, depth));
        if self.name == COMMENT {
            *out += "<!--";
            *out += &self.text;
            *out += "-->\n";
            return;
        }
        out.push('<');
        *out += &self.name;
        for (name, value) in &self.attributes {
            out.push(' ');
            *out += name;
            *out += "=\"";
            escape(value, true, out);
            out.push('"');
        }
        if self.children.is_empty() {
            if self.text.is_empty() {
                *out += " />\n";
            } else {
                out.push('>');
                escape(&self.text, false, out);
                *out += "</";
                *out += &self.name;
                *out += ">\n";
            }
            return;
        }
        *out += ">\n";
        if !self.text.trim().is_empty() {
            out.extend(std::iter::repeat_n(indent, depth + 1));
            escape(self.text.trim(), false, out);
            out.push('\n');
        }
        for child in &self.children {
            child.write(out, indent, depth + 1);
        }
        out.extend(std::iter::repeat_n(indent, depth));
        *out += "</";
        *out += &self.name;
        *out += ">\n";
    }
}

fn escape(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => *out += "&amp;",
            '<' => *out += "&lt;",
            '>' => *out += "&gt;",
            '"' if attribute => *out += "&quot;",
            '\n' if attribute => *out += "&#10;",
            '\r' => *out += "&#13;",
            '\t' if attribute => *out += "&#9;",
            c => out.push(c),
        }
    }
}

/// Bytes of a file: UTF-8, or UTF-16 with a byte order mark.
pub fn decode_text(bytes: &[u8]) -> Result<String> {
    let units = |b: &[u8], little: bool| -> Vec<u16> {
        let read = if little { u16::from_le_bytes } else { u16::from_be_bytes };
        b.as_chunks::<2>().0.iter().map(|p| read(*p)).collect()
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => Ok(String::from_utf8_lossy(rest).into_owned()),
        [0xFF, 0xFE, rest @ ..] => Ok(String::from_utf16_lossy(&units(rest, true))),
        [0xFE, 0xFF, rest @ ..] => Ok(String::from_utf16_lossy(&units(rest, false))),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => Ok(text.to_owned()),
            Err(_) if bytes.contains(&0) => err("This is not a text file"),
            Err(_) => Ok(bytes.iter().map(|&b| b as char).collect()),
        },
    }
}

pub fn parse(text: &str) -> Result<Node> {
    let mut p = Parser { text, at: 0 };
    let result = p.document();
    result.map_err(|e| {
        let line = text[..p.at.min(text.len())].matches('\n').count() + 1;
        Error(format!("{e} (line {line})"))
    })
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }
    fn space(&mut self) {
        self.at += self.rest().len() - self.rest().trim_start().len();
    }
    /// Text up to `end`, which is skipped.
    fn until(&mut self, end: &str) -> Result<&'a str> {
        let rest = self.rest();
        let Some(found) = rest.find(end) else {
            return err(format!("\"{end}\" is missing"));
        };
        self.at += found + end.len();
        Ok(&rest[..found])
    }

    fn document(&mut self) -> Result<Node> {
        let mut root = None;
        loop {
            self.space();
            let rest = self.rest();
            if rest.is_empty() {
                return root.ok_or(Error("The XML has no root element".into()));
            }
            if rest.starts_with("<!--") {
                self.until("-->")?;
            } else if rest.starts_with("<?") {
                self.until("?>")?;
            } else if rest.starts_with("<!") {
                self.until(">")?;
            } else if rest.starts_with('<') && root.is_none() {
                root = Some(self.element(0)?);
            } else {
                return err("Unexpected text outside of the root element");
            }
        }
    }

    fn name(&mut self) -> Result<String> {
        let rest = self.rest();
        let end = rest.find(|c: char| c.is_whitespace() || "=/><\"'".contains(c)).unwrap_or(rest.len());
        if end == 0 {
            return err("A name is missing");
        }
        self.at += end;
        Ok(rest[..end].to_owned())
    }

    fn element(&mut self, depth: usize) -> Result<Node> {
        if depth > MAX_DEPTH {
            return err("The XML is nested too deeply");
        }
        self.at += 1;
        let mut node = Node { name: self.name()?, ..Default::default() };
        loop {
            self.space();
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.at += 2;
                return Ok(node);
            }
            if rest.starts_with('>') {
                self.at += 1;
                break;
            }
            let name = self.name()?;
            self.space();
            if !self.rest().starts_with('=') {
                return err(format!("The attribute {name} has no value"));
            }
            self.at += 1;
            self.space();
            let quote = match self.rest().chars().next() {
                Some('"') => "\"",
                Some('\'') => "'",
                _ => return err(format!("The value of {name} is not in quotes")),
            };
            self.at += 1;
            // Forza files contain plain "<root>" in values, so < and > are accepted.
            let value = unescape(self.until(quote)?);
            if node.attribute(&name).is_some() {
                return err(format!("The attribute {name} appears twice"));
            }
            node.attributes.push((name, value));
        }
        loop {
            let rest = self.rest();
            let Some(next) = rest.find('<') else {
                return err(format!("<{}> is not closed", node.name));
            };
            node.text += &unescape(&rest[..next]);
            self.at += next;
            let rest = self.rest();
            if rest.starts_with("</") {
                self.at += 2;
                let name = self.until(">")?;
                if name.trim() != node.name {
                    return err(format!("<{}> is closed by </{}>", node.name, name.trim()));
                }
                // White space between child elements is only formatting.
                if node.text.trim().is_empty() {
                    node.text.clear();
                }
                return Ok(node);
            }
            if rest.starts_with("<!--") {
                self.at += 4;
                let text = self.until("-->")?.to_owned();
                node.children.push(Node { name: COMMENT.into(), text, ..Default::default() });
            } else if rest.starts_with("<![CDATA[") {
                self.at += 9;
                node.text += self.until("]]>")?;
            } else if rest.starts_with("<?") {
                self.until("?>")?;
            } else {
                node.children.push(self.element(depth + 1)?);
            }
        }
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out += &rest[..start];
        rest = &rest[start..];
        let entity = rest.find(';').filter(|&e| e <= 10).map(|e| &rest[1..e]);
        let c = entity.and_then(|e| match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                let number = e.strip_prefix('#')?;
                let code = match number.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => number.parse(),
                };
                char::from_u32(code.ok()?)
            }
        });
        match (c, entity) {
            (Some(c), Some(entity)) => {
                out.push(c);
                rest = &rest[entity.len() + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}
