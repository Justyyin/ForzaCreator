//! Telemetry and setup: what the game sends while you drive, recorded and read, and a setup to start with.

use crate::{
    app::Shared,
    kit::{self, ToolPage},
    theme::{self, Kind, palette, strong},
};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use std::{
    net::UdpSocket,
    path::PathBuf,
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};
use torqsmith_formats::telemetry::{self, Car, Moment, USES};

/// An hour at sixty a second
const MOST: usize = 216_000;

#[derive(Default)]
struct Line {
    now: Moment,
    heard: Option<Instant>,
    recorded: Vec<Moment>,
    recording: bool,
    /// The last seconds, for the curves
    recent: std::collections::VecDeque<Moment>,
}

/// Listens until it is dropped
struct Receiver {
    line: Arc<Mutex<Line>>,
    stop: Arc<AtomicBool>,
}

impl Receiver {
    fn start(ctx: &egui::Context, port: u16) -> Result<Self, String> {
        // Only this computer, unless the game runs on another one.
        let socket = UdpSocket::bind(("0.0.0.0", port)).map_err(|e| format!("Port {port} cannot be used: {e}. Choose another one here and in the game."))?;
        socket.set_read_timeout(Some(Duration::from_millis(200))).map_err(|e| e.to_string())?;
        let (line, stop) = (Arc::<Mutex<Line>>::default(), Arc::<AtomicBool>::default());
        let (to, end, ctx) = (line.clone(), stop.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut packet = [0; 2048];
            while !end.load(Ordering::Relaxed) {
                let Ok((size, _)) = socket.recv_from(&mut packet) else { continue };
                let (Some(m), Ok(mut line)) = (telemetry::read(&packet[..size]), to.lock()) else { continue };
                line.now = m;
                line.heard = Some(Instant::now());
                line.recent.push_back(m);
                if line.recent.len() > 900 {
                    line.recent.pop_front();
                }
                if line.recording && m.racing && line.recorded.len() < MOST {
                    line.recorded.push(m);
                }
                ctx.request_repaint();
            }
        });
        Ok(Self { line, stop })
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub struct TelemetryPage {
    tab: u8,
    /// Drives to compare, with their names
    drives: Vec<(String, Vec<Moment>)>,
    port: u16,
    receiver: Option<Receiver>,
    car: Car,
    advice: Vec<String>,
}

impl Default for TelemetryPage {
    fn default() -> Self {
        Self { tab: 0, drives: Vec::new(), port: 5607, receiver: None, car: Car::default(), advice: Vec::new() }
    }
}

fn time(s: f32) -> String {
    if s <= 0.0 { "-".into() } else { format!("{}:{:06.3}", (s / 60.0) as u32, s % 60.0) }
}

/// Green at the right temperature, blue below, red above
fn warmth(c: f32) -> Color32 {
    let t = ((c - 40.0) / 80.0).clamp(0.0, 1.0);
    if t < 0.5 {
        Color32::from_rgb(70, 110, 200).lerp_to_gamma(Color32::from_rgb(70, 180, 100), t * 2.0)
    } else {
        Color32::from_rgb(70, 180, 100).lerp_to_gamma(Color32::from_rgb(225, 70, 55), t * 2.0 - 1.0)
    }
}

fn bar(ui: &mut Ui, text: &str, share: f32, color: Color32) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(74.0, 18.0), Sense::hover());
        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.0), palette(ui).secondary);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
        ui.painter().rect_filled(rect, 5.0, palette(ui).control);
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(rect.width() * share.clamp(0.0, 1.0), rect.height())), 5.0, color);
    });
}

fn curve(ui: &Ui, rect: Rect, list: &[f32], low: f32, high: f32, color: Color32) {
    if list.len() > 1 {
        let points: Vec<Pos2> = list.iter().enumerate().map(|(i, v)| pos2(rect.left() + rect.width() * i as f32 / (list.len() - 1) as f32, rect.bottom() - rect.height() * ((v - low) / (high - low)).clamp(0.0, 1.0))).collect();
        ui.painter().add(egui::Shape::line(points, Stroke::new(1.6, color)));
    }
}

/// Colors of the drives, easy to tell apart on dark ground
const DRIVES: [Color32; 4] = [Color32::from_rgb(235, 235, 240), Color32::from_rgb(90, 160, 250), Color32::from_rgb(240, 170, 60), Color32::from_rgb(90, 205, 130)];

