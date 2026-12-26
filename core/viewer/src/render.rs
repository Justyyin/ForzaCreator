//! Draws the 3D view into a texture. The window shows that texture; picture output reads it back.

use crate::{camera::Camera, loader::Loaded};
use bytemuck::{Pod, Zeroable, cast_slice};
use eframe::wgpu::{self, util::DeviceExt};
use forzacreator_formats::{
    glam::{Mat4, Vec3},
    material::{Finish, Maps},
    model::normal_matrix,
    texture::Image,
};
use std::{collections::HashMap, num::NonZeroU64};

/// Colors are computed as they are shown, so no sRGB conversion takes place.
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const SHADOW_SIZE: u32 = 2048;

/// Everything besides the meshes.
pub struct Scenery {
    pub background: [u8; 3],
    /// Sky, ground and light; without it the background has one color.
    pub studio: Option<Studio>,
    pub shading: Shading,
    /// Middle and radius of what is visible
    pub middle: Vec3,
    pub radius: f32,
    pub light: [f32; 4],
    pub lines: Vec<LineVertex>,
    /// At most [`MAX_LAMPS`]
    pub lamps: Vec<Lamp>,
    pub wireframe: bool,
    /// Shows only one half, to look inside
    pub cut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shading {
    /// Without surroundings
    Solid,
    Rendered,
    Normals,
    /// Checkered pattern in the texture coordinates
    Checker,
}

/// Surroundings of the model. Colors as they are shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Studio {
    pub sky: [f32; 3],
    pub horizon: [f32; 3],
    pub ground: [f32; 3],
    pub sun: [f32; 3],
    pub sun_strength: f32,
    /// Strength of the long lamps above the car
    pub lamps: f32,
    pub show_ground: bool,
    pub ground_height: f32,
    pub reflection: f32,
    pub shadow: f32,
    /// Exposure, contrast, saturation, vignette
    pub post: [f32; 4],
    /// Lines on the ground: color and strength
    pub grid: [f32; 4],
    /// Fog, rain and snow from 0 to 1, and the time in seconds
    pub weather: [f32; 4],
    /// Snow on the ground, 0 to 1
    pub snow: f32,
    /// Hills and trees at the horizon
    pub landscape: bool,
    /// Strength of the soft shadows in corners and gaps
    pub contact: f32,
}

/// A lamp placed by the user
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable, Default)]
pub struct Lamp {
    pub place: [f32; 3],
    pub reach: f32,
    pub color: [f32; 3],
    pub strength: f32,
    pub direction: [f32; 3],
    /// 0 shines everywhere, 1 is a narrow beam
    pub bundle: f32,
}

pub const MAX_LAMPS: usize = 64;

