//! What a game sends while you drive, and a setup worked out from the data of a car.

/// One moment of a drive
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    /// Seconds since the game started
    pub time: f32,
    pub racing: bool,
    /// km/h
    pub speed: f32,
    pub rpm: f32,
    pub max_rpm: f32,
    pub idle_rpm: f32,
    /// kW and Nm
    pub power: f32,
    pub torque: f32,
    /// Bar above the air
    pub boost: f32,
    /// To the side and forward, in g
    pub side: f32,
    pub forward: f32,
    /// 0 to 1
    pub throttle: f32,
    pub brake: f32,
    pub clutch: f32,
    pub handbrake: f32,
    /// -1 to 1
    pub steer: f32,
    /// 0 is reverse
    pub gear: u8,
    /// Front left, front right, rear left, rear right: °C, slip (1 is the limit), springs (0 long, 1 pressed)
    pub heat: [f32; 4],
    pub slip: [f32; 4],
    pub springs: [f32; 4],
    /// Meters, from above
    pub place: [f32; 2],
    pub car: i32,
    pub class: i32,
    pub index: i32,
    /// 0 front, 1 rear, 2 all wheels
    pub drive: i32,
    pub cylinders: i32,
    pub lap: f32,
    pub last_lap: f32,
    pub best_lap: f32,
    pub fuel: f32,
}

