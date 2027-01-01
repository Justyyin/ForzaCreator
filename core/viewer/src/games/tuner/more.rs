//! The parts of the Game Tuner that change whole files: lamps, particles, the sky and other pictures, scenes and sounds of menus.

use super::*;
use torqsmith_formats::{
    light_logic::{self, Behaviour, Headlights, Tail},
    night::{Bright, Shape, Sky, Touch},
    particles::Effect,
    texture::{Image, Texture},
};

/// A particle effect of the game and what is changed on it alone
pub(super) struct Particles {
    pub found: Found,
    pub effect: Effect,
    pub group: Group,
    /// How many particles; `None` follows the slider of its group
    pub amount: Option<f64>,
    pub curves: BTreeMap<usize, f64>,
    pub settings: BTreeMap<usize, [f32; 4]>,
}

/// What is read besides files with values
#[derive(Default)]
pub(super) struct Extra {
    pub effects: Vec<Particles>,
    pub glow: Vec<(Found, Vec<u8>)>,
    pub lights: Vec<(Found, String, Vec<String>)>,
    pub menu: Option<(Found, String)>,
    pub problems: Vec<String>,
}

pub(super) struct More {
    pub extra: Extra,
    pub behaviour: Behaviour,
    pub glow: f64,
    pub scenes: BTreeSet<String>,
    pub silent: BTreeSet<String>,
    pub sky_on: bool,
    pub sky: Sky,
    pub sky_strength: f32,
    pub still: bool,
    pub touch: BTreeMap<String, Touch>,
    pub(super) chosen: Option<String>,
    pub(super) effect: Option<usize>,
    /// The sky as it was drawn last
    pub(super) drawn: Option<(Sky, f32, egui::TextureHandle)>,
    /// The sky of the game
    pub(super) old: Option<egui::TextureHandle>,
    pub(super) first: Option<(String, Bright)>,
}

impl Default for More {
    fn default() -> Self {
        Self {
            extra: Extra::default(),
            behaviour: Behaviour::default(),
            glow: 1.0,
            scenes: BTreeSet::new(),
            silent: BTreeSet::new(),
            sky_on: false,
            sky: Sky::default(),
            sky_strength: 1.0,
            still: true,
            touch: BTreeMap::new(),
            chosen: None,
            effect: None,
            drawn: None,
            old: None,
            first: None,
        }
    }
}

/// Opens the particles, lamps and instruments among the files.
pub(super) fn read(found: &[Found], stop: &AtomicBool) -> Extra {
    let mut out = Extra::default();
    let mut room = 400 << 20;
    for f in found {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let lights = light_logic::is_file(f.file());
        let menu = f.file().eq_ignore_ascii_case("UI4Audio.xml");
        if !(matches!(f.what, What::Effect | What::Material) || lights || menu) || f.size > room {
            continue;
        }
        room -= f.size;
        let data = match f.at.read() {
            Ok(d) => d,
            Err(e) => {
                out.problems.push(format!("{}: {e}", f.path));
                continue;
            }
        };
        if f.what == What::Effect {
            match Effect::read(&data) {
                Ok(effect) => out.effects.push(Particles { found: f.clone(), effect, group: tuner::effect_group(&f.path), amount: None, curves: BTreeMap::new(), settings: BTreeMap::new() }),
                Err(e) => out.problems.push(format!("{}: {e}", f.path)),
            }
        } else if f.what == What::Material {
            if light_logic::instruments(&data, 1.0).is_ok_and(|g| g.1 > 0) {
                out.glow.push((f.clone(), data));
            }
        } else if let Ok(text) = torqsmith_formats::xml::decode_text(&data) {
            if menu {
                out.menu = Some((f.clone(), text));
            } else {
                let wrong = light_logic::check(&text);
                out.lights.push((f.clone(), text, wrong));
            }
        }
    }
    out
}

fn is_night(f: &Found) -> bool {
    let low = f.path.to_lowercase();
    f.what == What::Picture && low.contains("hdrskies") && low.contains("night") && low.ends_with(".swatchbin")
}

/// Pictures between two skies that say how clouds move
fn is_motion(f: &Found) -> bool {
    f.path.to_lowercase().contains("/motion/")
}

impl Extra {
    /// Files that were added take the place of the same ones.
    pub fn join(&mut self, new: Extra) {
        self.effects.retain(|e| !new.effects.iter().any(|n| n.found.path == e.found.path));
        self.glow.retain(|e| !new.glow.iter().any(|n| n.0.path == e.0.path));
        self.lights.retain(|e| !new.lights.iter().any(|n| n.0.path == e.0.path));
        self.effects.extend(new.effects);
        self.glow.extend(new.glow);
        self.lights.extend(new.lights);
        self.menu = new.menu.or(self.menu.take());
        self.problems.extend(new.problems);
    }
}

/// What the other thread needs for the files of this page
pub(super) struct Work {
    ready: Vec<(Found, Vec<u8>)>,
    lines: Vec<String>,
    scenes: Vec<Found>,
    sky: Option<(Sky, f32, Vec<Found>, Vec<Found>)>,
    touch: Vec<(Found, Touch)>,
}

