//! Text editor with colors for Lua, XML and JSON, shared by the pages of the GTA games.

use crate::theme::palette;
use eframe::egui::{self, Color32, FontId, ScrollArea, TextBuffer, Ui, text::LayoutJob, text::TextFormat};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Language {
    Lua,
    Markup,
    Plain,
}

impl Language {
    pub fn of(path: &str) -> Self {
        match super::extension(path).as_str() {
            "lua" => Self::Lua,
            "xml" | "meta" | "zmt" | "zmap" | "ztyp" | "ymt" | "ymap" | "ytyp" | "map" => Self::Markup,
            _ => Self::Plain,
        }
    }
}

const WORDS: &str = " and break do else elseif end false for function goto if in local nil not or repeat return then true until while ";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Style {
    Plain,
    Word,
    Text,
    Comment,
    Number,
}

/// Cuts a text into pieces of one style. The pieces together are the whole text.
fn pieces(text: &str, language: Language) -> Vec<(usize, Style)> {
    let mut out: Vec<(usize, Style)> = Vec::new();
    let mut push = |end: usize, style: Style| match out.last_mut() {
        Some(last) if last.1 == style => last.0 = end,
        _ => out.push((end, style)),
    };
    let b = text.as_bytes();
    let mut i = 0;
    let to = |i: usize, end: &str| text[i..].find(end).map_or(text.len(), |e| i + e + end.len());
    while i < b.len() {
        let rest = &text[i..];
        let (end, style) = match language {
            Language::Plain => (b.len(), Style::Plain),
            Language::Markup if rest.starts_with("<!--") => (to(i, "-->"), Style::Comment),
            Language::Markup if b[i] == b'<' => {
                let end = rest.find([' ', '>', '\n', '/']).filter(|&e| e > 1).map_or(i + 1, |e| i + e);
                (end, Style::Word)
            }
            Language::Markup if b[i] == b'"' => (rest[1..].find(['"', '<']).map_or(b.len(), |e| i + 1 + e + usize::from(b[i + 1 + e] == b'"')), Style::Text),
            Language::Lua if rest.starts_with("--[[") => (to(i, "]]"), Style::Comment),
            Language::Lua if rest.starts_with("--") => (rest.find('\n').map_or(b.len(), |e| i + e), Style::Comment),
            Language::Lua if rest.starts_with("[[") => (to(i, "]]"), Style::Text),
            Language::Lua if b[i] == b'"' || b[i] == b'\'' => {
                let mut k = i + 1;
                while k < b.len() && b[k] != b[i] && b[k] != b'\n' {
                    k += if b[k] == b'\\' { 2 } else { 1 };
                }
                let mut end = (k + 1).min(b.len());
                while !text.is_char_boundary(end) {
                    end += 1;
                }
                (end, Style::Text)
            }
            Language::Lua if b[i].is_ascii_digit() => (rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '.').map_or(b.len(), |e| i + e), Style::Number),
            Language::Lua if b[i].is_ascii_alphabetic() || b[i] == b'_' => {
                let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_').map_or(b.len(), |e| i + e);
                (end, if WORDS.contains(&format!(" {} ", &text[i..end])) { Style::Word } else { Style::Plain })
            }
            _ => (i + rest.chars().next().map_or(1, char::len_utf8), Style::Plain),
        };
        push(end, style);
        i = end;
    }
    out
}

/// Files above this size are shown without colors, which would make typing slow.
const LARGE: usize = 400_000;

/// The editor. True after a change; the caret is kept for [`insert`].
pub fn edit(ui: &mut Ui, id: &str, text: &mut String, language: Language) -> bool {
    let p = palette(ui);
    let (dark, plain) = (p.dark, p.text);
    let color = move |style| match (style, dark) {
        (Style::Plain, _) => plain,
        (Style::Word, true) => Color32::from_rgb(0xC5, 0x86, 0xC0),
        (Style::Word, false) => Color32::from_rgb(0xAF, 0x00, 0xDB),
        (Style::Text, true) => Color32::from_rgb(0xCE, 0x91, 0x78),
        (Style::Text, false) => Color32::from_rgb(0xA3, 0x15, 0x15),
        (Style::Comment, true) => Color32::from_rgb(0x6A, 0x99, 0x55),
        (Style::Comment, false) => Color32::from_rgb(0x00, 0x80, 0x00),
        (Style::Number, true) => Color32::from_rgb(0xB5, 0xCE, 0xA8),
        (Style::Number, false) => Color32::from_rgb(0x09, 0x86, 0x58),
    };
    let language = if text.len() > LARGE { Language::Plain } else { language };
    let mut layouter = |ui: &Ui, text: &dyn TextBuffer, _wrap: f32| {
        let text = text.as_str();
        let mut job = LayoutJob::default();
        let mut start = 0;
        for (end, style) in pieces(text, language) {
            job.append(&text[start..end], 0.0, TextFormat::simple(FontId::monospace(13.0), color(style)));
            start = end;
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let editor = egui::TextEdit::multiline(text).id(egui::Id::unique(("code", id))).code_editor().desired_width(f32::INFINITY).desired_rows(30).lock_focus(true).layouter(&mut layouter);
    ScrollArea::both().id_salt(("code-scroll", id)).auto_shrink(false).show(ui, |ui| ui.add(editor).changed()).inner
}

/// Writes a text where the caret is, or at the end.
pub fn insert(ctx: &egui::Context, id: &str, text: &mut String, new: &str) {
    let id = egui::Id::unique(("code", id));
    let state = egui::TextEdit::load_state(ctx, id);
    let caret = state.as_ref().and_then(|s| s.cursor.char_range()).map(|r| usize::from(r.primary.index));
    let place = caret.and_then(|c| text.char_indices().nth(c)).map_or(text.len(), |c| c.0);
    text.insert_str(place, new);
    ctx.memory_mut(|m| m.request_focus(id));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_are_the_whole_text() {
        let lua = "-- hé\nlocal x = \"a\\\"ü\" .. 'b\\ü' if x then return 12.5 end [[ long\n]] --[[ more ]] ü \"open";
        let xml = "<?xml?><!-- c --><a b=\"1\">ü &lt;</a> < \"";
        for (text, language) in [(lua, Language::Lua), (xml, Language::Markup), ("plain ü", Language::Plain), ("\"\\", Language::Lua), ("<", Language::Markup)] {
            let found = pieces(text, language);
            assert_eq!(found.last().unwrap().0, text.len());
            assert!(found.windows(2).all(|w| w[0].0 < w[1].0) && found.iter().all(|f| text.is_char_boundary(f.0)), "{text}");
        }
        let found = pieces("local a = 1 -- b", Language::Lua);
        assert_eq!(found.iter().map(|f| f.1).collect::<Vec<_>>(), [Style::Word, Style::Plain, Style::Number, Style::Plain, Style::Comment]);
    }
}
