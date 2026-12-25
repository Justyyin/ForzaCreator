//! Look of the app: colors and shapes of macOS, and the controls built from them. Dark is the default.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, Role, pos2, vec2,
};
use std::sync::Arc;

pub struct Accent {
    pub name: &'static str,
    base: [u8; 3],
}

/// The six colors offered in the settings.
pub const ACCENTS: [Accent; 6] = [
    Accent { name: "Red", base: [0xFF, 0x45, 0x3A] },
    Accent { name: "Grey", base: [0x7C, 0x7C, 0x82] },
    Accent { name: "Blue", base: [0x0A, 0x84, 0xFF] },
    Accent { name: "Green", base: [0x30, 0xB1, 0x58] },
    Accent { name: "Orange", base: [0xFF, 0x8C, 0x0A] },
    Accent { name: "Purple", base: [0xBF, 0x5A, 0xF2] },
];

impl Accent {
    pub fn find(name: &str) -> &'static Self {
        ACCENTS.iter().find(|a| a.name == name).unwrap_or(&ACCENTS[2])
    }
    pub fn base(&self) -> Color32 {
        self.mix(0, 0.0)
    }
    fn mix(&self, other: u8, amount: f32) -> Color32 {
        let [r, g, b] = self.base.map(|c| (c as f32 + (other as f32 - c as f32) * amount).round() as u8);
        Color32::from_rgb(r, g, b)
    }
}

/// Theme colors.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// Tint of the sidebar over the backdrop
    pub window: Color32,
    /// Solid color for what floats above other content
    pub layer: Color32,
    /// Glass panels
    pub layer_alt: Color32,
    pub card: Color32,
    pub card_stroke: Color32,
    pub divider: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub control_stroke: Color32,
    pub subtle: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub tertiary: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub on_accent: Color32,
    pub success: Color32,
    pub critical: Color32,
    pub hero_highlight: Color32,
}

impl Palette {
    fn new(dark: bool, accent: &Accent) -> Self {
        let white = Color32::from_white_alpha;
        let black = Color32::from_black_alpha;
        let hero_highlight = accent.mix(255, 0.5);
        if dark {
            Self {
                dark,
                window: white(0x0B),
                layer: Color32::from_rgb(0x28, 0x28, 0x2A),
                layer_alt: white(0x0F),
                card: white(0x12),
                card_stroke: white(0x20),
                divider: white(0x18),
                control: white(0x18),
                control_hover: white(0x24),
                control_stroke: Color32::TRANSPARENT,
                subtle: white(0x12),
                text: Color32::from_rgb(0xF2, 0xF2, 0xF4),
                secondary: Color32::from_rgb(0xA0, 0xA0, 0xA7),
                tertiary: Color32::from_rgb(0x74, 0x74, 0x7B),
                accent: accent.mix(0, 0.0),
                accent_text: accent.mix(255, 0.25),
                on_accent: Color32::WHITE,
                success: Color32::from_rgb(0x30, 0xD1, 0x58),
                critical: Color32::from_rgb(0xFF, 0x69, 0x61),
                hero_highlight,
            }
        } else {
            Self {
                dark,
                window: white(0x50),
                layer: Color32::from_rgb(0xFA, 0xFA, 0xFC),
                layer_alt: white(0x78),
                card: white(0x90),
                card_stroke: white(0xD0),
                divider: black(0x18),
                control: black(0x0E),
                control_hover: black(0x18),
                control_stroke: Color32::TRANSPARENT,
                subtle: black(0x0C),
                text: Color32::from_rgb(0x1D, 0x1D, 0x1F),
                secondary: Color32::from_rgb(0x6E, 0x6E, 0x73),
                tertiary: Color32::from_rgb(0x98, 0x98, 0x9D),
                accent: accent.mix(0, 0.05),
                accent_text: accent.mix(0, 0.2),
                on_accent: Color32::WHITE,
                success: Color32::from_rgb(0x24, 0x8A, 0x3D),
                critical: Color32::from_rgb(0xD7, 0x00, 0x15),
                hero_highlight,
            }
        }
    }
}

fn palette_id() -> egui::Id {
    egui::Id::unique("forzacreator-palette")
}

pub fn palette(ui: &Ui) -> Palette {
    ui.ctx().data(|d| d.get_temp(palette_id())).unwrap_or_else(|| Palette::new(true, &ACCENTS[2]))
}

