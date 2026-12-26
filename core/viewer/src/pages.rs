//! Start page, settings, game setup and the help pages.

use crate::{
    app::{Dialog, Shared},
    data::{self, DOCS, GAMES, NAVIGATION, NAVIGATION_END, Nav, Page, STEPS, TILES},
    kit::{self, Job},
    store,
    update::{self, State},
    theme::{self, ACCENTS, Kind, button, caption, card, palette, strong},
};
use forzacreator_formats::assets::Index;
use std::sync::{Arc, Mutex};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use egui_phosphor::regular as icon;
use std::path::Path;

/// Last line of every empty page.
pub const OPEN_HINT: &str = "Open is at the top of the page. You can also drop a file anywhere on the window, or press Ctrl+K (Cmd+K on a Mac) and type the name of a recent file.";

/// Scrolling page whose content is at most `width` wide and centered.
fn page(ui: &mut Ui, id: &str, width: f32, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
        let outer = ui.available_width();
        let width = (outer - 64.0).min(width);
        ui.horizontal_top(|ui| {
            ui.add_space((outer - width) / 2.0);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.add_space(24.0);
                content(ui);
                ui.add_space(40.0);
            });
        });
    });
}

// ---------------------------------------------------------------- start page

pub fn home(ui: &mut Ui, shared: &mut Shared) {
    let p = palette(ui);
    let (banner, _) = ui.allocate_exact_size(vec2(ui.available_width(), 152.0), Sense::hover());
    theme::hero(ui, banner, egui::CornerRadius::ZERO);
    let tagline = "Multi asset tooling for Forza Horizon";
    let brand = theme::brand(ui, pos2(0.0, 0.0), 36.0, Color32::WHITE, p.hero_highlight, false);
    let left = banner.center().x - (80.0 + 24.0 + brand) / 2.0;
    let logo = egui::Rect::from_min_size(pos2(left, banner.center().y - 40.0), vec2(80.0, 80.0));
    shared.logo.paint(ui, logo);
    let text = pos2(left + 104.0, banner.center().y - 12.0);
    theme::brand(ui, text, 36.0, Color32::WHITE, p.hero_highlight, true);
    let grey = Color32::from_white_alpha(0xDD);
    ui.painter().text(text + vec2(0.0, 38.0), Align2::LEFT_CENTER, tagline, FontId::proportional(16.0), grey);

    page(ui, "home", 1000.0, |ui| {
        ui.spacing_mut().item_spacing.y = 16.0;
        copyright(ui, shared);

        ui.columns(2, |columns| {
            quick_start(&mut columns[0], shared);
            recent_files(&mut columns[1], shared);
        });

        if !shared.settings.favourites.is_empty() {
            ui.label(strong("Favourite tools", 16.0));
            ui.horizontal_wrapped(|ui| {
                for page in shared.settings.favourites.clone() {
                    let tool = page.tool();
                    let hint = format!("{}. Right-click the menu entry to unpin it.", tool.description);
                    if button(ui, tool.icon, tool.title, Kind::Standard).on_hover_text(hint).clicked() {
                        shared.go(page);
                    }
                }
            });
        }

        for row in TILES.chunks(2) {
            ui.columns(2, |columns| {
                for (column, (page, text)) in columns.iter_mut().zip(row) {
                    if tile(column, *page, text).clicked() {
                        shared.go(*page);
                    }
                }
            });
        }
        footer(ui, shared);
    });
}

fn quick_start(ui: &mut Ui, shared: &mut Shared) {
    card(ui, 20, |ui| {
        ui.set_min_height(168.0);
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.label(strong("Quick start", 18.0));
        caption(ui, "New to modding? The guide walks you from the game files to a finished mod. Or drop any car ZIP, modelbin or texture on the window and it opens in the right tool.", 14.0);
        ui.horizontal(|ui| {
            if button(ui, icon::GRADUATION_CAP, "First Mod Guide", Kind::Accent).clicked() {
                shared.go(Page::FirstModGuide);
            }
            if button(ui, icon::FILE_ARROW_UP, "Open a file", Kind::Standard).clicked() {
                shared.pick_any_file();
            }
        });
        let color = palette(ui).tertiary;
        let tip = format!("Tip: press {} to search every tool and recent file.", keys("Ctrl+K"));
        ui.label(RichText::new(tip).size(12.0).color(color));
    });
}

