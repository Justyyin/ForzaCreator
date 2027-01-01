//! Pictures for the menu of the game: the rim, a color behind it and texts.

use crate::{
    kit,
    theme::{self, Kind, caption, strong},
};
use eframe::egui::{self, Color32, Ui};
use egui_phosphor::regular as icon;
use torqsmith_formats::texture::Image;
use skrifa::{
    FontRef, MetadataProvider,
    instance::Size,
    outline::{DrawSettings, OutlinePen},
};

#[derive(Clone, PartialEq)]
pub struct Label {
    pub text: String,
    pub color: [u8; 3],
    /// Height of the letters and middle of the text, as a share of the picture
    pub size: f32,
    pub place: [f32; 2],
    /// Width of the dark or light line around the letters, as a share of their height
    pub outline: f32,
    pub outline_color: [u8; 3],
}

impl Default for Label {
    fn default() -> Self {
        Self { text: "MY RIM".into(), color: [255; 3], size: 0.12, place: [0.5, 0.9], outline: 0.08, outline_color: [0; 3] }
    }
}

/// The window "Compose"
pub struct Composer {
    /// Picture of the rim; transparent where nothing is
    base: Image,
    background: Option<[u8; 3]>,
    /// Size and place of the rim
    zoom: f32,
    shift: [f32; 2],
    labels: Vec<Label>,
    shown: Option<egui::TextureHandle>,
}

/// Lines of the letters, already straightened
#[derive(Default)]
struct Lines {
    edges: Vec<[f32; 4]>,
    start: [f32; 2],
    at: [f32; 2],
    offset: [f32; 2],
}

impl Lines {
    fn to(&mut self, x: f32, y: f32) {
        let next = [x + self.offset[0], self.offset[1] - y];
        self.edges.push([self.at[0], self.at[1], next[0], next[1]]);
        self.at = next;
    }
    /// The last point in the space of the letter
    fn pen(&self) -> [f32; 2] {
        [self.at[0] - self.offset[0], self.offset[1] - self.at[1]]
    }
}

impl OutlinePen for Lines {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = [x + self.offset[0], self.offset[1] - y];
        self.start = self.at;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let [ax, ay] = self.pen();
        for i in 1..=8 {
            let (t, s) = (i as f32 / 8.0, 1.0 - i as f32 / 8.0);
            self.to(s * s * ax + 2.0 * s * t * cx + t * t * x, s * s * ay + 2.0 * s * t * cy + t * t * y);
        }
    }
    fn curve_to(&mut self, cx: f32, cy: f32, dx: f32, dy: f32, x: f32, y: f32) {
        let [ax, ay] = self.pen();
        for i in 1..=10 {
            let (t, s) = (i as f32 / 10.0, 1.0 - i as f32 / 10.0);
            let mix = |a: f32, b: f32, c: f32, d: f32| s * s * s * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t * t * t * d;
            self.to(mix(ax, cx, dx, x), mix(ay, cy, dy, y));
        }
    }
    fn close(&mut self) {
        let [x, y] = self.start;
        self.edges.push([self.at[0], self.at[1], x, y]);
        self.at = self.start;
    }
}

/// Lines of a text around its middle
fn letters(text: &str, height: f32, middle: [f32; 2]) -> Option<Vec<[f32; 4]>> {
    letters_of(theme::FONT, text, height, middle)
}

/// The same with any font
pub(crate) fn letters_of(font: &[u8], text: &str, height: f32, middle: [f32; 2]) -> Option<Vec<[f32; 4]>> {
    let font = FontRef::new(font).ok()?;
    let place = font.axes().location([("wght", 700.0)]);
    let size = Size::new(height);
    let (metrics, glyphs, map) = (font.glyph_metrics(size, &place), font.outline_glyphs(), font.charmap());
    let ids: Vec<_> = text.chars().map(|c| map.map(c).unwrap_or_default()).collect();
    let width: f32 = ids.iter().filter_map(|id| metrics.advance_width(*id)).sum();
    // Capital letters of the font are 0.73 high.
    let mut lines = Lines { offset: [middle[0] - width / 2.0, middle[1] + height * 0.365], ..Lines::default() };
    for id in ids {
        if let Some(glyph) = glyphs.get(id) {
            glyph.draw(DrawSettings::unhinted(size, &place), &mut lines).ok()?;
        }
        lines.offset[0] += metrics.advance_width(id).unwrap_or_default();
    }
    Some(lines.edges)
}