/// `theme` is "System", "Light" or "Dark".
pub fn apply(ctx: &egui::Context, theme: &str, accent: &str) {
    let preference = match theme {
        "Light" => egui::ThemePreference::Light,
        "Dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    };
    ctx.set_theme(preference);
    let p = Palette::new(ctx.theme() == egui::Theme::Dark, Accent::find(accent));
    ctx.data_mut(|d| d.insert_temp(palette_id(), p));

    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.override_text_color = Some(p.text);
        v.weak_text_color = Some(p.secondary);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = if p.dark { Color32::from_rgba_unmultiplied(0x26, 0x26, 0x28, 0xFB) } else { Color32::from_rgba_unmultiplied(0xFB, 0xFB, 0xFD, 0xF4) };
        v.window_shadow = egui::Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(110) };
        v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(90) };
        v.window_stroke = Stroke::new(1.0, p.card_stroke);
        v.window_corner_radius = CornerRadius::same(16);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = if p.dark { Color32::from_black_alpha(0x50) } else { Color32::from_white_alpha(0xB0) };
        v.faint_bg_color = p.subtle;
        v.hyperlink_color = p.accent_text;
        v.selection.bg_fill = p.accent;
        v.selection.stroke = Stroke::new(1.0, p.on_accent);
        v.slider_trailing_fill = true;
        let states = [
            (&mut v.widgets.noninteractive, Color32::TRANSPARENT, p.divider),
            (&mut v.widgets.inactive, p.control, p.control_stroke),
            (&mut v.widgets.hovered, p.control_hover, p.control_stroke),
            (&mut v.widgets.active, p.control, p.control_stroke),
            (&mut v.widgets.open, p.control_hover, p.control_stroke),
        ];
        for (state, fill, stroke) in states {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, stroke);
            state.fg_stroke = Stroke::new(1.0, p.text);
            state.corner_radius = CornerRadius::same(RADIUS);
            state.expansion = 0.0;
        }
        style.spacing.button_padding = vec2(11.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.icon_width = 16.0;
        style.spacing.icon_width_inner = 10.0;
        style.spacing.menu_margin = Margin::same(4);
        style.interaction.selectable_labels = false;
        use egui::TextStyle::*;
        style.text_styles = [
            (Small, FontId::proportional(11.0)),
            (Body, FontId::proportional(13.0)),
            (Button, FontId::proportional(13.0)),
            (Heading, FontId::new(20.0, semibold())),
            (Monospace, FontId::monospace(12.0)),
        ]
        .into();
    });
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}
pub fn light() -> FontFamily {
    FontFamily::Name("light".into())
}

/// Inter is close to Apple's font and may be passed on; Apple's own may not.
#[cfg(not(target_os = "macos"))]
const BUNDLED: Option<&[u8]> = Some(include_bytes!("../assets/fonts/Inter-Variable.ttf"));
#[cfg(target_os = "macos")]
const BUNDLED: Option<&[u8]> = None;

/// Fonts with Chinese, Japanese and Korean characters.
const OTHER_SCRIPTS: [&str; 5] = [
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
];

/// San Francisco on a Mac, read from the system, and Inter elsewhere. The icons are from Phosphor.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let mut fallback = fonts.families[&FontFamily::Proportional].clone();

    let system = std::fs::read("/System/Library/Fonts/SFNS.ttf").ok();
    let families = [("ui", 400.0), ("semibold", 600.0), ("bold", 700.0), ("light", 300.0)];
    if let Some(data) = system.or_else(|| BUNDLED.map(<[u8]>::to_vec)) {
        for (name, weight) in families {
            let mut data = FontData::from_owned(data.clone());
            data.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", weight)]);
            fonts.font_data.insert(name.into(), Arc::new(data));
        }
    }
    if let Ok(data) = std::fs::read("/System/Library/Fonts/SFNSMono.ttf") {
        fonts.font_data.insert("mono".into(), Arc::new(FontData::from_owned(data)));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    }
    // The game's texts come in many languages.
    let scripts = OTHER_SCRIPTS.iter().find_map(|p| std::fs::read(p).ok());
    if let Some(data) = scripts {
        fonts.font_data.insert("scripts".into(), Arc::new(FontData::from_owned(data)));
        fallback.push("scripts".into());
        fonts.families.entry(FontFamily::Monospace).or_default().push("scripts".into());
    }
    for (name, _) in families {
        let mut list = fallback.clone();
        if fonts.font_data.contains_key(name) {
            list.insert(0, name.into());
        }
        let family = if name == "ui" { FontFamily::Proportional } else { FontFamily::Name(name.into()) };
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------- text

pub fn strong(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, semibold()))
}

/// Grey explanation under a title; wraps.
pub fn caption(ui: &mut Ui, text: impl Into<String>, size: f32) -> Response {
    let color = palette(ui).secondary;
    ui.add(egui::Label::new(RichText::new(text).size(size).color(color)).wrap().halign(egui::Align::LEFT))
}

// ---------------------------------------------------------------- controls

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Standard,
    Accent,
    /// Without a background until the pointer is over it.
    Ghost,
}

