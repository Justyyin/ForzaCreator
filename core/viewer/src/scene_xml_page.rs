//! Car Scene XML: shake bones, attributes, anchor bones, locators and Autovista pins of a car.
//! The forms change the XML itself, so everything they do not know stays in the file.

use crate::{
    app::Shared,
    data::Page,
    kit::{self, History, Source, ToolPage, command, number, row, shortcut, text_field},
    theme::{self, Kind, strong},
};
use eframe::egui::{self, Key, Modifiers, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use forzacreator_formats::{
    bxml,
    xml::{self, Node},
};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Type {
    ShakeBones,
    Locators,
    CarAttributes,
    GlobalCarAttributes,
    AnchorBones,
    Pins,
}

fn detect(root: &Node) -> Option<Type> {
    Some(match root.name.as_str() {
        "ShakeBoneSettings" => Type::ShakeBones,
        "CarLocators" => Type::Locators,
        "CarAttributes" => Type::CarAttributes,
        "GlobalCarAttributes" => Type::GlobalCarAttributes,
        "IKAnchorBones" => Type::AnchorBones,
        "PointsOfInterest" => Type::Pins,
        _ => return None,
    })
}

struct Document {
    source: Source,
    kind: Type,
    root: Node,
    binary: bool,
    history: History<Node>,
}

impl Document {
    fn bytes(&self) -> Result<Vec<u8>, String> {
        if self.binary {
            return bxml::write(&self.root).map_err(|e| e.to_string());
        }
        let mut text = self.root.to_text("  ");
        if self.kind == Type::Locators {
            text = plain_brackets(&text);
        }
        Ok(text.into_bytes())
    }
}

#[derive(Default)]
pub struct SceneXmlPage {
    document: Option<Document>,
    /// Selected camera, view or list entry and the one below it
    first: Option<usize>,
    second: Option<usize>,
    search: String,
    raw: bool,
    text: String,
    text_edited: bool,
    message: String,
}

/// Collects changes of the form fields of one frame.
struct Form {
    changed: Option<String>,
}

const LABEL: f32 = 170.0;

impl Form {
    fn note(&mut self, key: &str) {
        self.changed = Some(key.to_owned());
    }
    fn text(&mut self, ui: &mut Ui, node: &mut Node, label: &str, name: &str, hint: &str) {
        let mut value = node.value(name).unwrap_or("").to_owned();
        if row(ui, LABEL, label, |ui| {
            let width = ui.available_width();
            text_field(ui, &mut value, width, hint)
        }) {
            node.set_value(name, value);
            self.note(&format!("{label}{name}"));
        }
    }
    fn field(&mut self, ui: &mut Ui, node: &mut Node, name: &str, default: f64, decimals: Option<usize>, width: f32) {
        let mut value = node.value(name).and_then(|v| v.parse().ok()).unwrap_or(default);
        if number(ui, &mut value, width) {
            node.set_value(name, format_number(value, decimals));
            self.note(&format!("number{name}"));
        }
    }
    fn number(&mut self, ui: &mut Ui, node: &mut Node, label: &str, name: &str, default: f64, decimals: Option<usize>) {
        row(ui, LABEL, label, |ui| self.field(ui, node, name, default, decimals, 140.0));
    }
    /// Several numbers of the same element in one line.
    fn numbers(&mut self, ui: &mut Ui, node: &mut Node, label: &str, names: &[(&str, &str, f64)]) {
        row(ui, LABEL, label, |ui| {
            let width = ((ui.available_width() - 60.0) / names.len() as f32 - 8.0).clamp(60.0, 120.0);
            for (title, name, default) in names {
                kit::label(ui, title);
                self.field(ui, node, name, *default, Some(6), width);
            }
        });
    }
    fn integer(&mut self, ui: &mut Ui, node: &mut Node, label: &str, name: &str, default: i64) {
        let mut value = node.value(name).and_then(|v| v.parse().ok()).unwrap_or(default);
        if row(ui, LABEL, label, |ui| kit::integer(ui, &mut value, 140.0)) {
            node.set_value(name, value.to_string());
            self.note(&format!("integer{name}"));
        }
    }
    /// Switch for a value of 0 or 1.
    fn flag(&mut self, ui: &mut Ui, node: &mut Node, label: &str, name: &str, default: bool) {
        let mut on = node.value(name).map_or(default, |v| v == "1" || v.eq_ignore_ascii_case("true"));
        row(ui, LABEL, label, |ui| {
            if theme::switch(ui, &mut on).changed() {
                node.set_value(name, if on { "1" } else { "0" });
                self.note("");
            }
            ui.label(if on { "Yes" } else { "No" });
        });
    }
    fn choice(&mut self, ui: &mut Ui, node: &mut Node, label: &str, name: &str, default: &str, options: &[&str]) {
        let mut value = node.value(name).unwrap_or(default).to_owned();
        let list: Vec<(&str, &str)> = options.iter().map(|o| (*o, *o)).collect();
        if row(ui, LABEL, label, |ui| theme::combo(ui, &format!("choice-{name}"), 180.0, &mut value, &list)) {
            node.set_value(name, value);
            self.note("");
        }
    }
}

/// `None` writes only as many digits as needed.
fn format_number(value: f64, decimals: Option<usize>) -> String {
    match decimals {
        Some(n) => format!("{value:.n$}"),
        None => format!("{}", value as f32),
    }
}

impl ToolPage for SceneXmlPage {
    fn unsaved(&self) -> Vec<kit::Unsaved> {
        self.document.iter().flat_map(|d| kit::unsaved([(&d.source, &d.history, &(|| d.bytes()) as _)])).collect()
    }

    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        let source = Source::File(path);
        let parsed = source.read().and_then(|d| bxml::open(&d).map_err(|e| e.to_string()));
        let (root, binary) = match parsed {
            Ok(parsed) => parsed,
            Err(e) => return shared.error(format!("{}: {e}", source.name())),
        };
        let Some(kind) = detect(&root) else {
            return shared.error(format!(
                "{} is not a car scene file (<{}>). Supported: ShakeBones.xml, Locators.xml, CarAttributes.xml, \
                 GlobalCarAttributes.xml, IKAnchorBones.xml, *.avpins. Other XML files open in the BXML Editor.",
                source.name(),
                root.name
            ));
        };
        let count = |name: &str| root.elements().filter(|c| c.name == name).count();
        let message = match kind {
            Type::ShakeBones => format!("{} camera group(s) loaded", count("Camera")),
            Type::Locators => {
                let mut n = 0;
                root.walk(&mut |node| n += usize::from(node.name == "Locator"));
                format!("{n} locator(s) loaded")
            }
            Type::CarAttributes => "CarAttributes loaded".into(),
            Type::GlobalCarAttributes => format!("{} section(s) loaded", root.elements().count()),
            Type::AnchorBones => format!("{} bone(s) loaded", count("Bone")),
            Type::Pins => format!("{} POI(s) loaded", count("PointOfInterest")),
        };
        *self = Self { message, ..Default::default() };
        self.document = Some(Document { source, kind, history: History::new(&root), root, binary });
        self.refresh_text();
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            self.commands(ui, shared);
            if self.document.is_none() {
                let rect = ui.available_rect_before_wrap();
                let text = "Drag & drop a supported file here, or use Open (ShakeBones.xml, Locators.xml, CarAttributes.xml, GlobalCarAttributes.xml, IKAnchorBones.xml, *.avpins)";
                theme::empty_state(ui, rect, icon::FILE_TEXT, "No car scene file open", text, crate::pages::OPEN_HINT);
                return;
            }
            ui.horizontal(|ui| {
                for (value, label) in [(false, "Editor"), (true, "Raw XML")] {
                    if kit::pivot(ui, self.raw == value, label) && self.raw != value {
                        match self.apply_text() {
                            Ok(()) => self.raw = value,
                            Err(e) => shared.error(format!("Parse error: {e}")),
                        }
                    }
                }
            });
            if self.raw {
                self.raw_view(ui, shared);
                return;
            }
            let Some(document) = &mut self.document else { return };
            let mut form = Form { changed: None };
            let (root, first, second) = (&mut document.root, &mut self.first, &mut self.second);
            match document.kind {
                Type::ShakeBones => shake_bones(ui, &mut form, root, first, second),
                Type::Locators => locators(ui, &mut form, root, first, &mut self.search),
                Type::CarAttributes => car_attributes(ui, &mut form, root),
                Type::GlobalCarAttributes => global_attributes(ui, &mut form, root, first),
                Type::AnchorBones => anchor_bones(ui, &mut form, root, first),
                Type::Pins => pins(ui, &mut form, root, first, second),
            }
            if let Some(key) = form.changed {
                let key = if key.is_empty() { key } else { format!("{key}{first:?}{second:?}") };
                document.history.changed(&document.root, &key);
                self.refresh_text();
            }
        });
    }
}

