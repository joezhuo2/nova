mod agents;
mod config;
mod scene;
mod ui;

use glam::{Vec2, Vec3, Vec4Swizzles};
use scene::Scene;
use scene::render::Renderer;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

const AMBIENT_FRAME: Duration = Duration::from_millis(66);
const INPUT_ACTIVE: Duration = Duration::from_millis(1500);

struct Args {
    strands: usize,
    working: bool,
    stats: bool,
}

impl Args {
    fn parse() -> Self {
        let mut a = Args { strands: 30, working: true, stats: false };
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--strands" => a.strands = it.next().and_then(|n| n.parse().ok()).unwrap_or(a.strands),
                "--idle" => a.working = false,
                "--stats" => a.stats = true,
                _ => eprintln!("unknown argument {arg}"),
            }
        }
        a
    }
}

#[derive(Default)]
struct Stats {
    since: Option<Instant>,
    frames: u32,
    work: Duration,
}

struct State {
    window: Arc<Window>,
    renderer: Renderer,
    scene: Scene,
    cursor: Option<Vec2>,
    dragging: bool,
    last_frame: Instant,
    last_input: Instant,
    hidden: bool,
    stats: Stats,
}

struct App {
    args: Args,
    state: Option<State>,
}

impl State {
    fn cursor_ray(&self) -> Option<(Vec3, Vec3)> {
        let c = self.cursor?;
        let size = self.renderer.size();
        let inv = self.scene.camera.view_proj(size.x / size.y).inverse();
        let ndc = Vec2::new(c.x / size.x * 2.0 - 1.0, 1.0 - c.y / size.y * 2.0);
        let unproject = |z: f32| {
            let p = inv * ndc.extend(z).extend(1.0);
            p.xyz() / p.w
        };
        Some((self.scene.camera.eye(), (unproject(1.0) - unproject(0.0)).normalize()))
    }

    fn frame(&mut self, report: bool) {
        let start = Instant::now();
        let dt = (start - self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = start;
        let ray = self.cursor_ray();
        self.scene.update(dt, ray);
        let waited = self.renderer.render(&self.scene, self.window.scale_factor() as f32, self.cursor);
        if !report {
            return;
        }
        let s = &mut self.stats;
        let since = *s.since.get_or_insert(start);
        s.frames += 1;
        s.work += start.elapsed().saturating_sub(waited);
        let elapsed = start.duration_since(since);
        if elapsed >= Duration::from_secs(1) {
            let fps = s.frames as f64 / elapsed.as_secs_f64();
            let ms = s.work.as_secs_f64() * 1000.0 / s.frames as f64;
            println!("fps {fps:.1}  cpu/frame {ms:.2} ms  strands {}", self.scene.strands.len());
            *s = Stats { since: Some(start), ..Default::default() };
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("Nova").with_inner_size(LogicalSize::new(1280.0, 800.0));
        let window = Arc::new(el.create_window(attrs).expect("create window"));
        let scene = Scene::new(self.args.strands, self.args.working);
        let renderer = pollster::block_on(Renderer::new(window.clone(), &scene));
        let now = Instant::now();
        self.state = Some(State {
            window,
            renderer,
            scene,
            cursor: None,
            dragging: false,
            last_frame: now,
            last_input: now,
            hidden: false,
            stats: Stats::default(),
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(s) = &mut self.state else { return };
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(size) => {
                s.hidden = size.width == 0 || size.height == 0;
                s.renderer.resize(size.width, size.height);
            }
            WindowEvent::Occluded(occluded) => s.hidden = occluded,
            WindowEvent::CursorMoved { position, .. } => {
                let p = Vec2::new(position.x as f32, position.y as f32);
                if let (true, Some(last)) = (s.dragging, s.cursor) {
                    let d = p - last;
                    s.scene.camera.orbit(d.x, d.y);
                }
                s.cursor = Some(p);
                s.last_input = Instant::now();
            }
            WindowEvent::CursorLeft { .. } => {
                s.cursor = None;
                s.dragging = false;
                s.last_input = Instant::now();
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                s.dragging = state == ElementState::Pressed;
                s.last_input = Instant::now();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 50.0,
                };
                s.scene.camera.zoom(steps);
                s.last_input = Instant::now();
            }
            WindowEvent::RedrawRequested => s.frame(self.args.stats),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(s) = &mut self.state else { return };
        if s.hidden {
            el.set_control_flow(ControlFlow::Wait);
            return;
        }
        let now = Instant::now();
        let active = s.scene.animating() || now - s.last_input < INPUT_ACTIVE;
        let next = if active { now } else { s.last_frame + AMBIENT_FRAME };
        if next <= now {
            s.window.request_redraw();
            el.set_control_flow(ControlFlow::Wait);
        } else {
            el.set_control_flow(ControlFlow::WaitUntil(next));
        }
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--agents") {
        return agents::debug::run(std::env::args().skip(2));
    }
    let el = EventLoop::new().expect("event loop");
    let mut app = App { args: Args::parse(), state: None };
    el.run_app(&mut app).expect("event loop failed");
}
