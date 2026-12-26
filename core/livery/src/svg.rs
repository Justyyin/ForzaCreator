//! Vinyl groups as SVG pictures, for other drawing programs.
//! This file is under the GNU Affero General Public License 3.0, see LICENSE in this folder.

use crate::{Error, Kind, Layer, Result, err, shapes::{Library, Outline}};
use glam::{DAffine2, DVec2};
use std::{collections::HashMap, fmt::Write};

/// Outer lines of a shape. Edges two triangles share lie inside.
fn border(outline: &Outline) -> Vec<Vec<DVec2>> {
    // Triangles do not share their corners in every shape, so corners are compared by place.
    let key = |i: u32| {
        let v = outline.vertices[i as usize];
        [v[0], v[1]].map(|c| (c * 512.0).round() as i32)
    };
    let mut edges: HashMap<([i32; 2], [i32; 2]), i32> = HashMap::new();
    for t in &outline.triangles {
        let [a, b, c] = t.map(key);
        let turned = (b[0] - a[0]) as i64 * (c[1] - a[1]) as i64 - (b[1] - a[1]) as i64 * (c[0] - a[0]) as i64;
        let [a, b, c] = if turned < 0 { [a, c, b] } else { [a, b, c] };
        if turned != 0 {
            for edge in [(a, b), (b, c), (c, a)] {
                *edges.entry(edge).or_default() += 1;
            }
        }
    }
    let mut next: HashMap<[i32; 2], Vec<[i32; 2]>> = HashMap::new();
    let mut open: Vec<_> = edges.iter().filter(|(e, n)| **n > edges.get(&(e.1, e.0)).copied().unwrap_or(0)).map(|e| *e.0).collect();
    open.sort_unstable();
    for (a, b) in open {
        next.entry(a).or_default().push(b);
    }
    let mut starts: Vec<[i32; 2]> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut loops = Vec::new();
    for start in starts {
        while let Some(mut at) = next.get_mut(&start).and_then(Vec::pop) {
            let mut line = vec![start];
            while at != start {
                line.push(at);
                let Some(to) = next.get_mut(&at).and_then(Vec::pop) else { break };
                at = to;
            }
            if line.len() > 2 {
                loops.push(line.into_iter().map(|p| DVec2::new(p[0].into(), p[1].into()) / 512.0).collect());
            }
        }
    }
    loops
}

fn path(lines: &[Vec<DVec2>], place: DAffine2) -> String {
    let mut out = String::new();
    for line in lines {
        for (i, p) in line.iter().enumerate() {
            let p = place.transform_point2(*p);
            // Pictures count downwards.
            let _ = write!(out, "{}{:.3} {:.3}", if i == 0 { "M" } else { "L" }, p.x, -p.y);
        }
        out.push('Z');
    }
    out
}

