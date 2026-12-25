//! Draws every tool page with a sample file, without a window. With FORZACREATOR_PICTURES=folder the pages are
//! also written as PNG files, to look at them.

use crate::{
    Platform,
    app::{Shared, tool},
    data::{Page, TOOLS},
    render::headless_device,
    store::Settings,
    theme,
};
use eframe::{
    egui::{self, Event, Modifiers, PointerButton, pos2},
    egui_wgpu, wgpu,
};
use std::{collections::HashMap, path::PathBuf};

const SIZE: egui::Vec2 = egui::Vec2::new(1200.0, 820.0);

struct Bench {
    ctx: egui::Context,
    shared: Shared,
    tools: HashMap<Page, Box<dyn crate::kit::ToolPage>>,
    gpu: Option<(wgpu::Device, wgpu::Queue, egui_wgpu::Renderer)>,
    folder: Option<PathBuf>,
}

impl Bench {
    fn new() -> Self {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, "Dark", "Grey");
        let platform = Platform { reveal_label: "Show", reveal: |_| {}, open: |_| {} };
        let shared = Shared::new(&ctx, platform, Settings::default(), String::new());
        let folder = std::env::var_os("FORZACREATOR_PICTURES").map(PathBuf::from);
        let gpu = folder.as_ref().map(|_| {
            let (device, queue) = headless_device().unwrap();
            let renderer = egui_wgpu::Renderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, Default::default());
            (device, queue, renderer)
        });
        Self { ctx, shared, tools: HashMap::new(), gpu, folder }
    }

    fn frame(&mut self, page: Page, events: Vec<Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.clone().run_ui(input, |ui| {
            theme::apply(&ui.ctx().clone(), "Dark", "Grey");
            theme::backdrop(ui, ui.max_rect(), 1.0);
            egui::CentralPanel::no_frame().show(ui, |ui| {
                tool(&mut self.tools, page).unwrap().show(ui, &mut self.shared);
            });
        });
        if let Some((device, queue, renderer)) = &mut self.gpu {
            for (id, delta) in output.textures_delta.set.iter().flat_map(|(id, all)| all.iter().map(move |d| (id, d))) {
                renderer.update_texture(device, queue, *id, delta);
            }
        }
        output.textures_delta.clear();
        output
    }

    fn open(&mut self, page: Page, file: &str) {
        let path = format!("{}/../formats/tests/data/{file}", env!("CARGO_MANIFEST_DIR"));
        let ctx = self.ctx.clone();
        tool(&mut self.tools, page).unwrap().open(&ctx, &mut self.shared, path.into());
    }

    fn click(&mut self, page: Page, x: f32, y: f32) {
        let pos = pos2(x, y);
        let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(page, vec![Event::PointerMoved(pos)]);
        self.frame(page, vec![button(true)]);
        self.frame(page, vec![button(false)]);
    }

    /// Draws a few frames, because sizes settle, and writes the last one.
    fn picture(&mut self, page: Page, name: &str) {
        self.frame(page, Vec::new());
        self.frame(page, Vec::new());
        let output = self.frame(page, Vec::new());
        if let Some(crate::app::Dialog::Error(text)) = self.shared.dialog.take() {
            panic!("{name}: {text}");
        }
        assert!(!output.shapes.is_empty(), "{name} draws nothing");
        let (Some(folder), Some((device, queue, renderer))) = (&self.folder, &mut self.gpu) else { return };
        paint(&self.ctx, output.shapes, device, queue, renderer, SIZE, 1.0, &folder.join(format!("{name}.png")));
    }
}

/// Paints what egui wants to show into a PNG file.
#[allow(clippy::too_many_arguments)]
fn paint(
    ctx: &egui::Context,
    shapes: Vec<egui::epaint::ClippedShape>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut egui_wgpu::Renderer,
    size: egui::Vec2,
    scale: f32,
    file: &std::path::Path,
) {
    let [width, height] = [(size.x * scale) as u32, (size.y * scale) as u32];
    let primitives = ctx.tessellate(shapes, scale);
    let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [width, height], pixels_per_point: scale };
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    renderer.update_buffers(device, queue, &mut encoder, &primitives, &screen);
    {
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render(&mut pass, &primitives, &screen);
    }
    queue.submit([encoder.finish()]);
    let image = crate::render::read_texture(device, queue, &texture).unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, image.to_png().unwrap()).unwrap();
}

