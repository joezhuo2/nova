mod agents;
mod config;
mod scene;
mod ui;

use agents::driver::{Driver, Launch};
use agents::watch::Watcher;
use agents::{AgentEvent, Message, Source, Status, Store};
use config::Config;
use glam::{Vec2, Vec3, Vec4Swizzles};
use scene::Scene;
use scene::live::folder_dir;
use scene::render::Renderer;
use scene::strand::POINTS;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ui::bar::{Action, Shell, View};
use ui::inspect::Tip;
use ui::{Key, Ui};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WinitKey, NamedKey};
use winit::window::{Window, WindowId};

const AMBIENT_FRAME: Duration = Duration::from_millis(66);
const INPUT_ACTIVE: Duration = Duration::from_millis(1500);
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const HOVER_LINGER: f32 = 0.4;
const PICK_RADIUS: f32 = 9.0;
const POLL: Duration = Duration::from_secs(1);
const FOLDER_LABEL_GAP: f32 = 1.2;

struct Args {
    strands: usize,
    working: bool,
    stats: bool,
    script: VecDeque<String>,
}

impl Args {
    fn parse() -> Self {
        let mut a = Args { strands: 0, working: true, stats: false, script: VecDeque::new() };
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--strands" => a.strands = it.next().and_then(|n| n.parse().ok()).unwrap_or(a.strands),
                "--idle" => a.working = false,
                "--stats" => a.stats = true,
                "--script" => a.script = it.next().unwrap_or_default().split(';').map(Into::into).collect(),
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

type Line = (String, Option<Value>);

struct State {
    window: Arc<Window>,
    renderer: Renderer,
    scene: Scene,
    ui: Ui,
    shell: Shell,
    store: Store,
    drivers: Vec<Driver>,
    watcher: Option<Watcher>,
    polled: Option<Instant>,
    lines: (Sender<Line>, Receiver<Line>),
    proxy: EventLoopProxy<()>,
    cursor: Option<Vec2>,
    dragging: bool,
    press_at: Option<Vec2>,
    last_press: Instant,
    hover: Option<(String, Vec2)>,
    hover_out: f32,
    ime: bool,
    script: VecDeque<String>,
    scripted: bool,
    hold: u32,
    last_frame: Instant,
    last_input: Instant,
    hidden: bool,
    stats: Stats,
}

struct App {
    args: Args,
    proxy: EventLoopProxy<()>,
    state: Option<State>,
}

impl State {
    fn over_ui(&self) -> bool {
        self.cursor.is_some_and(|p| self.ui.over_ui(p))
    }

    fn cursor_ray(&self) -> Option<(Vec3, Vec3)> {
        let c = self.cursor.filter(|_| !self.over_ui())?;
        let size = self.renderer.size();
        let inv = self.scene.camera.view_proj(size.x / size.y).inverse();
        let ndc = Vec2::new(c.x / size.x * 2.0 - 1.0, 1.0 - c.y / size.y * 2.0);
        let unproject = |z: f32| {
            let p = inv * ndc.extend(z).extend(1.0);
            p.xyz() / p.w
        };
        Some((self.scene.camera.eye(), (unproject(1.0) - unproject(0.0)).normalize()))
    }

    fn over_nucleus(&self, p: Vec2) -> bool {
        let cam = &self.scene.camera;
        let project = |w: Vec3| cam.project(w, self.renderer.size()).map_or(Vec2::ZERO, |p| p.0);
        let centre = project(Vec3::ZERO);
        let radius = (project(cam.view().row(0).truncate() * 0.9) - centre).length();
        (p - centre).length() <= radius.max(24.0 * self.window.scale_factor() as f32)
    }

    fn strand_at(&self, p: Vec2) -> Option<String> {
        let radius = PICK_RADIUS * self.window.scale_factor() as f32;
        let id = &self.scene.strands[self.scene.pick(p, self.renderer.size(), radius)?].id;
        self.store.get(id).map(|a| a.id.clone())
    }

    fn update_hover(&mut self, dt: f32) {
        if self.dragging || self.shell.wants_keys() {
            self.hover = None;
            return;
        }
        let on_card = matches!((self.cursor, self.shell.card), (Some(p), Some(card)) if card.contains(p));
        let picked = self.cursor.filter(|_| !self.over_ui()).and_then(|p| Some((self.strand_at(p)?, p)));
        match picked {
            Some((id, p)) => {
                if self.hover.as_ref().is_none_or(|h| h.0 != id) {
                    self.hover = Some((id, p + Vec2::splat(14.0 * self.window.scale_factor() as f32)));
                }
                self.hover_out = 0.0;
            }
            None if on_card => self.hover_out = 0.0,
            None => {
                self.hover_out += dt;
                if self.hover_out > HOVER_LINGER {
                    self.hover = None;
                }
            }
        }
    }

    fn said(&mut self, id: &str, text: &str) {
        self.store.apply(id, AgentEvent::Text(Message { user: true, text: text.into() }));
        self.store.apply(id, AgentEvent::Status(Status::Working));
        self.scene.sync(&self.store);
    }

    fn send(&mut self, id: &str, text: &str) {
        let sent = self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.prompt(text));
        match sent {
            Some(Ok(())) => self.said(id, text),
            Some(Err(e)) => self.shell.notice = Some(format!("Could not send: {e}")),
            None => self.resume(id, text),
        }
    }

    fn resume(&mut self, from: &str, text: &str) {
        let Some(a) = self.store.get(from).filter(|a| a.parent.is_none() && !(a.source == Source::External && a.busy())) else { return };
        let given = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let launch = Launch { folder: a.folder.clone(), model: given(&a.model), effort: a.effort.clone(), mode: given(&a.mode), resume: Some(from.into()) };
        let Some(id) = self.start(&launch, text) else { return };
        self.store.fork(from, &id);
        self.shell.aim_at(id.clone());
        self.said(&id, text);
    }

    fn start(&mut self, launch: &Launch, prompt: &str) -> Option<String> {
        let (tx, proxy) = (self.lines.0.clone(), self.proxy.clone());
        let on_line = move |id: &str, line| {
            let _ = tx.send((id.to_string(), line));
            let _ = proxy.send_event(());
        };
        let started = Driver::spawn(launch, on_line).and_then(|mut driver| driver.prompt(prompt).map(|()| driver));
        match started {
            Ok(driver) => {
                let id = driver.id.clone();
                self.drivers.push(driver);
                Some(id)
            }
            Err(e) => {
                self.shell.notice = Some(format!("Could not start claude: {e}"));
                None
            }
        }
    }

    fn poll(&mut self) {
        self.polled = Some(Instant::now());
        if let Some(watcher) = &mut self.watcher {
            watcher.poll(&mut self.store);
        }
        self.store.expire(SystemTime::now());
        let store = &self.store;
        self.drivers.retain(|d| store.get(&d.id).is_some());
        self.scene.sync(&self.store);
    }

    fn answer(&mut self, id: &str, allow: bool) {
        let Some(permission) = self.store.get(id).and_then(|a| a.pending_permission.clone()) else { return };
        let mut root = id;
        while let Some(parent) = self.store.get(root).and_then(|a| a.parent.as_deref()) {
            root = parent;
        }
        let answered = self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.answer(&permission, allow));
        match answered {
            Some(Ok(())) => {
                self.store.apply(id, AgentEvent::Permission(None));
                self.scene.sync(&self.store);
            }
            Some(Err(e)) => self.shell.notice = Some(format!("Could not answer: {e}")),
            None => {}
        }
    }