pub struct Draw {
    /// Model and mesh index.
    pub geometry: (usize, usize),
    pub transform: Mat4,
    pub center: Vec3,
    pub color: [f32; 4],
    /// Strength and shininess.
    pub specular: [f32; 2],
    pub texture: Option<String>,
    /// Color the texture is multiplied with
    pub tint: [f32; 3],
    /// The transparency of the texture cuts the surface out.
    pub cut_out: bool,
    /// Baked shadows on the third texture layout
    pub shade: Option<String>,
    /// How the brake discs are made, for [`Finish::Rotor`]
    pub disc: u8,
    pub finish: Finish,
    pub radii: [f32; 2],
    pub maps: Maps,
    pub selected: bool,
    pub transparent: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    /// Layout of the baked shadows
    atlas: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameData {
    view_projection: [f32; 16],
    inverse: [f32; 16],
    shadow: [f32; 16],
    eye: [f32; 4],
    light: [f32; 4],
    sky: [f32; 4],
    horizon: [f32; 4],
    ground: [f32; 4],
    sun: [f32; 4],
    post: [f32; 4],
    extra: [f32; 4],
    size: [f32; 4],
    grid: [f32; 4],
    glow: [f32; 4],
    weather: [f32; 4],
    cloud: [f32; 4],
    lights: [Lamp; MAX_LAMPS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawData {
    world: [f32; 16],
    normal: [f32; 16],
    color: [f32; 4],
    surface: [f32; 4],
    /// Kind of the finish, inner and outer radius, roughness or -1
    finish: [f32; 4],
    /// Repeats of the texture, strength of the relief, change of the roughness
    detail: [f32; 4],
    /// Which of the other textures are there
    maps: [f32; 4],
    /// Whether there are baked shadows
    baked: [f32; 4],
}

struct Geometry {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    /// Edges for the wireframe view, made when it is first shown.
    edges: Option<(wgpu::Buffer, u32)>,
    has_uv: bool,
}

struct Target {
    size: [u32; 2],
    /// The mirrored picture for the ground
    mirror: wgpu::TextureView,
    mirror_color: wgpu::TextureView,
    mirror_depth: wgpu::TextureView,
    /// Distance of the solid parts, for the shadows in corners
    near: wgpu::TextureView,
    /// Frame data for the main and the mirrored picture, with the textures they read
    groups: [wgpu::BindGroup; 2],
    result: wgpu::Texture,
    result_view: wgpu::TextureView,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    opaque: wgpu::RenderPipeline,
    transparent: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    wire: wgpu::RenderPipeline,
    draw_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    sky: wgpu::RenderPipeline,
    ground: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    fall: wgpu::RenderPipeline,
    frame_layout: wgpu::BindGroupLayout,
    /// For the main picture, the mirrored one and the shadow
    frame_buffers: [wgpu::Buffer; 3],
    shadow_map: wgpu::TextureView,
    shadow_group: wgpu::BindGroup,
    /// Frame data of the main picture alone
    near_group: wgpu::BindGroup,
    shadow_sampler: wgpu::Sampler,
    mirror_sampler: wgpu::Sampler,
    empty_picture: wgpu::TextureView,
    /// Uniform data of all draws, one slot each.
    draw_buffer: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    draw_stride: usize,
    geometry: HashMap<(usize, usize), Geometry>,
    textures: HashMap<String, wgpu::TextureView>,
    white: wgpu::TextureView,
    /// Textures that belong to one surface
    groups: HashMap<[Option<String>; 6], wgpu::BindGroup>,
    target: Option<Target>,
    /// Pictures of the other panes, see [`Renderer::pane`]
    others: Vec<Option<Target>>,
    pane: usize,
}

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let uniform = |size: usize, dynamic| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: NonZeroU64::new(size as u64),
            },
            count: None,
        };
        let in_fragment =
            |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let picture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                uniform(size_of::<FrameData>(), false),
                in_fragment(1, picture(wgpu::TextureSampleType::Depth)),
                in_fragment(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                in_fragment(3, picture(wgpu::TextureSampleType::Float { filterable: true })),
                in_fragment(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                in_fragment(5, picture(wgpu::TextureSampleType::Depth)),
            ],
        });
        // The shadow map cannot be read while it is drawn.
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow"),
            entries: &[uniform(size_of::<FrameData>(), false)],
        });
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("draw"),
            entries: &[uniform(size_of::<DrawData>(), true)],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                in_fragment(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                in_fragment(2, picture(wgpu::TextureSampleType::Float { filterable: true })),
                in_fragment(3, picture(wgpu::TextureSampleType::Float { filterable: true })),
                in_fragment(4, picture(wgpu::TextureSampleType::Float { filterable: true })),
                in_fragment(5, picture(wgpu::TextureSampleType::Float { filterable: true })),
                in_fragment(6, picture(wgpu::TextureSampleType::Float { filterable: true })),
            ],
        });

        let mesh_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2];
        let line_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
        let targets = [None, Some(wgpu::BlendState::ALPHA_BLENDING)]
            .map(|blend| [Some(wgpu::ColorTargetState { format: COLOR, blend, write_mask: wgpu::ColorWrites::ALL })]);
        let pipeline = |label: &str, blend: bool| {
            let (vertex, fragment, stride, attributes) = match label {
                "line" => ("line_vertex", Some("line_fragment"), size_of::<LineVertex>(), &line_attributes[..]),
                "sky" => ("sky_vertex", Some("sky_fragment"), 0, &[][..]),
                "fall" => ("fall_vertex", Some("fall_fragment"), 0, &[][..]),
                "ground" => ("ground_vertex", Some("ground_fragment"), 0, &[][..]),
                "shadow" => ("shadow_vertex", None, size_of::<Vertex>(), &mesh_attributes[..1]),
                _ => ("mesh_vertex", Some("mesh_fragment"), size_of::<Vertex>(), &mesh_attributes[..]),
            };
            let shadow = fragment.is_none();
            let groups = [Some(if shadow { &shadow_layout } else { &frame_layout }), Some(&draw_layout), Some(&texture_layout)];
            let count = match label {
                "line" | "sky" | "ground" | "fall" => 1,
                "shadow" => 2,
                _ => 3,
            };
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &groups[..count],
                immediate_size: 0,
            });
            let buffer = wgpu::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes,
            };
            let buffers = [Some(buffer)];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: if stride == 0 { &[] } else { &buffers },
                },
                primitive: wgpu::PrimitiveState {
                    topology: if matches!(label, "line" | "wire") {
                        wgpu::PrimitiveTopology::LineList
                    } else {
                        wgpu::PrimitiveTopology::TriangleList
                    },
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(!blend && label != "sky"),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: if shadow {
                        wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 }
                    } else {
                        Default::default()
                    },
                }),
                multisample: wgpu::MultisampleState { count: if shadow { 1 } else { SAMPLES }, ..Default::default() },
                fragment: fragment.map(|entry| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &targets[usize::from(blend)],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let opaque = pipeline("opaque", false);
        let transparent = pipeline("transparent", true);
        let lines = pipeline("line", true);
        let wire = pipeline("wire", false);

        let sky = pipeline("sky", false);
        let ground = pipeline("ground", true);
        let shadow = pipeline("shadow", false);
        let fall = pipeline("fall", true);

        let frame_buffers = [(); 3].map(|()| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("frame"),
                size: size_of::<FrameData>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let [near_group, shadow_group] = [0, 2].map(|i| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shadow"),
                layout: &shadow_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: frame_buffers[i].as_entire_binding() }],
            })
        });
        let empty = |size: u32, format, usage| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            texture.create_view(&Default::default())
        };
        let shadow_map = empty(SHADOW_SIZE, DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let empty_picture = empty(1, COLOR, wgpu::TextureUsages::empty());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mirror_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mirror"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("texture"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let white = [Image { width: 1, height: 1, rgba: vec![255; 4] }];
        let white = upload(device, queue, &white);
        let alignment = device.limits().min_uniform_buffer_offset_alignment as usize;
        Self {
            device: device.clone(),
            queue: queue.clone(),
            opaque,
            transparent,
            lines,
            wire,
            draw_layout,
            texture_layout,
            sampler,
            sky,
            ground,
            shadow,
            fall,
            frame_layout,
            frame_buffers,
            shadow_map,
            shadow_group,
            near_group,
            shadow_sampler,
            mirror_sampler,
            empty_picture,
            draw_buffer: None,
            draw_stride: size_of::<DrawData>().next_multiple_of(alignment),
            geometry: HashMap::new(),
            textures: HashMap::new(),
            white,
            groups: HashMap::new(),
            target: None,
            others: Vec::new(),
            pane: 0,
        }
    }

    /// Uploads a new scene and drops the previous one.
    pub fn set_scene(&mut self, loaded: &Loaded) {
        self.geometry.clear();
        self.textures.clear();
        self.groups.clear();
        for (m, model) in loaded.scene.models.iter().enumerate() {
            for (i, mesh) in model.model.meshes.iter().enumerate().filter(|(_, m)| !m.indices.is_empty()) {
                let uvs = mesh.uvs.first().filter(|uv| uv.len() == mesh.positions.len());
                let damaged = mesh.damaged.as_ref().filter(|_| loaded.damaged);
                let (positions, normals) = damaged.map_or((&mesh.positions, &mesh.normals), |d| (&d.0, &d.1));
                let vertices: Vec<Vertex> = (0..positions.len())
                    .map(|v| Vertex {
                        position: positions[v].to_array(),
                        normal: normals[v].to_array(),
                        uv: uvs.map_or([0.0; 2], |uv| uv[v].to_array()),
                        atlas: mesh.uvs.get(2).and_then(|uv| uv.get(v)).map_or([0.0; 2], |p| p.to_array()),
                    })
                    .collect();
                let buffer = |contents: &[u8], usage| {
                    self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage })
                };
                let geometry = Geometry {
                    vertices: buffer(cast_slice(&vertices), wgpu::BufferUsages::VERTEX),
                    indices: buffer(cast_slice(&mesh.indices), wgpu::BufferUsages::INDEX),
                    count: mesh.indices.len() as u32 / 3 * 3,
                    edges: None,
                    has_uv: uvs.is_some(),
                };
                self.geometry.insert((m, i), geometry);
            }
        }
        for path in loaded.textures.keys() {
            self.set_texture(loaded, path);
        }
    }

    /// Uploads a picture that has changed.
    pub fn set_texture(&mut self, loaded: &Loaded, path: &str) {
        if let Some(levels) = loaded.textures.get(path) {
            let texture = upload(&self.device, &self.queue, levels);
            self.textures.insert(path.to_owned(), texture);
            self.groups.retain(|names, _| !names.iter().flatten().any(|n| n == path));
        }
    }

    /// Prepares the wireframe view of the loaded scene.
    pub fn build_edges(&mut self, loaded: &Loaded) {
        for (&(model, mesh), geometry) in self.geometry.iter_mut().filter(|(_, g)| g.edges.is_none()) {
            let mesh = &loaded.scene.models[model].model.meshes[mesh];
            let mut edges: Vec<[u32; 2]> = mesh
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]])
                .map(|[a, b]| [a.min(b), a.max(b)])
                .collect();
            edges.sort_unstable();
            edges.dedup();
            let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: cast_slice(&edges),
                usage: wgpu::BufferUsages::INDEX,
            });
            geometry.edges = Some((buffer, edges.len() as u32 * 2));
        }
    }

    pub fn draw(&mut self, camera: &Camera, size: [u32; 2], mut draws: Vec<Draw>, scenery: Scenery) {
        let limit = self.device.limits().max_texture_dimension_2d;
        let size = size.map(|s| s.clamp(1, limit));
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            self.target = Some(self.create_target(size));
        }
        let eye = camera.eye();
        // Opaque first, then glass from back to front.
        draws.retain(|d| self.geometry.contains_key(&d.geometry));
        let depth = |d: &Draw| if d.transparent { -eye.distance_squared(d.center) } else { f32::NEG_INFINITY };
        draws.sort_by(|a, b| (a.transparent, depth(a)).partial_cmp(&(b.transparent, depth(b))).unwrap_or(std::cmp::Ordering::Equal));

        let aspect = size[0] as f32 / size[1] as f32;
        let main = camera.view_projection(aspect);
        let light = Vec3::from_slice(&scenery.light).normalize_or(Vec3::NEG_Y);
        let sun = {
            let radius = scenery.radius.max(0.05) * 1.05;
            let up = if light.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
            let from = scenery.middle - light * radius * 2.0;
            Mat4::orthographic_lh(-radius, radius, -radius, radius, 0.0, radius * 4.0) * Mat4::look_at_lh(from, scenery.middle, up)
        };
        let studio = scenery.studio;
        let ground = studio.map_or(0.0, |s| s.ground_height);
        let with = |c: [f32; 3], w: f32| [c[0], c[1], c[2], w];
        let color = |pick: fn(&Studio) -> [f32; 3]| studio.as_ref().map_or([0.5; 3], pick);
        let number = |pick: fn(&Studio) -> f32| studio.as_ref().map_or(0.0, pick);
        let reflect = number(|s| if s.show_ground { s.reflection.max(s.weather[1]) } else { 0.0 }) > 0.0 && eye.y > ground;
        let shading = match scenery.shading {
            Shading::Solid => 0.0,
            Shading::Rendered => 1.0,
            Shading::Normals => 2.0,
            Shading::Checker => 3.0,
        };
        // Rain and snow fall in a box around the model.
        let cloud = (scenery.radius * 3.0).max(camera.distance * 1.6).clamp(1.0, 24.0);
        let frame = |view: Mat4, eye: Vec3, mirrored: bool| FrameData {
            view_projection: view.to_cols_array(),
            inverse: view.inverse().to_cols_array(),
            shadow: sun.to_cols_array(),
            eye: eye.extend(1.0).to_array(),
            light: scenery.light,
            sky: with(color(|s| s.sky), if mirrored { 0.0 } else { number(|s| s.contact) }),
            horizon: with(color(|s| s.horizon), 1.0),
            ground: with(color(|s| s.ground), ground),
            sun: with(color(|s| s.sun), number(|s| s.sun_strength)),
            post: studio.map_or([1.0, 1.0, 1.0, 0.0], |s| s.post),
            extra: [
                if reflect { number(|s| s.reflection) } else { 0.0 },
                shading,
                f32::from(u8::from(mirrored)),
                camera.reach() * 0.9,
            ],
            size: [size[0] as f32, size[1] as f32, number(|s| s.shadow), number(|s| s.lamps)],
            grid: studio.map_or([0.0; 4], |s| s.grid),
            weather: studio.map_or([0.0; 4], |s| s.weather),
            cloud: [scenery.middle.x, f32::from(u8::from(studio.is_some_and(|s| s.landscape))), scenery.middle.z, cloud],
            glow: [
                scenery.lamps.len().min(MAX_LAMPS) as f32,
                f32::from(u8::from(scenery.cut)),
                scenery.middle.x,
                number(|s| s.snow),
            ],
            lights: std::array::from_fn(|i| scenery.lamps.get(i).copied().unwrap_or_default()),
        };
        let flip = Mat4::from_translation(Vec3::Y * 2.0 * ground) * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
        let frames = [
            frame(main, eye, false),
            frame(main * flip, flip.transform_point3(eye), true),
            frame(sun, eye, false),
        ];
        for (buffer, data) in self.frame_buffers.iter().zip(&frames) {
            self.queue.write_buffer(buffer, 0, bytemuck::bytes_of(data));
        }
        self.write_draw_data(&draws);
        let lines = (!scenery.lines.is_empty()).then(|| {
            let contents = cast_slice(&scenery.lines);
            let usage = wgpu::BufferUsages::VERTEX;
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage })
        });
        let [r, g, b] = scenery.background.map(|c| c as f64 / 255.0);
        let first_glass = draws.partition_point(|d| !d.transparent);

        let target = self.target.as_ref().expect("created above");
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let depth = |view| {
            Some(wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            })
        };
        let depths = [(number(|s| s.shadow), &self.shadow_map, &self.shadow_group, false), (number(|s| s.contact), &target.near, &self.near_group, true)];
        for (_, picture, frame, near) in depths.into_iter().filter(|d| d.0 > 0.0) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                depth_stencil_attachment: depth(picture),
                ..Default::default()
            });
            pass.set_bind_group(0, frame, &[]);
            if let Some((_, group)) = &self.draw_buffer {
                pass.set_pipeline(&self.shadow);
                // Seen up close, a sheet with holes would shade its own holes.
                let solid = |d: &Draw| !near || !(d.cut_out || d.maps.alpha.is_some());
                for (i, draw) in draws[..first_glass].iter().enumerate().filter(|(_, d)| solid(d)) {
                    let geometry = &self.geometry[&draw.geometry];
                    pass.set_bind_group(1, group, &[(i * self.draw_stride) as u32]);
                    pass.set_vertex_buffer(0, geometry.vertices.slice(..));
                    pass.set_index_buffer(geometry.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..geometry.count, 0, 0..1);
                }
            }
        }
        let mut pictures = vec![(&target.color, &target.result_view, &target.depth, false)];
        if reflect {
            pictures.insert(0, (&target.mirror_color, &target.mirror, &target.mirror_depth, true));
        }
        for (view, resolve, depth_view, mirrored) in pictures {
            let clear = if mirrored { wgpu::Color::TRANSPARENT } else { wgpu::Color { r, g, b, a: 1.0 } };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: Some(resolve),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: depth(depth_view),
                ..Default::default()
            });
            pass.set_bind_group(0, &target.groups[usize::from(mirrored)], &[]);
            if studio.is_some() {
                pass.set_pipeline(&self.sky);
                pass.draw(0..3, 0..1);
            }
            self.draw_range(&mut pass, &self.opaque, scenery.wireframe, &draws, 0..first_glass);
            if !mirrored {
                if studio.is_some_and(|s| s.show_ground) {
                    pass.set_pipeline(&self.ground);
                    pass.draw(0..6, 0..1);
                }
                if let Some(buffer) = &lines {
                    pass.set_pipeline(&self.lines);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..scenery.lines.len() as u32, 0..1);
                }
            }
            self.draw_range(&mut pass, &self.transparent, scenery.wireframe, &draws, first_glass..draws.len());
            let falling = studio.map_or(0.0, |s| s.weather[1].max(s.weather[2]));
            if falling > 0.0 && !mirrored {
                pass.set_bind_group(0, &target.groups[0], &[]);
                pass.set_pipeline(&self.fall);
                pass.draw(0..6, 0..(falling * 14_000.0) as u32);
            }
        }
        self.queue.submit([encoder.finish()]);
    }

    fn draw_range(
        &self,
        pass: &mut wgpu::RenderPass,
        pipeline: &wgpu::RenderPipeline,
        wireframe: bool,
        draws: &[Draw],
        range: std::ops::Range<usize>,
    ) {
        let Some((_, group)) = &self.draw_buffer else { return };
        pass.set_pipeline(if wireframe { &self.wire } else { pipeline });
        for i in range {
            let draw = &draws[i];
            let geometry = &self.geometry[&draw.geometry];
            pass.set_bind_group(1, group, &[(i * self.draw_stride) as u32]);
            pass.set_bind_group(2, &self.groups[&self.names(draw)], &[]);
            pass.set_vertex_buffer(0, geometry.vertices.slice(..));
            let (indices, count) = match &geometry.edges {
                Some((edges, count)) if wireframe => (edges, *count),
                _ => (&geometry.indices, geometry.count),
            };
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..count, 0, 0..1);
        }
    }

    /// The textures of a surface that are really there
    fn names(&self, draw: &Draw) -> [Option<String>; 6] {
        let there = |name: Option<&String>| name.map(|n| n.to_lowercase()).filter(|n| self.textures.contains_key(n));
        let [normal, surface, alpha, emissive] = draw.maps.textures().map(there);
        [there(draw.texture.as_ref()), normal, surface, alpha, emissive, there(draw.shade.as_ref())]
    }

    fn write_draw_data(&mut self, draws: &[Draw]) {
        if draws.is_empty() {
            return;
        }
        let mut data = vec![0u8; draws.len() * self.draw_stride];
        for (draw, slot) in draws.iter().zip(data.chunks_mut(self.draw_stride)) {
            let names = self.names(draw);
            let there = |i: usize| if names[i].is_some() && self.geometry[&draw.geometry].has_uv { 1.0 } else { 0.0 };
            let maps = [there(1), there(2), there(3), there(4)];
            // What brings its own textures needs no drawn structure.
            let own = match draw.finish {
                Finish::Carbon | Finish::Forged | Finish::Leather | Finish::Fabric | Finish::Brushed | Finish::Rotor | Finish::Machined => maps[0] > 0.0,
                Finish::Tire => names[0].is_some(),
                Finish::Screw => maps[2] > 0.0,
                _ => false,
            };
            if !self.groups.contains_key(&names) {
                let views = [0, 1, 2, 3, 4, 5].map(|i| names[i].as_ref().and_then(|n| self.textures.get(n)).unwrap_or(&self.white));
                let group = texture_group(&self.device, &self.texture_layout, &self.sampler, views);
                self.groups.insert(names.clone(), group);
            }
            let textured = self.geometry[&draw.geometry].has_uv
                && draw.texture.as_ref().is_some_and(|t| self.textures.contains_key(t));
            let cut = if draw.cut_out || draw.texture.as_ref().is_some_and(|t| t.starts_with(crate::stage::DECAL)) { 2.0 } else { 1.0 };
            let flag = |on: bool| if on { 1.0 } else { 0.0 };
            let values = DrawData {
                world: draw.transform.to_cols_array(),
                normal: Mat4::from_mat3(normal_matrix(draw.transform)).to_cols_array(),
                color: if textured { [draw.tint[0], draw.tint[1], draw.tint[2], draw.color[3]] } else { draw.color },
                surface: [draw.specular[0], draw.specular[1], if textured { cut } else { 0.0 }, flag(draw.selected)],
                finish: [
                    match draw.finish {
                        Finish::Screw | Finish::Machined if own => Finish::Metal as u8 as f32,
                        _ if own => 0.0,
                        finish => finish as u8 as f32,
                    },
                    draw.radii[0],
                    draw.radii[1],
                    if draw.finish == Finish::Rotor { f32::from(draw.disc) } else { draw.maps.roughness.map_or(-1.0, |r| (r + draw.maps.roughness_shift).clamp(0.0, 1.0)) },
                ],
                detail: [draw.maps.tiling[0], draw.maps.tiling[1], draw.maps.normal_strength, draw.maps.roughness_shift],
                maps,
                baked: [there(5), 0.0, 0.0, 0.0],
            };
            slot[..size_of::<DrawData>()].copy_from_slice(bytemuck::bytes_of(&values));
        }
        if self.draw_buffer.as_ref().is_none_or(|(b, _)| b.size() < data.len() as u64) {
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("draws"),
                size: (data.len() as u64).next_power_of_two(),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("draws"),
                layout: &self.draw_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &buffer,
                        offset: 0,
                        size: NonZeroU64::new(size_of::<DrawData>() as u64),
                    }),
                }],
            });
            self.draw_buffer = Some((buffer, group));
        }
        if let Some((buffer, _)) = &self.draw_buffer {
            self.queue.write_buffer(buffer, 0, &data);
        }
    }

    fn create_target(&self, size: [u32; 2]) -> Target {
        let half = size.map(|s| (s / 2).max(1));
        let texture = |[width, height]: [u32; 2], format, samples, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("view"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let view = |size, format, samples, usage| texture(size, format, samples, usage).create_view(&Default::default());
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let readable = attachment | wgpu::TextureUsages::TEXTURE_BINDING;
        let result = texture(size, COLOR, 1, readable | wgpu::TextureUsages::COPY_SRC);
        let mirror = view(half, COLOR, 1, readable);
        let near = view(size, DEPTH, 1, readable);
        let no_depth = view([1, 1], DEPTH, 1, readable);
        let group = |buffer: usize, picture: &wgpu::TextureView, near: &wgpu::TextureView| {
            let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("frame"),
                layout: &self.frame_layout,
                entries: &[
                    entry(0, self.frame_buffers[buffer].as_entire_binding()),
                    entry(1, wgpu::BindingResource::TextureView(&self.shadow_map)),
                    entry(2, wgpu::BindingResource::Sampler(&self.shadow_sampler)),
                    entry(3, wgpu::BindingResource::TextureView(picture)),
                    entry(4, wgpu::BindingResource::Sampler(&self.mirror_sampler)),
                    entry(5, wgpu::BindingResource::TextureView(near)),
                ],
            })
        };
        Target {
            size,
            groups: [group(0, &mirror, &near), group(1, &self.empty_picture, &no_depth)],
            near,
            result_view: result.create_view(&Default::default()),
            result,
            color: view(size, COLOR, SAMPLES, attachment),
            depth: view(size, DEPTH, SAMPLES, attachment),
            mirror,
            mirror_color: view(half, COLOR, SAMPLES, attachment),
            mirror_depth: view(half, DEPTH, SAMPLES, attachment),
        }
    }

    /// Chooses the picture that is drawn and read next, so several views of a scene can be on screen.
    pub fn pane(&mut self, pane: usize) {
        self.others.resize_with(self.others.len().max(pane + 1).max(self.pane + 1), || None);
        self.others[self.pane] = self.target.take();
        self.target = self.others[pane].take();
        self.pane = pane;
    }

    pub fn size(&self) -> Option<[u32; 2]> {
        self.target.as_ref().map(|t| t.size)
    }

    pub fn result(&self) -> Option<&wgpu::TextureView> {
        self.target.as_ref().map(|t| &t.result_view)
    }

    /// Reads the last picture back from the graphics card.
    pub fn read_image(&self) -> Result<Image, String> {
        let target = self.target.as_ref().ok_or("Nothing has been drawn yet")?;
        read_texture(&self.device, &self.queue, &target.result)
    }
}