impl SceneXmlPage {
    fn refresh_text(&mut self) {
        self.text = self.document.as_ref().map(|d| d.root.to_text("  ")).unwrap_or_default();
        self.text_edited = false;
    }

    fn apply_text(&mut self) -> Result<(), String> {
        let Some(document) = self.document.as_mut().filter(|_| self.text_edited) else { return Ok(()) };
        let root = xml::parse(&self.text).map_err(|e| e.to_string())?;
        let kind = detect(&root).ok_or_else(|| format!("<{}> is not a car scene file", root.name))?;
        document.root = root;
        document.kind = kind;
        document.history.changed(&document.root, "");
        (self.first, self.second) = (None, None);
        self.refresh_text();
        Ok(())
    }

    fn save(&mut self, shared: &mut Shared, choose: bool) {
        if let Err(e) = self.apply_text() {
            return shared.error(format!("Parse error: {e}"));
        }
        let Some(document) = &mut self.document else { return };
        let mut source = document.source.clone();
        if choose {
            let pins = document.kind == Type::Pins;
            let (label, extension) = if pins { ("Autovista Pins File", "avpins") } else { ("XML File", "xml") };
            let Some(path) = kit::pick_save(&source.name(), label, extension) else { return };
            source = Source::File(path);
        }
        match document.bytes().and_then(|d| source.write(&d)) {
            Ok(()) => {
                self.message = format!("Saved: {}", source.name());
                document.source = source;
                document.history.dirty = false;
            }
            Err(e) => shared.error(e),
        }
    }

