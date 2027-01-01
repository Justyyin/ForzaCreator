//! Where effects come from on any car: wheels, exhausts and lamps. Names help, but no car needs them.

use std::collections::HashMap;
use torqsmith_formats::{glam::{IVec3, Vec3}, scene::{Scene, file_name}};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Spots {
    pub min: Vec3,
    pub max: Vec3,
    /// Where the wheels touch the ground: left and right, rear and front
    pub wheels: [Vec3; 2],
    pub front: [Vec3; 2],
    /// Ends of all exhaust pipes
    pub pipes: Vec<Vec3>,
    pub heads: [Vec3; 2],
    /// Points of the rear lamps, and the third brake light
    pub tails: Vec<Vec3>,
    pub third: Vec<Vec3>,
}

/// A mesh at its place on the car, with the names of its file, its own and its material
pub(super) struct Piece {
    pub name: String,
    pub points: Vec<Vec3>,
    pub indices: Vec<u32>,
}

/// What a car is made of, as far as it matters here
#[derive(Default)]
pub(super) struct Parts {
    pub pieces: Vec<Piece>,
    /// Middle of each wheel
    pub hubs: Vec<Vec3>,
    /// Lights of the light file: place, and what its lamp is called
    pub lights: Vec<(Vec3, String)>,
}

impl Parts {
    pub fn of(scene: &Scene) -> Self {
        let mut out = Self::default();
        for i in scene.instances.iter().filter(|i| !i.helper && i.stock) {
            let model = &scene.models[i.model];
            if model.path.to_lowercase().replace('\\', "/").contains("interior/") {
                continue;
            }
            // Empty models stand where a mod has moved a part into another file.
            for m in model.model.meshes.iter().filter(|m| m.in_lod(0) && !m.shadow && m.positions.len() > 8) {
                let name = format!("{} {} {}", file_name(&model.path), m.name, m.material_name).to_lowercase();
                out.pieces.push(Piece { name, points: m.positions.iter().map(|p| i.transform.transform_point3(*p)).collect(), indices: m.indices.clone() });
            }
        }
        out.hubs = scene.instances.iter().filter(|i| i.stock).filter_map(|i| i.wheel).map(|w| scene.instances[w].transform.w_axis.truncate()).collect();
        for own in &scene.extras.own_lamps {
            out.lights.extend(own.members.iter().filter_map(|m| scene.extras.lights.get(*m)).map(|p| (p.position.truncate(), own.name.to_lowercase())));
        }
        out
    }
}

fn mean(list: &[Vec3]) -> Vec3 {
    list.iter().copied().sum::<Vec3>() / list.len().max(1) as f32
}

fn has(name: &str, words: &[&str]) -> bool {
    words.iter().any(|w| name.contains(w))
}

/// Left and right of some points; one side stands for the other one if that is missing.
fn sides(list: &[Vec3], middle: f32) -> Option<[Vec3; 2]> {
    let (left, right): (Vec<Vec3>, Vec<Vec3>) = list.iter().partition(|p| p.x < middle);
    let other = |p: Vec3| Vec3::new(2.0 * middle - p.x, p.y, p.z);
    match (left.is_empty(), right.is_empty()) {
        (true, true) => None,
        (false, true) => Some([mean(&left), other(mean(&left))]),
        (true, false) => Some([other(mean(&right)), mean(&right)]),
        _ => Some([mean(&left), mean(&right)]),
    }
}

/// Evenly over the width, as many lamps are one band from side to side. Each on the outside of the car.
fn band(mut all: Vec<Vec3>) -> Vec<Vec3> {
    let high = all.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    // Reflectors sit lower in the bumper.
    all.retain(|p| p.y > high - 0.22);
    let (a, b) = all.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let half = ((b - a) / 48.0).max(0.004);
    (0..25).filter_map(|i| {
        let x = a + (b - a) * i as f32 / 24.0;
        let near: Vec<Vec3> = all.iter().copied().filter(|p| (p.x - x).abs() <= half).collect();
        let last = near.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        (!near.is_empty()).then(|| mean(&near).with_z(last))
    }).collect()
}

