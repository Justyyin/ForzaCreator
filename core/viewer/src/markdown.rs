//! The part of Markdown that the documentation uses.

use crate::theme::{self, palette};
use eframe::egui::{self, Color32, FontFamily, FontId, TextFormat, Ui, text::LayoutJob};

pub fn show(ui: &mut Ui, text: &str) {
    ui.spacing_mut().item_spacing.y = 8.0;
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("```") {
            let code: Vec<&str> = lines.by_ref().take_while(|l| !l.trim().starts_with("```")).collect();
            boxed(ui, |ui| ui.monospace(code.join("\n")));
        } else if let Some(level) = heading(trimmed) {
            ui.add_space(if level < 3 { 14.0 } else { 6.0 });
            let size = [28.0, 20.0, 16.0, 14.0][level.min(4) - 1];
            paragraph(ui, trimmed[level..].trim(), size, theme::semibold());
        } else if trimmed.len() > 2 && trimmed.chars().all(|c| c == '-') {
            theme::line(ui);
        } else if trimmed.starts_with('|') {
            let mut rows = vec![cells(trimmed)];
            while let Some(row) = lines.next_if(|l| l.trim().starts_with('|')) {
                rows.push(cells(row.trim()));
            }
            table(ui, &rows);
        } else if let Some(first) = trimmed.strip_prefix('>') {
            let mut quote = first.trim().to_owned();
            while let Some(next) = lines.next_if(|l| l.trim().starts_with('>')) {
                quote.push(' ');
                quote.push_str(next.trim().trim_start_matches('>').trim());
            }
            boxed(ui, |ui| paragraph(ui, &quote, 14.0, FontFamily::Proportional));
        } else {
            let indent = (line.len() - line.trim_start().len()) as f32 * 6.0;
            let (marker, mut content) = match list_item(trimmed) {
                Some((marker, rest)) => (marker, rest.to_owned()),
                None => (String::new(), trimmed.to_owned()),
            };
            // Lines that belong to the same paragraph
            while let Some(next) = lines.next_if(|l| continues(l)) {
                content.push(' ');
                content.push_str(next.trim());
            }
            if marker.is_empty() {
                paragraph(ui, &content, 14.0, FontFamily::Proportional);
            } else {
                ui.horizontal_top(|ui| {
                    ui.add_space(8.0 + indent);
                    ui.label(marker);
                    ui.vertical(|ui| paragraph(ui, &content, 14.0, FontFamily::Proportional));
                });
            }
        }
    }
}

fn heading(line: &str) -> Option<usize> {
    let level = line.bytes().take_while(|&b| b == b'#').count();
    (level > 0 && line[level..].starts_with(' ')).then_some(level)
}

fn list_item(line: &str) -> Option<(String, &str)> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(("•".into(), rest));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(". ")?;
    (digits > 0).then(|| (format!("{}.", &line[..digits]), rest))
}

fn continues(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty()
        && !line.starts_with(['|', '>'])
        && !line.starts_with("```")
        && !line.starts_with("---")
        && heading(line).is_none()
        && list_item(line).is_none()
}

fn boxed<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) {
    egui::Frame::new().fill(palette(ui).subtle).corner_radius(6).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui)
    });
}

fn cells(row: &str) -> Vec<String> {
    row.trim_matches('|').split('|').map(|c| c.trim().to_owned()).collect()
}

fn table(ui: &mut Ui, rows: &[Vec<String>]) {
    let rows: Vec<_> =
        rows.iter().filter(|r| !r.iter().all(|c| !c.is_empty() && c.chars().all(|c| "-: ".contains(c)))).collect();
    let columns = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let width = ui.available_width() / columns as f32 - 12.0;
    egui::Grid::new(ui.next_auto_id()).num_columns(columns).striped(true).spacing([12.0, 8.0]).show(ui, |ui| {
        for (i, row) in rows.iter().enumerate() {
            let family = if i == 0 { theme::semibold() } else { FontFamily::Proportional };
            for cell in row.iter() {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    paragraph(ui, cell, 13.0, family.clone());
                });
            }
            ui.end_row();
        }
    });
}

fn paragraph(ui: &mut Ui, text: &str, size: f32, family: FontFamily) {
    let p = palette(ui);
    let mut job = LayoutJob::default();
    for (piece, style) in inline(text) {
        let (font, color, background) = match style {
            Style::Plain => (FontId::new(size, family.clone()), p.text, Color32::TRANSPARENT),
            Style::Bold => (FontId::new(size, theme::semibold()), p.text, Color32::TRANSPARENT),
            Style::Code => (FontId::monospace(size - 1.0), p.text, p.subtle),
            Style::Link => (FontId::new(size, family.clone()), p.accent_text, Color32::TRANSPARENT),
        };
        job.append(&piece, 0.0, TextFormat { font_id: font, color, background, ..Default::default() });
    }
    ui.add(egui::Label::new(job).wrap().selectable(true));
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Style {
    Plain,
    Bold,
    Code,
    Link,
}

fn inline(text: &str) -> Vec<(String, Style)> {
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let marked = match c {
            '`' => rest[1..].split_once('`').map(|(a, b)| (a, b, Style::Code)),
            '*' if rest.starts_with("**") => rest[2..].split_once("**").map(|(a, b)| (a, b, Style::Bold)),
            '[' => rest[1..].split_once("](").and_then(|(a, b)| Some((a, b.split_once(')')?.1, Style::Link))),
            _ => None,
        };
        match marked {
            Some((inside, after, style)) if !inside.is_empty() => {
                if !plain.is_empty() {
                    out.push((std::mem::take(&mut plain), Style::Plain));
                }
                out.push((inside.to_owned(), style));
                rest = after;
            }
            _ => {
                plain.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        out.push((plain, Style::Plain));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_styles() {
        let parts = inline("Use **Open** or `Ctrl+O`, see [docs](x.md). 2 * 3");
        let styles: Vec<_> = parts.iter().map(|p| (p.0.as_str(), p.1)).collect();
        assert_eq!(
            styles,
            [
                ("Use ", Style::Plain),
                ("Open", Style::Bold),
                (" or ", Style::Plain),
                ("Ctrl+O", Style::Code),
                (", see ", Style::Plain),
                ("docs", Style::Link),
                (". 2 * 3", Style::Plain)
            ]
        );
    }
}
