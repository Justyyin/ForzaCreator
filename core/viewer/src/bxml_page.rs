//! BXML Editor: Forza's binary XML as a tree, as text, and whole archives of it.

use crate::{
    app::Shared,
    cli::target_path,
    data::Page,
    kit::{self, History, Source, ToolPage, command, shortcut},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Align2, FontId, Key, Modifiers, RichText, ScrollArea, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{bxml, xml::Node, zip_write};
use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
};

/// Way from the root to a node: the position among the children at every level.
type NodePath = Vec<usize>;

struct Document {
    source: Source,
    root: Node,
    binary: bool,
    history: History<Node>,
}

/// One editable line of an entry: attribute of the entry itself or of a small child element.
struct Field {
    node: NodePath,
    element: String,
    name: String,
    value: String,
    kind: FieldKind,
}

#[derive(Clone, Copy, PartialEq)]
enum FieldKind {
    /// Name and value of the attribute with this number
    Attribute(usize),
    /// The attributes "id" and "value"
    IdValue,
    /// Only the attribute "value"; the name is that of the element
    Value,
}

#[derive(Default)]
pub struct BxmlPage {
    documents: Vec<Document>,
    active: usize,
    archive: Option<PathBuf>,
    /// Archive with a manifest, for which many files can be changed at once
    object_model: bool,
    selected: NodePath,
    open_nodes: HashSet<NodePath>,
    search: String,
    filter: String,
    field_search: String,
    archive_search: String,
    archive_filter: String,
    text_view: bool,
    text: String,
    text_edited: bool,
    message: String,
    patch_type: String,
    patch_property: String,
    patch_value: String,
}

fn node_at<'a>(root: &'a Node, path: &[usize]) -> Option<&'a Node> {
    path.iter().try_fold(root, |n, &i| n.children.get(i))
}
fn node_at_mut<'a>(root: &'a mut Node, path: &[usize]) -> Option<&'a mut Node> {
    path.iter().try_fold(root, |n, &i| n.children.get_mut(i))
}

/// A child that is shown as a field of its parent.
fn is_leaf_field(node: &Node) -> bool {
    node.children.is_empty()
        && !node.attributes.is_empty()
        && (["key", "property"].iter().any(|n| node.name.eq_ignore_ascii_case(n))
            || (node.attribute_any_case("id").is_some() && node.attribute_any_case("value").is_some()))
}
/// A child whose children are all fields.
fn is_field_group(node: &Node) -> bool {
    let name = node.name.to_lowercase();
    node.attributes.is_empty()
        && !node.children.is_empty()
        && (name == "value" || name.ends_with("properties"))
        && node.children.iter().all(is_leaf_field)
}
fn is_bundled(node: &Node) -> bool {
    is_leaf_field(node) || is_field_group(node)
}

fn fields(node: &Node, path: &[usize]) -> Vec<Field> {
    let mut out = Vec::new();
    let own = |node: &Node, path: &[usize], out: &mut Vec<Field>| {
        for (i, (name, value)) in node.attributes.iter().enumerate() {
            out.push(Field {
                node: path.to_vec(),
                element: node.name.clone(),
                name: name.clone(),
                value: value.clone(),
                kind: FieldKind::Attribute(i),
            });
        }
    };
    let leaf = |node: &Node, path: Vec<usize>, out: &mut Vec<Field>| {
        let value = node.attribute_any_case("value");
        let (name, kind) = match (node.attribute_any_case("id"), value) {
            (Some(id), Some(_)) => (id.to_owned(), FieldKind::IdValue),
            (_, Some(_)) if node.attributes.len() == 1 => (node.name.clone(), FieldKind::Value),
            _ => return own(node, &path, out),
        };
        out.push(Field { node: path, element: node.name.clone(), name, value: value.unwrap_or("").to_owned(), kind });
    };
    own(node, path, &mut out);
    for (i, child) in node.children.iter().enumerate() {
        let path = [path, &[i]].concat();
        if is_leaf_field(child) {
            leaf(child, path, &mut out);
        } else if is_field_group(child) {
            for (j, inner) in child.children.iter().enumerate() {
                leaf(inner, [&path[..], &[j]].concat(), &mut out);
            }
        }
    }
    out
}

fn set_any_case(node: &mut Node, name: &str, value: &str) {
    if let Some(attribute) = node.attributes.iter_mut().find(|a| a.0.eq_ignore_ascii_case(name)) {
        attribute.1 = value.to_owned();
    }
}

