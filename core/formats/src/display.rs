//! Digital displays of a car: `UI/<car>.xaml` places pictures, digits and shift lights on a screen. Their colors
//! can be changed in the text, everything else stays as it is.

use crate::{
    Result, err,
    texture::Image,
    xml::{self, Node},
};
use glam::{Affine2, Vec2};
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

const COLORED: [&str; 3] = ["Fill", "Foreground", "Stroke"];

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Box,
    /// File name of the picture, without its ending
    Picture(String),
    Text { text: String, size: f32, align: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// One of the lights for the engine speed, counted from the left
    Shift(usize),
    /// All lights at the moment to shift
    Flash,
    Text,
    Shape,
    Background,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Number of the element in the file
    pub number: usize,
    pub name: String,
    pub content: Content,
    /// From its own box to the screen
    pub place: Affine2,
    pub size: Vec2,
    pub opacity: f32,
    pub visible: bool,
    pub color: Option<[u8; 3]>,
    pub role: Role,
    /// Names of the groups around it, the nearest last
    groups: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Display {
    pub width: f32,
    pub height: f32,
    pub items: Vec<Item>,
    /// When something appears and vanishes while the engine speed goes from 0 to 1
    steps: HashMap<String, Vec<(f32, bool)>>,
}

pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        let hex = match hex.len() {
            8 => hex.get(2..)?,
            6 => hex,
            _ => return None,
        };
        let part = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
        return Some([part(0)?, part(2)?, part(4)?]);
    }
    const NAMES: [(&str, [u8; 3]); 10] = [
        ("white", [255; 3]), ("black", [0; 3]), ("red", [255, 0, 0]), ("lime", [0, 255, 0]), ("green", [0, 128, 0]), ("blue", [0, 0, 255]),
        ("yellow", [255, 255, 0]), ("orange", [255, 165, 0]), ("gray", [128; 3]), ("cyan", [0, 255, 255]),
    ];
    NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(text)).map(|n| n.1)
}

fn number(node: &Node, name: &str) -> Option<f32> {
    node.attribute(name)?.trim().parse().ok().filter(|v: &f32| v.is_finite())
}

fn pair(text: &str) -> Option<Vec2> {
    let (x, y) = text.split_once(',')?;
    Some(Vec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// "0:0:0.72" in seconds
fn seconds(text: &str) -> Option<f32> {
    text.split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.trim().parse::<f32>().ok()?))
}

fn transform(node: &Node) -> Affine2 {
    let value = |name: &str, other: f32| number(node, name).unwrap_or(other);
    match node.name.as_str() {
        "ScaleTransform" => Affine2::from_scale(Vec2::new(value("ScaleX", 1.0), value("ScaleY", 1.0))),
        "RotateTransform" => Affine2::from_angle(value("Angle", 0.0).to_radians()),
        "TranslateTransform" => Affine2::from_translation(Vec2::new(value("X", 0.0), value("Y", 0.0))),
        // The first one is applied first.
        _ => node.elements().fold(Affine2::IDENTITY, |all, child| transform(child) * all),
    }
}

struct Around {
    place: Affine2,
    opacity: f32,
    visible: bool,
    groups: Vec<String>,
}

impl Display {
    pub fn parse(text: &str) -> Result<Self> {
        let root = xml::parse(text.trim_start_matches('\u{feff}'))?;
        let mut display = Self { width: 1280.0, height: 720.0, ..Self::default() };
        let mut count = 0;
        let around = Around { place: Affine2::IDENTITY, opacity: 1.0, visible: true, groups: Vec::new() };
        display.visit(&root, &around, &mut count, true);
        if display.items.is_empty() {
            return err("The file has no pictures, digits or lights");
        }
        Ok(display)
    }