/// Round pipes that open to the rear: closed rings of the size of an exhaust, hollow in the middle
fn tubes<'a>(pieces: impl Iterator<Item = &'a Piece>, inside: impl Fn(Vec3) -> bool) -> Vec<Vec3> {
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut out: Vec<(Vec3, f32)> = Vec::new();
    for piece in pieces {
        // Corners at the same place are one, also where the texture is cut.
        let mut ids: HashMap<IVec3, usize> = HashMap::new();
        let (mut points, mut up) = (Vec::new(), Vec::new());
        for t in piece.indices.as_chunks::<3>().0 {
            let corners = t.map(|i| piece.points.get(i as usize).copied().unwrap_or(Vec3::INFINITY));
            if !corners.iter().all(|p| p.is_finite() && inside(*p)) {
                continue;
            }
            let n = corners.map(|p| *ids.entry((p * 2000.0).round().as_ivec3()).or_insert_with(|| {
                points.push(p);
                up.push(points.len() - 1);
                points.len() - 1
            }));
            for k in 1..3 {
                let (a, b) = (root(&mut up, n[0]), root(&mut up, n[k]));
                up[a] = b;
            }
        }
        let mut groups: HashMap<usize, Vec<Vec3>> = HashMap::new();
        for (i, p) in points.iter().enumerate() {
            groups.entry(root(&mut up, i)).or_default().push(*p);
        }
        for g in groups.into_values().filter(|g| g.len() >= 16) {
            let (low, high) = g.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let (size, center) = (high - low, (low + high) / 2.0);
            if !(0.045..0.2).contains(&size.x) || !(0.045..0.16).contains(&size.y) || size.z < 0.025 || !(0.55..2.6).contains(&(size.x / size.y)) {
                continue;
            }
            // Distance from the middle as a share of the outer edge, and all directions around it
            let around = |p: &Vec3| ((p.x - center.x) / size.x * 2.0, (p.y - center.y) / size.y * 2.0);
            let wall = g.iter().filter(|p| { let (x, y) = around(p); x.hypot(y) > 0.55 }).count();
            let mut eighths = [false; 8];
            for p in &g {
                let (x, y) = around(p);
                eighths[((y.atan2(x) / std::f32::consts::TAU + 0.5) * 7.999) as usize] = true;
            }
            if wall * 10 >= g.len() * 9 && eighths.iter().all(|e| *e) {
                out.push((Vec3::new(center.x, center.y, low.z), size.x));
            }
        }
    }
    // Pipes have a wall with two sides and a ring around: one is enough.
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut ends: Vec<Vec3> = Vec::new();
    for (p, size) in out {
        if ends.iter().all(|e| (*e - p).truncate().length() > size * 0.5) {
            ends.push(p);
        }
    }
    ends
}

impl Spots {
    /// Usual places on a car of this size
    pub fn usual(min: Vec3, max: Vec3) -> Self {
        let (wide, long, high, middle) = (max.x - min.x, max.z - min.z, max.y - min.y, (min.x + max.x) / 2.0);
        let both = |x: f32, y: f32, z: f32| [-1.0f32, 1.0].map(|s| Vec3::new(middle + s * wide * x, min.y + y, z));
        let tails = [-1.0f32, 1.0].into_iter().flat_map(|s| (0..5).map(move |k| Vec3::new(middle + s * wide * (0.27 + k as f32 * 0.04), min.y + high * 0.55, min.z + 0.03))).collect();
        Self { min, max, wheels: both(0.39, 0.06, min.z + long * 0.2), front: both(0.39, 0.06, max.z - long * 0.2), pipes: both(0.27, 0.3, min.z - 0.02).to_vec(), heads: both(0.34, high * 0.48, max.z - 0.1), tails, third: Vec::new() }
    }