impl TelemetryPage {
    fn add(&mut self, shared: &mut Shared, path: &std::path::Path) {
        if self.drives.len() >= DRIVES.len() {
            return shared.error("Four drives can be compared at once. Remove one first.");
        }
        match std::fs::read_to_string(path).ok().and_then(|t| telemetry::read_table(&t)) {
            Some(d) if !d.is_empty() => self.drives.push((kit::file_name(path).trim_end_matches(".csv").to_owned(), d)),
            _ => shared.error(format!("{} is no drive that was saved on this page.", kit::file_name(path))),
        }
    }

    /// Power over the speed of the engine, and the times of up to four drives
    fn compare(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let recorded = self.receiver.as_ref().and_then(|r| r.line.lock().ok().map(|l| (l.recorded.len(), l.recording))).unwrap_or_default();
        ui.horizontal(|ui| {
            if kit::command(ui, icon::PLUS, "Add the recorded drive", "The one you recorded under Live", recorded.0 > 60 && !recorded.1 && self.drives.len() < DRIVES.len())
                && let Some(line) = self.receiver.as_ref().and_then(|r| r.line.lock().ok())
            {
                self.drives.push((format!("Drive {}", self.drives.len() + 1), line.recorded.clone()));
            }
            if kit::command(ui, icon::FOLDER_OPEN, "Open a drive", "A table you saved under Live", self.drives.len() < DRIVES.len())
                && let Some(path) = kit::pick("Table", &["csv"])
            {
                self.add(shared, &path);
            }
        });
        ui.add_space(6.0);
        if self.drives.is_empty() {
            kit::label(ui, "Record a drive under Live: stand still, then full throttle through all gears, and brake hard from above 100 km/h. Add it here, change the car, and add the next one to compare.");
            return;
        }
        let secondary = palette(ui).secondary;
        let bench: Vec<Vec<[f32; 3]>> = self.drives.iter().map(|d| telemetry::bench(&d.1)).collect();
        let mut gone = None;
        kit::columns(ui, &[0.6, 0.4], |ui, column| {
            if column == 0 {
                let of = |i: usize| bench.iter().flatten().map(|p| p[i]).fold(1.0f32, f32::max) * 1.08;
                let (power, torque) = (of(1), of(2));
                let (low, high) = bench.iter().flatten().fold((f32::MAX, 0.0f32), |s, p| (s.0.min(p[0]), s.1.max(p[0])));
                let high = high.max(low + 100.0);
                let half = (ui.available_height() - 70.0) / 2.0;
                for (i, name, unit, most) in [(1, "Power", "PS", power), (2, "Torque", "Nm", torque)] {
                    kit::heading(ui, name);
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), half - 20.0), Sense::hover());
                    ui.painter().rect_filled(rect, 8.0, palette(ui).control);
                    let inner = Rect::from_min_max(rect.min + vec2(46.0, 10.0), rect.max - vec2(12.0, 22.0));
                    let small = egui::FontId::proportional(10.5);
                    let shown = if i == 1 { 1.3596 } else { 1.0 };
                    for s in 0..=4 {
                        let y = inner.bottom() - inner.height() * s as f32 / 4.0;
                        ui.painter().hline(inner.x_range(), y, Stroke::new(1.0, palette(ui).divider));
                        ui.painter().text(pos2(inner.left() - 6.0, y), egui::Align2::RIGHT_CENTER, format!("{:.0}", most * shown * s as f32 / 4.0), small.clone(), secondary);
                        let x = inner.left() + inner.width() * s as f32 / 4.0;
                        ui.painter().text(pos2(x, inner.bottom() + 5.0), egui::Align2::CENTER_TOP, format!("{:.0}", low.min(high) + (high - low.min(high)) * s as f32 / 4.0), small.clone(), secondary);
                    }
                    ui.painter().text(rect.right_top() + vec2(-10.0, 6.0), egui::Align2::RIGHT_TOP, format!("{unit} over rpm"), small, secondary);
                    for (b, color) in bench.iter().zip(DRIVES) {
                        let line: Vec<Pos2> = b.iter().map(|p| pos2(inner.left() + inner.width() * (p[0] - low) / (high - low), inner.bottom() - inner.height() * p[i] / most)).collect();
                        ui.painter().add(egui::Shape::line(line, Stroke::new(2.0, color)));
                    }
                }
                return;
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for (i, (name, drive)) in self.drives.iter_mut().enumerate() {
                    let t = telemetry::times(drive);
                    theme::card(ui, 12, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 5.0, DRIVES[i]);
                            kit::text_field(ui, name, (ui.available_width() - 40.0).max(80.0), "Name");
                            if ui.button(icon::TRASH).clicked() {
                                gone = Some(i);
                            }
                        });
                        let s = |v: Option<f32>| v.map_or("-".to_owned(), |v| format!("{v:.2} s"));
                        let q = |v: Option<[f32; 2]>| v.map_or("-".to_owned(), |v| format!("{:.2} s at {:.0} km/h", v[0], v[1]));
                        let top = bench[i].iter().fold([0.0f32; 4], |b, p| [if p[1] > b[1] { p[0] } else { b[0] }, b[1].max(p[1]), if p[2] > b[3] { p[0] } else { b[2] }, b[3].max(p[2])]);
                        egui::Grid::new(("times", i)).num_columns(2).spacing([16.0, 3.0]).show(ui, |ui| {
                            for (name, value) in [
                                ("Most power", format!("{:.0} PS at {:.0} rpm", top[1] * 1.3596, top[0])),
                                ("Most torque", format!("{:.0} Nm at {:.0} rpm", top[3], top[2])),
                                ("Most boost", format!("{:.2} bar", t.boost)),
                                ("0 to 100 km/h", s(t.to_100)),
                                ("0 to 200 km/h", s(t.to_200)),
                                ("100 to 200 km/h", s(t.from_100)),
                                ("Quarter mile", q(t.quarter)),
                                ("Half mile", q(t.half)),
                                ("100 to 0 km/h", t.stop.map_or("-".to_owned(), |v| format!("{v:.1} m"))),
                                ("Top speed", format!("{:.0} km/h", t.top)),
                            ] {
                                kit::label(ui, name);
                                ui.label(value);
                                ui.end_row();
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        });
        if let Some(i) = gone {
            self.drives.remove(i);
        }
    }