    fn commands(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let open_key = shortcut(ui, Modifiers::COMMAND, Key::O);
        let save_as_key = shortcut(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let save_key = shortcut(ui, Modifiers::COMMAND, Key::S);
        let close_key = shortcut(ui, Modifiers::COMMAND, Key::W);
        let text = "Edit the XML files of a car scene: shake bones, car attributes, IK anchor bones, locators and .avpins. Open a file or drop it here.";
        theme::page_header(ui, "Car Scene XML", text, |ui| {
            let loaded = self.document.is_some();
            if (command(ui, icon::FILE_ARROW_UP, "Open", "Open a car scene XML file", true) || open_key)
                && let Some(path) = kit::pick("Car scene files", &["xml", "avpins"])
            {
                shared.remember(&path, Page::CarSceneXml);
                self.open(&ui.ctx().clone(), shared, path);
            }
            if command(ui, icon::FLOPPY_DISK, "Save", "Save changes back to the opened file", loaded) || save_key {
                self.save(shared, false);
            }
            if command(ui, icon::FLOPPY_DISK_BACK, "Save As", "Save under a new name or location", loaded) || save_as_key {
                self.save(shared, true);
            }
            theme::separator(ui);
            if let Some(document) = &mut self.document
                && document.history.buttons(ui, &mut document.root)
            {
                (self.first, self.second) = (None, None);
                self.refresh_text();
            }
            if command(ui, icon::X, "Close", "Close the current file", loaded) || close_key {
                *self = Self::default();
            }
            let name = self.document.as_ref().map(|d| d.source.name()).unwrap_or_default();
            kit::status(ui, &name, &self.message);
        });
    }

    fn raw_view(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.horizontal(|ui| {
            if theme::button(ui, icon::ARROW_CLOCKWISE, "Refresh from Model", Kind::Standard).clicked() {
                self.refresh_text();
            }
            ui.add_enabled_ui(self.text_edited, |ui| {
                if theme::button(ui, icon::CHECK, "Apply Changes", Kind::Accent).clicked() {
                    match self.apply_text() {
                        Ok(()) => self.message = "Changes applied".into(),
                        Err(e) => shared.error(format!("Parse error: {e}")),
                    }
                }
            });
            kit::label(ui, "Edit the XML directly, then click Apply Changes to update the editor.");
        });
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let edit = egui::TextEdit::multiline(&mut self.text).code_editor().desired_width(f32::INFINITY);
            self.text_edited |= ui.add(edit).changed();
        });
    }
}

/// The game writes "<root>" in locator files without escaping it.
fn plain_brackets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, part) in text.split('"').enumerate() {
        if i > 0 {
            out.push('"');
        }
        if i % 2 == 1 && (part.contains("&lt;") || part.contains("&gt;")) {
            out += &part.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
        } else {
            out += part;
        }
    }
    out
}

/// Positions of the children with a name.
fn positions(node: &Node, name: &str) -> Vec<usize> {
    (0..node.children.len()).filter(|&i| node.children[i].name == name).collect()
}

/// List of child elements with a plus button; deleting is offered for the selected one.
fn child_list(
    ui: &mut Ui,
    form: &mut Form,
    parent: &mut Node,
    (title, element): (&str, &str),
    selected: &mut Option<usize>,
    new: impl FnOnce() -> Node,
    describe: impl Fn(&Node) -> (String, String),
) {
    ui.horizontal(|ui| {
        ui.label(strong(title, 14.0));
        if theme::button(ui, icon::PLUS, "", Kind::Ghost).on_hover_text("Add").clicked() {
            // New entries follow the existing ones, before any other elements.
            let at = positions(parent, element).last().map_or(parent.children.len(), |i| i + 1);
            parent.children.insert(at, new());
            *selected = Some(at);
            form.note("");
        }
        let exists = selected.is_some_and(|i| parent.children.get(i).is_some_and(|c| c.name == element));
        ui.add_enabled_ui(exists, |ui| {
            if theme::button(ui, icon::TRASH, "", Kind::Ghost).on_hover_text("Delete the selected entry").clicked()
                && let Some(i) = selected.take()
            {
                parent.children.remove(i);
                form.note("");
            }
        });
    });
    for i in positions(parent, element) {
        let (title, detail) = describe(&parent.children[i]);
        if kit::list_row(ui, *selected == Some(i), &title, &detail).clicked() {
            *selected = Some(i);
        }
    }
}

fn scroll(ui: &mut Ui, id: &str, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, content);
}

// ---------------------------------------------------------------- shake bones