/// How much of every pixel lies inside the lines
pub(crate) fn cover(edges: &[[f32; 4]], width: usize, height: usize) -> Vec<f32> {
    const STEPS: usize = 4;
    let mut out = vec![0.0; width * height];
    for row in 0..height * STEPS {
        let y = (row as f32 + 0.5) / STEPS as f32;
        let mut hits: Vec<(f32, i32)> = edges
            .iter()
            .filter(|e| (e[1] <= y) != (e[3] <= y))
            .map(|e| (e[0] + (y - e[1]) / (e[3] - e[1]) * (e[2] - e[0]), if e[3] > e[1] { 1 } else { -1 }))
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        for pair in hits.windows(2) {
            winding += pair[0].1;
            if winding == 0 {
                continue;
            }
            let (from, to) = (pair[0].0.clamp(0.0, width as f32), pair[1].0.clamp(0.0, width as f32));
            for x in from as usize..(to.ceil() as usize).min(width) {
                let share = (to.min(x as f32 + 1.0) - from.max(x as f32)).max(0.0);
                out[row / STEPS * width + x] += share / STEPS as f32;
            }
        }
    }
    out.iter_mut().for_each(|v| *v = v.min(1.0));
    out
}

/// Makes the covered area wider by a radius.
fn grow(cover: &[f32], width: usize, height: usize, radius: f32) -> Vec<f32> {
    let reach = radius.ceil() as isize;
    let near: Vec<(isize, isize, f32)> = (-reach..=reach)
        .flat_map(|y| (-reach..=reach).map(move |x| (x, y, (radius + 0.5 - ((x * x + y * y) as f32).sqrt()).clamp(0.0, 1.0))))
        .filter(|n| n.2 > 0.0)
        .collect();
    let mut out = vec![0.0f32; cover.len()];
    for y in 0..height as isize {
        for x in 0..width as isize {
            let value = cover[y as usize * width + x as usize];
            if value > 0.0 {
                for (dx, dy, share) in &near {
                    let (px, py) = (x + dx, y + dy);
                    if (0..width as isize).contains(&px) && (0..height as isize).contains(&py) {
                        let target = &mut out[py as usize * width + px as usize];
                        *target = target.max(value * share);
                    }
                }
            }
        }
    }
    out
}

pub(crate) fn blend(pixel: &mut [u8], color: [u8; 3], share: f32) {
    let old = f32::from(pixel[3]) / 255.0;
    let all = share + old * (1.0 - share);
    if all <= 0.0 {
        return;
    }
    for i in 0..3 {
        pixel[i] = ((f32::from(color[i]) * share + f32::from(pixel[i]) * old * (1.0 - share)) / all).round() as u8;
    }
    pixel[3] = (all * 255.0).round() as u8;
}

/// Puts everything into one square picture.
fn compose(base: &Image, background: Option<[u8; 3]>, zoom: f32, shift: [f32; 2], labels: &[Label], side: u32) -> Option<Image> {
    let mut rgba = match background {
        Some([r, g, b]) => [r, g, b, 255].repeat((side * side) as usize),
        None => vec![0; (side * side * 4) as usize],
    };
    let source = image::RgbaImage::from_raw(base.width, base.height, base.rgba.clone())?;
    let scale = side as f32 / base.width.max(base.height) as f32 * zoom;
    let size = [base.width, base.height].map(|v| ((v as f32 * scale).round() as u32).clamp(1, side * 4));
    let small = image::imageops::resize(&source, size[0], size[1], image::imageops::FilterType::Triangle);
    let corner = [0, 1].map(|i| ((side as f32 - size[i] as f32) / 2.0 + shift[i] * side as f32).round() as i64);
    for (x, y, p) in small.enumerate_pixels() {
        let (x, y) = (i64::from(x) + corner[0], i64::from(y) + corner[1]);
        if (0..i64::from(side)).contains(&x) && (0..i64::from(side)).contains(&y) {
            let at = (y as usize * side as usize + x as usize) * 4;
            blend(&mut rgba[at..at + 4], [p[0], p[1], p[2]], f32::from(p[3]) / 255.0);
        }
    }
    let (width, full) = (side as usize, side as f32);
    for label in labels.iter().filter(|l| !l.text.trim().is_empty()) {
        let height = label.size * full / 0.73;
        let covered = cover(&letters(&label.text, height, label.place.map(|v| v * full))?, width, width);
        if label.outline > 0.0 {
            for (i, share) in grow(&covered, width, width, label.outline * label.size * full).into_iter().enumerate() {
                blend(&mut rgba[i * 4..i * 4 + 4], label.outline_color, share);
            }
        }
        for (i, share) in covered.into_iter().enumerate().filter(|c| c.1 > 0.0) {
            blend(&mut rgba[i * 4..i * 4 + 4], label.color, share);
        }
    }
    Some(Image { width: side, height: side, rgba })
}

impl Composer {
    pub fn new(base: Image) -> Self {
        Self { base, background: None, zoom: 1.0, shift: [0.0; 2], labels: vec![Label::default()], shown: None }
    }

