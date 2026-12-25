use super::{Quad, THUMB, THUMB_SLOTS, Ui};
use crate::scene::render::{REPAINT, pipeline};
use glam::Vec2;
use glyphon::{Cache, Resolution, TextAtlas, TextRenderer, Viewport};
use std::time::Instant;

const QUADS: usize = 1024;

fn quad_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ui quads"),
        size: (capacity * size_of::<Quad>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub struct UiRenderer {
    pipe: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    quads: wgpu::Buffer,
    capacity: usize,
    backdrop: Option<(wgpu::TextureView, wgpu::TextureView)>,
    sampler: wgpu::Sampler,
    thumbs: wgpu::Texture,
    bind: Option<wgpu::BindGroup>,
    images: std::collections::HashMap<u64, (wgpu::Texture, Option<wgpu::BindGroup>)>,
    spans: Vec<(u32, u64)>,
    snap: Option<(wgpu::Texture, wgpu::BindGroup)>,
    wipe: bool,
    count: u32,
    viewport: Viewport,
    atlas: TextAtlas,
    text: TextRenderer,
    swept: TextRenderer,
    words: Option<(u64, Instant)>,
}

impl UiRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("ui.wgsl"));
        let blend = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let pipe = pipeline(device, None, &module, "vs_quad", "fs_quad", format, blend);
        let buffer = |label, size: usize, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let cache = Cache::new(device);
        let mut atlas = TextAtlas::new(device, queue, &cache, format);
        let [text, swept] = std::array::from_fn(|_| TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None));
        UiRenderer {
            pipe,
            globals: buffer("ui globals", 32, wgpu::BufferUsages::UNIFORM),
            quads: quad_buffer(device, QUADS),
            capacity: QUADS,
            backdrop: None,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            thumbs: device.create_texture(&wgpu::TextureDescriptor {
                label: Some("ui thumbnails"),
                size: wgpu::Extent3d { width: THUMB * THUMB_SLOTS as u32, height: THUMB, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: if format.is_srgb() { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            }),
            bind: None,
            images: std::collections::HashMap::new(),
            spans: Vec::new(),
            snap: None,
            wipe: false,
            count: 0,
            viewport: Viewport::new(device, &cache),
            atlas,
            text,
            swept,
            words: None,
        }
    }

    fn bind_with(&self, device: &wgpu::Device, (backdrop, sharp): (&wgpu::TextureView, &wgpu::TextureView), image: &wgpu::Texture) -> wgpu::BindGroup {
        let image = image.create_view(&wgpu::TextureViewDescriptor::default());
        let resources = [
            self.globals.as_entire_binding(),
            self.quads.as_entire_binding(),
            wgpu::BindingResource::TextureView(backdrop),
            wgpu::BindingResource::Sampler(&self.sampler),
            wgpu::BindingResource::TextureView(&image),
            wgpu::BindingResource::TextureView(sharp),
        ];
        let entries: Vec<_> = resources
            .into_iter()
            .enumerate()
            .map(|(i, resource)| wgpu::BindGroupEntry { binding: i as u32, resource })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("ui"), layout: &self.pipe.get_bind_group_layout(0), entries: &entries })
    }

    pub fn set_backdrop(&mut self, device: &wgpu::Device, backdrop: &wgpu::TextureView, sharp: &wgpu::TextureView) {
        self.bind = Some(self.bind_with(device, (backdrop, sharp), &self.thumbs));
        let binds: Vec<_> = self.images.iter().map(|(k, (t, _))| (*k, self.bind_with(device, (backdrop, sharp), t))).collect();
        binds.into_iter().for_each(|(k, b)| _ = self.images.get_mut(&k).map(|i| i.1 = Some(b)));
        self.backdrop = Some((backdrop.clone(), sharp.clone()));
    }

    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, ui: &mut Ui, size: Vec2, words: u64) {
        ui.lighten();
        let (w, h) = (size.x as u32, size.y as u32);
        self.snap = self.snap.take().filter(|s| ui.wipe.is_some() && (s.0.width(), s.0.height()) == (w, h));
        self.wipe = self.snap.is_some();
        if let Some((at, reach)) = ui.wipe.filter(|_| self.wipe) {
            ui.reveal(at, reach);
        }
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&[size.x, size.y, ui.scale, ui.flat, ui.light, 0.0, 0.0, 0.0]));
        for (slot, pixels) in std::mem::take(&mut ui.thumbs.pending) {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &self.thumbs, mip_level: 0, origin: wgpu::Origin3d { x: slot as u32 * THUMB, y: 0, z: 0 }, aspect: wgpu::TextureAspect::All },
                &pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(THUMB * 4), rows_per_image: Some(THUMB) },
                wgpu::Extent3d { width: THUMB, height: THUMB, depth_or_array_layers: 1 },
            );
        }
        for (key, r) in std::mem::take(&mut ui.media.uploads) {
            let size = wgpu::Extent3d { width: r.w, height: r.h, depth_or_array_layers: 1 };
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("ui image"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.thumbs.format(),
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(texture.as_image_copy(), &r.pixels, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(r.w * 4), rows_per_image: Some(r.h) }, size);
            let bind = self.backdrop.as_ref().map(|(b, s)| self.bind_with(device, (b, s), &texture));
            self.images.insert(key, (texture, bind));
        }
        for key in std::mem::take(&mut ui.media.dropped) {
            self.images.remove(&key);
        }
        self.spans = std::mem::take(&mut ui.textured);
        if ui.quads.len() > self.capacity {
            self.capacity = ui.quads.len().next_power_of_two();
            self.quads = quad_buffer(device, self.capacity);
            if let Some((backdrop, sharp)) = self.backdrop.take() {
                self.set_backdrop(device, &backdrop, &sharp);
            }
        }
        let quads = &ui.quads[..];
        self.count = quads.len() as u32 - self.wipe as u32;
        if !quads.is_empty() {
            queue.write_buffer(&self.quads, 0, bytemuck::cast_slice(quads));
        }
        self.viewport.update(queue, Resolution { width: size.x as u32, height: size.y as u32 });
        if self.words.is_none_or(|w| w.0 != words || w.1.elapsed() >= REPAINT) {
            self.atlas.trim();
            let (fonts, swash, areas) = ui.text_areas(false);
            let done = self.text.prepare(device, queue, fonts, &mut self.atlas, &self.viewport, areas, swash);
            self.words = done.is_ok().then(|| (words, Instant::now()));
            if let Err(e) = done {
                eprintln!("text prepare failed: {e}");
            }
        }
        self.sweep(device, queue, ui);
    }

    pub fn replay(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, ui: &mut Ui) {
        let at = ui.replay();
        if !at.is_empty() {
            queue.write_buffer(&self.quads, (at.start * size_of::<Quad>()) as u64, bytemuck::cast_slice(&ui.quads[at]));
        }
        self.sweep(device, queue, ui);
    }

    fn sweep(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, ui: &mut Ui) {
        let (fonts, swash, areas) = ui.text_areas(true);
        if let Err(e) = self.swept.prepare(device, queue, fonts, &mut self.atlas, &self.viewport, areas, swash) {
            eprintln!("text prepare failed: {e}");
        }
    }

    pub fn draw(&mut self, pass: &mut wgpu::RenderPass) {
        if let (Some(bind), true) = (&self.bind, self.count > 0) {
            pass.set_pipeline(&self.pipe);
            let mut at = 0;
            for &(i, key) in self.spans.iter().filter(|s| s.0 < self.count) {
                if at < i {
                    pass.set_bind_group(0, bind, &[]);
                    pass.draw(0..6, at..i);
                }
                if let Some((_, Some(image))) = self.images.get(&key) {
                    pass.set_bind_group(0, image, &[]);
                    pass.draw(0..6, i..i + 1);
                }
                at = i + 1;
            }
            if at < self.count {
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..6, at..self.count);
            }
        }
        for text in [&self.text, &self.swept] {
            if let Err(e) = text.render(&self.atlas, &self.viewport, pass) {
                eprintln!("text render failed: {e}");
            }
        }
        if let Some((_, bind)) = self.snap.as_ref().filter(|_| self.wipe) {
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..6, self.count..self.count + 1);
        }
    }

    pub fn snapshot(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, (width, height): (u32, u32)) -> Option<wgpu::TextureView> {
        let (backdrop, sharp) = self.backdrop.as_ref()?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ui snapshot"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let bind = self.bind_with(device, (backdrop, sharp), &texture);
        let view = texture.create_view(&Default::default());
        self.snap = Some((texture, bind));
        Some(view)
    }
}