    fn visit(&mut self, node: &Node, around: &Around, count: &mut usize, screen: bool) {
        let own = *count;
        *count += 1;
        let kind = node.name.rsplit(':').next().unwrap_or("");
        if kind == "ObjectAnimationUsingKeyFrames" && node.attribute("Storyboard.TargetProperty").is_some_and(|p| p.contains("Visibility")) {
            let steps = node.elements().filter_map(|k| Some((seconds(k.attribute("KeyTime")?)?, k.attribute("Value")?.contains("Visible"))));
            if let Some(target) = node.attribute("Storyboard.TargetName") {
                self.steps.insert(target.into(), steps.collect());
            }
        }
        // Resources and transformations have nothing to show.
        let screen = screen && !node.name.contains('.');
        let name = node.attribute("x:Name").or(node.attribute("Name")).unwrap_or("").to_owned();
        let size = Vec2::new(number(node, "Width").unwrap_or(0.0), number(node, "Height").unwrap_or(0.0));
        if name == "LayoutRoot" && size.min_element() > 0.0 {
            (self.width, self.height) = (size.x, size.y);
        }
        let at = Vec2::new(number(node, "Canvas.Left").unwrap_or(0.0), number(node, "Canvas.Top").unwrap_or(0.0));
        let turned = node.elements().find(|c| c.name.ends_with(".RenderTransform")).map_or(Affine2::IDENTITY, transform);
        let origin = node.attribute("RenderTransformOrigin").and_then(pair).unwrap_or_default() * size;
        let place = around.place * Affine2::from_translation(at + origin) * turned * Affine2::from_translation(-origin);
        let opacity = around.opacity * number(node, "Opacity").unwrap_or(1.0);
        let visible = around.visible && !matches!(node.attribute("Visibility"), Some("Hidden" | "Collapsed"));
        let content = match kind {
            _ if !screen => None,
            "Rectangle" | "Ellipse" => Some(Content::Box),
            "Image" => node.attribute("Source").map(|s| {
                let leaf = s.rsplit(['/', '\\']).next().unwrap_or(s);
                Content::Picture(leaf.rsplit_once('.').map_or(leaf, |l| l.0).to_lowercase())
            }),
            "FastTextBlock" | "TextBlock" => {
                let align = match node.attribute("TextAlignment") {
                    Some("Center") => 0.5,
                    Some("Left") => 0.0,
                    _ => 1.0,
                };
                Some(Content::Text { text: node.attribute("Text").unwrap_or("").into(), size: number(node, "FontSize").unwrap_or(16.0), align })
            }
            _ => None,
        };
        if let Some(content) = content {
            let color = COLORED.iter().find_map(|c| node.attribute(c)).and_then(parse_color);
            let role = role(&name, &around.groups, &content, color);
            self.items.push(Item { number: own, name: name.clone(), content, place, size, opacity, visible, color, role, groups: around.groups.clone() });
        }
        let mut groups = around.groups.clone();
        if !name.is_empty() {
            groups.push(name);
        }
        let inner = Around { place, opacity, visible, groups };
        for child in node.elements() {
            self.visit(child, &inner, count, screen);
        }
    }

    /// Is the item shown at this engine speed? Something above it can be hidden too.
    fn shown(&self, item: &Item, speed: f32) -> bool {
        let state = |name: &String| {
            let steps = self.steps.get(name)?;
            steps.iter().rev().find(|s| s.0 <= speed).map(|s| s.1)
        };
        match state(&item.name) {
            Some(on) => on && item.groups.iter().all(|g| state(g) != Some(false)),
            None => match item.groups.iter().rev().find_map(state) {
                Some(on) => on,
                None => item.visible,
            },
        }
    }