/// Writes all visible layers. Masks cut out what lies below them.
pub fn write(layers: &[Layer], library: &Library) -> Result<String> {
    let (mut body, mut masks) = (String::new(), String::new());
    let (mut low, mut high, mut count) = (DVec2::INFINITY, DVec2::NEG_INFINITY, 0);
    let mut failed = None;
    for layer in layers {
        layer.walk(DAffine2::IDENTITY, &mut Vec::new(), &mut |layer, place, _| {
            let Kind::Shape { shape, logo, color, mask } = &layer.kind else { return };
            let opacity = f64::from(color[3]) / 255.0;
            let fill = if *mask { "#000".into() } else { format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]) };
            let mut drawn = String::new();
            let mut grow = |p: DVec2| (low, high) = (low.min(p), high.max(p));
            if let Some(picture) = logo.and_then(|id| library.logo(id)) {
                let [x, y] = picture.half();
                [(-x, -y), (x, -y), (x, y), (-x, y)].iter().for_each(|c| grow(place.transform_point2(DVec2::new(c.0, c.1))));
                let mut png = std::io::Cursor::new(Vec::new());
                let image = image::RgbaImage::from_raw(picture.size[0] as u32, picture.size[1] as u32, picture.rgba.clone());
                if image.is_none_or(|i| i.write_to(&mut png, image::ImageFormat::Png).is_err()) {
                    failed = Some("A logo cannot be written");
                    return;
                }
                let m = place.matrix2;
                let turn = [m.x_axis.x, -m.x_axis.y, -m.y_axis.x, m.y_axis.y, place.translation.x, -place.translation.y].map(|v| format!("{v:.6}")).join(" ");
                let data = base64(png.get_ref());
                let (width, height) = (x * 2.0, y * 2.0);
                let filter = if *mask { " style=\"filter:brightness(0)\"" } else { "" };
                let _ = writeln!(
                    drawn,
                    "<image x=\"{:.3}\" y=\"{:.3}\" width=\"{width:.3}\" height=\"{height:.3}\" opacity=\"{opacity:.3}\" transform=\"matrix({turn})\"{filter} href=\"data:image/png;base64,{data}\"/>",
                    -x, -y
                );
            } else {
                let outline = library.outline(if logo.is_some() { 0 } else { *shape });
                outline.vertices.iter().for_each(|v| grow(place.transform_point2(DVec2::new(v[0].into(), v[1].into()))));
                if outline.vertices.iter().all(|v| v[2] > 0.99) {
                    let _ = writeln!(drawn, "<path d=\"{}\" fill=\"{fill}\" fill-opacity=\"{opacity:.3}\"/>", path(&border(outline), place));
                } else {
                    // Gradients: every triangle gets its middle opacity.
                    for t in &outline.triangles {
                        let corners = t.map(|i| outline.vertices[i as usize]);
                        let share = corners.iter().map(|c| f64::from(c[2])).sum::<f64>() / 3.0 * opacity;
                        let line = corners.map(|c| DVec2::new(c[0].into(), c[1].into())).to_vec();
                        if share > 0.002 {
                            let _ = writeln!(drawn, "<path d=\"{}\" fill=\"{fill}\" fill-opacity=\"{share:.3}\"/>", path(&[line], place));
                        }
                    }
                }
            }
            count += 1;
            if *mask {
                let name = format!("mask{count}");
                let _ = writeln!(
                    masks,
                    "<mask id=\"{name}\" maskUnits=\"userSpaceOnUse\" x=\"-100000\" y=\"-100000\" width=\"200000\" height=\"200000\">\
                     <rect x=\"-100000\" y=\"-100000\" width=\"200000\" height=\"200000\" fill=\"#fff\"/>{drawn}</mask>"
                );
                body = format!("<g mask=\"url(#{name})\">\n{body}</g>\n");
            } else {
                body += &drawn;
            }
        });
    }
    if let Some(text) = failed {
        return err(text);
    }
    if count == 0 || !low.is_finite() {
        return Err(Error("There is nothing to export".into()));
    }
    let size = (high - low).max(DVec2::splat(1.0));
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{:.3} {:.3} {:.3} {:.3}\" width=\"{:.0}\" height=\"{:.0}\">\n<defs>\n{masks}</defs>\n{body}</svg>\n",
        low.x, -high.y, size.x, size.y, size.x, size.y
    ))
}

fn base64(data: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for part in data.chunks(3) {
        let bits = part.iter().fold(0u32, |v, b| v << 8 | u32::from(*b)) << (8 * (3 - part.len()));
        for i in 0..4 {
            out.push(if i <= part.len() { LETTERS[(bits >> (18 - 6 * i) & 63) as usize].into() } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_masks_and_holes_are_written() {
        let library = Library::simple();
        let mut frame = Layer::shape(111, [10, 20, 30, 255]);
        frame.transform.position = DVec2::new(100.0, 50.0);
        let mut mask = Layer::shape(102, [255; 4]);
        if let Kind::Shape { mask, .. } = &mut mask.kind {
            *mask = true;
        }
        let text = write(&[Layer::shape(101, [255, 0, 0, 128]), mask, frame], &library).unwrap();
        // A square needs four corners, a frame has an outer and an inner line.
        let paths: Vec<&str> = text.lines().filter(|l| l.contains("<path")).collect();
        assert_eq!(paths.len(), 3, "{text}");
        let square = paths.iter().find(|p| p.contains("#ff0000")).unwrap();
        assert_eq!((square.matches('L').count(), square.contains("0.502")), (3, true), "{square}");
        assert_eq!(paths.iter().find(|p| p.contains("#0a141e")).unwrap().matches('Z').count(), 2);
        assert!(text.contains("<g mask=\"url(#mask2)\">") && text.contains("viewBox=\"-64.000 -114.000 228.000 178.000\""), "{text}");
        assert!(write(&[], &library).is_err());
    }
}