fn recent_files(ui: &mut Ui, shared: &mut Shared) {
    card(ui, 20, |ui| {
        ui.set_min_height(168.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(strong("Recent files", 18.0));
        if shared.settings.recent.is_empty() {
            caption(ui, "Files you open show up here, so you can continue with one click.", 14.0);
        }
        let mut open = None;
        for recent in shared.settings.recent.iter().take(6) {
            let p = palette(ui);
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, theme::RADIUS, p.subtle);
            }
            let tool = recent.page.tool();
            let x = rect.left() + 8.0;
            let painter = ui.painter().with_clip_rect(rect);
            painter.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, tool.icon, FontId::proportional(16.0), p.text);
            let name = recent.path.file_name().unwrap_or_default().to_string_lossy();
            let folder = recent.path.parent().unwrap_or(Path::new("")).display();
            painter.text(pos2(x + 28.0, rect.top() + 12.0), Align2::LEFT_CENTER, name, FontId::proportional(14.0), p.text);
            let detail = format!("{}  ·  {folder}", tool.title);
            painter.text(pos2(x + 28.0, rect.top() + 29.0), Align2::LEFT_CENTER, detail, FontId::proportional(11.0), p.tertiary);
            if response.on_hover_text(recent.path.display().to_string()).clicked() {
                open = Some((recent.path.clone(), recent.page));
            }
        }
        if let Some((path, page)) = open {
            shared.open_in(page, path);
        }
    });
}

fn tile(ui: &mut Ui, page: Page, text: &str) -> egui::Response {
    let p = palette(ui);
    let tool = page.tool();
    let (space, response) = ui.allocate_exact_size(vec2(ui.available_width(), 110.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.08);
    let rect = space.expand2(space.size() * 0.008 * t);
    let stroke = if response.hovered() { p.accent } else { p.card_stroke };
    ui.painter().rect(rect, 8.0, p.card, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let middle = rect.left_center() + vec2(24.0, 0.0);
    ui.painter().text(middle, Align2::LEFT_CENTER, tool.icon, FontId::proportional(38.0), p.accent);
    let x = middle.x + 62.0;
    let title = FontId::new(18.0, theme::semibold());
    ui.painter().text(pos2(x, middle.y - 13.0), Align2::LEFT_CENTER, tool.title, title, p.text);
    let galley = ui.painter().layout(text.into(), FontId::proportional(14.0), p.secondary, rect.right() - x - 16.0);
    ui.painter().galley(pos2(x, middle.y + 3.0), galley, p.secondary);
    response.on_hover_text(format!("Open the {}", tool.title))
}

fn footer(ui: &mut Ui, shared: &mut Shared) {
    let p = palette(ui);
    card(ui, egui::Margin::symmetric(20, 16), |ui| {
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let lines = [
                ("ForzaCreator is a free, open source community project by Justyn.", 12.0, p.secondary),
                ("Free to use. If anyone asks you to pay for it, it is not from me.", 11.0, p.tertiary),
                ("Not affiliated with Playground Games, Turn 10 Studios, Xbox Game Studios or Microsoft.", 11.0, p.tertiary),
            ];
            for (text, size, color) in lines {
                ui.label(RichText::new(text).size(size).color(color));
            }
        });
        ui.add_space(12.0);
        contact_row(ui, shared, true);
        ui.add_space(8.0);
        ui.collapsing("Legal information", legal);
    });
}

pub fn legal(ui: &mut Ui) {
    for (heading, text) in data::LEGAL {
        ui.label(strong(heading, 13.0));
        ui.add_space(-6.0);
        caption(ui, text, 12.0);
        ui.add_space(4.0);
    }
}

pub fn copyright(ui: &mut Ui, shared: &Shared) {
    card(ui, egui::Margin::symmetric(20, 16), |ui| copyright_text(ui, shared));
}

pub fn copyright_text(ui: &mut Ui, shared: &Shared) {
    ui.horizontal_top(|ui| {
        ui.label(RichText::new(icon::INFO).size(20.0));
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(strong("Copyright notice", 14.0));
            caption(ui, data::COPYRIGHT, 13.0);
            if theme::link(ui, "GitHub DMCA policy", 14.0).clicked() {
                shared.open_url(data::DMCA);
            }
        });
    });
}