fn shake_bones(ui: &mut Ui, form: &mut Form, root: &mut Node, camera: &mut Option<usize>, bone: &mut Option<usize>) {
    kit::columns(ui, &[1.0, 2.0], |ui, column| {
        if column == 0 {
            scroll(ui, "shake-list", |ui| {
                let mut second = root.attribute("Version") == Some("2");
                ui.horizontal(|ui| {
                    ui.label(strong("File Version", 14.0));
                    if theme::switch(ui, &mut second).changed() {
                        if second { root.set("Version", "2") } else { root.remove("Version") }
                        form.note("");
                    }
                    ui.label(if second { "Version 2" } else { "Original" });
                });
                theme::line(ui);
                let before = *camera;
                let new = || Node::new("Camera").with("name", "Base");
                child_list(ui, form, root, ("Cameras", "Camera"), camera, new, |n| {
                    (n.attribute("name").unwrap_or("").to_owned(), format!("{} bone(s)", positions(n, "Bone").len()))
                });
                if *camera != before {
                    *bone = None;
                }
                let Some(node) = camera.and_then(|i| root.children.get_mut(i)) else { return };
                theme::line(ui);
                let new = || {
                    let bone = Node::new("Bone").with("name", "bone_name");
                    let bone = bone.with("TranslationNoiseIndex", "0").with("RotationNoiseIndex", "0");
                    bone.with("TranslationNoiseLagS", "0").with("RotationNoiseLagS", "0")
                };
                child_list(ui, form, node, ("Bones", "Bone"), bone, new, |n| {
                    (n.attribute("name").unwrap_or("").to_owned(), format!("{} transform(s)", positions(n, "Transform").len()))
                });
            });
            return;
        }
        let Some(node) = camera.and_then(|i| root.children.get_mut(i)) else {
            ui.label("Select a camera, bone or transform to edit its properties");
            return;
        };
        scroll(ui, "shake-form", |ui| {
            ui.label(strong("Camera", 16.0));
            form.text(ui, node, "Name (CSV)", "name", "Chase,Hood,Base");
            theme::caption(ui, "The name is a CSV list of camera mode tokens (e.g. Chase,Hood,Base). Use 'Base' to apply to all cameras.", 12.0);
            let Some(node) = bone.and_then(|i| node.children.get_mut(i)) else { return };
            theme::line(ui);
            ui.label(strong("Bone Properties", 16.0));
            form.text(ui, node, "Bone Name", "name", "bone_name");
            form.integer(ui, node, "Translation Noise Index", "TranslationNoiseIndex", 0);
            form.integer(ui, node, "Rotation Noise Index", "RotationNoiseIndex", 0);
            form.number(ui, node, "Translation Noise Lag (s)", "TranslationNoiseLagS", 0.0, None);
            form.number(ui, node, "Rotation Noise Lag (s)", "RotationNoiseLagS", 0.0, None);
            theme::caption(ui, "Noise index 0–4 selects one of the 5 XYZ (translation) or YPR (rotation) noise channels.", 12.0);
            theme::line(ui);
            ui.horizontal(|ui| {
                ui.label(strong("Transforms", 14.0));
                if theme::button(ui, icon::PLUS, "Add", Kind::Standard).on_hover_text("Add a new transform axis").clicked() {
                    node.children.push(Node::new("Transform").with("name", "translateX").with("minVal", "0").with("maxVal", "0"));
                    form.note("");
                }
            });
            let mut remove = None;
            for i in positions(node, "Transform") {
                let transform = &mut node.children[i];
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        let mut axis = transform.attribute("name").unwrap_or("translateX").to_owned();
                        let options = ["translateX", "translateY", "translateZ", "rotateX", "rotateY", "rotateZ"].map(|o| (o, o));
                        if theme::combo(ui, "axis", 150.0, &mut axis, &options) {
                            transform.set("name", axis);
                            form.note("");
                        }
                        kit::label(ui, "Min");
                        form.field(ui, transform, "minVal", 0.0, None, 110.0);
                        kit::label(ui, "Max");
                        form.field(ui, transform, "maxVal", 0.0, None, 110.0);
                        if theme::button(ui, icon::TRASH, "", Kind::Ghost).on_hover_text("Remove this transform").clicked() {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                node.children.remove(i);
                form.note("");
            }
            theme::caption(ui, "translateX/Y/Z are in metres · rotateX/Y/Z are in radians", 12.0);
        });
    });
}

// ---------------------------------------------------------------- attributes

fn car_attributes(ui: &mut Ui, form: &mut Form, root: &mut Node) {
    kit::columns(ui, &[1.0], |ui, _| {
        scroll(ui, "car-attributes", |ui| {
            ui.set_max_width(620.0);
            ui.label(strong("Windshield Reflection Settings", 16.0));
            let node = root.child_or_new("WindshieldReflectionSettings");
            let mut version = node.attribute("Version").and_then(|v| v.parse().ok()).unwrap_or(1i64);
            if row(ui, LABEL, "WSR Version", |ui| kit::integer(ui, &mut version, 140.0)) {
                if version >= 2 { node.set("Version", version.to_string()) } else { node.remove("Version") }
                form.note("wsr");
            }
            kit::heading(ui, "Core Fields");
            for (label, name, default) in [
                ("Eye Offset", "EyeOffset", 0.0),
                ("Angle Offset", "AngleOffset", 0.0),
                ("Shear Amount", "ShearAmount", 0.0),
                ("Texture Offset X", "TextureOffsetX", 0.0),
                ("Texture Offset Y", "TextureOffsetY", 0.0),
                ("Texture Scale X", "TextureScaleX", 1.0),
                ("Texture Scale Y", "TextureScaleY", 1.0),
            ] {
                element_number(ui, form, node, label, name, default);
            }
            if version >= 2 {
                kit::heading(ui, "Version 2+ Fields (FadeStart / FadeEnd / MaxAmount)");
                for (label, name, default) in [("Fade Start", "FadeStart", 0.0), ("Fade End", "FadeEnd", 1.0), ("Max Amount", "MaxAmount", 1.0)] {
                    element_number(ui, form, node, label, name, default);
                }
            }
        });
    });
}

/// These files keep their numbers as text of child elements.
fn element_number(ui: &mut Ui, form: &mut Form, node: &mut Node, label: &str, name: &str, default: f64) {
    let mut value = node.value(name).and_then(|v| v.parse().ok()).unwrap_or(default);
    if row(ui, LABEL, label, |ui| number(ui, &mut value, 140.0)) {
        if node.attribute(name).is_none() {
            node.child_or_new(name);
        }
        node.set_value(name, format_number(value, None));
        form.note(name);
    }
}

fn global_attributes(ui: &mut Ui, form: &mut Form, root: &mut Node, selected: &mut Option<usize>) {
    kit::columns(ui, &[1.0, 2.0], |ui, column| {
        if column == 0 {
            form.integer(ui, root, "File Version", "Version", 0);
            ui.label(strong("Sections", 14.0));
            scroll(ui, "sections", |ui| {
                for (i, section) in root.children.iter().enumerate().filter(|(_, c)| c.name != xml::COMMENT) {
                    let version = section.attribute("Version").map(|v| format!("v{v}")).unwrap_or_default();
                    if kit::list_row(ui, *selected == Some(i), &section.name, &version).clicked() {
                        *selected = Some(i);
                    }
                }
            });
            return;
        }
        let Some(section) = selected.and_then(|i| root.children.get_mut(i)) else {
            ui.label("Select a section");
            return;
        };
        scroll(ui, "section", |ui| {
            ui.label(strong(section.name.clone(), 16.0));
            if !section.children.is_empty() {
                theme::caption(ui, "This section has child elements (e.g. Denting/Scraping). Edit them in the Raw XML tab.", 12.0);
            }
            let names: Vec<String> = section.attributes.iter().map(|a| a.0.clone()).collect();
            for name in names {
                form.text(ui, section, &name, &name, "");
            }
        });
    });
}

// ---------------------------------------------------------------- anchor bones

fn anchor_bones(ui: &mut Ui, form: &mut Form, root: &mut Node, selected: &mut Option<usize>) {
    kit::columns(ui, &[1.2, 1.6], |ui, column| {
        if column == 0 {
            scroll(ui, "anchor-list", |ui| {
                form.number(ui, root, "Hand Grip Amount", "HandGripAmount", 0.8, Some(6));
                form.number(ui, root, "Recline Amount", "ReclineAmount", 0.0, Some(6));
                form.number(ui, root, "Steering Wheel Max°", "SteeringWheelMaxDegrees", 0.0, Some(6));
                form.integer(ui, root, "Shifting Family", "ShiftingFamily", 0);
                theme::caption(ui, "FH6: 1 = H-pattern, 0 = absent", 12.0);
                if root.attribute("ShiftingFamily") == Some("0") {
                    root.remove("ShiftingFamily");
                }
                theme::line(ui);
                let new = || Node::new("Bone").with("Version", "103").with("Name", "bone_name");
                child_list(ui, form, root, ("Bones", "Bone"), selected, new, |n| {
                    let offset = ["OffsetX", "OffsetY", "OffsetZ"].map(|a| n.value(a).unwrap_or("0").to_owned());
                    (n.value("Name").unwrap_or("").to_owned(), offset.join("  "))
                });
            });
            return;
        }
        let Some(bone) = selected.and_then(|i| root.children.get_mut(i)) else {
            ui.label("Select a bone");
            return;
        };
        scroll(ui, "anchor-form", |ui| {
            ui.label(strong("Selected Bone", 16.0));
            form.text(ui, bone, "Bone Name", "Name", "bone_name");
            form.numbers(ui, bone, "Offset", &[("X", "OffsetX", 0.0), ("Y", "OffsetY", 0.0), ("Z", "OffsetZ", 0.0)]);
            form.numbers(ui, bone, "Rotation", &[("X", "RotX", 0.0), ("Y", "RotY", 0.0), ("Z", "RotZ", 0.0)]);
            form.numbers(ui, bone, "Scale", &[("X", "ScaleX", 0.0), ("Y", "ScaleY", 0.0), ("Z", "ScaleZ", 0.0)]);
        });
    });
}

// ---------------------------------------------------------------- locators

/// All locators in the file, wherever they are.
fn collect_locators<'a>(node: &'a mut Node, out: &mut Vec<&'a mut Node>) {
    for child in &mut node.children {
        if child.name == "Locator" { out.push(child) } else { collect_locators(child, out) }
    }
}