fn change_field(root: &mut Node, field: &Field, name: &str, value: &str) {
    let Some(node) = node_at_mut(root, &field.node) else { return };
    match field.kind {
        FieldKind::Attribute(i) => {
            if let Some(attribute) = node.attributes.get_mut(i) {
                *attribute = (name.to_owned(), value.to_owned());
            }
        }
        FieldKind::IdValue => {
            set_any_case(node, "id", name);
            set_any_case(node, "value", value);
        }
        FieldKind::Value => set_any_case(node, "value", value),
    }
}

/// Every object of a type, for the patch tool.
fn objects<'a>(root: &'a mut Node, kind: &str, visit: &mut impl FnMut(&'a mut Node)) {
    let hit = root.name.eq_ignore_ascii_case("object")
        && root.attribute_any_case("type").is_some_and(|t| t.eq_ignore_ascii_case(kind));
    if hit {
        visit(root);
    } else {
        root.children.iter_mut().for_each(|c| objects(c, kind, visit));
    }
}

fn property_ids(node: &Node, out: &mut BTreeSet<String>) {
    for child in &node.children {
        if let (Some(id), Some(_)) = (child.attribute_any_case("id"), child.attribute_any_case("value"))
            && !id.trim().is_empty()
        {
            out.insert(id.to_owned());
        }
        property_ids(child, out);
    }
}

fn patch(node: &mut Node, id: &str, value: &str) -> bool {
    let mut changed = false;
    for child in &mut node.children {
        let hit = child.attribute_any_case("id").is_some_and(|i| i.eq_ignore_ascii_case(id));
        if hit && child.attribute_any_case("value").is_some_and(|v| v != value) {
            set_any_case(child, "value", value);
            changed = true;
        }
        changed |= patch(child, id, value);
    }
    changed
}

fn is_manifest(source: &Source) -> bool {
    source.name().eq_ignore_ascii_case("manifest.xml")
}
fn is_scribble(source: &Source) -> bool {
    matches!(source, Source::Zip(_, entry) if format!("/{}", entry.to_lowercase()).contains("/source/scribbledata/"))
}

/// Type names listed in the manifest.
fn manifest_types(root: &Node) -> BTreeSet<String> {
    let mut types = BTreeSet::new();
    root.walk(&mut |node| {
        let value = node.attribute_any_case("value");
        let id = node.attribute_any_case("id").is_some_and(|i| i.eq_ignore_ascii_case("typeId"));
        let named = node.name.eq_ignore_ascii_case("typeId");
        let found = node.attribute_any_case("typeId").or(value.filter(|_| id || named));
        types.extend(found.filter(|t| !t.trim().is_empty()).map(str::to_owned));
    });
    types
}

impl ToolPage for BxmlPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        let list = self.documents.iter().map(|d| (d, || Self::bytes(d, d.binary)));
        list.flat_map(|(d, write)| kit::unsaved([(&d.source, &d.history, &write as _)])).collect()
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let sources = match kit::sources(&path, |name| name.ends_with(".bxml") || name.ends_with(".xml")) {
            Ok(sources) => sources,
            Err(e) => return shared.error(e),
        };
        let mut problems = Vec::new();
        let mut documents = Vec::new();
        for source in sources {
            match source.read().and_then(|d| bxml::open(&d).map_err(|e| e.to_string())) {
                Ok((root, binary)) => documents.push(Document { source, history: History::new(&root), root, binary }),
                Err(e) => problems.push(format!("{}: {e}", source.name())),
            }
        }
        if documents.is_empty() {
            return shared.error(match problems.first() {
                Some(first) => format!("No file could be read ({} failed). First problem: {first}", problems.len()),
                None => "This ZIP contains no .bxml or .xml files.".into(),
            });
        }
        *self = Self { filter: "all".into(), archive_filter: "all".into(), ..Default::default() };
        self.archive = kit::has_extension(&path, "zip").then_some(path);
        self.object_model = self.archive.is_some() && documents.iter().any(|d| is_manifest(&d.source)) && documents.len() > 1;
        documents.sort_by_key(|d| (!is_manifest(&d.source), d.source.name().to_lowercase()));
        self.message = format!("Loaded {} file(s)", documents.len());
        if !problems.is_empty() {
            self.message += &format!(", {} could not be read", problems.len());
        }
        self.documents = documents;
        self.activate(0);
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.documents.is_empty() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop a .bxml, .xml or .zip file here, or use Open";
                theme::empty_state(ui, rect, icon::FILE_CODE, "No BXML file open", text, crate::pages::OPEN_HINT);
                return;
            }
            if self.object_model {
                self.patch_panel(ui, shared);
            }
            let shares: &[f32] = if self.archive.is_some() { &[1.0, 1.4, 2.6] } else { &[1.4, 2.6] };
            let offset = usize::from(self.archive.is_none());
            kit::columns(ui, shares, |ui, i| match i + offset {
                0 => self.archive_list(ui),
                1 => self.tree(ui),
                _ => self.entry(ui, shared),
            });
        });
    }
}

