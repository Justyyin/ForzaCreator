//! Brings changes of a mod into a newer version of a game file: string tables (.str), zipmanifest.xml and the list of
//! animation resources. The rules follow the Forza Mod Tool by JXRDN and Draff.

use crate::{
    Error, Result, err,
    strings::{Entry, StringTable},
    xml::{self, COMMENT, Node},
};
use std::collections::{BTreeMap, BTreeSet};

type Fields = BTreeMap<String, String>;

#[derive(Clone)]
enum Body {
    Strings(StringTable),
    Manifest(Node),
    /// Lines of the file
    List(Vec<String>),
}

#[derive(Clone)]
struct Document {
    raw: Vec<u8>,
    body: Body,
    /// Key with its name and values
    entries: BTreeMap<String, (String, Fields)>,
}

/// A value that the update and the mod both changed
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub name: String,
    /// Texts of the update and of the mod
    pub update: String,
    pub modded: String,
    /// The value of the mod goes into the result
    pub keep_mod: bool,
    key: String,
    /// `None`: the whole entry
    field: Option<String>,
}

pub struct Merge {
    update: Document,
    modded: Document,
    result: BTreeMap<String, Fields>,
    pub conflicts: Vec<Conflict>,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
}

/// The game counts these itself for a manifest: they describe the ZIP file and always come from the update.
const DIRECTORY: [&str; 3] = ["dirstart", "dirsize", "direntries"];
const LISTS: [&str; 3] = ["SkeletonDictionary", "ClipDictionary", "NetworkDictionary"];

fn path_key(path: &str) -> String {
    path.trim().replace('/', "\\").to_lowercase()
}
fn line_key(line: &str) -> Result<Option<String>> {
    let line = line.trim();
    if line.is_empty() || ["//", "#", ";"].iter().any(|c| line.starts_with(c)) {
        return Ok(None);
    }
    match line.split_once(',').map(|(a, b)| (a.trim(), b.trim())) {
        Some((kind, path)) if LISTS.contains(&kind) && !path.is_empty() && !path.contains(',') => Ok(Some(format!("{kind}/{}", path_key(path)))),
        _ => err(format!("Unknown line in the list of animations: {line}")),
    }
}

impl Document {
    fn read(raw: &[u8]) -> Result<Self> {
        let mut list: Vec<(String, String, Fields)> = Vec::new();
        let body = if matches!(raw, [0, 4 | 8, ..]) {
            let table = StringTable::parse(raw)?;
            for e in &table.entries {
                let name = if e.key.is_empty() { format!("#{:08X}", e.hash) } else { e.key.clone() };
                list.push((format!("{:08X}", e.hash), name, [("Text".into(), e.text.clone())].into()));
            }
            Body::Strings(table)
        } else {
            let text = xml::decode_text(raw)?;
            if text.trim_start().starts_with('<') {
                let root = xml::parse(&text)?;
                if root.name != "ZipFiles" {
                    return err("The XML file is not a zipmanifest");
                }
                for zip in root.elements() {
                    let path = zip.attribute("path").filter(|p| zip.name == "Zip" && !p.trim().is_empty() && zip.children.is_empty());
                    let Some(path) = path else { return err("The manifest has an entry that is not known") };
                    list.push((path_key(path), path.into(), zip.attributes.iter().cloned().collect()));
                }
                Body::Manifest(root)
            } else {
                let lines: Vec<String> = text.lines().map(str::to_owned).collect();
                for line in &lines {
                    if let Some(key) = line_key(line)? {
                        list.push((key, line.trim().into(), [("Line".into(), line.trim().into())].into()));
                    }
                }
                if list.is_empty() {
                    return err("Choose a string table, a zipmanifest or a list of animation resources");
                }
                Body::List(lines)
            }
        };
        let mut entries = BTreeMap::new();
        for (key, name, fields) in list {
            if let Some((old, _)) = entries.insert(key, (name, fields)) {
                return err(format!("\"{old}\" is in the file twice"));
            }
        }
        Ok(Self { raw: raw.into(), body, entries })
    }