fn locators(ui: &mut Ui, form: &mut Form, root: &mut Node, selected: &mut Option<usize>, search: &mut String) {
    let mut list = Vec::new();
    collect_locators(root, &mut list);
    let name = |n: &Node| n.child("Name").and_then(|c| c.attribute("value").or(Some(c.text.trim()))).unwrap_or("").to_owned();
    kit::columns(ui, &[1.0, 2.0], |ui, column| {
        if column == 0 {
            ui.label(strong("Locators", 14.0));
            kit::search_field(ui, search, "Search by name...");
            let term = search.trim().to_lowercase();
            let shown: Vec<usize> = (0..list.len()).filter(|&i| name(list[i]).to_lowercase().contains(&term)).collect();
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, 42.0, shown.len(), |ui, rows| {
                for &i in &shown[rows] {
                    let bone = list[i].child("AttachToBone").and_then(|b| b.attribute("BoneName")).unwrap_or("");
                    if kit::list_row(ui, *selected == Some(i), &name(list[i]), bone).clicked() {
                        *selected = Some(i);
                    }
                }
            });
            return;
        }
        let Some(locator) = selected.and_then(|i| list.get_mut(i)) else {
            ui.label("Select a locator");
            return;
        };
        scroll(ui, "locator", |ui| {
            kit::heading(ui, "Identity");
            form.text(ui, locator.child_or_new("Name"), "Name", "value", "");
            for (label, element) in [("GUID", "GUID"), ("Src GUID", "SrcGUID")] {
                let value = locator.child(element).and_then(|c| c.attribute("value")).unwrap_or("").to_owned();
                row(ui, LABEL, label, |ui| ui.add(egui::Label::new(RichText::new(value).monospace()).selectable(true)));
            }
            kit::heading(ui, "Attach To Bone");
            let bone = locator.child_or_new("AttachToBone");
            form.text(ui, bone, "Bone Name", "BoneName", "");
            form.integer(ui, bone, "Snap", "Snap", 0);
            kit::heading(ui, "Upgrade Info");
            let upgrade = locator.child_or_new("UpgradeInfo");
            form.integer(ui, upgrade, "Is Upgradable", "IsUpgradable", 0);
            form.text(ui, upgrade, "Part Type", "PartType", "");
            form.integer(ui, upgrade, "Upgrade Level", "UpgradeLevel", 0);
            form.integer(ui, upgrade, "Part ID", "PartId", -1);
            form.integer(ui, upgrade, "Parent Upgrade ID", "ParentUpgradeId", -1);
            kit::heading(ui, "Scene Transform (4×4 Matrix)");
            let matrix = locator.child_or_new("SceneTransform");
            for r in 1..=4 {
                ui.horizontal(|ui| {
                    for c in 1..=4 {
                        let default = if r == c { 1.0 } else { 0.0 };
                        form.field(ui, matrix, &format!("value._{r}{c}"), default, Some(6), 110.0);
                    }
                });
            }
        });
    });
}

