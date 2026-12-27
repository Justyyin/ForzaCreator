//! Engine sounds made from nothing: pulses of the cylinders through an exhaust. They loop without a gap.

use super::drive::{Drive, Engine};

const RATE: u32 = 44_100;
/// Speed the loop is made at
pub const RPM: f32 = 3000.0;

/// One second of the engine at [`RPM`] as a WAV that repeats
pub fn engine(d: &Drive) -> Vec<u8> {
    wav(&wave(d))
}

/// Loops at several speeds from idle to the redline, for games that cannot play a sound faster. Turns per minute and WAV
pub fn loops(d: &Drive, count: usize) -> Vec<(f32, Vec<u8>)> {
    let made = wave(d);
    let (idle, red) = (d.idle.max(300.0), d.redline.max(d.idle.max(300.0) * 1.2));
    (0..count).map(|i| {
        let rpm = idle * (red / idle).powf(i as f32 / count.saturating_sub(1).max(1) as f32);
        // The whole second is read faster or slower, so that both ends still meet.
        let length = (made.len() as f32 * RPM / rpm).round().max(2.0) as usize;
        let new: Vec<f32> = (0..length).map(|n| {
            let at = n as f64 * made.len() as f64 / length as f64;
            let (a, share) = (at as usize, at.fract() as f32);
            made[a % made.len()] * (1.0 - share) + made[(a + 1) % made.len()] * share
        }).collect();
        (rpm, wav(&new))
    }).collect()
}

fn wave(d: &Drive) -> Vec<f32> {
    let count = RATE as usize;
    let mut wave = vec![0.0f32; count];
    // Always the same noise, so that the same car makes the same file
    let mut seed = 0x2545_F491u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let tau = std::f32::consts::TAU;
    if d.engine == Engine::Electric {
        // Whole numbers of waves in a second meet at the ends.
        for (i, w) in wave.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            *w = (t * 400.0 * tau).sin() * 0.5 + (t * 800.0 * tau).sin() * 0.25 + (t * 2400.0 * tau).sin() * 0.12 + (t * 50.0 * tau).sin() * 0.1;
        }
    } else {
        // Two turns fire every cylinder once: 25 rounds in a second.
        let (rounds, n) = (RPM / 120.0, d.engine.cylinders());
        let (low, high) = match d.engine { Engine::Four => (150.0, 620.0), Engine::FlatSix => (170.0, 900.0), Engine::Six => (160.0, 780.0), Engine::V8 => (95.0, 430.0), Engine::V10 => (180.0, 980.0), _ => (200.0, 1150.0) };
        for round in 0..rounds as usize {
            for c in 0..n {
                // The V8 fires unevenly into each side, which makes its burble.
                let uneven = if d.engine == Engine::V8 && matches!(c, 2 | 5) { 0.18 } else if d.engine == Engine::FlatSix && c % 2 == 1 { 0.05 } else { 0.0 };
                let at = ((round as f32 + (c as f32 + uneven) / n as f32) / rounds * count as f32) as usize;
                let loud = 0.8 + 0.12 * ((c * 7 % n) as f32 / n as f32) + 0.08 * noise();
                for k in 0..(RATE as usize / 12) {
                    let t = k as f32 / RATE as f32;
                    let sound = (t * low * tau).sin() * (-t * 55.0).exp() + 0.45 * (t * high * tau).sin() * (-t * 140.0).exp() + 0.16 * noise() * (-t * 260.0).exp();
                    wave[(at + k) % count] += sound * loud;
                }
            }
        }
    }
    let middle = wave.iter().sum::<f32>() / count as f32;
    let most = wave.iter().map(|w| (w - middle).abs()).fold(0.01, f32::max);
    wave.iter().map(|w| ((w - middle) / most * 1.4).tanh() * 0.88).collect()
}

/// 16 bits, one channel, with marks for the loop at both ends
fn wav(wave: &[f32]) -> Vec<u8> {
    let mut chunks: Vec<(&[u8; 4], Vec<u8>)> = Vec::new();
    let words = |v: &[u32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut format = Vec::new();
    format.extend(1u16.to_le_bytes());
    format.extend(1u16.to_le_bytes());
    format.extend(words(&[RATE, RATE * 2]));
    format.extend(2u16.to_le_bytes());
    format.extend(16u16.to_le_bytes());
    chunks.push((b"fmt ", format));
    chunks.push((b"data", wave.iter().flat_map(|w| ((w.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()).collect()));
    chunks.push((b"cue ", words(&[1, 1, 0, u32::from_le_bytes(*b"data"), 0, 0, 0])));
    chunks.push((b"smpl", words(&[0, 0, 1_000_000_000 / RATE, 60, 0, 0, 0, 1, 0, 1, 0, 0, wave.len() as u32 - 1, 0, 0])));
    let size = 4 + chunks.iter().map(|c| 8 + c.1.len()).sum::<usize>();
    let mut out = b"RIFF".to_vec();
    out.extend((size as u32).to_le_bytes());
    out.extend(b"WAVE");
    for (name, data) in chunks {
        out.extend(name);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_cover_all_turns() {
        let d = Drive::default();
        let all = loops(&d, 6);
        assert!((all[0].0 - d.idle).abs() < 1.0 && (all[5].0 - d.redline).abs() < 2.0);
        // Slower turns take longer.
        assert!(all.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1.len() > w[1].1.len()));
    }

    #[test]
    fn loops_have_no_gap() {
        for e in Engine::ALL {
            let data = engine(&Drive { engine: e, ..Drive::default() });
            assert_eq!(u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize, data.len() - 8);
            let s: Vec<i32> = data[44..44 + RATE as usize * 2].as_chunks::<2>().0.iter().map(|b| i32::from(i16::from_le_bytes(*b))).collect();
            let step = s.windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap();
            assert!((s[0] - s[s.len() - 1]).abs() <= step, "{e:?}");
            assert!(s.iter().map(|v| v.abs()).max().unwrap() > 15_000);
        }
    }
}