    /// Returns the finished picture, or `Some(None)` when the window was closed.
    pub fn show(&mut self, ctx: &egui::Context, can_install: bool, error: &mut Option<String>) -> Option<Option<Image>> {
        let (mut open, mut done, mut changed) = (true, None, self.shown.is_none());
        egui::Window::new("Compose the menu picture").open(&mut open).default_width(640.0).resizable(false).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                if let Some(picture) = &self.shown {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(300.0, 300.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 8.0, Color32::from_gray(45));
                    let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    ui.painter().image(picture.id(), rect, whole, Color32::WHITE);
                }
                ui.vertical(|ui| {
                    changed |= self.fields(ui, error);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(can_install, |ui| {
                            if theme::button(ui, icon::CHECK, "Use in the game", Kind::Accent).clicked() {
                                done = compose(&self.base, self.background, self.zoom, self.shift, &self.labels, 512).map(Some);
                            }
                        });
                        if theme::button(ui, icon::EXPORT, "Save as PNG", Kind::Standard).clicked()
                            && let Some(path) = kit::pick_save("rim.png", "Picture", "png")
                            && let Some(picture) = compose(&self.base, self.background, self.zoom, self.shift, &self.labels, 512)
                        {
                            let result = picture.to_png().map_err(|e| e.to_string()).and_then(|d| kit::write_file(&path, &d));
                            *error = result.err();
                        }
                    });
                    if !can_install {
                        caption(ui, "Upgrade_Parts.zip was not found in the game folder.", 11.0);
                    }
                });
            });
        });
        if changed && let Some(p) = compose(&self.base, self.background, self.zoom, self.shift, &self.labels, 256) {
            let pixels = egui::ColorImage::from_rgba_unmultiplied([p.width as usize, p.height as usize], &p.rgba);
            self.shown = Some(ctx.load_texture("composed", pixels, egui::TextureOptions::LINEAR));
        }
        if open { done } else { Some(None) }
    }

    fn fields(&mut self, ui: &mut Ui, error: &mut Option<String>) -> bool {
        let before = (self.background, self.zoom, self.shift, self.labels.clone());
        let mut changed = false;
        ui.horizontal(|ui| {
            let mut on = self.background.is_some();
            if ui.checkbox(&mut on, "Background").changed() {
                self.background = on.then_some([30, 30, 34]);
            }
            if let Some(color) = &mut self.background {
                ui.color_edit_button_srgb(color);
            }
            if theme::button(ui, icon::IMAGE, "Other picture", Kind::Ghost).clicked()
                && let Some(path) = kit::pick("Pictures", &["png", "jpg", "jpeg", "tga", "bmp", "webp"])
            {
                match image::open(&path) {
                    Ok(p) => {
                        let p = p.into_rgba8();
                        self.base = Image { width: p.width(), height: p.height(), rgba: p.into_raw() };
                        changed = true;
                    }
                    Err(e) => *error = Some(e.to_string()),
                }
            }
        });
        let share = |ui: &mut Ui, text: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>| {
            kit::row(ui, 80.0, text, |ui| ui.add(egui::Slider::new(value, range).max_decimals(2)));
        };
        share(ui, "Size", &mut self.zoom, 0.2..=3.0);
        share(ui, "Left / right", &mut self.shift[0], -0.5..=0.5);
        share(ui, "Up / down", &mut self.shift[1], -0.5..=0.5);
        let mut remove = None;
        for (i, label) in self.labels.iter_mut().enumerate() {
            theme::line(ui);
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.label(strong(format!("Text {}", i + 1), 13.0));
                    kit::text_field(ui, &mut label.text, 150.0, "Text");
                    ui.color_edit_button_srgb(&mut label.color);
                    ui.color_edit_button_srgb(&mut label.outline_color).on_hover_text("Color of the outline");
                    if theme::button(ui, icon::X, "", Kind::Ghost).clicked() {
                        remove = Some(i);
                    }
                });
                share(ui, "Height", &mut label.size, 0.03..=0.5);
                share(ui, "Left / right", &mut label.place[0], 0.0..=1.0);
                share(ui, "Up / down", &mut label.place[1], 0.0..=1.0);
                share(ui, "Outline", &mut label.outline, 0.0..=0.3);
            });
        }
        if let Some(i) = remove {
            self.labels.remove(i);
        }
        if self.labels.len() < 4 && theme::button(ui, icon::PLUS, "Add text", Kind::Ghost).clicked() {
            self.labels.push(Label { place: [0.5, 0.12], ..Label::default() });
        }
        changed || before != (self.background, self.zoom, self.shift, self.labels.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_drawn_over_the_picture() {
        let base = Image { width: 2, height: 2, rgba: vec![0; 16] };
        let label = Label { text: "I".into(), color: [255, 0, 0], size: 0.5, place: [0.5, 0.5], outline: 0.1, outline_color: [0, 0, 255] };
        let p = compose(&base, Some([10, 10, 10]), 1.0, [0.0; 2], &[label], 128).unwrap();
        let at = |x: usize, y: usize| <[u8; 4]>::try_from(&p.rgba[(y * 128 + x) * 4..][..4]).unwrap();
        // The letter I is a bar in the middle, half as high as the picture.
        assert_eq!((at(64, 64), at(64, 36), at(5, 5)), ([255, 0, 0, 255], [255, 0, 0, 255], [10, 10, 10, 255]));
        assert_eq!(at(64, 20), [10, 10, 10, 255]);
        let beside = (64..100).find(|x| at(*x, 64) == [0, 0, 255, 255]);
        assert!(beside.is_some_and(|x| x < 80), "{beside:?}");
    }
}