// ---------------------------------------------------------------- Autovista pins

fn new_pin() -> Node {
    let mut pin = Node::new("PointOfInterest").with("Name", "NewPOI").with("IconPath", "Pin_Icon");
    pin = pin.with("IconType", "CarInteraction").with("TutorialAudioID", " ").with("TutorialTextID", " ");
    pin.children.push(Node::new("PreConditions"));
    let mut visibility = Node::new("Visibility").with("Enabled", "1").with("Locator", "");
    let zero = "0.000000";
    visibility.children.push(Node::new("Pos").with("X", zero).with("Y", zero).with("Z", zero));
    for name in ["Axis", "Apex", "ActiveApex", "MidApex"] {
        visibility.children.push(Node::new(name).with("Yaw", zero).with("Pitch", zero));
    }
    visibility.children.push(Node::new("Distance").with("NearRadius", zero).with("MidRadius", zero).with("FarRadius", zero));
    pin.children.push(visibility);
    let action = Node::new("Action").with("Cinematic", " ").with("ShouldHideUI", "0").with("RestoreAnimationState", "0");
    let mut action = action.with("FadeOutUITransition", "0").with("SceneName", " ");
    let view = Node::new("SetView").with("Name", " ").with("TransitionLocator", " ");
    let view = ["x", "y", "z", "w"].iter().fold(view, |v, a| v.with(&format!("TransitionPoint.{a}"), zero));
    action.children.push(view);
    pin.children.push(action);
    pin.children.push(Node::new("PostConditions"));
    pin
}