impl Work {
    /// Files that are finished
    pub fn whole(&self) -> impl Iterator<Item = &str> {
        self.ready.iter().map(|f| f.0.path.as_str())
    }

    pub fn files(&self) -> Result<(Vec<(Found, Vec<u8>)>, Vec<String>), String> {
        let (mut files, mut lines) = (self.ready.clone(), self.lines.clone());
        let read = |f: &Found| f.at.read().map_err(|e| e.to_string());
        for f in &self.scenes {
            files.push((f.clone(), tuner::empty_scene(&read(f)?).map_err(|e| format!("{}: {e}", f.path))?));
            lines.push(format!("`{}`: the scene is skipped", f.file()));
        }
        for (f, touch) in &self.touch {
            let old = Texture::parse(&read(f)?).map_err(|e| format!("{}: {e}", f.path))?;
            let new = touch.apply(&old.decode().map_err(|e| format!("{}: {e}", f.path))?);
            files.push((f.clone(), stored(f, &old, &new)?));
            lines.push(format!("`{}`: picture changed{}", f.file(), if touch.larger { ", twice as large" } else { "" }));
        }
        if let Some((sky, strength, nights, still)) = &self.sky {
            let mut light: Option<(u32, u32, Vec<torqsmith_formats::glam::Vec3>)> = None;
            for f in nights {
                let fail = |e: torqsmith_formats::Error| format!("{}: {e}", f.path);
                let old = Texture::parse(&read(f)?).map_err(fail)?;
                let mut picture = Bright::read(&old).map_err(fail)?;
                if light.as_ref().is_none_or(|l| (l.0, l.1) != (picture.width, picture.height)) {
                    light = Some((picture.width, picture.height, sky.light(picture.width, picture.height)));
                }
                sky.paint(&mut picture, &light.as_ref().expect("just made").2, *strength);
                files.push((f.clone(), bin(&old, &picture.texture(&old).map_err(fail)?)?));
            }
            let mut calm = 0;
            for f in still {
                let Ok(old) = Texture::parse(&read(f)?) else { continue };
                // The middle means no movement. Other formats stay as they are.
                let flat = Image { width: old.width, height: old.height, rgba: [128, 128, 128, 255].repeat((old.width * old.height) as usize) };
                if let Ok(data) = stored(f, &old, &flat) {
                    files.push((f.clone(), data));
                    calm += 1;
                }
            }
            lines.push(format!("{} pictures of the night have new stars{}", nights.len(), if calm > 0 { format!("; {calm} pictures of movement are still") } else { String::new() }));
        }
        Ok((files, lines))
    }
}

fn bin(old: &Texture, new: &Texture) -> Result<Vec<u8>, String> {
    let guid = old.details.as_ref().and_then(|d| Guid::parse(&d.guid)).unwrap_or_else(Guid::random);
    torqsmith_formats::texture_write::swatchbin(new, guid).map_err(|e| e.to_string())
}

/// A picture in the format and with the number of the old one
fn stored(f: &Found, old: &Texture, image: &Image) -> Result<Vec<u8>, String> {
    let fail = |e: torqsmith_formats::Error| format!("{}: {e}", f.path);
    let new = torqsmith_formats::texture_write::encode(image, old.format, old.mips > 1).map_err(fail)?;
    if f.path.to_lowercase().ends_with(".dds") { Ok(new.to_dds()) } else { bin(old, &new) }
}

fn line(ui: &mut Ui, on: &mut bool, name: &str, about: &str) {
    ui.horizontal(|ui| {
        theme::switch(ui, on);
        ui.vertical(|ui| {
            ui.label(strong(name, 13.0));
            note(ui, about);
        });
    });
    ui.add_space(2.0);
}

/// A slider for a small number, with its name before it
fn setting(ui: &mut Ui, value: &mut f32, name: &str, range: std::ops::RangeInclusive<f64>, normal: f64, show: impl Fn(f64) -> String) {
    ui.label(RichText::new(name).size(12.5));
    let mut v = f64::from(*value);
    if slider(ui, &mut v, range, normal, show) {
        *value = v as f32;
    }
}

fn choice<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, name: &str, list: &[(T, &str)]) {
    ui.label(RichText::new(name).size(12.5));
    ui.horizontal_wrapped(|ui| {
        for (v, text) in list {
            if ui.selectable_label(*value == *v, *text).clicked() {
                *value = *v;
            }
        }
    });
}

impl GameTuner {
    /// How many more particles an effect gets
    fn amount_of(&self, p: &Particles) -> f64 {
        p.amount.unwrap_or_else(|| self.factors.get(&p.group).copied().unwrap_or(1.0))
    }

    fn effect_changed(&self, p: &Particles) -> bool {
        p.effect.has_amount() && self.amount_of(p) != 1.0 || p.curves.values().any(|c| *c != 1.0) || !p.settings.is_empty()
    }

    fn night_files(&self) -> (Vec<Found>, Vec<Found>) {
        self.found.iter().filter(|f| is_night(f)).cloned().partition(|f| !is_motion(f))
    }