    fn same_kind(&self, other: &Self) -> bool {
        match (&self.body, &other.body) {
            (Body::Strings(a), Body::Strings(b)) => (&a.name, a.version) == (&b.name, b.version),
            (Body::Manifest(_), Body::Manifest(_)) | (Body::List(_), Body::List(_)) => true,
            _ => false,
        }
    }

    /// The text of the file in the encoding it had
    fn encode(&self, text: &str) -> Vec<u8> {
        let newline = xml::decode_text(&self.raw).is_ok_and(|t| t.contains("\r\n"));
        let text = if newline { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text.to_owned() };
        match self.raw[..] {
            [0xFF, 0xFE, ..] => [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
            [0xFE, 0xFF, ..] => [0xFE, 0xFF].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect(),
            [0xEF, 0xBB, 0xBF, ..] => [0xEF, 0xBB, 0xBF].into_iter().chain(text.bytes()).collect(),
            _ => text.into_bytes(),
        }
    }

    fn write(&self, merged: &BTreeMap<String, Fields>, names: &Document) -> Vec<u8> {
        if merged.len() == self.entries.len() && merged.iter().all(|(k, f)| self.entries.get(k).is_some_and(|e| e.1 == *f)) {
            return self.raw.clone();
        }
        let new = || merged.iter().filter(|m| !self.entries.contains_key(m.0));
        match &self.body {
            Body::Strings(table) => {
                let mut table = table.clone();
                let text = |hash: u32| merged.get(&format!("{hash:08X}")).map(|f| f["Text"].clone());
                table.entries.retain_mut(|e| text(e.hash).map(|t| e.text = t).is_some());
                for (key, fields) in new() {
                    let name = names.entries.get(key).map(|e| e.0.clone()).filter(|n| !n.starts_with('#')).unwrap_or_default();
                    table.entries.push(Entry { hash: u32::from_str_radix(key, 16).unwrap_or(0), key: name, text: fields["Text"].clone() });
                }
                table.write()
            }
            Body::Manifest(root) => {
                let mut root = root.clone();
                root.children.retain_mut(|zip| {
                    if zip.name == COMMENT {
                        return true;
                    }
                    let Some(fields) = zip.attribute("path").and_then(|p| merged.get(&path_key(p))) else { return false };
                    zip.attributes.retain(|a| fields.contains_key(&a.0));
                    for (name, value) in fields {
                        zip.set(name, value.clone());
                    }
                    true
                });
                for (key, fields) in new() {
                    // In the order the mod has them
                    let order = match &names.body {
                        Body::Manifest(theirs) => theirs.elements().find(|z| z.attribute("path").is_some_and(|p| path_key(p) == *key)).map(|z| z.attributes.clone()),
                        _ => None,
                    };
                    let mut zip = Node::new("Zip");
                    zip.attributes = order.unwrap_or_default();
                    zip.attributes.retain(|a| fields.contains_key(&a.0));
                    fields.iter().for_each(|(n, v)| zip.set(n, v.clone()));
                    root.children.push(zip);
                }
                let has_head = xml::decode_text(&self.raw).is_ok_and(|t| t.trim_start().starts_with("<?xml"));
                let text = if has_head { root.to_document("  ") } else { root.to_text("  ") };
                self.encode(&text)
            }
            Body::List(lines) => {
                let kept = lines.iter().filter_map(|line| match line_key(line) {
                    Ok(Some(key)) => merged.get(&key).map(|f| f["Line"].clone()),
                    _ => Some(line.clone()),
                });
                let all: Vec<String> = kept.chain(new().map(|m| m.1["Line"].clone())).collect();
                self.encode(&(all.join("\n") + "\n"))
            }
        }
    }
}

fn describe(fields: &Fields) -> String {
    fields.iter().map(|(k, v)| if k == "Text" || k == "Line" { v.clone() } else { format!("{k}={v}") }).collect::<Vec<_>>().join(", ")
}

impl Merge {
    /// `old` is the untouched file the mod was made from. Without it every difference is a question.
    pub fn new(update: &[u8], modded: &[u8], old: Option<&[u8]>) -> Result<Self> {
        let (update, modded, old) = (Document::read(update)?, Document::read(modded)?, old.map(Document::read).transpose()?);
        if !update.same_kind(&modded) || old.as_ref().is_some_and(|o| !o.same_kind(&update)) {
            return err("The files must be of the same kind, and string tables must have the same name");
        }
        let result = update.entries.iter().map(|(k, e)| (k.clone(), e.1.clone())).collect();
        let mut out = Self { update, modded, result, conflicts: Vec::new(), added: 0, changed: 0, removed: 0 };
        let manifest = matches!(out.update.body, Body::Manifest(_));
        for (key, (name, theirs)) in &out.modded.entries {
            let before = old.as_ref().and_then(|o| o.entries.get(key)).map(|e| &e.1);
            let Some((_, ours)) = out.update.entries.get(key) else {
                match before {
                    None => {
                        out.result.insert(key.clone(), theirs.clone());
                        out.added += 1;
                    }
                    Some(before) if before != theirs => out.conflicts.push(Conflict {
                        name: name.clone(), update: "(removed in the update)".into(), modded: describe(theirs), keep_mod: true, key: key.clone(), field: None,
                    }),
                    Some(_) => {}
                }
                continue;
            };
            let mut changed = false;
            let fields: BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
            for field in fields.into_iter().filter(|f| !manifest || !DIRECTORY.contains(&f.as_str())) {
                let (now, wanted) = (ours.get(field), theirs.get(field));
                if now == wanted || before.is_some_and(|b| b.get(field) == wanted) {
                    continue;
                }
                if before.is_some_and(|b| b.get(field) == now) {
                    put(out.result.get_mut(key), field, wanted);
                    changed = true;
                } else {
                    let text = |v: Option<&String>| v.map_or("(missing)".into(), String::clone);
                    let name = if field == "Text" || field == "Line" { name.clone() } else { format!("{name}, {field}") };
                    out.conflicts.push(Conflict { name, update: text(now), modded: text(wanted), keep_mod: before.is_some(), key: key.clone(), field: Some(field.clone()) });
                }
            }
            out.changed += usize::from(changed);
        }
        for (key, (name, before)) in old.iter().flat_map(|o| &o.entries).filter(|e| !out.modded.entries.contains_key(e.0)) {
            match out.update.entries.get(key) {
                Some((_, now)) if now == before => {
                    out.result.remove(key);
                    out.removed += 1;
                }
                Some((_, now)) => out.conflicts.push(Conflict {
                    name: name.clone(), update: describe(now), modded: "(removed by the mod)".into(), keep_mod: false, key: key.clone(), field: None,
                }),
                None => {}
            }
        }
        Ok(out)
    }