/// Four round link buttons with the name or address under each.
pub fn contact_row(ui: &mut Ui, shared: &mut Shared, centered: bool) {
    let p = palette(ui);
    let entries = [
        (icon::DISCORD_LOGO, data::DISCORD, "Copy the Discord name jsyxn"),
        (icon::ENVELOPE_SIMPLE, data::EMAIL, "Write an email to info@justyin-dev.de"),
        (icon::GLOBE, "justyin-dev.de", "Open https://justyin-dev.de/"),
        (icon::GITHUB_LOGO, "Justyyin/ForzaCreator", "Open the source code on GitHub"),
    ];
    let tile = if centered { 150.0 } else { 120.0 };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if centered {
            ui.add_space(((ui.available_width() - tile * 4.0) / 2.0).max(0.0));
        }
        for (i, (symbol, name, hint)) in entries.into_iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(vec2(tile, 72.0), Sense::click());
            let c = rect.center_top() + vec2(0.0, 26.0);
            let fill = if response.hovered() { p.control_hover } else { p.subtle };
            ui.painter().circle(c, 22.0, fill, Stroke::new(1.0, p.card_stroke));
            ui.painter().text(c, Align2::CENTER_CENTER, symbol, FontId::proportional(20.0), p.text);
            let at = c + vec2(0.0, 36.0);
            ui.painter().text(at, Align2::CENTER_CENTER, name, FontId::proportional(11.0), p.secondary);
            if response.on_hover_text(hint).clicked() {
                match i {
                    0 => copy_discord(ui, shared),
                    1 => shared.open_url("mailto:info@justyin-dev.de"),
                    2 => shared.open_url(data::WEBSITE),
                    _ => shared.open_url(data::GITHUB),
                }
            }
        }
    });
}

fn copy_discord(ui: &Ui, shared: &mut Shared) {
    ui.ctx().copy_text(data::DISCORD.into());
    shared.status = "Discord name jsyxn copied to the clipboard.".into();
}

// ---------------------------------------------------------------- first mod guide

pub fn guide(ui: &mut Ui, shared: &mut Shared) {
    page(ui, "guide", 900.0, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.label(strong("First Mod Guide", 28.0));
        caption(ui, "From the game files to a finished car mod, one step at a time. Each step opens the tool you need; tick it off when you are done.", 14.0);
        let done = STEPS.iter().filter(|s| shared.settings.guide_done.iter().any(|d| d == s.id)).count();
        ui.horizontal(|ui| {
            let text = if done == STEPS.len() { "All steps done".into() } else { format!("{done} of {} steps done", STEPS.len()) };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "", "Start over", Kind::Standard).on_hover_text("Untick every step").clicked() {
                    shared.settings.guide_done.clear();
                    shared.save();
                }
                ui.label(RichText::new(text).size(12.0));
                let bar = egui::ProgressBar::new(done as f32 / STEPS.len() as f32).desired_height(4.0);
                ui.add(bar);
            });
        });
        for (number, step) in STEPS.iter().enumerate() {
            card(ui, egui::Margin::symmetric(16, 12), |ui| {
                ui.horizontal_top(|ui| {
                    let mut ticked = shared.settings.guide_done.iter().any(|d| d == step.id);
                    if ui.checkbox(&mut ticked, "").on_hover_text("Tick when this step is done").changed() {
                        shared.settings.guide_done.retain(|d| d != step.id);
                        if ticked {
                            shared.settings.guide_done.push(step.id.into());
                        }
                        shared.save();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "", step.button, Kind::Accent).clicked() {
                            shared.go(step.page);
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.label(strong(format!("{}. {}", number + 1, step.title), 16.0));
                            ui.add(egui::Label::new(step.text).wrap());
                            caption(ui, format!("Tip: {}", step.tip), 12.0);
                        });
                    });
                });
            });
        }
    });
}

// ---------------------------------------------------------------- settings

fn setting(ui: &mut Ui, symbol: &str, title: &str, text: &str, control: impl FnOnce(&mut Ui)) {
    card(ui, egui::Margin::symmetric(16, 14), |ui| {
        ui.set_min_height(38.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(symbol).size(22.0));
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                control(ui);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(title);
                    caption(ui, text, 12.0);
                });
            });
        });
    });
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(strong(title, 14.0));
}