impl BxmlPage {
    fn document(&mut self) -> Option<&mut Document> {
        self.documents.get_mut(self.active)
    }

    fn activate(&mut self, index: usize) {
        self.active = index;
        self.selected.clear();
        self.open_nodes = HashSet::from([Vec::new()]);
        self.text_edited = false;
        self.refresh_text();
    }

    fn refresh_text(&mut self) {
        self.text = self.documents.get(self.active).map(|d| d.root.to_document("  ")).unwrap_or_default();
        self.text_edited = false;
    }

    /// Records a change made in the tree.
    fn changed(&mut self, key: &str) {
        if let Some(document) = self.document() {
            document.history.changed(&document.root, key);
        }
        self.refresh_text();
    }

    /// Edited XML text becomes the document.
    fn apply_text(&mut self) -> Result<(), String> {
        if !self.text_edited {
            return Ok(());
        }
        let root = forzacreator_formats::xml::parse(&self.text).map_err(|e| e.to_string())?;
        if let Some(document) = self.document() {
            document.root = root;
            document.history.changed(&document.root, "");
        }
        self.selected.clear();
        self.refresh_text();
        Ok(())
    }

    fn bytes(document: &Document, binary: bool) -> Result<Vec<u8>, String> {
        if binary { bxml::write(&document.root).map_err(|e| e.to_string()) } else { Ok(document.root.to_document("  ").into_bytes()) }
    }