fn f(d: &[u8], at: usize) -> f32 {
    d.get(at..at + 4).map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).clamp(-1e9, 1e9)
}
fn i(d: &[u8], at: usize) -> i32 {
    d.get(at..at + 4).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Reads a packet of Forza (Data Out) or BeamNG.drive (OutGauge). `None` for anything else.
pub fn read(d: &[u8]) -> Option<Moment> {
    let mut m = match d.len() {
        // Horizon has 12 bytes more in the middle than Motorsport.
        232 | 311 | 323 | 324 | 331 => forza(d),
        92 | 96 => outgauge(d),
        _ => return None,
    };
    // A broken packet must not reach the display.
    for v in [&mut m.speed, &mut m.rpm, &mut m.max_rpm, &mut m.power, &mut m.torque, &mut m.boost, &mut m.side, &mut m.forward] {
        if !v.is_finite() {
            *v = 0.0;
        }
    }
    Some(m)
}

fn forza(d: &[u8]) -> Moment {
    let four = |at: usize| [f(d, at), f(d, at + 4), f(d, at + 8), f(d, at + 12)];
    let mut m = Moment {
        racing: i(d, 0) != 0,
        time: i(d, 4) as u32 as f32 / 1000.0,
        max_rpm: f(d, 8),
        idle_rpm: f(d, 12),
        rpm: f(d, 16),
        side: f(d, 20) / 9.81,
        forward: f(d, 28) / 9.81,
        speed: (f(d, 32).powi(2) + f(d, 36).powi(2) + f(d, 40).powi(2)).sqrt() * 3.6,
        springs: four(68),
        slip: four(180),
        car: i(d, 212),
        class: i(d, 216),
        index: i(d, 220),
        drive: i(d, 224),
        cylinders: i(d, 228),
        ..Moment::default()
    };
    if d.len() > 232 {
        let o = if d.len() >= 323 && d.len() != 331 { 244 } else { 232 };
        m.place = [f(d, o), f(d, o + 8)];
        m.speed = f(d, o + 12) * 3.6;
        m.power = f(d, o + 16) / 1000.0;
        m.torque = f(d, o + 20);
        // Temperatures are in Fahrenheit, pressure in psi.
        m.heat = four(o + 24).map(|t| (t - 32.0) / 1.8);
        m.boost = f(d, o + 40) * 0.0689;
        m.fuel = f(d, o + 44);
        m.best_lap = f(d, o + 52);
        m.last_lap = f(d, o + 56);
        m.lap = f(d, o + 60);
        let b = |at: usize| f32::from(d.get(o + at).copied().unwrap_or(0)) / 255.0;
        (m.throttle, m.brake, m.clutch, m.handbrake) = (b(71), b(72), b(73), b(74));
        m.gear = d.get(o + 75).copied().unwrap_or(0);
        m.steer = f32::from(d.get(o + 76).copied().unwrap_or(0) as i8) / 127.0;
    }
    m
}

fn outgauge(d: &[u8]) -> Moment {
    Moment {
        racing: true,
        time: i(d, 0) as u32 as f32 / 1000.0,
        gear: d[10],
        speed: f(d, 12) * 3.6,
        rpm: f(d, 16),
        boost: f(d, 20),
        fuel: f(d, 28),
        throttle: f(d, 48),
        brake: f(d, 52),
        clutch: f(d, 56),
        ..Moment::default()
    }
}

pub const COLUMNS: &str = "time_s,speed_kmh,rpm,gear,throttle,brake,steer,side_g,forward_g,power_kw,torque_nm,boost_bar,tire_fl_c,tire_fr_c,tire_rl_c,tire_rr_c,slip_fl,slip_fr,slip_rl,slip_rr,spring_fl,spring_fr,spring_rl,spring_rr,x,y,lap_s";

pub fn table(all: &[Moment]) -> String {
    let mut out = format!("{COLUMNS}\n");
    for m in all {
        let mut row: Vec<String> = [m.time, m.speed, m.rpm].iter().map(|v| format!("{v:.3}")).collect();
        row.push(m.gear.to_string());
        row.extend([m.throttle, m.brake, m.steer, m.side, m.forward, m.power, m.torque, m.boost].iter().chain(&m.heat).chain(&m.slip).chain(&m.springs).chain(&m.place).chain([&m.lap]).map(|v| format!("{v:.3}")));
        out += &row.join(",");
        out.push('\n');
    }
    out
}

/// Reads a table that was saved here. Lines that are no moments are left out.
pub fn read_table(text: &str) -> Option<Vec<Moment>> {
    let mut lines = text.lines();
    if lines.next()?.trim() != COLUMNS {
        return None;
    }
    Some(lines.filter_map(|l| {
        let v: Vec<f32> = l.split(',').map(str::parse).collect::<std::result::Result<_, _>>().ok()?;
        let four = |i: usize| [v[i], v[i + 1], v[i + 2], v[i + 3]];
        (v.len() == 27 && v.iter().all(|x| x.is_finite())).then(|| Moment {
            time: v[0], racing: true, speed: v[1], rpm: v[2], gear: v[3] as u8, throttle: v[4], brake: v[5], steer: v[6], side: v[7], forward: v[8],
            power: v[9], torque: v[10], boost: v[11], heat: four(12), slip: four(16), springs: four(20), place: [v[24], v[25]], lap: v[26],
            ..Moment::default()
        })
    }).collect())
}

/// Power and torque over the speed of the engine, as on a test bench: kW and Nm at full throttle, for every 100 rpm
pub fn bench(all: &[Moment]) -> Vec<[f32; 3]> {
    let mut steps: std::collections::BTreeMap<u32, [f32; 2]> = Default::default();
    for m in all.iter().filter(|m| m.throttle > 0.95 && m.brake < 0.05 && m.power > 0.0 && m.torque > 0.0 && (300.0..30_000.0).contains(&m.rpm)) {
        // The most of each step: less is a gear change or a wheel that grips late.
        let s = steps.entry((m.rpm / 100.0).round() as u32).or_default();
        *s = [s[0].max(m.power), s[1].max(m.torque)];
    }
    steps.into_iter().map(|(r, [p, t])| [r as f32 * 100.0, p, t]).collect()
}

/// The best times of a drive
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    /// Seconds from standing to 100 and 200 km/h, and from 100 to 200
    pub to_100: Option<f32>,
    pub to_200: Option<f32>,
    pub from_100: Option<f32>,
    /// Seconds and km/h after 402.3 and 804.7 m
    pub quarter: Option<[f32; 2]>,
    pub half: Option<[f32; 2]>,
    /// Meters from 100 km/h to a stop
    pub stop: Option<f32>,
    pub top: f32,
    pub boost: f32,
}