    /// The merged file. It is read back before it is returned.
    pub fn write(&self) -> Result<Vec<u8>> {
        let mut merged = self.result.clone();
        for c in self.conflicts.iter().filter(|c| c.keep_mod) {
            let theirs = self.modded.entries.get(&c.key).map(|e| &e.1);
            match (&c.field, theirs) {
                (Some(field), Some(theirs)) => put(merged.get_mut(&c.key), field, theirs.get(field)),
                (None, Some(theirs)) => drop(merged.insert(c.key.clone(), theirs.clone())),
                (_, None) => drop(merged.remove(&c.key)),
            }
        }
        if merged.is_empty() {
            return err("Nothing would be left in the merged file");
        }
        let data = self.update.write(&merged, &self.modded);
        let back = Document::read(&data)?;
        let same = back.entries.len() == merged.len() && merged.iter().all(|(k, f)| back.entries.get(k).is_some_and(|e| e.1 == *f));
        if same { Ok(data) } else { Err(Error("The merged file could not be read back correctly. Nothing was written".into())) }
    }
}

fn put(fields: Option<&mut Fields>, name: &str, value: Option<&String>) {
    let Some(fields) = fields else { return };
    match value {
        Some(value) => drop(fields.insert(name.into(), value.clone())),
        None => drop(fields.remove(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_merge() {
        let file = |list: &str| format!("\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<ZipFiles>\r\n{list}</ZipFiles>\r\n").into_bytes();
        let old = file("<Zip path=\"a\\b.zip\" dirstart=\"1\" crc=\"5\"/><Zip path=\"c.zip\" crc=\"6\"/><Zip path=\"d.zip\" crc=\"7\"/>");
        let update = file("<Zip path=\"a\\b.zip\" dirstart=\"9\" crc=\"5\"/><Zip path=\"c.zip\" crc=\"66\"/><Zip path=\"d.zip\" crc=\"7\"/><Zip path=\"new.zip\" crc=\"1\"/>");
        let modded = file("<Zip path=\"A/B.zip\" dirstart=\"3\" crc=\"50\"/><Zip path=\"c.zip\" crc=\"67\"/><Zip path=\"mine.zip\" crc=\"2\"/>");
        let mut merge = Merge::new(&update, &modded, Some(&old)).unwrap();
        assert_eq!((merge.added, merge.changed, merge.removed, merge.conflicts.len()), (1, 1, 1, 1));
        let read = |d: &[u8]| Document::read(d).unwrap().entries;
        let out = read(&merge.write().unwrap());
        assert_eq!((out["a\\b.zip"].1["crc"].as_str(), out["a\\b.zip"].1["dirstart"].as_str(), out["c.zip"].1["crc"].as_str()), ("50", "9", "67"));
        assert_eq!(out.keys().collect::<Vec<_>>(), ["a\\b.zip", "c.zip", "mine.zip", "new.zip"]);
        merge.conflicts[0].keep_mod = false;
        let bytes = merge.write().unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]) && bytes.windows(2).any(|w| w == b"\r\n"));
        assert_eq!(read(&bytes)["c.zip"].1["crc"], "66");
        assert_eq!(Merge::new(&update, &update, Some(&old)).unwrap().write().unwrap(), update);
        assert!(Merge::new(&update, b"ClipDictionary, a.clipd", None).is_err());
    }

    #[test]
    fn lists_and_texts_merge() {
        let update = b"// clips\nClipDictionary, a.clipd\nSkeletonDictionary, b.skeld\n";
        let merge = Merge::new(update, b"ClipDictionary, A.clipd\nClipDictionary, mine.clipd\nSkeletonDictionary, b.skeld\n", None).unwrap();
        assert_eq!((merge.added, merge.conflicts.len()), (1, 1));
        assert_eq!(merge.write().unwrap(), b"// clips\nClipDictionary, a.clipd\nSkeletonDictionary, b.skeld\nClipDictionary, mine.clipd\n");
        assert!(Merge::new(b"Something, a", update, None).is_err());

        let table = |list: &[(&str, &str)]| {
            let mut t = StringTable::new("Cars");
            let list: Vec<(String, String)> = list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            t.put(list.iter().map(|(k, v)| (k, v)));
            t.write()
        };
        let merge = Merge::new(&table(&[("a", "1"), ("b", "2"), ("n", "9")]), &table(&[("a", "one"), ("b", "2"), ("m", "mine")]), Some(&table(&[("a", "1"), ("b", "2")]))).unwrap();
        assert_eq!((merge.added, merge.changed, merge.conflicts.len()), (1, 1, 0));
        let out = StringTable::parse(&merge.write().unwrap()).unwrap();
        assert_eq!(out.entries.iter().map(|e| (e.key.as_str(), e.text.as_str())).collect::<Vec<_>>(), [("a", "one"), ("b", "2"), ("n", "9"), ("m", "mine")]);
    }
}