pub fn settings(ui: &mut Ui, shared: &mut Shared) {
    let before = shared.settings.clone();
    page(ui, "settings", 1000.0, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(strong("Settings", 28.0));
                caption(ui, "Appearance, game folders and the 3D Viewer.", 13.0);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let on = &mut shared.settings.advanced;
                ui.label(if *on { "Advanced settings shown" } else { "Show advanced settings" });
                theme::switch(ui, on);
            });
        });
        let s = &mut shared.settings;
        let advanced = s.advanced;
        section(ui, "Appearance");
        setting(ui, icon::PALETTE, "Theme", "Light, dark, or the same as the system.", |ui| {
            theme::combo(ui, "theme", 200.0, &mut s.theme, &[("System", "Same as system"), ("Light", "Light"), ("Dark", "Dark")]);
        });
        let text = format!("{}. Buttons, selection, links and the start banner use this color.", s.accent);
        setting(ui, icon::PAINT_BRUSH, "Accent color", &text, |ui| {
            for accent in ACCENTS.iter().rev() {
                let selected = s.accent == accent.name;
                let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                let p = palette(ui);
                let stroke = if selected { Stroke::new(2.0, p.text) } else { Stroke::new(1.0, p.card_stroke) };
                ui.painter().circle(rect.center(), 15.0, accent.base(), stroke);
                if selected {
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::CHECK, FontId::proportional(13.0), Color32::WHITE);
                }
                if response.on_hover_text(accent.name).clicked() {
                    s.accent = accent.name.into();
                }
            }
        });
        setting(ui, icon::LIST, "Navigation menu", "Full menu on the left, icons only, or a bar at the top.", |ui| {
            let options = [("Expanded", "Expanded"), ("Compact", "Icons only"), ("Top", "Top bar")];
            theme::combo(ui, "navigation", 200.0, &mut s.navigation, &options);
        });
        setting(ui, icon::MONITOR, "Window transparency", "How much of the desktop shines through the window background.", |ui| {
            let mut percent = s.transparency * 100.0;
            ui.spacing_mut().slider_width = 160.0;
            if ui.add(egui::Slider::new(&mut percent, 0.0..=90.0).integer().suffix(" %")).changed() {
                s.transparency = percent / 100.0;
            }
        });

        section(ui, "Game and files");
        let mut setup = false;
        setting(ui, icon::FOLDER, "Game folders", "Where your Forza games are installed.", |ui| {
            setup = button(ui, icon::FOLDER_OPEN, "Set up game folders", Kind::Standard).clicked();
        });
        setting(ui, icon::BROADCAST, "Live preview", "Reads models and textures again as soon as Blender, Photoshop or another program has saved them.", |ui| {
            theme::switch(ui, &mut s.live);
        });
        setting(ui, icon::NOTE_PENCIL, "Notes for every mod", "Writes Update.md with all changes and Error.md with problems and their solution next to the mod.", |ui| {
            theme::switch(ui, &mut s.mod_notes);
        });
        setting(ui, icon::LIFEBUOY, "Automatic copies", "Keeps copies of unsaved changes, so they can be recovered after a crash.", |ui| {
            let mut value = s.autosave.to_string();
            let options = [("0", "Off"), ("30", "Every 30 seconds"), ("60", "Every minute"), ("300", "Every 5 minutes")];
            if theme::combo(ui, "autosave", 200.0, &mut value, &options) {
                s.autosave = value.parse().unwrap_or(60);
            }
        });
        let mut addon = false;
        setting(ui, icon::PLUGS_CONNECTED, "Blender add-on", "Sends models from Blender to this app. Save it, then install it in Blender under Preferences > Add-ons > Install from Disk.", |ui| {
            addon = button(ui, icon::FLOPPY_DISK, "Save add-on", Kind::Standard).clicked();
        });
        if advanced {
            setting(ui, icon::PULSE, "Game status in the title bar", "How the game folder status is shown next to the back arrow.", |ui| {
                let options = [("Compact", "Compact (Connected: FHx)"), ("Full", "Game name and path"), ("Hidden", "Hidden")];
                theme::combo(ui, "status", 200.0, &mut s.status_display, &options);
            });
        }

        section(ui, "3D Viewer");
        setting(ui, icon::HAND_POINTING, "Selected part", "How a part you click in the 3D view is marked.", |ui| {
            let options = [("outline", "Red outline"), ("fill", "Yellow fill"), ("both", "Outline and fill")];
            theme::combo(ui, "highlight", 200.0, &mut s.highlight, &options);
        });
        if advanced {
            setting(ui, icon::GRAPHICS_CARD, "Renderer", "Chosen by the system: Metal on a Mac, Vulkan or OpenGL on Linux.", |ui| {
                ui.label(shared.graphics.clone());
            });
        }

        section(ui, "About");
        card(ui, egui::Margin::symmetric(16, 14), |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                shared.logo.paint(ui, rect);
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "", "Website", Kind::Standard).on_hover_text("Open justyin-dev.de").clicked() {
                        shared.open_url(data::WEBSITE);
                    }
                    if button(ui, "", "Change logs", Kind::Standard).clicked() {
                        shared.dialog = Some(Dialog::Changelog);
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(format!("ForzaCreator v{} (BETA)", env!("CARGO_PKG_VERSION")));
                        caption(ui, "By Justyn. Open source community project.", 12.0);
                    });
                });
            });
        });
        if setup {
            shared.go(Page::Setup);
        }
        if addon && let Some(path) = kit::pick_save("forzacreator.py", "Blender add-on", "py") {
            match kit::write_file(&path, crate::blender::ADDON.as_bytes()) {
                Ok(()) => shared.saved(&path),
                Err(e) => shared.error(e),
            }
        }
    });
    if shared.settings != before {
        shared.save();
    }
}