    fn launch(&mut self, prompt: &str) {
        let c = self.shell.config.clone();
        let folder = match c.folder.clone().map_or_else(config::scratch_dir, Ok) {
            Ok(folder) => folder,
            Err(e) => {
                self.shell.notice = Some(format!("Could not start claude: {e}"));
                return;
            }
        };
        let launch = Launch { folder, model: Some(c.model.clone()), effort: Some(c.effort.clone()), mode: Some(c.mode.clone()), resume: None };
        let Some(id) = self.start(&launch, prompt) else { return };
        self.store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder: launch.folder, model: c.model, mode: c.mode });
        self.store.apply(&id, AgentEvent::Effort(c.effort));
        self.store.apply(&id, AgentEvent::Title(prompt.chars().take(60).collect()));
        self.said(&id, prompt);
    }

    fn pump(&mut self) {
        while let Ok((id, line)) = self.lines.1.try_recv() {
            let Some(line) = line else {
                self.store.apply(&id, AgentEvent::Exited);
                self.drivers.retain(|d| d.id != id);
                continue;
            };
            if let (Some(list), Some(agent)) = (line["slash_commands"].as_array(), self.store.get(&id)) {
                let list: Vec<String> = list.iter().filter_map(|c| c.as_str().map(Into::into)).collect();
                self.shell.commands.insert(agent.folder.clone(), list.clone());
                self.shell.latest_commands = list;
            }
            self.store.apply_line(&id, &line);
        }
        self.scene.sync(&self.store);
        self.last_input = Instant::now();
    }

    fn choose_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().set_parent(&*self.window).pick_folder() {
            self.shell.config.set_folder(Some(folder));
            self.shell.config.save();
        }
        (self.ui.input.down, self.dragging) = (false, false);
    }

    fn pointer(&mut self, p: Option<Vec2>) {
        if let (true, Some(last), Some(p)) = (self.dragging, self.cursor, p) {
            let d = p - last;
            self.scene.camera.orbit(d.x, d.y);
        }
        (self.cursor, self.ui.input.cursor, self.ui.input.moved) = (p, p, true);
        self.dragging &= p.is_some();
    }

    fn button(&mut self, pressed: bool) {
        let free = !self.over_ui();
        let now = Instant::now();
        let i = &mut self.ui.input;
        if pressed {
            (i.down, i.pressed, i.double) = (true, true, now - self.last_press < DOUBLE_CLICK);
            self.last_press = now;
            self.dragging = free;
            self.press_at = self.cursor.filter(|_| free && !self.shell.wants_keys());
            return;
        }
        (i.down, self.dragging) = (false, false);
        if let (Some(a), Some(p)) = (self.press_at.take(), self.cursor) {
            if a.distance(p) >= 5.0 {
            } else if self.over_nucleus(p) {
                self.shell.open_prompt(&mut self.ui, "");
            } else if let Some(id) = self.strand_at(p) {
                self.store.touch(&id);
                self.scene.sync(&self.store);
                self.shell.open_aimed(&mut self.ui, id);
            }
        }
    }

    fn wheel(&mut self, steps: f32) {
        if self.over_ui() {
            self.ui.input.scroll += steps;
        } else {
            self.scene.camera.zoom(steps);
        }
    }

    fn step(&mut self) {
        if self.hold > 0 {
            self.hold -= 1;
            return;
        }
        let Some(step) = self.script.pop_front() else { return };
        let (op, arg) = step.split_once(':').unwrap_or((&step, ""));
        let named = [NamedKey::Enter, NamedKey::Escape, NamedKey::Tab, NamedKey::ArrowDown, NamedKey::ArrowUp, NamedKey::Backspace];
        match op {
            "move" => {
                let mut v = arg.split(',').filter_map(|v| v.parse().ok());
                let p = Vec2::new(v.next().unwrap_or(0.5), v.next().unwrap_or(0.5));
                self.pointer(Some(p * self.renderer.size()));
            }
            "strand" => {
                let titled = || self.scene.strands.iter().position(|s| self.store.get(&s.id).is_some_and(|a| a.title.contains(arg)));
                let s = arg.parse().ok().or_else(titled).and_then(|i: usize| self.scene.strands.get(i));
                let at = s.and_then(|s| self.scene.camera.project(s.rest(POINTS * 2 / 3, self.scene.time), self.renderer.size()));
                self.pointer(at.map(|p| p.0));
            }
            "down" => self.button(true),
            "up" => self.button(false),
            "wheel" => self.wheel(arg.parse().unwrap_or(0.0)),
            "wait" => self.hold = arg.parse().unwrap_or(0),
            "await" if !self.store.agents.iter().any(|a| a.status.label() == arg) => self.script.push_front(step.clone()),
            "await" => {}
            "text" => arg.chars().for_each(|c| self.key(Key::Text(c.into()))),
            "key" => match named.into_iter().find(|n| format!("{n:?}") == arg) {
                Some(n) => self.key(Key::Named(n)),
                None => eprintln!("unknown key {arg}"),
            },
            _ => eprintln!("unknown script step {step}"),
        }
    }

    fn key(&mut self, key: Key) {
        if self.shell.wants_keys() {
            return self.ui.input.keys.push(key);
        }
        let cam = &mut self.scene.camera;
        match key {
            Key::Text(t) if t == "/" => self.shell.open_prompt(&mut self.ui, "/"),
            Key::Text(t) if t == "+" || t == "=" => cam.zoom(1.0),
            Key::Text(t) if t == "-" => cam.zoom(-1.0),
            Key::Named(NamedKey::ArrowLeft) => cam.orbit(-40.0, 0.0),
            Key::Named(NamedKey::ArrowRight) => cam.orbit(40.0, 0.0),
            Key::Named(NamedKey::ArrowUp) => cam.orbit(0.0, -40.0),
            Key::Named(NamedKey::ArrowDown) => cam.orbit(0.0, 40.0),
            copy @ Key::Shortcut(_) => self.ui.input.keys.push(copy),
            _ => {}
        }
    }

    fn frame(&mut self, report: bool) {
        let start = Instant::now();
        let dt = (start - self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = start;
        if self.polled.is_none_or(|t| t.elapsed() >= POLL) {
            self.poll();
        }
        self.step();
        let ray = self.cursor_ray();
        self.scene.update(dt, ray);
        self.update_hover(dt);
        let (scale, size) = (self.window.scale_factor() as f32, self.renderer.size());
        self.ui.begin(size, scale, dt);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let tips = self.scene.strands.iter().filter_map(|s| {
            let a = self.store.get(&s.id)?;
            let (pos, depth) = self.scene.camera.project(s.pts[POINTS - 1], size)?;
            Some(Tip { pos, depth, title: a.title.clone(), status: a.status })
        });
        let mut folders: Vec<(Vec2, String)> = Vec::new();
        let mut seen = Vec::new();
        for a in self.store.agents.iter().filter(|a| a.parent.is_none()) {
            if seen.contains(&&a.folder) {
                continue;
            }
            seen.push(&a.folder);
            let scratch = a.folder.parent().is_some_and(|p| p.ends_with("nova/scratch"));
            let name = a.folder.file_name().filter(|_| !scratch).map_or("no folder".into(), |n| n.to_string_lossy().into_owned());
            let dir = folder_dir(&a.folder);
            let in_cluster = self.scene.strands.iter().filter(|s| s.branch.is_none() && s.dir.dot(dir) > 0.8);
            let reach = in_cluster.map(|s| s.length).fold(0.0, f32::max) + FOLDER_LABEL_GAP;
            if let Some((pos, _)) = self.scene.camera.project(dir * reach, size) {
                folders.push((pos, name));
            }
        }
        let drivers = &self.drivers;
        let view = View {
            store: &self.store,
            now,
            hover: self.hover.as_ref().map(|(id, at)| (id.as_str(), *at)),
            live: &|id| drivers.iter().any(|d| d.id == id),
            tips: tips.collect(),
            folders,
        };
        match self.shell.build(&mut self.ui, view) {
            Some(Action::Launch(prompt)) => self.launch(&prompt),
            Some(Action::Send(id, text)) => self.send(&id, &text),
            Some(Action::Answer(id, allow)) => self.answer(&id, allow),
            Some(Action::ChooseFolder) => self.choose_folder(),
            None => {}
        }
        if self.ime != self.shell.prompt_open() {
            self.ime = !self.ime;
            self.window.set_ime_allowed(self.ime);
        }
        let waited = self.renderer.render(&self.scene, &mut self.ui, scale, self.cursor);
        self.ui.end();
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
        let mut ui = Ui::new();
        let shell = Shell::new(&mut ui, Config::load());
        let now = Instant::now();
        self.state = Some(State {
            window,
            renderer,
            scene,
            ui,
            shell,
            store: Store::default(),
            drivers: Vec::new(),
            watcher: (self.args.strands == 0).then(|| Watcher::background(std::env::home_dir().expect("home directory").join(".claude"))),
            polled: None,
            lines: channel(),
            proxy: self.proxy.clone(),
            cursor: None,
            dragging: false,
            press_at: None,
            last_press: now,
            hover: None,
            hover_out: 0.0,
            ime: false,
            scripted: !self.args.script.is_empty(),
            script: std::mem::take(&mut self.args.script),
            hold: 0,
            last_frame: now,
            last_input: now,
            hidden: false,
            stats: Stats::default(),
        });
    }

    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        if let Some(s) = &mut self.state {
            s.pump();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(s) = &mut self.state else { return };
        if !matches!(event, WindowEvent::RedrawRequested | WindowEvent::Resized(_) | WindowEvent::Occluded(_)) {
            s.last_input = Instant::now();
        }
        let input = matches!(
            event,
            WindowEvent::CursorMoved { .. } | WindowEvent::CursorLeft { .. } | WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::KeyboardInput { .. }
        );
        if input && s.scripted {
            return;
        }
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(size) => {
                s.hidden = size.width == 0 || size.height == 0;
                s.renderer.resize(size.width, size.height);
            }
            WindowEvent::Occluded(occluded) => s.hidden = occluded,
            WindowEvent::CursorMoved { position, .. } => s.pointer(Some(Vec2::new(position.x as f32, position.y as f32))),
            WindowEvent::CursorLeft { .. } => s.pointer(None),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => s.button(state == ElementState::Pressed),
            WindowEvent::MouseWheel { delta, .. } => s.wheel(match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 50.0,
            }),
            WindowEvent::ModifiersChanged(m) => s.ui.input.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                let mods = s.ui.input.mods;
                match (&event.logical_key, &event.text) {
                    (WinitKey::Character(c), _) if mods.control_key() && !mods.alt_key() => s.key(Key::Shortcut(c.to_lowercase())),
                    (WinitKey::Named(NamedKey::Space), _) => s.key(Key::Text(" ".into())),
                    (WinitKey::Named(n), _) => s.key(Key::Named(*n)),
                    (_, Some(t)) => s.key(Key::Text(t.to_string())),
                    _ => {}
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) if s.shell.wants_keys() => s.ui.input.keys.push(Key::Text(text)),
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
        let active = s.scene.animating() || now - s.last_input < INPUT_ACTIVE || !s.script.is_empty() || s.hold > 0;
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
    let el = EventLoop::with_user_event().build().expect("event loop");
    let mut app = App { args: Args::parse(), proxy: el.create_proxy(), state: None };
    el.run_app(&mut app).expect("event loop failed");
}