/// `first` is the selected view, `second` the selected point of interest.
fn pins(ui: &mut Ui, form: &mut Form, root: &mut Node, view: &mut Option<usize>, pin: &mut Option<usize>) {
    const XYZ: [(&str, &str, f64); 3] = [("X", "X", 0.0), ("Y", "Y", 0.0), ("Z", "Z", 0.0)];
    const ANGLES: [(&str, &str, f64); 2] = [("Yaw", "Yaw", 0.0), ("Pitch", "Pitch", 0.0)];
    kit::columns(ui, &[1.2, 2.0], |ui, column| {
        if column == 0 {
            scroll(ui, "pins-list", |ui| {
                form.text(ui, root, "Template", "Template", "Default");
                theme::line(ui);
                let views = root.child_or_new("Views");
                let new = || {
                    let mut view = Node::new("View").with("Name", "NewView").with("Locator", "");
                    view.children.push(Node::new("Pos").with("X", "0.000000").with("Y", "0.000000").with("Z", "0.000000"));
                    view
                };
                child_list(ui, form, views, ("Views", "View"), view, new, |n| (n.value("Name").unwrap_or("").to_owned(), String::new()));
                if let Some(node) = view.and_then(|i| views.children.get_mut(i)) {
                    kit::heading(ui, "Selected View");
                    form.text(ui, node, "Name", "Name", "");
                    form.text(ui, node, "Guid", "Guid", "");
                    form.text(ui, node, "Locator", "Locator", "");
                    form.numbers(ui, node.child_or_new("Pos"), "Pos X/Y/Z", &XYZ);
                    optional_numbers(ui, form, node, "Direction", "Dir Yaw", &[("", "Yaw", 0.0)]);
                    optional_numbers(ui, form, node, "Size", "Size Width", &[("", "Width", 0.1)]);
                    optional_numbers(ui, form, node, "Limits", "Yaw Min/Max", &[("Min", "MinYaw", -360.0), ("Max", "MaxYaw", 360.0)]);
                    optional_numbers(ui, form, node, "Limits", "Pitch Min/Max", &[("Min", "MinPitch", -360.0), ("Max", "MaxPitch", 360.0)]);
                }
                theme::line(ui);
                child_list(ui, form, root, ("Points of Interest", "PointOfInterest"), pin, new_pin, |n| {
                    let kind = n.attribute("Type").unwrap_or("Pin");
                    (n.value("Name").unwrap_or("").to_owned(), format!("{kind}  ·  {}", n.attribute("OverrideMode").unwrap_or("Add")))
                });
            });
            return;
        }
        let Some(node) = pin.and_then(|i| root.children.get_mut(i)).filter(|n| n.name == "PointOfInterest") else {
            ui.label("Select a point of interest");
            return;
        };
        scroll(ui, "pin-form", |ui| {
            kit::heading(ui, "Identity");
            form.text(ui, node, "Name", "Name", "");
            form.choice(ui, node, "Override Mode", "OverrideMode", "Add", &["Add", "Replace", "Remove"]);
            form.choice(ui, node, "Type", "Type", "Pin", &["Pin", "Space"]);
            form.text(ui, node, "Icon", "Icon", "Optional override icon");
            form.text(ui, node, "Icon Path", "IconPath", "Pin_Icon");
            form.choice(ui, node, "Icon Type", "IconType", "None", &["None", "CarInteraction", "Tour", "Community", "Customize"]);
            form.text(ui, node, "Tutorial Audio ID", "TutorialAudioID", "");
            form.text(ui, node, "Tutorial Text ID", "TutorialTextID", "");
            kit::heading(ui, "Flags");
            for (label, name) in [
                ("PG Pin", "PGPin"),
                ("Autovista Lite", "AutovistaLite"),
                ("Is Actionable", "IsActionable"),
                ("Handles Back", "HandlesBack"),
                ("Handles Engine Off", "HandlesEngineOff"),
                ("Handles Explode", "HandlesExplode"),
                ("Handles Implode", "HandlesImplode"),
            ] {
                form.flag(ui, node, label, name, false);
            }
            if node.attribute("Type") == Some("Space") {
                kit::heading(ui, "Space Properties");
                form.number(ui, node, "Controller Angle", "SpaceControllerAngle", 0.0, Some(6));
                form.number(ui, node, "Angle Error", "SpaceControllerAngleError", 0.0, Some(6));
            }

            kit::heading(ui, "Visibility");
            let v = node.child_or_new("Visibility");
            form.flag(ui, v, "Enabled", "Enabled", true);
            form.flag(ui, v, "Instant Select", "InstantSelect", false);
            form.number(ui, v, "Icon Scale", "IconScale", 1.0, Some(6));
            form.text(ui, v, "Locator", "Locator", "");
            form.numbers(ui, v.child_or_new("Pos"), "Pos X/Y/Z", &XYZ);
            for (label, name) in [("Axis Yaw/Pitch", "Axis"), ("Apex Yaw/Pitch", "Apex"), ("Active Apex", "ActiveApex"), ("Mid Apex", "MidApex")] {
                ui.push_id(name, |ui| form.numbers(ui, v.child_or_new(name), label, &ANGLES));
            }
            let distance = [("Near", "NearRadius", 0.0), ("Mid", "MidRadius", 0.0), ("Far", "FarRadius", 0.0)];
            form.numbers(ui, v.child_or_new("Distance"), "Distance", &distance);
            for (label, name, numbers) in [
                ("Has Camera", "Camera", &[("FOV Scale", "FOVScale", 0.0), ("Walk Speed", "WalkSpeedScale", 0.0)][..]),
                ("Has LookAt", "LookAt", &[("Ht Boost", "HeightBoost", 0.0), ("Blend", "Blend", 0.0)][..]),
                ("Has Cursor", "Cursor", &[("Min Activate Z", "MinActivateZ", 0.0)][..]),
            ] {
                let mut on = v.child(name).is_some();
                row(ui, LABEL, label, |ui| {
                    if theme::switch(ui, &mut on).changed() {
                        if on {
                            v.children.push(Node::new(name));
                        } else {
                            v.children.retain(|c| c.name != name);
                        }
                        form.note("");
                    }
                });
                if let Some(child) = v.child_mut(name) {
                    form.numbers(ui, child, "", numbers);
                }
            }

            kit::heading(ui, "Action");
            let action = node.child_or_new("Action");
            form.text(ui, action, "Cinematic", "Cinematic", "");
            form.text(ui, action, "Scene Name", "SceneName", "");
            form.flag(ui, action, "Should Hide UI", "ShouldHideUI", false);
            form.flag(ui, action, "Restore Anim State", "RestoreAnimationState", false);
            form.flag(ui, action, "FadeOut UI Trans.", "FadeOutUITransition", false);
            let set_view = action.child_or_new("SetView");
            form.text(ui, set_view, "Set View Name", "Name", "");
            form.text(ui, set_view, "Set View Locator", "TransitionLocator", "");
            let point = ["x", "y", "z", "w"].map(|a| format!("TransitionPoint.{a}"));
            let point = [("X", &point[0]), ("Y", &point[1]), ("Z", &point[2]), ("W", &point[3])].map(|(t, n)| (t, n.as_str(), 0.0));
            form.numbers(ui, set_view, "Transition X/Y/Z/W", &point);
            if let Some(required) = action.child("Requires") {
                let names: Vec<&str> = required.elements().filter_map(|p| p.value("Name")).collect();
                row(ui, LABEL, "Required POIs", |ui| ui.label(names.join(", ")));
            }
            for (title, name) in [("Pre-Conditions", "PreConditions"), ("Post-Conditions", "PostConditions")] {
                ui.push_id(name, |ui| conditions(ui, form, node.child_or_new(name), title));
            }
        });
    });
}

