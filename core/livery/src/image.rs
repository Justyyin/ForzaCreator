//! Turns a picture into squares of a few colors, as a start for a vinyl group.

use crate::{Layer, Result, Transform, err};
use glam::DVec2;

type Rgb = [f32; 3];

fn distance(a: Rgb, b: Rgb) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// Colors that represent all pixels best
fn palette(pixels: &[Rgb], count: usize) -> Vec<Rgb> {
    // Each new color is the pixel that fits worst so far.
    let mut colors = vec![pixels[0]];
    while colors.len() < count {
        let fit = |p: &Rgb| colors.iter().map(|c| distance(*p, *c)).fold(f32::MAX, f32::min);
        let worst = pixels.iter().map(|p| (fit(p), *p)).fold((0.0, pixels[0]), |a, b| if b.0 > a.0 { b } else { a });
        if worst.0 < 4.0 {
            break;
        }
        colors.push(worst.1);
    }
    for _ in 0..12 {
        let mut sums = vec![([0.0f32; 3], 0.0f32); colors.len()];
        for p in pixels {
            let sum = &mut sums[nearest(*p, &colors)];
            (0..3).for_each(|i| sum.0[i] += p[i]);
            sum.1 += 1.0;
        }
        for (color, (sum, count)) in colors.iter_mut().zip(sums) {
            if count > 0.0 {
                *color = sum.map(|v| v / count);
            }
        }
    }
    colors
}

fn nearest(p: Rgb, colors: &[Rgb]) -> usize {
    (0..colors.len()).min_by(|a, b| distance(p, colors[*a]).total_cmp(&distance(p, colors[*b]))).unwrap_or(0)
}

/// `rgba` is a small picture; every pixel becomes part of a square. `size` is the width of the result.
pub fn trace(rgba: &[u8], width: usize, colors: usize, size: f64) -> Result<Vec<Layer>> {
    let pixels = rgba.as_chunks::<4>().0;
    if width == 0 || pixels.is_empty() || pixels.len() % width != 0 {
        return err("The picture is empty");
    }
    let height = pixels.len() / width;
    let visible: Vec<Rgb> = pixels.iter().filter(|p| p[3] > 127).map(|p| [p[0], p[1], p[2]].map(f32::from)).collect();
    if visible.is_empty() {
        return err("The picture is completely transparent");
    }
    let palette = palette(&visible, colors.max(1));
    let mut cells: Vec<Option<usize>> =
        pixels.iter().map(|p| (p[3] > 127).then(|| nearest([p[0], p[1], p[2]].map(f32::from), &palette))).collect();
    let cell = size / width as f64;
    let mut layers = Vec::new();
    for start in 0..cells.len() {
        let Some(color) = cells[start] else { continue };
        let (x, y) = (start % width, start / width);
        let same = |x: usize, y: usize, cells: &[Option<usize>]| cells[y * width + x] == Some(color);
        // The largest rectangle that starts here
        let (mut best, mut limit) = ((1, 1), width - x);
        for h in 1..=height - y {
            let row = (0..limit).take_while(|i| same(x + i, y + h - 1, &cells)).count();
            if row == 0 {
                break;
            }
            limit = row;
            if limit * h > best.0 * best.1 {
                best = (limit, h);
            }
        }
        for dy in 0..best.1 {
            cells[(y + dy) * width + x..(y + dy) * width + x + best.0].fill(None);
        }
        let [r, g, b] = palette[color].map(|v| v.round() as u8);
        let mut layer = Layer::shape(101, [r, g, b, 255]);
        let extent = DVec2::new(best.0 as f64, best.1 as f64) * cell;
        let corner = DVec2::new(x as f64 * cell - size / 2.0, (height as f64 / 2.0 - y as f64) * cell);
        layer.transform = Transform { position: corner + DVec2::new(extent.x, -extent.y) / 2.0, scale: extent / 128.0, ..Transform::default() };
        layers.push(layer);
    }
    Ok(layers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_become_few_squares() {
        let picture: Vec<u8> = (0..8 * 4).flat_map(|i| if i % 8 < 4 { [250, 0, 0, 255] } else if i < 16 { [0, 0, 250, 255] } else { [0; 4] }).collect();
        let layers = trace(&picture, 8, 4, 80.0).unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].transform.position, DVec2::new(-20.0, 0.0));
        assert_eq!(layers[0].transform.scale * 128.0, DVec2::new(40.0, 40.0));
        assert_eq!(layers[1].transform.position, DVec2::new(20.0, 10.0));
    }
}