    /// The screen as the driver sees it. `pictures` by lower-case name, `colors` by number of the element.
    pub fn draw(&self, pictures: &HashMap<String, Image>, colors: &BTreeMap<usize, [u8; 3]>, speed: f32) -> Image {
        let (width, height) = (self.width as u32, self.height as u32);
        let mut out = Image { width, height, rgba: [0, 0, 0, 255].repeat((width * height) as usize) };
        for item in self.items.iter().filter(|i| i.opacity > 0.0 && self.shown(i, speed)) {
            let color = colors.get(&item.number).copied().or(item.color).unwrap_or([255; 3]);
            let corners = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|c| item.place.transform_point2(c * item.size));
            let low = corners.into_iter().reduce(Vec2::min).unwrap_or_default().max(Vec2::ZERO);
            let high = corners.into_iter().reduce(Vec2::max).unwrap_or_default().min(Vec2::new(self.width, self.height));
            if !item.place.is_finite() || item.place.matrix2.determinant().abs() < 1e-9 || item.size.min_element() <= 0.0 {
                continue;
            }
            let back = item.place.inverse();
            let picture = match &item.content {
                Content::Picture(name) => match pictures.get(name) {
                    Some(p) => Some(p),
                    None => continue,
                },
                _ => None,
            };
            let text = match &item.content {
                Content::Text { text, size, align } => Some((sample(text), *size, *align)),
                _ => None,
            };
            for y in low.y as u32..high.y.ceil() as u32 {
                for x in low.x as u32..high.x.ceil() as u32 {
                    let p = back.transform_point2(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
                    if p.cmplt(Vec2::ZERO).any() || p.cmpge(item.size).any() {
                        continue;
                    }
                    let (rgb, alpha) = match (picture, &text) {
                        (Some(picture), _) => {
                            let at = (p / item.size * Vec2::new(picture.width as f32, picture.height as f32)).as_uvec2();
                            let i = ((at.y.min(picture.height - 1) * picture.width + at.x.min(picture.width - 1)) * 4) as usize;
                            ([picture.rgba[i], picture.rgba[i + 1], picture.rgba[i + 2]], f32::from(picture.rgba[i + 3]) / 255.0)
                        }
                        (_, Some((text, size, align))) => (color, f32::from(u8::from(letter_at(text, *size, *align, item.size, p)))),
                        _ => (color, 1.0),
                    };
                    let alpha = alpha * item.opacity;
                    let i = ((y * width + x) * 4) as usize;
                    for c in 0..3 {
                        let old = f32::from(out.rgba[i + c]);
                        out.rgba[i + c] = (old + (f32::from(rgb[c]) - old) * alpha).round() as u8;
                    }
                }
            }
        }
        out
    }

    /// Names of all pictures on the screen, in lower case
    pub fn pictures(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for item in &self.items {
            if let Content::Picture(name) = &item.content
                && !names.contains(&name.as_str())
            {
                names.push(name);
            }
        }
        names
    }
}

fn role(name: &str, groups: &[String], content: &Content, color: Option<[u8; 3]>) -> Role {
    let lower = name.to_lowercase();
    let near = groups.last().map_or(String::new(), |g| g.to_lowercase());
    let shift = |t: &str| t.contains("shift") || t.contains("rpm") || t.contains("tach") || t.contains("rev");
    if *content == Content::Box && (shift(&lower) || shift(&near)) {
        if lower.contains("flash") || near.contains("flash") {
            return Role::Flash;
        }
        let digits: String = lower.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
        return Role::Shift(digits.parse().unwrap_or(0));
    }
    match content {
        Content::Text { .. } => Role::Text,
        _ if color == Some([0; 3]) => Role::Background,
        _ => Role::Shape,
    }
}

/// Something to show where the game puts its own numbers
fn sample(text: &str) -> String {
    let Some(name) = text.trim().strip_prefix("{Binding") else { return text.to_uppercase() };
    let name = name.trim_end_matches('}').to_lowercase();
    let known = [("externaltemp", "72"), ("time", "12:45"), ("clock", "12:45"), ("odometer", "11842"), ("gear", "3"), ("rpm", "6500"), ("tach", "6500"), ("boost", "1.2")];
    known.iter().find(|k| name.contains(k.0)).map_or("188", |k| k.1).into()
}

/// Five by seven points for each character
const LETTERS: &str = "0123456789:.-/KMHPSR";
const POINTS: [[u8; 7]; 20] = [
    [14, 17, 19, 21, 25, 17, 14], [4, 12, 4, 4, 4, 4, 14], [14, 17, 1, 2, 4, 8, 31], [31, 2, 4, 2, 1, 17, 14], [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14], [6, 8, 16, 30, 17, 17, 14], [31, 1, 2, 4, 8, 8, 8], [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 2, 12],
    [0, 4, 4, 0, 4, 4, 0], [0, 0, 0, 0, 0, 12, 12], [0, 0, 0, 31, 0, 0, 0], [1, 2, 2, 4, 8, 8, 16], [17, 18, 20, 24, 20, 18, 17],
    [17, 27, 21, 21, 17, 17, 17], [17, 17, 17, 31, 17, 17, 17], [30, 17, 17, 30, 16, 16, 16], [15, 16, 16, 14, 1, 1, 30], [30, 17, 17, 30, 20, 18, 17],
];

