use super::Scene;
use super::galaxy::{Dot, Galaxy, Link};
use super::strand::POINTS;
use crate::ui::Ui;
use crate::ui::render::UiRenderer;
use glam::Vec2;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;
use winit::window::Window;

const FIRST_STRANDS: usize = 64;
const FIRST_NOTES: usize = 256;
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const BLOOM_LEVELS: u32 = 6;
const SMALL: (u32, u32) = (8, 8);
pub const REPAINT: Duration = Duration::from_secs(1);
const SETTLE: Duration = Duration::from_millis(150);
const BLOOM_HEIGHT: u32 = 1200;
const ADD: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    viewport: [f32; 4],
    cursor: [f32; 4],
    misc: [f32; 4],
    fade: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct StrandGpu {
    color: [f32; 4],
    params: [f32; 4],
    alert: [f32; 4],
    normal: [f32; 4],
    fork: [f32; 4],
}

struct Targets {
    hdr: wgpu::TextureView,
    mips: Vec<wgpu::TextureView>,
    down: Vec<wgpu::BindGroup>,
    up: Vec<wgpu::BindGroup>,
    composite: wgpu::BindGroup,
}

struct Notes {
    dots: wgpu::Buffer,
    links: wgpu::Buffer,
    dot_bg: wgpu::BindGroup,
    link_bg: wgpu::BindGroup,
    room: usize,
    stamp: Option<u64>,
}

pub struct Popup {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    ui: UiRenderer,
}

pub struct Renderer {
    pub adapter: String,
    lost: Arc<AtomicBool>,
    born: Instant,
    missed: u32,
    instance: wgpu::Instance,
    surface: Option<wgpu::Surface<'static>>,
    film: Option<(wgpu::Texture, wgpu::Buffer)>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    globals: wgpu::Buffer,
    points: wgpu::Buffer,
    strands: wgpu::Buffer,
    capacity: usize,
    star_pipe: wgpu::RenderPipeline,
    nucleus_pipe: wgpu::RenderPipeline,
    strand_pipe: wgpu::RenderPipeline,
    star_bg: wgpu::BindGroup,
    nucleus_bg: wgpu::BindGroup,
    strand_bg: wgpu::BindGroup,
    note_pipe: wgpu::RenderPipeline,
    link_pipe: wgpu::RenderPipeline,
    notes: Option<Notes>,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    post_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    targets: Targets,
    scratch_points: Vec<[f32; 4]>,
    held: Vec<(u32, u32)>,
    scratch_strands: Vec<StrandGpu>,
    ui: UiRenderer,
    backed: (u32, u32),
    shown: Option<(u64, Instant)>,
    same: u32,
    changed: Instant,
}

pub fn pipeline(
    device: &wgpu::Device,
    layout: Option<&wgpu::PipelineLayout>,
    module: &wgpu::ShaderModule,
    vs: &str,
    fs: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    pipeline_of(wgpu::PrimitiveTopology::TriangleList, device, layout, module, vs, fs, format, blend)
}

#[allow(clippy::too_many_arguments)]
fn pipeline_of(
    topology: wgpu::PrimitiveTopology,
    device: &wgpu::Device,
    layout: Option<&wgpu::PipelineLayout>,
    module: &wgpu::ShaderModule,
    vs: &str,
    fs: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs),
        layout,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState { topology, ..Default::default() },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Filaments drawn per strand: a crowded scene reads the same with fewer, and they are most of what the GPU draws.
fn filaments(strands: usize) -> u32 {
    match strands {
        0..=150 => 7,
        151..=300 => 5,
        _ => 3,
    }
}

/// Pieces drawn between two simulated points: one from the home distance out, more as the camera comes closer and a bend covers more pixels.
fn pieces(home_ratio: f32) -> u32 {
    if home_ratio >= 1.0 { 1 } else { ((1.5 / home_ratio).ceil() as u32).clamp(2, 6) }
}

fn crowd(strands: usize) -> f32 {
    const FULL: f32 = 20.0;
    const MORE: f32 = 10.0;
    let n = strands as f32;
    if n <= FULL { 1.0 } else { (FULL + MORE * (1.0 - (-(n - FULL) / MORE).exp())) / n }
}