    pub(super) fn more_changes(&self) -> usize {
        let m = &self.more;
        m.extra.effects.iter().filter(|p| self.effect_changed(p)).count()
            + if m.glow != 1.0 { m.extra.glow.len() } else { 0 }
            + if m.behaviour.changed() { m.extra.lights.len() } else { 0 }
            + m.scenes.len()
            + m.touch.len()
            + usize::from(!m.silent.is_empty())
            + usize::from(m.sky_on && self.found.iter().any(|f| is_night(f) && !is_motion(f)))
    }

    /// Small files are made at once, pictures later on the other thread.
    pub(super) fn work(&self) -> Result<Work, String> {
        let m = &self.more;
        let (mut ready, mut lines) = (Vec::new(), Vec::new());
        // A file whose values were changed as well gets both.
        let mut with_values = |f: &Found, text: &str| -> Result<String, String> {
            let Some((_, sheet)) = self.sheets.iter().find(|s| s.0.path == f.path && s.1.changed()) else { return Ok(text.to_owned()) };
            lines.extend(sheet.changes());
            torqsmith_formats::xml::decode_text(&sheet.write().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        };
        let lamps: Vec<String> = m.extra.lights.iter().filter(|_| m.behaviour.changed()).map(|(f, text, _)| with_values(f, text)).collect::<Result<_, _>>()?;
        let menu = m.extra.menu.as_ref().filter(|_| !m.silent.is_empty()).map(|(f, text)| with_values(f, text)).transpose()?;
        for p in m.extra.effects.iter().filter(|p| self.effect_changed(p)) {
            let fail = |e: torqsmith_formats::Error| format!("{}: {e}", p.found.path);
            let mut effect = p.effect.clone();
            let amount = self.amount_of(p);
            if amount != 1.0 && effect.has_amount() {
                effect.amount(amount as f32).map_err(fail)?;
                lines.push(format!("`{}`: {} particles", p.found.file(), times(amount)));
            }
            for (curve, factor) in p.curves.iter().filter(|c| *c.1 != 1.0) {
                effect.scale_curve(*curve, *factor as f32);
                lines.push(format!("`{}`: curve {} {}", p.found.file(), curve + 1, times(*factor)));
            }
            for (i, value) in &p.settings {
                lines.push(format!("`{}`: {} is {}", p.found.file(), effect.settings[*i].name, value[0]));
                effect.set(*i, *value);
            }
            ready.push((p.found.clone(), effect.write().map_err(fail)?));
        }
        if m.glow != 1.0 {
            for (f, data) in &m.extra.glow {
                let (data, count) = light_logic::instruments(data, m.glow as f32).map_err(|e| format!("{}: {e}", f.path))?;
                lines.push(format!("`{}`: {count} values glow {}", f.file(), times(m.glow)));
                ready.push((f.clone(), data));
            }
        }
        if m.behaviour.changed() {
            for ((f, ..), text) in m.extra.lights.iter().zip(&lamps) {
                ready.push((f.clone(), m.behaviour.apply(text).map_err(|e| format!("{}: {e}", f.path))?.into_bytes()));
                lines.push(format!("`{}`: lamps behave differently", f.file()));
            }
        }
        if let (Some((f, _)), Some(text)) = (&m.extra.menu, &menu) {
            ready.push((f.clone(), tuner::silence(text, &m.silent).into_bytes()));
            lines.push(format!("`{}`: {} sounds of the menus are off", f.file(), m.silent.len()));
        }
        let (nights, still) = self.night_files();
        Ok(Work {
            ready,
            lines,
            scenes: self.found.iter().filter(|f| m.scenes.contains(&f.path)).cloned().collect(),
            sky: (m.sky_on && !nights.is_empty()).then(|| (m.sky, m.sky_strength, nights, if m.still { still } else { Vec::new() })),
            touch: m.touch.iter().filter_map(|(p, t)| Some((self.found.iter().find(|f| f.path == *p)?.clone(), *t))).collect(),
        })
    }

    pub(super) fn lamps(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.preview.turn_to(preview::Look::Lamps);
        self.before_and_after(ui, shared, (ui.available_height() * 0.42).clamp(150.0, 330.0), 1.0);
        let m = &mut self.more;
        let there = !m.extra.lights.is_empty();
        kit::columns(ui, &[0.5, 0.5], |ui, column| {
            ScrollArea::vertical().id_salt(("lamps", column)).auto_shrink(false).show(ui, |ui| {
                let b = &mut m.behaviour;
                if column == 0 {
                    if there {
                        note(ui, "For all cars of the game at once.");
                    } else {
                        note(ui, "This needs DefaultLightControllers.xml. The game keeps it in Cars/_library; press Find my game, or Import it from your own copy or from a light mod you have.");
                    }
                    ui.add_space(6.0);
                    ui.add_enabled_ui(there, |ui| {
                        theme::card(ui, 14, |ui| {
                            kit::heading(ui, "Brake light");
                            line(ui, &mut b.flash, "Emergency brake light", "Flashes quickly while you brake hard");
                            if b.flash {
                                setting(ui, &mut b.hertz, "Flashes in a second", 1.0..=12.0, 4.0, |v| format!("{v:.1}"));
                                setting(ui, &mut b.from_speed, "From this speed", 0.0..=200.0, 50.0, |v| format!("{v:.0} km/h"));
                            }
                            line(ui, &mut b.warn, "Warning lights after the stop", "All blinkers come on by themselves once the car stands");
                            if b.warn {
                                setting(ui, &mut b.warn_after, "After braking for", 0.2..=6.0, 2.0, |v| format!("{v:.1} s"));
                                setting(ui, &mut b.warn_for, "They blink for", 1.0..=60.0, 8.0, |v| format!("{v:.0} s"));
                            }
                            if b.flash || b.warn {
                                setting(ui, &mut b.level, "How hard you have to brake", 0.3..=1.0, 0.95, |v| format!("{:.0} %", v * 100.0));
                            }
                            choice(ui, &mut b.tail, "Rear lamps", &[(Tail::Game, "As the game"), (Tail::AlwaysOn, "Always on"), (Tail::BrakeGlow, "Brake light glows at night")]);
                        });
                        ui.add_space(8.0);
                        theme::card(ui, 14, |ui| {
                            kit::heading(ui, "Headlights");
                            choice(ui, &mut b.headlights, "Low beam", &[(Headlights::Game, "As the game"), (Headlights::AlwaysOn, "Always on"), (Headlights::AlwaysOff, "Always off")]);
                            setting(ui, &mut b.high_beam, "High beam", 0.2..=5.0, 1.0, times);
                            line(ui, &mut b.glow, "Glowing designs stay on", "Paint that glows does so without the headlights");
                        });
                    });
                    return;
                }
                ui.add_enabled_ui(there, |ui| {
                    theme::card(ui, 14, |ui| {
                        kit::heading(ui, "Blinkers");
                        let mut own = b.blink.is_some();
                        line(ui, &mut own, "Own rhythm", "For normal blinkers, and for those that run from the inside out");
                        b.blink = own.then(|| b.blink.unwrap_or([0.36, 0.33]));
                        if let Some([on, off]) = &mut b.blink {
                            setting(ui, on, "Seconds on", 0.05..=1.5, 0.36, |v| format!("{v:.2} s"));
                            setting(ui, off, "Seconds off", 0.05..=1.5, 0.33, |v| format!("{v:.2} s"));
                        }
                        note(ui, "A blinker runs in steps only on cars whose lamp is built from several pieces.");
                        kit::heading(ui, "How lamps light up");
                        let mut own = b.soft.is_some();
                        line(ui, &mut own, "Own speed for all lamps", "0 is an LED, 0.1 is an old bulb that glows up slowly");
                        b.soft = own.then(|| b.soft.unwrap_or(0.0));
                        if let Some(soft) = &mut b.soft {
                            setting(ui, soft, "Time until bright", 0.0..=0.5, 0.0, |v| format!("{v:.2} s"));
                        }
                    });
                });
                ui.add_space(8.0);
                theme::card(ui, 14, |ui| {
                    kit::heading(ui, "Instruments");
                    note(ui, &format!("Light of dials, needles and letters on switches, in {} open materials", m.extra.glow.len()));
                    ui.add_enabled_ui(!m.extra.glow.is_empty(), |ui| {
                        slider(ui, &mut m.glow, 0.0..=20.0, 1.0, times);
                        ui.horizontal(|ui| {
                            for (name, v) in [("Subtle", 4.0), ("Clear", 10.0), ("Bright", 16.0)] {
                                if ui.button(name).clicked() {
                                    m.glow = v;
                                }
                            }
                        });
                    });
                    note(ui, "Screens of a single car are on the page Display Lights.");
                });
                let wrong: Vec<&String> = m.extra.lights.iter().flat_map(|l| &l.2).collect();
                if !wrong.is_empty() {
                    ui.add_space(8.0);
                    theme::card(ui, 14, |ui| {
                        kit::heading(ui, "Mistakes in the open file");
                        for w in wrong {
                            note(ui, w);
                        }
                        note(ui, "The game does not tell about them. Setting this lamp here replaces the line.");
                    });
                }
            });
        });
    }

    pub(super) fn particles(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(p) = self.more.effect.and_then(|i| self.more.extra.effects.get(i)).filter(|p| preview::drawn(p.group)) {
            // All curves together say roughly how much more there is to see.
            let curves = p.curves.values().product::<f64>().powf(1.0 / p.effect.curves.len().max(1) as f64);
            let factor = (if p.effect.has_amount() { self.amount_of(p) } else { 1.0 }) * curves;
            self.preview.turn_to(preview::Look::Effect(p.group));
            self.before_and_after(ui, shared, (ui.available_height() * 0.38).clamp(140.0, 300.0), factor as f32);
        }
        if self.more.extra.effects.is_empty() {
            ui.add_space(8.0);
            note(ui, "No particle effects are open. The game keeps them in PopcornFX as .pkfx. Press Find my game, or Import them.");
            return;
        }
        let find = self.search.to_lowercase();
        let list: Vec<usize> = (0..self.more.extra.effects.len()).filter(|i| find.is_empty() || self.more.extra.effects[*i].found.path.to_lowercase().contains(&find)).collect();
        kit::columns(ui, &[0.36, 0.64], |ui, column| {
            if column == 0 {
                kit::search_field(ui, &mut self.search, "Search rain, snow, smoke, fire");
                note(ui, &format!("{} effects", list.len()));
                let mut click = None;
                ScrollArea::vertical().id_salt("effects list").auto_shrink(false).show_rows(ui, 42.0, list.len(), |ui, rows| {
                    for i in &list[rows] {
                        let p = &self.more.extra.effects[*i];
                        let state = if self.effect_changed(p) { "changed" } else { p.group.name() };
                        if kit::list_row(ui, self.more.effect == Some(*i), p.found.file(), &format!("{state}  ·  {}", p.found.path)).clicked() {
                            click = Some(*i);
                        }
                    }
                });
                if click.is_some() {
                    self.more.effect = click;
                }
                return;
            }
            let Some(i) = self.more.effect.filter(|i| *i < self.more.extra.effects.len()) else {
                note(ui, "The sliders under Effects change all effects of a kind. Choose one on the left to change it alone.");
                return;
            };
            let now = self.amount_of(&self.more.extra.effects[i]);
            let p = &mut self.more.extra.effects[i];
            ScrollArea::vertical().id_salt("one effect").auto_shrink(false).show(ui, |ui| {
                ui.label(strong(p.found.file(), 16.0));
                note(ui, &p.found.path);
                ui.add_space(6.0);
                theme::card(ui, 14, |ui| {
                    kit::heading(ui, "How many particles");
                    if p.effect.has_amount() {
                        let mut v = now;
                        if slider(ui, &mut v, 0.0..=8.0, 1.0, times) {
                            p.amount = Some((v * 20.0).round() / 20.0);
                        }
                        if p.amount.is_some() && ui.button(format!("Follow the slider {}", p.group.name())).clicked() {
                            p.amount = None;
                        }
                        note(ui, "Many particles cost frames. The quality of effects in the game sets how many it draws at most.");
                    } else {
                        note(ui, "This effect does not tell the number of its particles in a way the app can change. Its curves and values can be changed.");
                    }
                });
                if !p.effect.curves.is_empty() {
                    ui.add_space(8.0);
                    theme::card(ui, 14, |ui| {
                        kit::heading(ui, "Curves");
                        note(ui, "From the birth of a particle to its end: how large, how solid, how fast. The file does not say which is which, so change one and look.");
                        for (n, c) in p.effect.curves.iter().enumerate() {
                            let mut factor = p.curves.get(&n).copied().unwrap_or(1.0);
                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(vec2(170.0, 54.0), egui::Sense::hover());
                                plot(ui, rect, c, factor as f32);
                                ui.vertical(|ui| {
                                    let top = c.points.iter().flat_map(|p| &p.1).fold(0.0f32, |a, b| a.max(b.abs())) * factor as f32;
                                    ui.label(RichText::new(format!("Curve {}  ·  up to {top:.2}", n + 1)).size(12.0));
                                    if slider(ui, &mut factor, 0.0..=5.0, 1.0, times) {
                                        if factor == 1.0 { p.curves.remove(&n) } else { p.curves.insert(n, factor) };
                                    }
                                });
                            });
                            ui.add_space(4.0);
                        }
                    });
                }
                if !p.effect.settings.is_empty() {
                    ui.add_space(8.0);
                    theme::card(ui, 14, |ui| {
                        kit::heading(ui, "Values it starts with");
                        note(ui, "The game gives most of these itself while you drive, such as the speed. Then a change here does nothing.");
                        for (n, s) in p.effect.settings.iter().enumerate() {
                            ui.horizontal(|ui| {
                                cell(ui, 250.0, RichText::new(&s.name).size(12.5));
                                let mut v = p.settings.get(&n).copied().unwrap_or(s.value);
                                let used = s.value.iter().rposition(|v| *v != 0.0).map_or(1, |l| l + 1);
                                let mut changed = false;
                                for x in v.iter_mut().take(used) {
                                    changed |= kit::number32(ui, x, 80.0);
                                }
                                if changed {
                                    if v == s.value { p.settings.remove(&n) } else { p.settings.insert(n, v) };
                                }
                            });
                        }
                    });
                }
                let pictures = p.effect.pictures();
                if !pictures.is_empty() {
                    ui.add_space(8.0);
                    kit::heading(ui, "Its pictures");
                    for t in pictures {
                        note(ui, t);
                    }
                    note(ui, "Replace them under Sky and pictures: look for the name.");
                }
            });
        });
    }

    fn sky_card(&mut self, ui: &mut Ui) {
        let (nights, _) = self.night_files();
        let m = &mut self.more;
        line(ui, &mut m.sky_on, "My own night sky", &if nights.is_empty() { "Needs the pictures of the night in HDRSkies. Press Find my game, or Import the folder".to_owned() } else { format!("Painted into {} pictures of the night", nights.len()) });
        if let Some(f) = nights.first()
            && m.first.as_ref().is_none_or(|p| p.0 != f.path)
        {
            let picture = f.at.read().and_then(|d| Texture::parse(&d)).and_then(|t| Bright::read(&t));
            match picture {
                Ok(mut p) => {
                    // A small copy is enough to look at.
                    while p.width > 512 {
                        let (w, h) = (p.width / 2, p.height / 2);
                        p = Bright { width: w, height: h, pixels: (0..w * h).map(|i| p.pixels[(i / w * 2 * p.width + i % w * 2) as usize]).collect() };
                    }
                    m.first = Some((f.path.clone(), p));
                }
                Err(e) => {
                    note(ui, &format!("{}: {e}", f.file()));
                    m.first = Some((f.path.clone(), Bright { width: 1, height: 1, pixels: vec![Default::default()] }));
                }
            }
        }
        if m.drawn.as_ref().is_none_or(|d| (d.0, d.1) != (m.sky, m.sky_strength)) && !ui.input(|i| i.pointer.any_down()) || m.drawn.is_none() {
            let mut p = m.first.as_ref().filter(|p| p.1.width > 1).map_or_else(|| Bright { width: 400, height: 400, pixels: vec![torqsmith_formats::glam::Vec3::new(0.004, 0.006, 0.012); 400 * 400] }, |p| p.1.clone());
            let old = p.show(18.0);
            let old = egui::ColorImage::from_rgba_unmultiplied([old.width as usize, old.height as usize], &old.rgba);
            m.old = Some(ui.ctx().load_texture("old night", old, Default::default()));
            let light = m.sky.light(p.width, p.height);
            m.sky.paint(&mut p, &light, m.sky_strength);
            let image = p.show(18.0);
            let image = egui::ColorImage::from_rgba_unmultiplied([image.width as usize, image.height as usize], &image.rgba);
            m.drawn = Some((m.sky, m.sky_strength, ui.ctx().load_texture("night", image, Default::default())));
        }
        if let Some((_, _, t)) = &m.drawn {
            let side = ((ui.available_width() - 10.0) / 2.0).min(330.0);
            ui.horizontal(|ui| {
                for (name, t) in [("Before", m.old.as_ref().unwrap_or(t)), ("After", t)] {
                    ui.vertical(|ui| {
                        ui.set_width(side);
                        ui.image((t.id(), vec2(side, side)));
                        note(ui, name);
                    });
                }
            });
        }
        let s = &mut m.sky;
        choice(ui, &mut s.shape, "How the picture lies on the sky", &[(Shape::Dome, "Dome"), (Shape::Around, "All around"), (Shape::AroundSky, "Around, sky only")]);
        setting(ui, &mut s.stars, "Stars", 0.0..=120.0, 24.0, |v| format!("{v:.0} 000"));
        setting(ui, &mut s.star_light, "Light of the stars", 0.0..=4.0, 1.0, times);
        setting(ui, &mut s.star_size, "Size of the stars", 0.3..=3.0, 1.0, times);
        setting(ui, &mut s.way, "Milky Way", 0.0..=4.0, 1.0, times);
        setting(ui, &mut s.way_width, "Its width", 0.3..=3.0, 1.0, times);
        setting(ui, &mut s.way_turn, "Its direction", 0.0..=360.0, 20.0, |v| format!("{v:.0}°"));
        setting(ui, &mut s.way_tilt, "How steep it stands", 10.0..=90.0, 62.0, |v| format!("{v:.0}°"));
        setting(ui, &mut s.warm, "Gold in its middle", 0.0..=2.0, 1.0, times);
        setting(ui, &mut s.airglow, "Green light above the horizon", 0.0..=3.0, 0.4, times);
        setting(ui, &mut s.keep, "Clouds and sky of the game", 0.0..=1.0, 0.5, |v| format!("{:.0} %", v * 100.0));
        setting(ui, &mut m.sky_strength, "Brightness of all of it", 0.05..=5.0, 1.0, times);
        line(ui, &mut m.still, "Stars stand still", "Otherwise they drift with the clouds from one picture to the next");
        note(ui, "How the game lays the picture on the sky is not known for sure. If the stars look stretched, try another way above.");
    }

    pub(super) fn sky(&mut self, ui: &mut Ui) {
        let find = self.search.to_lowercase();
        kit::columns(ui, &[0.34, 0.33, 0.33], |ui, column| {
            ScrollArea::vertical().id_salt(("sky", column)).auto_shrink(false).show(ui, |ui| match column {
                0 => self.sky_card(ui),
                1 => {
                    kit::heading(ui, "Pictures of the game");
                    kit::search_field(ui, &mut self.search, "Search map, moon, fire, smoke");
                    let list: Vec<Found> = self.found.iter().filter(|f| f.what == What::Picture && !is_motion(f) && (find.is_empty() || f.path.to_lowercase().contains(&find))).cloned().collect();
                    note(ui, &format!("{} pictures", list.len()));
                    for f in list.iter().take(300) {
                        let state = if self.pictures.contains_key(&f.path) { "replaced  ·  " } else if self.more.touch.contains_key(&f.path) { "changed  ·  " } else { "" };
                        if kit::list_row(ui, self.more.chosen.as_ref() == Some(&f.path), f.file(), &format!("{state}{}", f.path)).clicked() {
                            self.more.chosen = Some(f.path.clone());
                            self.look(ui.ctx(), f);
                        }
                    }
                    if list.len() > 300 {
                        note(ui, "Search to see the others.");
                    }
                }
                _ => {
                    let Some(path) = self.more.chosen.clone() else {
                        note(ui, "Choose a picture to replace it or to make it sharper, brighter or another color.");
                        return;
                    };
                    let Some(f) = self.found.iter().find(|f| f.path == path).cloned() else { return };
                    ui.label(strong(f.file(), 14.0));
                    if let Some((_, t)) = self.shown.as_ref().filter(|s| s.0 == path) {
                        let size = t.resolution_vec2();
                        let fit = (ui.available_width() / size.x).min(260.0 / size.y).min(4.0);
                        ui.image((t.id(), size * fit));
                        note(ui, &format!("{} x {} pixels", size.x, size.y));
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Import my picture").clicked()
                            && let Some(p) = kit::pick("Pictures", swatch_page::PICTURES)
                        {
                            self.pictures.insert(path.clone(), p);
                            self.more.touch.remove(&path);
                            self.look(ui.ctx(), &f);
                        }
                        if ui.button("Export as PNG").clicked()
                            && let Some((_, image)) = self.read_picture(&f)
                            && let Some(to) = kit::pick_save(&format!("{}.png", f.file().split('.').next().unwrap_or("picture")), "Picture", "png")
                            && let Ok(data) = image.to_png()
                        {
                            let _ = std::fs::write(to, data);
                        }
                        if self.pictures.contains_key(&path) && ui.button("Keep the original").clicked() {
                            self.pictures.remove(&path);
                            self.look(ui.ctx(), &f);
                        }
                    });
                    if self.pictures.contains_key(&path) {
                        return;
                    }
                    ui.add_space(6.0);
                    let old = self.more.touch.get(&path).copied().unwrap_or_default();
                    let mut t = old;
                    line(ui, &mut t.larger, "Twice as many pixels", "Clean edges up close, such as on the map");
                    setting(ui, &mut t.sharp, "Sharper", 0.0..=3.0, 0.0, |v| format!("{v:.1}"));
                    setting(ui, &mut t.bright, "Brightness", 0.0..=3.0, 1.0, times);
                    setting(ui, &mut t.contrast, "Contrast", 0.0..=3.0, 1.0, times);
                    setting(ui, &mut t.color, "Strength of colors", 0.0..=3.0, 1.0, times);
                    setting(ui, &mut t.hue, "Another color", -180.0..=180.0, 0.0, |v| format!("{v:.0}°"));
                    setting(ui, &mut t.solid, "How solid it is", 0.0..=2.0, 1.0, times);
                    let folder = path.rsplit_once('/').map_or("", |p| p.0).to_owned();
                    let same: Vec<String> = self.found.iter().filter(|f| f.what == What::Picture && f.path.rsplit_once('/').is_some_and(|p| p.0 == folder)).map(|f| f.path.clone()).collect();
                    if same.len() > 1 && ui.button(format!("The same for all {} in this folder", same.len())).clicked() {
                        for p in &same {
                            if t == Touch::default() { self.more.touch.remove(p) } else { self.more.touch.insert(p.clone(), t) };
                        }
                    }
                    if t != old {
                        if t == Touch::default() { self.more.touch.remove(&path) } else { self.more.touch.insert(path.clone(), t) };
                    }
                    if ui.button("Show the result").clicked()
                        && let Some((_, image)) = self.read_picture(&f)
                    {
                        let image = t.apply(&image);
                        let picture = egui::ColorImage::from_rgba_unmultiplied([image.width as usize, image.height as usize], &image.rgba);
                        self.shown = Some((path.clone(), ui.ctx().load_texture("tuner", picture, Default::default())));
                    }
                }
            });
        });
    }

    /// Colors of the map, and texts that stand in the scenes
    pub(super) fn map_and_words(&mut self, ui: &mut Ui) {
        // The same color stands in several files.
        let mut names: BTreeMap<String, ([u8; 4], [u8; 4], usize)> = BTreeMap::new();
        for c in self.sheets.iter().flat_map(|s| &s.1.colors).filter(|c| c.is_map()) {
            names.entry(c.name.clone()).or_insert((c.old, c.now, 0)).2 += 1;
        }
        let mut set: Vec<(String, Option<[u8; 4]>)> = Vec::new();
        if !names.is_empty() {
            kit::heading(ui, "Map");
            note(ui, "Roads you have not driven yet, easy to see on the large and the small map:");
            ui.horizontal_wrapped(|ui| {
                for (name, c) in [("Red", [255, 32, 32]), ("Green", [40, 255, 70]), ("Blue", [40, 130, 255]), ("Magenta", [255, 40, 230]), ("Yellow", [255, 235, 30])] {
                    if ui.button(name).clicked() {
                        set.extend(["color_undiscovered_road_color", "color_unrevealed_road"].map(|n| (n.to_owned(), Some([c[0], c[1], c[2], 255]))));
                    }
                }
                if ui.button("As the game").clicked() {
                    set.extend(names.keys().map(|n| (n.clone(), None)));
                }
            });
            let find = self.search.to_lowercase();
            ui.collapsing(format!("All {} colors of the map", names.len()), |ui| {
                for (name, (_, now, count)) in names.iter().filter(|n| find.is_empty() || n.0.contains(&find)) {
                    ui.horizontal(|ui| {
                        let mut c = *now;
                        if ui.color_edit_button_srgba_unmultiplied(&mut c).changed() {
                            set.push((name.clone(), Some(c)));
                        }
                        let text = name.trim_start_matches("color_").trim_end_matches("_color").replace('_', " ");
                        ui.add(egui::Label::new(RichText::new(text).size(12.0)).truncate()).on_hover_text(format!("{name}, in {count} places"));
                    });
                }
            });
        }
        for (name, color) in set {
            for c in self.sheets.iter_mut().flat_map(|s| &mut s.1.colors).filter(|c| c.is_map() && c.name == name) {
                c.own = color.is_some();
                c.now = color.unwrap_or(c.old);
            }
        }
        let count: usize = self.sheets.iter().map(|s| s.1.texts.len()).sum();
        if count > 0 {
            kit::heading(ui, "Names and texts");
            note(ui, "Words written in the menus themselves. All other words are in the tables of texts: change them on the page String Tables.");
            ui.collapsing(format!("{count} texts"), |ui| {
                for (found, sheet) in self.sheets.iter_mut().filter(|s| !s.1.texts.is_empty()) {
                    note(ui, found.file());
                    for t in &mut sheet.texts {
                        let wide = ui.available_width() - 8.0;
                        kit::text_field(ui, &mut t.now, wide, &t.old);
                    }
                }
            });
        }
    }

    /// Short scenes and sounds of the menus
    pub(super) fn scenes(&mut self, ui: &mut Ui) {
        let scenes: Vec<Found> = self.found.iter().filter(|f| f.what == What::Scene).cloned().collect();
        let m = &mut self.more;
        if !scenes.is_empty() {
            kit::heading(ui, "Short scenes");
            note(ui, "A scene that is off is over at once, such as starting or buying a car.");
            let mut folders: BTreeMap<String, Vec<&Found>> = BTreeMap::new();
            for f in &scenes {
                let parts: Vec<&str> = f.path.rsplit('/').collect();
                folders.entry(parts.get(1).copied().unwrap_or("").to_owned()).or_default().push(f);
            }
            for (folder, list) in folders {
                let off = list.iter().filter(|f| m.scenes.contains(&f.path)).count();
                ui.horizontal(|ui| {
                    let mut on = off < list.len();
                    if theme::switch(ui, &mut on).changed() {
                        for f in &list {
                            if on { m.scenes.remove(&f.path) } else { m.scenes.insert(f.path.clone()) };
                        }
                    }
                    ui.collapsing(format!("{folder}  ·  {} of {} play", list.len() - off, list.len()), |ui| {
                        for f in &list {
                            let mut on = !m.scenes.contains(&f.path);
                            if ui.checkbox(&mut on, f.file().trim_end_matches(".xml")).changed() {
                                if on { m.scenes.remove(&f.path) } else { m.scenes.insert(f.path.clone()) };
                            }
                        }
                    });
                });
            }
        }
        if let Some((_, text)) = &m.extra.menu {
            kit::heading(ui, "Sounds of the menus");
            let all = tuner::menu_sounds(text);
            ui.horizontal(|ui| {
                let mut on = m.silent.len() < all.len();
                if theme::switch(ui, &mut on).changed() {
                    m.silent = if on { BTreeSet::new() } else { all.iter().map(|a| a.0.clone()).collect() };
                }
                ui.collapsing(format!("{} of {} can be heard", all.len() - m.silent.len(), all.len()), |ui| {
                    for (name, event) in &all {
                        let mut on = !m.silent.contains(name);
                        if ui.checkbox(&mut on, RichText::new(name.trim_start_matches("AudioUITrigger_").trim_start_matches("UI_")).size(12.0)).on_hover_text(event).changed() {
                            if on { m.silent.remove(name) } else { m.silent.insert(name.clone()) };
                        }
                    }
                });
            });
        }
    }
}

fn plot(ui: &Ui, rect: egui::Rect, c: &torqsmith_formats::particles::Curve, factor: f32) {
    let p = palette(ui);
    ui.painter().rect_filled(rect, 6.0, p.layer_alt);
    let values = c.points.iter().flat_map(|p| &p.1).copied();
    let (low, high) = values.fold((0.0f32, 1e-6f32), |s, v| (s.0.min(v).min(v * factor), s.1.max(v).max(v * factor)));
    let inner = rect.shrink(5.0);
    for (size, color) in [(1.0, p.tertiary), (factor, p.accent)] {
        for w in 0..c.width {
            let line = c.points.iter().map(|(t, v)| egui::pos2(inner.left() + t.clamp(0.0, 1.0) * inner.width(), inner.bottom() - (v[w] * size - low) / (high - low) * inner.height())).collect();
            ui.painter().add(egui::Shape::line(line, egui::Stroke::new(1.5, color)));
        }
    }
}