/// Corners of buttons, fields and list rows.
pub const RADIUS: u8 = 8;

/// Height of the buttons in the title bar.
pub const COMPACT: f32 = 28.0;

/// Button with an icon in front of its text; either may be empty.
pub fn button(ui: &mut Ui, icon: &str, text: &str, kind: Kind) -> Response {
    sized_button(ui, icon, text, kind, vec2(0.0, 28.0))
}

pub fn sized_button(ui: &mut Ui, icon: &str, text: &str, kind: Kind, min: Vec2) -> Response {
    let p = palette(ui);
    let compact = min.y <= COMPACT;
    let font = FontId::proportional(if compact && min.y < 28.0 { 12.0 } else { 13.0 });
    let icon_size = if compact { 15.0 } else { 16.0 };
    let icon_galley = (!icon.is_empty())
        .then(|| ui.painter().layout_no_wrap(icon.into(), FontId::proportional(icon_size), Color32::PLACEHOLDER));
    let text_galley =
        (!text.is_empty()).then(|| ui.painter().layout_no_wrap(text.into(), font, Color32::PLACEHOLDER));
    let gap = if icon_galley.is_some() && text_galley.is_some() { 8.0 } else { 0.0 };
    let width = icon_galley.as_ref().map_or(0.0, |g| g.size().x) + gap + text_galley.as_ref().map_or(0.0, |g| g.size().x);
    let padding = if compact || text.is_empty() { 8.0 } else { 11.0 };
    let size = vec2((width + padding * 2.0).max(min.x), min.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    if ui.is_rect_visible(rect) {
        let hover = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let faded = |c: Color32, f: f32| if pressed { c.gamma_multiply(f - 0.1) } else if hover { c.gamma_multiply(f) } else { c };
        let (fill, stroke, color) = match kind {
            Kind::Accent => (faded(p.accent, 0.9), Color32::TRANSPARENT, p.on_accent),
            Kind::Standard => (if hover { p.control_hover } else { p.control }, p.control_stroke, p.text),
            Kind::Ghost if hover => (if pressed { p.control_hover } else { p.subtle }, Color32::TRANSPARENT, p.text),
            Kind::Ghost => (Color32::TRANSPARENT, Color32::TRANSPARENT, p.text),
        };
        ui.painter().rect(rect, RADIUS, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        let mut x = rect.center().x - width / 2.0;
        if let Some(galley) = icon_galley {
            let w = galley.size().x;
            ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
            x += w + gap;
        }
        if let Some(galley) = text_galley {
            ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(rect, RADIUS, Stroke::new(3.0, p.accent.gamma_multiply(0.5)), StrokeKind::Outside);
        }
    }
    response
}

/// A button whose click opens a menu.
pub fn menu(ui: &mut Ui, icon: &str, text: &str, height: f32, content: impl FnOnce(&mut Ui)) -> Response {
    let response = sized_button(ui, icon, text, Kind::Ghost, vec2(0.0, height));
    egui::Popup::menu(&response).show(|ui| {
        ui.set_min_width(190.0);
        content(ui);
    });
    response
}

/// Like [`menu`], but stays open while its controls are used.
pub fn flyout(ui: &mut Ui, icon: &str, text: &str, height: f32, content: impl FnOnce(&mut Ui)) -> Response {
    let response = sized_button(ui, icon, text, Kind::Ghost, vec2(0.0, height));
    egui::Popup::menu(&response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(280.0);
        Frame::new().inner_margin(8.0).show(ui, content);
    });
    response
}

/// One line of a menu, full width.
pub fn menu_item(ui: &mut Ui, icon: &str, text: &str) -> Response {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().max(190.0), 26.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    if response.hovered() {
        ui.painter().rect_filled(rect, RADIUS, p.accent);
    }
    let color = if response.hovered() { p.on_accent } else { p.text };
    let middle = rect.left_center();
    ui.painter().text(middle + vec2(10.0, 0.0), Align2::LEFT_CENTER, icon, FontId::proportional(15.0), color);
    ui.painter().text(middle + vec2(36.0, 0.0), Align2::LEFT_CENTER, text, FontId::proportional(13.0), color);
    response
}

/// Something of the Windows version that this version cannot do yet: visible, but switched off.
pub fn missing(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) {
    ui.add_enabled_ui(false, add).inner.on_disabled_hover_text("Not available on Mac and Linux yet");
}

pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 28.0), Sense::hover());
    let color = palette(ui).divider;
    ui.painter().vline(rect.center().x, rect.y_range().shrink(8.0), Stroke::new(1.0, color));
}

pub fn line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, palette(ui).divider);
}