    fn save(&mut self, shared: &mut Shared, kind: Option<bool>) {
        if let Err(e) = self.apply_text() {
            return shared.error(format!("Save failed: {e}"));
        }
        let Some(document) = self.documents.get_mut(self.active) else { return };
        let binary = kind.unwrap_or(document.binary);
        let mut source = document.source.clone();
        if kind.is_some() {
            let label = if binary { "Forza BXML File" } else { "XML File" };
            let name = source.name();
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(n, _)| n);
            // Forza stores binary XML with the extension .xml as well.
            let Some(path) = kit::pick_save(&format!("{stem}.xml"), label, "xml") else { return };
            source = Source::File(path);
        }
        match Self::bytes(document, binary).and_then(|d| source.write(&d)) {
            Ok(()) => {
                self.message = format!("Saved — {}", source.name());
                if self.archive.is_none() {
                    document.source = source;
                    document.binary = binary;
                }
                document.history.dirty = false;
            }
            Err(e) => shared.error(e),
        }
    }

    /// Writes all changed files into the archive, or into a copy of it.
    fn save_archive(&mut self, shared: &mut Shared, copy: bool) {
        if let Err(e) = self.apply_text() {
            return shared.error(format!("Save failed: {e}"));
        }
        let Some(mut path) = self.archive.clone() else { return };
        if copy {
            let Some(target) = kit::pick_save(&kit::file_name(&path), "ZIP Archive", "zip") else { return };
            if target != path
                && let Err(e) = std::fs::copy(&path, &target)
            {
                return shared.error(e.to_string());
            }
            path = target;
        }
        let mut written = 0;
        for document in self.documents.iter_mut().filter(|d| d.history.dirty) {
            let Source::Zip(_, entry) = &document.source else { continue };
            let source = Source::Zip(path.clone(), entry.clone());
            match Self::bytes(document, document.binary).and_then(|d| source.write(&d)) {
                Ok(()) => {
                    document.history.dirty = false;
                    written += 1;
                }
                Err(e) => return shared.error(format!("{}: {e}", source.name())),
            }
        }
        for document in &mut self.documents {
            if let Source::Zip(archive, _) = &mut document.source {
                *archive = path.clone();
            }
        }
        self.message = format!("Saved {written} file(s) into {}.", kit::file_name(&path));
        self.archive = Some(path);
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let open_key = shortcut(ui, Modifiers::COMMAND, Key::O);
        let save_as_key = shortcut(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let save_key = shortcut(ui, Modifiers::COMMAND, Key::S);
        let close_key = shortcut(ui, Modifiers::COMMAND, Key::W);
        let text = "Open a Forza binary XML (.bxml) file to browse, search and edit it, or convert it to normal XML and back.";
        theme::page_header(ui, "BXML Editor", text, |ui| {
            let loaded = !self.documents.is_empty();
            let archive = self.archive.is_some();
            let mut open = None;
            if command(ui, icon::FILE_ARROW_UP, "Open", "Open a .bxml file and show it as an editable tree", true) || open_key {
                open = kit::pick("BXML and XML", &["bxml", "xml", "zip"]);
            }
            if command(ui, icon::FILE_ZIP, "Open ZIP", "Open a game ZIP and pick a .bxml file inside it", true) {
                open = kit::pick("ZIP", &["zip"]);
            }
            if let Some(path) = open {
                shared.remember(&path, Page::Bxml);
                self.open(&ui.ctx().clone(), shared, path);
            }
            let hint = "Write every file of the opened ZIP as .xml into a folder, keeping the folder structure";
            if command(ui, icon::EXPORT, "Export All to XML", hint, archive) {
                self.export_all(shared);
            }
            let hint = "Convert every .bxml file in a folder (including subfolders) to .xml";
            if command(ui, icon::FOLDER, "Convert Folder", hint, true) {
                self.convert_folder(shared);
            }
            theme::separator(ui);
            if archive {
                let dirty = self.documents.iter().any(|d| d.history.dirty) || self.text_edited;
                if command(ui, icon::FLOPPY_DISK, "Save to ZIP", "Write all edited files into the archive", dirty) || save_key {
                    self.save_archive(shared, false);
                }
                if command(ui, icon::FLOPPY_DISK_BACK, "Save ZIP As", "Write a new archive copy with all edited files", loaded) {
                    self.save_archive(shared, true);
                }
            } else if command(ui, icon::FLOPPY_DISK, "Save", "Save changes back to the opened file", loaded) || save_key {
                self.save(shared, None);
            }
            if command(ui, icon::FILE_CODE, "Save BXML", "Save the current data as a binary .bxml file", loaded) || save_as_key {
                self.save(shared, Some(true));
            }
            if command(ui, icon::FILE_TEXT, "Save XML", "Save the current data as readable .xml text", loaded) {
                self.save(shared, Some(false));
            }
            theme::separator(ui);
            if let Some(document) = self.documents.get_mut(self.active)
                && document.history.buttons(ui, &mut document.root)
            {
                if node_at(&document.root, &self.selected).is_none() {
                    self.selected.clear();
                }
                self.refresh_text();
            }
            if command(ui, icon::FUNNEL, "Clear Filters", "Clear the search text and all active filters", loaded) {
                self.search.clear();
                self.field_search.clear();
                self.archive_search.clear();
                self.filter = "all".into();
                self.archive_filter = "all".into();
            }
            if command(ui, icon::X, "Close", "Close the current file", loaded) || close_key {
                *self = Self { message: "File closed.".into(), ..Default::default() };
            }
            let name = match &self.archive {
                Some(path) => kit::file_name(path),
                None => self.documents.first().map(|d| d.source.name()).unwrap_or_default(),
            };
            kit::status(ui, &name, &self.message);
        });
    }

    fn export_all(&mut self, shared: &mut Shared) {
        let Some(folder) = rfd::FileDialog::new().pick_folder() else { return };
        let items = self.documents.iter().filter_map(|d| match &d.source {
            Source::Zip(_, entry) => Some((entry.clone(), d.root.to_document("  "))),
            _ => None,
        });
        self.message = write_xml_files(&folder, items, Vec::new(), shared);
    }

    fn convert_folder(&mut self, shared: &mut Shared) {
        let Some(source) = rfd::FileDialog::new().set_title("Folder with .bxml files").pick_folder() else { return };
        let Some(target) = rfd::FileDialog::new().set_title("Folder for the .xml files").pick_folder() else { return };
        let files = match zip_write::collect(std::slice::from_ref(&source)) {
            Ok(files) => files,
            Err(e) => return shared.error(e.to_string()),
        };
        let mut items = Vec::new();
        let mut problems = Vec::new();
        for (path, _) in files.iter().filter(|f| kit::has_extension(&f.0, "bxml")) {
            let name = path.strip_prefix(&source).unwrap_or(path).to_string_lossy().replace('\\', "/");
            let node = std::fs::read(path).map_err(|e| e.to_string()).and_then(|d| bxml::parse(&d).map_err(|e| e.to_string()));
            match node {
                Ok(node) => items.push((name, node.to_document("  "))),
                Err(e) => problems.push(format!("{name}: {e}")),
            }
        }
        if items.is_empty() && problems.is_empty() {
            self.message = "The selected folder contains no .bxml files.".into();
            return;
        }
        self.message = write_xml_files(&target, items.into_iter(), problems, shared);
    }

    // ------------------------------------------------------------ archive

    fn archive_list(&mut self, ui: &mut Ui) {
        ui.label(strong(if self.object_model { "Object Models" } else { "Archive" }, 16.0));
        kit::search_field(ui, &mut self.archive_search, "Search ZIP entries");
        let options = [("all", "All entries"), ("bxml", "BXML only"), ("xml", "XML only")];
        let width = ui.available_width() - 8.0;
        theme::combo(ui, "bxml-archive-filter", width, &mut self.archive_filter, &options);
        let term = self.archive_search.trim().to_lowercase();
        let shown: Vec<usize> = (0..self.documents.len())
            .filter(|&i| {
                let d = &self.documents[i];
                let name = d.source.label().to_lowercase();
                (term.is_empty() || name.contains(&term) || matches!(&d.source, Source::Zip(_, e) if e.to_lowercase().contains(&term)))
                    && (self.archive_filter == "all" || d.binary == (self.archive_filter == "bxml"))
            })
            .collect();
        let dirty = self.documents.iter().filter(|d| d.history.dirty).count();
        let edited = if dirty > 0 { format!(" · {dirty} edited") } else { String::new() };
        kit::label(ui, &format!("{} of {} files{edited}", shown.len(), self.documents.len()));
        let mut activate = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
            for &i in &shown[rows] {
                let document = &self.documents[i];
                let mark = if document.history.dirty { " *" } else { "" };
                let Source::Zip(_, entry) = &document.source else { continue };
                let kind = if document.binary { "BXML" } else { "XML" };
                let title = format!("{}{mark}", document.source.name());
                if kit::list_row(ui, i == self.active, &title, &format!("{kind}  ·  {entry}")).on_hover_text(entry).clicked() {
                    activate = Some(i);
                }
            }
        });
        if let Some(i) = activate.filter(|&i| i != self.active) {
            match self.apply_text() {
                Ok(()) => self.activate(i),
                Err(e) => self.message = format!("XML parse error: {e}"),
            }
        }
    }

    fn patch_panel(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let types = self.documents.iter().find(|d| is_manifest(&d.source)).map(|d| manifest_types(&d.root)).unwrap_or_default();
        let mut run = false;
        egui::CollapsingHeader::new(strong("Patch Scribbledata", 14.0)).show(ui, |ui| {
            let text = "Patch every source/scribbledata object model that matches one object type and one property id.";
            theme::caption(ui, text, 12.0);
            ui.horizontal(|ui| {
                let mut kind = self.patch_type.clone();
                egui::ComboBox::from_id_salt("patch-type").width(220.0).selected_text(if kind.is_empty() { "Select object type" } else { &kind }).show_ui(
                    ui,
                    |ui| {
                        for t in &types {
                            ui.selectable_value(&mut kind, t.clone(), t);
                        }
                    },
                );
                if kind != self.patch_type {
                    self.patch_type = kind;
                    self.patch_property.clear();
                }
                let mut ids = BTreeSet::new();
                if !self.patch_type.is_empty() {
                    for document in self.documents.iter_mut().filter(|d| is_scribble(&d.source)) {
                        objects(&mut document.root, &self.patch_type, &mut |o| property_ids(o, &mut ids));
                    }
                }
                let label = if self.patch_property.is_empty() { "Select property id" } else { &self.patch_property }.to_owned();
                egui::ComboBox::from_id_salt("patch-property").width(220.0).selected_text(label).show_ui(ui, |ui| {
                    for id in &ids {
                        ui.selectable_value(&mut self.patch_property, id.clone(), id);
                    }
                });
                let width = (ui.available_width() - 110.0).max(100.0);
                kit::text_field(ui, &mut self.patch_value, width, "Value to write into every matching property");
                ui.add_enabled_ui(!self.patch_property.is_empty(), |ui| {
                    run = theme::button(ui, icon::WRENCH, "Patch", Kind::Accent).clicked();
                });
            });
        });
        ui.add_space(4.0);
        if run {
            let mut files = 0;
            for document in self.documents.iter_mut().filter(|d| is_scribble(&d.source)) {
                let mut changed = false;
                objects(&mut document.root, &self.patch_type, &mut |o| changed |= patch(o, &self.patch_property, &self.patch_value));
                if changed {
                    document.history.changed(&document.root, "");
                    files += 1;
                }
            }
            self.refresh_text();
            self.message = format!("Patched {files} file(s) for {} / {}.", self.patch_type, self.patch_property);
            shared.status = self.message.clone();
        }
    }

    // ------------------------------------------------------------ tree

    fn tree(&mut self, ui: &mut Ui) {
        let Some(document) = self.documents.get(self.active) else { return };
        ui.label(strong("Entry Tree", 16.0));
        let (mut attributes, mut depth) = (0, 0);
        fn measure(node: &Node, level: usize, attributes: &mut usize, depth: &mut usize) {
            *attributes += node.attributes.len();
            *depth = level.max(*depth);
            node.children.iter().for_each(|c| measure(c, level + 1, attributes, depth));
        }
        measure(&document.root, 0, &mut attributes, &mut depth);
        kit::label(ui, &format!("{} nodes · {attributes} attributes · depth {depth}", document.root.count()));
        kit::search_field(ui, &mut self.search, "Search entries and fields");
        let options = [("all", "All entries"), ("bundled", "Bundled entries"), ("containers", "Containers"), ("leaf", "Leaf entries")];
        let width = ui.available_width() - 8.0;
        theme::combo(ui, "bxml-filter", width, &mut self.filter, &options);

        let filter = TreeFilter { term: self.search.trim().to_lowercase(), kind: &self.filter, open: &self.open_nodes };
        let mut rows = Vec::new();
        filter.rows(&document.root, Vec::new(), &mut rows);
        kit::label(ui, &format!("{} entries", rows.iter().filter(|r| r.matches).count()));
        let p = palette(ui);
        let (mut select, mut toggle) = (None, None);
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, rows.len(), |ui, range| {
            for row in &rows[range] {
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                let selected = row.path == self.selected;
                if selected || response.hovered() {
                    ui.painter().rect_filled(rect.shrink2(vec2(0.0, 1.0)), theme::RADIUS, p.subtle);
                }
                if selected {
                    crate::pages::indicator(ui, rect);
                }
                let x = rect.left() + 8.0 + (row.path.len() as f32 * 14.0).min(rect.width() * 0.5);
                if row.children > 0 {
                    let caret = if row.open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
                    let area = egui::Rect::from_center_size(pos2(x + 6.0, rect.center().y), vec2(20.0, 30.0));
                    ui.painter().text(area.center(), Align2::CENTER_CENTER, caret, FontId::proportional(11.0), p.text);
                    if ui.interact(area, response.id.with("caret"), Sense::click()).clicked() || response.double_clicked() {
                        toggle = Some(row.path.clone());
                    }
                }
                let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                let color = if row.matches { p.text } else { p.tertiary };
                painter.text(pos2(x + 20.0, rect.top() + 14.0), Align2::LEFT_CENTER, &row.title, FontId::proportional(13.0), color);
                painter.text(pos2(x + 20.0, rect.top() + 30.0), Align2::LEFT_CENTER, &row.detail, FontId::proportional(11.0), p.secondary);
                if response.clicked() {
                    select = Some(row.path.clone());
                }
            }
        });
        if let Some(path) = toggle
            && !self.open_nodes.remove(&path)
        {
            self.open_nodes.insert(path);
        }
        if let Some(path) = select {
            self.selected = path;
            self.field_search.clear();
        }
    }

    // ------------------------------------------------------------ entry

    fn entry(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal(|ui| {
            for (value, label) in [(false, "Entry"), (true, "XML Source")] {
                if kit::pivot(ui, self.text_view == value, label) && self.text_view != value {
                    match self.apply_text() {
                        Ok(()) => self.text_view = value,
                        Err(e) => shared.error(format!("XML parse error: {e}")),
                    }
                }
            }
        });
        theme::line(ui);
        if self.text_view { self.source_view(ui, shared) } else { self.form(ui) }
    }

    fn source_view(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal(|ui| {
            kit::label(ui, &format!("{} lines", self.text.lines().count()));
            if theme::button(ui, icon::ARROW_CLOCKWISE, "Refresh", Kind::Standard)
                .on_hover_text("Rebuild the XML text from the current tree values")
                .clicked()
            {
                self.refresh_text();
            }
            ui.add_enabled_ui(self.text_edited, |ui| {
                if theme::button(ui, icon::CHECK, "Apply", Kind::Accent)
                    .on_hover_text("Parse the edited XML text and apply it to the tree")
                    .clicked()
                {
                    match self.apply_text() {
                        Ok(()) => self.message = "XML applied — tree refreshed.".into(),
                        Err(e) => shared.error(format!("XML parse error: {e}")),
                    }
                }
            });
        });
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let edit = egui::TextEdit::multiline(&mut self.text).code_editor().desired_width(f32::INFINITY);
            self.text_edited |= ui.add(edit).changed();
        });
    }

    fn form(&mut self, ui: &mut Ui) {
        let selected = self.selected.clone();
        let Some(document) = self.documents.get_mut(self.active) else { return };
        let Some(node) = node_at(&document.root, &selected) else {
            ui.label("No entry selected");
            return;
        };
        let all = fields(node, &selected);
        let mut key: Option<String> = None;
        ui.label(strong(title(node, &all), 18.0));
        let children = node.elements().filter(|c| !is_bundled(c)).count();
        kit::label(ui, &format!("{} bundled fields · {children} child entries", all.len()));
        ui.horizontal_wrapped(|ui| {
            let standard = Kind::Standard;
            let mut structural = None;
            if theme::button(ui, icon::PLUS, "Add Child", standard).on_hover_text("Add a child element").clicked() {
                structural = Some(0);
            }
            if theme::button(ui, icon::PLUS, "Add Property", standard).on_hover_text("Add a <property> field").clicked() {
                structural = Some(1);
            }
            if theme::button(ui, icon::PLUS, "Add Attribute", standard).on_hover_text("Add direct attribute").clicked() {
                structural = Some(2);
            }
            ui.add_enabled_ui(!selected.is_empty(), |ui| {
                if theme::button(ui, icon::COPY, "Duplicate", standard).on_hover_text("Duplicate this element").clicked() {
                    structural = Some(3);
                }
                if theme::button(ui, icon::TRASH, "Delete", standard).on_hover_text("Delete this element").clicked() {
                    structural = Some(4);
                }
            });
            let Some(action) = structural else { return };
            key = Some(String::new());
            let (parent, index) = match selected.split_last() {
                Some((index, parent)) => (parent, *index),
                None => (&[][..], 0),
            };
            match action {
                0..=2 => {
                    let node = node_at_mut(&mut document.root, &selected).expect("selected node");
                    if action == 2 {
                        let mut name = "attr".to_owned();
                        let mut n = 2;
                        while node.attribute(&name).is_some() {
                            name = format!("attr{n}");
                            n += 1;
                        }
                        node.set(&name, "value");
                        return;
                    }
                    let property = Node::new("property").with("id", "NewProperty").with("value", "");
                    node.children.push(if action == 0 { Node::new("element") } else { property });
                    if action == 0 {
                        self.selected.push(node.children.len() - 1);
                        self.open_nodes.insert(selected.clone());
                    }
                }
                3 => {
                    let parent = node_at_mut(&mut document.root, parent).expect("parent node");
                    parent.children.insert(index + 1, parent.children[index].clone());
                    *self.selected.last_mut().expect("not the root") += 1;
                }
                _ => {
                    node_at_mut(&mut document.root, parent).expect("parent node").children.remove(index);
                    self.selected.pop();
                }
            }
        });
        if key.is_none()
            && let Some(node) = node_at_mut(&mut document.root, &selected)
        {
            kit::label(ui, "Element Name");
            let width = ui.available_width();
            let mut name = node.name.clone();
            if kit::text_field(ui, &mut name, width, "Element name") && !name.is_empty() {
                node.name = name;
                key = Some(format!("name{selected:?}"));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(strong("Bundled Fields", 14.0));
                kit::search_field(ui, &mut self.field_search, "Search fields");
            });
            let widths = [140.0, 220.0, (ui.available_width() - 390.0).max(140.0)];
            ui.horizontal(|ui| {
                for (title, width) in ["Element", "Field", "Value"].into_iter().zip(widths) {
                    left(ui, width, strong(title, 12.0));
                }
            });
            let term = self.field_search.trim().to_lowercase();
            let shown: Vec<&Field> = all
                .iter()
                .filter(|f| term.is_empty() || format!("{} {} {}", f.element, f.name, f.value).to_lowercase().contains(&term))
                .collect();
            if shown.is_empty() {
                ui.label("No matching fields");
            }
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 32.0, shown.len(), |ui, rows| {
                for i in rows {
                    let field = shown[i];
                    let (mut name, mut value) = (field.name.clone(), field.value.clone());
                    ui.push_id((&field.node, i), |ui| {
                        ui.horizontal(|ui| {
                            left(ui, widths[0], RichText::new(&field.element));
                            let fixed = field.kind == FieldKind::Value;
                            let renamed = ui.add_enabled_ui(!fixed, |ui| kit::text_field(ui, &mut name, widths[1], "")).inner;
                            let edited = kit::text_field(ui, &mut value, widths[2], "");
                            if (renamed && !name.is_empty()) || edited {
                                change_field(&mut document.root, field, &name, &value);
                                key = Some(format!("{:?}{i}{renamed}", field.node));
                            }
                        });
                    });
                }
            });
        }
        if let Some(key) = key {
            self.changed(&key);
        }
    }
}