    fn live(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let mut save = None;
        ui.horizontal(|ui| {
            kit::label(ui, "Port");
            ui.add_enabled_ui(self.receiver.is_none(), |ui| kit::integer(ui, &mut self.port, 70.0));
            if self.receiver.is_none() {
                if theme::button(ui, icon::PLAY, "Listen", Kind::Accent).clicked() {
                    match Receiver::start(ui.ctx(), self.port) {
                        Ok(r) => self.receiver = Some(r),
                        Err(e) => shared.error(e),
                    }
                }
            } else if theme::button(ui, icon::STOP, "Stop", Kind::Standard).clicked() {
                self.receiver = None;
            }
            let Some(mut line) = self.receiver.as_ref().and_then(|r| r.line.lock().ok()) else { return };
            let text = if line.recording { "End the recording" } else { "Record" };
            if kit::command(ui, icon::RECORD, text, "Keeps every moment of the drive", true) {
                line.recording = !line.recording;
                if line.recording {
                    line.recorded.clear();
                    self.advice.clear();
                } else {
                    self.advice = telemetry::advice(&line.recorded);
                }
            }
            if kit::command(ui, icon::FLOPPY_DISK, "Save as a table", "CSV for a spreadsheet", !line.recorded.is_empty() && !line.recording) {
                save = Some(telemetry::table(&line.recorded));
            }
            kit::label(ui, &format!("{} moments", line.recorded.len()));
        });
        if let Some(table) = save
            && let Some(path) = kit::pick_save("drive.csv", "Table", "csv")
        {
            match kit::write_file(&path, table.as_bytes()) {
                Ok(()) => shared.saved(&path),
                Err(e) => shared.error(e),
            }
        }
        ui.add_space(6.0);
        let Some((m, recent, heard, path)) = self.receiver.as_ref().and_then(|r| r.line.lock().ok().map(|l| (l.now, l.recent.iter().copied().collect::<Vec<_>>(), l.heard.is_some_and(|h| h.elapsed().as_secs() < 2), l.recorded.iter().step_by((l.recorded.len() / 1500).max(1)).map(|m| m.place).collect::<Vec<_>>()))) else {
            self.guide(ui);
            return;
        };
        if !heard {
            ui.label(RichText::new("Nothing arrives yet. Turn the output on in the game and drive.").color(palette(ui).secondary));
            self.guide(ui);
            ui.ctx().request_repaint_after(Duration::from_millis(500));
            return;
        }
        self.show_moment(ui, &m, &recent, &path);
    }