// ---------------------------------------------------------------- game folders

pub fn setup(ui: &mut Ui, shared: &mut Shared) {
    page(ui, "setup", 936.0, |ui| {
        ui.spacing_mut().item_spacing.y = 14.0;
        ui.label(strong("Game Directory Setup", 34.0));
        caption(ui, "Configure game installation paths", 14.0);
        if button(ui, icon::MAGNIFYING_GLASS, "Auto-Detect All", Kind::Accent)
            .on_hover_text("Search the Steam folders for all supported games")
            .clicked()
        {
            let found: Vec<_> = GAMES.iter().filter_map(|g| Some((g.0, store::detect_game(g.0)?))).collect();
            shared.status = format!("Auto-detection complete. Found {} game(s).", found.len());
            for (id, path) in found {
                shared.settings.game_paths.insert(id.into(), path.display().to_string());
            }
            shared.save();
        }

        card(ui, 20, |ui| {
            ui.label(strong("Default Game", 20.0));
            caption(ui, "Auto-selected in all game dropdowns when opening files.", 14.0);
            let mut options = vec![("", "None (use first configured game)")];
            options.extend(GAMES.iter().map(|g| (g.0, g.1)));
            let width = ui.available_width();
            if theme::combo(ui, "default-game", width, &mut shared.settings.default_game, &options) {
                shared.save();
            }
        });

        for (id, name, _) in GAMES {
            game_card(ui, shared, id, name);
        }
        ui.vertical_centered(|ui| {
            if theme::sized_button(ui, icon::ARROW_CLOCKWISE, "Reset All Paths", Kind::Standard, vec2(200.0, 32.0)).clicked() {
                shared.settings.game_paths.clear();
                shared.status = "All paths reset.".into();
                shared.save();
            }
        });
        card(ui, egui::Margin::symmetric(16, 12), |ui| {
            let color = palette(ui).tertiary;
            ui.label(RichText::new(format!("Config: {}", store::file().display())).monospace().size(11.0).color(color));
        });
    });
}

fn game_card(ui: &mut Ui, shared: &mut Shared, id: &'static str, name: &str) {
    let p = palette(ui);
    let mut path = shared.settings.game_paths.get(id).cloned().unwrap_or_default();
    let state = store::check_game(id, Path::new(path.trim()));
    let color = match &state {
        Ok(_) => p.success,
        Err(_) if path.is_empty() => p.card_stroke,
        Err(_) => p.critical,
    };
    egui::Frame::new().fill(p.card).stroke(Stroke::new(2.0, color)).corner_radius(8).inner_margin(20).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.horizontal(|ui| {
            ui.label(strong(name, 20.0));
            if !path.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let symbol = if state.is_ok() { icon::CHECK_CIRCLE } else { icon::WARNING_CIRCLE };
                    ui.label(RichText::new(symbol).size(22.0).color(color));
                });
            }
        });
        let mut changed = false;
        let hint = "Paste or type the game root folder, or use Browse or Auto-Detect";
        let edit = egui::TextEdit::singleline(&mut path).hint_text(hint).font(egui::TextStyle::Monospace);
        changed |= ui.add(edit.desired_width(f32::INFINITY).margin(vec2(10.0, 8.0))).changed();
        let text = match &state {
            Ok(folder) if folder != Path::new(path.trim()) => format!("Valid (found in subfolder: {})", folder.display()),
            Ok(_) => "Valid".into(),
            Err(e) => e.clone(),
        };
        let color = if path.is_empty() { p.secondary } else { color };
        ui.label(strong(text, 14.0).color(color));
        ui.horizontal(|ui| {
            if button(ui, icon::FOLDER_OPEN, "Browse", Kind::Standard).on_hover_text("Choose the game folder manually").clicked()
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                path = folder.display().to_string();
                changed = true;
            }
            if button(ui, icon::MAGNIFYING_GLASS, "Auto-Detect", Kind::Standard).on_hover_text("Search for this game automatically").clicked() {
                match store::detect_game(id) {
                    Some(folder) => {
                        path = folder.display().to_string();
                        changed = true;
                        shared.status = format!("Found {name}!");
                    }
                    None => shared.status = format!("Could not auto-detect {name}. Please browse manually."),
                }
            }
            theme::separator(ui);
            build_list(ui, shared, id, state.as_deref().ok());
        });
        if changed {
            shared.settings.game_paths.insert(id.into(), path.trim().into());
            shared.save();
        }
    });
}