/// Text in a column of fixed width.
fn left(ui: &mut Ui, width: f32, text: RichText) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    ui.put(rect.shrink2(vec2(2.0, 0.0)), |ui: &mut Ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(text).truncate())).inner
    });
}

fn title(node: &Node, fields: &[Field]) -> String {
    let key = fields.iter().find(|f| f.element.eq_ignore_ascii_case("key") && !f.value.trim().is_empty());
    key.map_or_else(|| node.name.clone(), |k| format!("{} [{}]", node.name, k.value))
}

struct Row {
    path: NodePath,
    title: String,
    detail: String,
    children: usize,
    open: bool,
    matches: bool,
}

struct TreeFilter<'a> {
    term: String,
    kind: &'a str,
    open: &'a HashSet<NodePath>,
}

impl TreeFilter<'_> {
    /// Adds the visible lines; entries that do not match stay when something below them does.
    fn rows(&self, node: &Node, path: NodePath, out: &mut Vec<Row>) -> bool {
        let fields = fields(node, &path);
        let visible: Vec<usize> =
            (0..node.children.len()).filter(|&i| !is_bundled(&node.children[i]) && node.children[i].name != "!--").collect();
        let title = title(node, &fields);
        let preview: Vec<String> = fields.iter().take(3).map(|f| format!("{}={}", f.name, f.value)).collect();
        let mut detail = preview.join(", ");
        if fields.len() > 3 {
            detail += &format!(", +{}", fields.len() - 3);
        }
        let kind = match self.kind {
            "bundled" => !fields.is_empty(),
            "containers" => !visible.is_empty(),
            "leaf" => visible.is_empty(),
            _ => true,
        };
        let matches = kind
            && (self.term.is_empty()
                || title.to_lowercase().contains(&self.term)
                || fields.iter().any(|f| format!("{} {} {}", f.name, f.value, f.element).to_lowercase().contains(&self.term)));
        let searching = !self.term.is_empty() || self.kind != "all";
        let open = searching || self.open.contains(&path);
        let start = out.len();
        out.push(Row { path: path.clone(), title, detail, children: visible.len(), open, matches });
        let mut below = false;
        if open {
            for i in visible {
                below |= self.rows(&node.children[i], [&path[..], &[i]].concat(), out);
            }
        }
        if !matches && !below {
            out.truncate(start);
        }
        matches || below
    }
}

