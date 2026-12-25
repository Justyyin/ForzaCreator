//! Reads animations packed with the Animation Compression Library (ACL), as the newer games store them.

use std::ffi::c_void;

/// One bone at one moment
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Transform {
    pub translation: [f32; 3],
    /// x, y, z, w
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Samples {
    pub tracks: usize,
    pub count: usize,
    pub duration: f32,
    /// All tracks of the first moment, then of the next
    pub rows: Vec<Transform>,
}

unsafe extern "C" {
    fn fc_acl_info(data: *const c_void, size: u32, tracks: *mut u32, samples: *mut u32, duration: *mut f32) -> i32;
    fn fc_acl_read(data: *const c_void, count: u32, duration: f32, out: *mut Transform) -> bool;
    #[cfg(feature = "encode")]
    fn fc_acl_write(tracks: u32, samples: u32, rate: f32, rows: *const Transform, out: *mut u8, room: u32) -> u32;
}

pub fn read(data: &[u8]) -> Result<Samples, String> {
    const MOST: usize = 50_000_000;
    // The library wants its data at an address that can be divided by 16, with some room to read ahead.
    let mut aligned = vec![0u128; data.len().div_ceil(16) + 4];
    for (to, from) in aligned.iter_mut().zip(data.chunks(16)) {
        let mut bytes = [0; 16];
        bytes[..from.len()].copy_from_slice(from);
        *to = u128::from_ne_bytes(bytes);
    }
    let (mut tracks, mut samples, mut duration) = (0, 0, 0.0);
    let start = aligned.as_ptr().cast::<c_void>();
    let size = u32::try_from(data.len()).map_err(|_| "The animation is too large")?;
    // SAFETY: the buffer is aligned and at least 64 bytes long; the size and the checksum are compared first.
    let code = unsafe { fc_acl_info(start, size, &mut tracks, &mut samples, &mut duration) };
    match code {
        0 => {}
        1 => return Err("The packed animation is incomplete".into()),
        2 => return Err("The packed animation is damaged or of an unknown version".into()),
        3 => return Err("The packed animation does not move bones".into()),
        _ => return Err("The packed animation has a format that is not supported".into()),
    }
    let (tracks, count) = (tracks as usize, samples as usize);
    if tracks == 0 || count == 0 || tracks.saturating_mul(count) > MOST {
        return Err("The packed animation is empty or too large".into());
    }
    let mut rows = vec![Transform::default(); tracks * count];
    // SAFETY: `rows` has room for every track at every moment.
    if !unsafe { fc_acl_read(start, samples, duration, rows.as_mut_ptr()) } {
        return Err("The packed animation cannot be read".into());
    }
    Ok(Samples { tracks, count, duration, rows })
}

/// Packs an animation. Only used to make files for tests.
#[cfg(feature = "encode")]
pub fn write(tracks: usize, rate: f32, rows: &[Transform]) -> Vec<u8> {
    let mut out = vec![0; rows.len() * 64 + 65_536];
    let samples = rows.len() / tracks;
    assert_eq!(rows.len(), samples * tracks);
    // SAFETY: the length of `rows` was compared, and the size of `out` is passed on.
    let size = unsafe { fc_acl_write(tracks as u32, samples as u32, rate, rows.as_ptr(), out.as_mut_ptr(), out.len() as u32) };
    out.truncate(size as usize);
    out
}

#[cfg(all(test, feature = "encode"))]
mod tests {
    use super::*;

    #[test]
    fn animations_come_back() {
        let row = |s: usize, t: usize| {
            let (sin, cos) = (s as f32 * 0.05).sin_cos();
            Transform { translation: [s as f32 * 0.1, t as f32, 0.5], rotation: [0.0, sin, 0.0, cos], scale: [1.0; 3] }
        };
        let rows: Vec<Transform> = (0..31).flat_map(|s| (0..3).map(move |t| row(s, t))).collect();
        let file = write(3, 30.0, &rows);
        assert!(file.len() > 64);
        let again = read(&file).unwrap();
        assert_eq!((again.tracks, again.count), (3, 31));
        assert!((again.duration - 1.0).abs() < 1e-5);
        for (a, b) in rows.iter().zip(&again.rows) {
            let values = |t: &Transform| t.translation.into_iter().chain(t.rotation).chain(t.scale).collect::<Vec<_>>();
            assert!(values(a).iter().zip(values(b)).all(|(a, b)| (a - b).abs() < 2e-3), "{a:?} {b:?}");
        }
        for cut in [0, 10, 70, file.len() - 1] {
            assert!(read(&file[..cut]).is_err());
        }
        let mut broken = file;
        let last = broken.len() / 2;
        broken[last] ^= 0x55;
        assert!(read(&broken).is_err());
    }
}