/// The list of the game's materials, shaders and textures, for the Conversion Tool
fn build_list(ui: &mut Ui, shared: &mut Shared, id: &'static str, folder: Option<&Path>) {
    let running = shared.listing.as_ref().is_some_and(|l| l.0 == id);
    if running && let Some(result) = shared.listing.as_ref().and_then(|l| l.2.poll()) {
        shared.listing = None;
        shared.lists.remove(id);
        match result.and_then(|r| r) {
            Ok(count) => shared.status = format!("Database of {id}: {count} files"),
            Err(e) => shared.error(e),
        }
    }
    let hint = "Lists all materials, shaders and textures of this game. The Conversion Tool finds missing files with it.";
    if kit::command(ui, icon::DATABASE, "Build Database", hint, shared.listing.is_none() && folder.is_some())
        && let Some(folder) = folder
    {
        let (folder, now) = (folder.to_owned(), Arc::new(Mutex::new(String::new())));
        let shown = now.clone();
        let job = Job::start(ui.ctx(), move || {
            let mut progress = |zip: &str| {
                *shown.lock().expect("text") = zip.to_owned();
                true
            };
            let index = Index::build(&folder, &mut progress).map_err(|e| e.0)?;
            index.save(&store::list_file(id)).map_err(|e| e.0)?;
            Ok(index.len())
        });
        shared.listing = Some((id, now, job));
    }
    if let Some((_, now, _)) = shared.listing.as_ref().filter(|l| l.0 == id) {
        ui.spinner();
        let text = now.lock().expect("text").clone();
        ui.add(egui::Label::new(RichText::new(text).size(12.0)).truncate());
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        return;
    }
    let count = shared.lists.entry(id).or_insert_with(|| {
        let text = std::fs::read_to_string(store::list_file(id)).ok()?;
        Some(text.lines().skip(2).filter(|l| !l.starts_with('*')).count())
    });
    if let Some(count) = count {
        caption(ui, format!("{count} files listed"), 12.0);
    }
}

// ---------------------------------------------------------------- help

#[derive(Default)]
pub struct Docs {
    selected: usize,
}

pub fn docs(ui: &mut Ui, shared: &mut Shared, state: &mut Docs) {
    let p = palette(ui);
    let side = egui::Frame::new().fill(p.window).inner_margin(egui::Margin::symmetric(8, 0));
    egui::Panel::left("docs").exact_size(260.0).resizable(false).frame(side).show(ui, |ui| {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(icon::BOOK_OPEN).size(22.0).color(p.accent));
            ui.label(strong("Tutorial", 16.0));
        });
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new("ForzaCreator").size(12.0).color(p.tertiary));
        });
        ui.add_space(4.0);
        theme::line(ui);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, (title, symbol, ..)) in DOCS.iter().enumerate() {
                let heading = match i {
                    0 => "GENERAL",
                    2 => "TROUBLESHOOTING",
                    3 => "TOOLS",
                    _ => "",
                };
                if !heading.is_empty() {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(strong(heading, 11.0).color(p.tertiary));
                    });
                }
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                if response.hovered() || state.selected == i {
                    ui.painter().rect_filled(rect, 6.0, p.subtle);
                }
                if state.selected == i {
                    indicator(ui, rect);
                }
                let at = rect.left_center() + vec2(12.0, 0.0);
                ui.painter().text(at, Align2::LEFT_CENTER, *symbol, FontId::proportional(17.0), p.accent);
                ui.painter().text(at + vec2(32.0, 0.0), Align2::LEFT_CENTER, *title, FontId::proportional(13.0), p.text);
                if response.clicked() {
                    state.selected = i;
                }
            }
        });
    });

    let (title, _, file, text) = DOCS[state.selected];
    egui::Panel::top("docs-header")
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(32, 12)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("ForzaCreator").size(13.0).color(p.tertiary));
                ui.label(RichText::new(icon::CARET_RIGHT).size(10.0).color(p.tertiary));
                ui.label(strong(title, 13.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, icon::ARROW_SQUARE_OUT, "View on GitHub", Kind::Standard).clicked() {
                        shared.open_url(&format!("{}/blob/Main/docs/{file}", data::GITHUB));
                    }
                });
            });
        });
    egui::CentralPanel::no_frame().show(ui, |ui| {
        ScrollArea::vertical().id_salt(file).auto_shrink(false).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.add_space(40.0);
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 40.0).min(860.0));
                    ui.add_space(24.0);
                    if state.selected > 2 {
                        caption(ui, "Written for the Windows version. Some pictures and buttons look different here.", 12.0);
                    }
                    crate::markdown::show(ui, text);
                    ui.add_space(48.0);
                });
            });
        });
    });
}