    pub fn find(parts: &Parts) -> Self {
        let all = || parts.pieces.iter().flat_map(|p| p.points.iter().copied());
        let (mut min, mut max) = all().filter(|p| p.is_finite()).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
        if min.x > max.x {
            return Self::usual(Vec3::new(-0.9, 0.0, -2.2), Vec3::new(0.9, 1.3, 2.2));
        }
        let middle = Vec3::new((min.x + max.x) / 2.0, 0.0, (min.z + max.z) / 2.0);
        // An antenna does not make a car higher: the roof is where many points are.
        let mut heights: Vec<f32> = all().filter(|p| (p.z - middle.z).abs() < (max.z - min.z) * 0.3).map(|p| p.y).collect();
        if !heights.is_empty() {
            let n = (heights.len() * 995 / 1000).min(heights.len() - 1);
            max.y = *heights.select_nth_unstable_by(n, f32::total_cmp).1;
        }
        // The ground is where the tires end.
        let tire = |h: &Vec3| all().filter(|p| (p.x - h.x).abs() < 0.2 && (p.z - h.z).abs() < 0.12 && p.y < h.y).map(|p| p.y).fold(f32::MAX, f32::min);
        let lowest = parts.hubs.iter().map(tire).fold(f32::MAX, f32::min);
        if lowest < f32::MAX {
            min.y = lowest;
        }
        let mut out = Self::usual(min, max);
        let (ground, half, high) = (min.y, (max.x - min.x) / 2.0, max.y - min.y);

        for (rear, place) in [(true, &mut out.wheels), (false, &mut out.front)] {
            let list: Vec<Vec3> = parts.hubs.iter().copied().filter(|h| (h.z < middle.z) == rear).collect();
            if let Some(found) = sides(&list, middle.x) {
                *place = found.map(|p| Vec3::new(p.x, ground + 0.06, p.z));
            }
        }
        let axles = [out.wheels[0].z, out.front[0].z];

        // Lamps. First what is called so and shines, then what is called so, then the light file, then the shape.
        let named = |wanted: &dyn Fn(&str) -> bool, place: &dyn Fn(Vec3) -> bool| -> Vec<Vec3> { parts.pieces.iter().filter(|p| wanted(&p.name)).flat_map(|p| p.points.iter().copied()).filter(|p| place(*p)).collect() };
        let shines = |n: &str| has(n, &["lights_", "emissive", "emis_", "led_", "bulb", "_lit", "glow"]);
        let plate = |n: &str| has(n, &["plate", "interior", "dash", "gauge"]);
        let behind = |p: Vec3| p.z < axles[0] && p.y > ground + high * 0.28;
        let ahead = |p: Vec3| p.z > axles[1] - 0.1 && p.y > ground + high * 0.28 && (p.x - middle.x).abs() > half * 0.35;
        let red = |n: &str| has(n, &["taillight", "tail_light", "taillamp", "rearlight", "rear_light", "rearlamp", "_tail", "tailband", "brakelight", "brake_light", "_brake", "stoplight"]) && !has(n, &["caliper", "rotor", "disc", "pipe", "gate"]);
        let enough = |list: &Vec<Vec3>| {
            let (a, b) = list.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
            list.len() > 7 && b - a > half * 0.9
        };
        let center = |n: &str| has(n, &["chmsl", "thirdbrake", "third_brake", "centerbrake", "highmount"]);
        // A brake light only in the middle is the third one, whatever it is called.
        let small = |p: &Piece| p.points.iter().all(|q| (q.x - middle.x).abs() < half * 0.4);
        let third: Vec<Vec3> = parts.pieces.iter().filter(|p| center(&p.name) || p.name.contains("brake") && red(&p.name) && small(p)).flat_map(|p| p.points.iter().copied()).filter(|p| p.z < middle.z && p.y > ground + high * 0.4).collect();
        let tails = |shine: bool| -> Vec<Vec3> { parts.pieces.iter().filter(|p| red(&p.name) && !center(&p.name) && !plate(&p.name) && !(p.name.contains("brake") && small(p)) && (!shine || shines(&p.name))).flat_map(|p| p.points.iter().copied()).filter(|p| behind(*p)).collect() };
        let any = || named(&|n| shines(n) && !plate(n) && !center(n), &behind);
        let file = |words: &[&str], place: &dyn Fn(Vec3) -> bool| -> Vec<Vec3> { parts.lights.iter().filter(|l| has(&l.1, words)).map(|l| l.0).filter(|p| place(*p)).collect() };
        if let Some(list) = Some(tails(true)).filter(enough).or_else(|| Some(tails(false)).filter(enough)).or_else(|| Some(any()).filter(enough)) {
            out.tails = band(list);
        } else if let Some(two) = sides(&file(&["tail", "brake"], &|p| p.z < middle.z), middle.x) {
            out.tails = two.into_iter().flat_map(|p| [-0.1, -0.05, 0.0, 0.05, 0.1].map(|x| p + Vec3::new(x, 0.0, 0.0))).map(|p| skin(parts, p, -1.0)).collect();
        } else {
            out.tails = out.tails.iter().map(|p| skin(parts, *p, -1.0)).collect();
        }
        if !third.is_empty() {
            out.third = band(third);
        }
        let front = |n: &str| has(n, &["headlight", "head_light", "headlamp", "frontlight", "lowbeam", "highbeam"]);
        let shape = || {
            let two = out.heads.map(|p| skin(parts, p, 1.0));
            two.map(|p| p.with_z(two[0].z.min(two[1].z)))
        };
        out.heads = [named(&|n| front(n) && shines(n), &ahead), named(&front, &ahead), named(&|n| shines(n) && !has(n, &["drl", "fog"]) && !plate(n), &ahead), file(&["head", "beam"], &|p| p.z > middle.z), named(&|n| shines(n) && !plate(n), &ahead)]
            .iter().find_map(|l| sides(l, middle.x)).unwrap_or_else(shape);

        // Exhausts: round pipes low at the rear, in parts that are called so or anywhere
        let called = |n: &str| has(n, &["exhaust", "muffler", "tailpipe", "exh_"]) && !has(n, &["manifold", "header"]);
        let low = |p: Vec3| p.z < axles[0] - 0.25 && p.y > ground + 0.08 && p.y < ground + high * 0.62;
        let ends = |list: Vec<Vec3>| {
            // Only what reaches the rear of the car is an end.
            let last = list.iter().map(|p| p.z).fold(f32::MAX, f32::min);
            // They sit in the middle or in pairs, so a round part elsewhere is something else.
            let pair = |p: &Vec3| (p.x - middle.x).abs() < 0.12 || list.iter().any(|q| (q.x + p.x - 2.0 * middle.x).abs() < 0.06 && (q.y - p.y).abs() < 0.06);
            list.iter().copied().filter(|p| p.z < last + 0.25 && pair(p)).take(8).collect::<Vec<_>>()
        };
        let rear = |p: Vec3| low(p) && p.z < min.z + 0.5;
        out.pipes = [ends(tubes(parts.pieces.iter().filter(|p| called(&p.name)), low)), ends(tubes(parts.pieces.iter().filter(|p| !has(&p.name, &["wheel", "tire", "brake", "light", "suspension", "engine"])), rear))].into_iter().find(|l| !l.is_empty()).unwrap_or_else(|| {
            let list = named(&called, &low);
            let last = list.iter().map(|p| p.z).fold(f32::MAX, f32::min);
            let tip: Vec<Vec3> = list.into_iter().filter(|p| p.z < last + 0.05).collect();
            // One pipe in the middle stays one.
            if tip.is_empty() { out.pipes.iter().map(|p| skin(parts, *p, -1.0)).collect() } else if tip.iter().all(|p| (p.x - middle.x).abs() < 0.25) { vec![mean(&tip)] } else { sides(&tip, middle.x).map_or(Vec::new(), |s| s.to_vec()) }
        });
        out
    }
}