pub fn times(all: &[Moment]) -> Times {
    fn better(old: &mut Option<f32>, new: f32) {
        *old = Some(old.map_or(new, |o| o.min(new)));
    }
    let mut out = Times::default();
    // Since the car stood: time and way. Since it drove 100: time. Since it braked at 100: way.
    let (mut start, mut hundred, mut braking): (Option<[f32; 2]>, Option<f32>, Option<f32>) = (None, None, None);
    for w in all.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = b.time - a.time;
        (out.top, out.boost) = (out.top.max(b.speed), out.boost.max(b.boost));
        // A pause, or a jump back in the game
        if !(0.0..0.5).contains(&d) {
            (start, hundred, braking) = (None, None, None);
            continue;
        }
        let way = (a.speed + b.speed) / 7.2 * d;
        // The point between two moments where a speed was passed
        let when = |v: f32| a.time + d * ((v - a.speed) / (b.speed - a.speed)).clamp(0.0, 1.0);
        let passed = |v: f32| a.speed < v && b.speed >= v;
        if b.speed < 1.0 {
            start = Some([b.time, 0.0]);
        } else if let Some([t, m]) = &mut start {
            let before = *m;
            *m += way;
            for (long, best) in [(402.336, &mut out.quarter), (804.672, &mut out.half)] {
                if before < long && *m >= long {
                    let share = (long - before) / way.max(1e-6);
                    let new = [a.time + d * share - *t, a.speed + (b.speed - a.speed) * share];
                    if best.is_none_or(|o| new[0] < o[0]) {
                        *best = Some(new);
                    }
                }
            }
            if passed(100.0) {
                better(&mut out.to_100, when(100.0) - *t);
            }
            if passed(200.0) {
                better(&mut out.to_200, when(200.0) - *t);
            }
        }
        if passed(100.0) {
            hundred = Some(when(100.0));
        } else if b.speed < 100.0 {
            hundred = None;
        }
        if let Some(t) = hundred.filter(|_| passed(200.0)) {
            better(&mut out.from_100, when(200.0) - t);
        }
        if a.speed >= 100.0 && b.speed < 100.0 && b.brake > 0.5 {
            braking = Some(0.0);
        }
        braking = braking.filter(|_| b.brake > 0.5 || b.speed < 5.0).map(|m| m + way);
        if let Some(m) = braking.filter(|_| b.speed < 1.0) {
            better(&mut out.stop, m);
            braking = None;
        }
    }
    out
}