    fn guide(&self, ui: &mut Ui) {
        ui.add_space(10.0);
        for (game, text) in [
            ("Forza Horizon and Motorsport", format!("Settings, HUD and Gameplay: turn Data Out on, IP address 127.0.0.1, port {}. Do not use the ports 5200 to 5300, the game needs them itself. If the game runs on a console, enter the address of this computer.", self.port)),
            ("BeamNG.drive", format!("Options, Other, Protocols: turn OutGauge on, IP 127.0.0.1, port {}.", self.port)),
        ] {
            theme::card(ui, 14, |ui| {
                ui.set_width(ui.available_width());
                ui.label(strong(game, 14.0));
                ui.label(RichText::new(text).size(12.5).color(palette(ui).secondary));
            });
            ui.add_space(6.0);
        }
    }

    fn show_moment(&self, ui: &mut Ui, m: &Moment, recent: &[Moment], path: &[[f32; 2]]) {
        let p = palette(ui);
        kit::columns(ui, &[0.3, 0.4, 0.3], |ui, column| match column {
            0 => {
                ui.label(strong(format!("{:.0}", m.speed), 56.0));
                ui.label(RichText::new("km/h").color(p.secondary));
                let gear = if m.gear == 0 { "R".into() } else if m.gear > 10 { "N".into() } else { m.gear.to_string() };
                ui.label(strong(format!("Gear {gear}    {:.0} rpm", m.rpm), 18.0));
                let share = m.rpm / if m.max_rpm > 0.0 { m.max_rpm } else { 8000.0 };
                bar(ui, "Engine", share, if share > 0.93 { Color32::from_rgb(225, 70, 55) } else { p.accent_text });
                bar(ui, "Throttle", m.throttle, Color32::from_rgb(70, 180, 100));
                bar(ui, "Brake", m.brake, Color32::from_rgb(225, 70, 55));
                bar(ui, "Steering", m.steer * 0.5 + 0.5, p.accent_text);
                ui.add_space(8.0);
                egui::Grid::new("moment").num_columns(2).spacing([18.0, 4.0]).show(ui, |ui| {
                    for (name, value) in [("Power", format!("{:.0} kW  ·  {:.0} PS", m.power, m.power * 1.3596)), ("Torque", format!("{:.0} Nm", m.torque)), ("Boost", format!("{:.2} bar", m.boost)), ("Lap", time(m.lap)), ("Last lap", time(m.last_lap)), ("Best lap", time(m.best_lap)), ("Class", format!("{}", m.index))] {
                        kit::label(ui, name);
                        ui.label(value);
                        ui.end_row();
                    }
                });
            }
            1 => {
                kit::heading(ui, "Speed, throttle and brake");
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 130.0), Sense::hover());
                ui.painter().rect_filled(rect, 8.0, p.control);
                let of = |get: &dyn Fn(&Moment) -> f32| recent.iter().map(get).collect::<Vec<f32>>();
                curve(ui, rect.shrink(6.0), &of(&|m| m.throttle), 0.0, 1.0, Color32::from_rgb(70, 180, 100));
                curve(ui, rect.shrink(6.0), &of(&|m| m.brake), 0.0, 1.0, Color32::from_rgb(225, 70, 55));
                curve(ui, rect.shrink(6.0), &of(&|m| m.speed), 0.0, 350.0, p.text);
                kit::heading(ui, "What this drive says");
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    if self.advice.is_empty() {
                        kit::label(ui, "Record a few corners, then end the recording.");
                    }
                    for a in &self.advice {
                        ui.label(RichText::new(a).size(13.0));
                        ui.add_space(4.0);
                    }
                });
            }
            _ => {
                kit::heading(ui, "Tires: heat and slip");
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
                for i in 0..4 {
                    let at = pos2(rect.center().x + if i % 2 == 0 { -52.0 } else { 52.0 }, rect.top() + if i < 2 { 38.0 } else { 112.0 });
                    let tire = Rect::from_center_size(at, vec2(44.0, 62.0));
                    ui.painter().rect_filled(tire, 9.0, warmth(m.heat[i]));
                    if m.slip[i].abs() > 1.0 {
                        ui.painter().rect_stroke(tire.expand(3.0), 11.0, Stroke::new(2.0, Color32::from_rgb(240, 190, 60)), egui::StrokeKind::Outside);
                    }
                    ui.painter().text(at, egui::Align2::CENTER_CENTER, format!("{:.0}°\n{:.1}", m.heat[i], m.slip[i].abs()), egui::FontId::proportional(13.0), Color32::WHITE);
                }
                kit::heading(ui, "Forces");
                let side = ui.available_width().min(170.0);
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), side), Sense::hover());
                let (center, r) = (rect.center(), side / 2.0 - 4.0);
                for g in 1..=2 {
                    ui.painter().circle_stroke(center, r * g as f32 / 2.0, Stroke::new(1.0, p.divider));
                }
                for (i, q) in recent.iter().rev().take(120).enumerate().rev() {
                    let at = center + vec2(q.side, -q.forward) * (r / 2.0);
                    ui.painter().circle_filled(at, if i == 0 { 5.0 } else { 1.5 }, if i == 0 { p.text } else { p.tertiary });
                }
                if path.len() > 2 {
                    kit::heading(ui, "The way you drove");
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ui.available_height().max(90.0) - 6.0), Sense::hover());
                    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
                    for q in path {
                        for a in 0..2 {
                            (low[a], high[a]) = (low[a].min(q[a]), high[a].max(q[a]));
                        }
                    }
                    let scale = (rect.width() / (high[0] - low[0]).max(1.0)).min(rect.height() / (high[1] - low[1]).max(1.0)) * 0.94;
                    let points = path.iter().map(|q| rect.center() + vec2(q[0] - (low[0] + high[0]) / 2.0, -(q[1] - (low[1] + high[1]) / 2.0)) * scale).collect();
                    ui.painter().add(egui::Shape::line(points, Stroke::new(2.0, p.accent_text)));
                }
            }
        });
    }

    fn setup_page(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let lines = telemetry::setup(&self.car);
        kit::columns(ui, &[0.38, 0.62], |ui, column| {
            ScrollArea::vertical().id_salt(("setup", column)).auto_shrink(false).show(ui, |ui| {
                if column == 0 {
                    let c = &mut self.car;
                    kit::heading(ui, "Your car");
                    kit::label(ui, "The numbers are in the upgrade and tuning menus of the game.");
                    let mut row = |text: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str| {
                        kit::row(ui, 120.0, text, |ui| ui.add(egui::DragValue::new(value).range(range).speed(1.0).max_decimals(1).suffix(unit)));
                    };
                    row("Weight", &mut c.weight, 400.0..=5000.0, " kg");
                    row("On the front axle", &mut c.front, 30.0..=70.0, " %");
                    row("Power", &mut c.power, 30.0..=2000.0, " kW");
                    row("Red line", &mut c.red_line, 3000.0..=15000.0, " rpm");
                    row("Top speed", &mut c.top_speed, 100.0..=550.0, " km/h");
                    row("Height of a wheel", &mut c.wheel, 45.0..=110.0, " cm");
                    kit::row(ui, 120.0, "Gears", |ui| ui.add(egui::Slider::new(&mut c.gears, 3..=10)));
                    kit::row(ui, 120.0, "Driven wheels", |ui| {
                        for (i, name) in ["Front", "Rear", "All"].into_iter().enumerate() {
                            ui.selectable_value(&mut c.drive, i as u8, name);
                        }
                    });
                    ui.label("Made for");
                    ui.horizontal_wrapped(|ui| {
                        for (u, name) in USES {
                            ui.selectable_value(&mut c.purpose, u, name);
                        }
                    });
                    ui.add_space(6.0);
                    ui.label("Turns in");
                    ui.horizontal(|ui| {
                        kit::label(ui, "calm");
                        ui.add(egui::Slider::new(&mut c.turn, -1.0..=1.0).show_value(false));
                        kit::label(ui, "sharp");
                    });
                    return;
                }
                kit::heading(ui, "A setup to start with");
                kit::label(ui, "Worked out from weight and balance. Enter it, drive, and let the telemetry tell you what to change.");
                let mut group = "";
                for (g, name, a, b, unit) in &lines {
                    if *g != group {
                        ui.add_space(8.0);
                        ui.label(strong(*g, 14.0));
                        group = g;
                    }
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(230.0, 20.0), Sense::hover());
                        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(13.0), palette(ui).secondary);
                        let show = |v: f32| if v.abs() >= 20.0 { format!("{v:.0}") } else { format!("{v:.2}") };
                        let text = match b {
                            Some(b) => format!("{}   /   {}  {unit}", show(*a), show(*b)),
                            None => format!("{}  {unit}", show(*a)),
                        };
                        ui.label(RichText::new(text).size(13.0).strong());
                    });
                }
                ui.add_space(10.0);
                if theme::button(ui, icon::COPY, "Copy the setup", Kind::Standard).clicked() {
                    let text: String = lines.iter().map(|(g, n, a, b, u)| format!("{g}: {n}: {a:.2}{} {u}\n", b.map_or(String::new(), |b| format!(" / {b:.2}")))).collect();
                    ui.ctx().copy_text(text);
                    shared.status = "The setup is copied".into();
                }
            });
        });
    }
}