/// Background of the selected line of a list.
pub fn indicator(ui: &Ui, rect: egui::Rect) {
    ui.painter().rect_filled(rect.shrink2(vec2(0.0, 1.0)), theme::RADIUS, palette(ui).accent.gamma_multiply(0.38));
}

pub fn support(ui: &mut Ui, shared: &mut Shared) {
    page(ui, "support", 860.0, |ui| {
        ui.spacing_mut().item_spacing.y = 16.0;
        ui.label(strong("Support", 28.0));
        copyright(ui, shared);
        ui.label(strong("Need help or found a bug?", 20.0));
        caption(ui, "ForzaCreator is a community project. If something does not work, or you have questions about materials, modelbins or conversion, message me directly on Discord.", 14.0);
        card(ui, 24, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                shared.discord.paint(ui, rect);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    caption(ui, "Discord contact", 12.0);
                    ui.label(strong(data::DISCORD, 22.0));
                });
            });
            ui.add_space(8.0);
            if button(ui, icon::COPY, "Copy Discord name", Kind::Standard).clicked() {
                copy_discord(ui, shared);
            }
        });
        card(ui, 24, |ui| {
            ui.label(strong("Developer", 18.0));
            caption(ui, "Justyn - questions, bug reports and notices are welcome by email or on the website.", 13.0);
            ui.add_space(6.0);
            for (symbol, label, text, url) in [
                (icon::GLOBE, "Website", data::WEBSITE, data::WEBSITE),
                (icon::ENVELOPE_SIMPLE, "Email", data::EMAIL, "mailto:info@justyin-dev.de"),
            ] {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                    let p = palette(ui);
                    ui.painter().circle_filled(rect.center(), 22.0, p.subtle);
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, symbol, FontId::proportional(20.0), p.text);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        caption(ui, label, 12.0);
                        if theme::link(ui, text, 16.0).clicked() {
                            shared.open_url(url);
                        }
                    });
                });
            }
        });
        card(ui, 24, |ui| {
            ui.label(strong("Licenses", 18.0));
            caption(ui, "The projects and libraries ForzaCreator is built on, with their authors.", 13.0);
            if theme::link(ui, "Third-party licenses", 14.0).clicked() {
                shared.dialog = Some(crate::app::Dialog::Licenses);
            }
        });
        card(ui, 24, |ui| {
            ui.label(strong("Report a problem", 18.0));
            caption(ui, "Every file is copied to the backup folder before it is changed for the first time in a session.", 13.0);
            ui.horizontal(|ui| {
                let hint = "Saves a ZIP in Downloads with the version, the last errors and a picture of this window. Nothing is sent.";
                if button(ui, icon::BUG, "Create bug report", Kind::Accent).on_hover_text(hint).clicked() && shared.report.is_none() {
                    shared.report = Some(crate::report::Waiting::start(ui.ctx()));
                }
                if button(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Open backups", Kind::Standard).clicked() {
                    shared.go(Page::Backups);
                }
            });
        });
        card(ui, 24, |ui| {
            ui.label(strong("Legal information", 18.0));
            legal(ui);
        });
    });
}

// ---------------------------------------------------------------- update

pub fn update(ui: &mut Ui, shared: &mut Shared) {
    page(ui, "update", 936.0, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        copyright(ui, shared);
        ui.label(strong("Update", 28.0));
        caption(ui, "Looks for a new version on GitHub, and installs it when you agree.", 13.0);
        ui.columns(2, |columns| {
            card(&mut columns[0], 20, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                    shared.logo.paint(ui, rect);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        caption(ui, "Installed version", 12.0);
                        ui.label(strong(format!("v{}", update::CURRENT), 20.0));
                    });
                });
            });
            card(&mut columns[1], 20, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                    let p = palette(ui);
                    ui.painter().circle_filled(rect.center(), 22.0, p.subtle);
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::ARROWS_CLOCKWISE, FontId::proportional(20.0), p.text);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        caption(ui, "Latest release on GitHub", 12.0);
                        match &shared.updater.state {
                            State::Known(release) | State::Loading(release, _) => drop(ui.label(strong(format!("v{}", release.version), 20.0))),
                            State::Checking(_) => drop(ui.label("Checking for updates...")),
                            State::Ready(_) => drop(ui.label("Installed")),
                            State::Failed(error) => drop(caption(ui, error, 12.0)),
                            State::Idle => drop(ui.label("Not checked yet")),
                        }
                    });
                });
            });
        });
        card(ui, 20, |ui| {
            update_actions(ui, shared);
            ui.add_space(4.0);
            if ui.checkbox(&mut shared.settings.check_updates, "Look for updates once a day").changed() {
                shared.save();
            }
            let text = "Only the version number is asked for; nothing about you or your files is sent. The package is checked against the checksum \
                        of the release before the old version is replaced.";
            caption(ui, text, 12.0);
            ui.horizontal(|ui| {
                if button(ui, icon::GITHUB_LOGO, "Open releases", Kind::Standard).clicked() {
                    shared.open_url(&update::releases());
                }
                if button(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Change log", Kind::Standard).clicked() {
                    shared.dialog = Some(Dialog::Changelog);
                }
            });
        });
    });
}