/// Pictures of the whole window with the user's own files, for looking and for the documentation:
/// FORZACREATOR_SHOW="Viewer=/path/car.zip;Neon=/path/car.zip+layout" FORZACREATOR_PICTURES=folder
#[test]
fn whole_window() {
    let (Some(list), Some(folder)) = (std::env::var_os("FORZACREATOR_SHOW"), std::env::var_os("FORZACREATOR_PICTURES")) else { return };
    let size = egui::vec2(1440.0, 900.0);
    let scale = 2.0;
    let (instance, adapter, device, queue) = crate::render::headless().unwrap();
    for entry in list.to_string_lossy().split(';').filter(|e| !e.is_empty()) {
        let (name, file) = entry.split_once('=').unwrap_or((entry, ""));
        let page = TOOLS.iter().map(|t| t.page).find(|p| format!("{p:?}") == name).expect("page name");
        let renderer = egui_wgpu::Renderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, Default::default());
        let gpu = egui_wgpu::RenderState {
            adapter: adapter.clone(),
            available_adapters: Vec::new(),
            instance: instance.clone(),
            device: device.clone(),
            queue: queue.clone(),
            target_format: wgpu::TextureFormat::Rgba8Unorm,
            renderer: std::sync::Arc::new(egui::mutex::RwLock::new(renderer)),
        };
        let ctx = egui::Context::default();
        let platform = Platform { reveal_label: "Show in Finder", reveal: |_| {}, open: |_| {} };
        let settings = Settings { transparency: 0.0, ..Settings::default() };
        let mut app = crate::app::App::with(&ctx, platform, settings, gpu.clone(), None);
        app.show_page(page, (!file.is_empty()).then(|| file.into()));
        let mut shapes = Vec::new();
        for step in 0..40 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(f64::from(step) * 0.1),
                ..Default::default()
            };
            input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
            let mut output = ctx.clone().run_ui(input, |ui| app.draw(ui));
            for (id, delta) in output.textures_delta.set.iter().flat_map(|(id, all)| all.iter().map(move |d| (id, d))) {
                gpu.renderer.write().update_texture(&device, &queue, *id, delta);
            }
            output.textures_delta.clear();
            shapes = output.shapes;
            if step == 30 {
                app.act(page, name);
            }
            // Files load on another thread.
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let file = std::path::Path::new(&folder).join(format!("window_{name}.png"));
        paint(&ctx, shapes, &device, &queue, &mut gpu.renderer.write(), size, scale, &file);
    }
}

#[test]
fn every_page_shows_its_empty_state() {
    let mut bench = Bench::new();
    for page in TOOLS.iter().filter(|t| t.ready).map(|t| t.page) {
        if tool(&mut bench.tools, page).is_some() {
            bench.picture(page, &format!("empty_{page:?}"));
        }
    }
}

#[test]
fn pages_show_sample_files() {
    for (page, file, clicks) in [
        (Page::Bxml, "scene.bxml", &[(200.0, 300.0)][..]),
        (Page::StringTables, "table_utf16.str", &[(200.0, 200.0)]),
        (Page::Carbin, "scene_fh6.carbin", &[(150.0, 135.0)]),
        (Page::Lights, "lights_v3.bin", &[]),
        (Page::Lights, "lightpresets_v2.bin", &[]),
        (Page::Physics, "physics_v30.bin", &[]),
        (Page::ManufacturerColors, "colors_v2.bin", &[(150.0, 190.0)]),
        (Page::Swatchbin, "tex.swatchbin", &[]),
        (Page::ModelbinEditor, "textured_v3.modelbin", &[(110.0, 135.0)]),
        (Page::Conversion, "ref_fh5.modelbin", &[]),
    ] {
        let mut bench = Bench::new();
        bench.open(page, file);
        bench.picture(page, &format!("{page:?}_{file}"));
        for (x, y) in clicks {
            bench.click(page, *x, *y);
        }
        if !clicks.is_empty() {
            bench.picture(page, &format!("{page:?}_{file}_clicked"));
        }
    }
}