fn bind_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, entries: &[wgpu::BindingResource]) -> wgpu::BindGroup {
    let entries: Vec<_> = entries
        .iter()
        .enumerate()
        .map(|(i, r)| wgpu::BindGroupEntry { binding: i as u32, resource: r.clone() })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

fn pass<'e>(enc: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'e> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

impl Targets {
    fn backdrop(&self) -> &wgpu::TextureView {
        &self.mips[3.min(self.mips.len() - 1)]
    }
}

pub const FILM: (u32, u32) = (1280, 720);

struct Gpu {
    instance: wgpu::Instance,
    surface: Option<wgpu::Surface<'static>>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
}

impl Gpu {
    async fn open(window: Option<&Arc<Window>>, backends: Option<wgpu::Backends>) -> Result<Self, String> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        desc.backends = backends.unwrap_or(desc.backends);
        let instance = wgpu::Instance::new(desc);
        let surface = window.map(|w| instance.create_surface(w.clone())).transpose().map_err(|e| e.to_string())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower),
                compatible_surface: surface.as_ref(),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| e.to_string())?;
        let widest = adapter.limits().max_texture_dimension_2d;
        let required_limits = wgpu::Limits { max_non_sampler_bindings: 16_384, max_texture_dimension_2d: widest, ..Default::default() };
        let memory_hints = wgpu::MemoryHints::Manual { suballocated_device_memory_block_size: 4 << 20..8 << 20 };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor { required_limits, memory_hints, ..Default::default() })
            .await
            .map_err(|e| e.to_string())?;
        let config = match surface.as_ref().zip(window) {
            Some((surface, window)) => {
                let size = window.inner_size();
                surface.get_default_config(&adapter, size.width.clamp(1, widest), size.height.clamp(1, widest)).ok_or("the window cannot be drawn on")?
            }
            None => wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: wgpu::TextureFormat::Bgra8UnormSrgb,
                color_space: Default::default(),
                width: FILM.0,
                height: FILM.1,
                present_mode: wgpu::PresentMode::AutoVsync,
                desired_maximum_frame_latency: 1,
                alpha_mode: wgpu::CompositeAlphaMode::Auto,
                view_formats: Vec::new(),
            },
        };
        Ok(Gpu { instance, surface, adapter, device, queue, config })
    }
}

impl Renderer {
    pub async fn new(window: Arc<Window>, scene: &Scene) -> Result<Self, String> {
        Self::make(Some(&window), scene).await
    }

    pub async fn offscreen(scene: &Scene) -> Result<Self, String> {
        let mut r = Self::make(None, scene).await?;
        let (width, height) = FILM;
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        let film = r.device.create_texture(&wgpu::TextureDescriptor { label: Some("film"), size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: r.config.format, usage, view_formats: &[] });
        let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
        let back = r.device.create_buffer(&wgpu::BufferDescriptor { label: Some("film back"), size: u64::from(width * height * 4), usage, mapped_at_creation: false });
        r.film = Some((film, back));
        Ok(r)
    }