fn write_xml_files(folder: &Path, items: impl Iterator<Item = (String, String)>, mut problems: Vec<String>, shared: &mut Shared) -> String {
    let mut written = 0;
    for (name, text) in items {
        let name = format!("{}.xml", name.rsplit_once('.').map_or(name.as_str(), |(n, _)| n));
        let result = target_path(folder, &name).and_then(|path| {
            std::fs::create_dir_all(path.parent().unwrap_or(folder)).map_err(|e| e.to_string())?;
            std::fs::write(path, text).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => written += 1,
            Err(e) => problems.push(format!("{name}: {e}")),
        }
    }
    if let Some(first) = problems.first() {
        shared.error(format!("{} file(s) failed. First problem: {first}", problems.len()));
    }
    format!("Exported {written} XML file(s) to {}", folder.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Node {
        forzacreator_formats::xml::parse(
            "<root><object type='Car'><key value='A'/><properties><property id='mass' value='1'/><property id='x' value='2'/></properties>\
             <child name='c'><object type='Car'/></child></object></root>",
        )
        .unwrap()
    }

    #[test]
    fn small_children_become_fields() {
        let root = sample();
        let list = fields(node_at(&root, &[0]).unwrap(), &[0]);
        let names: Vec<_> = list.iter().map(|f| (f.name.as_str(), f.value.as_str())).collect();
        assert_eq!(names, [("type", "Car"), ("key", "A"), ("mass", "1"), ("x", "2")]);
        assert_eq!(title(node_at(&root, &[0]).unwrap(), &list), "object [A]");
        let mut changed = root.clone();
        change_field(&mut changed, &list[2], "mass", "9");
        assert_eq!(node_at(&changed, &[0, 1, 0]).unwrap().attribute("value"), Some("9"));
    }

    #[test]
    fn patch_changes_every_match_once() {
        let mut root = sample();
        let mut ids = BTreeSet::new();
        objects(&mut root, "car", &mut |o| property_ids(o, &mut ids));
        assert_eq!(ids.into_iter().collect::<Vec<_>>(), ["mass", "x"]);
        let mut changed = false;
        objects(&mut root, "Car", &mut |o| changed |= patch(o, "MASS", "5"));
        assert!(changed && root.to_text("").contains("id=\"mass\" value=\"5\""));
    }

    #[test]
    fn filter_keeps_parents_of_matches() {
        let root = sample();
        let open = HashSet::new();
        let mut rows = Vec::new();
        TreeFilter { term: "name c".into(), kind: "all", open: &open }.rows(&root, Vec::new(), &mut rows);
        assert_eq!(rows.iter().map(|r| r.matches).collect::<Vec<_>>(), [false, false, true]);
    }
}