/// The outside of the car at this height and width, seen from the rear (-1) or the front (1)
fn skin(parts: &Parts, at: Vec3, side: f32) -> Vec3 {
    let mut best: Option<f32> = None;
    for p in parts.pieces.iter().flat_map(|p| &p.points) {
        if (p.x - at.x).abs() < 0.08 && (p.y - at.y).abs() < 0.08 && p.z * side > 0.0 {
            best = Some(best.map_or(p.z, |b| if p.z * side > b * side { p.z } else { b }));
        }
    }
    best.map_or(at, |z| at.with_z(z + side * 0.01))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(name: &str, points: Vec<Vec3>) -> Piece {
        let indices = (0..points.len() as u32 / 3 * 3).collect();
        Piece { name: name.into(), points, indices }
    }

    fn block(name: &str, low: Vec3, high: Vec3) -> Piece {
        let n = 12;
        let at = |i: usize| i as f32 / (n - 1) as f32;
        let points = (0..n * n * n).map(|i| low + (high - low) * Vec3::new(at(i % n), at(i / n % n), at(i / n / n))).collect();
        piece(name, points)
    }

    fn pipe(name: &str, x: f32, y: f32, z: f32) -> Piece {
        let ring = |z: f32| (0..16).map(move |i| { let a = i as f32 / 16.0 * std::f32::consts::TAU; Vec3::new(x + a.cos() * 0.045, y + a.sin() * 0.045, z) });
        let points: Vec<Vec3> = ring(z).chain(ring(z + 0.12)).collect();
        let indices = (0..16u32).flat_map(|i| { let j = (i + 1) % 16; [i, j, i + 16, j, j + 16, i + 16] }).collect();
        Piece { name: name.into(), points, indices }
    }

    fn hubs() -> Vec<Vec3> {
        [(-0.8, -1.3), (0.8, -1.3), (-0.8, 1.4), (0.8, 1.4)].map(|(x, z)| Vec3::new(x, 0.33, z)).to_vec()
    }

    fn body() -> Vec<Piece> {
        vec![block("body", Vec3::new(-0.9, 0.15, -2.2), Vec3::new(0.9, 1.3, 2.3)), block("tire", Vec3::new(-0.9, 0.0, -1.35), Vec3::new(-0.7, 0.6, -1.25))]
    }

    #[test]
    fn names_light_file_or_shape() {
        // A car with the usual names and two pipes
        let mut pieces = body();
        pieces.push(block("taillightl_a lights_bump", Vec3::new(-0.8, 0.7, -2.15), Vec3::new(-0.5, 0.8, -2.1)));
        pieces.push(block("taillightr_a lights_bump", Vec3::new(0.5, 0.7, -2.15), Vec3::new(0.8, 0.8, -2.1)));
        pieces.push(block("taillightchmsl_a lights_bump", Vec3::new(-0.15, 1.1, -1.9), Vec3::new(0.15, 1.12, -1.88)));
        pieces.push(block("headlightl_a lights_bump", Vec3::new(-0.8, 0.6, 2.0), Vec3::new(-0.6, 0.7, 2.1)));
        pieces.extend([-0.5, 0.5].map(|x| pipe("exhaust_a metal", x, 0.3, -2.25)));
        let s = Spots::find(&Parts { pieces, hubs: hubs(), lights: Vec::new() });
        assert!(s.tails.len() > 6 && s.tails.iter().all(|p| (0.7..=0.8).contains(&p.y) && p.x.abs() >= 0.49 && p.z < -2.1), "{s:?}");
        assert!(!s.third.is_empty() && s.third.iter().all(|p| p.y > 1.0));
        assert!((s.heads[0].x + 0.7).abs() < 0.02 && (s.heads[1].x - 0.7).abs() < 0.02, "{:?}", s.heads);
        assert_eq!(s.pipes.len(), 2);
        assert!(s.min.y.abs() < 0.01 && (s.wheels[0] - Vec3::new(-0.8, 0.06, -1.3)).length() < 0.01);

        // No names at all: one pipe is found by its shape, lamps by the light file
        let mut pieces = body();
        pieces.push(pipe("x", 0.1, 0.3, -2.25));
        pieces.push(pipe("x", 0.5, 0.5, -2.25));
        let lights = [(-0.7, "tail"), (0.7, "tail")].map(|(x, n)| (Vec3::new(x, 0.75, -2.0), n.to_owned())).to_vec();
        let s = Spots::find(&Parts { pieces, hubs: hubs(), lights });
        assert!(s.pipes.len() == 1 && (s.pipes[0].x - 0.1).abs() < 0.01, "{:?}", s.pipes);
        assert!(s.tails.iter().all(|p| (p.y - 0.75).abs() < 0.01 && p.z < -2.15), "{:?}", s.tails);

        // Only a body: everything lies on it. And nothing at all is no crash.
        let s = Spots::find(&Parts { pieces: body(), ..Parts::default() });
        assert!(s.pipes.len() == 2 && s.tails.iter().chain(&s.pipes).all(|p| (p.z + 2.21).abs() < 0.02) && s.heads.iter().all(|p| p.z > 2.25), "{s:?}");
        Spots::find(&Parts::default());
    }

    /// The same car without any names must give nearly the same places.
    #[test]
    fn a_real_car_without_names() {
        let Ok(car) = std::env::var("TORQSMITH_CAR") else { return };
        let loaded = crate::loader::load(std::path::Path::new(&car), &|_| {}).unwrap();
        let start = std::time::Instant::now();
        let mut parts = Parts::of(&loaded.scene);
        let a = Spots::find(&parts);
        println!("{:?}\n{a:#.2?}", start.elapsed());
        parts.pieces.iter_mut().for_each(|p| p.name.clear());
        let b = Spots::find(&parts);
        println!("without names {b:#.2?}");
        let width = a.max.x - a.min.x;
        for s in [&a, &b] {
            assert!(!s.pipes.is_empty() && s.pipes.iter().all(|p| p.z < s.wheels[0].z && p.y < s.min.y + 0.7));
            assert!(s.tails.len() > 5 && s.tails.iter().all(|p| p.z < s.wheels[0].z && p.x.abs() < width / 2.0));
            assert!(s.heads[0].x < 0.0 && s.heads[1].x > 0.0 && s.heads[0].z > s.front[0].z);
        }
    }
}