pub fn read_texture(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Result<Image, String> {
    let (width, height) = (texture.width(), texture.height());
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("picture"),
        size: row as u64 * height as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
    receiver.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let mapped = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
    let rgba = mapped.chunks(row as usize).flat_map(|r| &r[..width as usize * 4]).copied().collect();
    Ok(Image { width, height, rgba })
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, levels: &[Image]) -> wgpu::TextureView {
    let data: Vec<u8> = levels.iter().flat_map(|l| &l.rgba).copied().collect();
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: levels[0].width, height: levels[0].height, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &data,
    );
    texture.create_view(&Default::default())
}

/// Color, relief, roughness with metal and occlusion, holes, and glow
fn texture_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, views: [&wgpu::TextureView; 6]) -> wgpu::BindGroup {
    let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let picture = |view| wgpu::BindingResource::TextureView(view);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            entry(0, picture(views[0])),
            entry(1, wgpu::BindingResource::Sampler(sampler)),
            entry(2, picture(views[1])),
            entry(3, picture(views[2])),
            entry(4, picture(views[3])),
            entry(5, picture(views[4])),
            entry(6, picture(views[5])),
        ],
    })
}

/// Graphics device without a window, for picture output.
pub fn headless_device() -> Result<(wgpu::Device, wgpu::Queue), String> {
    headless().map(|(.., device, queue)| (device, queue))
}

pub fn headless() -> Result<(wgpu::Instance, wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = block_on(instance.request_adapter(&Default::default()))
        .map_err(|e| format!("No graphics device found: {e}"))?;
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .map_err(|e| format!("The graphics device cannot be used: {e}"))?;
    Ok((instance, adapter, device, queue))
}

/// These futures finish on their own thread or at once, so simple waiting is enough.
fn block_on<T>(future: impl Future<Output = T>) -> T {
    struct Wake(std::thread::Thread);
    impl std::task::Wake for Wake {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::sync::Arc::new(Wake(std::thread::current())).into();
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut std::task::Context::from_waker(&waker)) {
            std::task::Poll::Ready(value) => return value,
            std::task::Poll::Pending => std::thread::park_timeout(std::time::Duration::from_millis(50)),
        }
    }
}