    pub fn shot(&mut self, scene: &Scene, ui: &mut Ui) -> Result<Vec<u8>, String> {
        self.shown = None;
        self.render(scene, &Galaxy::default(), ui, 1.0, (Vec2::ZERO, 0.0), true, false);
        let (film, back) = self.film.as_ref().ok_or("nothing to draw on")?;
        let mut enc = self.device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(FILM.0 * 4), rows_per_image: None };
        enc.copy_texture_to_buffer(film.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: back, layout }, film.size());
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        back.slice(..).map_async(wgpu::MapMode::Read, move |r| _ = tx.send(r));
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let pixels = back.slice(..).get_mapped_range().map_err(|e| e.to_string())?.to_vec();
        back.unmap();
        Ok(pixels)
    }

    async fn make(window: Option<&Arc<Window>>, scene: &Scene) -> Result<Self, String> {
        let first = if cfg!(windows) && std::env::var_os("WGPU_BACKEND").is_none() { Some(wgpu::Backends::DX12) } else { None };
        let gpu = match Gpu::open(window, first).await {
            Err(_) if first.is_some() => Gpu::open(window, None).await?,
            gpu => gpu?,
        };
        let Gpu { instance, surface, adapter, device, queue, mut config } = gpu;
        let info = adapter.get_info();
        eprintln!("adapter {} ({:?}, {:?})", info.name, info.backend, info.device_type);
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Relaxed));
        if let Some(surface) = &surface {
            let caps = surface.get_capabilities(&adapter);
            config.format = caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(caps.formats[0]);
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        surface.iter().for_each(|s| s.configure(&device, &config));

        let scene_mod = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));
        let post_mod = device.create_shader_module(wgpu::include_wgsl!("post.wgsl"));

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let stars = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stars"),
            contents: bytemuck::cast_slice(&scene.stars),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post"),
            bind_group_layouts: &[Some(&post_bgl)],
            immediate_size: 0,
        });
        let (dev, scene_mod, post_mod, layout, format) = (&device, &scene_mod, &post_mod, Some(&post_layout), config.format);
        let scene_pipe = |vs, fs| pipeline(dev, None, scene_mod, vs, fs, HDR, Some(ADD));
        let (star_pipe, nucleus_pipe, strand_pipe, note_pipe, link_pipe, down_first, down, up, composite, mut ui) = std::thread::scope(|s| {
            let star = s.spawn(move || scene_pipe("vs_star", "fs_star"));
            let nucleus = s.spawn(move || scene_pipe("vs_nucleus", "fs_nucleus"));
            let strand = s.spawn(move || pipeline_of(wgpu::PrimitiveTopology::TriangleStrip, dev, None, scene_mod, "vs_strand", "fs_strand", HDR, Some(ADD)));
            let note = s.spawn(move || scene_pipe("vs_note", "fs_note"));
            let link = s.spawn(move || scene_pipe("vs_link", "fs_link"));
            let down_first = s.spawn(move || pipeline(dev, layout, post_mod, "vs_full", "fs_down_first", HDR, None));
            let down = s.spawn(move || pipeline(dev, layout, post_mod, "vs_full", "fs_down", HDR, None));
            let up = s.spawn(move || pipeline(dev, layout, post_mod, "vs_full", "fs_up", HDR, Some(ADD)));
            let composite = s.spawn(move || pipeline(dev, None, post_mod, "vs_full", "fs_composite", format, None));
            let ui = UiRenderer::new(dev, &queue, format);
            let made = |h: std::thread::ScopedJoinHandle<wgpu::RenderPipeline>| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
            (made(star), made(nucleus), made(strand), made(note), made(link), made(down_first), made(down), made(up), made(composite), ui)
        });
        let g = globals.as_entire_binding();
        let star_bg = bind_group(&device, &star_pipe.get_bind_group_layout(0), &[g.clone(), stars.as_entire_binding()]);
        let nucleus_bg = bind_group(&device, &nucleus_pipe.get_bind_group_layout(0), &[g.clone()]);
        let (points, strands, strand_bg) = Self::strand_buffers(&device, &globals, &strand_pipe, FIRST_STRANDS);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let targets = Self::targets(&device, &wgpu::SurfaceConfiguration { width: SMALL.0, height: SMALL.1, ..config.clone() }, &post_bgl, &composite, &sampler);
        ui.set_backdrop(&device, targets.backdrop(), &targets.hdr);
        Ok(Renderer {
            lost,
            born: Instant::now(),
            missed: 0,
            adapter: format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type),
            instance,
            surface,
            film: None,
            device,
            queue,
            config,
            globals,
            points,
            strands,
            capacity: FIRST_STRANDS,
            star_pipe,
            nucleus_pipe,
            strand_pipe,
            star_bg,
            nucleus_bg,
            strand_bg,
            note_pipe,
            link_pipe,
            notes: None,
            down_first,
            down,
            up,
            composite,
            post_bgl,
            sampler,
            targets,
            scratch_points: Vec::new(),
            held: Vec::new(),
            scratch_strands: Vec::new(),
            ui,
            backed: SMALL,
            shown: None,
            same: 0,
            changed: Instant::now(),
        })
    }

    fn strand_buffers(device: &wgpu::Device, globals: &wgpu::Buffer, pipe: &wgpu::RenderPipeline, capacity: usize) -> (wgpu::Buffer, wgpu::Buffer, wgpu::BindGroup) {
        let storage = |label, bytes: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let points = storage("points", capacity * POINTS * 16);
        let strands = storage("strands", capacity * size_of::<StrandGpu>());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: points.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: strands.as_entire_binding() },
            ],
        });
        (points, strands, bind)
    }

    fn note_buffers(&self, room: usize) -> Notes {
        let storage = |label, bytes: usize| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let (dots, links) = (storage("notes", room * size_of::<Dot>()), storage("links", room * size_of::<Link>()));
        let bind = |pipe: &wgpu::RenderPipeline, binding: u32, buffer: &wgpu::Buffer| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                    wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() },
                ],
            })
        };
        let (dot_bg, link_bg) = (bind(&self.note_pipe, 4, &dots), bind(&self.link_pipe, 5, &links));
        Notes { dots, links, dot_bg, link_bg, room, stamp: None }
    }

    fn write_notes(&mut self, g: &Galaxy) {
        if g.shown <= 0.0 || g.dots.is_empty() {
            self.notes = None;
            return;
        }
        let need = g.dots.len().max(g.links.len());
        if self.notes.as_ref().is_none_or(|n| n.room < need) {
            self.notes = Some(self.note_buffers(need.next_power_of_two().max(FIRST_NOTES)));
        }
        if let Some(n) = self.notes.as_mut().filter(|n| n.stamp != Some(g.stamp)) {
            n.stamp = Some(g.stamp);
            self.queue.write_buffer(&n.dots, 0, bytemuck::cast_slice(&g.dots));
            if !g.links.is_empty() {
                self.queue.write_buffer(&n.links, 0, bytemuck::cast_slice(&g.links));
            }
        }
    }

    fn targets(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
        post_bgl: &wgpu::BindGroupLayout,
        composite: &wgpu::RenderPipeline,
        sampler: &wgpu::Sampler,
    ) -> Targets {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let texture = |label, w: u32, h: u32, mips: u32| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR,
                usage,
                view_formats: &[],
            })
        };
        let hdr = texture("hdr", config.width, config.height, 1).create_view(&Default::default());
        let (bw, bh) = ((config.width / 2).max(1), (config.height / 2).max(1));
        let shorter = (BLOOM_HEIGHT / config.height.max(1)).checked_ilog2().unwrap_or(0);
        let levels = BLOOM_LEVELS.saturating_sub(shorter).max(2).min(32 - bw.min(bh).leading_zeros());
        let bloom = texture("bloom", bw, bh, levels);
        let mips: Vec<_> = (0..levels)
            .map(|m| {
                bloom.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: m,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let s = wgpu::BindingResource::Sampler(sampler);
        let tex = |v| wgpu::BindingResource::TextureView(v);
        let down = (0..levels as usize)
            .map(|m| {
                let src = if m == 0 { &hdr } else { &mips[m - 1] };
                bind_group(device, post_bgl, &[tex(src), s.clone()])
            })
            .collect();
        let up = (1..levels as usize).map(|m| bind_group(device, post_bgl, &[tex(&mips[m]), s.clone()])).collect();
        let composite = bind_group(device, &composite.get_bind_group_layout(0), &[tex(&hdr), s.clone(), tex(&mips[0])]);
        Targets { hdr, mips, down, up, composite }
    }

    /// Whether the graphics driver was reset or replaced, which leaves this renderer drawing nothing.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed) || (self.missed >= 5 && self.born.elapsed() >= Duration::from_secs(5))
    }

    pub fn lose(&self) {
        self.device.destroy();
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let widest = self.device.limits().max_texture_dimension_2d;
        let (width, height) = (width.min(widest), height.min(widest));
        if width == 0 || height == 0 || (width, height) == (self.config.width, self.config.height) {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.iter().for_each(|s| s.configure(&self.device, &self.config));
        self.shown = None;
    }

    pub fn calm(&self) -> bool {
        self.same > 1 && self.changed.elapsed() >= SETTLE
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(self.config.width as f32, self.config.height as f32)
    }

    pub fn popup(&self, window: Arc<Window>) -> Option<Popup> {
        let size = window.inner_size();
        let surface = self.instance.create_surface(window).ok()?;
        let config = wgpu::SurfaceConfiguration { width: size.width.max(1), height: size.height.max(1), ..self.config.clone() };
        surface.configure(&self.device, &config);
        let mut ui = UiRenderer::new(&self.device, &self.queue, config.format);
        let black = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("popup backdrop"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let black = black.create_view(&Default::default());
        ui.set_backdrop(&self.device, &black, &black);
        Some(Popup { surface, config, ui })
    }

    pub fn render_popup(&mut self, p: &mut Popup, ui: &mut Ui, (width, height): (u32, u32)) {
        if (width, height) != (p.config.width, p.config.height) && width > 0 && height > 0 {
            (p.config.width, p.config.height) = (width, height);
            p.surface.configure(&self.device, &p.config);
        }
        let frame = match p.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => return p.surface.configure(&self.device, &p.config),
            _ => return,
        };
        let words = ui.signature().1;
        p.ui.prepare(&self.device, &self.queue, ui, Vec2::new(p.config.width as f32, p.config.height as f32), words);
        let out = frame.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        p.ui.draw(&mut pass(&mut enc, &out, wgpu::LoadOp::Clear(wgpu::Color::BLACK)));
        self.queue.submit([enc.finish()]);
        self.queue.present(frame);
    }

    fn acquire(&mut self) -> (Duration, Option<wgpu::SurfaceTexture>) {
        let wait = Instant::now();
        let Some(surface) = &self.surface else { return (Duration::ZERO, None) };
        let got = surface.get_current_texture();
        self.missed = match got {
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Validation => self.missed + 1,
            _ => 0,
        };
        if self.missed > 0 {
            // only a poll reports that the device itself is gone
            _ = self.device.poll(wgpu::PollType::Poll);
        }
        let frame = match got {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surface.configure(&self.device, &self.config);
                None
            }
            _ => None,
        };
        (wait.elapsed(), frame)
    }

    fn flat(&mut self, ui: &mut Ui, words: Option<u64>) -> (Duration, bool) {
        let size = self.size();
        let (waited, frame) = self.acquire();
        let Some(frame) = frame else { return (waited, false) };
        match words {
            Some(words) => self.ui.prepare(&self.device, &self.queue, ui, size, words),
            None => self.ui.replay(&self.device, &self.queue, ui),
        }
        let out = frame.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        let [r, g, b] = ui.ground_color().map(f64::from);
        let ground = || wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 });
        self.ui.draw(&mut pass(&mut enc, &out, ground()));
        if ui.snap && words.is_some() {
            if let Some(view) = self.ui.snapshot(&self.device, self.config.format, (self.config.width, self.config.height)) {
                self.ui.draw(&mut pass(&mut enc, &view, ground()));
            }
        }
        self.queue.submit([enc.finish()]);
        self.queue.present(frame);
        (waited, true)
    }

    pub fn replay(&mut self, ui: &mut Ui) -> Duration {
        let (waited, drawn) = self.flat(ui, None);
        if !drawn {
            (self.shown, self.same) = (None, 0);
        }
        waited
    }

    /// Returns the time spent waiting for the swap chain, so callers can report CPU work alone.
    pub fn render(&mut self, scene: &Scene, galaxy: &Galaxy, ui: &mut Ui, scale: f32, lens: (Vec2, f32), show: bool, flat: bool) -> Duration {
        let size = self.size();
        let (look, words) = ui.signature();
        let resting = !flat && galaxy.resting() && scene.camera.settled();
        let look = look.filter(|_| flat || resting).map(|l| if resting { l ^ galaxy.stamp.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ scene.camera.stamp() ^ (scene.shown_stars as u64) << 32 ^ show as u64 } else { l });
        let same = look.is_some() && self.shown.is_some_and(|s| Some(s.0) == look);
        (self.same, self.changed) = if same { (self.same + 1, self.changed) } else { (0, Instant::now()) };
        if same && ui.pulsing().is_none() && self.shown.is_some_and(|s| resting || s.1.elapsed() < REPAINT) {
            return Duration::ZERO;
        }
        self.shown = None;
        let backed = if flat { SMALL } else { (self.config.width, self.config.height) };
        if self.backed != backed {
            self.backed = backed;
            let config = wgpu::SurfaceConfiguration { width: backed.0, height: backed.1, ..self.config.clone() };
            self.targets = Self::targets(&self.device, &config, &self.post_bgl, &self.composite, &self.sampler);
            self.ui.set_backdrop(&self.device, self.targets.backdrop(), &self.targets.hdr);
        }
        if flat {
            let (waited, drawn) = self.flat(ui, Some(words));
            self.shown = look.filter(|_| drawn).map(|l| (l, Instant::now()));
            return waited;
        }
        let vp = scene.camera.view_proj(size.x / size.y);
        let view = scene.camera.view();
        let (right, up) = (view.row(0).truncate(), view.row(1).truncate());
        let pieces = pieces(scene.camera.home_ratio());
        let globals = Globals {
            view_proj: vp.to_cols_array_2d(),
            cam_right: right.extend(crowd(scene.strands.iter().filter(|s| s.fork.is_none()).count())).to_array(),
            cam_up: up.extend((scene.blink && !scene.reduced && galaxy.shown <= 0.0) as u8 as f32).to_array(),
            viewport: [size.x, size.y, scale, scene.time],
            cursor: [lens.0.x, lens.0.y, lens.1, pieces as f32],
            misc: [scene.breath, scene.flare, scene.usage, filaments(scene.strands.len()) as f32],
            fade: [1.0 - galaxy.shown, galaxy.shown, 0.0, 0.0],
        };
        self.write_notes(galaxy);
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let strands = if galaxy.full() { &[] } else { &scene.strands[..] };
        if strands.len() > self.capacity {
            self.capacity = strands.len().next_power_of_two();
            (self.points, self.strands, self.strand_bg) = Self::strand_buffers(&self.device, &self.globals, &self.strand_pipe, self.capacity);
            self.held.clear();
        }
        self.scratch_points.resize(strands.len() * POINTS, [0.0; 4]);
        self.held.resize(strands.len(), (0, 0));
        self.scratch_strands.clear();
        let mut moved: Option<(usize, usize)> = None;
        for (i, s) in strands.iter().enumerate() {
            if self.held[i] != (s.tag, s.moves) {
                self.held[i] = (s.tag, s.moves);
                self.scratch_points[i * POINTS..][..POINTS].iter_mut().zip(&s.pts).for_each(|(to, p)| *to = p.extend(0.0).to_array());
                moved = Some((moved.map_or(i, |m| m.0), i + 1));
            }
            let pulse = s.pulse.unwrap_or(-1.0);
            let intensity = if s.working { 1.0 } else { 0.7 };
            let thin = if s.branch.is_some() { 0.6 } else { 1.0 };
            let blink = if scene.reduced { 1.0 } else { 0.55 + 0.45 * (scene.time * 5.0).sin() };
            self.scratch_strands.push(StrandGpu {
                color: s.color.extend(intensity * s.fade).to_array(),
                params: [pulse, 1.4 * thin, (0.12 + 0.01 * s.length) * thin, s.seed],
                alert: s.alert.map_or([0.0; 4], |a| a.extend(blink).to_array()),
                normal: s.n1.extend(0.0).to_array(),
                fork: s.fork.map_or([-1.0, 0.0, 0.0, 0.0], |(k, t, _)| [k as f32, t, 0.0, 0.0]),
            });
        }
        if let Some((from, to)) = moved {
            self.queue.write_buffer(&self.points, (from * POINTS * 16) as u64, bytemuck::cast_slice(&self.scratch_points[from * POINTS..to * POINTS]));
        }
        if !strands.is_empty() {
            self.queue.write_buffer(&self.strands, 0, bytemuck::cast_slice(&self.scratch_strands));
        }

        let (waited, frame) = self.acquire();
        let out = match (&frame, &self.film) {
            (Some(f), _) => f.texture.create_view(&Default::default()),
            (None, Some((film, _))) => film.create_view(&Default::default()),
            (None, None) => return waited,
        };
        if frame.is_some() {
            self.ui.prepare(&self.device, &self.queue, ui, size, words);
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        let t = &self.targets;
        let stars = scene.shown_stars.min(scene.stars.len()) as f32 * (1.0 - 0.75 * galaxy.shown);
        let covered = || wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() });
        {
            let space = wgpu::Color { r: 0.0012, g: 0.0014, b: 0.0022, a: 1.0 };
            let mut p = pass(&mut enc, &t.hdr, wgpu::LoadOp::Clear(space));
            if show {
                p.set_pipeline(&self.star_pipe);
                p.set_bind_group(0, &self.star_bg, &[]);
                p.draw(0..6, 0..stars as u32);
                if !galaxy.full() {
                    p.set_pipeline(&self.nucleus_pipe);
                    p.set_bind_group(0, &self.nucleus_bg, &[]);
                    p.draw(0..6, 0..1);
                }
            }
            if let Some(n) = self.notes.as_ref().filter(|_| show) {
                p.set_pipeline(&self.link_pipe);
                p.set_bind_group(0, &n.link_bg, &[]);
                p.draw(0..6, 0..galaxy.links.len() as u32);
                p.set_pipeline(&self.note_pipe);
                p.set_bind_group(0, &n.dot_bg, &[]);
                p.draw(0..6, 0..galaxy.dots.len() as u32);
            }
            if show && !strands.is_empty() {
                p.set_pipeline(&self.strand_pipe);
                p.set_bind_group(0, &self.strand_bg, &[]);
                p.draw(0..((POINTS as u32 - 1) * pieces + 1) * 2, 0..strands.len() as u32 * filaments(strands.len()));
            }
        }
        for (m, bg) in t.down.iter().enumerate() {
            let mut p = pass(&mut enc, &t.mips[m], if show { covered() } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) });
            if show {
                p.set_pipeline(if m == 0 { &self.down_first } else { &self.down });
                p.set_bind_group(0, bg, &[]);
                p.draw(0..3, 0..1);
            }
        }
        for m in (1..t.mips.len()).rev().filter(|_| show) {
            let mut p = pass(&mut enc, &t.mips[m - 1], wgpu::LoadOp::Load);
            p.set_pipeline(&self.up);
            p.set_bind_group(0, &t.up[m - 1], &[]);
            p.draw(0..3, 0..1);
        }
        {
            let mut p = pass(&mut enc, &out, covered());
            p.set_pipeline(&self.composite);
            p.set_bind_group(0, &t.composite, &[]);
            p.draw(0..3, 0..1);
            if frame.is_some() {
                self.ui.draw(&mut p);
            }
        }
        self.queue.submit([enc.finish()]);
        frame.into_iter().for_each(|f| self.queue.present(f));
        self.shown = look.map(|l| (l, Instant::now()));
        waited
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scene_shader_is_valid() {
        let module = wgpu::naga::front::wgsl::parse_str(include_str!("scene.wgsl")).unwrap();
        wgpu::naga::valid::Validator::new(Default::default(), Default::default()).validate(&module).unwrap();
        assert!(["vs_note", "fs_note", "vs_link", "fs_link"].iter().all(|n| module.entry_points.iter().any(|e| e.name == *n)));
    }

    #[test]
    fn a_crowded_nucleus_saturates_instead_of_summing() {
        assert!((1..=20).all(|n| crowd(n) == 1.0));
        let total = |n: usize| crowd(n) * n as f32;
        assert!((21..120).all(|n| total(n) > total(n - 1)));
        assert!((21..5000).all(|n| total(n) < 30.001));
        assert!((total(21) - 21.0).abs() < 0.05);
    }
}