fn letter_at(text: &str, size: f32, align: f32, area: Vec2, p: Vec2) -> bool {
    let point = size * 0.72 / 7.0;
    let step = point * 6.0;
    let start = (area.x - step * text.chars().count() as f32 + point) * align;
    let (x, y) = ((p.x - start) / step, (p.y - size * 0.2) / point);
    if x < 0.0 || !(0.0..7.0).contains(&y) {
        return false;
    }
    let column = (x.fract() * 6.0) as u32;
    let letter = text.chars().nth(x as usize).and_then(|c| LETTERS.find(c));
    letter.is_some_and(|l| column < 5 && POINTS[l][y as usize] >> (4 - column) & 1 == 1)
}

/// Every start tag with the places of its attributes
fn tags(text: &str) -> Vec<Vec<(String, Range<usize>)>> {
    let bytes = text.as_bytes();
    let (mut all, mut at) = (Vec::new(), 0);
    let skip = |from: usize, end: &str| text[from..].find(end).map_or(text.len(), |i| from + i + end.len());
    while let Some(open) = text[at..].find('<').map(|i| at + i) {
        let rest = &text[open..];
        if rest.starts_with("<!--") {
            at = skip(open, "-->");
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            at = skip(open, "]]>");
            continue;
        }
        if rest.starts_with("</") || rest.starts_with("<?") || rest.starts_with("<!") {
            at = skip(open, ">");
            continue;
        }
        let mut attributes = Vec::new();
        at = open + 1;
        while at < bytes.len() && bytes[at] != b'>' {
            if bytes[at] == b'=' {
                let before = text[open..at].trim_end();
                let name = before.rsplit(|c: char| c.is_whitespace() || c == '<').next().unwrap_or("").to_owned();
                at += 1;
                while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                    at += 1;
                }
                let Some(quote) = bytes.get(at).filter(|q| [b'"', b'\''].contains(q)) else { continue };
                let start = at + 1;
                let end = text[start..].find(char::from(*quote)).map_or(text.len(), |i| start + i);
                attributes.push((name, start..end));
                at = (end + 1).min(text.len());
            } else {
                at += 1;
            }
        }
        all.push(attributes);
    }
    all
}

/// The text with new colors, by number of the element. How see-through a color is stays.
pub fn recolor(text: &str, colors: &BTreeMap<usize, [u8; 3]>) -> Result<String> {
    let tags = tags(text);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (number, [r, g, b]) in colors {
        let place = tags.get(*number).and_then(|t| COLORED.iter().find_map(|c| t.iter().find(|a| a.0 == *c)));
        let Some((_, range)) = place else { return err("The display was changed by another program. Open the car again.") };
        let old = text[range.clone()].trim();
        let alpha = old.strip_prefix('#').filter(|h| h.len() == 8).and_then(|h| h.get(..2)).unwrap_or("FF");
        out.push_str(&text[at..range.start]);
        out.push_str(&format!("#{alpha}{r:02X}{g:02X}{b:02X}"));
        at = range.end;
    }
    out.push_str(&text[at..]);
    Ok(out)
}