impl ToolPage for TelemetryPage {
    fn open(&mut self, _ctx: &egui::Context, shared: &mut Shared, path: PathBuf) {
        self.add(shared, &path);
        self.tab = 1;
    }

    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            theme::page_header(ui, "Telemetry & Setup", "See what your car does while you drive, record it, and get a setup that fits.", |_| {});
            ui.horizontal(|ui| {
                for (tab, name) in [(0, "Live"), (1, "Power and times"), (2, "Setup calculator")] {
                    if kit::pivot(ui, self.tab == tab, name) {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(6.0);
            match self.tab {
                0 => self.live(ui, shared),
                1 => self.compare(ui, shared),
                _ => self.setup_page(ui, shared),
            }
        });
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        if std::env::var("TORQSMITH_DEMO").is_ok_and(|d| d == "setup") {
            self.tab = 2;
            return;
        }
        let drive: Vec<Moment> = (0..900).map(|i| {
            let t = i as f32 / 60.0;
            Moment { time: t, racing: true, speed: 140.0 + 70.0 * (t * 0.6).sin(), rpm: 5200.0 + 1900.0 * (t * 2.1).sin(), max_rpm: 7800.0, power: 410.0, torque: 620.0, boost: 1.1, side: 1.3 * (t * 0.6).cos(), forward: 0.8 * (t * 1.1).sin(), throttle: (t * 1.1).sin().max(0.0), brake: (-(t * 1.1).sin()).max(0.0) * 0.8, steer: 0.4 * (t * 0.6).cos(), gear: 4, heat: [96.0, 104.0, 78.0, 82.0], slip: [0.9, 1.2, 0.6, 0.7], springs: [0.5; 4], place: [(t * 0.42).sin() * 300.0, (t * 0.84).sin() * 160.0], index: 812, lap: t, last_lap: 84.221, best_lap: 82.904, ..Moment::default() }
        }).collect();
        let line = Line { now: drive[899], heard: Some(Instant::now()), recorded: drive.clone(), recording: false, recent: drive.iter().copied().collect() };
        if std::env::var("TORQSMITH_DEMO").is_ok_and(|d| d == "times") {
            self.tab = 1;
            for (name, a) in [("Before", 6.0f32), ("New turbo", 7.5)] {
                let run = (0..1500).map(|i| {
                    let t = i as f32 / 60.0;
                    let v = if t < 1.0 { 0.0 } else { 88.0 * (1.0 - (-(t - 1.0) * a / 88.0).exp()) };
                    let r = (v * 3.6 / 320.0).sqrt();
                    Moment { time: t, racing: true, speed: v * 3.6, rpm: 1500.0 + 6000.0 * r, throttle: 1.0, power: a * 62.0 * (r * 1.7).sin().max(0.0), torque: a * 90.0 * (0.4 + (r * 2.6).sin() * 0.6), boost: a * 0.18, ..Moment::default() }
                }).collect();
                self.drives.push((name.into(), run));
            }
        }
        self.advice = telemetry::advice(&drive);
        self.receiver = Some(Receiver { line: Arc::new(Mutex::new(line)), stop: Arc::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_arrive() {
        let free = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let r = Receiver::start(&egui::Context::default(), free).unwrap();
        r.line.lock().unwrap().recording = true;
        let mut packet = vec![0u8; 324];
        packet[0] = 1;
        packet[256..260].copy_from_slice(&10f32.to_le_bytes());
        let from = UdpSocket::bind("127.0.0.1:0").unwrap();
        for _ in 0..100 {
            from.send_to(&packet, ("127.0.0.1", free)).unwrap();
            std::thread::sleep(Duration::from_millis(10));
            if r.line.lock().unwrap().recorded.len() > 2 {
                break;
            }
        }
        let line = r.line.lock().unwrap();
        assert!(line.recorded.len() > 2 && line.now.speed == 36.0);
    }
}