/// Text and buttons for the current step of an update. Returns true when the user is done with it.
pub fn update_actions(ui: &mut Ui, shared: &mut Shared) -> bool {
    let ctx = ui.ctx().clone();
    let (mut check, mut install, mut restart, mut done) = (false, false, false, false);
    match &shared.updater.state {
        State::Known(release) if update::newer(&release.version, update::CURRENT) => {
            ui.label(strong(format!("Version {} is available", release.version), 15.0));
            ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                crate::markdown::show(ui, &release.notes);
            });
            match &release.package {
                Some(package) => {
                    let size = package.size as f64 / 1e6;
                    caption(ui, format!("Loads {} ({size:.1} MB) from GitHub and replaces the app. Save your work first.", package.name), 12.0);
                    ui.horizontal(|ui| {
                        install = button(ui, icon::DOWNLOAD_SIMPLE, "Download and install", Kind::Accent).clicked();
                        done = button(ui, "", "Later", Kind::Standard).clicked();
                        if button(ui, "", "Skip this version", Kind::Ghost).clicked() {
                            shared.settings.skipped_version.clone_from(&release.version);
                            done = true;
                        }
                    });
                }
                None => {
                    caption(ui, "This release has no package for your system. Open the releases to see what it offers.", 12.0);
                    done = button(ui, "", "OK", Kind::Standard).clicked();
                }
            }
        }
        State::Known(_) => {
            ui.label(strong("ForzaCreator is up to date", 15.0));
            check = button(ui, icon::ARROW_CLOCKWISE, "Check again", Kind::Standard).clicked();
        }
        State::Checking(_) => drop(ui.horizontal(|ui| (ui.spinner(), ui.label("Asking GitHub...")))),
        State::Loading(release, _) => {
            ui.horizontal(|ui| (ui.spinner(), ui.label(format!("Loading and installing version {}...", release.version))));
        }
        State::Ready(_) => {
            ui.label(strong("The new version is installed", 15.0));
            caption(ui, "It starts with the next start. Save your work before you restart now.", 12.0);
            ui.horizontal(|ui| {
                restart = button(ui, icon::ARROW_CLOCKWISE, "Restart now", Kind::Accent).clicked();
                done = button(ui, "", "Later", Kind::Standard).clicked();
            });
        }
        State::Failed(error) => {
            ui.add(egui::Label::new(error.as_str()).wrap());
            ui.horizontal(|ui| {
                check = button(ui, icon::ARROW_CLOCKWISE, "Try again", Kind::Standard).clicked();
                done = button(ui, "", "Close", Kind::Ghost).clicked();
            });
        }
        State::Idle => check = button(ui, icon::ARROW_CLOCKWISE, "Check now", Kind::Accent).clicked(),
    }
    if check {
        shared.updater.check(&ctx);
    }
    if install {
        shared.updater.install(&ctx);
    }
    if restart {
        shared.updater.restart(&ctx);
    }
    if done {
        shared.save();
    }
    done
}

/// A tool that exists in the Windows version only, for now.
pub fn not_ready(ui: &mut Ui, page: Page) {
    let tool = page.tool();
    egui::Frame::new().inner_margin(12).show(ui, |ui| {
        ui.label(strong(tool.title, 28.0));
        caption(ui, tool.description, 14.0);
        let rect = ui.available_rect_before_wrap();
        theme::empty_state(
            ui,
            rect,
            tool.icon,
            "Not available on Mac and Linux yet",
            "This tool of the Windows version is still being rebuilt.",
            "The Tutorials page already describes what it does.",
        );
    });
}

/// Pages of a menu group, for the bar at the top.
pub fn all_pages() -> impl Iterator<Item = Page> {
    NAVIGATION.iter().chain(NAVIGATION_END).flat_map(|n| match n {
        Nav::Item(page) => std::slice::from_ref(page).iter().copied(),
        Nav::Group { pages, .. } => pages.iter().copied(),
    })
}

/// Shortcut text with the Mac's key names where needed.
pub fn keys(text: &str) -> String {
    if cfg!(target_os = "macos") { text.replace("Ctrl", "Cmd") } else { text.to_owned() }
}