/// Numbers of a child element that is only written once a value differs from its default.
fn optional_numbers(ui: &mut Ui, form: &mut Form, parent: &mut Node, element: &str, label: &str, names: &[(&str, &str, f64)]) {
    let mut child = parent.child(element).cloned().unwrap_or_else(|| Node::new(element));
    let before = child.clone();
    form.numbers(ui, &mut child, label, names);
    if child != before {
        *parent.child_or_new(element) = child;
    }
}

fn conditions(ui: &mut Ui, form: &mut Form, list: &mut Node, title: &str) {
    ui.horizontal(|ui| {
        ui.label(strong(title, 14.0));
        if theme::button(ui, icon::PLUS, "", Kind::Ghost).on_hover_text("Add condition").clicked() {
            list.children.push(Node::new("Set").with("State", "NewState"));
            form.note("");
        }
    });
    let mut remove = None;
    for (i, condition) in list.children.iter_mut().enumerate().filter(|(_, c)| c.name == "Set" || c.name == "UnSet") {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                let mut set = condition.name == "Set";
                if theme::switch(ui, &mut set).changed() {
                    condition.name = if set { "Set" } else { "UnSet" }.into();
                    form.note("");
                }
                ui.add_sized(vec2(46.0, 20.0), egui::Label::new(if set { "Set" } else { "UnSet" }));
                let mut state = condition.value("State").unwrap_or("").to_owned();
                if text_field(ui, &mut state, 240.0, "State name") {
                    condition.set_value("State", state);
                    form.note(&format!("{title}{i}"));
                }
                if theme::button(ui, icon::TRASH, "", Kind::Ghost).on_hover_text("Delete this condition").clicked() {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        list.children.remove(i);
        form.note("");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locator_brackets_stay_plain() {
        let root = xml::parse("<CarLocators><Locator><AttachToBone BoneName=\"<root>\"/></Locator></CarLocators>").unwrap();
        assert_eq!(detect(&root), Some(Type::Locators));
        assert!(plain_brackets(&root.to_text("  ")).contains("BoneName=\"<root>\""));
    }

    #[test]
    fn numbers_keep_the_style_of_their_file() {
        assert_eq!((format_number(0.1, None), format_number(0.5, Some(6))), ("0.1".into(), "0.500000".into()));
        let pin = new_pin();
        assert_eq!(xml::parse(&pin.to_text(" ")).unwrap(), pin);
    }
}