pub fn card<R>(ui: &mut Ui, padding: impl Into<Margin>, content: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ui);
    glass(ui, p.card, 14, padding, content)
}

/// A pane of glass: translucent, with a light edge.
pub fn glass<R>(ui: &mut Ui, fill: Color32, radius: u8, padding: impl Into<Margin>, content: impl FnOnce(&mut Ui) -> R) -> R {
    let edge = palette(ui).card_stroke;
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(radius)
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

/// Plain background of the window. `alpha` lets the blurred desktop through where the system offers that.
pub fn backdrop(ui: &Ui, rect: Rect, alpha: f32) {
    let color = if palette(ui).dark { Color32::from_rgb(0x1A, 0x1A, 0x1C) } else { Color32::from_rgb(0xE4, 0xE4, 0xE7) };
    ui.painter().rect_filled(rect, 0.0, color.gamma_multiply(alpha));
}

/// On/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let p = palette(ui);
    let (rect, mut response) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, ""));
    let t = ui.ctx().animate_bool(response.id, *on);
    let fill = p.control_hover.lerp_to_gamma(p.accent, t);
    ui.painter().rect_filled(rect, 11.0, fill);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    let center = pos2(x, rect.center().y);
    ui.painter().circle_filled(center + vec2(0.0, 0.5), 9.5, Color32::from_black_alpha(50));
    ui.painter().circle_filled(center, 9.0, if ui.is_enabled() { Color32::WHITE } else { Color32::from_gray(190) });
    response
}

/// Drop-down list with the values and their labels. Returns true after a change.
pub fn combo(ui: &mut Ui, id: &str, width: f32, value: &mut String, options: &[(&str, &str)]) -> bool {
    let label = options.iter().find(|o| o.0 == value).map_or(value.as_str(), |o| o.1).to_owned();
    let before = value.clone();
    egui::ComboBox::from_id_salt(id).width(width).selected_text(label).show_ui(ui, |ui| {
        for (key, label) in options {
            ui.selectable_value(value, (*key).to_owned(), *label);
        }
    });
    *value != before
}

/// Title, description and the row of commands on top of a tool page.
pub fn page_header(ui: &mut Ui, title: &str, description: &str, commands: impl FnOnce(&mut Ui)) {
    ui.label(strong(title, 28.0));
    ui.add_space(-4.0);
    caption(ui, description, 14.0);
    ui.add_space(4.0);
    ui.horizontal_wrapped(commands);
    ui.add_space(4.0);
}

/// Icon, title and hint in the middle of an empty page.
pub fn empty_state(ui: &mut Ui, rect: Rect, icon: &str, title: &str, text: &str, hint: &str) {
    let p = palette(ui);
    let c = rect.center();
    ui.painter().text(c - vec2(0.0, 64.0), Align2::CENTER_CENTER, icon, FontId::proportional(48.0), p.tertiary);
    ui.painter().text(c - vec2(0.0, 18.0), Align2::CENTER_CENTER, title, FontId::new(20.0, semibold()), p.text);
    for (y, text, size, color) in [(10.0, text, 14.0, p.secondary), (42.0, hint, 12.0, p.tertiary)] {
        let mut job = egui::text::LayoutJob::simple(
            text.into(),
            FontId::proportional(size),
            color,
            (rect.width() - 40.0).clamp(100.0, 620.0),
        );
        job.halign = egui::Align::Center;
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(c + vec2(0.0, y), galley, color);
    }
}

/// Plain area behind the name of the app.
pub fn hero(ui: &Ui, rect: Rect, corners: CornerRadius) {
    let color = if palette(ui).dark { Color32::from_white_alpha(0x0A) } else { Color32::from_rgb(0x3A, 0x3A, 0x3C) };
    ui.painter().rect_filled(rect, corners, color);
}

/// "ForzaCreator" in its two weights, starting at `at` (left, middle). Returns the width.
pub fn brand(ui: &Ui, at: egui::Pos2, size: f32, color: Color32, highlight: Color32, paint: bool) -> f32 {
    let mut x = at.x;
    for (text, family, color) in [("Forza", bold(), color), ("Creator", light(), highlight)] {
        let galley = ui.painter().layout_no_wrap(text.into(), FontId::new(size, family), color);
        let (w, h) = (galley.size().x, galley.size().y);
        if paint {
            ui.painter().galley(pos2(x, at.y - h / 2.0), galley, color);
        }
        x += w;
    }
    x - at.x
}

pub fn link(ui: &mut Ui, text: &str, size: f32) -> Response {
    let color = palette(ui).accent_text;
    let label = egui::Label::new(RichText::new(text).size(size).color(color)).sense(Sense::click());
    ui.add(label).on_hover_cursor(CursorIcon::PointingHand)
}