/// What a recorded drive says about the setup
pub fn advice(all: &[Moment]) -> Vec<String> {
    let moving: Vec<&Moment> = all.iter().filter(|m| m.racing && m.speed > 30.0).collect();
    if moving.len() < 120 {
        return vec!["Drive for at least a few corners while recording. There is not enough yet to say something.".into()];
    }
    let mean = |list: &[&Moment], get: &dyn Fn(&Moment) -> f32| list.iter().map(|m| get(m)).sum::<f32>() / list.len().max(1) as f32;
    let mut out = Vec::new();
    let corner: Vec<&Moment> = moving.iter().copied().filter(|m| m.side.abs() > 0.6 && m.brake < 0.1).collect();
    if corner.len() > 30 {
        let front = mean(&corner, &|m| (m.slip[0].abs() + m.slip[1].abs()) / 2.0);
        let rear = mean(&corner, &|m| (m.slip[2].abs() + m.slip[3].abs()) / 2.0);
        if front > rear * 1.2 {
            out.push(format!("In corners the front tires slide more ({front:.2}) than the rear ones ({rear:.2}): the car pushes outwards. Soften the front anti-roll bar or the front springs, or give the front more wing."));
        } else if rear > front * 1.2 {
            out.push(format!("In corners the rear tires slide more ({rear:.2}) than the front ones ({front:.2}): the rear comes around. Soften the rear anti-roll bar, lower the lock of the differential, or give the rear more wing."));
        } else {
            out.push(format!("Front and rear slide alike in corners ({front:.2} and {rear:.2}). The balance is good."));
        }
    }
    let heat = [0, 1, 2, 3].map(|i| mean(&moving, &|m| m.heat[i]));
    if heat.iter().all(|h| *h > 1.0) {
        for (name, a, b) in [("front", heat[0], heat[1]), ("rear", heat[2], heat[3])] {
            let t = (a + b) / 2.0;
            if t > 105.0 {
                out.push(format!("The {name} tires run hot ({t:.0} °C). Raise their pressure a little or slide less."));
            } else if t < 65.0 {
                out.push(format!("The {name} tires stay cold ({t:.0} °C). Lower their pressure a little."));
            }
        }
    }
    let bottom = |i: usize| moving.iter().filter(|m| m.springs[i] > 0.97 || m.springs[i + 1] > 0.97).count() as f32 / moving.len() as f32;
    for (name, share) in [("front", bottom(0)), ("rear", bottom(2))] {
        if share > 0.01 {
            out.push(format!("The {name} suspension hits its end in {:.0} % of the drive. Raise the car there or take stiffer springs.", (share * 100.0).max(1.0)));
        }
    }
    let braking: Vec<&Moment> = moving.iter().copied().filter(|m| m.brake > 0.7).collect();
    if braking.len() > 20 {
        let (front, rear) = (mean(&braking, &|m| (m.slip[0].abs() + m.slip[1].abs()) / 2.0), mean(&braking, &|m| (m.slip[2].abs() + m.slip[3].abs()) / 2.0));
        if front > 1.3 && front > rear * 1.3 {
            out.push("The front wheels lock when braking. Move the brake balance to the rear or lower the pressure.".into());
        } else if rear > 1.3 && rear > front * 1.3 {
            out.push("The rear wheels lock when braking. Move the brake balance to the front.".into());
        }
    }
    let limit = moving.iter().filter(|m| m.max_rpm > 0.0 && m.rpm > m.max_rpm * 0.985 && m.throttle > 0.9).count() as f32 / moving.len() as f32;
    if limit > 0.03 {
        out.push(format!("The engine is at its limit in {:.0} % of the drive. Make the gears longer.", limit * 100.0));
    }
    let spin: Vec<&Moment> = moving.iter().copied().filter(|m| m.throttle > 0.9 && m.speed < 120.0).collect();
    if spin.len() > 30 && mean(&spin, &|m| m.slip[2].abs().max(m.slip[0].abs())) > 1.4 {
        out.push("The driven wheels spin when accelerating. Make the first gears longer or lower the lock under power.".into());
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    Road,
    Drift,
    Dirt,
    CrossCountry,
    Drag,
}

pub const USES: [(Use, &str); 5] = [(Use::Road, "Road"), (Use::Drift, "Drift"), (Use::Dirt, "Dirt"), (Use::CrossCountry, "Cross country"), (Use::Drag, "Drag")];

/// What is known about a car
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Car {
    /// kg
    pub weight: f32,
    /// Percent on the front axle
    pub front: f32,
    /// kW
    pub power: f32,
    /// 0 front, 1 rear, 2 all wheels
    pub drive: u8,
    pub gears: u8,
    pub red_line: f32,
    /// km/h
    pub top_speed: f32,
    /// Height of the driven wheel in cm
    pub wheel: f32,
    pub purpose: Use,
    /// More than 0 turns in sooner, less is calmer
    pub turn: f32,
}

impl Default for Car {
    fn default() -> Self {
        Self { weight: 1450.0, front: 52.0, power: 350.0, drive: 1, gears: 6, red_line: 7500.0, top_speed: 300.0, wheel: 67.0, purpose: Use::Road, turn: 0.0 }
    }
}

/// Group, name, front, rear (or only one value) and unit
pub type Line = (&'static str, &'static str, f32, Option<f32>, &'static str);

/// A setup to start with. The values come from weight and balance: each axle gets stiffness for what it carries.
pub fn setup(c: &Car) -> Vec<Line> {
    let front = (c.front / 100.0).clamp(0.3, 0.7);
    let rear = 1.0 - front;
    let t = c.turn.clamp(-1.0, 1.0) * 0.08;
    // How often the body swings in a second: stiff on the road, soft off it
    let (swing, damp, low) = match c.purpose {
        Use::Road => (2.3, 0.72, 0.25),
        Use::Drift => (2.1, 0.68, 0.3),
        Use::Dirt => (1.65, 0.6, 0.65),
        Use::CrossCountry => (1.45, 0.58, 0.95),
        Use::Drag => (1.7, 0.55, 0.35),
    };
    // N/mm at the wheel: (2 pi f)^2 m / 1000
    let spring = |share: f32, f: f32| (std::f32::consts::TAU * f).powi(2) * c.weight * share / 2.0 / 1000.0;
    let (sf, sr) = (spring(front, swing * (1.0 - t)), spring(rear, swing * (1.04 + t)));
    // The bars go by the weight on the axle, from 1 to 65.
    let bar = |share: f32, more: f32| (1.0 + 64.0 * share * if matches!(c.purpose, Use::Dirt | Use::CrossCountry) { 0.45 } else { 0.9 } * more).clamp(1.0, 65.0);
    let rebound = |share: f32| (1.0 + 19.0 * share * damp).clamp(1.0, 20.0);
    let (rf, rr) = (rebound(front), rebound(rear));
    let (psi, camber, toe, caster): (_, _, _, f32) = match c.purpose {
        Use::Road => ((2.05, 2.05), (-1.5, -1.0), (0.0, 0.0), 5.5),
        Use::Drift => ((2.1, 1.9), (-5.0, -0.8), (0.2, 0.0), 7.0),
        Use::Dirt => ((1.75, 1.75), (-0.8, -0.5), (0.0, 0.0), 5.0),
        Use::CrossCountry => ((1.5, 1.5), (-0.5, -0.3), (0.0, 0.0), 5.0),
        Use::Drag => ((3.4, 1.1), (0.0, 0.0), (0.0, 0.0), 7.0),
    };
    let mut out: Vec<Line> = vec![
        ("Tires", "Pressure", psi.0, Some(psi.1), "bar"),
        ("Alignment", "Camber", camber.0, Some(camber.1), "°"),
        ("Alignment", "Toe", toe.0, Some(toe.1), "°"),
        ("Alignment", "Caster", caster, None, "°"),
        ("Springs", "Stiffness", sf, Some(sr), "N/mm"),
        ("Springs", "Height, from low 0 to high 1", low, Some(low), ""),
        ("Anti-roll bars", "Stiffness", bar(front, 1.0 - t * 2.0), Some(bar(rear, 1.0 + t * 2.0)), ""),
        ("Damping", "Rebound", rf, Some(rr), ""),
        ("Damping", "Bump", (rf * 0.63).max(1.0), Some((rr * 0.63).max(1.0)), ""),
    ];
    let brake = (50.0 + (c.front - 50.0) * 0.4).clamp(45.0, 58.0);
    out.push(("Brakes", "Balance to the front", if c.purpose == Use::Drift { brake - 4.0 } else { brake }, None, "%"));
    out.push(("Brakes", "Pressure", if c.purpose == Use::Road { 110.0 } else { 100.0 }, None, "%"));
    let strong = (c.power / c.weight * 100.0).clamp(0.0, 60.0);
    let locks = |driving: f32, coasting: f32| (driving, Some(coasting));
    if c.drive != 1 {
        let (a, b) = if c.drive == 0 { locks((30.0 + strong * 0.6).min(65.0), 5.0) } else { locks(28.0, 2.0) };
        out.push(("Differential", "Front: under power, off the gas", a, b, "%"));
    }
    if c.drive != 0 {
        let (a, b) = match c.purpose { Use::Drift => locks(100.0, 100.0), Use::Drag => locks(100.0, 0.0), _ => locks((75.0 - strong * 0.5).max(40.0), 18.0) };
        out.push(("Differential", "Rear: under power, off the gas", a, b, "%"));
    }
    if c.drive == 2 {
        out.push(("Differential", "Power to the rear", if c.purpose == Use::Drift { 85.0 } else if matches!(c.purpose, Use::Dirt | Use::CrossCountry) { 60.0 } else { 68.0 }, None, "%"));
    }
    // Gears: the last one reaches the top speed at the red line, the others get closer to each other.
    let gears = c.gears.clamp(3, 10);
    let round = std::f32::consts::PI * c.wheel / 100.0;
    let total = c.red_line / 60.0 * round / (c.top_speed.max(60.0) / 3.6);
    let last = if gears > 6 { 0.68 } else { 0.85 };
    let end = (total / last).clamp(2.2, 6.1);
    let first = if c.purpose == Use::Drag || strong > 30.0 { 2.6 } else { 3.0 };
    out.push(("Gears", "Final drive", end, None, ""));
    const NAMES: [&str; 10] = ["1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th", "10th"];
    let last = total / end;
    for g in 0..gears {
        let at = f32::from(g) / f32::from(gears - 1);
        // Even steps in speed near the top, larger ones at the start
        let ratio = 1.0 / (1.0 / first + (1.0 / last - 1.0 / first) * at.powf(1.05));
        out.push(("Gears", NAMES[usize::from(g)], ratio, None, ""));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_bench() {
        // 5 m/s² for 15 s, then 10 m/s² against it
        let drive: Vec<Moment> = (0..1500).map(|i| {
            let t = i as f32 / 60.0;
            let v = if t < 1.0 { 0.0 } else if t < 16.0 { (t - 1.0) * 5.0 } else { (75.0 - (t - 16.0) * 10.0).max(0.0) };
            Moment { time: t, racing: true, speed: v * 3.6, rpm: 1000.0 + v * 80.0, throttle: f32::from(t < 16.0), brake: f32::from(t >= 16.0), power: v * 4.0, torque: 400.0, boost: 1.2, ..Moment::default() }
        }).collect();
        let t = times(&drive);
        let near = |a: Option<f32>, b: f32| assert!((a.unwrap() - b).abs() < 0.06, "{a:?} {b}");
        near(t.to_100, 5.556);
        near(t.to_200, 11.111);
        near(t.from_100, 5.556);
        near(t.quarter.map(|q| q[0]), (2.0 * 402.336f32 / 5.0).sqrt());
        assert!((t.quarter.unwrap()[1] - 228.3).abs() < 1.0 && t.half.is_some() && (t.top - 270.0).abs() < 1.5 && t.boost == 1.2);
        assert!((t.stop.unwrap() - 38.6).abs() < 1.0, "{t:?}");
        let b = bench(&drive);
        assert!(b.len() > 50 && b.windows(2).all(|w| w[0][0] < w[1][0] && w[0][1] <= w[1][1]) && b[0][2] == 400.0);
        let again = read_table(&table(&drive)).unwrap();
        assert!(again.len() == drive.len() && times(&again).to_100.is_some() && read_table("a,b").is_none());
        assert_eq!(times(&[]), Times::default());
    }

    #[test]
    fn packets_of_the_games() {
        let mut d = vec![0u8; 324];
        let mut put = |at: usize, v: f32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(8, 8000.0);
        put(16, 6500.0);
        put(20, 9.81);
        put(244, 100.0);
        put(252, -50.0);
        put(256, 50.0);
        put(260, 300_000.0);
        put(268, 212.0);
        put(180, 0.9);
        d[0] = 1;
        d[315] = 255;
        d[316] = 51;
        d[319] = 4;
        d[320] = (-127i8) as u8;
        let m = read(&d).unwrap();
        assert!(m.racing && m.gear == 4 && m.place == [100.0, -50.0]);
        assert!((m.speed - 180.0).abs() < 0.01 && (m.power - 300.0).abs() < 0.01 && (m.heat[0] - 100.0).abs() < 0.01);
        assert_eq!((m.throttle, m.brake, m.steer, m.side), (1.0, 0.2, -1.0, 1.0));
        let mut g = vec![0u8; 96];
        g[10] = 3;
        g[12..16].copy_from_slice(&20f32.to_le_bytes());
        assert_eq!(read(&g).map(|m| (m.gear, m.speed)), Some((3, 72.0)));
        assert!(read(&[1, 2, 3]).is_none());
        let t = table(&[m]);
        assert!(t.lines().all(|l| l.split(',').count() == COLUMNS.split(',').count()), "{t}");
    }

    #[test]
    fn the_drive_gives_advice() {
        let m = Moment { racing: true, speed: 100.0, side: 1.0, slip: [1.5, 1.5, 0.6, 0.6], heat: [120.0, 120.0, 80.0, 80.0], throttle: 0.5, max_rpm: 8000.0, rpm: 5000.0, ..Moment::default() };
        let a = advice(&vec![m; 300]).join("\n");
        assert!(a.contains("pushes outwards") && a.contains("front tires run hot"), "{a}");
        assert_eq!(advice(&[m]).len(), 1);
    }

    #[test]
    fn setups_are_possible() {
        for (purpose, _) in USES {
            for drive in 0..3 {
                for gears in 3..=10 {
                    let car = Car { purpose, drive, gears, ..Car::default() };
                    let s = setup(&car);
                    assert!(s.iter().all(|l| l.2.is_finite() && l.3.is_none_or(f32::is_finite)));
                    let g: Vec<f32> = s.iter().filter(|l| l.0 == "Gears" && l.1 != "Final drive").map(|l| l.2).collect();
                    assert!(g.len() == usize::from(gears) && g.windows(2).all(|w| w[0] > w[1]), "{g:?}");
                    let end = s.iter().find(|l| l.1 == "Final drive").unwrap().2;
                    let top = car.red_line / 60.0 * std::f32::consts::PI * car.wheel / 100.0 / (end * g[g.len() - 1]) * 3.6;
                    assert!((top - car.top_speed).abs() < 2.0, "{top}");
                }
            }
        }
        let heavy = |front| setup(&Car { front, ..Car::default() }).iter().find(|l| l.0 == "Springs").map(|l| (l.2, l.3.unwrap())).unwrap();
        assert!(heavy(60.0).0 > heavy(60.0).1 && heavy(40.0).0 < heavy(40.0).1);
    }
}