/// Gives a picture another color and keeps its light and dark. White and grey parts can stay.
pub fn tint(image: &mut Image, color: [u8; 3], keep_white: bool) {
    let top = f32::from(*color.iter().max().expect("three")).max(1.0);
    for p in image.rgba.as_chunks_mut::<4>().0 {
        let (high, low) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        if keep_white && f32::from(high - low) < f32::from(high) * 0.25 {
            continue;
        }
        for c in 0..3 {
            p[c] = (f32::from(high) * f32::from(color[c]) / top).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r##"<!-- <Rectangle Fill="Red"/> -->
<Page xmlns:x="a" xmlns:local="b">
  <Page.Resources>
    <Storyboard x:Key="Lights">
      <ObjectAnimationUsingKeyFrames Storyboard.TargetProperty="(UIElement.Visibility)" Storyboard.TargetName="Shift_On_1">
        <DiscreteObjectKeyFrame KeyTime="0" Value="{x:Static Visibility.Hidden}"/>
        <DiscreteObjectKeyFrame KeyTime="0:0:0.5" Value="{x:Static Visibility.Visible}"/>
      </ObjectAnimationUsingKeyFrames>
    </Storyboard>
  </Page.Resources>
  <Canvas x:Name="LayoutRoot" Width="64" Height="32">
    <Rectangle x:Name="Back" Fill="Black" Width="64" Height="32"/>
    <Canvas x:Name="Shift_On" Canvas.Left="10" Canvas.Top="4" Width="20" Height="8">
      <Rectangle x:Name="Shift_On_1" Fill="#803CFF6E" Width="8" Height="8" Canvas.Left="2" Visibility="Hidden"/>
    </Canvas>
    <Image x:Name="Dial" Source="game:/media/cars/x/UI/Textures/X_Dial.png" Width="4" Height="4" Canvas.Left="40" RenderTransformOrigin="0.5,0.5">
      <Image.RenderTransform><TransformGroup><ScaleTransform ScaleX="2" ScaleY="2"/><TranslateTransform X="1" Y="10"/></TransformGroup></Image.RenderTransform>
    </Image>
    <local:FastTextBlock x:Name="Speed" Text="{Binding Speed}" Foreground="White" FontSize="10" Width="30" Height="12" Canvas.Top="20"/>
  </Canvas>
</Page>"##;

    #[test]
    fn displays_are_read_drawn_and_recolored() {
        let display = Display::parse(TEXT).unwrap();
        assert_eq!((display.width, display.height), (64.0, 32.0));
        let roles: Vec<Role> = display.items.iter().map(|i| i.role).collect();
        assert_eq!(roles, [Role::Background, Role::Shift(1), Role::Shape, Role::Text]);
        assert_eq!(display.pictures(), ["x_dial"]);
        let light = display.items[1].number;
        let blue = BTreeMap::from([(light, [0, 0, 255])]);
        let pictures = HashMap::from([("x_dial".to_owned(), Image { width: 1, height: 1, rgba: vec![9, 8, 7, 255] })]);
        let at = |image: &Image, x: usize, y: usize| image.rgba[(y * 64 + x) * 4..][..3].to_vec();
        let (slow, fast) = (display.draw(&pictures, &blue, 0.2), display.draw(&pictures, &blue, 0.7));
        assert_eq!((at(&slow, 14, 6), at(&fast, 14, 6)), (vec![0, 0, 0], vec![0, 0, 255]));
        // Twice as large around its middle, then moved
        assert_eq!((at(&fast, 39, 9), at(&fast, 46, 15)), (vec![9, 8, 7], vec![9, 8, 7]));
        assert_eq!((at(&fast, 38, 9), at(&fast, 47, 15)), (vec![0; 3], vec![0; 3]));
        assert!(fast.rgba.as_chunks::<4>().0[20 * 64..].iter().any(|p| p[0] == 255));

        let speed = display.items[3].number;
        let new = recolor(TEXT, &BTreeMap::from([(light, [0, 0, 255]), (speed, [1, 2, 3])])).unwrap();
        assert_eq!(new, TEXT.replace("#803CFF6E", "#800000FF").replace("Foreground=\"White\"", "Foreground=\"#FF010203\""));
        assert_eq!(Display::parse(&new).unwrap().items[1].color, Some([0, 0, 255]));
        assert!(recolor(TEXT, &BTreeMap::from([(0, [0; 3])])).is_err());
    }

    #[test]
    fn pictures_take_a_color() {
        let mut image = Image { width: 2, height: 1, rgba: vec![200, 100, 0, 255, 90, 90, 90, 7] };
        tint(&mut image, [0, 128, 255], true);
        assert_eq!(image.rgba, [0, 100, 200, 255, 90, 90, 90, 7]);
        tint(&mut image, [255, 0, 0], false);
        assert_eq!(image.rgba, [200, 0, 0, 255, 90, 0, 0, 7]);
    }
}
