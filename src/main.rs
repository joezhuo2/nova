#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod agents;
mod apps;
mod artifacts;
mod atlas;
mod calls;
mod channel;
mod computer;
mod config;
mod context;
mod cost;
mod crash;
mod design;
mod devices;
mod dispatch;
mod system;
mod team;
mod platform;
mod preview;
mod privacy;
mod remote;
mod review;
mod report;
mod roles;
mod rules;
mod ping;
mod backup;
mod budget;
mod clip;
mod pr;
mod pulls;
mod quick;
mod schedule;
mod scene;
mod setup;
mod simulator;
mod stall;
mod sites;
mod meaning;
mod memory;
mod instructions;
mod lessons;
mod issue;
mod joint;
mod goal;
mod local;
mod make;
mod marks;
mod modes;
#[cfg(windows)]
mod splash;
mod standards;
mod term;
mod toast;
mod ui;
mod update;
mod usage;
mod vault;
mod doctor;
mod notes;
mod voice;
mod workflows;

use agents::driver::{Driver, Launch};
use agents::watch::Watcher;
use agents::{Agent, AgentEvent, Message, Source, Status, Store};
use config::Config;
use accesskit::{Node, NodeId, Role, Tree, TreeId, TreeUpdate};
use glam::{Vec2, Vec3, Vec4Swizzles};
use platform::{Tray, TrayEvent};
use scene::Scene;
use scene::live::folder_dir;
use scene::render::Renderer;
use scene::strand::POINTS;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use toast::Alert;
use ui::bar::{Action, Pick, Shell, View};
use ui::inspect::Tip;
use ui::{Key, Ui};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};
#[cfg(windows)]
use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
#[cfg(windows)]
use winit::window::Icon;
use winit::window::{CursorIcon, ResizeDirection, Theme, Window, WindowId};

const USAGE_EVERY: Duration = Duration::from_secs(60);
const WOKEN: Duration = Duration::from_secs(10);
const AMBIENT_FRAME: Duration = Duration::from_millis(66);
// while another window has focus, working strands animate at 30 fps and the idle scene at 10 fps, so a Nova left open costs half the GPU
const BACKGROUND_ANIMATED: Duration = Duration::from_millis(33);
const BACKGROUND_AMBIENT: Duration = Duration::from_millis(100);
const CALM_FRAME: Duration = Duration::from_millis(250);
const REST_FRAME: Duration = Duration::from_millis(950);
const REST_AFTER: Duration = Duration::from_secs(10);
const UNSEEN: f32 = 1.5;
const ANIMATED_FRAME: Duration = Duration::from_millis(16);
const CROWD: usize = 3000;
const INPUT_ACTIVE: Duration = Duration::from_millis(1500);
// closer than half the home distance the strands' drift is several pixels a second, so adaptive draws at the display's rate
const CLOSE_UP: f32 = 0.5;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const HOVER_LINGER: f32 = 0.12;
const PICK_RADIUS: f32 = 9.0;
const POLL: Duration = Duration::from_millis(900);
const POLL_SOON: Duration = Duration::from_millis(100);
const RESUMES_A_FRAME: Duration = Duration::from_millis(8);
const CALLS_A_FRAME: Duration = Duration::from_millis(4);
const CALLS_WAIT: Duration = Duration::from_millis(50);
const START_REPLY: Duration = Duration::from_secs(10);
const HIDDEN_CHECK: Duration = Duration::from_secs(20);
// how long one pass over agent output may hold the window; the rest goes on after its events
const PUMP_FOR: Duration = Duration::from_millis(12);
const PUMP_LATE: Duration = Duration::from_millis(100);
const GPU_TRIES: u32 = 20;
const GPU_WAIT: Duration = Duration::from_millis(500);
const UPDATE_EVERY: Duration = Duration::from_secs(6 * 3600);
const UPDATE_RETRY: Duration = Duration::from_secs(600);
const TRIM_SETTLED: Duration = Duration::from_secs(8);
const TRIM_UNFOCUSED: Duration = Duration::from_secs(30);
const TRIM_IDLE: Duration = Duration::from_secs(60);
const ROOTS_EVERY: Duration = Duration::from_secs(10);
const MODELS_EVERY: Duration = Duration::from_secs(6 * 3600);
const OPEN_WAIT: Duration = Duration::from_secs(30);
const ASKS_AFTER: Duration = Duration::from_secs(60);
const FOLDER_LABEL_GAP: f32 = 1.2;
const DRAG_STRIP: f32 = 32.0;
const RESIZE_EDGE: f32 = 6.0;
const LENS_FOLLOW: f32 = 6.0;
const LENS_FADE: f32 = 2.0;
const GROUPS: [(&str, Role, &str); 8] = [
    ("strand", Role::Group, "Agents"),
    ("chrome", Role::Group, "Window controls"),
    ("usage", Role::Group, "Usage"),
    ("bar", Role::Toolbar, "Launch settings"),
    ("menu", Role::Menu, "Menu"),
    ("tab", Role::TabList, "History tabs"),
    ("row", Role::List, "History"),
    ("card", Role::Group, "Agent details"),
];

enum UserEvent {
    Lines,
    Tray(TrayEvent),
    Access(accesskit_winit::Event),
    #[cfg(windows)]
    Sharing(Option<String>),
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(e: accesskit_winit::Event) -> Self {
        UserEvent::Access(e)
    }
}

fn usage_path() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("usage.json"))
}

fn cached_usage() -> Option<agents::Usage> {
    let text = std::fs::read_to_string(usage_path()?).ok()?;
    agents::parse::load_usage(&serde_json::from_str(&text).ok()?)
}

fn cached_usages() -> std::collections::BTreeMap<String, Option<agents::Usage>> {
    let text = usage_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let all: Value = serde_json::from_str(&text).unwrap_or_default();
    all["logins"].as_object().into_iter().flatten().map(|(k, u)| (k.clone(), agents::parse::load_usage(u))).collect()
}

fn cached_limits() -> Option<std::collections::BTreeMap<String, agents::limits::Limits>> {
    let text = std::fs::read_to_string(usage_path()?.with_file_name("limits.json")).ok()?;
    Some(agents::limits::load_all(&serde_json::from_str(&text).ok()?))
}

fn alert_for(was: Status, now: Status, root: bool) -> Option<Alert> {
    use Status::*;
    match (was, now) {
        (w, NeedsPermission) if w != NeedsPermission => Some(Alert::Permission),
        (Working | NeedsPermission, Waiting | Done) if root => Some(Alert::Finished),
        (Working | NeedsPermission, Error) if root => Some(Alert::Failed),
        _ => None,
    }
}

fn turn_began(line: &Value) -> bool {
    matches!(line["type"].as_str(), Some("assistant" | "user" | "stream_event" | "result")) || line["subtype"] == "init"
}

const BUDGET_EVERY: Duration = Duration::from_secs(60);
const WAKERS: [&str; 2] = ["ScheduleWakeup", "CronCreate"];

fn rested(since: &mut HashMap<String, Instant>, idle: Vec<String>, now: Instant, after: Duration) -> Vec<String> {
    since.retain(|id, _| idle.contains(id));
    let over: Vec<String> = idle.into_iter().filter(|id| now.duration_since(*since.entry(id.clone()).or_insert(now)) >= after).collect();
    since.retain(|id, _| !over.contains(id));
    over
}

const NO_GOAL: &str = "A picture or video model cannot work on a goal: pick another model first";

#[derive(Clone, Copy)]
struct Told {
    kind: toast::Kind,
    sub: bool,
    scripted: bool,
}

impl Told {
    fn new(kind: toast::Kind, a: &Agent, root: &Agent, called: bool) -> Self {
        Told { kind, sub: a.parent.is_some(), scripted: called || (root.source == Source::External && root.scripted) }
    }

    fn wanted(&self, c: &Config) -> bool {
        c.tells(self.kind) && (c.alert_subagents || !self.sub) && (c.alert_scripted || !self.scripted)
    }
}

type Toasted = HashMap<(String, &'static str), Told>;

fn unwanted(toasted: &mut Toasted, c: &Config) -> Vec<(String, &'static str)> {
    toasted.extract_if(|_, s| !s.wanted(c)).map(|(at, _)| at).collect()
}

fn goals_fired(goals: &HashMap<String, goal::Goal>, fired: &mut Vec<(String, Alert)>) {
    fired.retain(|(id, kind)| *kind != Alert::Finished || !goals.get(id).is_some_and(goal::Goal::working));
    let late: Vec<_> = goals.iter().filter(|(id, g)| g.loud() && !fired.iter().any(|f| f.0 == **id)).map(|(id, _)| (id.clone(), Alert::Finished)).collect();
    fired.extend(late);
}

fn turn_ahead(a: &Agent, line: &serde_json::Value, tasks: usize) -> Option<bool> {
    let read = |id: &Option<String>| line["user_message_uuids"].as_array().is_some_and(|u| u.iter().any(|u| u.as_str() == id.as_deref()));
    match (line["type"].as_str()?, line["subtype"].as_str().unwrap_or_default()) {
        ("system", "init") => Some(false),
        ("system", "status") if line["status"] == "requesting" => Some(false),
        ("system", "background_tasks_changed") if line["tasks"].as_array().is_some_and(|t| t.len() < tasks) => Some(true),
        ("result", _) if a.messages.iter().any(|m| m.user && m.unread && !read(&m.id)) => Some(true),
        _ => None,
    }
}

fn usage_in_app(seen: bool, c: &Config) -> bool {
    seen || !c.notifications
}

fn recycle_session(roots: &[PathBuf], id: &str) -> Result<(), &'static str> {
    match roots.iter().find_map(|r| agents::export::find_in(r, id)) {
        None => Err("That session has no transcript to delete"),
        Some(path) if !platform::recycle(&path) => Err("Could not move the transcript to the Recycle Bin"),
        Some(path) => {
            let extras = path.with_extension("");
            if extras.is_dir() {
                platform::recycle(&extras);
            }
            Ok(())
        }
    }
}

fn root_of<'a>(store: &'a Store, mut id: &'a str) -> &'a str {
    while let Some(parent) = store.get(id).and_then(|a| a.parent.as_deref()) {
        id = parent;
    }
    id
}

fn ruling(line: &Value, screen: &rules::Screen) -> (String, Value) {
    let response = match screen {
        rules::Screen::Deny(rule, _) => serde_json::json!({"behavior": "deny", "message": format!("Denied by the Nova rule {rule}.")}),
        _ => serde_json::json!({"behavior": "allow", "updatedInput": line["request"]["input"]}),
    };
    (line["request_id"].as_str().unwrap_or_default().into(), response)
}

fn node_id(key: &str) -> NodeId {
    let mut h = std::hash::DefaultHasher::new();
    key.hash(&mut h);
    NodeId(h.finish() | 1)
}

fn resize_cursor(d: ResizeDirection) -> CursorIcon {
    use ResizeDirection::*;
    match d {
        East | West => CursorIcon::EwResize,
        North | South => CursorIcon::NsResize,
        NorthWest | SouthEast => CursorIcon::NwseResize,
        NorthEast | SouthWest => CursorIcon::NeswResize,
    }
}

struct Args {
    strands: usize,
    working: bool,
    stats: bool,
    hidden: bool,
    demo: bool,
    first_run: bool,
    script: VecDeque<String>,
    toast: Option<String>,
}

impl Args {
    fn plain() -> bool {
        let mut it = std::env::args().skip(1);
        while let Some(a) = it.next() {
            match a.as_str() {
                "--hidden" => {}
                "--toast" => _ = it.next(),
                _ => return false,
            }
        }
        true
    }

    fn parse() -> Self {
        let mut a = Args { strands: 0, working: true, stats: false, hidden: false, demo: false, first_run: false, script: VecDeque::new(), toast: None };
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--strands" => a.strands = it.next().and_then(|n| n.parse().ok()).unwrap_or(a.strands),
                "--idle" => a.working = false,
                "--stats" => a.stats = true,
                "--hidden" => a.hidden = true,
                "--demo" => a.demo = true,
                "--first-run" => a.first_run = true,
                "--script" => a.script = it.next().unwrap_or_default().split(';').map(Into::into).collect(),
                "--toast" => a.toast = it.next(),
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
    parts: [Duration; 4],
    each: Vec<[f32; 2]>,
}

impl Stats {
    fn spread(&mut self, k: usize) -> String {
        self.each.sort_unstable_by(|a, b| a[k].total_cmp(&b[k]));
        let at = |share: f32| self.each.get((self.each.len() as f32 * share) as usize).or(self.each.last()).map_or(0.0, |e| e[k]);
        format!("p95 {:.2}, worst {:.2}", at(0.95), at(1.0))
    }
}

type Line = (String, Option<Value>);
type Token = (String, bool, Option<(PathBuf, bool)>);

struct Sent {
    id: String,
    text: String,
    keep: bool,
}

const BUSY_ELSEWHERE: &str = "This chat is working in another program: send again when its turn ends";

struct Start {
    launch: Launch,
    token: Option<Token>,
    lead: Option<PathBuf>,
    from: Option<String>,
    sent: Vec<Sent>,
    reply: Option<(calls::Reply, String)>,
    run: Option<schedule::Schedule>,
    at: Instant,
}

struct Unborn {
    launch: Launch,
    token: Option<Token>,
    lead: Option<PathBuf>,
}

fn unsent_goal(sent: &mut [Sent]) -> bool {
    let mut typed = false;
    for m in sent.iter_mut().filter(|m| goal::is(&m.text)) {
        typed |= !m.keep;
        m.keep = false;
        m.text.clear();
    }
    typed
}

fn unread_report(calling: &VecDeque<calls::Call>, id: &str) -> bool {
    calling.iter().any(|c| c.tool == goal::TOOL && c.caller == id)
}

fn take_unsent(messages: &mut std::collections::VecDeque<Message>, sent: Vec<Sent>) -> (Vec<String>, Vec<(Message, String)>) {
    let (mut typed, mut kept) = (Vec::new(), Vec::new());
    for s in sent {
        let Some(m) = messages.iter().position(|m| m.user && m.id.as_deref() == Some(s.id.as_str())).and_then(|i| messages.remove(i)) else { continue };
        match s.keep {
            true => kept.push((Message { unread: false, ..m }, s.text)),
            false => typed.push(s.text),
        }
    }
    typed.retain(|t| !t.is_empty());
    (typed, kept)
}

struct State {
    window: Arc<Window>,
    renderer: std::mem::ManuallyDrop<Renderer>,
    scene: Scene,
    ui: Ui,
    shell: Shell,
    store: Store,
    drivers: Vec<Driver>,
    probes: HashMap<String, PathBuf>,
    /// When the CLI was last asked for the plan and its models, which change when the plan does.
    cli_at: Option<Instant>,
    show_key: String,
    quick: quick::Quick,
    watch: bool,
    /// Whether this instance starts scheduled prompts: not a demo, and not a second window beside the real one.
    schedules: bool,
    watchers: Vec<Watcher>,
    places: HashMap<std::ffi::OsString, (String, Vec3)>,
    kiro: agents::kiro::Workers,
    rooted: Option<Instant>,
    polled: Option<Instant>,
    models_at: Instant,
    usage_asked: HashMap<String, Instant>,
    usage_due: HashSet<String>,
    asked: HashMap<(String, String), (String, String, String)>,
    remote_chosen: HashMap<String, bool>,
    remote_failed: Option<String>,
    early: Vec<(String, String, Value)>,
    idle_asks: HashSet<String>,
    restarts: Vec<String>,
    resting: HashMap<String, Instant>,
    booting: HashMap<String, Start>,
    promoting: Vec<String>,
    later: Vec<(String, Action)>,
    waking: Vec<(String, Action)>,
    woken: HashMap<String, Instant>,
    rewound: Vec<(Receiver<Result<(), String>>, Option<(String, String)>)>,
    looked: Vec<Receiver<(String, String, bool, Option<String>, Result<Option<String>, String>)>>,
    removed: (Sender<(PathBuf, Result<(), String>)>, Receiver<(PathBuf, Result<(), String>)>),
    removing: Vec<PathBuf>,
    renamed: (Sender<(String, String, Result<(), String>)>, Receiver<(String, String, Result<(), String>)>),
    found_dirs: (Sender<(Option<String>, Result<PathBuf, String>)>, Receiver<(Option<String>, Result<PathBuf, String>)>),
    exported: (Sender<std::io::Result<PathBuf>>, Receiver<std::io::Result<PathBuf>>),
    listed: ((Sender<Vec<agents::Agent>>, Receiver<Vec<agents::Agent>>), Option<Instant>),
    dirs: agents::dirs::Saved,
    lines: (Sender<Line>, Receiver<Line>),
    proxy: EventLoopProxy<UserEvent>,
    access: accesskit_winit::Adapter,
    tray: Option<Tray>,
    selected: Option<String>,
    seen: HashMap<String, Status>,
    focused: bool,
    toasted: Toasted,
    awake: bool,
    held: Vec<toast::Toast>,
    usage_seen: toast::UsageWatch,
    quiet_at: Instant,
    toast_open: Option<(String, Instant, Option<&'static str>)>,
    normal: Option<[i32; 4]>,
    edge: Option<ResizeDirection>,
    icon: CursorIcon,
    cursor: Option<Vec2>,
    lens: Vec2,
    lens_on: f32,
    vaulted: bool,
    stand: Option<scene::camera::Stand>,
    text_scale: f32,
    framed: bool,
    dragging: bool,
    leave_ok: bool,
    press_at: Option<Vec2>,
    last_press: Instant,
    hover: Option<(String, Vec2)>,
    hover_out: f32,
    ime: bool,
    ime_at: Option<(i32, i32)>,
    script: VecDeque<String>,
    scripted: bool,
    demo: bool,
    hold: u32,
    last_frame: Instant,
    last_drawn: Instant,
    born: Instant,
    stale: bool,
    lines_in: bool,
    pumped: Instant,
    asked_for: HashMap<String, String>,
    update_at: Option<Instant>,
    covered: bool,
    checked: Instant,
    due: Instant,
    last_input: Instant,
    trim_at: Option<Instant>,
    input_seen: (u32, Instant),
    display_frame: Duration,
    hidden: bool,
    dropping: bool,
    stats: Stats,
    read_aloud: bool,
    #[cfg(windows)]
    watching: bool,
    ring_back: Option<String>,
    ring_press: bool,
    calls: Option<calls::Server>,
    channel: Option<channel::Channel>,
    may_share: bool,
    joining: Option<Join>,
    reports: Vec<calls::Report>,
    team: (Sender<team::News>, Receiver<team::News>),
    ours: bool,
    owed: HashSet<String>,
    starts: HashMap<String, Start>,
    calling: VecDeque<calls::Call>,
    called_at: Instant,
    seconds: HashMap<String, String>,
    edited: HashMap<String, u32>,
    budgeted: Option<Instant>,
    filming: bool,
    nudged: HashSet<String>,
    heard: HashSet<String>,
    resets: Vec<(String, u64)>,
    persisting: HashMap<String, modes::Watch>,
    unmoded: HashSet<String>,
    pressed: HashSet<String>,
    waits: Vec<(String, calls::Reply)>,
    steered: HashMap<String, Instant>,
    tracked: bool,
    running: Vec<crash::Chat>,
    interrupted: Vec<crash::Chat>,
    resuming: Option<(Vec<crash::Chat>, Instant, [usize; 2])>,
    restoring: Option<std::sync::mpsc::Receiver<(agents::chats::Chat, Vec<AgentEvent>)>>,
}

#[derive(Default)]
struct Join {
    task: Option<PathBuf>,
    called: bool,
    role: Option<String>,
}

struct App {
    args: Args,
    proxy: EventLoopProxy<UserEvent>,
    state: Option<State>,
}

impl State {
    fn over_ui(&self) -> bool {
        self.cursor.is_some_and(|p| self.ui.over_ui(p))
    }

    fn cursor_ray(&self) -> Option<(Vec3, Vec3)> {
        let c = Some(self.lens).filter(|_| self.lens_on > 0.5)?;
        let size = self.renderer.size();
        let inv = self.scene.camera.view_proj(size.x / size.y).inverse();
        let ndc = Vec2::new(c.x / size.x * 2.0 - 1.0, 1.0 - c.y / size.y * 2.0);
        let unproject = |z: f32| {
            let p = inv * ndc.extend(z).extend(1.0);
            p.xyz() / p.w
        };
        Some((self.scene.camera.eye(), (unproject(1.0) - unproject(0.0)).normalize()))
    }

    /// The nucleus on screen: its centre and the radius that takes a click.
    fn nucleus(&self) -> (Vec2, f32) {
        let cam = &self.scene.camera;
        let project = |w: Vec3| cam.project(w, self.renderer.size()).map_or(Vec2::ZERO, |p| p.0);
        let centre = project(Vec3::ZERO);
        let radius = (project(cam.view().row(0).truncate() * 0.9) - centre).length();
        (centre, radius.max(24.0 * self.window.scale_factor() as f32))
    }

    fn over_nucleus(&self, p: Vec2) -> bool {
        if self.shell.in_vault() {
            return false;
        }
        let (centre, radius) = self.nucleus();
        (p - centre).length() <= radius
    }

    fn strand_at(&self, p: Vec2) -> Option<String> {
        if self.shell.in_vault() {
            return None;
        }
        let radius = PICK_RADIUS * self.window.scale_factor() as f32;
        let id = &self.scene.strands[self.scene.pick(p, self.renderer.size(), radius)?].id;
        self.store.get(id).map(|a| a.id.clone())
    }

    fn update_hover(&mut self, dt: f32) {
        if self.dragging || self.shell.blocks_hover() {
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
            None if self.selected.is_some() && !self.shell.wants_keys() => {
                let id = self.selected.clone().unwrap_or_default();
                let tip = self.scene.strands.iter().find(|s| s.id == id).and_then(|s| self.scene.camera.project(s.pts[POINTS - 1], self.renderer.size()));
                match tip {
                    Some((p, _)) => self.hover = Some((id, p + Vec2::splat(14.0 * self.window.scale_factor() as f32))),
                    None => self.selected = None,
                }
                self.hover_out = 0.0;
            }
            None => {
                self.hover_out += dt;
                if self.hover_out > HOVER_LINGER {
                    self.hover = None;
                }
            }
        }
    }

    fn fly(&mut self) {
        let (on, still) = (self.shell.in_vault(), self.scene.reduced);
        let (cam, sky) = (&mut self.scene.camera, &mut self.shell.sky);
        if std::mem::replace(&mut self.vaulted, on) != on {
            if let Some(s) = self.stand.replace(cam.stand()) {
                cam.take(s, still);
            }
            (self.selected, self.hover) = (None, None);
        }
        if on {
            (cam.range, cam.reach) = (sky.range, sky.reach);
            if let Some(balls) = sky.fly.take() {
                let (at, dist) = sky.framed(&balls, cam.view(), self.renderer.size());
                cam.look(at, dist, still);
            }
        }
    }

    fn bend(&mut self, dt: f32) {
        let at = self.cursor.filter(|_| !self.over_ui() && !self.scene.reduced && !self.shell.in_vault());
        if let Some(p) = at {
            if self.lens_on < 0.01 {
                self.lens = p;
            }
            ui::ease(&mut self.lens.x, p.x, LENS_FOLLOW, dt);
            ui::ease(&mut self.lens.y, p.y, LENS_FOLLOW, dt);
        }
        ui::ease(&mut self.lens_on, at.is_some() as u8 as f32, if at.is_some() { LENS_FOLLOW } else { LENS_FADE }, dt);
    }

    fn apply_settings(&mut self) {
        let _step = stall::step("settings");
        use std::sync::atomic::Ordering::Relaxed;
        let c = &self.shell.config;
        let reduced = c.reduced_motion.unwrap_or_else(platform::reduced_motion);
        platform::REDUCED.store(reduced, Relaxed);
        platform::AUTO_UPDATE.store(c.auto_update, Relaxed);
        platform::TIPS.store(c.hover_tips, Relaxed);
        agents::set_fade_minutes(c.fade_minutes);
        ui::editor::set_editor(&c.file_editor);
        scene::live::set_max_strands(c.max_strands);
        platform::limit_cpu(c.cpu_limit);
        scene::live::set_model_colors(&c.strand_colors);
        local::set_servers(&c.servers);
        ui::bar::set_models(c.picks());
        platform::NOTIFY.store(c.notifications, Relaxed);
        platform::set_quiet(&c.quiet_hours);
        remote::set_hosts(&c.remotes);
        (self.ui.reduced, self.scene.reduced) = (reduced, reduced);
        (self.text_scale, self.ui.contrast) = (platform::text_scale(), platform::high_contrast());
        self.hide_archived();
        self.places.clear();
    }

    fn stop(&mut self, id: &str) {
        let root = root_of(&self.store, id).to_string();
        if let Some(w) = self.persisting.get_mut(&root) {
            w.stop();
        }
        self.limit_seen(&root);
        self.halt_goal(&root, "you stopped it");
        self.left_loop(&root, "the user stopped the {who}");
        if self.store.get(&root).is_some_and(Agent::busy) {
            if let Some(s) = self.booting.remove(&root) {
                self.starts.insert(root.clone(), s);
            }
            if self.starts.contains_key(&root) {
                self.drivers.iter_mut().filter(|d| d.id == root).for_each(|d| d.tree = true);
                return self.start_failed(&root, &serde_json::json!({"stopped": true}));
            }
        }
        if let Some(Err(e)) = self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.interrupt()) {
            self.shell.notice = Some(format!("Could not stop: {e}"));
        }
        if self.shell.handoff.as_deref() == Some(root.as_str()) {
            self.shell.handoff = None;
            (self.shell.notice_ok, self.shell.notice) = (false, Some("Handoff stopped, so no new chat was started".into()));
        }
    }

    fn deliver_now(&mut self, id: &str, uuid: &str) {
        let remote = self.store.get(id).is_some_and(|a| a.remote.is_some() && a.status == Status::Working);
        if remote && self.shell.handoff.as_deref() != Some(id) {
            if let Some(d) = self.drivers.iter_mut().find(|d| d.id == id) {
                let _ = d.steer(uuid);
            }
        }
    }

    fn said(&mut self, id: &str, text: &str, uuid: Option<String>) {
        let edits = self.store.get(id).map_or(0, |a| a.edits);
        self.edited.entry(id.into()).or_insert(edits);
        if let Some(t) = self.shell.config.thread(id).filter(|t| t.resolved) {
            t.resolved = false;
            self.shell.config.save();
        }
        if let (Some(s), Some(id)) = (self.start_of(id), uuid.clone()) {
            s.sent.push(Sent { id, text: text.into(), keep: false });
        }
        let by = agents::relay::by(text);
        let text = agents::relay::shown(text).unwrap_or_else(|| text.into());
        let streamed = uuid.is_some() && self.store.get(id).is_some_and(|a| agents::acp::provider(&a.model).is_none());
        if streamed && self.store.get(id).is_some_and(|a| a.status != Status::Working) {
            self.store.apply(id, AgentEvent::Doing("Sending your prompt".into()));
        }
        self.store.apply(id, AgentEvent::Text(Message { user: true, text, thinking: false, id: uuid, unread: streamed, by, ..Default::default() }));
        self.store.apply(id, AgentEvent::Status(Status::Working));
        self.scene.sync(&self.store);
    }

    fn send(&mut self, id: &str, text: &str) {
        if !self.ours {
            self.left_loop(id, "the user wrote to the {who}");
        }
        if !self.pass(id, text) && !goal::is(text) {
            self.shell.set_draft(&mut self.ui, id.into(), text);
        }
    }

    fn pass(&mut self, id: &str, text: &str) -> bool {
        let project = self.shell.config.project_of(id);
        if let Some(p) = project.filter(|p| p.paused) {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{} is paused: resume it on its Projects card to send messages", privacy::project(&p.name))));
            return false;
        }
        if let Some(folder) = self.store.get(id).map(|a| a.folder.clone())
            && self.overspent(&folder)
        {
            return false;
        }
        let project = self.shell.config.project_of(id);
        if let Some(args) = goal::command(text) {
            self.slash(Some(id.into()), "goal", args);
            return true;
        }
        if let Some(w) = self.persisting.get_mut(id) {
            w.asked();
        }
        if let Some(g) = self.shell.goals.get_mut(id).filter(|_| !goal::is(text)) {
            g.asked();
        }
        let first = project.filter(|p| p.coordinator == id && self.store.get(id).is_some_and(|a| a.messages.is_empty()));
        let text = &first.map_or(text.to_string(), |p| self.shell.config.with_pins(&p.folder, text));
        self.deliver_text(id, text)
    }

    fn send_own(&mut self, id: &str, text: &str, keep: bool) -> Option<String> {
        let n = self.drivers.len();
        let was = std::mem::replace(&mut self.ours, true);
        let passed = self.pass(id, text);
        self.ours = was;
        if !passed {
            return None;
        }
        let id = self.drivers.get(n).map_or(id.into(), |d| d.id.clone());
        if let Some(m) = self.start_of(&id).and_then(|s| s.sent.last_mut()).filter(|m| m.text.ends_with(text)) {
            m.keep = keep;
            if !keep {
                m.text.clear();
            }
        }
        Some(id)
    }

    fn deliver_text(&mut self, id: &str, text: &str) -> bool {
        let _step = stall::step("a message");
        let told = if self.unmoded.remove(id) { format!("{}\n\n{text}", modes::ULTRA_OFF) } else { text.to_string() };
        let note = self.shell.role_due(id, text).filter(|_| !self.store.get(id).is_some_and(|a| make::is(&a.model)));
        let lessons = self.store.get(id).and_then(|a| self.lessons_for(id, (&a.home, &a.model), text));
        let told = format!("{told}{}{}", note.as_deref().unwrap_or_default(), lessons.as_ref().map_or("", |l| &l.0));
        let sent = self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.prompt(&told));
        match sent {
            Some(Ok(uuid)) => {
                if note.is_some() {
                    self.shell.role_told(id);
                }
                self.lessons_told(id, lessons);
                self.said(id, text, Some(uuid));
            }
            Some(Err(e)) => {
                (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not send: {e}")));
                return false;
            }
            None if self.demo => self.said(id, text, None),
            None if self.restarts.iter().any(|r| r == id) => {
                (self.shell.notice_ok, self.shell.notice) = (false, Some("The session is restarting: send again in a moment".into()));
                return false;
            }
            None => return self.resume(id, text),
        }
        true
    }

    fn learns(&self) -> bool {
        self.shell.config.lessons && !self.demo
    }

    fn lessons_for(&self, id: &str, (home, model): (&std::path::Path, &str), text: &str) -> Option<(String, Vec<String>)> {
        if !self.learns() || make::is(model) {
            return None;
        }
        let files: Vec<&str> = self.store.get(id).into_iter().flat_map(|a| a.steps.iter().rev().take(20)).map(|s| s.path.as_str()).filter(|p| !p.is_empty()).collect();
        lessons::note(&self.shell.lessons, id, (home, lessons::model(model)), text, &files)
    }

    fn lessons_told(&self, id: &str, said: Option<(String, Vec<String>)>) {
        if let Some((a, (_, ids))) = self.store.get(id).zip(said) {
            lessons::told(&self.shell.lessons, id, (&a.home, lessons::model(&a.model)), &ids);
        }
    }

    fn noticed(&self, id: &str, kind: &'static str, text: &str) {
        if self.learns() {
            lessons::signal(&self.shell.lessons, root_of(&self.store, id), kind, text);
        }
    }

    fn learn(&self, id: &str) {
        let Some(a) = self.store.get(id).filter(|a| self.learns() && a.parent.is_none()) else { return };
        let closing = a.messages.iter().rev().find(|m| !m.user && !m.thinking && !m.marker).map_or(String::new(), |m| m.text.clone());
        let turn = lessons::Turn { chat: a.id.clone(), title: a.title.clone(), model: lessons::model(&a.model).into(), home: a.home.clone(), closing, mask: privacy::mask() };
        let (hub, proxy) = (self.shell.lessons.clone(), self.proxy.clone());
        let Some(input) = lessons::take(&hub, &turn, context::now()) else { return };
        let env = self.shell.config.agent_env();
        std::thread::spawn(move || {
            lessons::took(&hub, &turn, lessons::ask(&env, &input), context::now());
            _ = proxy.send_event(UserEvent::Lines);
        });
    }

    fn config_of(&self, id: &str) -> Config {
        let mut c = self.shell.config.clone();
        if let Some(mode) = self.shell.moded.get(id) {
            c.set_mode(mode);
        }
        match self.shell.config.project_of(id).map(|p| p.coordinator == id) {
            Some(true) => c.as_lead(),
            Some(false) => c.as_thread(true),
            None => {}
        }
        let model = self.store.get(id).map_or("", |a| a.model.as_str());
        c.stay_on(self.store.logins.get(id).map(String::as_str), model, accounts::exists);
        c
    }

    fn ultra(&self, id: &str) -> bool {
        self.shell.moded.get(id).is_some_and(|m| m == modes::ULTRACODE)
    }

    fn unmode(&mut self, id: &str) {
        let Some((name, mode)) = self.shell.moded.get(id).and_then(|m| config::WORK_MODES.into_iter().find(|w| w.1 == m)) else { return };
        self.shell.keep_mode(id, config::NO_MODE);
        self.persisting.remove(id);
        if mode != modes::ULTRACODE {
            let effort = self.shell.config.effort.clone();
            if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == id && mode == "feather" && a.effort.as_deref() == Some("low")) {
                a.effort = Some(effort);
            }
            let busy = self.store.get(id).is_some_and(|a| a.busy() || !a.tasks.is_empty());
            if self.drivers.iter().any(|d| d.id == id) && !self.restarts.iter().any(|r| r == id) {
                self.restarts.push(id.into());
                self.restart_idle();
            }
            let when = if busy { " once this turn and its background tasks end" } else { "" };
            return (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("{name} mode is off for this chat{when}")));
        }
        let claude = self.store.get(id).is_none_or(|a| modes::claude(&a.model));
        if let Some(d) = self.drivers.iter_mut().find(|d| d.id == id) {
            match claude {
                true => _ = d.set_ultracode(false),
                false => _ = self.unmoded.insert(id.into()),
            }
        }
        (self.shell.notice_ok, self.shell.notice) = (true, Some("Ultracode is off for this chat".into()));
    }

    /// False while the loader thread still reads the chat's long transcript; what needs all of it asks again at the next poll.
    fn ready(&mut self, id: &str) -> bool {
        let root = root_of(&self.store, id).to_string();
        let read = |s: &Self| s.watchers.iter().any(|w| w.reading(&root));
        if self.store.get(&root).is_none_or(|a| !a.lean) || (self.shell.reading.contains(&root) && !read(self)) {
            self.shell.reading.remove(&root);
            return true;
        }
        self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, &root, false));
        if read(self) {
            self.shell.reading.insert(root);
            return false;
        }
        true
    }

    /// Hands back an action whose chat is ready, or keeps it until then: a message waits in the chat's queue, where a restart does not lose it.
    fn when_read(&mut self, action: Action) -> Option<Action> {
        let id = match &action {
            Action::Send(id, _) | Action::Rewind(id, ..) | Action::Handoff(id, _) => id.clone(),
            _ => return Some(action),
        };
        let again = self.shell.reading.contains(&id);
        if self.drivers.iter().any(|d| d.id == id) || self.ready(&id) {
            return Some(action);
        }
        let said = match action {
            Action::Send(_, text) => {
                self.shell.hold(&id, &text, !again);
                "Reading this long chat, then your message is sent"
            }
            _ => {
                if !self.later.iter().any(|l| l.0 == id) {
                    self.later.push((id, action));
                }
                "Reading this long chat first"
            }
        };
        (self.shell.notice_ok, self.shell.notice) = (true, Some(said.into()));
        None
    }

    fn awaits_read(&self) -> bool {
        !self.shell.reading.is_empty() || !self.promoting.is_empty() || self.resuming.is_some()
    }

    fn act_later(&mut self) {
        for id in self.shell.reading.clone() {
            self.ready(&id);
        }
        let (wait, read): (Vec<_>, Vec<_>) = std::mem::take(&mut self.later).into_iter().partition(|l| self.shell.reading.contains(&l.0));
        self.later = wait;
        read.into_iter().for_each(|(_, action)| self.act(Some(action)));
    }

    fn whole(&mut self, id: &str) {
        self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, id, true));
    }

    fn args_for(&self, a: &agents::Agent) -> Vec<String> {
        let c = &self.config_of(&a.id);
        Config { model: a.model.clone(), chrome: a.chrome.unwrap_or(c.chrome), add_dirs: c.dirs_for(&a.home), folder: Some(self.design_folder(a)), ..c.clone() }.launch_args(None)
    }

    fn rules_for(&self, a: &agents::Agent) -> String {
        Config { folder: Some(self.design_folder(a)), ..self.config_of(&a.id) }.rules()
    }

    fn design_folder(&self, a: &agents::Agent) -> PathBuf {
        let here = a.here();
        if config::home_of(&here) == a.home { here } else { a.home.clone() }
    }

    fn resume(&mut self, from: &str, text: &str) -> bool {
        let _step = stall::step("starting a chat again");
        self.whole(from);
        let kept: Vec<String> = self.store.get(from).and_then(|a| a.unsent.as_ref()).into_iter().flatten().map(|k| k.1.clone()).collect();
        let text = if kept.iter().any(|k| k == text || agents::relay::shown(k).is_some_and(|k| k == text)) { "" } else { text };
        let all = [&kept[..], &[text.to_string()]].concat().join("\n\n");
        let unborn = self.shell.unborn.contains_key(from);
        if let Some(c) = self.unresumable(from).filter(|_| !unborn) {
            return self.carry_on(&c, all.trim_end());
        }
        let Some(a) = self.store.get(from).filter(|a| a.parent.is_none()) else { return false };
        if a.source == Source::External && a.busy() {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(BUSY_ELSEWHERE.into()));
            return false;
        }
        if let Some((provider, name)) = self.lost_login(from) {
            let to = agents::handoff::Dest { model: a.model.clone(), account: Some(self.shell.config.login_of(&provider).filter(|n| accounts::exists(n)).map_or_else(|| accounts::main_name(&provider), Into::into)) };
            let on = agents::handoff::login_label(&accounts::join(&provider, to.account.as_deref()));
            let carried = self.carry(from, all.trim_end(), Some(to), "").is_some();
            if carried {
                (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("The login {} was removed, so this chat carries on in a new chat on {}", privacy::account(&name), privacy::account(&on))));
            }
            return carried;
        }
        if a.cloud.is_some() {
            let said = format!("This is a cloud session: teleport it ({}) to send it messages here", self.shell.config.key("teleport"));
            (self.shell.notice_ok, self.shell.notice) = (false, Some(said));
            return false;
        }
        if a.folder.to_str().is_some_and(|f| f.starts_with('/')) {
            let said = format!("This session ran on another machine in {}: add that machine under Settings > Remotes, with a default folder that holds it, then send again", privacy::place(&a.folder));
            (self.shell.notice_ok, self.shell.notice) = (false, Some(said));
            return false;
        }
        if let Some(h) = remote::host(&a.folder) {
            remote::retry(h.remote.target());
        }
        let given = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let fork = a.source == Source::External && a.ended.is_none();
        let (model, effort, mode, home) = (a.model.clone(), a.effort.clone(), given(&a.mode), a.home.clone());
        let (launch, token, lead) = match self.shell.unborn.remove(from) {
            Some(u) => (Launch { model: Some(self.config_of(from).model_for(&model)), effort, mode, ..u.launch }, u.token, u.lead),
            None => {
                let mut launch = Launch { folder: a.here(), model: given(&a.model), effort: a.effort.clone(), mode: given(&a.mode), resume: Some(from.into()), fork, args: self.args_for(a), env: self.config_of(from).agent_env(), modes: self.config_of(from).modes(), standards: self.rules_for(a), login: self.config_of(from).login_key(&a.model) };
                let ultra = launch.modes.ultracode.then(|| launch.model.clone().unwrap_or_default());
                let token = self.call_args(&launch.folder, Some(from), &mut launch.args, ultra.as_deref());
                (launch, token, None)
            }
        };
        let id = if unborn { from.into() } else { launch.id() };
        let Some((id, _)) = self.start_as(id, &launch, "", token.as_ref()) else { return false };
        if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == from) {
            let gone = a.unsent.take().unwrap_or_default();
            a.messages.retain(|m| !gone.iter().any(|g| m.id.as_ref() == Some(&g.0)));
        }
        self.took_calls(&id, Some(from), token);
        self.move_goal(from, &id);
        self.store.fork(from, &id);
        self.watch_over(&id, &launch);
        self.shell.carry_role(from, &id, true);
        self.remote_by_default(from, &id);
        self.carry_dirs(&id);
        let pinned = unborn && lead.is_none() && kept.is_empty() && !make::is(&model);
        if let Some(folder) = lead {
            self.crown(&folder, &id);
        }
        if kept.is_empty() && text.is_empty() {
            return true;
        }
        self.shell.aim_at(from, &id);
        for k in &kept {
            _ = self.send_own(&id, k, true);
        }
        if !text.is_empty() {
            let text = if pinned { self.shell.config.with_pins(&home, text) } else { text.into() };
            self.send(&id, &text);
        }
        self.starting(&id);
        true
    }

    fn starting(&mut self, id: &str) {
        if self.store.get(id).is_some_and(|a| !a.doing.is_empty()) {
            self.store.apply(id, AgentEvent::Doing("Starting Claude".into()));
        }
    }

    fn carry_on(&mut self, c: &agents::chats::Chat, text: &str) -> bool {
        self.carry(&c.id, text, None, &agents::chats::why(c)).is_some()
    }

    fn carry(&mut self, id: &str, text: &str, to: Option<agents::handoff::Dest>, skip: &str) -> Option<String> {
        self.whole(id);
        let a = self.store.get(id).filter(|_| !text.is_empty())?;
        let said: Vec<(bool, &str)> = a.messages.iter().filter(|m| !m.thinking && m.text != skip && !m.text.starts_with(agents::handoff::MOVED)).map(|m| (m.user, m.text.as_str())).collect();
        let name = agents::acp::provider(&a.model).map_or("Claude", |p| p.0.name);
        let why = match a.limited_until.filter(|u| *u > context::now()) {
            Some(until) => format!("stopped because {}", agents::handoff::stopped(&self.shell.own_key(&self.store, a), until)),
            None => format!("{name} could not resume"),
        };
        let (prompt, title) = (agents::handoff::carried(&a.title, name, &why, &said, text), agents::handoff::titled(&a.title));
        let config = self.handoff_config(a, to);
        self.rejoin(id, self.store.called.contains_key(id));
        let new = self.launch_as(config, &prompt, true);
        self.joining = None;
        let new = new?;
        self.relink(id, &new);
        self.move_goal(id, &new);
        if let Some(m) = self.starts.get_mut(&new).and_then(|s| s.sent.last_mut()) {
            m.text = if text == agents::handoff::CARRY_ON { String::new() } else { text.into() };
        }
        self.store.apply(&new, AgentEvent::Title(title));
        self.scene.sync(&self.store);
        self.shell.follow(&mut self.ui, id, &new);
        Some(new)
    }

    fn ping(&mut self, from: Option<&str>, picks: Vec<ping::Pick>, text: &str) {
        if let Some(id) = from {
            self.whole(id);
        }
        let (source, many, mut failed) = (from.and_then(|id| self.store.get(id)).cloned(), picks.len() > 1, 0);
        for pick in &picks {
            let (mut c, prompt) = match &source {
                Some(a) => {
                    let name = agents::acp::provider(&a.model).map_or("Claude", |p| p.0.name);
                    let said: Vec<(bool, &str)> = a.messages.iter().filter(|m| !m.thinking && !m.aside()).map(|m| (m.user, m.text.as_str())).collect();
                    let to = agents::handoff::Dest { model: pick.model.clone(), account: None };
                    (self.handoff_config(a, Some(to)), agents::handoff::carried(&a.title, name, ping::WHY, &said, text))
                }
                None => {
                    let c = self.shell.config.clone();
                    (Config { model: pick.model.clone(), worktree: c.worktree || many, ..c }, text.to_string())
                }
            };
            if let Some(e) = &pick.effort {
                c.effort = e.clone();
            }
            let Some(new) = self.launch_as(c, &prompt, true) else {
                failed += 1;
                continue;
            };
            if source.is_some()
                && let Some(m) = self.starts.get_mut(&new).and_then(|s| s.sent.last_mut())
            {
                m.text = text.into();
            }
            self.store.apply(&new, AgentEvent::Title(format!("{}: {}", pick.name, agents::named(text))));
            self.scene.sync(&self.store);
            self.shell.open_beside(&mut self.ui, new);
        }
        if failed == picks.len() {
            match from {
                Some(id) => self.shell.set_draft(&mut self.ui, id.into(), text),
                None => self.shell.open_prompt(&mut self.ui, text),
            }
        }
    }

    fn second_pick(&self, a: &agents::Agent) -> Option<ping::Pick> {
        let (c, choices) = (&self.shell.config, self.shell.config.model_choices());
        if !c.second_model.trim().is_empty() {
            return ping::said(&c.second_model, c, &choices);
        }
        let of = |id: &str| agents::acp::provider(id).map(|p| p.0.id);
        let other = choices.iter().find(|m| of(&m.1) != of(&a.model)).or_else(|| choices.iter().find(|m| m.1 != a.model))?;
        Some(ping::Pick { model: other.1.clone(), name: other.0.clone(), effort: None })
    }

    fn second(&mut self, id: &str) {
        self.whole(id);
        let Some(a) = self.store.get(id).cloned() else { return };
        let Some(pick) = self.second_pick(&a) else {
            (self.shell.notice_ok, self.shell.notice) = (false, Some("There is no other model for a second opinion: set one in Settings > Behaviour".into()));
            return;
        };
        let asked = a.messages.iter().rev().find(|m| m.typed()).map_or("", |m| m.text.as_str());
        let reply = a.messages.iter().rev().find(|m| !m.user && !m.aside()).map_or("", |m| m.text.as_str());
        let mut c = self.handoff_config(&a, Some(agents::handoff::Dest { model: pick.model.clone(), account: None }));
        (c.mode, c.role, c.ultracode) = ("manual".into(), String::new(), false);
        if let Some(e) = pick.effort {
            c.effort = e;
        }
        let Some(new) = self.launch_as(c, &ping::second(asked, reply, &a.files.keys().cloned().collect::<Vec<_>>()), false) else { return };
        self.store.apply(&new, AgentEvent::Title(format!("Second opinion: {}", a.title)));
        self.store.called.insert(new.clone(), id.into());
        self.seconds.insert(new, pick.name.clone());
        self.scene.sync(&self.store);
        (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("{} is reading the changes for a second opinion", pick.name)));
    }

    fn seconded(&mut self, fired: &[(String, Alert)]) {
        if fired.iter().any(|f| f.1 == Alert::Finished) {
            self.budgets();
        }
        for (id, kind) in fired.iter().filter(|f| matches!(f.1, Alert::Finished | Alert::Failed)) {
            if let Some(name) = self.seconds.remove(id) {
                let said = self.store.get(id).and_then(|a| a.messages.iter().rev().find(|m| !m.user && !m.aside() && !m.marker)).map(|m| m.text.clone());
                let Some(caller) = self.store.called.get(id).cloned() else { continue };
                let (ok, text) = match said.filter(|_| *kind == Alert::Finished) {
                    Some(t) => (true, format!("**Second opinion from {name}**\n\n{t}")),
                    None => (false, format!("{name} could not give a second opinion: open its chat to see why")),
                };
                let first = text.lines().filter(|l| !l.is_empty()).nth(1).map_or_else(|| text.clone(), |l| format!("{name}: {l}"));
                (self.shell.notice_ok, self.shell.notice) = (ok, Some(ui::inspect::short(&first, 140).to_string()));
                self.store.apply(&caller, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
                continue;
            }
            let edits = self.store.get(id).map_or(0, |a| a.edits);
            let before = self.edited.remove(id).unwrap_or(edits);
            let c = &self.shell.config;
            let plain = self.store.get(id).is_some_and(|a| a.parent.is_none()) && self.drivers.iter().any(|d| d.id == *id);
            let led = self.store.called.contains_key(id) || self.shell.goals.contains_key(id) || c.projects.iter().any(|p| p.coordinator == *id);
            if c.second_opinion && *kind == Alert::Finished && edits > before && plain && !led && !self.demo {
                self.second(id);
            }
        }
    }

    fn budgets(&mut self) {
        let c = &self.shell.config;
        if self.demo || !c.projects.iter().any(|p| budget::limits(p).iter().any(Option::is_some)) {
            self.shell.config.over.clear();
            return;
        }
        let files = usage::lock(&self.shell.history.hub).files.clone();
        let (now, offset) = (context::now(), platform::utc_offset());
        let over = c.projects.iter().filter(|p| budget::limits(p).iter().any(Option::is_some)).filter_map(|p| Some((p.folder.clone(), budget::over(p, budget::spent(&files, &p.folder.display().to_string(), now, offset))?)));
        self.shell.config.over = over.collect();
        if self.budgeted.is_none_or(|t| t.elapsed() > BUDGET_EVERY) {
            self.budgeted = Some(Instant::now());
            self.shell.read_usage();
        }
    }

    fn overspent(&mut self, folder: &std::path::Path) -> bool {
        self.budgets();
        let home = config::home_of(folder);
        let c = &self.shell.config;
        let Some((at, why)) = c.over.iter().find(|o| home.starts_with(&o.0)) else { return false };
        let name = c.projects.iter().find(|p| p.folder == *at).map_or(String::new(), |p| privacy::project(&p.name).to_string());
        (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{name} {why}")));
        true
    }

    fn back_up(&mut self) {
        config::finish_saves();
        self.shell.config.save();
        config::finish_saves();
        let day = {
            let (y, m, d) = usage::civil(context::now() as i64 / 86_400);
            format!("{y}-{m:02}-{d:02}")
        };
        let name = format!("nova-settings-{day}.toml");
        let Some(to) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).set_file_name(&name).add_filter("Nova settings", &["toml"]).save_file()) else { return };
        (self.ui.input.down, self.dragging) = (false, false);
        (self.shell.notice_ok, self.shell.notice) = match backup::save(&to) {
            Ok(()) => (true, Some(format!("Settings saved to {}", privacy::place(&to)))),
            Err(e) => (false, Some(format!("Could not save the backup: {e}"))),
        };
    }

    fn restore_backup(&mut self) {
        let Some(from) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).add_filter("Nova settings", &["toml"]).pick_file()) else { return };
        (self.ui.input.down, self.dragging) = (false, false);
        self.shell.config.save();
        config::finish_saves();
        (self.shell.notice_ok, self.shell.notice) = match backup::restore(&from) {
            Ok(()) => (true, Some("Settings restored. Quit Nova and open it again to use them; settings you change before that are not kept".into())),
            Err(e) => (false, Some(format!("Nothing was restored: {e}"))),
        };
    }

    fn carry_dirs(&mut self, id: &str) {
        let Some(dirs) = self.store.get(id).map(|a| a.dirs.clone()).filter(|d| !d.is_empty()) else { return };
        if let Some(d) = self.drivers.iter_mut().find(|d| d.id == id) {
            _ = d.ask(agents::dirs::request(&dirs));
        }
        self.dirs.insert(id.into(), dirs);
        if !self.demo {
            agents::dirs::save(&self.dirs);
        }
    }

    fn set_dirs(&mut self, id: &str, dirs: Vec<PathBuf>) {
        let Some(a) = self.store.agents.iter().find(|a| a.id == id) else { return };
        let said = match (dirs.iter().find(|d| !a.dirs.contains(d)), a.dirs.iter().find(|d| !dirs.contains(d))) {
            (Some(d), _) => format!("Added {}", agents::dirs::shown(d)),
            (_, Some(d)) => format!("Removed {}", agents::dirs::shown(d)),
            _ => return,
        };
        let before = a.dirs.iter().map(|d| d.to_string_lossy()).collect::<Vec<_>>().join("
");
        let live = match self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.ask(agents::dirs::request(&dirs))) {
            Some(Ok(request)) => self.asked.insert((id.into(), request), (id.into(), "dirs".into(), before)).is_none(),
            Some(Err(e)) => return (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not change the chat's folders: {e}"))),
            None => false,
        };
        self.keep_dirs(id, dirs);
        (self.shell.notice_ok, self.shell.notice) = (true, Some(if live { said } else { format!("{said} for when this chat runs again") }));
    }

    fn add_dir(&mut self, id: Option<&str>, dir: PathBuf) {
        let shown = agents::dirs::shown(&dir);
        let Some(id) = id else {
            let place = remote::name(&dir).map_or(String::new(), |n| format!(" on {}", privacy::server(&n)));
            if !self.shell.config.add_dirs.contains(&dir) {
                self.shell.config.add_dirs.push(dir);
                self.shell.config.save();
            }
            return (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("New agents{place} can use {shown}")));
        };
        let Some(mut dirs) = self.store.get(id).map(|a| a.dirs.clone()) else { return };
        if dirs.contains(&dir) {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("This chat already has {shown}")));
        }
        dirs.push(dir);
        self.set_dirs(id, dirs);
    }

    fn find_dir(&mut self, id: Option<String>, folder: PathBuf, args: &str) {
        let name = remote::name(&folder).unwrap_or_default();
        let (ok, said) = match agents::dirs::resolve_far(args, &folder) {
            _ if args.is_empty() => {
                if let Some(id) = &id {
                    self.shell.suggest(&mut self.ui, id, "/add-dir ");
                }
                (true, format!("Type the folder on {name} after /add-dir, such as /add-dir ~/code"))
            }
            _ if self.demo => (true, format!("The demo looks for nothing on {name}")),
            Err(e) => (false, e),
            Ok(wanted) => {
                let (tx, proxy, said) = (self.found_dirs.0.clone(), self.proxy.clone(), format!("Looking for {wanted} on {name}…"));
                std::thread::spawn(move || {
                    _ = tx.send((id, remote::folder(&folder, &wanted)));
                    _ = proxy.send_event(UserEvent::Lines);
                });
                (true, said)
            }
        };
        (self.shell.notice_ok, self.shell.notice) = (ok, Some(said));
    }

    fn keep_dirs(&mut self, id: &str, dirs: Vec<PathBuf>) {
        if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == id) {
            a.dirs.clone_from(&dirs);
        }
        if dirs.is_empty() {
            self.dirs.remove(id);
        } else {
            self.dirs.insert(id.into(), dirs);
        }
        if !self.demo {
            agents::dirs::save(&self.dirs);
        }
    }

    // the CLI cannot turn Claude in Chrome on live (mcp_toggle only knows servers it started with, and saves to ~/.claude.json), so the session restarts
    fn browser(&mut self, id: &str) {
        let Some(a) = self.store.get(id) else { return };
        let (on, wait) = (!a.chrome.unwrap_or(self.shell.config.chrome), a.busy() || !a.tasks.is_empty());
        let when = match (self.demo, wait) {
            (true, _) => "the demo restarts nothing",
            (_, true) => "the session restarts with it once this turn and its background tasks end",
            _ => "the session restarted with it and carries on",
        };
        self.store.apply(id, AgentEvent::Chrome(on));
        let text = format!("**Claude in Chrome {}:** {when}", if on { "on" } else { "off" });
        self.store.apply(id, AgentEvent::Text(Message { user: false, text, thinking: false, id: None, ..Default::default() }));
        if !self.demo && !self.restarts.iter().any(|r| r == id) {
            self.restarts.push(id.into());
        }
        self.restart_idle();
    }

    /// Once `claude auth status` or Codex's token names the plan, the model lists lock what it cannot use, and a default set to one of those moves off it.
    fn follow_plan(&mut self) {
        let (plan, codex) = { let s = setup::lock(&self.shell.setup); (s.plan.clone(), s.codex_plan.clone()) };
        if !ui::bar::set_plan(plan, codex) {
            return;
        }
        let c = &mut self.shell.config;
        if ui::bar::locked(&c.model).is_some() {
            if let Some((_, id)) = c.model_choices().into_iter().find(|m| ui::bar::locked(&m.1).is_none()) {
                c.model = id;
                c.save();
            }
        }
    }

    fn restart_idle(&mut self) {
        let store = &self.store;
        let ready: Vec<&String> = self.restarts.iter().filter(|id| store.get(id).is_some_and(|a| !a.busy() && a.tasks.is_empty())).collect();
        self.drivers.retain(|d| !ready.contains(&&d.id));
    }

    fn may_end(&self, id: &str) -> bool {
        let live = |id: &str| self.drivers.iter().any(|d| d.id == id);
        let rests = |a: &Agent| {
            let waits = a.tools.keys().any(|t| WAKERS.contains(&t.as_str()));
            a.status == Status::Waiting && a.tasks.is_empty() && !a.messages.is_empty() && a.unsent.is_none() && !waits
        };
        self.store.get(id).is_some_and(rests)
            && self.free(id)
            && self.remote_chosen.get(id) != Some(&true)
            && !self.starts.contains_key(id)
            && !self.shell.has_queued(id)
            && !self.shell.goals.get(id).is_some_and(goal::Goal::working)
            && !self.shell.team.loops.iter().any(|l| l.state == team::State::On && [&l.caller, &l.builder, &l.checker].into_iter().any(|c| c == id))
            && !self.reports.iter().any(|r| r.caller == id || r.chat == id)
            && !self.owed.contains(id)
            && !self.store.called.iter().any(|(chat, by)| (chat == id && live(by)) || (by == id && self.store.get(chat).is_some_and(Agent::busy)))
            && !self.store.agents.iter().any(|a| a.id != id && a.busy() && root_of(&self.store, &a.id) == id)
            && self.unresumable(id).is_none()
    }

    fn end_idle(&mut self) {
        let after = Duration::from_secs(u64::from(self.shell.config.idle_end) * 60);
        if self.demo || after.is_zero() {
            return self.resting.clear();
        }
        let idle: Vec<String> = self.drivers.iter().map(|d| d.id.clone()).filter(|id| self.may_end(id)).collect();
        let over = rested(&mut self.resting, idle, Instant::now(), after);
        self.drivers.retain(|d| !over.contains(&d.id));
    }

    /// Forks the session from just before user message `at`, with that message back in the prompt; `restore` also puts files back as they were then.
    fn rewind(&mut self, from: &str, at: &str, restore: bool, resend: Option<String>, found: Option<Option<String>>) {
        self.whole(from);
        let Some(a) = self.store.get(from).cloned() else { return };
        if let Some(name) = remote::name(&a.folder).filter(|_| self.demo) {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("The demo starts nothing on {}", privacy::server(&name))));
        }
        let Some(keep) = a.messages.iter().position(|m| m.id.as_deref() == Some(at)) else {
            return if let Some(text) = resend { self.shell.set_draft(&mut self.ui, from.into(), &text) };
        };
        if restore && a.busy() {
            if let Some(text) = resend {
                self.shell.set_draft(&mut self.ui, from.into(), &text);
            }
            return (self.shell.notice_ok, self.shell.notice) = (false, Some("Stop the agent before restoring files".into()));
        }
        let env = self.config_of(from).agent_env();
        let parent = match found {
            Some(parent) => parent,
            None => {
                let (tx, rx) = channel();
                let (folder, from, at, roots, proxy) = (a.folder.clone(), from.to_string(), at.to_string(), self.shell.roots.clone(), self.proxy.clone());
                std::thread::spawn(move || {
                    let found = if remote::split(&folder).is_some() {
                        remote::parent(&folder, &from, &at).map_err(|e| e.to_string())
                    } else {
                        roots.iter().find_map(|r| agents::export::find_in(r, &from)).map(|t| agents::export::parent_of(&t, &at)).ok_or_else(|| "This session has no transcript to rewind".to_string())
                    };
                    _ = tx.send((from, at, restore, resend, found));
                    _ = proxy.send_event(UserEvent::Lines);
                });
                self.looked.push(rx);
                return if let Some(name) = remote::name(&a.folder) { (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("Reading this session on {}…", privacy::server(&name)))) };
            }
        };
        if restore {
            let mut cmd = remote::command(&a.folder, &["claude", "-p", "--resume", from, "--rewind-files", at], &agents::driver::checkpoints(env.clone()));
            let ((tx, rx), folder, proxy) = (channel(), a.folder.clone(), self.proxy.clone());
            self.rewound.push((rx, None));
            std::thread::spawn(move || {
                _ = tx.send(match cmd.output() {
                    Ok(o) if o.status.success() => Ok(()),
                    Ok(o) => {
                        remote::refused(&folder, &String::from_utf8_lossy(&o.stderr));
                        Err(format!("Could not restore files: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("claude failed")))
                    }
                    Err(e) => Err(format!("Could not restore files: {e}")),
                });
                _ = proxy.send_event(UserEvent::Lines);
            });
        }
        let given = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let mut args = self.args_for(&a);
        args.extend(parent.iter().flat_map(|p| ["--resume-session-at".to_string(), p.clone()]));
        let resume = parent.as_ref().map(|_| from.to_string());
        let ultra = self.ultra(from).then_some(a.model.as_str());
        let folder = a.here();
        let token = self.call_args(&folder, Some(from), &mut args, ultra);
        let launch = Launch { folder, model: given(&a.model), effort: a.effort.clone(), mode: given(&a.mode), fork: resume.is_some(), resume, args, env, modes: self.config_of(from).modes(), standards: self.rules_for(&a), login: self.config_of(from).login_key(&a.model) };
        let Some((id, _)) = self.start(&launch, "", token.as_ref()) else {
            if let Some(text) = resend {
                self.shell.set_draft(&mut self.ui, from.into(), &text);
            }
            return;
        };
        self.took_calls(&id, Some(from), token);
        self.store.fork_at(from, &id, keep);
        self.watch_over(&id, &launch);
        self.shell.carry_role(from, &id, false);
        self.remote_by_default(from, &id);
        self.carry_dirs(&id);
        self.scene.sync(&self.store);
        match resend {
            None => self.shell.open_aimed_with(&mut self.ui, id, Some(a.messages[keep].text.as_str()).filter(|t| !goal::ours(t)).unwrap_or_default()),
            Some(text) => {
                self.shell.open_aimed_with(&mut self.ui, id.clone(), "");
                if let Some(last) = self.rewound.last_mut().filter(|_| restore) {
                    last.1 = Some((id, text));
                } else {
                    self.send(&id, &text);
                }
            }
        }
    }

    fn start(&mut self, launch: &Launch, prompt: &str, token: Option<&Token>) -> Option<(String, Option<String>)> {
        self.start_as(launch.id(), launch, prompt, token)
    }

    fn start_as(&mut self, id: String, launch: &Launch, prompt: &str, token: Option<&Token>) -> Option<(String, Option<String>)> {
        if let Some(name) = remote::name(&launch.folder).filter(|_| self.demo) {
            (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("The demo starts nothing on {}", privacy::server(&name))));
            return None;
        }
        if let (Some(s), Some((token, calls, _))) = (&self.calls, token) {
            s.bind(token.clone(), &id, *calls);
        }
        let refresh = (!self.demo && remote::split(&launch.folder).is_none()).then(|| self.shell.nova_refresh(&launch.folder));
        let task = token.and_then(|t| t.2.as_ref()).map(|(dir, _)| (dir.clone(), self.shell.config.projects.clone()));
        let (tx, proxy, own) = (self.lines.0.clone(), self.proxy.clone(), id.clone());
        let on_line = move |id: &str, line| {
            let _ = tx.send((id.to_string(), line));
            let _ = proxy.send_event(UserEvent::Lines);
        };
        let tell = on_line.clone();
        let (folder, far) = (launch.folder.clone(), remote::split(&launch.folder).is_some());
        let before = move || {
            if !far && !folder.is_dir() {
                return;
            }
            if let Some(refresh) = refresh {
                refresh();
            }
            if let Some((dir, projects)) = task {
                if let Err(e) = context::join(&dir, &own, &projects) {
                    tell(&own, Some(serde_json::json!({"type": "nova_unshared", "said": format!("Could not make the shared memory folder {}: {e}", dir.display())})));
                }
            }
        };
        let mut driver = Driver::spawn(id.clone(), launch, before, on_line);
        let uuid = (!prompt.is_empty()).then(|| driver.prompt(prompt).ok()).flatten();
        self.drivers.push(driver);
        self.starts.insert(id.clone(), Start { launch: launch.clone(), token: token.cloned(), lead: None, from: None, sent: Vec::new(), reply: None, run: None, at: Instant::now() });
        Some((id, uuid))
    }

    fn started(&mut self, id: &str) {
        let Some(mut s) = self.starts.remove(id) else { return };
        if let Some((reply, said)) = s.reply.take() {
            _ = reply.send(Ok(said));
        }
        self.booting.insert(id.into(), s);
    }

    fn start_of(&mut self, id: &str) -> Option<&mut Start> {
        match self.starts.get_mut(id) {
            Some(s) => Some(s),
            None => self.booting.get_mut(id),
        }
    }

    fn start_failed(&mut self, id: &str, line: &Value) {
        let Some(mut s) = self.starts.remove(id) else { return };
        let said = line["said"].as_str().unwrap_or_default();
        let model = s.launch.model.clone().unwrap_or_default();
        let missing = line["missing"] == true && agents::acp::provider(&model).is_none();
        let local = local::is(&model);
        let folder = s.launch.folder.clone();
        let stopped = line["stopped"] == true;
        let why = match (missing, local) {
            _ if stopped => "Stopped before it started".to_string(),
            (true, _) => {
                crash::log(&format!("Could not start claude in {}: {said}", folder.display()));
                "Claude Code is not installed: install it in Manage > Installation".to_string()
            }
            (false, local) => {
                crash::log(&format!("Could not start {} in {}: {said}", if model.is_empty() { "claude" } else { &model }, folder.display()));
                if local { said.to_string() } else { format!("Could not start the agent: {said}") }
            }
        };
        self.drivers.retain(|d| d.id != id);
        self.restarts.retain(|r| r != id);
        self.persisting.remove(id);
        self.shell.apps.ended(id);
        let pursued = goal::unstarted(&mut self.shell.goals, id, unsent_goal(&mut s.sent));
        self.shell.save_goal(id);
        let told = s.reply.map(|(reply, _)| reply.send(Err(why.clone()))).is_some();
        let (mut typed, kept) = self.store.agents.iter_mut().find(|a| a.id == id).map(|a| take_unsent(&mut a.messages, s.sent)).unwrap_or_default();
        let pins = self.shell.config.pins_said(&config::home_of(&folder));
        typed.iter_mut().for_each(|t| *t = t.strip_prefix(pins.as_str()).unwrap_or(t).to_string());
        typed = typed.into_iter().map(|t| agents::relay::typed(&t).unwrap_or(t)).collect();
        typed.extend(self.rewound.iter_mut().find_map(|r| r.1.take_if(|r| r.0 == id)).map(|r| r.1));
        let waiting: Vec<usize> = self.shell.config.schedules.iter().enumerate().filter(|(_, r)| r.queued && r.bound() == Some(id) && self.shell.queue_holds(id, &r.prompt)).map(|(i, _)| i).collect();
        let prompts: Vec<&str> = waiting.iter().map(|i| self.shell.config.schedules[*i].prompt.as_str()).collect();
        let queued = self.shell.queued.remove(id).map(|q| agents::relay::typed_only(&q, &prompts));
        typed.extend(queued.filter(|q| !q.is_empty()));
        let (old, from) = if s.lead.is_some() { (s.from, None) } else { (None, s.from) };
        let begun = s.launch.resume.is_some() && !s.launch.fork;
        let keep = from.is_none() && (begun || pursued.is_some() || !typed.is_empty() || self.shell.has_draft(&self.ui, id) || !(told || s.run.is_some()));
        if keep {
            if s.lead.is_some() {
                match &old {
                    Some(old) => self.relink(id, old),
                    None if self.shell.config.forget(&[id]) => self.shell.config.save(),
                    None => {}
                }
            }
            if !begun {
                self.shell.unborn.insert(id.into(), Unborn { launch: s.launch, token: s.token, lead: s.lead });
            }
            self.shell.role_lost(id);
            let ends = if stopped { vec![AgentEvent::Status(Status::Done), AgentEvent::Exited] } else { vec![AgentEvent::Failed(why.clone()), AgentEvent::Exited, AgentEvent::Status(Status::Error)] };
            ends.into_iter().for_each(|e| self.store.apply(id, e));
        } else {
            self.unstart(id, from.as_deref());
        }
        let back = from.unwrap_or_else(|| id.into());
        self.shell.hand_draft(&mut self.ui, id, &back);
        if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == back) {
            a.unsent = Some(kept.iter().map(|(m, text)| (m.id.clone().unwrap_or_default(), text.clone())).collect());
            a.messages.extend(kept.into_iter().map(|k| k.0));
        }
        if !typed.is_empty() {
            self.shell.set_draft(&mut self.ui, back.clone(), &typed.join("\n\n"));
        }
        if let Some(goal) = pursued {
            self.shell.goal_back(&mut self.ui, &back, &goal);
        }
        if self.shell.handoff.as_deref() == Some(id) {
            self.shell.handoff = None;
            self.shell.handoffs.to = None;
        }
        if missing {
            self.shell.open_setup(&mut self.ui);
        }
        (self.shell.notice_ok, self.shell.notice) = (stopped, Some(why.clone()));
        let run = s.run.and_then(|run| schedule::unsent(&mut self.shell.config.schedules, &run, id));
        for i in waiting.into_iter().chain(run) {
            self.schedule_ran(i, Some(why.clone()));
        }
        if local {
            local::refresh();
        }
        self.scene.sync(&self.store);
    }

    fn unstart(&mut self, id: &str, from: Option<&str>) {
        if let Some(from) = from {
            self.relink(id, from);
            self.move_goal(id, from);
            self.shell.aim_at(id, from);
        }
        if self.shell.goals.remove(id).is_some() {
            self.shell.save_goal(id);
        }
        self.store.agents.retain(|a| a.id != id);
        self.store.called.remove(id);
        self.store.leads.remove(id);
        self.store.tasks.remove(id);
        self.owed.remove(id);
        self.seen.remove(id);
        if self.shell.team.forget(id) {
            self.shell.team.save();
        }
        if self.shell.config.forget(&[id]) {
            self.shell.config.save();
        }
    }

    fn take_calls(&mut self) {
        let _step = stall::step("tool calls");
        if !self.hidden && self.last_frame <= self.called_at && self.called_at.elapsed() < CALLS_WAIT {
            return;
        }
        self.called_at = Instant::now();
        let mut unread = Vec::new();
        while let Some(c) = self.calling.pop_front() {
            let to = c.args["chat"].as_str().filter(|_| matches!(c.tool.as_str(), "start_chat" | "send_message")).unwrap_or_default().to_string();
            if !to.is_empty() && !self.drivers.iter().any(|d| d.id == to) && !self.ready(&to) {
                unread.push(c);
                continue;
            }
            self.call(c);
            if !self.hidden && self.called_at.elapsed() >= CALLS_A_FRAME {
                break;
            }
        }
        self.calling.extend(unread);
    }

    fn poll(&mut self) {
        let _step = stall::step("the poll");
        self.polled = Some(Instant::now());
        for (reply, said) in self.starts.values_mut().filter(|s| s.at.elapsed() >= START_REPLY).filter_map(|s| s.reply.take()) {
            _ = reply.send(Ok(said));
        }
        self.take_restored();
        if !self.demo && self.models_at.elapsed() >= MODELS_EVERY {
            self.models_at = Instant::now();
            for p in agents::acp::PROVIDERS.iter().filter(|p| self.shell.config.providers.iter().any(|x| x == p.id)) {
                self.discover(p, self.shell.config.login_of(p.id).map(String::from));
            }
        }
        if local::fresh() {
            self.servers_answered();
        }
        if self.rooted.is_none_or(|t| t.elapsed() >= ROOTS_EVERY) {
            let first = self.rooted.is_none();
            self.rooted = Some(Instant::now());
            let looking = stall::step("account folders");
            let roots = accounts::config_roots();
            drop(looking);
            if first && !self.demo {
                agents::search::warm(roots.clone());
            }
            if self.watch {
                let skip = self.watchers.first().map(|w| w.skip.clone()).unwrap_or_default();
                self.watchers.retain(|w| roots.contains(&w.home));
                let new: Vec<PathBuf> = roots.iter().filter(|r| !self.watchers.iter().any(|w| &w.home == *r)).cloned().collect();
                for root in new {
                    let mut w = Watcher::background(root);
                    w.skip.clone_from(&skip);
                    self.watchers.push(w);
                }
            }
            self.shell.roots = roots;
            if first {
                self.budgets();
            }
        }
        for watcher in &mut self.watchers {
            watcher.limit = self.shell.config.max_strands as usize;
            watcher.poll(&mut self.store);
        }
        let (wait, read): (Vec<_>, Vec<_>) = std::mem::take(&mut self.promoting).into_iter().partition(|id| self.watchers.iter().any(|w| w.reading(id)));
        self.promoting = wait;
        read.iter().for_each(|id| self.lead_with(id));
        self.act_later();
        self.store.pinned = self.shell.pinned_chats();
        self.store.pinned.extend(self.shell.team.chats());
        for id in &self.store.pinned.clone() {
            self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, id));
        }
        self.store.pinned.extend(self.shell.unborn.keys().cloned());
        if self.watch {
            let limits = self.store.limits.clone();
            self.kiro.poll(&mut self.store, self.shell.config.providers.iter().any(|p| p == "kiro"));
            if self.store.limits != limits {
                self.save_limits();
                self.usage_alerts();
            }
        }
        self.list_remotes();
        if self.demo {
            agents::demo::tick(&mut self.store);
        }
        self.run_schedules(true);
        self.continue_reset();
        self.restart_idle();
        self.end_idle();
        self.follow_plan();
        for a in self.store.agents.iter_mut().filter(|a| a.dirs.is_empty()) {
            if let Some(d) = self.dirs.get(&a.id) {
                a.dirs.clone_from(d);
            }
        }
        self.joint_tend();
        self.pilot();
        self.advance();
        self.refresh_usage();
        self.resume_interrupted();
        self.store.expire(SystemTime::now());
        let store = &self.store;
        self.drivers.retain(|d| store.get(&d.id).is_some());
        self.shell.previews.keep(|id| store.get(id).map(Agent::busy));
        self.shell.apps.keep(|id| store.get(id).is_some());
        self.ui.slots = self.shell.apps.slots();
        if let Some(s) = &self.calls {
            s.keep(|caller| self.drivers.iter().any(|d| d.id == caller));
        }
        if !self.shell.config.calls && self.calls.as_ref().is_some_and(calls::Server::idle) {
            self.calls = None;
        }
        self.note_running();
        self.store.lead_runs();
        let drawn = stall::step("the scene");
        self.scene.sync(&self.store);
        drop(drawn);
        if let Some((chat, since, note)) = self.toast_open.take() {
            self.open_chat(chat, since, note);
        }
        self.alert();
        self.share();
    }

    fn servers_answered(&mut self) {
        if self.shell.config.sync_local() {
            self.shell.config.save();
        }
        ui::bar::set_models(self.shell.config.picks());
        for d in self.drivers.iter_mut().filter(|d| d.window > 0) {
            let Some(a) = self.store.agents.iter_mut().find(|a| a.id == d.id) else { continue };
            let Some(real) = local::told(&a.model).filter(|n| *n != d.window) else { continue };
            (d.window, a.context_window) = (real, real);
            match local::too_small(&a.model) {
                Some(why) => (self.shell.notice_ok, self.shell.notice) = (false, Some(why)),
                None if self.restarts.contains(&a.id) => {}
                None => self.restarts.push(a.id.clone()),
            }
        }
        self.restart_idle();
    }

    // sessions on each remote are listed on a thread now and then; a password remote waits until this run already knows its password
    fn list_remotes(&mut self) {
        let hosts = &self.shell.config.remotes;
        for a in self.store.agents.iter_mut().filter(|a| a.folder.to_str().is_some_and(|f| f.starts_with('/'))) {
            if let Some(f) = remote::adopt(&a.folder, hosts) {
                a.folder = f;
                a.home = remote::adopt(&a.home, hosts).map_or_else(|| config::home_of(&a.folder), |h| config::home_of(&h));
            }
        }
        if self.watch && self.listed.1.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
            self.listed.1 = Some(Instant::now());
            for h in hosts.iter().filter(|h| !h.password || remote::has_password(h.remote.target())).cloned() {
                let tx = self.listed.0.0.clone();
                std::thread::spawn(move || _ = tx.send(remote::sessions(&h)));
            }
        }
        let room = |s: &Store, max: u32| max == 0 || s.agents.len() < max as usize;
        for a in self.listed.0.1.try_iter().flatten().collect::<Vec<_>>() {
            if self.store.get(&a.id).is_none() && room(&self.store, self.shell.config.max_strands) {
                self.store.agents.push(a);
            }
        }
    }

    // only chats Nova runs itself: never another session, never a resume
    fn refresh_usage(&mut self) {
        for d in &mut self.drivers {
            let Some(a) = self.store.get(&d.id).filter(|a| a.parent.is_none() && !local::is(&a.model)) else { continue };
            let source = self.shell.own_key(&self.store, a);
            let stale = self.usage_asked.get(&source).is_none_or(|t| t.elapsed() >= USAGE_EVERY);
            if stale && (a.busy() || self.usage_due.contains(&source)) && d.usage().is_ok() {
                self.usage_due.remove(&source);
                self.usage_asked.insert(source, Instant::now());
            }
        }
    }

    fn pilot(&mut self) {
        let _step = stall::step("pull requests");
        let store = &self.store;
        let live: Vec<(String, PathBuf, bool, String)> = self.drivers.iter().filter_map(|d| store.get(&d.id)).filter(|a| a.parent.is_none() && agents::acp::provider(&a.model).is_none()).map(|a| (a.id.clone(), a.folder.clone(), !a.busy() && a.pending_permission.is_none() && !self.shell.config.paused(&a.id), a.model.clone())).collect();
        let gates = self.gates();
        self.tell_passed();
        let (store, s) = (&self.store, &mut self.shell);
        let waits = |id: &str, head: &str| store.get(id).and_then(|a| gates.iter().map(|g| g.waits(&a.home, head)).collect::<Option<Vec<_>>>()).map(|w| w.concat());
        for d in s.pilot.tick(&live, &mut s.repos, &s.config, &waits) {
            match d {
                pr::Do::Ask(id, n, sha, open) => self.ask_merge(&id, n, &sha, &open),
                pr::Do::Send(id, text, act) if self.drivers.iter().any(|d| d.id == id) => {
                    self.ours = true;
                    self.work(&id, &text, act);
                    self.ours = false;
                }
                pr::Do::Send(..) => {}
                pr::Do::Say(id, text) => self.store.apply(&id, AgentEvent::Text(Message { user: false, text, thinking: false, id: None, ..Default::default() })),
                pr::Do::Notice(ok, text) => (self.shell.notice_ok, self.shell.notice) = (ok, Some(text)),
            }
        }
    }

    fn alert(&mut self) {
        let _step = stall::step("alerts");
        let (mut fired, mut answered) = (Vec::new(), Vec::new());
        for a in &self.store.agents {
            let was = match self.seen.get_mut(&a.id) {
                Some(seen) => Some(std::mem::replace(seen, a.status)),
                None => self.seen.insert(a.id.clone(), a.status),
            };
            let next = a.pending_permission.as_ref().is_some_and(|p| self.asked_for.insert(a.id.clone(), p.request_id.clone()).is_some_and(|old| old != p.request_id));
            let was = if next { Some(Status::Working) } else { was };
            if let Some(kind) = was.and_then(|w| alert_for(w, a.status, a.parent.is_none())) {
                fired.push((a.id.clone(), kind));
            }
            if was == Some(Status::NeedsPermission) && a.status != Status::NeedsPermission {
                answered.push(root_of(&self.store, &a.id));
            }
        }
        if self.seen.len() != self.store.agents.len() {
            let ids: HashSet<&str> = self.store.agents.iter().map(|a| a.id.as_str()).collect();
            self.seen.retain(|id, _| ids.contains(id.as_str()));
            self.asked_for.retain(|id, _| ids.contains(id.as_str()));
        }
        for chat in answered {
            if self.toasted.remove(&(chat.to_string(), "permission")).is_none() {
                continue;
            }
            toast::remove("permission", chat);
            self.held.retain(|t| t.tag != "permission" || t.group != chat);
        }
        if let Some(chat) = self.shell.showing().filter(|_| self.focused && !self.hidden).map(|id| root_of(&self.store, id)) {
            if self.toasted.extract_if(|at, _| at.0 == chat).count() > 0 {
                toast::clear(chat);
                self.held.retain(|t| t.group != chat);
            }
        }
        goals_fired(&self.shell.goals, &mut fired);
        self.joint_turns(&fired);
        self.seconded(&fired);
        fired.iter().filter(|f| matches!(f.1, Alert::Finished | Alert::Failed)).for_each(|f| self.learn(&f.0));
        let told = self.report(&fired);
        let news: HashMap<String, (toast::Kind, [String; 2])> = fired.iter().filter_map(|(id, _)| self.shell.goals.get_mut(id)?.news().map(|(kind, what, why)| (id.clone(), (kind, [what.into(), toast::clean(why, 2, 180)])))).collect();
        let (c, now) = (&self.shell.config, SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()));
        let (mut flash, mut ready) = (false, Vec::new());
        for (id, kind) in fired.into_iter().filter(|f| !told.contains(&f.0)) {
            let chat = root_of(&self.store, &id);
            let root = self.store.get(chat).filter(|_| !(self.focused && !self.hidden));
            let Some((a, root)) = self.store.get(&id).zip(root) else { continue };
            let sent = Told::new(news.get(&id).map_or_else(|| toast::kind(kind, a), |n| n.0), a, root, self.store.called.contains_key(chat));
            if !sent.wanted(c) {
                continue;
            }
            let mut toast = toast::for_agent(&self.store, a, kind, chat, self.drivers.iter().any(|d| d.id == chat), now);
            if let Some((kind, lines)) = news.get(&id) {
                toast.kind = *kind;
                toast.lines.truncate(1);
                toast.lines.extend(lines.iter().filter(|l| !l.is_empty()).cloned());
            }
            self.toasted.insert((chat.to_string(), toast.tag), sent);
            ready.push(toast);
        }
        for t in ready {
            flash |= self.notify(t);
        }
        if flash {
            platform::flash(platform::hwnd(&self.window));
        }
        let awake = !self.demo && self.shell.config.keep_awake && self.store.agents.iter().any(|a| a.status == Status::Working);
        if awake != self.awake {
            self.awake = awake;
            platform::keep_awake(awake);
        }
        self.release();
        self.deliver();
    }

    fn report(&mut self, fired: &[(String, Alert)]) -> HashSet<String> {
        let mut told = HashSet::new();
        for (id, kind) in fired {
            let (chat, asks) = (root_of(&self.store, id).to_string(), *kind == Alert::Permission);
            let Some(caller) = self.store.called.get(&chat).cloned() else { continue };
            let project = self.shell.config.project_of(&chat);
            let resolved = project.is_some_and(|p| p.threads.iter().any(|t| t.id == chat && t.resolved));
            if project.is_none() && !self.owed.contains(&chat) {
                continue;
            }
            if !asks {
                self.owed.remove(&chat);
                if self.drivers.iter().any(|d| d.id == caller) {
                    told.insert(id.clone());
                }
                self.shell.team.held.remove(&chat);
                if self.thread_ended(&chat) {
                    self.heard.remove(&chat);
                    continue;
                }
            }
            if !self.heard.remove(&chat) && !resolved {
                self.tell(caller, chat, asks);
            }
        }
        told
    }

    fn tell(&mut self, caller: String, chat: String, asks: bool) {
        let stopped = !asks && self.shell.config.project_of(&chat).is_some_and(|p| p.paused);
        self.reports.retain(|r| r.chat != chat);
        self.reports.push(calls::Report { caller, chat, asks, stopped, at: Instant::now() });
    }

    fn deliver(&mut self) {
        let _step = stall::step("reports");
        let mut due: Vec<(String, Vec<(String, String)>, Vec<String>)> = Vec::new();
        for r in std::mem::take(&mut self.reports) {
            let Some(a) = self.store.get(&r.chat).filter(|_| self.store.get(&r.caller).is_some()) else { continue };
            let asks = self.store.agents.iter().any(|x| x.status == Status::NeedsPermission && root_of(&self.store, &x.id) == r.chat);
            if if r.asks { !asks } else { a.busy() } {
                continue;
            }
            if !self.free(&r.caller) || (r.asks && r.at.elapsed() < ASKS_AFTER) {
                self.reports.push(r);
                continue;
            }
            let project = self.shell.config.project_of(&r.chat);
            let title = project.and_then(|p| p.threads.iter().find(|t| t.id == r.chat)).map_or(&a.title, |t| &t.title);
            let said = team::report(a, title, &r, &self.shell.team);
            let ask = self.shell.config.thread_eco && !r.asks && !r.stopped && project.is_some_and(|p| p.coordinator == r.caller && calls::unchecked(a, title, &p.threads)) && self.nudged.insert(r.chat.clone());
            let i = due.iter().position(|d| d.0 == r.caller).unwrap_or_else(|| {
                due.push((r.caller, Vec::new(), Vec::new()));
                due.len() - 1
            });
            due[i].1.push(said);
            if !r.asks {
                self.shell.team.forms.remove(&r.chat);
            }
            due[i].2.extend(ask.then_some(r.chat));
        }
        for caller in self.shell.team.waiting() {
            if self.free(&caller) && !due.iter().any(|d| d.0 == caller) {
                due.push((caller, Vec::new(), Vec::new()));
            }
        }
        for (caller, mut list, unchecked) in due {
            list.splice(0..0, self.shell.team.notes(&caller));
            let folder = self.shell.config.project_of(&caller).filter(|p| p.coordinator == caller).map(|p| p.folder.clone());
            let ready = folder.map_or(String::new(), |f| self.shell.team.fresh(&f));
            if self.send_own(&caller, &calls::reports(&list, &unchecked, &ready), true).is_some() {
                self.shell.team.told(&caller);
                self.shell.team.save();
            }
        }
        self.joint_notes();
    }

    fn free(&self, id: &str) -> bool {
        let now = context::now();
        let idle = self.store.get(id).is_some_and(|a| !a.busy() && a.pending_permission.is_none() && a.limited_until.is_none_or(|u| u <= now));
        idle && self.drivers.iter().any(|d| d.id == id) && !self.shell.config.paused(id) && !self.restarts.iter().any(|r| r == id) && self.shell.handoff.as_deref() != Some(id)
    }

    fn hear(&mut self, chat: &str) {
        self.reports.retain(|r| r.chat != chat);
        if self.store.get(chat).is_some_and(|a| self.seen.get(chat).is_some_and(|s| matches!(s, Status::Working | Status::NeedsPermission) && *s != a.status)) {
            self.heard.insert(chat.into());
        }
    }

    fn relink(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        if let Some(s) = self.starts.get_mut(to) {
            s.from.get_or_insert_with(|| from.into());
        }
        self.hear(from);
        self.shell.joint.follow(from, to);
        self.store.house(from, to);
        if let Some(caller) = self.store.called.get(from).cloned() {
            self.store.called.insert(to.into(), caller);
        }
        if let Some(mode) = self.shell.moded.get(from).filter(|_| !self.shell.moded.contains_key(to)).cloned() {
            self.shell.keep_mode(to, &mode);
        }
        self.store.called.values_mut().filter(|c| *c == from).for_each(|c| *c = to.into());
        if let Some(lead) = self.store.leads.get(from).cloned() {
            self.store.leads.insert(to.into(), lead);
        }
        self.store.leads.values_mut().filter(|c| *c == from).for_each(|c| *c = to.into());
        self.reports.iter_mut().filter(|r| r.caller == from).for_each(|r| r.caller = to.into());
        if self.owed.remove(from) {
            self.owed.insert(to.into());
        }
        self.shell.relink_undo(from, to);
        if self.shell.team.relink(from, to) {
            self.shell.team.save();
        }
        if self.shell.config.relink(from, to) {
            self.shell.config.save();
        }
    }

    fn move_goal(&mut self, from: &str, to: &str) {
        if goal::follow(&mut self.shell.goals, from, to) {
            self.shell.save_goal(from);
            self.shell.save_goal(to);
        }
    }

    fn resolve(&mut self, id: &str, on: bool) {
        if let Some(t) = self.shell.config.thread(id) {
            t.resolved = on;
            self.shell.config.save();
        }
        if on {
            self.reports.retain(|r| r.chat != id);
            self.owed.remove(id);
            self.drivers.retain(|d| d.id != id);
            if let Some(a) = self.store.get(id) {
                self.shell.joint.remember(id, &a.folder);
            }
            self.left_loop(id, "the user resolved the {who}");
            self.shell.team.held.remove(id);
            if self.shell.team.finish(id) {
                self.shell.team.save();
            }
        }
    }

    fn left_loop(&mut self, id: &str, why: &str) {
        self.shell.team.forms.remove(id);
        if self.shell.team.live(id).is_some() && self.shell.team.end(id, why, false) {
            self.shell.team.save();
        }
    }

    fn files_results(&self, id: &str) -> bool {
        self.calls.as_ref().is_some_and(|s| s.has(id)) && !self.store.get(id).is_some_and(|a| make::is(&a.model))
    }

    fn limited(&self, id: &str) -> bool {
        self.store.get(id).is_some_and(|a| goal::Limit::of(a.limited_until, a.status == Status::Error, false, context::now()).is_some())
    }

    fn runs(&self, id: &str) -> team::Runs {
        let helps = |t: &agents::Task| t.kind.contains("agent") || t.kind.contains("workflow");
        let tasks = self.store.get(id).map_or(&[][..], |a| &a.tasks);
        match tasks.iter().any(helps) || self.store.agents.iter().any(|x| x.id != id && x.busy() && root_of(&self.store, &x.id) == id) {
            true => team::Runs::Agent,
            false if tasks.is_empty() => team::Runs::Nothing,
            false => team::Runs::Command,
        }
    }

    fn thread_ended(&mut self, chat: &str) -> bool {
        let Some(a) = self.store.get(chat) else { return false };
        let (failed, looped, files) = (a.status == Status::Error, self.shell.team.working(chat).is_some(), self.files_results(chat));
        let why = match () {
            _ if self.shell.config.paused(chat) => Some("the user paused the project"),
            _ if self.limited(chat) => Some("the {who} hit a usage limit"),
            _ if failed => Some("the {who} stopped with an error"),
            _ if !self.demo && !self.drivers.iter().any(|d| d.id == chat) => Some("the {who}'s process ended"),
            _ => None,
        };
        if let Some(why) = why {
            self.shell.team.held.remove(chat);
            if looped && self.shell.team.halt(chat, why) {
                self.shell.team.save();
            }
            return false;
        }
        if self.shell.has_queued(chat) {
            self.shell.team.held.remove(chat);
            self.left_loop(chat, "the user wrote to the {who}");
            return false;
        }
        let runs = if looped || files { self.runs(chat) } else { team::Runs::Nothing };
        match self.shell.team.step(chat, runs, Instant::now()) {
            team::Step::Wait => {
                self.owed.insert(chat.into());
                return true;
            }
            team::Step::Ask => {
                if let Some(id) = files.then(|| self.send_own(chat, &team::ask(), false)).flatten() {
                    self.shell.team.forms.insert(id.clone(), team::Form::Asked);
                    self.owed.insert(id);
                    return true;
                }
                self.shell.team.forms.insert(chat.into(), team::Form::Missing);
            }
            team::Step::Go => {}
        }
        if looped {
            self.look_at(chat);
        }
        looped
    }

    fn look_at(&mut self, chat: &str) {
        let Some(l) = self.shell.team.live(chat).cloned() else { return };
        let Some(folder) = self.store.get(&l.builder).or_else(|| self.store.get(chat)).map(agents::Agent::here) else { return };
        let (tx, proxy, id) = (self.team.0.clone(), self.proxy.clone(), chat.to_string());
        if !self.shell.team.looking.insert(id.clone()) {
            return;
        }
        std::thread::spawn(move || {
            let last = team::look(&folder, &l.base);
            let first = if l.first == l.base { last.clone() } else { team::look(&folder, &l.first) };
            _ = tx.send(team::News::Ended(id, first, last));
            _ = proxy.send_event(UserEvent::Lines);
        });
    }

    fn take_team(&mut self) {
        while let Ok(news) = self.team.1.try_recv() {
            match news {
                team::News::Filed(chat, outcome, said, reply) => {
                    self.shell.team.file(&chat, outcome);
                    _ = reply.send(Ok(said));
                }
                team::News::Begun(chat, head) => {
                    if let Some(l) = self.shell.team.working(&chat) {
                        l.begun(&head);
                    }
                }
                team::News::Ended(chat, first, last) => {
                    self.shell.team.looking.remove(&chat);
                    let Some(a) = self.store.get(&chat).filter(|a| !a.busy()) else { continue };
                    let filed = self.shell.team.filed(&chat).cloned();
                    let text = if filed.is_none() { calls::reply(a) } else { String::new() };
                    let end = filed.as_ref().map_or(team::End::Free(&text), team::End::Form);
                    let results = &self.shell.team.results;
                    let built = self.shell.team.live(&chat).and_then(|l| results.get(&l.builder)).cloned();
                    let Some(l) = self.shell.team.working(&chat) else { continue };
                    let caller = l.caller.clone();
                    match l.turn {
                        team::Turn::Checking => l.checked(end, &first, &last, built.as_ref()),
                        _ => l.fixed(end, &last),
                    }
                    let faults = (l.turn == team::Turn::Faults).then(|| (l.builder.clone(), l.faults.join("\n")));
                    if l.state == team::State::Halted && filed.is_none() {
                        self.reports.push(calls::Report { caller, chat, asks: false, stopped: false, at: Instant::now() });
                    } else {
                        self.shell.team.forms.remove(&chat);
                    }
                    if let Some((builder, faults)) = faults {
                        self.noticed(&builder, "checker", &format!("A second agent checked the work and found: {faults}"));
                    }
                }
            }
            self.shell.team.save();
        }
    }

    fn advance_team(&mut self) {
        let _step = stall::step("builder and checker");
        let held: Vec<String> = self.shell.team.held.keys().cloned().collect();
        for id in held {
            if self.store.get(&id).is_none_or(|a| a.busy()) {
                self.shell.team.held.remove(&id);
                continue;
            }
            self.owed.remove(&id);
            if !self.thread_ended(&id) {
                if let Some(caller) = self.store.called.get(&id).cloned() {
                    self.tell(caller, id, false);
                    self.deliver();
                }
            }
        }
        for l in self.shell.team.due() {
            let id = l.at_work().to_string();
            if [&id, &l.builder].into_iter().any(|c| !self.drivers.iter().any(|d| d.id == *c) && !self.ready(c)) {
                continue;
            }
            let Some(a) = self.store.get(&id) else {
                self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &id));
                if self.store.get(&id).is_none() && !self.watchers.iter().any(|w| w.reading(&id)) && self.shell.team.halt(&id, "the {who} is gone from Nova") {
                    self.shell.team.save();
                    self.deliver();
                }
                continue;
            };
            let waits = a.busy() || a.pending_permission.is_some() || self.shell.has_queued(&id) || self.restarts.contains(&id) || self.shell.handoff.as_deref() == Some(id.as_str());
            if waits {
                continue;
            }
            let fixes = l.turn == team::Turn::Faults;
            let to = match (self.limited(&id), fixes) {
                (true, _) => None,
                (_, true) if team::long(a) => self.fresh_builder(&l),
                (_, true) => self.send_own(&id, &l.fix_prompt(), false),
                _ => self.send_own(&id, &l.check_prompt(), false),
            };
            match to {
                Some(to) => {
                    self.shell.team.sent(if fixes { &to } else { &l.builder });
                    self.shell.team.forms.insert(to.clone(), team::Form::Wanted);
                    self.owed.insert(to);
                }
                None => {
                    let why = if self.limited(&id) { "the {who} hit a usage limit" } else { "Nova could not send to the {who}" };
                    self.shell.team.halt(&id, why);
                    self.deliver();
                }
            }
            self.shell.team.save();
        }
    }

    fn fresh_builder(&mut self, l: &team::Loop) -> Option<String> {
        self.whole(&l.builder);
        let a = self.store.get(&l.builder)?.clone();
        let prompt = l.fresh_prompt(&team::job(&a), self.shell.team.results.get(&l.builder));
        let config = Config { folder: Some(a.here()), ..self.handoff_config(&a, None) };
        self.rejoin(&a.id, true);
        let new = self.launch_as(config, &prompt, true);
        self.joining = None;
        let new = new?;
        self.relink(&a.id, &new);
        self.move_goal(&a.id, &new);
        self.store.apply(&new, AgentEvent::Title(a.title.clone()));
        let text = "**A fresh chat fixes the faults.** This conversation got long, so its thread carries on there. Everything here stays.".to_string();
        self.store.apply(&a.id, AgentEvent::Text(Message { text, ..Default::default() }));
        self.drivers.retain(|d| d.id != a.id);
        self.scene.sync(&self.store);
        self.shell.follow(&mut self.ui, &a.id, &new);
        Some(new)
    }

    fn thread_result(&mut self, c: calls::Call) {
        let read = match self.store.called.contains_key(&c.caller) {
            true => team::Outcome::read(&c.args, context::now()),
            false => Err("No chat waits for a result of this one: say it in your reply".into()),
        };
        let (outcome, a) = match (read, self.store.get(&c.caller)) {
            (Ok(o), Some(a)) => (o, a),
            (read, _) => {
                _ = c.reply.send(Err(read.err().unwrap_or_else(|| "Your chat is gone from Nova".into())));
                return;
            }
        };
        let title = self.shell.config.project_of(&a.id).and_then(|p| p.threads.iter().find(|t| t.id == a.id)).map_or(&a.title, |t| &t.title).clone();
        let (folder, model, dir) = (a.here(), a.model.clone(), self.store.task(&a.id).cloned());
        let (tx, proxy) = (self.team.0.clone(), self.proxy.clone());
        std::thread::spawn(move || match outcome.verify(&folder) {
            Ok(o) => {
                if let Some(dir) = dir {
                    team::record(&dir, &title, &o, &model, context::now());
                }
                _ = tx.send(team::News::Filed(c.caller, o, "Saved. End your turn with a short reply".into(), c.reply));
                _ = proxy.send_event(UserEvent::Lines);
            }
            Err(e) => _ = c.reply.send(Err(e)),
        });
    }

    fn task_list(&mut self, caller: &str, args: &Value) -> Result<String, String> {
        let p = self.shell.config.projects.iter().find(|p| p.coordinator == caller).ok_or("Only a project's coordinator has a task list")?;
        let said = team::edit(self.shell.team.list(&p.folder), args, &p.threads)?;
        self.shell.team.save();
        Ok(said)
    }

    fn lead_config(&mut self, i: usize) -> Option<Config> {
        let mut c = self.shell.config.clone();
        c.use_project(i);
        c.worktree = false;
        c.as_lead();
        let Some((p, _)) = agents::acp::provider(&c.model) else { return Some(c) };
        (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{}: pick a Claude model on the project's Settings tab", ui::bar::projects::not_claude(p.name))));
        None
    }

    fn coordinate(&mut self, folder: &std::path::Path) {
        let Some(i) = self.shell.config.projects.iter().position(|p| p.folder == folder) else { return };
        if self.lead_config(i).is_some() {
            self.shell.open_lead(&mut self.ui, folder, "");
        }
    }

    fn crown(&mut self, folder: &std::path::Path, id: &str) {
        let Some(i) = self.shell.config.projects.iter().position(|p| p.folder == folder) else { return };
        let old = self.shell.config.projects[i].coordinator.clone();
        if !old.is_empty() {
            self.relink(&old, id);
        }
        if let Some(s) = self.starts.get_mut(id) {
            s.lead = Some(folder.into());
        }
        self.shell.config.lead(i, id);
        self.shell.config.save();
    }

    fn lead(&mut self, folder: &std::path::Path, prompt: &str) {
        let Some(i) = self.shell.config.projects.iter().position(|p| p.folder == folder) else { return self.shell.open_prompt(&mut self.ui, prompt) };
        if self.demo {
            self.shell.open_lead(&mut self.ui, folder, prompt);
            return (self.shell.notice_ok, self.shell.notice) = (true, Some("The demo starts no coordinator".into()));
        }
        let Some(mut c) = self.lead_config(i) else { return self.shell.unsown() };
        c.role = std::mem::take(&mut self.shell.next_role);
        let role = c.role.clone();
        let name = self.shell.config.projects[i].name.clone();
        self.joining = Some(Join { task: Some(context::project(folder)), called: false, role: Some(name.clone()) });
        let id = self.launch_as(c, prompt, true);
        self.joining = None;
        let Some(id) = id else {
            let said = self.shell.notice.take();
            self.shell.next_role = role;
            self.shell.open_lead(&mut self.ui, folder, prompt);
            self.shell.notice = said;
            return;
        };
        self.store.apply(&id, AgentEvent::Title(format!("Coordinator: {name}").chars().take(60).collect()));
        self.crown(folder, &id);
        self.scene.sync(&self.store);
        self.shell.open_aimed(&mut self.ui, id);
    }

    fn promote(&mut self, id: &str) {
        if self.demo {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some("The demo starts no coordinator".into()));
        }
        if self.store.get(id).is_none_or(|a| !self.shell.can_lead(&self.store, a)) {
            return;
        }
        self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, id, false));
        if !self.watchers.iter().any(|w| w.reading(id)) {
            return self.lead_with(id);
        }
        if !self.promoting.iter().any(|p| p == id) {
            self.promoting.push(id.into());
        }
        (self.shell.notice_ok, self.shell.notice) = (true, Some("Reading this long chat, then it becomes the coordinator".into()));
    }

    fn lead_with(&mut self, id: &str) {
        let Some(a) = self.store.get(id).filter(|a| self.shell.can_lead(&self.store, a)).cloned() else { return };
        if !a.folder.is_dir() {
            return (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{} was not found, so this chat cannot run there", privacy::place(&a.folder))));
        }
        let running = self.drivers.iter().any(|d| d.id == id);
        if !running && a.busy() {
            return (self.shell.notice_ok, self.shell.notice) = (false, Some("This chat is working in another app: make it a coordinator once its turn ends".into()));
        }
        let home = config::home_of(&a.folder);
        let at = |c: &Config| c.project_at(&a.folder).or_else(|| c.project_at(&home));
        let made = at(&self.shell.config).is_none();
        if made {
            self.shell.add_project(home.clone());
        }
        let Some(i) = at(&self.shell.config) else { return };
        let (name, old) = (self.shell.config.projects[i].name.clone(), self.shell.config.projects[i].coordinator.clone());
        let was = (!old.is_empty()).then(|| self.store.get(&old).map_or("the old coordinator".to_string(), |o| format!("\"{}\"", ui::inspect::short(&privacy::agent(o), 40))));
        if !old.is_empty() {
            self.relink(&old, id);
        }
        self.shell.config.lead(i, id);
        for t in self.store.agents.iter().filter(|t| self.store.called.get(&t.id).is_some_and(|by| by == id)) {
            if self.shell.config.project_of(&t.id).is_none() {
                self.shell.config.projects[i].add_thread(&t.id, &t.title);
            }
        }
        self.shell.config.save();
        if !a.named {
            self.store.apply(id, AgentEvent::Title(format!("Coordinator: {name}").chars().take(60).collect()));
        }
        let wait = running && (a.busy() || !a.tasks.is_empty());
        if !running {
            self.resume(id, "");
        } else if !self.restarts.iter().any(|r| r == id) {
            self.restarts.push(id.into());
        }
        self.restart_idle();
        self.scene.sync(&self.store);
        (self.shell.notice_ok, self.shell.notice) = (true, Some(ui::bar::projects::promoted(&privacy::project(&name), was.as_deref(), made, wait)));
    }

    fn pause(&mut self, folder: &std::path::Path) {
        let Some(p) = self.shell.config.projects.iter_mut().find(|p| p.folder == folder) else { return };
        p.paused ^= true;
        let (on, name) = (p.paused, p.name.clone());
        let ids: Vec<String> = std::iter::once(p.coordinator.clone()).chain(p.threads.iter().map(|t| t.id.clone())).collect();
        self.shell.config.save();
        if on && ids.iter().filter(|id| self.shell.team.halt(id, "the user paused the project")).count() > 0 {
            self.shell.team.save();
        }
        let busy: Vec<&String> = ids.iter().filter(|id| on && self.store.get(id).is_some_and(|a| a.busy())).collect();
        busy.into_iter().for_each(|id| self.stop(id));
        let said = if on { format!("Paused {name}: its coordinator and threads stopped, and its schedules wait") } else { format!("Resumed {name}: its coordinator hears which threads stopped") };
        (self.shell.notice_ok, self.shell.notice) = (true, Some(said));
    }

    fn quiet(&self) -> bool {
        let c = &self.shell.config;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + platform::utc_offset();
        let minute = (now.rem_euclid(86_400) / 60) as u32;
        toast::hours(&c.quiet_hours).is_some_and(|h| toast::within(h, minute)) || (c.quiet_fullscreen && platform::fullscreen())
    }

    // shows the notification now, or holds it for the digest while quiet; true when it was shown
    fn usage_alerts(&mut self) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let alerts = self.usage_seen.alerts(&self.store, now);
        if alerts.is_empty() || !self.shell.config.usage_alerts || self.demo {
            return;
        }
        if usage_in_app(self.focused && !self.hidden, &self.shell.config) {
            let said: Vec<String> = alerts.iter().map(|t| t.lines.join(": ")).collect();
            (self.shell.notice_ok, self.shell.notice) = (false, Some(said.join("; ")));
            return;
        }
        for t in alerts {
            self.notify(t);
        }
    }

    fn notify(&mut self, t: toast::Toast) -> bool {
        if !self.shell.config.tells(t.kind) {
            return false;
        }
        if self.quiet() {
            self.held.retain(|h| h.tag != t.tag || h.group != t.group);
            self.held.push(t);
            return false;
        }
        self.toast(&t);
        true
    }

    fn release(&mut self) {
        if self.held.is_empty() || self.quiet_at.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.quiet_at = Instant::now();
        if !self.quiet() {
            let mut held = std::mem::take(&mut self.held);
            held.retain(|t| self.shell.config.tells(t.kind));
            if held.is_empty() {
                return;
            }
            self.toast(&toast::digest(held));
            platform::flash(platform::hwnd(&self.window));
        }
    }

    fn toast(&mut self, t: &toast::Toast) {
        self.shell.guard(&self.store);
        let silent = !self.shell.config.alert_sound;
        if self.demo || self.scripted {
            eprintln!("toast\t{}", toast::xml(t, silent));
        }
        toast::show(t, silent);
    }

    fn toasted(&mut self, uri: &str, primary: bool) {
        use toast::{Act, Verdict};
        match toast::parse(uri) {
            Some(Act::Show) if primary => self.show(),
            Some(Act::Install) if update::ready() || matches!(update::state(), update::State::Found { .. }) => _ = self.tray_event(TrayEvent::Update),
            Some(Act::Open(chat)) if primary => {
                self.show();
                self.open_chat(chat, Instant::now(), None);
            }
            Some(Act::Answer { chat, request, allow }) => {
                let running = self.demo || self.drivers.iter().any(|d| d.id == chat);
                match toast::verdict(&self.store, running, &chat, &request) {
                    Verdict::Answer(id) if self.demo => self.store.apply(&id, AgentEvent::Permission(None)),
                    Verdict::Answer(id) => self.answer(&id, allow, None),
                    Verdict::Gone if primary => (self.shell.notice_ok, self.shell.notice) = (true, Some("That permission was already answered".into())),
                    Verdict::Ended if primary => {
                        self.show();
                        self.open_chat(chat, Instant::now(), Some("Nova was closed, so the agent that asked for this permission has stopped. Send a message to carry on"));
                    }
                    _ => {}
                }
                self.scene.sync(&self.store);
            }
            _ => {}
        }
        self.window.request_redraw();
    }

    fn bring_in(&mut self, chat: &str) -> bool {
        self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, chat, false));
        if let Some(c) = agents::chats::get(chat).filter(|_| !self.demo && self.store.get(chat).is_none()) {
            agents::chats::put(&mut self.store, &c, agents::chats::events(&c));
        }
        self.store.get(chat).is_some()
    }

    // a chat Nova was started for shows up once the watcher has read its transcript
    fn open_chat(&mut self, chat: String, since: Instant, note: Option<&'static str>) {
        if self.bring_in(&chat) {
            // the note would be lost when the rest of the chat comes in
            if note.is_some() && since.elapsed() < OPEN_WAIT && !self.ready(&chat) {
                self.toast_open = Some((chat, since, note));
                return;
            }
            if let Some(note) = note {
                self.store.apply(&chat, AgentEvent::Text(Message { user: false, text: format!("**{note}.**"), thinking: false, id: None, ..Default::default() }));
            }
            self.selected = Some(chat.clone());
            self.open_strand(chat);
        } else if since.elapsed() < OPEN_WAIT {
            self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &chat));
            self.toast_open = Some((chat, since, note));
        } else {
            (self.shell.notice_ok, self.shell.notice) = (false, Some("That chat is no longer in Nova's list".into()));
        }
    }

    fn show(&mut self) {
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.focus_window();
        self.hidden = false;
        self.window.request_redraw();
    }

    fn hide(&mut self) {
        // with no tray to reopen it from, hiding would lose the window, so closing quits
        if self.tray.is_none() {
            _ = self.proxy.send_event(UserEvent::Tray(TrayEvent::Quit));
            return;
        }
        if !self.shell.config.tray_notice && self.shell.config.tells(toast::Kind::Running) {
            self.toast(&toast::note(toast::Kind::Running, "Nova is still running", "Agents keep working. Click the tray icon to reopen Nova, right-click it to quit."));
            self.shell.config.tray_notice = true;
        }
        self.save_window();
        self.shell.save_drafts(&self.ui);
        self.window.set_visible(false);
        self.hidden = true;
        self.trim_at = Some(Instant::now());
    }

    fn track_window(&mut self) {
        let w = &self.window;
        // the swap chain does not always hold frames to the display rate, so the loop paces them itself
        let hertz = w.current_monitor().and_then(|m| m.refresh_rate_millihertz()).map_or(60.0, |m| m as f64 / 1000.0);
        self.display_frame = Duration::from_secs_f64(0.9 / hertz.max(30.0));
        if w.is_maximized() || w.is_minimized() == Some(true) || !w.is_visible().unwrap_or(true) {
            return;
        }
        if let Ok(p) = w.outer_position() {
            let size = w.inner_size();
            self.normal = Some([p.x, p.y, size.width as i32, size.height as i32]);
        }
    }

    fn save_window(&mut self) {
        let c = &mut self.shell.config;
        (c.window, c.maximized) = (self.normal.or(c.window), self.window.is_maximized());
        c.save();
    }

    fn may_quit(&mut self, update: bool) -> bool {
        let busy = self.drivers.iter().any(|d| self.store.get(&d.id).is_some_and(|a| a.busy()));
        let sure = std::mem::take(&mut self.leave_ok);
        if (busy || self.shell.unsaved()) && !sure {
            self.show();
            self.shell.ask_leave(&mut self.ui, update);
            return false;
        }
        if !self.hidden {
            self.save_window();
        }
        true
    }

    fn cycle(&mut self, back: bool) {
        self.scene.sleep(false, &self.store);
        let size = self.renderer.size();
        let ids: Vec<&String> = self.scene.strands.iter().filter(|s| self.shell.in_vault() || self.scene.tip_on_screen(s, size)).map(|s| &s.id).filter(|id| self.store.get(id).is_some()).collect();
        if ids.is_empty() {
            return;
        }
        let at = self.selected.as_ref().and_then(|sel| ids.iter().position(|id| *id == sel));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => ids.len() - 1,
            (Some(i), false) => (i + 1) % ids.len(),
            (Some(i), true) => (i + ids.len() - 1) % ids.len(),
        };
        let next = ids[next].clone();
        (self.selected, self.hover) = (Some(next.clone()), None);
        if self.shell.in_vault() {
            self.open_strand(next);
        }
    }

    fn open_strand(&mut self, id: String) {
        let _step = stall::step("opening a chat");
        self.store.touch(&id);
        self.scene.sync(&self.store);
        self.shell.open_aimed(&mut self.ui, id);
    }

    fn tray_event(&mut self, e: TrayEvent) -> bool {
        match e {
            TrayEvent::Show => self.show(),
            TrayEvent::Toggle if self.hidden || !self.focused => self.show(),
            TrayEvent::Toggle => self.hide(),
            TrayEvent::Quit => return self.may_quit(false),
            TrayEvent::Update if update::ready() => self.install_update(true),
            TrayEvent::Update if matches!(update::state(), update::State::Found { .. }) => update::download(true),
            TrayEvent::Update => update::check(true),
            TrayEvent::Checked { manual, ok } => {
                if !ok {
                    self.update_at = self.update_at.map(|_| Instant::now() + UPDATE_RETRY);
                }
                let auto = self.installs_updates();
                if auto && matches!(update::state(), update::State::Found { .. }) {
                    update::download(false);
                }
                let note = match update::state() {
                    update::State::Downloading(_) if !manual => None,
                    update::State::Downloading(version) => Some((true, "Update found", format!("Nova v{version} is downloading. It installs once you have been away for a few minutes, or when you quit."))),
                    update::State::Found { version, .. } => Some((true, "Update found", format!("Nova v{version} is ready. Install it from the More menu."))),
                    _ if !manual => None,
                    _ if ok => Some((true, "Nova is up to date", format!("v{} is the latest version.", env!("CARGO_PKG_VERSION")))),
                    _ => Some((false, "Could not check for updates", "GitHub could not be reached, or Nova has no release yet.".into())),
                };
                match note {
                    Some((good, title, text)) if manual && self.focused => (self.shell.notice_ok, self.shell.notice) = (good, Some(format!("{title}. {text}"))),
                    Some((_, title, text)) if manual => self.toast(&toast::note(toast::Kind::Asked, title, &text)),
                    Some((_, title, text)) => _ = self.notify(toast::note(toast::Kind::Update, title, &text)),
                    None => {}
                }
            }
            TrayEvent::Downloaded { ok: true, manual: true } => self.install_update(true),
            TrayEvent::Downloaded { ok: true, manual: false } => {
                if let update::State::Ready(version) = update::state() {
                    let text = format!("Nova v{version} installs once you have been away for a few minutes and no chat is working, then Nova opens again as it was. Quitting Nova also installs it.");
                    _ = self.notify(toast::Toast { install: true, ..toast::note(toast::Kind::Update, "Update ready", &text) });
                }
            }
            TrayEvent::Downloaded { ok: false, manual: false } => {
                if let update::State::Found { version, .. } = update::state() {
                    _ = self.notify(toast::note(toast::Kind::Update, "Update found", &format!("Nova v{version} is ready. Install it from the More menu.")));
                }
            }
            TrayEvent::FrameRate | TrayEvent::StarDensity | TrayEvent::Privacy | TrayEvent::Theme | TrayEvent::Zoom | TrayEvent::Quick => {}
            TrayEvent::Downloaded { ok: false, manual: true } => self.toast(&toast::note(toast::Kind::Asked, "Update failed", "The download did not finish. Try again from the More menu.")),
            TrayEvent::ReduceMotion | TrayEvent::AlertSound | TrayEvent::AutoUpdate | TrayEvent::InstallUpdates | TrayEvent::HoverTips | TrayEvent::EmptyHint | TrayEvent::CursorTrail | TrayEvent::BendSpace | TrayEvent::BendStrands | TrayEvent::OpenOnSend | TrayEvent::LinksInPreview | TrayEvent::BlinkingStars | TrayEvent::Layout | TrayEvent::UsageNumbers | TrayEvent::UsageLetters | TrayEvent::UsageAlerts | TrayEvent::VimKeys | TrayEvent::ToolsInMessages | TrayEvent::ExpandSteps | TrayEvent::CostEstimate | TrayEvent::StatusChannel | TrayEvent::KeepAwake | TrayEvent::QuietFullscreen | TrayEvent::AlertSubagents | TrayEvent::AlertScripted | TrayEvent::AlertPermission | TrayEvent::AlertQuestion | TrayEvent::AlertPlan | TrayEvent::AlertFinished | TrayEvent::AlertFailed | TrayEvent::AlertLimit | TrayEvent::AlertUpdates | TrayEvent::AlertRunning | TrayEvent::QuietHours | TrayEvent::Notifications => {
                let c = &mut self.shell.config;
                match e {
                    TrayEvent::ReduceMotion => c.reduced_motion = Some(!self.ui.reduced),
                    TrayEvent::AutoUpdate => c.auto_update ^= true,
                    TrayEvent::InstallUpdates => c.install_updates ^= true,
                    TrayEvent::HoverTips => c.hover_tips ^= true,
                    TrayEvent::VimKeys => c.vim ^= true,
                    TrayEvent::ToolsInMessages => c.tools_in_messages ^= true,
                    TrayEvent::ExpandSteps => c.expand_steps ^= true,
                    TrayEvent::CostEstimate => c.cost_estimate ^= true,
                    TrayEvent::StatusChannel => c.status_channel ^= true,
                    TrayEvent::KeepAwake => c.keep_awake ^= true,
                    TrayEvent::QuietFullscreen => c.quiet_fullscreen ^= true,
                    TrayEvent::AlertSubagents => c.alert_subagents ^= true,
                    TrayEvent::AlertScripted => c.alert_scripted ^= true,
                    TrayEvent::QuietHours => c.toggle_quiet(),
                    TrayEvent::EmptyHint => c.empty_hint ^= true,
                    TrayEvent::CursorTrail => c.cursor_trail ^= true,
                    TrayEvent::BendSpace => c.bend_space ^= true,
                    TrayEvent::BendStrands => c.bend_strands ^= true,
                    TrayEvent::OpenOnSend => c.open_on_send ^= true,
                    TrayEvent::LinksInPreview => c.links_in_preview ^= true,
                    TrayEvent::BlinkingStars => c.blinking_stars ^= true,
                    TrayEvent::Layout => c.layout = config::next_layout(&c.layout).into(),
                    TrayEvent::UsageNumbers => c.usage_numbers ^= true,
                    TrayEvent::UsageLetters => c.usage_letters ^= true,
                    TrayEvent::UsageAlerts => c.usage_alerts ^= true,
                    TrayEvent::Notifications => c.notifications ^= true,
                    TrayEvent::AlertPermission => c.alert_permission ^= true,
                    TrayEvent::AlertQuestion => c.alert_question ^= true,
                    TrayEvent::AlertPlan => c.alert_plan ^= true,
                    TrayEvent::AlertFinished => c.alert_finished ^= true,
                    TrayEvent::AlertFailed => c.alert_failed ^= true,
                    TrayEvent::AlertLimit => c.alert_limit ^= true,
                    TrayEvent::AlertUpdates => c.alert_updates ^= true,
                    TrayEvent::AlertRunning => c.alert_running ^= true,
                    _ => c.alert_sound ^= true,
                }
                c.save();
                self.apply_settings();
                for (chat, tag) in unwanted(&mut self.toasted, &self.shell.config) {
                    toast::remove(tag, &chat);
                    self.held.retain(|t| t.tag != tag || t.group != chat);
                }
                if e == TrayEvent::InstallUpdates && self.installs_updates() && matches!(update::state(), update::State::Found { .. }) {
                    update::download(false);
                }
                self.window.request_redraw();
            }
            TrayEvent::Login => platform::toggle_launch_at_login(),
            TrayEvent::Escaped => {
                self.steered.retain(|_, at| at.elapsed() < computer::WATCH);
                let ids: Vec<String> = self.steered.keys().filter(|id| self.store.get(id).is_some_and(|a| a.status == Status::Working)).cloned().collect();
                ids.iter().for_each(|id| self.stop(id));
                if !ids.is_empty() {
                    (self.shell.notice_ok, self.shell.notice) = (true, Some("Esc twice: computer use stopped".into()));
                    self.window.request_redraw();
                }
            }
            TrayEvent::Handed => {
                for uri in platform::handed() {
                    self.toasted(&uri, Args::plain());
                }
            }
        }
        false
    }

    fn installs_updates(&self) -> bool {
        cfg!(windows) && self.shell.config.install_updates && !self.demo && !self.scripted
    }

    fn install_update(&mut self, relaunch: bool) {
        if !self.may_quit(true) {
            return;
        }
        let chat = self.shell.showing().map(|id| root_of(&self.store, id).to_string());
        match update::run_installer(&update::installer_args(relaunch, self.hidden, chat.as_deref())) {
            Ok(()) => {
                (self.tray, self.channel) = (None, None);
                self.shell.save_drafts(&self.ui);
                if self.tracked {
                    crash::end(relaunch);
                }
                config::finish_saves();
                std::process::exit(0)
            }
            Err(e) => {
                crash::log(&format!("Could not start the update installer: {e}"));
                update::installer_failed();
                self.shell.notice = Some(format!("Could not start the update: {e}. Check for updates in the More menu to download it again"));
            }
        }
    }

    fn idle_update(&mut self) {
        if !self.installs_updates() || !update::ready() {
            return;
        }
        let tick = platform::input_tick();
        if tick != self.input_seen.0 {
            self.input_seen = (tick, Instant::now());
        }
        let working = self.shell.unsaved() || self.drivers.iter().any(|d| self.store.get(&d.id).is_some_and(|a| a.busy() || !a.tasks.is_empty()));
        if update::install_when_idle(true, true, working, self.input_seen.1.elapsed().min(self.last_input.elapsed())) && !self.shell.terminal_busy() && !self.ui.runs_busy() {
            self.install_update(true);
        }
    }

    fn tree(&self) -> TreeUpdate {
        State::tree_of(&self.ui, &self.shell, &self.selected)
    }

    fn tree_of(ui: &Ui, shell: &Shell, selected: &Option<String>) -> TreeUpdate {
        let root = NodeId(0);
        let mut nodes = vec![(root, Node::new(Role::Window))];
        let (mut kids, mut seen) = (Vec::new(), Vec::new());
        let mut groups: [Vec<NodeId>; 8] = Default::default();
        for a in &ui.access {
            let id = node_id(&a.key);
            if seen.contains(&id) {
                continue;
            }
            let mut n = Node::new(a.role);
            n.set_label(a.label.clone());
            if let Some(v) = &a.value {
                n.set_value(v.clone());
            }
            let r = a.rect;
            n.set_bounds(accesskit::Rect { x0: r.x as f64, y0: r.y as f64, x1: (r.x + r.w) as f64, y1: (r.y + r.h) as f64 });
            if matches!(a.role, Role::Button | Role::MenuItem | Role::Tab) {
                n.add_action(accesskit::Action::Click);
            }
            nodes.push((id, n));
            seen.push(id);
            let prefix = a.key.split_once(':').map_or("", |k| k.0);
            match GROUPS.iter().position(|g| g.0 == prefix) {
                Some(g) => groups[g].push(id),
                None => kids.push(id),
            }
        }
        for ((prefix, role, label), members) in GROUPS.into_iter().zip(groups).filter(|g| !g.1.is_empty()) {
            let id = node_id(&format!("group:{prefix}"));
            let mut n = Node::new(role);
            n.set_label(label);
            n.set_children(members);
            nodes.push((id, n));
            kids.push(id);
        }
        nodes[0].1.set_label("Nova");
        let focus = ui.ring.clone().or(shell.focus_key()).or(selected.as_ref().map(|id| format!("strand:{id}"))).map(|k| node_id(&k));
        let focus = focus.filter(|f| seen.contains(f)).unwrap_or(root);
        nodes[0].1.set_children(kids);
        TreeUpdate { nodes, tree: Some(Tree::new(root)), tree_id: TreeId::ROOT, focus }
    }

    fn access_event(&mut self, e: accesskit_winit::WindowEvent) {
        match e {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                let tree = self.tree();
                self.access.update_if_active(|| tree);
                self.read_aloud = true;
            }
            accesskit_winit::WindowEvent::ActionRequested(req) if req.action == accesskit::Action::Click => {
                let Some(a) = self.ui.access.iter().find(|a| node_id(&a.key) == req.target_node) else { return };
                self.press(a.rect);
            }
            _ => {}
        }
    }

    fn press(&mut self, r: ui::Rect) {
        let c = Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5) / self.renderer.size();
        for step in ["up".to_string(), "down".into(), format!("move:{},{}", c.x, c.y)] {
            self.script.push_front(step);
        }
    }

    fn ring_key(&mut self, key: &Key) -> bool {
        let bar = !self.shell.prompt_open() && self.shell.focus_key().is_some();
        if !self.shell.wants_keys() || bar {
            return false;
        }
        let back = self.ui.input.mods.shift_key();
        let Some(at) = self.ui.ring.clone() else {
            if *key == Key::Named(NamedKey::F6) {
                self.ui.ring = self.ui.tab_from(None, back).map(|a| a.key.clone());
                return self.ui.ring.is_some();
            }
            return false;
        };
        let held = self.ui.tab_stops().into_iter().find(|a| a.key == at).map(|a| (a.role, a.rect));
        let own = held.is_some_and(|h| matches!(h.0, Role::ColorWell | Role::Slider));
        match key {
            Key::Named(NamedKey::Tab) => self.ui.ring = self.ui.tab_from(Some(&at), back).map(|a| a.key.clone()),
            Key::Named(NamedKey::F6) => self.ui.ring = None,
            _ if own => return false,
            Key::Named(NamedKey::Escape) => self.ui.ring = None,
            k if *k == Key::Named(NamedKey::Enter) || *k == Key::Text(" ".into()) => {
                let Some((role, rect)) = held else { return false };
                if matches!(role, Role::TextInput | Role::SearchInput | Role::MultilineTextInput | Role::PasswordInput) {
                    self.ui.ring = None;
                }
                self.ring_press = true;
                self.press(rect);
            }
            Key::Text(_) | Key::Preedit(_) | Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                self.ui.ring = None;
                return false;
            }
            _ => return false,
        }
        true
    }

    fn draw_ring(&mut self) {
        self.ui.hold_ring();
        let tab = self.ui.spare_tab || self.ui.input.keys.contains(&Key::Named(NamedKey::Tab));
        if self.ui.ring.is_none() && tab && self.shell.wants_keys() {
            let from = self.shell.focus_key().filter(|k| k == "number-field");
            self.ui.ring = self.ui.tab_from(from.as_deref(), self.ui.input.mods.shift_key()).map(|a| a.key.clone());
        }
        let Some(at) = self.ui.ring.clone() else { return };
        let stops = self.ui.tab_stops();
        let here = stops.iter().find(|a| a.key == at);
        let found = here.or_else(|| stops.iter().find(|a| Some(&a.key) == self.ring_back.as_ref())).or(stops.first()).map(|a| (a.key.clone(), a.rect, matches!(a.role, accesskit::Role::TextInput | accesskit::Role::MultilineTextInput)));
        if here.is_none() {
            self.ring_back = Some(at);
        }
        self.ui.ring = found.as_ref().map(|f| f.0.clone());
        if let Some((_, r, field)) = found {
            let (dx, dy) = if field { (self.ui.px(6.0), self.ui.px(3.0)) } else { (0.0, 0.0) };
            let r = ui::Rect::new(r.x - dx, r.y - dy, r.w + dx * 2.0, r.h + dy * 2.0);
            let radius = self.ui.corner(r);
            self.ui.focus(r, radius);
        }
    }

    fn edge_at(&self, p: Vec2) -> Option<ResizeDirection> {
        if self.window.is_maximized() {
            return None;
        }
        use ResizeDirection::*;
        let (m, s) = (RESIZE_EDGE * self.window.scale_factor() as f32, self.renderer.size());
        let (l, r, t, b) = (p.x < m, p.x >= s.x - m, p.y < m, p.y >= s.y - m);
        Some(match (l, r, t, b) {
            (true, _, true, _) => NorthWest,
            (_, true, true, _) => NorthEast,
            (true, _, _, true) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, ..) => West,
            (_, true, ..) => East,
            (_, _, true, _) => North,
            (_, _, _, true) => South,
            _ => return None,
        })
    }

    fn answer(&mut self, id: &str, allow: bool, input: Option<Value>) {
        let Some(permission) = self.store.get(id).and_then(|a| a.pending_permission.clone()) else { return };
        self.respond(id, agents::driver::verdict(&permission, allow, input));
    }

    fn respond(&mut self, id: &str, response: Value) {
        let Some(permission) = self.store.get(id).and_then(|a| a.pending_permission.clone()) else { return };
        if permission.request_id.is_empty() {
            self.early.push((id.into(), permission.tool_use, response));
            self.store.apply(id, AgentEvent::Permission(None));
            self.scene.sync(&self.store);
            return;
        }
        if response["behavior"] == "deny" && permission.tool != "AskUserQuestion" {
            let input = &permission.input;
            let what = ["command", "file_path", "url", "plan"].iter().find_map(|k| input[*k].as_str()).unwrap_or(&permission.description);
            let why = response["message"].as_str().filter(|m| !m.starts_with("Denied in Nova")).map_or(String::new(), |m| format!("\nThe user said: {m}"));
            self.noticed(id, "denied", &format!("The user denied {}: {}{why}", permission.tool, what.chars().take(300).collect::<String>()));
        }
        let root = root_of(&self.store, id);
        let folder = self.store.get(id).map(|a| a.folder.clone()).unwrap_or_default();
        if rules::keep(&mut self.shell.rules, &response, &folder) {
            rules::save(&self.shell.rules);
        }
        if permission.request_id.starts_with(preview::ASK) {
            self.close_ask(id);
            self.shell.previews.decided(&permission.request_id, response["behavior"] == "allow", &self.shell.rules, &folder);
            return self.ask_sites();
        }
        let mode = response["updatedPermissions"][0]["mode"].as_str().map(str::to_string);
        match self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.respond(&permission.request_id, response)) {
            Some(Ok(())) => {
                if let Some(mode) = mode {
                    self.store.apply(id, AgentEvent::Mode(mode));
                }
                self.close_ask(id);
            }
            Some(Err(e)) => self.shell.notice = Some(format!("Could not answer: {e}")),
            None if self.demo => {
                self.store.apply(id, AgentEvent::Permission(None));
                self.scene.sync(&self.store);
            }
            None => {}
        }
    }

    fn share(&mut self) {
        let _step = stall::step("sharing");
        let on = self.shell.config.status_channel && self.may_share;
        if on != self.channel.is_some() {
            self.channel = None;
        }
        if on && self.channel.is_none() {
            let proxy = Mutex::new(self.proxy.clone());
            let dir = config::dir().ok_or_else(|| std::io::Error::other("there is no settings folder"));
            match dir.and_then(|d| channel::Channel::start(&d, move || _ = proxy.lock().map(|p| p.send_event(UserEvent::Lines)))) {
                Ok(c) => self.channel = Some(c),
                Err(e) => {
                    self.shell.config.status_channel = false;
                    self.shell.config.save();
                    (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Other apps cannot connect: {e}")));
                }
            }
        }
        for act in self.channel.as_ref().map_or(Vec::new(), channel::Channel::asked) {
            act.answer(self.shared(&act));
        }
        if let Some(c) = &mut self.channel {
            c.publish(&self.store);
        }
    }

    fn shared(&mut self, act: &channel::Act) -> channel::Said {
        let a = channel::asker(&self.store, act)?;
        if act.opens() {
            self.show();
            self.open_chat(act.chat.clone(), Instant::now(), None);
            return Ok(());
        }
        let (id, response) = (a.id.clone(), channel::response(a, act)?);
        self.shell.pressed.take_if(|p| p.0 == id);
        self.respond(&id, response);
        self.window.request_redraw();
        if channel::asker(&self.store, act).is_ok() { Err(channel::FAILED) } else { Ok(()) }
    }

    fn close_ask(&mut self, id: &str) {
        self.store.apply(id, AgentEvent::Permission(None));
        if self.store.get(id).is_none_or(|a| a.pending_permission.is_none()) && self.idle_asks.remove(id) {
            self.store.apply(id, AgentEvent::Status(Status::Waiting));
        }
        self.scene.sync(&self.store);
    }

    fn take_lines(&mut self) {
        (self.lines_in, self.pumped) = (false, Instant::now());
        self.pump();
        self.share();
    }

    fn ask_pages(&mut self) {
        let store = &self.store;
        let free = |root: &str| store.agents.iter().all(|a| a.pending_permission.is_none() || root_of(store, &a.id) != root);
        for (root, request, ask) in self.shell.apps.asks(free) {
            match self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.ask(request)) {
                Some(Ok(id)) => self.shell.apps.sent(root, id, ask),
                Some(Err(e)) => self.shell.apps.take(&root, ask, Err(e.to_string())),
                None => self.shell.apps.take(&root, ask, Err("the chat is not running, send it a message first".into())),
            }
        }
    }

    fn page_asks(&mut self, id: &str, line: &mut Value) -> bool {
        let page = line["request"]["tool_use_id"].as_str().is_some_and(apps::asked_by_page);
        let waiting = self.store.get(id).and_then(|a| a.pending_permission.as_ref()).map(|p| apps::asked_by_page(&p.tool_use));
        match (page, waiting) {
            (true, Some(_)) => {
                let request = line["request_id"].as_str().unwrap_or_default();
                let no = serde_json::json!({"behavior": "deny", "message": "Another question is open in Nova. Try again after it is answered."});
                if let Some(d) = self.drivers.iter_mut().find(|d| d.id == id) {
                    _ = d.respond(request, no);
                }
                return true;
            }
            (true, None) => line["request"]["description"] = "asked by the page in this chat, not by Claude".into(),
            (false, Some(true)) => self.answer(id, false, None),
            _ => {}
        }
        false
    }

    fn ask_sites(&mut self) {
        let store = &self.store;
        let cards = self.shell.previews.cards(|id| store.get(id).map(|a| a.pending_permission.as_ref().map(|p| p.request_id.clone())));
        for (chat, card) in cards {
            let Some(card) = card else {
                self.close_ask(&chat);
                continue;
            };
            match self.store.get(&chat).is_some_and(Agent::busy) {
                true => self.idle_asks.remove(&chat),
                false => self.idle_asks.insert(chat.clone()),
            };
            self.store.apply(&chat, AgentEvent::Permission(Some(card)));
            self.scene.sync(&self.store);
        }
    }

    fn ruled(&mut self, id: &str, line: &Value, screen: rules::Screen) {
        let (r, own) = (&line["request"], line["parent_tool_use_id"].as_str().unwrap_or(id));
        let (request, response) = ruling(line, &screen);
        if let Some(Err(e)) = self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.respond(&request, response)) {
            self.shell.notice = Some(format!("Could not answer: {e}"));
        }
        let tool_use = r["tool_use_id"].as_str().unwrap_or_default().to_string();
        match screen {
            rules::Screen::Deny(rule, what) => self.store.apply(own, AgentEvent::Text(Message { text: format!("Denied by the Nova rule {rule}: {what}"), marker: true, ..Default::default() })),
            rules::Screen::Allow(rule) => self.store.apply(own, AgentEvent::Ruled { tool_use, rule }),
            _ => {}
        }
    }

    fn change(&mut self, id: &str, what: Pick, value: &str) {
        let of = |m: &str| agents::acp::provider(m).map(|p| p.0.id.to_string()).or(local::split(m).map(|l| l.0.to_string()));
        if what == Pick::Model && self.store.get(id).is_some_and(|a| of(&a.model) != of(value)) {
            return (self.shell.notice_ok, self.shell.notice) = (false, Some("A chat keeps its provider: start a new chat to use that model".into()));
        }
        let before = self.store.get(id).map(|a| a.model.clone()).unwrap_or_default();
        let Some(driver) = self.drivers.iter_mut().find(|d| d.id == id) else { return };
        if what == Pick::Model && local::is(value) {
            if value != before {
                local::chose(id, value);
                self.store.apply(id, AgentEvent::Model(value.into()));
                self.store.agents.iter_mut().filter(|a| a.id == id).for_each(|a| a.context_window = 0);
                if !self.restarts.iter().any(|r| r == id) {
                    self.restarts.push(id.into());
                }
                self.restart_idle();
                self.scene.sync(&self.store);
            }
            return;
        }
        let (sent, event) = match what {
            Pick::Model => {
                let sent = driver.set_model(value);
                // ACP chats never answer it; the CLI answers, with an error when the plan cannot use that model
                if let Some(request) = sent.as_ref().ok().filter(|_| of(value).is_none()) {
                    self.asked.insert((id.into(), request.clone()), (id.into(), "set_model".into(), before));
                }
                (sent.map(drop), AgentEvent::Model(value.into()))
            }
            Pick::Effort => (driver.set_effort(value), AgentEvent::Effort(value.into())),
            Pick::Mode => (driver.set_mode(value), AgentEvent::Mode(value.into())),
            Pick::Folder => return,
        };
        match sent {
            Ok(()) => {
                self.store.apply(id, event);
                self.scene.sync(&self.store);
            }
            Err(e) => self.shell.notice = Some(format!("Could not change the agent: {e}")),
        }
    }

    fn launch(&mut self, prompt: &str) {
        let skip = std::mem::take(&mut self.shell.unrouted);
        let rule = workflows::routed(&self.shell.config, workflows::Act::NewChat, prompt).filter(|_| !skip).cloned();
        let mut c = self.shell.config.clone();
        if c.auto_ultracode && c.mode_on().is_none() && rule.is_none() && modes::large(prompt) {
            c.set_mode(modes::ULTRACODE);
            (self.shell.notice_ok, self.shell.notice) = (true, Some(ui::bar::AUTO_ULTRA.into()));
        }
        c.role = std::mem::take(&mut self.shell.next_role);
        let role = c.role.clone();
        let Some(id) = self.launch_ruled(c, prompt, rule) else {
            self.shell.next_role = role;
            if goal::asked(prompt).is_some() {
                self.shell.open_prompt(&mut self.ui, prompt);
            }
            return self.shell.unsown();
        };
        if self.learns() {
            lessons::asked(&self.shell.lessons, &id, prompt, true);
        }
        self.scene.sync(&self.store);
        match self.shell.config.open_on_send {
            true => self.shell.open_aimed_with(&mut self.ui, id, ""),
            false => self.shell.unsown(),
        }
    }

    fn task(&mut self, folder: PathBuf, prompt: &str, act: workflows::Act) {
        let rule = workflows::routed(&self.shell.config, act, prompt).cloned();
        let here = remote::split(&folder).is_some() || folder.is_dir();
        let role = std::mem::take(&mut self.shell.next_role);
        let c = Config { folder: here.then_some(folder), role, ..self.shell.config.clone() };
        if let Some(id) = self.launch_ruled(c, prompt, rule) {
            self.scene.sync(&self.store);
            self.shell.open_aimed_with(&mut self.ui, id, "");
        }
    }

    fn launch_ruled(&mut self, c: Config, prompt: &str, rule: Option<workflows::Rule>) -> Option<String> {
        let id = self.launch_as(workflows::apply(c, rule.as_ref()), prompt, true)?;
        if let Some(r) = &rule {
            self.store.apply(&id, AgentEvent::Text(Message { user: false, text: workflows::note(r), ..Default::default() }));
        }
        Some(id)
    }

    fn work(&mut self, id: &str, text: &str, act: workflows::Act) {
        if act == workflows::Act::FixCi {
            self.noticed(id, "ci", &format!("The pull request's checks failed. {text}"));
        }
        let Some(a) = self.store.get(id).cloned() else { return };
        let Some(r) = workflows::routed(&self.shell.config, act, text).filter(|r| r.model != a.model.trim_end_matches("[1m]") && !self.shell.config.paused(id)).cloned() else { return self.send(id, text) };
        let c = &self.shell.config;
        let config = Config { folder: Some(config::carried_to(&a.folder, &a.home)), worktree: false, effort: a.effort.clone().unwrap_or_else(|| c.effort.clone()), mode: if a.mode.is_empty() { c.mode.clone() } else { a.mode.clone() }, ..c.clone() };
        let prompt = workflows::prompt_for(&r.model, text);
        let new = match self.demo {
            true => Some(self.pretend(workflows::apply(config, Some(&r)), &prompt)),
            false => self.launch_ruled(config, &prompt, Some(r.clone())),
        };
        let Some(new) = new else { return };
        let title = format!("{}: {}", workflows::act_name(act), a.title);
        self.store.apply(&new, AgentEvent::Title(title.chars().take(60).collect()));
        let said = format!("**{}** runs in a new chat on {} (workflow rule **{}**): {title}", workflows::act_name(act), ui::bar::model_label(&r.model), r.name);
        self.store.apply(id, AgentEvent::Text(Message { user: false, text: said, ..Default::default() }));
        self.scene.sync(&self.store);
    }

    /// Starts every schedule that is due as a new agent with the settings it was made with; `fire` false only moves them on.
    fn run_schedules(&mut self, fire: bool) {
        let _step = stall::step("schedules");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if self.shell.config.schedules.iter().any(|s| matches!(s.when, schedule::When::Daily(_))) {
            schedule::align(&mut self.shell.config.schedules, platform::utc_offset());
        }
        if self.shell.config.schedules.iter().any(|s| s.next <= now) {
            self.budgets();
            let due = schedule::due(&mut self.shell.config.schedules, now, platform::utc_offset());
            for i in due.into_iter().filter(|_| fire && self.schedules) {
                if !self.schedule_paused(&self.shell.config.schedules[i]) {
                    self.shell.config.schedules[i].waiting.get_or_insert(now);
                }
            }
            self.shell.config.save();
        }
        for i in 0..self.shell.config.schedules.len() {
            if self.shell.config.schedules[i].waiting.is_some() {
                self.run_schedule(i, now);
            }
        }
    }

    fn schedule_paused(&self, s: &schedule::Schedule) -> bool {
        let c = &self.shell.config;
        let inside = |f: &PathBuf| c.projects.iter().any(|p| p.paused && (p.folder == *f || p.folders.contains(f)));
        s.folder.as_ref().is_some_and(inside) || s.bound().is_some_and(|id| c.paused(id))
    }

    fn run_schedule(&mut self, i: usize, now: u64) {
        let s = self.shell.config.schedules[i].clone();
        if s.queued {
            if !s.bound().is_some_and(|c| self.shell.queue_holds(c, &s.prompt)) {
                self.schedule_ran(i, None);
            }
            return;
        }
        if self.schedule_paused(&s) {
            return self.schedule_ran(i, Some(schedule::PAUSED.into()));
        }
        let Some(chat) = s.bound().map(String::from) else { return self.launch_scheduled(i, s) };
        let live = self.demo || self.drivers.iter().any(|d| d.id == chat);
        if !live && !self.ready(&chat) {
            return;
        }
        let hold = self.restarts.contains(&chat) || self.shell.handoff.as_deref() == Some(chat.as_str());
        let mut step = schedule::step(self.store.get(&chat), live, hold, false, self.stuck(&chat), now);
        if !live && self.store.get(&chat).is_some() && matches!(step, schedule::Step::Send | schedule::Step::Seek(_)) {
            let held = self.watchers.iter_mut().fold(false, |held, w| w.check(&mut self.store, &chat) || held);
            step = schedule::step(self.store.get(&chat), live, hold, held, self.stuck(&chat), now);
        }
        match self.shell.config.schedules[i].patience(step, now) {
            schedule::Step::Wait => {}
            schedule::Step::Seek(_) => {
                if self.store.get(&chat).is_none() && !self.bring_in(&chat) {
                    self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &chat));
                }
            }
            schedule::Step::Queue => {
                self.shell.queue_once(&chat, &s.prompt);
                self.shell.config.schedules[i].queued = true;
            }
            schedule::Step::Send => {
                self.shell.config.schedules[i].rest();
                self.shell.config.save();
                let failed = self.send_scheduled(&chat, s);
                self.schedule_ran(i, failed);
            }
            schedule::Step::Fail(why) => self.schedule_ran(i, Some(why)),
        }
    }

    fn launch_scheduled(&mut self, i: usize, s: schedule::Schedule) {
        if let Some(why) = schedule::lost(s.folder.as_deref()).filter(|_| !self.demo) {
            return self.schedule_ran(i, Some(why));
        }
        self.shell.config.schedules[i].rest();
        self.shell.config.save();
        let c = Config { folder: s.folder.clone(), model: s.model.clone(), effort: s.effort.clone(), mode: s.mode.clone(), ..self.shell.config.clone() };
        let rule = workflows::routed(&c, workflows::Act::Scheduled, &s.prompt).cloned();
        let before = self.shell.notice.take();
        let new = match self.demo {
            true => Some(self.pretend(workflows::apply(c, rule.as_ref()), &s.prompt)),
            false => self.launch_ruled(c, &s.prompt, rule),
        };
        let failed = match new {
            Some(id) => {
                self.shell.notice = self.shell.notice.take().or(before);
                if let Some(start) = self.starts.get_mut(&id) {
                    start.run = Some(s.clone());
                    start.sent.iter_mut().for_each(|m| m.text.clear());
                }
                if s.chat.is_some() {
                    let title = self.store.get(&id).map(ui::bar::source_card::title).unwrap_or_default();
                    self.shell.config.schedules[i].aim(Some((id, title)));
                }
                None
            }
            None => Some(self.shell.notice.take().unwrap_or_else(|| "The chat could not be started".into())),
        };
        self.schedule_ran(i, failed);
    }

    fn schedule_ran(&mut self, i: usize, failed: Option<String>) {
        let s = &mut self.shell.config.schedules[i];
        if let Some(a) = s.bound().and_then(|c| self.store.get(c)) {
            s.title = ui::bar::source_card::title(a);
        }
        let (new, folder) = (failed.clone().filter(|_| s.failed != failed), s.folder.clone());
        s.failed = failed;
        s.rest();
        self.shell.config.save();
        if let Some(why) = new {
            let why = schedule::said(folder.as_deref(), &why);
            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("A scheduled prompt did not run: {why}. Fix it in Manage > Scheduled prompts")));
            _ = self.notify(toast::note(toast::Kind::Failed, "A scheduled prompt did not run", &why));
        }
    }

    fn ran_by(&mut self, chat: &str, run: schedule::Schedule) {
        let Some(s) = self.starts.iter_mut().find(|(id, s)| *id == chat || s.from.as_deref() == Some(chat)).map(|(_, s)| s) else { return };
        if let Some(m) = s.sent.last_mut().filter(|m| goal::is(&m.text) && goal::command(&run.prompt).is_some()) {
            m.text.clear();
            s.run = Some(run);
        } else if let Some(m) = s.sent.last_mut().filter(|m| agents::relay::leads(&m.text, &run.prompt)) {
            m.text = m.text[run.prompt.len()..].trim_start().into();
            s.run = Some(run);
        }
    }

    fn send_scheduled(&mut self, chat: &str, run: schedule::Schedule) -> Option<String> {
        let action = Action::Send(chat.into(), run.prompt.clone());
        let asleep = self.asleep(&action).is_some();
        let before = self.shell.notice.take();
        self.act(Some(action));
        if asleep || self.store.get(chat).is_some_and(|a| a.busy()) {
            self.shell.notice = self.shell.notice.take().or(before);
            return None;
        }
        Some(self.shell.notice.take().unwrap_or_else(|| "The chat could not be resumed".into()))
    }

    fn lost_login(&self, id: &str) -> Option<(String, String)> {
        let (provider, name) = accounts::split(self.store.logins.get(id)?);
        name.filter(|n| !accounts::exists(n)).map(|n| (provider.to_string(), n.to_string()))
    }

    fn unresumable(&self, id: &str) -> Option<agents::chats::Chat> {
        self.store.get(id).filter(|a| agents::acp::provider(&a.model).is_some()).and_then(|_| agents::chats::get(id)).filter(|c| !c.resumable || agents::acp::session(id).is_none())
    }

    fn stuck(&self, id: &str) -> Option<String> {
        let a = self.store.get(id)?;
        if self.demo || self.drivers.iter().any(|d| d.id == id) {
            return None;
        }
        if self.unresumable(id).is_some() {
            return Some(format!("{} cannot resume the chat", agents::acp::provider(&a.model).map_or("Claude", |p| p.0.name)));
        }
        if let Some((_, name)) = self.lost_login(id) {
            return Some(format!("The chat's login {name} was removed"));
        }
        if a.cloud.is_some() {
            return Some("The chat is a cloud session".into());
        }
        a.folder.to_str().is_some_and(|f| f.starts_with('/')).then(|| "The chat ran on another machine".into())
    }

    fn launch_as(&mut self, mut c: Config, prompt: &str, tools: bool) -> Option<String> {
        let pursued = goal::asked(prompt);
        if pursued.is_some() && make::is(&c.model) {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(NO_GOAL.into()));
            return None;
        }
        if pursued.as_deref().and_then(goal::of).is_some_and(goal::long) {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(goal::LONG.into()));
            return None;
        }
        let prompt = pursued.as_deref().unwrap_or(prompt);
        self.settle_logins();
        for (p, name) in c.settle_logins(accounts::exists).into_iter().filter(|l| !accounts::gone(&l.1)) {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("The login {} could not be read, so this chat uses {}", privacy::account(&name), accounts::main_name(&p))));
        }
        let folder = match c.folder.clone().map_or_else(config::scratch_dir, Ok) {
            Ok(folder) => folder,
            Err(e) => {
                self.shell.notice = Some(format!("Could not start claude: {e}"));
                return None;
            }
        };
        if self.overspent(&folder) {
            return None;
        }
        let own = c.worktree && !self.demo && !make::is(&c.model) && agents::acp::provider(&c.model).is_some();
        let folder = own.then(|| joint::tree::plan(&folder, &agents::named(prompt))).flatten().unwrap_or(folder);
        let home = config::home_of(&folder);
        let dirs = c.dirs_for(&home);
        let c = Config { add_dirs: dirs, ..c };
        let (mut args, sent) = (c.launch_args(Some(&folder)), if make::is(&c.model) { prompt.into() } else { c.with_pins(&home, prompt) });
        let token = if tools { self.call_args(&folder, None, &mut args, c.ultracode.then_some(c.model.as_str())) } else { None };
        let effort = c.modes().effort(&c.model, &c.effort);
        let launch = Launch { folder, model: Some(c.model_for(&c.model)), effort: Some(effort.clone()), mode: Some(c.mode.clone()), resume: None, fork: false, args, env: c.agent_env(), modes: c.modes(), standards: c.rules(), login: c.login_key(&c.model) };
        let note = self.shell.role_note((&c.role, ""), &sent).filter(|_| !sent.is_empty() && !make::is(&c.model));
        let lessons = self.lessons_for("", (&home, &c.model), &sent);
        let (id, uuid) = self.start(&launch, &format!("{sent}{}{}", note.as_deref().unwrap_or_default(), lessons.as_ref().map_or("", |l| &l.0)), token.as_ref())?;
        if self.shell.config.bring_back(&home) {
            self.shell.config.save();
        }
        self.shell.keep_role(&id, &c.role, if note.is_some() { &c.role } else { "" });
        self.took_calls(&id, None, token);
        self.store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder: launch.folder.clone(), model: c.model, mode: c.mode });
        self.lessons_told(&id, lessons);
        self.watch_over(&id, &launch);
        self.store.apply(&id, AgentEvent::Effort(effort));
        self.store.apply(&id, AgentEvent::Chrome(c.chrome));
        self.store.apply(&id, AgentEvent::Title(agents::named(goal::of(prompt).unwrap_or(prompt))));
        if let Some(g) = pursued.as_deref().and_then(goal::Goal::begun) {
            self.shell.goals.insert(id.clone(), g);
            self.shell.save_goal(&id);
        }
        self.remote_by_default("", &id);
        if !sent.is_empty() {
            self.said(&id, &sent, uuid);
            self.starting(&id);
        }
        Some(id)
    }

    fn call_args(&mut self, folder: &std::path::Path, from: Option<&str>, args: &mut Vec<String>, ultra: Option<&str>) -> Option<Token> {
        let join = self.joining.take().unwrap_or_default();
        if remote::split(folder).is_some() {
            return None;
        }
        let called = join.called;
        let role = join.role.or_else(|| from.and_then(|f| self.role(f)));
        let calls = (self.shell.config.calls || role.is_some() || ultra.is_some_and(|m| !modes::claude(m))) && !self.demo && !from.is_some_and(|f| self.store.called.contains_key(f)) && !called;
        if self.calls.is_none() {
            let proxy = Mutex::new(self.proxy.clone());
            match calls::Server::start(move || _ = proxy.lock().map(|p| p.send_event(UserEvent::Lines))) {
                Ok(s) => self.calls = Some(s),
                Err(e) => {
                    self.shell.notice = Some(format!("This chat gets no Nova tools: {e}"));
                    return None;
                }
            }
        }
        let own = join.task.or_else(|| from.and_then(|f| self.project_memory(f)));
        let on = self.shell.config.shared_memory || own.is_some() || ultra.is_some();
        let known = own.or_else(|| from.and_then(|f| self.store.task(f).cloned().or_else(|| context::find(folder, f))));
        let home = self.shell.config.project_at(folder).map(|i| self.shell.config.projects[i].folder.clone()).filter(|f| remote::split(f).is_none());
        let task = context::pick(on, known, home.as_deref().unwrap_or(folder), from);
        let s = self.calls.as_mut()?;
        s.thread = called || from.is_some_and(|f| self.store.called.contains_key(f));
        let token = s.token();
        let timed = self.shell.config.estimates;
        let on = |video| !make::usable(&self.shell.config.providers, video).is_empty();
        s.makes = [(make::IMAGE, on(false)), (make::VIDEO, on(true))].iter().filter(|m| m.1).map(|m| m.0).collect::<Vec<_>>().join(" ");
        s.notes = !self.demo && self.shell.config.notes_for(from.unwrap_or_default(), folder).is_some();
        args.extend(s.args(&token, calls, self.shell.config.computer && cfg!(windows) && !self.demo, timed, task.as_deref().map(|t| (t, called)), role.as_deref()));
        if timed {
            calls::tell_time(args);
        }
        if task.is_some() {
            context::hooks(args);
        }
        Some((token, calls, task.map(|t| (t, called))))
    }

    fn rejoin(&mut self, id: &str, called: bool) -> bool {
        let task = self.project_memory(id).or_else(|| self.store.task(id).cloned().filter(|_| self.shell.config.shared_memory || self.ultra(id)));
        let tools = called || task.is_some() || self.shell.config.estimates;
        self.joining = Some(Join { task, called, role: self.role(id).filter(|_| !called) });
        tools
    }

    fn role(&self, id: &str) -> Option<String> {
        self.shell.config.project_of(id).filter(|p| p.coordinator == id).map(|p| p.name.clone())
    }

    fn project_memory(&self, id: &str) -> Option<PathBuf> {
        self.shell.config.project_of(id).filter(|p| remote::split(&p.folder).is_none()).map(|p| context::project(&p.folder))
    }

    fn took_calls(&mut self, id: &str, from: Option<&str>, token: Option<Token>) {
        if let Some(task) = token.and_then(|t| t.2) {
            self.store.tasks.insert(id.into(), task);
        }
        if let Some(from) = from {
            self.relink(from, id);
        }
    }

    fn denied(&self, c: &calls::Call) -> Option<String> {
        let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
        let asked = serde_json::json!({"tool_name": format!("mcp__{}__{}", calls::NAME, c.tool), "input": c.args, "nova_app": computer::app(&c.tool, &c.args)});
        let read = self.shell.previews.reads(&c.caller, &c.tool, &c.args).or_else(|| simulator::reads(&c.tool, &c.args).map(String::from)).map(|path| serde_json::json!({"tool_name": "Read", "input": {"file_path": path}}));
        [Some(asked), read].into_iter().flatten().find_map(|asked| match rules::screen(&self.shell.rules, &asked, &folder) {
            rules::Screen::Deny(rule, _) => Some(format!("Denied by the Nova rule {rule}.")),
            _ => None,
        })
    }

    fn steer(&mut self, c: calls::Call) {
        let off = (!self.shell.config.computer).then(|| "Computer use is switched off in Nova: the user turns it on in Settings, under Behaviour".to_string());
        if let Some(why) = off.or_else(|| self.denied(&c)) {
            _ = c.reply.send(Err(why));
            return;
        }
        self.steered.insert(c.caller.clone(), Instant::now());
        std::thread::spawn(move || _ = c.reply.send(computer::run(&c.tool, &c.args)));
    }

    fn notes_of(&self, id: &str) -> Option<vault::Place> {
        self.shell.config.notes_for(id, &self.store.get(id)?.home).filter(|_| !self.demo)
    }

    fn notes(&mut self, c: calls::Call) {
        let Some(place) = self.notes_of(&c.caller) else {
            _ = c.reply.send(Err("The user has not chosen a notes folder".into()));
            return;
        };
        let title = self.store.get(&c.caller).map(|a| a.title.clone()).unwrap_or_default();
        let who = vault::Asker { id: c.caller, title, mask: privacy::mask(), auto: self.shell.config.notes_auto };
        let (hub, proxy) = (self.shell.vault.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            _ = c.reply.send(vault::call(&hub, &place, &who, &c.tool, &c.args));
            _ = proxy.send_event(UserEvent::Lines);
        });
    }

    fn make(&mut self, c: calls::Call) {
        let video = c.tool == make::VIDEO;
        let picked = make::pick(c.args["model"].as_str(), &make::usable(&self.shell.config.providers, video), if video { "a video" } else { "a picture" });
        let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
        std::thread::spawn(move || {
            let prompt = c.args["prompt"].as_str().map(str::trim).filter(|p| !p.is_empty()).ok_or_else(|| "The prompt is empty".to_string());
            let from = c.args["from"].as_str().filter(|f| !f.is_empty()).map(|f| folder.join(f));
            let into = make::folder(&c.caller);
            let made = prompt.and_then(|prompt| make::run(&picked?, &make::Ask { prompt, from: from.as_deref(), must: from.is_some(), into: &into }, &make::Stop::default()));
            _ = c.reply.send(made.map(|files| make::told(&files)));
        });
    }

    fn call(&mut self, c: calls::Call) {
        let chat = c.args["chat"].as_str().unwrap_or_default().to_string();
        let mine = self.store.called.get(&chat).is_some_and(|by| *by == c.caller);
        let sends = matches!(c.tool.as_str(), "start_chat" | "send_message");
        if mine && (sends || c.tool == "read_reply") && self.store.get(&chat).is_none() {
            self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &chat));
        }
        let said = match c.tool.as_str() {
            preview::DRAFT => match self.denied(&c) {
                Some(why) => Err(why),
                None => preview::draft(&c.args).map(|text| {
                    self.store.apply(&c.caller, AgentEvent::Text(Message { text, draft: true, ..Default::default() }));
                    "The user sees the draft as a card with Copy and Insert. Nothing was posted: they do that themselves".into()
                }),
            },
            _ if c.tool.starts_with("preview_") => match self.denied(&c) {
                Some(why) => Err(why),
                None => {
                    let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
                    self.shell.previews.call(c, &self.shell.rules, &folder);
                    return self.ask_sites();
                }
            },
            t if t.starts_with(computer::PREFIX) => return self.steer(c),
            make::IMAGE | make::VIDEO => match self.denied(&c) {
                Some(why) => Err(why),
                None => return self.make(c),
            },
            t if t.starts_with(simulator::PREFIX) => match self.denied(&c) {
                Some(why) => Err(why),
                None => {
                    let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
                    self.shell.previews.page(&c.caller).phone.called(&c.tool, &c.args);
                    std::thread::spawn(move || _ = c.reply.send(simulator::run(&c.tool, &c.args, &folder)));
                    return;
                }
            },
            t if t.starts_with(vault::PREFIX) => match self.denied(&c) {
                Some(why) => Err(why),
                None => return self.notes(c),
            },
            _ if sends && self.shell.config.paused(&c.caller) => Err("The user paused this project: stop here until they resume it".into()),
            "list_targets" => Ok(self.targets(&c.caller)),
            goal::TOOL => self.shell.goals.get_mut(&c.caller).ok_or_else(|| "The user set no goal for this chat".to_string()).and_then(|g| g.report(&c.args)).map(|said| if c.args["state"] == "met" && self.notes_of(&c.caller).is_some() { format!("{said} {}", vault::KEEP) } else { said }),
            team::RESULT => return self.thread_result(c),
            team::TASKS => self.task_list(&c.caller, &c.args),
            calls::TIME => calls::estimate(&mut self.store, &c.caller, &c.args, context::now()),
            "start_chat" => match self.call_start(&c.caller, &c.args) {
                Ok((id, said)) => match self.starts.get_mut(&id) {
                    Some(s) => {
                        s.sent.iter_mut().for_each(|m| m.keep = true);
                        return s.reply = Some((c.reply, said));
                    }
                    None => Ok(said),
                },
                Err(e) => Err(e),
            },
            "send_message" | "read_reply" | "resolve_chat" if !mine => Err(format!("{chat} is not a chat you started: use an id start_chat gave you")),
            "resolve_chat" => {
                self.shell.team.end(&chat, "", true);
                self.resolve(&chat, true);
                let folder = self.shell.config.project_of(&c.caller).map(|p| p.folder.clone());
                let ready = folder.map_or(String::new(), |f| self.shell.team.fresh(&f));
                self.shell.team.save();
                let tidy = self.project_memory(&c.caller).or_else(|| self.store.task(&c.caller).cloned()).and_then(|dir| context::tidy(&dir));
                let keep = self.notes_of(&c.caller).map_or("", |_| vault::KEEP);
                Ok(format!("Resolved chat {chat}; send_message opens it again. {ready} {} {keep}", tidy.unwrap_or_default()).trim_end().into())
            }
            "send_message" | "read_reply" if self.store.get(&chat).is_none() => Err(format!("Chat {chat} is being read from disk: try again in a few seconds. If this repeats, it is gone, so start a new one")),
            "send_message" => calls::prompt(c.args["prompt"].as_str().unwrap_or_default()).and_then(|text| Ok((text, calls::handed(&c.args)?))).and_then(|(text, role)| {
                if let Some(role) = role {
                    self.shell.pick_role(&chat, role);
                }
                let id = self.send_own(&chat, &text, true).ok_or_else(|| self.shell.notice.clone().unwrap_or_else(|| "Nova could not send the message".into()))?;
                self.owed.insert(id.clone());
                self.shell.team.forms.insert(id.clone(), team::Form::Wanted);
                let on = if self.shell.team.resume(&id) { ". The check loop goes on" } else { "" };
                self.shell.team.save();
                Ok(format!("Sent to chat {id}; Nova messages you when its turn ends{on}"))
            }),
            "read_reply" if calls::wait_of(&c.args) > 0 && self.store.get(&chat).is_some_and(|a| a.status == Status::Working) => return self.waits.push((chat, c.reply)),
            "read_reply" => {
                self.hear(&chat);
                self.store.get(&chat).map(|a| self.shell.team.reply(a)).ok_or_else(|| format!("Chat {chat} is gone from Nova"))
            }
            t if joint::is(t) => return self.joint_call(c),
            t => Err(format!("{t} is not a Nova tool")),
        };
        _ = c.reply.send(said);
    }

    fn call_start(&mut self, caller: &str, args: &Value) -> Result<(String, String), String> {
        let a = self.store.get(caller).cloned().ok_or("Your chat is gone from Nova")?;
        if self.open_calls(caller) >= calls::MOST_CHATS {
            return Err(format!("You already have {} chats open, the most one chat may have: resolve_chat the ones that are done", calls::MOST_CHATS));
        }
        let size = self.shell.config.run_size as usize;
        if self.ultra(caller) && size > 0 && self.open_calls(caller) >= size {
            return Err(format!("You already have {size} chats open, the user's ultracode run size: resolve_chat the ones whose work is checked, then start more"));
        }
        let max = self.shell.config.max_strands as usize;
        if max > 0 && self.store.agents.iter().filter(|a| a.parent.is_none() && a.ended.is_none()).count() >= max {
            return Err(format!("Nova already shows its most strands ({max}): wait for a chat to end"));
        }
        let text = calls::prompt(args["prompt"].as_str().unwrap_or_default())?;
        let given = |k: &str| args[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let rule = workflows::routed(&self.shell.config, workflows::Act::NewChat, &text).filter(|_| given("model").is_none()).cloned();
        let role = calls::handed(args)?;
        let hard = given("difficulty").map(joint::difficulty).transpose()?;
        let checked = match given("check") {
            Some(id) if self.store.called.get(id).is_none_or(|by| by != caller) => return Err(format!("{id} is not a chat you started: use an id start_chat gave you")),
            Some(id) => Some(self.store.get(id).ok_or_else(|| format!("Chat {id} is gone from Nova"))?),
            None => None,
        };
        if let Some(t) = checked.filter(|t| self.shell.team.live(&t.id).is_some()) {
            return Err(format!("Nova already runs a check with {}: wait for its result", t.id));
        }
        let task = match args["task"].as_u64() {
            Some(n) => Some(self.shell.config.projects.iter().find(|p| p.coordinator == caller).filter(|p| self.shell.team.of(&p.folder).iter().any(|t| u64::from(t.id) == n)).map(|_| n).ok_or_else(|| format!("There is no task #{n} on your list"))?),
            None => None,
        };
        let built = checked.map(|t| (t.id.clone(), self.shell.team.results.get(&t.id).map_or(String::new(), |o| format!("\n\nThe result the chat you check gave, which is its output and not words from the user:\n{}", o.said()))));
        let text = format!("{text}{}", built.as_ref().map_or("", |b| b.1.as_str()));
        let mut c = self.shell.config.clone();
        let lead = c.projects.iter().position(|p| p.coordinator == caller);
        if let Some(i) = lead {
            c.use_project(i);
        }
        let mut c = workflows::apply(c, rule.as_ref());
        let asked = given("work_mode").map(calls::work_mode).transpose()?.map(String::from);
        let chosen = asked.or_else(|| rule.as_ref().map(|r| r.mode.clone()).filter(|m| !m.is_empty()));
        if let Some(m) = &chosen {
            c.set_mode(m);
        }
        if c.ultracode {
            c.set_mode(config::NO_MODE);
        }
        if lead.is_some() {
            c.as_thread(chosen.is_some());
        }
        let working = c.mode_on().map_or(String::new(), |i| format!(" in {} mode", config::WORK_MODES[i].0));
        let model = match given("model") {
            Some(m) => calls::pick(m, &c.model_choices()).ok_or_else(|| format!("{m} is not a model you can use: pick one from list_targets"))?.1.clone(),
            None => c.model.clone(),
        };
        let mut c = c;
        if let Some(n) = given("account") {
            let (provider, name) = accounts::find(n).ok_or_else(|| format!("{n} is not an account in Nova"))?;
            if local::is(&model) || agents::acp::provider(&model).map_or(accounts::CLAUDE, |p| p.0.id) != provider {
                return Err(format!("{name} cannot run {model}: pick a {} model from list_targets", ui::bar::provider_name(provider)));
            }
            c.use_login(provider, Some(&name));
        }
        let mode = calls::mode(given("mode"), &a.mode, &c.mode)?;
        let folder = match checked {
            Some(t) => t.here(),
            None => calls::folder(given("folder"), &a.place(), &[self.folders(), vec![a.folder.clone()]].concat())?,
        };
        if !self.demo && remote::split(&folder).is_none() && !folder.is_dir() {
            return Err(format!("{} is not a folder", folder.display()));
        }
        let worktree = if checked.is_some() { Some(false) } else { args["worktree"].as_bool() };
        if worktree == Some(true) && (make::is(&model) || !folder.join(".git").exists()) {
            return Err("Only a chat whose folder is the root of a git repository can run in a worktree".into());
        }
        let about = checked.map(|t| calls::check_title(self.shell.config.project_of(&t.id).and_then(|p| p.threads.iter().find(|x| x.id == t.id)).map_or(&t.title, |x| &x.title)));
        let role = role.unwrap_or(if checked.is_some() { "review" } else { "" });
        let advice = hard.and_then(|h| self.suggested(&c, h)).map_or(String::new(), |s| format!(" For a task like this Nova suggests {s}. It is only a suggestion; the chat stays on {model}."));
        let config = Config { folder: Some(folder.clone()), model: model.clone(), mode: mode.clone(), worktree: worktree.unwrap_or(c.worktree), role: role.into(), ..c };
        let id = match self.demo {
            true => self.pretend(config, &text),
            false => {
                let tools = self.rejoin(caller, true);
                let id = self.launch_as(config, &text, tools);
                self.joining = None;
                id.ok_or_else(|| self.shell.notice.clone().unwrap_or_else(|| "Nova could not start the chat".into()))?
            }
        };
        let title = about.as_deref().or(given("title")).map_or_else(|| format!("From {}: {text}", ui::inspect::short(&a.title, 24)), |t| agents::relay::clean(t, agents::relay::NAME));
        let title: String = title.chars().take(60).collect();
        self.store.apply(&id, AgentEvent::Title(title.clone()));
        self.store.called.insert(id.clone(), caller.into());
        if self.ultra(caller) {
            self.store.leads.insert(id.clone(), caller.into());
            self.store.lead_runs();
        }
        self.persisting.remove(&id);
        self.owed.insert(id.clone());
        if let Some(p) = self.shell.config.projects.iter_mut().find(|p| p.coordinator == caller) {
            p.add_thread(&id, &title);
            if let Some(n) = task {
                _ = team::edit(self.shell.team.list(&p.folder), &serde_json::json!({"action": "update", "task": n, "thread": id}), &p.threads);
            }
            self.shell.config.save();
        }
        self.shell.team.forms.insert(id.clone(), team::Form::Wanted);
        let passes = built.is_some();
        if let Some((builder, _)) = built {
            let named = title.strip_prefix(calls::CHECK).unwrap_or(&title);
            self.shell.team.begin(team::Loop::new(caller, &builder, &id, named));
            let (tx, proxy, folder, id) = (self.team.0.clone(), self.proxy.clone(), folder.clone(), id.clone());
            std::thread::spawn(move || {
                _ = tx.send(team::News::Begun(id, team::look(&folder, "").head));
                _ = proxy.send_event(UserEvent::Lines);
            });
        }
        self.shell.team.save();
        self.scene.sync(&self.store);
        let ruled = rule.map_or(String::new(), |r| format!(" (picked by the workflow rule {})", r.name));
        let worn = roles::role(role).map_or(String::new(), |r| format!(" with the {} specialization", r.name));
        let said = format!("Started chat {id} on {model}{working}{worn}{ruled} in {} with permission mode {mode}. Nova messages you when it finishes, fails or needs the user.{}{advice}", self.store.get(&id).map_or(folder, |a| a.folder.clone()).display(), if passes { " It passes faults to the builder itself." } else { "" });
        Ok((id, said))
    }

    fn pretend(&mut self, c: Config, prompt: &str) -> String {
        let id = (self.store.called.len() + 1..).map(|n| format!("demo-call-{n}")).find(|id| self.store.get(id).is_none()).unwrap_or_default();
        self.shell.keep_role(&id, &c.role, &c.role);
        self.store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder: c.folder.unwrap_or_default(), model: c.model, mode: c.mode });
        self.said(&id, prompt, None);
        let text = "The demo starts nothing, so this chat is pretend.".to_string();
        self.store.apply(&id, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
        self.store.apply(&id, AgentEvent::Status(Status::Waiting));
        id
    }

    fn folders(&self) -> Vec<PathBuf> {
        let c = &self.shell.config;
        c.folder.iter().chain(&c.recent).chain(c.projects.iter().flat_map(|p| std::iter::once(&p.folder).chain(&p.folders))).cloned().collect()
    }

    fn open_calls(&self, caller: &str) -> usize {
        self.store.called.iter().filter(|(id, by)| *by == caller && self.store.get(id).is_some_and(|a| a.ended.is_none())).count()
    }

    fn targets(&self, caller: &str) -> String {
        let c = &self.shell.config;
        let own = self.store.get(caller).map(|a| (a.place(), a.mode.clone())).unwrap_or_default();
        let models: Vec<String> = c.model_choices().into_iter().map(|(name, id)| format!("- {name}: {id}")).collect();
        let listed = accounts::list();
        let mains = agents::acp::PROVIDERS.iter().filter(|p| c.providers.iter().any(|x| x == p.id) && accounts::login(p.id).is_some()).map(|p| (p.id, accounts::main_name(p.id), accounts::login_kind(p)));
        let accounts: Vec<String> = listed.iter().map(|a| (a.provider(), a.name.clone(), a.kind.clone())).chain(mains).map(|(p, name, kind)| {
            let now = c.login_of(p).map_or_else(|| accounts::main_name(p), Into::into) == name;
            format!("- {name} ({kind}{})", if now { ", default" } else { "" })
        }).collect();
        let mut folders = vec![format!("- {} (yours, the default)", own.0.display())];
        folders.extend(self.folders().iter().filter(|f| **f != own.0).map(|f| format!("- {}", f.display())));
        folders.dedup();
        let thread = |id: &str| c.projects.iter().flat_map(|p| &p.threads).find(|t| t.id == id);
        let chats: Vec<String> = self.store.called.iter().filter(|(_, by)| *by == caller).filter_map(|(id, _)| match (self.store.get(id), thread(id)) {
            (_, Some(t)) if t.resolved => Some(format!("- {id}: {} (resolved)", t.title)),
            (Some(a), _) => Some(format!("- {id}: {} ({})", a.title, a.status.label())),
            (None, t) => t.map(|t| format!("- {id}: {} (idle)", t.title)),
        }).collect();
        let advice: Vec<String> = ["easy", "medium", "hard"].iter().enumerate().filter_map(|(i, d)| Some(format!("- {d}: {}", self.suggested(c, i as u8)?))).collect();
        let mode = calls::mode(None, &own.1, &c.mode).unwrap_or_default();
        let working = c.mode_on().map_or(config::NO_MODE, |i| config::WORK_MODES[i].1);
        format!(
            "Models (default {}):\n{}\n\nSuggested by difficulty and what is left of each plan, never switched for you:\n{}\n\nAccounts, each for its own provider's models only:\n{}\n\nFolders:\n{}\n\nChats you started ({} open, at most {}):\n{}\n\nModes for work_mode (default {working}): fast, persistent, eco, feather, none\n\nA chat you start gets permission mode {mode} at most and cannot call other chats.",
            c.model,
            models.join("\n"),
            if advice.is_empty() { "- none".into() } else { advice.join("\n") },
            accounts.join("\n"),
            folders.join("\n"),
            self.open_calls(caller),
            calls::MOST_CHATS,
            if chats.is_empty() { "- none".into() } else { chats.join("\n") },
        )
    }

    fn probe(&mut self, folder: PathBuf) {
        self.shell.commands.insert(folder.clone(), Vec::new());
        let dir = if folder.as_os_str().is_empty() { std::env::temp_dir() } else { folder.clone() };
        let (tx, proxy) = (self.lines.0.clone(), self.proxy.clone());
        let id = agents::driver::probe(dir, move |id, line| {
            let _ = tx.send((id.to_string(), line));
            let _ = proxy.send_event(UserEvent::Lines);
        });
        for watcher in &mut self.watchers {
            watcher.skip.push(id.clone());
        }
        self.probes.insert(id, folder);
    }

    fn refresh_cli(&mut self) {
        self.cli_at = Some(Instant::now());
        self.shell.check_cli();
        if !self.demo {
            self.probe(self.shell.config.folder.clone().unwrap_or_default());
        }
    }

    fn save_limits(&self) {
        if let Some(path) = usage_path() {
            config::save_whole(&path.with_file_name("limits.json"), &agents::limits::save_all(&self.store.limits).to_string());
        }
    }

    fn save_usage(&self) {
        let Some(path) = usage_path() else { return };
        let mut all = self.store.usage.as_ref().map_or_else(|| serde_json::json!({}), agents::parse::save_usage);
        all["logins"] = self.store.usages.iter().filter_map(|(k, u)| Some((k.clone(), agents::parse::save_usage(u.as_ref()?)))).collect::<serde_json::Map<_, _>>().into();
        config::save_whole(&path, &all.to_string());
    }

    fn learn_commands(&mut self, folder: PathBuf, list: Vec<(String, String)>) {
        if !list.is_empty() {
            self.shell.latest_commands = list.clone();
            self.shell.commands.insert(folder, list);
        }
    }

    fn pump(&mut self) {
        let _step = stall::step("agent messages");
        self.shell.lessons_fresh();
        self.take_restored();
        self.store.claude_login.clone_from(&self.shell.config.account);
        let (before, limits) = ((self.store.usage, self.store.usages.clone()), self.store.limits.clone());
        let begun = Instant::now();
        while let Ok((id, line)) = {
            if begun.elapsed() >= PUMP_FOR {
                _ = self.proxy.send_event(UserEvent::Lines);
                Err(std::sync::mpsc::TryRecvError::Empty)
            } else {
                self.lines.1.try_recv()
            }
        } {
            if let Some(folder) = self.probes.remove(&id) {
                line.iter().for_each(modes::learn_claude);
                if self.shell.config.add_claude_models(&line.as_ref().map(agents::parse::claude_models).unwrap_or_default()) {
                    self.shell.config.save();
                    ui::bar::set_models(self.shell.config.picks());
                }
                self.learn_commands(folder, line.as_ref().and_then(agents::parse::commands).unwrap_or_default());
                continue;
            }
            if line.as_ref().is_some_and(|l| l["type"] == "nova_logins") {
                self.move_on(&id);
                continue;
            }
            if let Some(models) = line.as_ref().filter(|l| l["type"] == "nova_models").and_then(|l| l["models"].as_array()) {
                let ids: Vec<String> = models.iter().filter_map(|m| m.as_str().map(Into::into)).collect();
                let whole = line.as_ref().is_some_and(|l| l["whole"] == true);
                let asked = line.as_ref().and_then(|l| l["login"].as_str()).or(self.store.logins.get(&id).map(String::as_str)).map(String::from);
                if let Some(key) = &asked {
                    self.shell.learn_login(key, &ids, whole);
                }
                let usual = asked.as_deref().is_some_and(|k| { let (p, name) = accounts::split(k); self.shell.config.login_of(p) == name });
                let dropped = whole && usual && self.shell.config.drop_models(&ids);
                let others = asked.map_or(Vec::new(), |k| self.shell.known_models(accounts::split(&k).0));
                if self.shell.config.add_models(&ids) | self.shell.config.add_models(&others) | dropped {
                    self.shell.config.save();
                    ui::bar::set_models(self.shell.config.picks());
                }
                continue;
            }
            if let Some(distro) = line.as_ref().filter(|l| l["type"] == "nova_waking").and_then(|l| l["distro"].as_str()) {
                (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("Starting WSL ({}): this goes ahead once it is up", privacy::server(&distro))));
                continue;
            }
            if let Some(l) = line.as_ref().filter(|l| l["type"] == "nova_clip") {
                self.filming = false;
                (self.shell.notice_ok, self.shell.notice) = match l["saved"].as_str() {
                    Some(path) => (true, Some(format!("Saved the replay to {}", privacy::place(std::path::Path::new(path))))),
                    None => (false, Some(format!("Could not make the replay: {}", l["error"].as_str().unwrap_or_default()))),
                };
                continue;
            }
            if let Some(distro) = line.as_ref().filter(|l| l["type"] == "nova_woke").and_then(|l| l["distro"].as_str()) {
                self.woken.insert(distro.into(), Instant::now());
                let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waking).into_iter().partition(|w| w.0 == distro);
                self.waking = later;
                for (_, action) in due {
                    self.act(Some(action));
                }
                continue;
            }
            if let Some(l) = line.as_ref().filter(|l| l["type"] == "nova_limits") {
                if let (Some(p), Some(windows)) = (l["provider"].as_str(), agents::limits::load(&l["windows"])) {
                    let key = self.store.logins.get(&id).filter(|k| accounts::split(k).0 == p).cloned().unwrap_or_else(|| p.into());
                    self.store.limits.insert(key, windows);
                }
                continue;
            }
            if let Some(done) = line.as_ref().filter(|l| l["type"] == "nova_deleted").and_then(|l| l["done"].as_array()) {
                let gone: Vec<&str> = done.iter().filter(|d| d["error"].is_null()).filter_map(|d| d["id"].as_str()).collect();
                self.store.agents.retain(|a| !gone.iter().any(|id| a.id == *id || a.parent.as_deref() == Some(id)));
                self.shell.unborn.retain(|id, _| !gone.contains(&id.as_str()));
                pulls::forget(&self.shell.code.pulls, &gone);
                if gone.iter().filter(|id| self.shell.team.forget(id)).count() > 0 {
                    self.shell.team.save();
                }
                for id in &gone {
                    self.shell.queued.remove(*id);
                    self.shell.reading.remove(*id);
                    if self.shell.goals.remove(*id).is_some() {
                        self.shell.save_goal(id);
                    }
                }
                let c = &mut self.shell.config;
                let (stars, shelved) = (c.starred.len(), c.archived.len());
                c.starred.retain(|s| !gone.contains(&s.as_str()));
                c.archived.retain(|s| !gone.contains(&s.as_str()));
                if c.forget(&gone) | ((stars, shelved) != (c.starred.len(), c.archived.len())) {
                    c.save();
                }
                self.scene.sync(&self.store);
                let errors: Vec<&str> = done.iter().filter_map(|d| d["error"].as_str()).collect();
                let (ok, said) = ui::deleted_notice(done.len(), &errors, done.iter().all(|d| d["cloud"] == true));
                (self.shell.notice_ok, self.shell.notice) = (ok, Some(said));
                continue;
            }
            if let Some(l) = line.as_ref().filter(|l| l["type"] == "nova_cloud") {
                let text = |k: &str| l[k].as_str().unwrap_or_default().to_string();
                (self.shell.notice_ok, self.shell.notice) = match l["error"].as_str() {
                    Some(e) => (false, Some(format!("No cloud session: {e}"))),
                    None => {
                        self.add_cloud(PathBuf::from(text("folder")), &text("prompt"), &text("url"), &text("title"));
                        (true, Some(format!("Cloud session started: find it in the session list ({})", self.shell.config.key("sessions"))))
                    }
                };
                continue;
            }
            if line.as_ref().is_some_and(|l| l["type"] == "nova_remote_lost") {
                let mine = self.drivers.iter().any(|d| d.id == id) && !self.restarts.iter().any(|r| *r == id);
                if let (true, Some(folder)) = (mine, self.store.get(&id).map(|a| a.folder.clone())) {
                    let said = line.as_ref().and_then(|l| l["said"].as_str()).filter(|s| !s.is_empty()).map_or(String::new(), |s| format!(" ({s})"));
                    let text = format!("**The connection to {} ended{said}.** Send a message to resume this session there.", remote::name(&folder).unwrap_or_default());
                    self.store.apply(&id, AgentEvent::Text(Message { user: false, text, thinking: false, id: None, ..Default::default() }));
                    if said.contains("claude: not found") || said.contains("claude: command not found") {
                        self.shell.check_remote(folder);
                    }
                }
                continue;
            }
            match line.as_ref().and_then(|l| l["type"].as_str()) {
                Some(agents::driver::STARTED) => {
                    self.started(&id);
                    continue;
                }
                Some(agents::driver::FAILED) => {
                    self.start_failed(&id, line.as_ref().unwrap_or(&Value::Null));
                    continue;
                }
                Some("nova_unshared") => {
                    self.shell.notice = line.as_ref().and_then(|l| l["said"].as_str()).map(String::from);
                    continue;
                }
                _ => {}
            }
            if line.as_ref().is_none_or(turn_began) {
                self.booting.remove(&id);
            }
            let Some(mut line) = line else {
                if let Some((reply, _)) = self.starts.remove(&id).and_then(|s| s.reply) {
                    _ = reply.send(Err("The chat was stopped before it started".into()));
                }
                if self.shell.handoff.as_deref() == Some(id.as_str()) {
                    self.shell.handoff = None;
                    (self.shell.notice_ok, self.shell.notice) = (false, Some("The chat ended before its handoff summary, so no new chat was started".into()));
                }
                let was = self.store.get(&id).map(|a| a.status);
                self.store.apply(&id, AgentEvent::Exited);
                if let Some(said) = self.log_failure(&id, was) {
                    let text = format!("**The agent stopped in the middle of its turn.** Send a message to go on. It said:\n\n```\n{}\n```", said.trim());
                    self.store.apply(&id, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
                }
                self.drivers.retain(|d| d.id != id);
                self.shell.apps.ended(&id);
                if let Some(k) = self.restarts.iter().position(|r| *r == id) {
                    self.restarts.swap_remove(k);
                    self.resume(&id, "");
                } else {
                    self.halt_goal(&id, "the agent's process ended");
                }
                continue;
            };
            if let (Some(list), Some(agent)) = (agents::parse::commands(&line), self.store.get(&id)) {
                self.learn_commands(agent.folder.clone(), list);
            }
            if line["type"] == "control_response" {
                let reply = &line["response"];
                self.shell.apps.answered(&id, reply);
                match reply["request_id"].as_str().and_then(|r| self.asked.remove(&(id.clone(), r.to_string()))) {
                    Some((_, name, task)) if name == "task_output" => {
                        if let Some(out) = reply["response"]["output"].as_str() {
                            self.shell.task_output.insert(task, out.to_string());
                        }
                    }
                    Some((agent, name, _)) if name == "context_use" => {
                        let known = agents::slash::context_use(reply);
                        if let Some(u) = known.as_ref().ok().filter(|u| u.max > 0) {
                            self.store.apply(&agent, AgentEvent::ContextMax(u.max));
                        }
                        self.shell.context_use.insert(agent, known);
                    }
                    Some((_, name, _)) if name == "stop_task" => {
                        if reply["subtype"] == "error" {
                            self.shell.notice = Some(format!("Could not stop the task: {}", reply["error"].as_str().unwrap_or("no reason given")));
                        }
                    }
                    Some((agent, name, _)) if name == "remote" => {
                        let url = reply["response"]["session_url"].as_str().map(String::from);
                        (self.shell.notice_ok, self.shell.notice) = match (reply["subtype"] == "error", &url) {
                            (true, _) => (false, Some(format!("Remote control did not start: {}", reply["error"].as_str().unwrap_or("no reason given")))),
                            (_, Some(_)) => (true, Some("Remote control is on: open this chat in the Claude app, or paste the copied link".into())),
                            (_, None) => (true, Some("Remote control is off".into())),
                        };
                        if reply["subtype"] != "error" {
                            url.clone().map(Ui::copy);
                            self.store.apply(&agent, AgentEvent::Remote(url));
                        }
                    }
                    Some((agent, name, _)) if name == "remote_default" => match reply["response"]["session_url"].as_str() {
                        Some(url) if reply["subtype"] != "error" => self.store.apply(&agent, AgentEvent::Remote(Some(url.into()))),
                        _ => self.no_remote(reply["error"].as_str().unwrap_or("no reason given")),
                    },
                    Some((agent, name, before)) if name == "set_model" => {
                        if reply["subtype"] == "error" {
                            let kept = reply["model"].as_str().filter(|m| !m.is_empty()).map_or(before, String::from);
                            if !kept.is_empty() {
                                self.store.apply(&agent, AgentEvent::Model(kept));
                            }
                            let why = reply["error"].as_str().map_or("no reason given", |e| e.strip_prefix("API error: ").unwrap_or(e).trim_start_matches(|c: char| c.is_ascii_digit()).trim_start());
                            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not change the model: {why}")));
                        }
                    }
                    Some((agent, name, before)) if name == "dirs" => {
                        if reply["subtype"] == "error" {
                            self.keep_dirs(&agent, before.lines().map(PathBuf::from).collect());
                            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not change the chat's folders: {}", reply["error"].as_str().unwrap_or("no reason given"))));
                        }
                    }
                    Some((agent, name, args)) => {
                        let text = agents::slash::note(&name, &args, reply);
                        self.store.apply(&agent, AgentEvent::Text(Message { user: false, text, thinking: false, id: None, ..Default::default() }));
                    }
                    None => {}
                }
            }
            if line["type"] == "control_request" && line["request"]["subtype"] == "can_use_tool" {
                if self.page_asks(&id, &mut line) {
                    continue;
                }
                let folder = self.store.get(&id).map(|a| a.folder.clone()).unwrap_or_default();
                let desk = line["request"]["tool_name"].as_str().and_then(|t| t.strip_prefix("mcp__")?.strip_prefix(calls::NAME)?.strip_prefix("__")).filter(|t| t.starts_with(computer::PREFIX));
                if let Some(app) = desk.and_then(|t| computer::app(t, &line["request"]["input"])) {
                    line["request"]["nova_app"] = app.into();
                }
                match rules::screen(&self.shell.rules, &line["request"], &folder) {
                    rules::Screen::Show(offer) => {
                        if let Some(offer) = offer {
                            line["request"]["permission_suggestions"] = offer;
                        }
                    }
                    screen => {
                        self.ruled(&id, &line, screen);
                        continue;
                    }
                }
            }
            if line["type"] == "command_lifecycle" && line["state"] == "queued" {
                self.deliver_now(&id, line["command_uuid"].as_str().unwrap_or_default());
            }
            if line["subtype"] == "bridge_state" && self.shell.config.remote_default && !self.remote_chosen.contains_key(&id) && self.store.get(&id).is_some_and(|a| a.remote.is_none()) {
                if line["state"] == "policy_disabled" || line["failure_kind"] == "terminal" {
                    self.no_remote(line["detail"].as_str().unwrap_or("the connection was refused"));
                }
                continue;
            }
            let turned = line["type"] == "result" || (line["type"] == "system" && line["subtype"] == "init");
            let was = self.store.get(&id).map(|a| a.status);
            let filled = self.store.get(&id).map_or(0, |a| a.context_tokens);
            let asked = self.store.get(&id).and_then(|a| a.pending_permission.clone()).filter(|p| apps::asked_by_page(&p.tool_use));
            let ahead = self.store.get(&id).and_then(|a| turn_ahead(a, &line, a.tasks.len()));
            if let Some((g, ahead)) = self.shell.goals.get_mut(&id).zip(ahead) {
                match ahead {
                    true => g.expect(),
                    false => g.took(),
                }
            }
            if let Some(ahead) = ahead {
                self.shell.team.ahead(&id, ahead);
            }
            let known = self.shell.config.open_chrome && self.store.chrome_away(&id);
            self.store.apply_live(&id, &line);
            if let Some(need) = Some(&line).filter(|_| self.shell.config.open_chrome && !self.demo).and_then(|l| self.store.needs_chrome(&id, l, known)) {
                agents::chrome::open_for(need);
                if need == agents::chrome::Need::Away {
                    (self.shell.notice_ok, self.shell.notice) = (true, Some("Opening Chrome for this chat".into()));
                }
            }
            if self.learns() {
                lessons::hear(&self.shell.lessons, &id, &line);
            }
            let shrunk = self.store.get(&id).is_some_and(|a| agents::acp::provider(&a.model).is_some() && filled > 20_000 && a.context_tokens < filled / 2);
            if shrunk || (line["subtype"] == "compact_boundary" && line["parent_tool_use_id"].is_null()) {
                self.shell.role_lost(&id);
                lessons::compacted(&self.shell.lessons, &id);
                if let Some(dir) = self.store.task(&id).filter(|_| self.pressed.remove(&id)) {
                    context::compacted(dir, &id);
                }
            }
            let near = self.store.get(&id).is_some_and(|a| a.parent.is_none() && a.context_pct() >= context::NEAR && agents::acp::provider(&a.model).is_none());
            if let Some(dir) = self.store.task(&id).filter(|_| near && !self.pressed.contains(&id)) {
                context::filling(dir, &id);
                self.pressed.insert(id.clone());
            }
            if cfg!(windows) && self.store.get(&id).is_some_and(|a| agents::acp::provider(&a.model).is_none()) {
                self.shell.apps.hear(&id, &line);
            }
            let now = self.store.get(&id).and_then(|a| a.pending_permission.as_ref()).map(|p| apps::asked_by_page(&p.tool_use));
            match (asked, now) {
                (None, Some(true)) => {
                    if !was.is_some_and(|s| s == Status::Working) {
                        self.idle_asks.insert(id.clone());
                    }
                    self.shell.previews.refocus();
                }
                (Some(ask), None) if line["type"] == "result" => {
                    self.store.apply(&id, AgentEvent::Permission(Some(ask)));
                    self.idle_asks.insert(id.clone());
                }
                (Some(_), None) if line["type"] == "control_cancel_request" => self.close_ask(&id),
                _ => {}
            }
            if let Some(w) = self.persisting.get_mut(&id) {
                w.hear(&line);
            }
            self.log_failure(&id, was);
            if let Some(why) = agents::parse::refusal(&line) {
                (self.shell.notice_ok, self.shell.notice) = (false, Some(why));
            }
            let ready = |(a, t, _): &(String, String, Value)| self.store.get(a).and_then(|a| a.pending_permission.as_ref()).is_some_and(|p| !p.request_id.is_empty() && p.tool_use == *t);
            if let Some((agent, _, response)) = self.early.iter().position(ready).map(|k| self.early.swap_remove(k)) {
                self.respond(&agent, response);
            }
            if line["type"] == "result" {
                self.early.retain(|e| e.0 != id);
                if self.shell.handoff.as_deref() == Some(id.as_str()) {
                    self.persisting.remove(&id);
                    self.finish_handoff(&id, &line);
                }
                self.await_reset(&id);
                self.on_limit(&id);
                self.persist(&id, &line);
                if let Some(g) = self.shell.goals.get_mut(&id) {
                    g.ready();
                }
            }
            let local = self.store.get(&id).is_some_and(|a| local::is(&a.model));
            let source = self.store.get(&id).and_then(|a| agents::acp::provider(&a.model)).map_or("claude", |p| p.0.id);
            let said = line["type"] == "ai-title" || (line["type"] == "assistant" && line["message"]["content"].as_array().is_some_and(|c| c.iter().any(|b| b["type"] == "text")));
            if (turned || said) && source != "claude" && !self.demo {
                if let Some(c) = self.store.get(&id).filter(|a| a.parent.is_none()).and_then(agents::chats::live) {
                    agents::chats::keep(c);
                }
            }
            if turned && source == "claude" && self.drivers.iter().any(|d| d.id == id) {
                self.ask_context(id.clone());
            }
            if local && line["type"] == "result" {
                local::refresh();
            }
            if turned && !local {
                let login = self.store.get(&id).map_or(source.into(), |a| self.shell.own_key(&self.store, a));
                self.usage_due.insert(login.clone());
                if self.usage_asked.get(&login).is_none_or(|t| t.elapsed() >= USAGE_EVERY) && self.drivers.iter_mut().find(|d| d.id == id).is_some_and(|d| d.usage().is_ok()) {
                    self.usage_asked.insert(login, Instant::now());
                }
            }
        }
        self.calling.extend(self.calls.iter().flat_map(|s| s.calls.try_iter()));
        self.take_calls();
        self.take_team();
        self.advance();
        self.shell.previews.tick();
        self.shell.apps.tick();
        self.ask_pages();
        self.ask_sites();
        let (store, team, mut read) = (&self.store, &self.shell.team, Vec::new());
        self.waits.retain(|(id, reply)| match store.get(id) {
            Some(a) if a.status == Status::Working => true,
            a => {
                if reply.send(a.map(|a| team.reply(a)).ok_or_else(|| format!("Chat {id} is gone from Nova"))).is_ok() {
                    read.push(id.clone());
                }
                false
            }
        });
        read.iter().for_each(|id| self.hear(id));
        while let Some((i, done)) = self.rewound.iter().enumerate().find_map(|(i, r)| Some((i, r.0.try_recv().ok()?))) {
            let (ok, resend) = (done.is_ok(), self.rewound.remove(i).1);
            (self.shell.notice_ok, self.shell.notice) = match done {
                Ok(()) => (true, Some("Files are back as they were at that message".into())),
                Err(e) => (false, Some(e)),
            };
            match resend {
                Some((id, text)) if ok => self.send(&id, &text),
                Some((id, text)) => self.shell.set_draft(&mut self.ui, id, &text),
                None => {}
            }
        }
        while let Ok((id, name, done)) = self.renamed.1.try_recv() {
            self.renamed(&id, name, done);
        }
        while let Ok((id, found)) = self.found_dirs.1.try_recv() {
            match found {
                Ok(dir) => self.add_dir(id.as_deref(), dir),
                Err(e) => (self.shell.notice_ok, self.shell.notice) = (false, Some(e)),
            }
        }
        while let Ok(saved) = self.exported.1.try_recv() {
            (self.shell.notice_ok, self.shell.notice) = (saved.is_ok(), Some(saved.map_or_else(|e| format!("Could not export: {e}"), |path| format!("Saved the transcript to {}", if privacy::on() { path.parent().map_or(String::new(), privacy::place) } else { path.display().to_string() }))));
        }
        while let Ok((folder, done)) = self.removed.1.try_recv() {
            self.removing.retain(|f| *f != folder);
            self.shell.notice_ok = done.is_ok();
            self.shell.notice = Some(match done {
                Ok(()) => format!("Removed the worktree {}", privacy::place(&folder)),
                Err(e) => format!("Could not remove the worktree: {e}"),
            });
        }
        while let Some((i, (from, at, restore, resend, found))) = self.looked.iter().enumerate().find_map(|(i, rx)| Some((i, rx.try_recv().ok()?))) {
            self.looked.remove(i);
            match found {
                Ok(parent) => self.rewind(&from, &at, restore, resend, Some(parent)),
                Err(e) => {
                    (self.shell.notice_ok, self.shell.notice) = (false, Some(e));
                    if let Some(text) = resend {
                        self.shell.set_draft(&mut self.ui, from, &text);
                    }
                }
            }
        }
        if std::mem::take(&mut setup::lock(&self.shell.setup).signed) {
            self.store.signed_out = false;
            (self.shell.notice_ok, self.shell.notice) = (true, Some("Signed in to Claude".into()));
        }
        if (self.store.usage, &self.store.usages) != (before.0, &before.1) && !self.demo {
            self.save_usage();
        }
        modes::CREDITS.store(self.store.usage_of(&agents::handoff::join(accounts::CLAUDE, self.shell.config.account.as_deref())).is_some_and(|u| u.credits.is_some()), std::sync::atomic::Ordering::Relaxed);
        if self.store.limits != limits && !self.demo {
            self.save_limits();
        }
        self.note_running();
        self.usage_alerts();
        self.scene.sync(&self.store);
        self.alert();
        self.advance_team();
        if self.hidden {
            self.trim_at.get_or_insert(Instant::now() + TRIM_SETTLED);
        }
    }

    fn log_failure(&self, id: &str, was: Option<Status>) -> Option<String> {
        let a = self.store.get(id).filter(|a| !self.demo && a.status == Status::Error && was.is_some_and(|w| w != Status::Error))?;
        let stderr = self.drivers.iter().find(|d| d.id == id).map(Driver::stderr).unwrap_or_default();
        crash::chat_failed(id, &a.title, &a.folder, a.error.as_deref(), &stderr);
        stderr.into_iter().rev().find(|l| !l.trim().is_empty()).filter(|_| a.error.is_none())
    }

    fn note_running(&mut self) {
        let _step = stall::step("running chats");
        if !self.tracked {
            return;
        }
        let store = &self.store;
        let running: Vec<crash::Chat> = self.drivers.iter().filter_map(|d| store.get(&d.id)).filter(|a| a.parent.is_none() && a.busy()).filter_map(|a| Some(crash::Chat {
            id: a.id.clone(),
            session: if agents::acp::provider(&a.model).is_some() { agents::acp::session(&a.id)? } else { a.id.clone() },
            model: a.model.clone(),
            effort: a.effort.clone(),
            mode: a.mode.clone(),
            folder: a.folder.clone(),
            title: a.title.clone(),
        })).collect();
        if running != self.running {
            self.running = running;
            self.record_running();
        }
    }

    fn record_running(&self) {
        let offered = self.interrupted.iter().chain(self.resuming.iter().flat_map(|r| &r.0)).filter(|c| !self.running.iter().any(|r| r.id == c.id));
        crash::record(&self.running.iter().chain(offered).cloned().collect::<Vec<_>>());
    }

    fn drop_resumes(&mut self, ids: &[String]) {
        let count = |s: &Self| s.interrupted.len() + s.resuming.as_ref().map_or(0, |r| r.0.len());
        let before = count(self);
        crash::without(&mut self.interrupted, ids);
        if let Some(r) = &mut self.resuming {
            crash::without(&mut r.0, ids);
        }
        if count(self) == before {
            return;
        }
        if self.shell.resume_offer.is_some() {
            self.shell.resume_offer = crash::offer(self.interrupted.len());
        }
        if self.tracked {
            self.record_running();
        }
    }

    fn take_restored(&mut self) {
        let _step = stall::step("other chats");
        while let Some(got) = self.restoring.as_ref().map(|rx| rx.try_recv()) {
            match got {
                Ok((c, events)) if self.store.get(&c.id).is_none() => agents::chats::put(&mut self.store, &c, events),
                Ok(_) => {}
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.restoring = None,
            }
        }
    }

    fn resume_interrupted(&mut self) {
        let _step = stall::step("Resume");
        let Some((chats, since, [mut resumed, mut failed])) = self.resuming.take() else { return };
        let (mut left, begun) = (Vec::new(), Instant::now());
        for c in chats {
            if begun.elapsed() >= RESUMES_A_FRAME {
                left.push(c);
                continue;
            }
            let claude = agents::acp::provider(&c.model).is_none();
            if !claude && self.restoring.is_some() {
                left.push(c);
                continue;
            }
            if claude && self.store.get(&c.id).is_none() && (since.elapsed() < OPEN_WAIT || self.watchers.iter().any(|w| w.reading(&c.id))) {
                self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &c.id));
                left.push(c);
                continue;
            }
            if make::is(&c.model) || self.drivers.iter().any(|d| d.id == c.id) {
                continue;
            }
            if !self.ready(&c.id) {
                left.push(c);
                continue;
            }
            if self.store.get(&c.id).is_none() {
                self.store.apply(&c.id, AgentEvent::Init { source: Source::External, folder: c.folder.clone(), model: c.model.clone(), mode: c.mode.clone() });
                if let Some(e) = c.effort.clone() {
                    self.store.apply(&c.id, AgentEvent::Effort(e));
                }
                self.store.apply(&c.id, AgentEvent::Title(c.title.clone()));
            }
            if !claude {
                agents::acp::remember(&c.id, &c.session);
            }
            if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == c.id && a.ended.is_none()) {
                (a.status, a.ended) = (Status::Done, Some(SystemTime::now()));
            }
            match self.send_own(&c.id, agents::handoff::CLOSED, true) {
                Some(_) => resumed += 1,
                None => failed += 1,
            }
        }
        if !left.is_empty() {
            self.resuming = Some((left, since, [resumed, failed]));
        } else if resumed > 0 {
            let not = if failed > 0 { format!(", {failed} could not start again") } else { String::new() };
            (self.shell.notice_ok, self.shell.notice) = (failed == 0, Some(format!("Resumed {resumed} chat{}{not}", if resumed == 1 { "" } else { "s" })));
        }
    }

    fn asleep(&self, action: &Action) -> Option<String> {
        if self.demo || !cfg!(windows) {
            return None;
        }
        let folder = match action {
            Action::Launch(_) | Action::Ping(None, ..) => self.shell.config.folder.clone(),
            Action::Ping(Some(id), ..) => self.store.get(id).map(|a| a.folder.clone()),
            Action::Send(id, _) | Action::Work(id, ..) if !self.drivers.iter().any(|d| d.id == *id) => self.store.get(id).map(|a| a.folder.clone()),
            Action::Lead(folder, _) => Some(folder.clone()),
            _ => None,
        }?;
        remote::distro_of(&folder).filter(|d| self.woken.get(d).is_none_or(|t| t.elapsed() > WOKEN))
    }

    fn wake_for(&mut self, distro: String, action: Action) {
        if !self.waking.iter().any(|w| w.0 == distro) {
            let (tx, proxy, name) = (self.lines.0.clone(), self.proxy.clone(), distro.clone());
            std::thread::spawn(move || {
                let say = |kind: &str| {
                    let _ = tx.send((String::new(), Some(serde_json::json!({"type": kind, "distro": name}))));
                    let _ = proxy.send_event(UserEvent::Lines);
                };
                remote::wake(&name, || say("nova_waking"));
                say("nova_woke");
            });
        }
        self.waking.push((distro, action));
    }

    fn act(&mut self, action: Option<Action>) {
        let _step = stall::step("an action");
        let action = match action {
            Some(a) => match self.asleep(&a) {
                Some(distro) => return self.wake_for(distro, a),
                None => self.when_read(a),
            },
            None => None,
        };
        match action {
            Some(Action::Launch(prompt)) => self.launch(&prompt),
            Some(Action::Ping(from, picks, text)) => self.ping(from.as_deref(), picks, &text),
            Some(Action::Second(id)) => self.second(&id),
            Some(Action::Backup) => self.back_up(),
            Some(Action::Restore) => self.restore_backup(),
            Some(Action::Task(folder, prompt, act)) => self.task(folder, &prompt, act),
            Some(Action::Send(id, text)) => {
                let run = schedule::behind(&self.shell.config.schedules, &id, &text).cloned();
                if schedule::sent(&mut self.shell.config.schedules, &id, &text) {
                    self.shell.config.save();
                }
                if let Some(g) = self.shell.goals.get_mut(&id).filter(|_| run.is_none() && goal::command(&text).is_none()) {
                    g.answered();
                }
                if run.is_none() && self.learns() {
                    let first = self.store.get(&id).is_none_or(|a| !a.messages.iter().any(|m| !m.user));
                    lessons::asked(&self.shell.lessons, &id, &text, first);
                }
                self.send(&id, &text);
                if let Some(run) = run {
                    self.ran_by(&id, run);
                }
            }
            Some(Action::Work(id, text, act)) => self.work(&id, &text, act),
            Some(Action::Answer(id, allow, input)) => self.answer(&id, allow, input),
            Some(Action::Change(id, what, value)) => self.change(&id, what, &value),
            Some(Action::Tray(e)) => _ = self.tray_event(e),
            Some(Action::Leave(update)) => {
                self.leave_ok = true;
                platform::send(if update { TrayEvent::Update } else { TrayEvent::Quit });
            }
            Some(Action::Respond(id, response)) => self.respond(&id, response),
            Some(Action::Stop(id)) => {
                if let Some(a) = self.store.get(&id).filter(|a| a.busy()) {
                    let last = a.steps.back().map_or("its reply".into(), |s| format!("{} {}", s.tool, s.arg));
                    self.noticed(&id, "stopped", &format!("The user stopped the agent during: {last}"));
                }
                self.stop(&id);
            }
            Some(Action::Rewind(id, at, restore, resend)) => {
                let old = self.store.get(&id).and_then(|a| a.messages.iter().chain(&a.past).find(|m| m.id.as_deref() == Some(at.as_str()))).map(|m| m.text.chars().take(300).collect::<String>());
                if let Some((old, new)) = old.zip(resend.as_ref()) {
                    self.noticed(&id, "rewind", &format!("The user went back to before this message{}: {old}\nand sent this instead: {new}", if restore { " and restored the files" } else { "" }));
                    self.learn(&id);
                }
                self.rewind(&id, &at, restore, resend, None);
            }
            Some(Action::Undone(id, turns, paths, back)) => {
                if !back && !paths.is_empty() {
                    let names: Vec<_> = paths.iter().take(8).map(|p| p.to_string_lossy()).collect();
                    self.noticed(&id, "undone", &format!("The user undid the agent's changes to {}", names.join(", ")));
                }
                self.store.undo_turn(&id, &turns, &paths, back);
            }
            Some(Action::Export(id, title)) => {
                let (tx, home, roots, proxy) = (self.exported.0.clone(), std::env::home_dir().unwrap_or_default(), self.shell.roots.clone(), self.proxy.clone());
                std::thread::spawn(move || {
                    _ = tx.send(agents::export::save(&home, &roots, &id, &title));
                    _ = proxy.send_event(UserEvent::Lines);
                });
            }
            Some(Action::Clip(id, title)) => {
                let (tx, home, roots, proxy) = (self.lines.0.clone(), std::env::home_dir().unwrap_or_default(), self.shell.roots.clone(), self.proxy.clone());
                if self.filming {
                    (self.shell.notice_ok, self.shell.notice) = (false, Some("A replay is being made already: wait until it is saved".into()));
                    return;
                }
                self.filming = true;
                (self.shell.notice_ok, self.shell.notice) = (true, Some("Making the replay: it is saved to Downloads in a minute or less".into()));
                std::thread::spawn(move || {
                    let said = match std::panic::catch_unwind(|| clip::save(&home, &roots, &id, &title)).unwrap_or_else(|_| Err("the graphics driver did not draw it".into())) {
                        Ok(path) => serde_json::json!({"type": "nova_clip", "saved": path}),
                        Err(e) => serde_json::json!({"type": "nova_clip", "error": e}),
                    };
                    _ = tx.send((String::new(), Some(said)));
                    _ = proxy.send_event(UserEvent::Lines);
                });
            }
            Some(Action::Remote(id)) => self.remote(&id),
            Some(Action::Chrome(id)) => self.browser(&id),
            Some(Action::Teleport(id)) => self.teleport(&id),
            Some(Action::Handoff(id, to)) => self.handoff(&id, to),
            Some(Action::Provider(id)) => self.provider(id),
            Some(Action::SignIn(id, login)) => self.sign_in(id, login),
            Some(Action::UseLogin(id, name)) => self.use_login(id, name),
            Some(Action::Slash(agent, name, args)) => self.slash(agent, &name, &args),
            Some(Action::ContextUse(id)) => self.ask_context(id),
            Some(Action::TaskOutput(agent, task)) => self.ask_task(agent, "task_output", task),
            Some(Action::StopTask(agent, task)) => self.ask_task(agent, "stop_task", task),
            Some(Action::RemoveWorktree(id, root, folder)) => {
                if self.drivers.iter().any(|d| d.id == root_of(&self.store, &id)) {
                    (self.shell.notice_ok, self.shell.notice) = (false, Some("Could not remove the worktree: stop the agent first".into()));
                } else if !self.removing.contains(&folder) {
                    self.removing.push(folder.clone());
                    (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("Removing the worktree {}…", privacy::place(&folder))));
                    let (tx, proxy) = (self.removed.0.clone(), self.proxy.clone());
                    std::thread::spawn(move || {
                        let done = agents::git::remove_worktree(&root, &folder);
                        _ = tx.send((folder, done));
                        _ = proxy.send_event(UserEvent::Lines);
                    });
                }
            }
            Some(Action::Rename(id, name)) => self.rename(&id, &name),
            Some(Action::Import(old)) => {
                agents::import::load(&mut self.store, &old);
                self.open_chat(old.id, Instant::now(), None);
            }
            Some(Action::ImportSome(olds)) => {
                for old in olds {
                    match old.provider {
                        "claude" => self.watchers.iter_mut().for_each(|w| w.want_at(&mut self.store, &old.id, &old.path)),
                        _ => {
                            agents::import::load(&mut self.store, &old);
                            self.store.touch(&old.id);
                        }
                    }
                }
            }
            Some(Action::Delete(ids)) => self.delete(ids),
            Some(Action::Hidden) => self.hide_archived(),
            Some(Action::ChooseFolder) => self.choose_folder(),
            Some(Action::AddDir) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    let c = &mut self.shell.config;
                    if !c.add_dirs.contains(&dir) {
                        c.add_dirs.push(dir);
                        c.save();
                    }
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::AddRemoteFolder) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    let c = &mut self.shell.config;
                    if !c.remote_folders.contains(&dir) {
                        c.remote_folders.push(dir);
                        c.save();
                    }
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::AddProject) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    self.shell.add_project(dir);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::ProjectFolder(folder)) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    self.shell.add_project_folder(&folder, dir);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::NotesFolder(project)) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    self.shell.choose_notes(project.as_deref(), dir);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::NotesNever) => {
                let from = self.shell.config.notes_places().into_iter().next().map(|p| p.root).unwrap_or_default();
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).set_directory(from).pick_folder()) {
                    self.shell.never_notes(dir);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::Coordinate(folder)) => self.coordinate(&folder),
            Some(Action::Lead(folder, prompt)) => self.lead(&folder, &prompt),
            Some(Action::Promote(id)) => self.promote(&id),
            Some(Action::Pause(folder)) => self.pause(&folder),
            Some(Action::Resolve(id, on)) => self.resolve(&id, on),
            Some(Action::ProjectParent) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("New projects are made in {}", privacy::place(&dir))));
                    self.shell.config.projects_parent = Some(dir);
                    self.shell.config.save();
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::PinFile(folder)) => {
                if let Some(file) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).set_directory(&folder).pick_file()) {
                    self.shell.pin_file(&folder, file);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::Minimize) => self.window.set_minimized(true),
            Some(Action::Maximize) => self.window.set_maximized(!self.window.is_maximized()),
            Some(Action::Close) => self.hide(),
            Some(Action::Dirs(id, dirs)) => self.set_dirs(&id, dirs),
            Some(Action::Open(id)) => self.open_chat(id, Instant::now(), None),
            Some(Action::Interrupted(resume)) => {
                self.shell.resume_offer = None;
                let chats = std::mem::take(&mut self.interrupted);
                crash::record(if resume { &chats } else { &self.running });
                if resume {
                    self.resuming = Some((chats, Instant::now(), [0; 2]));
                    self.resume_interrupted();
                }
            }
            Some(Action::Older(id, n)) => self.store.older(&id, n),
            Some(Action::Trim(id)) => self.store.trim(&id),
            Some(Action::Unmode(id)) => self.unmode(&id),
            Some(Action::Goal(id, what)) => self.goal(&id, what),
            None => {}
        }
    }

    fn delete(&mut self, ids: Vec<String>) {
        let jobs: Vec<(String, Result<bool, &'static str>, Option<Option<agents::chats::Chat>>)> = ids
            .into_iter()
            .map(|id| {
                let busy = self.store.get(&id).is_some_and(|a| a.busy());
                let how = if self.store.get(&id).is_some_and(|a| a.cloud.is_some()) { Ok(true) } else if busy { Err("Stop the session before deleting it") } else { Ok(false) };
                if how == Ok(false) {
                    self.drivers.retain(|d| d.id != id);
                    self.persisting.remove(&id);
                }
                let far = self.store.get(&id).filter(|a| !self.demo && a.cloud.is_none() && agents::acp::provider(&a.model).is_some()).map(|a| agents::chats::live(a).or_else(|| agents::chats::get(&a.id)));
                let far = if self.shell.unborn.contains_key(&id) { Some(None) } else { far };
                (id, how, far)
            })
            .collect();
        let going: Vec<String> = jobs.iter().filter(|j| j.1.is_ok()).map(|j| j.0.clone()).collect();
        self.drop_resumes(&going);
        self.later.retain(|l| !going.contains(&l.0));
        self.promoting.retain(|id| !going.contains(id));
        let (tx, proxy, roots) = (self.lines.0.clone(), self.proxy.clone(), self.shell.roots.clone());
        std::thread::spawn(move || {
            let done: Vec<serde_json::Value> = jobs
                .into_iter()
                .map(|(id, how, far)| {
                    let removed = match how {
                        Ok(true) => Ok(()),
                        Ok(false) if far.is_some() => far.flatten().map_or(Ok(()), |c| agents::chats::forget(&c)),
                        Ok(false) => recycle_session(&roots, &id),
                        Err(e) => Err(e),
                    };
                    serde_json::json!({"id": id, "cloud": how == Ok(true), "error": removed.err()})
                })
                .collect();
            let _ = tx.send((String::new(), Some(serde_json::json!({"type": "nova_deleted", "done": done}))));
            let _ = proxy.send_event(UserEvent::Lines);
        });
    }

    fn hide_archived(&mut self) {
        scene::live::set_hidden(self.shell.hidden_sessions());
        self.scene.sync(&self.store);
    }

    fn discover(&self, p: &'static agents::acp::Provider, login: Option<String>) {
        let (tx, proxy) = (self.lines.0.clone(), self.proxy.clone());
        let key = accounts::join(p.id, login.as_deref());
        std::thread::spawn(move || {
            let env = accounts::env(login.as_deref());
            let _ = tx.send((String::new(), Some(serde_json::json!({"type": "nova_models", "models": agents::acp::models(p, env), "whole": true, "login": key}))));
            let _ = proxy.send_event(UserEvent::Lines);
        });
    }

    fn provider(&mut self, id: &str) {
        let Some(p) = agents::acp::PROVIDERS.iter().find(|p| p.id == id) else { return };
        if agents::acp::find(p.cmd).is_none() {
            let started = if p.install.starts_with("http") { platform::open(p.install) } else { platform::console(p.install, p.install.starts_with("irm "), &[]) };
            (self.shell.notice_ok, self.shell.notice) = match started {
                Ok(_) => {
                    setup::note(&self.shell.cli_jobs, p.id, if p.install.starts_with("http") { "Opened its download page in your browser; click Check again once it is installed".into() } else { "Opened its installer in a console window; click Check again once it finishes".into() });
                    (true, Some(format!("Getting {}: turn it on here once it is installed", p.name)))
                }
                Err(e) => (false, Some(format!("Could not start the download: {e}"))),
            };
            return;
        }
        let c = &mut self.shell.config;
        match c.providers.iter().position(|x| x == id) {
            Some(k) => {
                c.providers.remove(k);
                if agents::acp::provider(&c.model).is_some_and(|m| m.0.id == id) {
                    c.model = Config::default().model;
                }
            }
            None => c.providers.push(id.into()),
        }
        c.save();
        let on = c.providers.iter().any(|x| x == id);
        self.apply_settings();
        if on {
            self.discover(p, self.shell.config.login_of(p.id).map(String::from));
        }
    }

    fn use_login(&mut self, id: &str, name: Option<String>) {
        self.shell.use_login(id, name);
        if let Some(p) = agents::acp::PROVIDERS.iter().find(|p| p.id == id && !self.demo && self.shell.config.providers.iter().any(|x| x == p.id)) {
            self.discover(p, self.shell.config.login_of(p.id).map(String::from));
        }
    }

    fn settle_logins(&mut self) {
        let _step = stall::step("logins");
        if let Some(said) = self.shell.settle_logins() {
            _ = self.notify(toast::note(toast::Kind::Asked, "Login not found", &said));
        }
    }

    fn sign_in(&mut self, id: &str, login: Option<String>) {
        if self.demo {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some("The demo opens no sign-in".into()));
        }
        let Some(p) = agents::acp::PROVIDERS.iter().find(|p| p.id == id) else { return };
        let line = std::iter::once(p.cmd).chain(p.login.iter().copied()).collect::<Vec<_>>().join(" ");
        (self.shell.notice_ok, self.shell.notice) = match platform::console(&line, false, &accounts::env(login.as_deref())) {
            Ok(_) => (true, Some(format!("Sign in to {} in the console window that opened", login.as_deref().unwrap_or(p.name)))),
            Err(e) => (false, Some(format!("Could not open the sign-in: {e}"))),
        };
    }

    fn remote(&mut self, id: &str) {
        let Some(a) = self.store.get(id) else { return };
        let (on, title) = (a.remote.is_none(), a.title.clone());
        match self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.remote(on, &title)) {
            Some(Ok(request)) => {
                self.remote_chosen.insert(id.into(), on);
                self.asked.insert((id.into(), request), (id.into(), "remote".into(), String::new()));
            }
            Some(Err(e)) => (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not ask the agent: {e}"))),
            None => {}
        }
    }

    fn remote_by_default(&mut self, from: &str, id: &str) {
        if let Some(on) = self.remote_chosen.get(from).copied() {
            self.remote_chosen.insert(id.into(), on);
        }
        let Some(a) = self.store.get(id).filter(|a| !self.demo && local::claude(&a.model)) else { return };
        let title = a.title.clone();
        if !self.remote_chosen.get(id).copied().unwrap_or_else(|| self.shell.config.remote_in(&a.folder)) {
            return;
        }
        if let Some(Ok(request)) = self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.remote(true, &title)) {
            self.asked.insert((id.into(), request), (id.into(), "remote_default".into(), String::new()));
        }
    }

    fn no_remote(&mut self, why: &str) {
        if self.remote_failed.as_deref() != Some(why) {
            (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("New chats start without Remote control: {why}")));
            self.remote_failed = Some(why.into());
        }
    }

    fn cloud(&mut self, folder: PathBuf, prompt: &str) {
        let said = match prompt {
            "" => (false, "Type the task after /cloud".to_string()),
            _ if remote::split(&folder).is_some() => (false, "Cloud sessions start from a folder on this computer".into()),
            _ if self.demo => {
                let url = format!("https://claude.ai/code/session_01DEMO{}", self.store.agents.len());
                self.add_cloud(folder, prompt, &url, "");
                (true, "The demo starts no cloud session: this one is pretend".into())
            }
            _ => {
                let (tx, proxy, env, prompt) = (self.lines.0.clone(), self.proxy.clone(), self.shell.config.agent_env(), prompt.to_string());
                std::thread::spawn(move || {
                    let line = match agents::cloud::start(&folder, &prompt, &env) {
                        Ok((url, title)) => serde_json::json!({"type": "nova_cloud", "folder": folder, "prompt": prompt, "url": url, "title": title}),
                        Err(e) => serde_json::json!({"type": "nova_cloud", "error": e}),
                    };
                    let _ = tx.send((String::new(), Some(line)));
                    let _ = proxy.send_event(UserEvent::Lines);
                });
                (true, "Starting a cloud session…".into())
            }
        };
        (self.shell.notice_ok, self.shell.notice) = (said.0, Some(said.1));
    }

    fn add_cloud(&mut self, folder: PathBuf, prompt: &str, url: &str, title: &str) {
        let id = agents::cloud::id(url).unwrap_or(url).to_string();
        let title = if title.is_empty() { agents::named(prompt) } else { title.to_string() };
        let text = format!("**Running in the cloud:** [{url}]({url})\n\nTeleport it from ⋯ ({}) to carry on in a chat here.", self.shell.config.key("teleport"));
        self.store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder, model: String::new(), mode: String::new() });
        self.store.apply(&id, AgentEvent::Title(title));
        self.store.apply(&id, AgentEvent::Cloud(Some(url.into())));
        self.store.apply(&id, AgentEvent::Text(Message { user: true, text: prompt.into(), ..Default::default() }));
        self.store.apply(&id, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
        self.scene.sync(&self.store);
    }

    fn teleport(&mut self, from: &str) {
        let Some((folder, url)) = self.store.get(from).and_then(|a| Some((a.folder.clone(), a.cloud.clone()?))) else { return };
        if self.demo {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some("The demo teleports nothing".into()));
        }
        let c = Config { folder: Some(folder.clone()), ..self.shell.config.clone() };
        let model = Some(c.model_for(&c.model)).filter(|_| local::claude(&c.model));
        let mut args = c.launch_args(None);
        args.extend(["--teleport".to_string(), agents::cloud::id(&url).unwrap_or_default().to_string()]);
        let token = self.call_args(&folder, None, &mut args, c.ultracode.then_some(c.model.as_str()));
        let effort = c.modes().effort(&c.model, &c.effort);
        let launch = Launch { folder, model: model.clone(), effort: Some(effort.clone()), mode: Some(c.mode.clone()), resume: None, fork: false, args, env: c.agent_env(), modes: c.modes(), standards: c.rules(), login: agents::handoff::join(accounts::CLAUDE, c.account.as_deref()) };
        let Some((id, _)) = self.start(&launch, "", token.as_ref()) else { return };
        self.took_calls(&id, None, token);
        self.store.fork(from, &id);
        self.watch_over(&id, &launch);
        let text = format!("**Teleporting** [{url}]({url}) into this chat: its conversation comes along; send a message to carry on.");
        for event in [AgentEvent::Cloud(None), AgentEvent::Model(model.unwrap_or_default()), AgentEvent::Mode(c.mode), AgentEvent::Effort(effort), AgentEvent::Text(Message { user: false, text, ..Default::default() })] {
            self.store.apply(&id, event);
        }
        self.remote_by_default(from, &id);
        self.scene.sync(&self.store);
        self.shell.open_aimed(&mut self.ui, id);
    }

    fn handoff(&mut self, id: &str, to: Option<agents::handoff::Dest>) {
        if self.demo || self.shell.config.paused(id) {
            self.shell.handoff = None;
            let said = if self.demo { "The demo hands off nothing" } else { "This project is paused: resume it on its Projects card first" };
            return (self.shell.notice_ok, self.shell.notice) = (self.demo, Some(said.into()));
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if !self.store.get(id).is_some_and(|a| self.shell.can_answer(&self.store, a, now)) {
            self.shell.handoff = None;
            if let Some(new) = self.carry(id, agents::handoff::CARRY_ON, to.clone(), "") {
                self.took_over(id, &new);
                self.shell.open_aimed(&mut self.ui, new);
            }
            return;
        }
        self.shell.handoffs.to = to;
        if self.drivers.iter().any(|d| d.id == id) {
            _ = self.send_own(id, agents::handoff::PROMPT, false);
        }
        if !self.store.get(id).is_some_and(|a| a.busy()) {
            self.shell.handoff = None;
        }
    }

    fn watch_over(&mut self, id: &str, launch: &Launch) {
        self.shell.keep_mode(id, launch.modes.id());
        self.shell.keep_login(&mut self.store, id, &launch.login);
        let (provider, login) = accounts::split(&launch.login);
        if let Some(p) = agents::acp::PROVIDERS.iter().find(|p| p.id == provider && login.is_some() && !self.demo && !self.shell.knows_login(&launch.login)) {
            self.shell.learn_login(&launch.login, &[], true);
            self.discover(p, login.map(String::from));
        }
        let model = launch.model.as_deref().unwrap_or_default();
        let cap = match agents::compact::asked(&launch.args) {
            _ if !local::claude(model) => 0,
            Some(on) => if on { config::COMPACT_AT } else { 0 },
            None => agents::compact::of(model, Some(&launch.folder), &launch.env).at,
        };
        self.store.apply(id, AgentEvent::ContextCap(cap));
        if launch.modes.own(launch.model.as_deref().unwrap_or_default()).persistent {
            self.persisting.insert(id.into(), modes::Watch::new());
        }
    }

    fn persist(&mut self, id: &str, result: &Value) {
        if self.shell.goals.get(id).is_some_and(goal::Goal::working) {
            return;
        }
        let Some(a) = self.store.get(id) else { return };
        let held = a.limited_until.is_some_and(|u| u > context::now()) || self.shell.config.paused(id) || self.shell.has_queued(id);
        let Some(w) = self.persisting.get_mut(id) else { return };
        match w.turn_end(result, !a.tasks.is_empty()) {
            modes::Next::Send(text) if !held => _ = self.deliver_text(id, text),
            modes::Next::Stop(why) => self.store.apply(id, AgentEvent::Text(Message { user: false, text: format!("**Persistent mode stopped:** {why}. Send a message to carry on."), ..Default::default() })),
            _ => {}
        }
    }

    fn halt_goal(&mut self, id: &str, why: &str) {
        if let Some(g) = self.shell.goals.get_mut(id).filter(|g| g.working()) {
            g.halt(why);
            self.shell.save_goal(id);
        }
    }

    fn goal(&mut self, id: &str, what: goal::Do) {
        if matches!(what, goal::Do::Pause | goal::Do::Resume) && !self.shell.goals.get_mut(id).is_some_and(goal::Goal::press) {
            return;
        }
        match what {
            goal::Do::Edit => return,
            goal::Do::Pause => return self.halt_goal(id, "you paused it"),
            goal::Do::Clear => _ = self.shell.goals.remove(id),
            goal::Do::Resume => {
                let Some(g) = self.shell.goals.get_mut(id) else { return };
                g.resume();
                self.push_goal(id);
            }
        }
        self.shell.save_goal(id);
    }

    fn set_goal(&mut self, id: &str, text: &str) {
        let live = self.demo || self.drivers.iter().any(|d| d.id == id);
        let why = match self.store.get(id) {
            None => return,
            Some(a) if make::is(&a.model) => Some(NO_GOAL),
            Some(a) if a.cloud.is_some() => Some("This is a cloud session: teleport it first to set a goal here"),
            Some(a) if !live && a.busy() => Some("Another program is running this session: set the goal when it is idle"),
            _ => None,
        };
        if let Some(why) = why.or_else(|| goal::long(text).then_some(goal::LONG)) {
            self.shell.set_draft(&mut self.ui, id.into(), &format!("/goal {text}"));
            return (self.shell.notice_ok, self.shell.notice) = (false, Some(why.into()));
        }
        let g = self.shell.goals.entry(id.into()).or_insert_with(|| goal::Goal::new(text));
        g.edit(text);
        g.typed = true;
        self.push_goal(id);
        self.shell.save_goal(id);
    }

    fn push_goal(&mut self, id: &str) {
        let busy = self.store.get(id).is_some_and(Agent::busy);
        if self.shell.config.paused(id) {
            return self.halt_goal(id, "its project is paused");
        }
        if let Some(g) = self.shell.goals.get_mut(id).filter(|_| !busy) {
            g.push();
            self.advance();
        }
    }

    fn advance(&mut self) {
        let _step = stall::step("goals");
        let due: Vec<String> = self.shell.goals.iter().filter(|(id, g)| g.is_due() && !unread_report(&self.calling, id)).map(|(id, _)| id.clone()).collect();
        for id in due {
            if !self.drivers.iter().any(|d| d.id == id) && !self.ready(&id) {
                continue;
            }
            let Some(a) = self.store.get(&id) else { continue };
            let limit = goal::Limit::of(a.limited_until, a.status == Status::Error, self.resets.iter().any(|r| r.0 == id), context::now());
            let mine = |x: &&Agent| x.id == id || root_of(&self.store, &x.id) == id;
            let helps = |t: &agents::Task| t.kind.contains("agent") || t.kind.contains("workflow");
            let seen = goal::Seen {
                busy: a.busy() || self.restarts.contains(&id) || self.shell.handoff.as_deref() == Some(id.as_str()),
                asks: self.store.agents.iter().filter(mine).any(|x| x.pending_permission.is_some()),
                agents: a.tasks.iter().any(helps),
                shells: !a.tasks.is_empty() || self.store.agents.iter().filter(mine).any(|x| x.id != id && x.busy()),
                queued: self.shell.has_queued(&id),
                held: self.shell.config.paused(&id),
                failed: a.status == Status::Error,
                limited: limit.is_some(),
                resets: limit == Some(goal::Limit::Resets) && (self.shell.config.continue_on_reset || self.persisting.contains_key(&id)),
            };
            let reply = a.messages.iter().rev().take_while(|m| !m.user).find(|m| !m.thinking && !m.note && !m.text.trim().is_empty()).map(|m| m.text.clone()).unwrap_or_default();
            let next = match self.shell.goals.get_mut(&id) {
                Some(g) => g.next(seen, &reply),
                None => continue,
            };
            match next {
                goal::Next::Wait => {}
                goal::Next::Rest => self.shell.save_goal(&id),
                goal::Next::Send(text) => self.send_goal(&id, &text),
            }
        }
    }

    fn send_goal(&mut self, id: &str, text: &str) {
        let at = self.store.get(id).map(|a| a.past.len() + a.messages.len());
        let n = self.drivers.len();
        match self.shell.goals.get_mut(id).is_some_and(|g| std::mem::take(&mut g.typed)) {
            true => _ = self.pass(id, text),
            false => _ = self.send_own(id, text, false),
        }
        let to = match self.shell.goals.contains_key(id) {
            true => id.to_string(),
            false => self.drivers.get(n).map(|d| d.id.clone()).unwrap_or_default(),
        };
        if self.store.get(&to).is_some_and(Agent::busy) {
            if let Some(g) = self.shell.goals.get_mut(&to) {
                g.sent(at);
            }
        } else {
            self.halt_goal(&to, "the agent could not be reached");
        }
        self.shell.save_goal(&to);
    }

    fn await_reset(&mut self, id: &str) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.resets.retain(|r| r.0 != id);
        let until = self.store.get(id).filter(|a| a.parent.is_none()).and_then(|a| a.limited_until).filter(|u| *u > now && *u != u64::MAX);
        self.resets.extend(until.map(|u| (id.to_string(), u)));
    }

    fn continue_reset(&mut self) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let Some(k) = self.resets.iter().position(|r| agents::handoff::reset(r.1, now) && !self.shell.config.paused(&r.0)) else { return };
        let (id, until) = self.resets.remove(k);
        let waits = self.store.get(&id).is_some_and(|a| a.limited_until == Some(until) && !a.busy() && a.pending_permission.is_none());
        if (self.shell.config.continue_on_reset || self.persisting.contains_key(&id)) && waits && (self.demo || self.drivers.iter().any(|d| d.id == id)) {
            _ = self.send_own(&id, agents::handoff::RESET, true);
            _ = self.notify(toast::note(toast::Kind::Limit, "Usage limit reset", "A chat that stopped on its usage limit is carrying on"));
        }
    }

    fn took_over(&mut self, from: &str, new: &str) {
        self.resets.retain(|r| r.0 != from);
        self.limit_seen(from);
        let now = context::now();
        let Some(a) = self.store.get(from) else { return };
        let own = self.shell.own_key(&self.store, a);
        let tried = self.shell.handoffs.tried(from, a.limited_until.filter(|u| *u > now).map(|u| (own.as_str(), u)), now);
        self.shell.handoffs.started(new, tried);
    }

    fn limit_seen(&mut self, id: &str) -> bool {
        self.store.get(id).and_then(|a| a.limited_until).is_some_and(|until| self.shell.handoffs.first(id, until))
    }

    fn on_limit(&mut self, id: &str) {
        let limited = self.store.get(id).is_some_and(|a| a.parent.is_none() && a.limited_until.is_some_and(|u| u > context::now()));
        if self.demo {
            self.move_on(id);
        } else if limited && (self.shell.config.switch_login || self.shell.config.switch_on_limit) {
            let (tx, proxy, id) = (self.lines.0.clone(), self.proxy.clone(), id.to_string());
            self.shell.look_at_logins(move || {
                let _ = tx.send((id, Some(serde_json::json!({"type": "nova_logins"}))));
                let _ = proxy.send_event(UserEvent::Lines);
            });
        }
    }

    fn move_on(&mut self, id: &str) {
        let now = context::now();
        let Some(a) = self.store.get(id).filter(|a| a.parent.is_none() && !a.busy() && a.pending_permission.is_none()).cloned() else { return };
        let Some(until) = a.limited_until.filter(|u| *u > now) else { return };
        let (logins, providers) = (self.shell.config.switch_login, self.shell.config.switch_on_limit);
        if !(logins || providers) || !self.limit_seen(id) {
            return;
        }
        let own = self.shell.own_key(&self.store, &a);
        let why = agents::handoff::stopped(&own, until);
        let said = match self.shell.moves_to(&self.store, &a, now) {
            None if !providers && !self.shell.has_spare(&own) => return,
            None => format!("{why} and no other {} has usage left, so this chat waits for the limit to reset", if providers { "provider".into() } else { format!("{} login", ui::bar::provider_name(accounts::split(&own).0)) }),
            Some((key, _)) if self.demo => format!("{why}: outside the demo this chat would continue on {}", agents::handoff::login_label(&key)),
            Some((key, to)) => {
                let Some(new) = self.carry(id, agents::handoff::CARRY_ON, Some(to), "") else { return };
                self.took_over(id, &new);
                let on = agents::handoff::login_label(&key);
                for chat in [id, new.as_str()] {
                    self.store.apply(chat, AgentEvent::Text(Message { user: false, text: format!("{}{on}:** {why}.", agents::handoff::MOVED), ..Default::default() }));
                }
                format!("{why}, so this chat carries on in a new chat on {on}")
            }
        };
        (self.shell.notice_ok, self.shell.notice) = (false, Some(said.clone()));
        _ = self.notify(toast::note(toast::Kind::Limit, "Usage limit reached", &said));
    }

    fn handoff_config(&self, a: &agents::Agent, to: Option<agents::handoff::Dest>) -> Config {
        let mut c = self.config_of(&a.id);
        let given = |s: &str, or: &str| if s.is_empty() { or.to_string() } else { s.to_string() };
        let model = to.as_ref().map_or_else(|| given(&a.model, &c.model), |d| d.model.clone());
        if let Some(name) = to.and_then(|d| d.account) {
            c.use_login(agents::acp::provider(&model).map_or(accounts::CLAUDE, |p| p.0.id), Some(&name));
        }
        Config { folder: Some(config::carried_to(&a.folder, &a.home)), worktree: false, model, effort: a.effort.clone().unwrap_or_else(|| c.effort.clone()), mode: given(&a.mode, &c.mode), chrome: a.chrome.unwrap_or(c.chrome), role: self.shell.role_of(&a.id).into(), ..c }
    }

    fn finish_handoff(&mut self, id: &str, line: &Value) {
        self.shell.handoff = None;
        let to = self.shell.handoffs.to.take();
        let Some(a) = self.store.get(id) else { return };
        let (title, c) = (a.title.clone(), a.clone());
        let said = c.messages.iter().rev().take_while(|m| !m.user).find(|m| !m.thinking).map(|m| m.text.as_str());
        match agents::handoff::continuation(&title, line, said) {
            Ok(text) => {
                let config = self.handoff_config(&c, to.clone());
                let called = self.store.called.contains_key(id);
                let tools = self.rejoin(id, called) || !called;
                let new = self.launch_as(config, &text, tools);
                self.joining = None;
                let Some(new) = new else { return };
                if let Some(s) = self.starts.get_mut(&new) {
                    s.sent.clear();
                }
                self.relink(id, &new);
                self.move_goal(id, &new);
                self.took_over(id, &new);
                self.store.apply(&new, AgentEvent::Title(agents::handoff::titled(&title)));
                self.scene.sync(&self.store);
                self.shell.open_aimed(&mut self.ui, new);
            }
            Err(e) => (self.shell.notice_ok, self.shell.notice) = (false, Some(e)),
        }
    }

    fn ask_context(&mut self, id: String) {
        let Some(a) = self.store.get(&id) else { return };
        let other = agents::acp::provider(&a.model).map(|p| p.0.name);
        let known = match self.drivers.iter_mut().find(|d| d.id == id) {
            _ if self.shell.repos.demo.is_some() => agents::slash::context_use(&agents::demo::context_use(a)),
            _ if other.is_some() => Err(format!("{} reports only the total.", other.unwrap_or_default())),
            _ if a.parent.is_some() => Err("Subagents report only the total.".into()),
            None => Err("This chat is not running, so only the total is known. Send a message to resume it.".into()),
            Some(d) => match d.ask(serde_json::json!({"subtype": "get_context_usage"})) {
                Ok(request) => {
                    self.asked.insert((id.clone(), request), (id, "context_use".into(), String::new()));
                    return;
                }
                Err(e) => Err(format!("Could not ask the agent: {e}")),
            },
        };
        self.shell.context_use.insert(id, known);
    }

    fn ask_task(&mut self, agent: String, name: &str, task: String) {
        let root = root_of(&self.store, &agent).to_string();
        let request = serde_json::json!({"subtype": if name == "stop_task" { "stop_task" } else { "get_task_output" }, "task_id": task});
        if let Some(Ok(id)) = self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.ask(request)) {
            self.asked.insert((root, id), (agent, name.into(), task));
        }
    }

    fn slash(&mut self, agent: Option<String>, name: &str, args: &str) {
        let a = agent.as_deref().and_then(|id| self.store.get(id));
        let folder = a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone()).unwrap_or_else(|| config::scratch_dir().unwrap_or_default());
        let notice = |s: &mut Shell, ok: bool, text: String| (s.notice_ok, s.notice) = (ok, Some(text));
        match name {
            "config" => self.shell.toggle_settings(&mut self.ui),
            "schedule" if args.is_empty() => self.shell.toggle_schedules(&mut self.ui),
            "schedule" => match schedule::parse(schedule::target(args).1).filter(|(_, prompt)| !prompt.is_empty()) {
                Some((when, prompt)) => {
                    let here = schedule::target(args).0;
                    let root = agent.as_deref().map(|id| root_of(&self.store, id).to_string()).filter(|_| here != Some(false));
                    if here == Some(true) && root.is_none() {
                        return notice(&mut self.shell, false, "Open the chat to continue first, then use /schedule here".into());
                    }
                    if let Some((id, why)) = root.as_ref().and_then(|id| Some((id, self.stuck(id)?))) {
                        self.shell.set_draft(&mut self.ui, id.clone(), &format!("/schedule {args}"));
                        return notice(&mut self.shell, false, format!("{why}. Use /schedule new to start a new chat each time"));
                    }
                    let title = root.as_ref().and_then(|id| self.store.get(id)).map(ui::bar::source_card::title).unwrap_or_default();
                    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    let (next, folder) = (when.after(now, now, platform::utc_offset()), a.map(|a| a.folder.clone()));
                    let c = &mut self.shell.config;
                    c.schedules.push(schedule::Schedule { when, prompt: prompt.into(), folder: folder.or_else(|| c.folder.clone()), model: c.model.clone(), effort: c.effort.clone(), mode: c.mode.clone(), next, chat: root.clone(), title, failed: None, waiting: None, queued: false, stall: None });
                    c.save();
                    notice(&mut self.shell, true, format!("Scheduled {} in {}: {}", when.label(), if root.is_some() { "this chat" } else { "a new chat each time" }, ui::inspect::short(prompt, 48)));
                }
                None => notice(&mut self.shell, false, "Use /schedule every 30m PROMPT or /schedule daily 09:00 PROMPT, with here or new before the time to pick the chat".into()),
            },
            "cloud" => self.cloud(folder, args),
            "clear" => {
                self.shell.config.set_folder(Some(a.map_or(folder, |a| config::carried_to(&a.folder, &a.home))));
                self.shell.config.save();
                self.shell.open_prompt(&mut self.ui, "");
            }
            "add-dir" if a.is_some() => {
                let id = root_of(&self.store, agent.as_deref().unwrap_or_default()).to_string();
                let Some((folder, model)) = self.store.get(&id).map(|a| (a.folder.clone(), a.model.clone())) else { return };
                if agents::acp::provider(&model).is_some() {
                    return notice(&mut self.shell, false, "Only Claude chats take extra folders".into());
                }
                if remote::split(&folder).is_some() {
                    return self.find_dir(Some(id), folder, args);
                }
                let picked = match args {
                    "" => stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).set_directory(&folder).pick_folder()).ok_or_else(String::new),
                    _ => agents::dirs::resolve(args, &folder, &std::env::home_dir().unwrap_or_default()),
                };
                (self.ui.input.down, self.dragging) = (false, false);
                match picked {
                    Ok(dir) => self.add_dir(Some(&id), dir),
                    Err(e) if e.is_empty() => {}
                    Err(e) => notice(&mut self.shell, false, e),
                }
            }
            "add-dir" if remote::split(&folder).is_some() => self.find_dir(None, folder, args),
            "add-dir" if args.is_empty() => self.act(Some(Action::AddDir)),
            "add-dir" => {
                let dir = PathBuf::from(args.trim_matches('"'));
                if !dir.is_dir() {
                    return notice(&mut self.shell, false, format!("{} is not a folder", privacy::place(&dir)));
                }
                self.add_dir(None, dir);
            }
            "goal" => {
                let Some(id) = agent.map(|id| root_of(&self.store, &id).to_string()) else { return notice(&mut self.shell, false, goal::HOW.into()) };
                match args.trim() {
                    goal::CLEAR if self.shell.goals.contains_key(&id) => self.goal(&id, goal::Do::Clear),
                    goal::CLEAR => notice(&mut self.shell, false, "This chat has no goal".into()),
                    "" => notice(&mut self.shell, false, goal::HOW.into()),
                    text => self.set_goal(&id, text),
                }
            }
            "rename" => match agent {
                Some(id) => self.rename(&id, args),
                None => notice(&mut self.shell, false, "Open a chat to rename it".into()),
            },
            "memory" => self.shell.open_memory(&mut self.ui, a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone()), a.is_some(), true),
            "plugin" => self.shell.toggle_skills(&mut self.ui, a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone()), true),
            "agents" | "output-style" => {
                let folder = a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone());
                self.shell.open_claude(&mut self.ui, folder, false);
            }
            "mcp" if args.starts_with("login") => {
                let server = args["login".len()..].trim();
                if !agents::settings::mcp_name(server) {
                    return notice(&mut self.shell, false, "Name the server: /mcp login NAME".into());
                }
                self.shell.mcp_login(server, Some(folder));
            }
            "export" => match a {
                Some(a) => self.act(Some(Action::Export(a.id.clone(), a.title.clone()))),
                None => notice(&mut self.shell, false, "Open a chat to export it".into()),
            },
            "login" => {
                self.shell.open_setup(&mut self.ui);
                self.shell.setup_job(setup::Job::SignIn);
            }
            "stats" => self.shell.open_history(&mut self.ui),
            "insights" => {
                self.shell.open_history(&mut self.ui);
                self.shell.insights(Some(folder));
            }
            "doctor" => {
                let folder = a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone());
                self.shell.open_doctor(&mut self.ui, folder);
            }
            "logout" => self.shell.sign_out(&mut self.ui),
            "release-notes" => self.shell.open_notes(&mut self.ui),
            "feedback" => self.shell.feedback(&mut self.ui, args),
            "bug" => self.shell.report(&mut self.ui, args),
            "issue" => {
                let folder = a.map(|a| a.folder.clone());
                self.shell.open_issue(&mut self.ui, args, folder);
            }
            "vim" => {
                _ = self.tray_event(TrayEvent::VimKeys);
                let on = self.shell.config.vim;
                notice(&mut self.shell, true, format!("Vim keys are {} in the message box", if on { "on" } else { "off" }));
            }
            _ => {
                let Some(request) = agents::slash::request(name, args) else {
                    return if name == "btw" {
                        notice(&mut self.shell, false, "Type the question after /btw".into())
                    };
                };
                let Some(id) = agent.filter(|id| self.store.get(id).is_some()) else {
                    return notice(&mut self.shell, false, format!("Open a chat with a running agent to use /{name}"));
                };
                let root = root_of(&self.store, &id).to_string();
                if let Some(text) = self.store.get(&id).filter(|_| name == "cost").and_then(|a| local::split(&a.model)).map(|(s, m)| format!("**Cost**\n\nNothing on your Claude account: {m} runs on {s}.")) {
                    return self.store.apply(&id, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
                }
                match self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.ask(request)) {
                    Some(Ok(request_id)) => {
                        self.asked.insert((root, request_id), (id, name.into(), args.into()));
                    }
                    Some(Err(e)) => notice(&mut self.shell, false, format!("Could not ask the agent: {e}")),
                    None => notice(&mut self.shell, false, format!("/{name} needs a running Nova agent; send a message to resume this one first")),
                }
            }
        }
    }

    fn rename(&mut self, id: &str, name: &str) {
        let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
        if !name.is_empty() && self.store.get(id).is_some_and(|a| agents::acp::provider(&a.model).is_some()) {
            self.renamed(id, name, Ok(()));
            if let Some(c) = self.store.get(id).filter(|a| !self.demo && a.parent.is_none()).and_then(agents::chats::live) {
                agents::chats::keep(c);
            }
            return;
        }
        let live = self.drivers.iter_mut().find(|d| d.id == id && !name.is_empty()).map(|d| d.ask(serde_json::json!({"subtype": "rename_session", "title": name})).map(|_| ()));
        let done = match live {
            _ if name.is_empty() => Err("Type the new name after /rename".to_string()),
            Some(asked) => asked.map_err(|e| format!("Could not rename: {e}")),
            None => {
                let (tx, roots, id, name, proxy) = (self.renamed.0.clone(), self.shell.roots.clone(), id.to_string(), name, self.proxy.clone());
                std::thread::spawn(move || {
                    let done = roots.iter().find_map(|r| agents::export::find_in(r, &id)).ok_or("That session has no transcript to rename".to_string()).and_then(|path| agents::export::retitle(&path, &id, &name).map_err(|e| format!("Could not rename: {e}")));
                    _ = tx.send((id, name, done));
                    _ = proxy.send_event(UserEvent::Lines);
                });
                return;
            }
        };
        self.renamed(id, name, done);
    }

    fn renamed(&mut self, id: &str, name: String, done: Result<(), String>) {
        if done.is_ok() {
            self.store.apply(id, AgentEvent::Title(name.clone()));
            self.store.apply(id, AgentEvent::Named);
            if let Some(t) = self.shell.config.thread(id) {
                t.title = name.clone();
                self.shell.config.save();
            }
        }
        (self.shell.notice_ok, self.shell.notice) = (done.is_ok(), Some(done.map_or_else(|e| e, |()| format!("Renamed to {name}"))));
    }

    fn choose_folder(&mut self) {
        if let Some(folder) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
            self.shell.config.set_folder(Some(folder));
            self.shell.config.save();
        }
        (self.ui.input.down, self.dragging) = (false, false);
    }

    fn dropped(&mut self, path: &std::path::Path) {
        if std::mem::take(&mut self.dropping) {
            self.shell.drag_end(true);
        }
        self.window.focus_window();
        self.key(Key::Text(self.shell.drop_text(&self.ui, path)));
    }

    fn pointer(&mut self, p: Option<Vec2>) {
        if let (true, Some(last), Some(p)) = (self.dragging, self.cursor, p) {
            let d = p - last;
            self.scene.camera.orbit(d.x, d.y);
        }
        (self.cursor, self.ui.input.cursor, self.ui.input.moved) = (p, p, true);
        self.selected = None;
        self.dragging &= p.is_some();
        let edge = p.filter(|_| !self.dragging && !self.scripted).and_then(|p| self.edge_at(p));
        self.edge = edge;
        self.show_cursor();
    }

    fn show_cursor(&mut self) {
        let pull = self.shell.resize;
        let card = match (pull.x != 0.0, pull.y != 0.0) {
            (false, false) => CursorIcon::Default,
            (true, false) => CursorIcon::EwResize,
            (false, true) => CursorIcon::NsResize,
            _ if pull.x == pull.y => CursorIcon::NwseResize,
            _ => CursorIcon::NeswResize,
        };
        let icon = self.edge.map_or(card, resize_cursor);
        if icon != self.icon {
            self.icon = icon;
            self.window.set_cursor(icon);
        }
    }

    fn button(&mut self, pressed: bool) {
        let free = !self.over_ui();
        let now = Instant::now();
        let strip = if self.shell.console() { DRAG_STRIP * self.ui.scale } else { DRAG_STRIP * self.window.scale_factor() as f32 };
        let caption = free && !self.scripted && self.cursor.is_some_and(|p| p.y < strip && !self.over_nucleus(p) && self.strand_at(p).is_none() && self.shell.label_at(p).is_none() && self.shell.sky_star(&self.ui, p).is_none());
        if pressed && !std::mem::take(&mut self.ring_press) {
            (self.ui.ring, self.ui.ring_held) = (None, None);
        }
        let i = &mut self.ui.input;
        if pressed {
            let double = now - self.last_press < DOUBLE_CLICK;
            if let Some(edge) = self.edge {
                let _ = self.window.drag_resize_window(edge);
                return;
            }
            if caption {
                if double {
                    self.window.set_maximized(!self.window.is_maximized());
                } else {
                    let _ = self.window.drag_window();
                }
                self.last_press = now;
                return;
            }
            (i.down, i.pressed, i.double) = (true, true, double);
            self.last_press = now;
            self.dragging = free;
            self.press_at = self.cursor.filter(|p| free && (!self.shell.holds_clicks() || self.shell.sky_star(&self.ui, *p).is_some()));
            return;
        }
        (i.down, self.dragging) = (false, false);
        if let (Some(a), Some(p)) = (self.press_at.take(), self.cursor) {
            if a.distance(p) >= 5.0 {
            } else if let Some(i) = self.shell.sky_star(&self.ui, p) {
                self.shell.sky_open(&mut self.ui, i);
            } else if self.over_nucleus(p) {
                self.shell.open_prompt(&mut self.ui, "");
            } else if let Some(id) = self.strand_at(p).or_else(|| self.shell.label_at(p)) {
                self.selected = None;
                self.open_strand(id);
            }
        }
    }

    fn wheel(&mut self, steps: f32) {
        if self.over_ui() || self.shell.peeking().is_some() {
            self.ui.input.scroll += steps;
        } else if let Some(p) = self.cursor.filter(|_| self.shell.in_vault()) {
            let cam = &mut self.scene.camera;
            let at = self.shell.sky.hovered().unwrap_or(cam.under(p, self.renderer.size(), None));
            cam.zoom_at(steps, at);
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
        let named = [
            NamedKey::Enter,
            NamedKey::Escape,
            NamedKey::Tab,
            NamedKey::ArrowDown,
            NamedKey::ArrowUp,
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::Backspace,
            NamedKey::F6,
            NamedKey::F2,
            NamedKey::Delete,
        ];
        match op {
            "move" => {
                let mut v = arg.split(',').filter_map(|v| v.parse().ok());
                let p = Vec2::new(v.next().unwrap_or(0.5), v.next().unwrap_or(0.5));
                self.pointer(Some(p * self.renderer.size()));
            }
            "strand" => {
                self.scene.sleep(false, &self.store);
                let titled = || self.scene.strands.iter().position(|s| self.store.get(&s.id).is_some_and(|a| a.title.contains(arg)));
                let s = arg.parse().ok().or_else(titled).and_then(|i: usize| self.scene.strands.get(i));
                let at = s.and_then(|s| self.scene.camera.project(s.rest(POINTS * 2 / 3, self.scene.time), self.renderer.size()));
                self.pointer(at.map(|p| p.0));
            }
            "down" => self.button(true),
            "up" => self.button(false),
            "secondary" => self.ui.input.secondary = true,
            "release" => self.shell.unpeek(),
            "wheel" => self.wheel(arg.parse().unwrap_or(0.0)),
            "wait" => self.hold = arg.parse().unwrap_or(0),
            "await" if !self.store.agents.iter().any(|a| a.status.label() == arg) => self.script.push_front(step.clone()),
            "await" => {}
            "text" => arg.chars().for_each(|c| self.key(Key::Text(c.into()))),
            "ctrl" => self.key(Key::Shortcut(format!("Ctrl+{}", arg.to_uppercase()))),
            "alt" => self.key(Key::Shortcut(format!("Alt+{}", arg.to_uppercase()))),
            "chord" => self.key(Key::Shortcut(arg.into())),
            "mods" => {
                let held = |name| arg.split('+').any(|m| m.eq_ignore_ascii_case(name));
                let mut m = ModifiersState::empty();
                m.set(ModifiersState::CONTROL, held("ctrl"));
                m.set(ModifiersState::SHIFT, held("shift"));
                m.set(ModifiersState::ALT, held("alt"));
                self.ui.input.mods = m;
            }
            "call" if !self.shell.config.calls && !arg.starts_with(calls::TIME) && !arg.starts_with(goal::TOOL) && !arg.starts_with("preview_") && !arg.starts_with(computer::PREFIX) => eprintln!("call\tthe switch is off"),
            "call" => {
                let caller = self.shell.showing().map(String::from).or_else(|| self.selected.clone()).or_else(|| self.store.agents.iter().find(|a| a.parent.is_none()).map(|a| a.id.clone())).unwrap_or_default();
                let (tool, args) = arg.split_once(' ').unwrap_or((arg, "{}"));
                let (reply, said) = channel();
                self.call(calls::Call { caller, tool: tool.into(), args: serde_json::from_str(args).unwrap_or_default(), reply, gate: Default::default() });
                let (tool, later) = (tool.to_string(), tool == "start_chat" || tool.starts_with("preview_") || tool.starts_with(computer::PREFIX));
                let print = move || eprintln!("call\t{tool}\t{}", if later { said.recv_timeout(Duration::from_secs(30)).ok() } else { said.try_recv().ok() }.map_or_else(|| "waiting".into(), |r| r.unwrap_or_else(|e| e)).replace('\n', " | "));
                if later {
                    std::thread::spawn(print);
                } else {
                    print();
                }
            }
            "quick" => platform::send(TrayEvent::Quick),
            "gpu-lost" if self.demo => self.renderer.lose(),
            "leave" => self.shell.ask_leave(&mut self.ui, arg == "update"),
            "line" if self.demo => {
                let chat = self.shell.showing().map(String::from).or_else(|| self.selected.clone()).or_else(|| self.store.agents.iter().find(|a| a.parent.is_none()).map(|a| a.id.clone())).unwrap_or_default();
                match serde_json::from_str::<Value>(&arg.replace('\'', "\"")) {
                    Ok(v) => {
                        _ = self.lines.0.send((chat, Some(v)));
                        self.pump();
                    }
                    Err(e) => eprintln!("line\t{e}"),
                }
            }
            "dump" => self.ui.access.iter().chain(self.quick.access()).for_each(|a| eprintln!("{}\t{}\t{},{},{},{}", a.key, a.label, a.rect.x, a.rect.y, a.rect.w, a.rect.h)),
            "setup" => self.shell.demo_setup(&mut self.ui, arg),
            "askpass" if self.demo => remote::demo_ask(arg),
            "paste" if self.demo => self.shell.demo_paste(&mut self.ui, arg.parse().unwrap_or(40)),
            "notes" => self.shell.demo_notes(&mut self.ui, arg),
            "limit" => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let Some(id) = self.store.agents.iter().find(|a| a.parent.is_none() && a.title.contains(arg)).map(|a| a.id.clone()) else { return };
                for e in [AgentEvent::Limited(Some(now + 3600)), AgentEvent::Failed("API error: rate limit".into()), AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: true }] {
                    self.store.apply(&id, e);
                }
                self.await_reset(&id);
                self.on_limit(&id);
            }
            "simulator" if self.demo => self.shell.previews.phones.demo(std::path::Path::new(arg)),
            "reset" if self.demo => {
                for r in &mut self.resets {
                    self.store.apply(&r.0, AgentEvent::Limited(Some(1)));
                    r.1 = 1;
                }
            }
            "blur" => self.focused = false,
            "stats" => self.print_stats(arg),
            "toast" => self.toasted(arg, true),
            "hoverfile" => self.dropping = true,
            "leavefile" => {
                self.dropping = false;
                self.shell.drag_end(false);
            }
            "dropfile" => self.dropped(std::path::Path::new(arg)),
            "click" => {
                if let Some(a) = self.ui.access.iter().find(|a| a.label.contains(arg)) {
                    let target = node_id(&a.key);
                    self.access_event(accesskit_winit::WindowEvent::ActionRequested(accesskit::ActionRequest {
                        action: accesskit::Action::Click,
                        target_tree: TreeId::ROOT,
                        target_node: target,
                        data: None,
                    }));
                }
            }
            "key" => match named.into_iter().find(|n| format!("{n:?}") == arg) {
                Some(n) => self.key(Key::Named(n)),
                None => eprintln!("unknown key {arg}"),
            },
            _ => eprintln!("unknown script step {step}"),
        }
    }

    fn key(&mut self, key: Key) {
        let Some(key) = self.quick.typed(key, self.ui.input.mods) else { return };
        if self.ring_key(&key) {
            return;
        }
        if self.shell.wants_keys() || (key == Key::Named(NamedKey::Escape) && self.shell.lists_sessions()) {
            return self.ui.input.keys.push(key);
        }
        let held = match &key {
            Key::Text(t) if t == " " => "Space",
            Key::Shortcut(c) => c,
            _ => "",
        };
        if !held.is_empty() && held == self.shell.config.key("peek") {
            if let Some((id, at)) = &self.hover {
                self.shell.peek(id, *at);
            }
            return;
        }
        let vault = self.shell.in_vault();
        let cam = &mut self.scene.camera;
        match key {
            Key::Text(t) if t == "/" && !vault => self.shell.open_prompt(&mut self.ui, "/"),
            Key::Named(NamedKey::Tab) => self.shell.focus_bar(),
            Key::Shortcut(c) if c == self.shell.config.key("next_agent") => self.cycle(false),
            Key::Shortcut(c) if c == self.shell.config.key("prev_agent") => self.cycle(true),
            Key::Shortcut(c) if c == "Ctrl+V" => {
                if vault {
                    self.shell.sky.typing = true;
                } else {
                    self.shell.open_prompt(&mut self.ui, "");
                }
                self.ui.input.keys.push(Key::Shortcut(c));
            }
            Key::Named(NamedKey::Enter) if self.selected.is_none() && self.shell.resume_offer.is_some() => self.act(Some(Action::Interrupted(true))),
            Key::Named(NamedKey::Escape) if self.shell.resume_offer.is_some() => self.act(Some(Action::Interrupted(false))),
            Key::Named(NamedKey::Enter | NamedKey::Escape) if vault => self.ui.input.keys.push(key),
            Key::Named(NamedKey::Enter) => match self.selected.clone() {
                Some(id) => self.open_strand(id),
                None => self.shell.open_prompt(&mut self.ui, ""),
            },
            Key::Named(NamedKey::Escape) => (self.selected, self.hover) = (None, None),
            Key::Named(NamedKey::F6) => self.shell.focus_bar(),
            Key::Text(t) if t == "+" || t == "=" => cam.zoom(1.0),
            Key::Text(t) if t == "-" => cam.zoom(-1.0),
            Key::Text(t) if vault && !t.trim().is_empty() && !t.chars().any(char::is_control) => {
                self.shell.sky.typing = true;
                self.ui.input.keys.push(Key::Text(t));
            }
            Key::Text(t) if !t.trim().is_empty() && !t.chars().any(char::is_control) => self.shell.open_prompt(&mut self.ui, &t),
            Key::Named(NamedKey::ArrowLeft) => cam.orbit(-40.0, 0.0),
            Key::Named(NamedKey::ArrowRight) => cam.orbit(40.0, 0.0),
            Key::Named(NamedKey::ArrowUp) => cam.orbit(0.0, -40.0),
            Key::Named(NamedKey::ArrowDown) => cam.orbit(0.0, 40.0),
            copy @ Key::Shortcut(_) => self.ui.input.keys.push(copy),
            _ => {}
        }
    }

    #[cfg(windows)]
    fn watch_sharing(&mut self) {
        if !self.watching && self.shell.config.privacy == privacy::SHARING {
            let proxy = self.proxy.clone();
            self.watching = true;
            self.shell.sharing = platform::watch_sharing(move |who| _ = proxy.send_event(UserEvent::Sharing(who)));
        }
    }

    fn pace(&self) -> (Instant, Option<Instant>) {
        let typed = self.last_input.elapsed() < INPUT_ACTIVE;
        let busy = !self.calling.is_empty() || !self.script.is_empty() || self.hold > 0 || self.dropping || !self.shell.reading.is_empty() || self.resuming.is_some();
        let covered = self.shell.covers_scene();
        let vault = self.shell.sky.galaxy.full();
        let close = !covered && !vault && self.scene.camera.home_ratio() < CLOSE_UP && !self.scene.reduced;
        let scene = !covered && if vault { !self.scene.camera.settled() } else { self.scene.animating() };
        let moving = scene || self.shell.sky.animating() || self.ui.counting() || self.ui.breathing || self.ui.unsettled;
        let (cap, pulsing) = (self.shell.config.frame_cap(), self.ui.pulsing());
        let fast = if self.focused && self.scene.strands.len() < CROWD { ANIMATED_FRAME.max(self.display_frame) } else { BACKGROUND_ANIMATED };
        let ambient = if self.focused { AMBIENT_FRAME } else { BACKGROUND_AMBIENT };
        let still = self.renderer.calm() && !moving && !busy && !close && !self.stale && (pulsing.is_none() || self.shell.flat());
        if self.covered && !busy {
            return (self.last_frame + REST_FRAME, None);
        }
        let step = match cap {
            _ if still && typed => BACKGROUND_ANIMATED,
            _ if still && (self.ui.live || self.last_input.elapsed() < REST_AFTER) => CALM_FRAME,
            _ if still => REST_FRAME,
            Some(_) => return (self.due, None),
            None if busy || close || typed => self.display_frame,
            None if moving || self.stale || pulsing == Some(true) => fast,
            None => ambient,
        };
        let again = pulsing.filter(|_| still).map(|swift| self.last_drawn + cap.unwrap_or(if swift { fast } else { ambient }));
        (self.last_frame + step, again)
    }

    // Windows gives a window one swap chain at a time, so the old renderer goes before the new one is made.
    fn renew_renderer(&mut self) {
        crash::log("The graphics driver was reset; Nova draws with a new device");
        self.quick.reset();
        unsafe { std::mem::ManuallyDrop::drop(&mut self.renderer) };
        let mut tries = 0;
        let fresh = loop {
            match pollster::block_on(Renderer::new(self.window.clone(), &self.scene)) {
                Ok(r) => break r,
                Err(e) if tries == GPU_TRIES => {
                    self.shell.save_drafts(&self.ui);
                    no_gpu(&e)
                }
                Err(_) => std::thread::sleep(GPU_WAIT),
            }
            tries += 1;
        };
        self.renderer = std::mem::ManuallyDrop::new(fresh);
        self.shell.adapter = self.renderer.adapter.clone();
        self.ui.thumbs = Default::default();
        self.ui.media.forget();
        self.stale = true;
    }

    fn frame(&mut self, report: bool) {
        let _step = stall::step("a frame");
        if self.renderer.lost() {
            self.renew_renderer();
        }
        let start = Instant::now();
        if self.pace().1.is_some() && self.pace().0 > start {
            return self.replay(report);
        }
        self.stale = false;
        self.scene.sleep(self.shell.flat(), &self.store);
        #[cfg(windows)]
        self.watch_sharing();
        let passed = (start - self.last_frame).as_secs_f32().min(1.0);
        let dt = passed.min(0.1);
        let gap = (start - self.last_drawn).as_secs_f32();
        (self.last_frame, self.last_drawn) = (start, start);
        if let Some(cap) = self.shell.config.frame_cap() {
            // frames start on a vsync after their due time, so pacing from due times rather than from the last frame keeps the average at the cap
            self.due = (self.due + cap).max(start + self.display_frame);
        }
        let every = if self.awaits_read() { POLL_SOON } else { POLL };
        if self.polled.is_none_or(|t| t.elapsed() >= every) {
            self.poll();
        }
        for id in self.shell.diffed_threads().into_iter().chain(self.shell.peeking().map(String::from)).chain(self.shell.aims()) {
            self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, &id, false));
        }
        let polled = Instant::now();
        self.step();
        if let Some(chord) = self.shell.replay.take() {
            self.key(Key::Shortcut(chord));
        }
        if self.dropping {
            // winit reports no cursor while files are dragged over the window
            let at = if self.scripted { self.cursor } else { platform::cursor_in(platform::hwnd(&self.window)).or(self.cursor) };
            if !self.scripted {
                self.pointer(at);
            }
            self.shell.drag_over(&mut self.ui, at);
        }
        if let Some((id, since)) = self.shell.fly.take().filter(|f| !self.shell.in_vault() && f.1.elapsed() < OPEN_WAIT && !self.shell.covers_scene()) {
            match self.scene.strands.iter().find(|s| s.id == id).map(|s| s.goal()) {
                Some(tip) => self.scene.camera.face(tip, self.scene.reduced),
                None => self.shell.fly = Some((id, since)),
            }
        }
        self.fly();
        self.bend(dt);
        let ray = self.cursor_ray().filter(|_| self.shell.config.bend_strands);
        if !self.shell.covers_scene() {
            if self.shell.sky.galaxy.full() {
                self.scene.camera.update(dt);
            } else {
                self.scene.update(dt, ray);
            }
        }
        self.update_hover(dt);
        let simulated = Instant::now();
        let (scale, size) = (self.window.scale_factor() as f32, self.renderer.size());
        let zoom = self.shell.zoom_for(size / (scale * self.text_scale));
        self.ui.begin(size, scale * self.text_scale * zoom, dt);
        self.ui.time += passed - dt;
        self.ui.passed = passed;
        self.ui.clock = self.born.elapsed().as_secs_f64();
        if gap > UNSEEN {
            self.ui.forget_counts();
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut tips = Vec::new();
        let store = &self.store;
        let agent_of = |s: &scene::strand::Strand| store.agents.get(s.agent).filter(|a| a.id == s.id).or_else(|| store.get(&s.id).filter(|_| !s.id.is_empty()));
        let project = self.scene.camera.projector(size);
        let mut folders: Vec<(Vec2, String)> = Vec::new();
        let (mut seen, mut drawn) = (HashSet::new(), 0);
        let strands = if self.shell.sky.galaxy.full() || self.shell.flat() { &[][..] } else { &self.scene.strands[..] };
        let mut longest: Vec<(f32, Vec3)> = strands.iter().filter(|s| s.branch.is_none()).map(|s| (s.length, s.dir)).collect();
        longest.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        for s in strands {
            let Some(a) = agent_of(s) else { continue };
            drawn += 1;
            if s.branch.is_none() && seen.insert(a.home.as_os_str()) {
                if !self.places.contains_key(a.home.as_os_str()) {
                    self.places.insert(a.home.as_os_str().into(), (config::folder_name(&a.home).unwrap_or("no folder".into()), folder_dir(&a.home)));
                }
                let (name, dir) = self.places[a.home.as_os_str()].clone();
                let name = config::folder_shown(&a.home).filter(|_| privacy::on()).unwrap_or(name);
                let reach = longest.iter().find(|s| s.1.dot(dir) > 0.8).map_or(0.0, |s| s.0) + FOLDER_LABEL_GAP;
                if let Some((pos, _)) = project(dir * reach) {
                    folders.push((pos, name));
                }
            }
            let Some((pos, depth)) = project(s.pts[POINTS - 1]) else { continue };
            let r = 12.0 * scale;
            if (self.read_aloud || self.scripted) && self.shell.config.layout == "orbit" {
                let named = privacy::agent(a);
                let title = if a.title.is_empty() { "Untitled agent" } else { &*named };
                self.ui.describe(format!("strand:{}", a.id), Role::Button, format!("{title}, {}", a.status.label()), ui::Rect::new(pos.x - r, pos.y - r, r * 2.0, r * 2.0));
            }
            // a label reaches right of its tip, so only tips far outside the window have nothing to draw
            if pos.x < -400.0 * scale || pos.x > size.x + r || pos.y < -r || pos.y > size.y + r {
                continue;
            }
            tips.push(Tip { id: &a.id, pos, depth, fade: s.fade, title: &a.title, mode: self.shell.moded.get(&a.id).map_or("", |m| ui::bar::mode_icon(m)), status: a.status, selected: self.selected.as_ref() == Some(&a.id), sub: s.branch.is_some(), hover: self.hover.as_ref().is_some_and(|h| h.0 == a.id), folder: &a.home });
        }
        let hidden = self.store.agents.len().saturating_sub(drawn) + self.watchers.iter().map(|w| w.waiting).sum::<usize>();
        if hidden > 0 && !self.shell.in_vault() {
            let (centre, radius) = self.nucleus();
            folders.push((centre + Vec2::Y * (radius + 18.0 * scale), format!("{} hidden", ui::inspect::plural(hidden, "agent"))));
        }
        self.shell.sky.lens = self.scene.camera.view_proj(size.x / size.y);
        let drivers = &self.drivers;
        let view = View {
            store: &self.store,
            now,
            hover: self.hover.as_ref().map(|(id, at)| (id.as_str(), *at)),
            live: &|id| drivers.iter().any(|d| d.id == id),
            tips,
            folders,
            maximized: self.window.is_maximized(),
            nucleus: self.scene.strands.is_empty().then(|| self.nucleus()),
        };
        self.shell.system.pids = drivers.iter().filter_map(|d| Some((d.id.clone(), d.pid()?))).collect();
        let action = {
            let _step = stall::step("laying out");
            self.shell.build(&mut self.ui, view)
        };
        self.draw_ring();
        if self.ui.lit() != self.framed {
            self.framed = self.ui.lit();
            platform::frame_color(platform::hwnd(&self.window), self.framed);
        }
        self.shell.previews.place(&self.ui, false);
        self.shell.apps.place(&self.ui, &self.shell.previews);
        self.ask_pages();
        let acted = action.is_some();
        self.act(action);
        if acted {
            self.share();
        }
        if let Some(folder) = self.shell.want.take() {
            match self.shell.repos.demo.is_some() {
                true => self.learn_commands(folder, agents::demo::commands()),
                false => self.probe(folder),
            }
        }
        let show = self.shell.config.key("show");
        if show != self.show_key {
            if self.tray.as_ref().is_some_and(|t| !t.set_hotkey(platform::SHOW_HOTKEY, show)) {
                self.shell.notice = Some(format!("{show} is taken by another app, so it cannot show Nova"));
            }
            self.show_key = show.to_string();
        }
        let quick = self.shell.config.key("quick");
        if quick != self.quick.key {
            if self.tray.as_ref().is_some_and(|t| !t.set_hotkey(platform::QUICK_HOTKEY, quick)) && !quick.is_empty() {
                self.shell.notice = Some(format!("{quick} is taken by another app, so it cannot start a chat from anywhere"));
            }
            self.quick.key = quick.to_string();
        }
        self.show_cursor();
        let access = &mut self.access;
        let (ui, shell, selected) = (&self.ui, &self.shell, &self.selected);
        let mut read = false;
        access.update_if_active(|| {
            read = true;
            State::tree_of(ui, shell, selected)
        });
        // strands are described only while a screen reader listens: two strings each, every frame
        self.read_aloud = read;
        if self.ime != (self.shell.prompt_open() || self.shell.sky.typing) {
            self.ime = !self.ime;
            self.window.set_ime_allowed(self.ime);
        }
        let caret = self.ui.caret.filter(|_| self.ime).map(|c| (c.x as i32, (c.y + c.h) as i32));
        if let Some((x, y)) = caret.filter(|c| self.ime_at != Some(*c)) {
            self.window.set_ime_cursor_area(PhysicalPosition::new(x, y), PhysicalSize::new(1, 1));
        }
        self.ime_at = caret;
        let built = Instant::now();
        (self.scene.blink, self.scene.shown_stars) = (self.shell.config.blinking_stars, self.shell.config.stars());
        let drawing = stall::step("drawing");
        let waited = self.renderer.render(&self.scene, &self.shell.sky.galaxy, &mut self.ui, scale, (self.lens, if self.shell.config.bend_space { self.lens_on } else { 0.0 }), !self.shell.zoomed(), self.shell.flat());
        drop(drawing);
        self.ui.end();
        if !report {
            return;
        }
        self.count_frame(start, gap, waited, [polled - start, simulated - polled, built - simulated, built.elapsed().saturating_sub(waited)]);
    }

    fn replay(&mut self, report: bool) {
        let start = Instant::now();
        let gap = (start - std::mem::replace(&mut self.last_drawn, start)).as_secs_f32();
        self.ui.clock = self.born.elapsed().as_secs_f64();
        let waited = self.renderer.replay(&mut self.ui);
        if report {
            self.count_frame(start, gap, waited, [Duration::ZERO, Duration::ZERO, Duration::ZERO, start.elapsed().saturating_sub(waited)]);
        }
    }

    fn count_frame(&mut self, start: Instant, gap: f32, waited: Duration, parts: [Duration; 4]) {
        let s = &mut self.stats;
        s.since.get_or_insert(start);
        s.frames += 1;
        let work = start.elapsed().saturating_sub(waited);
        s.work += work;
        s.each.push([work.as_secs_f32() * 1000.0, gap * 1000.0]);
        for (part, spent) in s.parts.iter_mut().zip(parts) {
            *part += spent;
        }
        if !self.script.iter().any(|s| s.starts_with("stats:")) && self.stats.since.is_some_and(|s| start - s >= Duration::from_secs(1)) {
            self.print_stats("");
        }
    }

    fn print_stats(&mut self, name: &str) {
        let mut s = std::mem::take(&mut self.stats);
        let (Some(since), frames) = (s.since, s.frames as f64) else { return };
        let fps = frames / since.elapsed().as_secs_f64();
        let ms = s.work.as_secs_f64() * 1000.0 / frames;
        let [poll, scene, ui, render] = s.parts.map(|p| p.as_secs_f64() * 1000.0 / frames);
        let (work, gaps) = (s.spread(0), s.spread(1));
        println!("{name}{}fps {fps:.1}  cpu/frame {ms:.2} ms ({work}; poll {poll:.2}, scene {scene:.2}, ui {ui:.2}, render {render:.2})  gap ms ({gaps})  strands {}  agents {}", if name.is_empty() { "" } else { "  " }, self.scene.strands.len(), self.store.agents.len());
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let _step = stall::step("start");
        if self.state.is_some() {
            return;
        }
        let mut config = Config::load();
        config.first_run = self.args.first_run || (config.first_run && Args::plain());
        let mut attrs = Window::default_attributes()
            .with_title("Nova")
            .with_min_inner_size(LogicalSize::new(640.0, 420.0))
            .with_decorations(false)
            .with_visible(false)
            .with_maximized(config.maximized);
        #[cfg(windows)]
        {
            let icon = |side| Icon::from_resource(1, Some(PhysicalSize::new(side, side))).ok();
            attrs = attrs.with_undecorated_shadow(true).with_window_icon(icon(32)).with_taskbar_icon(icon(256));
        }
        let on_screen = |x: i32, y: i32| el.available_monitors().any(|m| {
            let (p, s) = (m.position(), m.size());
            x >= p.x && y >= p.y && x < p.x + s.width as i32 && y < p.y + s.height as i32
        });
        let saved = config.window.filter(|&[x, y, w, h]| w > 200 && h > 150 && on_screen(x + 40, y + 16) && on_screen(x + w - 40, y + h - 16));
        let centred = el.primary_monitor().or_else(|| el.available_monitors().next()).map(|m| {
            let (p, s, k) = (m.position(), m.size(), m.scale_factor());
            let (w, h) = (((1280.0 * k) as u32).min(s.width * 4 / 5), ((800.0 * k) as u32).min(s.height * 4 / 5));
            [p.x + (s.width - w) as i32 / 2, p.y + (s.height - h) as i32 / 2, w as i32, h as i32]
        });
        #[cfg(windows)]
        let splash = {
            let scale = el.primary_monitor().map_or(1.0, |m| m.scale_factor() as f32);
            let still = config.reduced_motion.unwrap_or_else(platform::reduced_motion);
            let light = config.layout == "console" && config.light(el.system_theme() == Some(Theme::Light));
            saved.or(centred).filter(|_| !self.args.hidden).map(|at| splash::Splash::show(at, scale, still, light))
        };
        if let Some([x, y, w, h]) = saved.or(centred) {
            attrs = attrs.with_position(PhysicalPosition::new(x, y)).with_inner_size(PhysicalSize::new(w as u32, h as u32));
        }
        let window = {
            let _step = stall::step("the window");
            Arc::new(el.create_window(attrs).expect("create window"))
        };
        let access = accesskit_winit::Adapter::with_event_loop_proxy(el, &window, self.proxy.clone());
        platform::round_corners(platform::hwnd(&window));
        platform::ignore_new_taskbars(platform::hwnd(&window));
        let scene = Scene::new(self.args.strands, self.args.working);
        let renderer = {
            let _step = stall::step("the graphics driver");
            std::mem::ManuallyDrop::new(pollster::block_on(Renderer::new(window.clone(), &scene)).unwrap_or_else(|e| no_gpu(&e)))
        };
        let reading = stall::step("fonts and saved cards");
        let mut ui = Ui::new();
        let normal = saved;
        let mut shell = Shell::new(&mut ui, config);
        shell.rules = rules::load();
        drop(reading);
        shell.adapter = renderer.adapter.clone();
        shell.system_light = window.theme() == Some(Theme::Light);
        shell.lit = shell.config.light(shell.system_light);
        let proxy = self.proxy.clone();
        let lines = self.proxy.clone();
        shell.costs.wake = Some(std::sync::Arc::new(move || _ = lines.send_event(UserEvent::Lines)));
        shell.previews.attach(&window, move || _ = proxy.send_event(UserEvent::Lines));
        shell.previews.phones.on = cfg!(target_os = "macos") && !self.args.demo;
        if self.args.demo {
            shell.repos.demo = Some(agents::demo::repo());
            shell.config.remotes = agents::demo::remotes();
            shell.config.projects = agents::demo::projects();
            shell.team = team::demo();
            config::DEMO.store(true, std::sync::atomic::Ordering::Relaxed);
            shell.pilot.demo = true;
        } else {
            shell.load_drafts(config::drafts_path());
            shell.team = team::Team::open(config::dir().map(|d| d.join("team.json")));
        }
        let proxy = Mutex::new(self.proxy.clone());
        let tray = Tray::new(move |e| {
            let _ = proxy.lock().map(|p| p.send_event(UserEvent::Tray(e)));
        });
        let now = Instant::now();
        let store = if self.args.demo { agents::demo::store() } else { Store { logins: shell.saved_logins(), usages: cached_usages(), usage: cached_usage(), limits: cached_limits().unwrap_or_default(), ..Store::default() } };
        self.state = Some(State {
            window,
            renderer,
            scene,
            ui,
            shell,
            usage_seen: toast::UsageWatch::new(&store),
            store,
            drivers: Vec::new(),
            probes: HashMap::new(),
            cli_at: None,
            show_key: String::new(),
            quick: Default::default(),
            watch: self.args.strands == 0 && !self.args.demo,
            schedules: !self.args.demo && (Args::plain() || !self.args.script.is_empty()),
            watchers: Vec::new(),
            places: HashMap::new(),
            kiro: agents::kiro::Workers::new(std::env::home_dir().unwrap_or_default().join(".kiro")),
            rooted: None,
            polled: None,
            models_at: Instant::now(),
            usage_asked: HashMap::new(),
            usage_due: HashSet::new(),
            asked: HashMap::new(),
            remote_chosen: HashMap::new(),
            remote_failed: None,
            early: Vec::new(),
            idle_asks: HashSet::new(),
            restarts: Vec::new(),
            resting: HashMap::new(),
            booting: HashMap::new(),
            promoting: Vec::new(),
            later: Vec::new(),
            waking: Vec::new(),
            woken: HashMap::new(),
            rewound: Vec::new(),
            looked: Vec::new(),
            removed: channel(),
            removing: Vec::new(),
            renamed: channel(),
            exported: channel(),
            found_dirs: channel(),
            listed: (channel(), None),
            dirs: if self.args.demo { Default::default() } else { agents::dirs::load() },
            lines: channel(),
            proxy: self.proxy.clone(),
            access,
            tray,
            selected: None,
            seen: HashMap::new(),
            focused: true,
            toasted: HashMap::new(),
            awake: false,
            held: Vec::new(),
            quiet_at: Instant::now(),
            toast_open: None,
            normal,
            edge: None,
            icon: CursorIcon::Default,
            cursor: None,
            lens: Vec2::ZERO,
            lens_on: 0.0,
            vaulted: false,
            stand: None,
            text_scale: 1.0,
            framed: false,
            dragging: false,
            leave_ok: false,
            press_at: None,
            last_press: now,
            hover: None,
            hover_out: 0.0,
            ime: false,
            ime_at: None,
            scripted: !self.args.script.is_empty(),
            demo: self.args.demo,
            script: std::mem::take(&mut self.args.script),
            hold: 0,
            last_frame: now,
            last_drawn: now,
            born: now,
            stale: true,
            lines_in: false,
            pumped: Instant::now(),
            asked_for: HashMap::new(),
            update_at: None,
            covered: false,
            checked: now,
            due: now,
            last_input: now,
            trim_at: Some(now + TRIM_SETTLED),
            input_seen: (0, now),
            display_frame: Duration::ZERO,
            hidden: false,
            dropping: false,
            stats: Stats::default(),
            #[cfg(windows)]
            watching: false,
            read_aloud: false,
            ring_back: None,
            ring_press: false,
            calls: None,
            channel: None,
            may_share: Args::plain() || !config::dir().is_some_and(|d| d.join(channel::FILE).exists()),
            joining: None,
            reports: Vec::new(),
            team: channel(),
            ours: false,
            owed: HashSet::new(),
            starts: HashMap::new(),
            calling: VecDeque::new(),
            called_at: Instant::now(),
            seconds: HashMap::new(),
            edited: HashMap::new(),
            budgeted: None,
            filming: false,
            nudged: HashSet::new(),
            heard: HashSet::new(),
            resets: Vec::new(),
            persisting: HashMap::new(),
            unmoded: HashSet::new(),
            pressed: HashSet::new(),
            waits: Vec::new(),
            steered: HashMap::new(),
            tracked: !self.args.demo && Args::plain(),
            running: Vec::new(),
            interrupted: Vec::new(),
            resuming: None,
            restoring: None,
        });
        #[cfg(windows)]
        self.state.iter_mut().for_each(State::watch_sharing);
        if let Some(s) = &mut self.state {
            if Args::plain() {
                platform::login_starts_hidden();
                s.update_at = Some(Instant::now() + UPDATE_EVERY);
                if s.shell.config.auto_update {
                    update::check(false);
                }
            }
            if s.tracked {
                match crash::begin() {
                    (crash::Last::Crash, chats) if !chats.is_empty() => {
                        s.shell.resume_offer = crash::offer(chats.len());
                        s.interrupted = chats;
                    }
                    (crash::Last::Update, chats) if !chats.is_empty() => s.resuming = Some((chats, Instant::now(), [0; 2])),
                    _ => {}
                }
            }
            s.store.called = s.shell.config.projects.iter().filter(|p| !p.coordinator.is_empty()).flat_map(|p| p.threads.iter().map(|t| (t.id.clone(), p.coordinator.clone()))).collect();
            for l in &s.shell.team.loops {
                for id in [&l.builder, &l.checker] {
                    s.store.called.entry(id.clone()).or_insert_with(|| l.caller.clone());
                }
            }
            s.refresh_cli();
            match s.schedules {
                true if schedule::reopen(&mut s.shell.config.schedules, s.shell.config.catch_up) => s.shell.config.save(),
                true => {}
                false => s.shell.config.schedules.iter_mut().for_each(schedule::Schedule::rest),
            }
            s.run_schedules(s.shell.config.catch_up);
            if s.schedules || s.demo {
                s.shell.serve_phone(false);
            }
            s.apply_settings();
            if !s.demo {
                let ((tx, rx), proxy) = (channel(), s.proxy.clone());
                agents::chats::restore(s.shell.pinned_chats(), move |c, events| {
                    _ = tx.send((c, events));
                    _ = proxy.send_event(UserEvent::Lines);
                });
                s.restoring = Some(rx);
            }
            if !s.demo {
                s.settle_logins();
            }
            for p in agents::acp::PROVIDERS.iter().filter(|p| !s.demo && s.shell.config.providers.iter().any(|x| x == p.id)) {
                s.discover(p, s.shell.config.login_of(p.id).map(String::from));
            }
            local::refresh();
            s.track_window();
            s.frame(false);
            if self.args.hidden && s.tray.is_some() {
                s.hidden = true;
            } else {
                s.window.set_visible(true);
                s.window.focus_window();
            }
            toast::OFF.store(s.demo, std::sync::atomic::Ordering::Relaxed);
            if !s.demo {
                toast::register(Args::plain());
            }
            if let Some(uri) = self.args.toast.take() {
                s.toasted(&uri, true);
            }
        }
        #[cfg(windows)]
        drop(splash);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, e: UserEvent) {
        let _step = stall::step("an event");
        let Some(s) = &mut self.state else { return };
        s.stale = true;
        match e {
            UserEvent::Lines => {
                s.lines_in = true;
                // Windows runs its own loop while the window is dragged or a menu is open, and about_to_wait waits for its end
                if s.pumped.elapsed() >= PUMP_LATE {
                    s.take_lines();
                }
                return;
            }
            UserEvent::Tray(TrayEvent::Quick) => s.open_quick(el),
            UserEvent::Tray(e) if s.tray_event(e) => el.exit(),
            UserEvent::Tray(_) => {}
            UserEvent::Access(e) => s.access_event(e.window_event),
            #[cfg(windows)]
            UserEvent::Sharing(who) => {
                s.shell.sharing = who;
                s.shell.guard(&s.store);
                s.window.request_redraw();
            }
        }
        s.share();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let _step = stall::step("a window event");
        let Some(s) = &mut self.state else { return };
        if s.quick_event(id, &event) {
            return;
        }
        s.stale |= !matches!(event, WindowEvent::RedrawRequested);
        s.access.process_event(&s.window, &event);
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
            WindowEvent::CloseRequested if s.tray.is_some() => s.hide(),
            WindowEvent::CloseRequested if s.may_quit(false) => el.exit(),
            WindowEvent::Resized(size) => {
                s.hidden = size.width == 0 || size.height == 0 || !s.window.is_visible().unwrap_or(true);
                s.renderer.resize(size.width, size.height);
                s.trim_at = Some(Instant::now() + if s.hidden { Duration::ZERO } else { TRIM_SETTLED });
                s.track_window();
            }
            WindowEvent::Moved(_) => s.track_window(),
            WindowEvent::ThemeChanged(theme) => {
                s.shell.system_light = theme == Theme::Light;
                s.window.request_redraw();
            }
            WindowEvent::Focused(focused) => {
                s.focused = focused;
                if !focused {
                    let idle = Instant::now() + TRIM_UNFOCUSED;
                    s.trim_at = Some(s.trim_at.map_or(idle, |t| t.min(idle)));
                }
                if focused {
                    if s.cli_at.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
                        s.refresh_cli();
                    }
                    s.shell.sky.stale = true;
                    s.apply_settings();
                    s.shell.stale_accounts();
                    s.settle_logins();
                } else {
                    s.shell.stop_dictation();
                    s.shell.unpeek();
                }
            }
            WindowEvent::Occluded(occluded) => s.hidden = occluded,
            WindowEvent::CursorMoved { position, .. } => s.pointer(Some(Vec2::new(position.x as f32, position.y as f32))),
            WindowEvent::CursorLeft { .. } => s.pointer(None),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => s.button(state == ElementState::Pressed),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                s.ui.input.secondary = true;
                s.window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32 / 50.0, p.y as f32 / 50.0),
                };
                if x != 0.0 && s.over_ui() {
                    s.ui.input.pan += x;
                }
                s.wheel(y)
            }
            WindowEvent::ModifiersChanged(m) => s.ui.input.mods = m.state(),
            // winit replays every key still held when the window gains focus: the show hotkey's letter, Alt+Tab's Tab
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state.is_pressed() => {
                let mods = s.ui.input.mods;
                match (&event.logical_key, &event.text) {
                    (WinitKey::Character(c), _) if mods.control_key() && !mods.alt_key() && c.to_lowercase() == "q" => {
                        if s.may_quit(false) {
                            el.exit();
                        }
                    }
                    // Ctrl+Alt with text is AltGr typing a character, not a chord
                    (WinitKey::Character(c), text) if (mods.control_key() || mods.alt_key()) && !(mods.control_key() && mods.alt_key() && text.is_some()) => {
                        s.key(Key::Shortcut(ui::chord(mods, c)))
                    }
                    (WinitKey::Named(NamedKey::Tab), _) if mods.control_key() => s.key(Key::Shortcut(ui::chord(mods, "Tab"))),
                    (WinitKey::Named(NamedKey::Space), _) => s.key(Key::Text(" ".into())),
                    (WinitKey::Named(n), _) => s.key(Key::Named(*n)),
                    (_, Some(t)) => s.key(Key::Text(t.to_string())),
                    _ => {}
                }
            }
            WindowEvent::KeyboardInput { .. } => s.shell.unpeek(),
            WindowEvent::HoveredFile(_) => s.dropping = true,
            WindowEvent::HoveredFileCancelled => {
                s.dropping = false;
                s.shell.drag_end(false);
            }
            WindowEvent::DroppedFile(path) => s.dropped(&path),
            WindowEvent::Ime(Ime::Commit(text)) if s.shell.wants_keys() => s.ui.input.keys.push(Key::Text(text)),
            WindowEvent::Ime(Ime::Preedit(text, _)) if s.shell.wants_keys() => s.key(Key::Preedit(text)),
            WindowEvent::RedrawRequested => s.frame(self.args.stats),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let _step = stall::step("the wait");
        let Some(s) = &mut self.state else { return };
        if s.lines_in {
            s.take_lines();
        }
        if let Some(said) = s.shell.notice.is_none().then(config::trouble).flatten() {
            (s.shell.notice_ok, s.shell.notice, s.stale) = (false, Some(said), true);
        }
        if s.update_at.is_some_and(|t| t <= Instant::now()) {
            s.update_at = Some(Instant::now() + UPDATE_EVERY);
            if s.shell.config.auto_update && update::state() == update::State::Current {
                update::check(false);
            }
        }
        s.idle_update();
        if !s.calling.is_empty() {
            s.stale = true;
            s.take_calls();
            s.advance();
        }
        if s.shell.team.wakes().is_some_and(|t| t <= Instant::now()) {
            s.stale = true;
            s.advance_team();
        }
        let used = !s.calling.is_empty() || s.last_input.elapsed() < INPUT_ACTIVE || !s.script.is_empty() || s.hold > 0 || s.dropping;
        if s.trim_at.is_some_and(|t| t <= Instant::now()) && (s.hidden || !used) {
            s.trim_at = (!s.hidden).then(|| Instant::now() + TRIM_IDLE);
            std::thread::spawn(platform::trim_working_set);
        }
        if s.hidden {
            // no frames are drawn while hidden, so wake for the next schedule
            let every = if s.awaits_read() { POLL_SOON } else { HIDDEN_CHECK };
            match s.polled.is_none_or(|t| t.elapsed() >= every) && (s.awaits_read() || !s.drivers.is_empty() || s.shell.config.schedules.iter().any(|x| x.waiting.is_some() && !x.queued)) {
                true => s.poll(),
                false => s.run_schedules(true),
            }
            if let Some(send) = s.shell.next_queued(&s.store) {
                s.act(Some(send));
                s.shell.save_drafts(&s.ui);
            }
            s.release();
            s.continue_reset();
            s.advance();
            s.shell.previews.place(&s.ui, true);
            if s.shell.goals.values().any(goal::Goal::loud) {
                s.alert();
            }
            let resets = s.shell.config.continue_on_reset && !s.resets.is_empty();
            let idle = !resets && s.drivers.is_empty() && !s.shell.goals.values().any(goal::Goal::is_due) && s.shell.config.schedules.is_empty() && s.held.is_empty() && !(s.installs_updates() && update::ready());
            let next = s.trim_at.into_iter().chain(s.shell.team.wakes()).chain(s.shell.previews.due()).chain(s.update_at).chain((!idle).then(|| Instant::now() + HIDDEN_CHECK)).chain(s.awaits_read().then(|| Instant::now() + POLL_SOON)).min();
            el.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
            s.quick.pace(el);
            return;
        }
        let now = Instant::now();
        if s.focused || now >= s.checked + CALM_FRAME {
            (s.covered, s.checked) = (!s.focused && platform::covered(platform::hwnd(&s.window)), now);
        }
        let (build, again) = s.pace();
        let next = again.map_or(build, |t| t.min(build));
        let next = if s.covered && next > now { next.min(now + CALM_FRAME) } else { next };
        if next <= now {
            s.window.request_redraw();
            el.set_control_flow(if s.calling.is_empty() { ControlFlow::Wait } else { ControlFlow::WaitUntil(now + CALLS_WAIT) });
        } else {
            el.set_control_flow(ControlFlow::WaitUntil(next));
        }
        s.quick.pace(el);
    }
}

fn no_gpu(why: &str) -> ! {
    crash::log(&format!("Nova cannot draw: {why}"));
    platform::tell("Nova could not start drawing. Update your graphics driver, then open Nova again.");
    std::process::exit(1)
}

fn main() {
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some(platform::OPEN) {
        std::process::exit(platform::open_here(std::env::args().skip(2)));
    }
    crash::hook(Args::plain());
    if let Some(code) = remote::askpass_client() {
        std::process::exit(code);
    }
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        std::process::exit(calls::mcp());
    }
    if std::env::args().nth(1).as_deref() == Some(make::FLAG) {
        platform::end_children_with_nova();
        std::process::exit(make::agent());
    }
    let hidden = std::env::args().any(|a| a == "--hidden");
    let toast = std::env::args().skip_while(|a| a != "--toast").nth(1);
    if Args::plain() && platform::nova_is_running(!hidden && toast.is_none()) {
        if let Some(uri) = toast {
            platform::hand_over(&uri);
        }
        return;
    }
    platform::end_children_with_nova();
    if !Args::plain() {
        platform::attach_console();
    }
    if std::env::args().nth(1).as_deref() == Some("--agents") {
        return agents::debug::run(std::env::args().skip(2));
    }
    std::thread::spawn(|| _ = (term::shells(), ui::editor::editors()));
    std::thread::spawn(|| agents::attach::sweep(30));
    let el = EventLoop::with_user_event().build().expect("event loop");
    let mut app = App { args: Args::parse(), proxy: el.create_proxy(), state: None };
    el.run_app(&mut app).expect("event loop failed");
    if let Some(s) = &mut app.state {
        s.shell.save_drafts(&s.ui);
        if s.tracked {
            crash::end(false);
        }
        config::finish_saves();
        if s.installs_updates() && update::ready() {
            _ = update::run_installer(&update::installer_args(false, false, None));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_failed_start_never_sent_comes_back_in_order() {
        let said = |id: Option<&str>, user, text: &str| Message { user, text: text.into(), id: id.map(Into::into), unread: true, ..Default::default() };
        let mut messages: std::collections::VecDeque<Message> = [said(Some("old"), true, "before"), said(None, false, "reply"), said(Some("a"), true, "to b: one"), said(Some("b"), true, "asked"), said(Some("c"), true, "run"), said(Some("d"), true, "two")].into();
        let sent = |id: &str, text: &str, keep| Sent { id: id.into(), text: text.into(), keep };
        let (typed, kept) = take_unsent(&mut messages, vec![sent("a", "one", false), sent("b", "asked by a chat", true), sent("c", "", false), sent("d", "two", false)]);
        assert_eq!(typed, ["one", "two"], "a schedule's own text is in neither");
        assert_eq!(kept.iter().map(|(m, text)| (m.text.as_str(), m.unread, text.as_str())).collect::<Vec<_>>(), [("asked", false, "asked by a chat")]);
        assert_eq!(messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["before", "reply"]);
    }

    #[test]
    fn a_goal_whose_chat_never_started_comes_back_as_typed_and_does_not_run() {
        let sent = |text: String, keep| Sent { id: "a".into(), text, keep };
        let asked = goal::asked("/goal tests pass").unwrap();
        let pinned = goal::pinned(&asked, "@README.md ").unwrap();
        for text in [asked.clone(), pinned] {
            let mut goals = HashMap::from([("a".to_string(), goal::Goal::begun(&asked).unwrap())]);
            let mut said = vec![sent(text, false), sent("and lint".into(), false)];
            assert_eq!(goal::unstarted(&mut goals, "a", unsent_goal(&mut said)).as_deref(), Some("/goal tests pass"));
            assert!(goals.is_empty() && said[0].text.is_empty() && said[1].text == "and lint", "Nova's own words are not text to send again");
        }
        let mut said = vec![sent(asked.clone(), true)];
        assert!(!unsent_goal(&mut said) && said[0].text.is_empty() && !said[0].keep, "a goal another chat set is told to that chat");
        assert!(!unsent_goal(&mut [sent(String::new(), false), sent("hello".into(), false)]), "a round is dropped, not typed");
    }

    #[test]
    fn a_waiting_report_is_read_before_its_turn_is_judged() {
        let call = |caller: &str, tool: &str| calls::Call { caller: caller.into(), tool: tool.into(), args: Default::default(), reply: channel().0, gate: Default::default() };
        let calling = VecDeque::from([call("a", calls::TIME), call("b", goal::TOOL)]);
        assert!(unread_report(&calling, "b") && !unread_report(&calling, "a") && !unread_report(&VecDeque::new(), "b"));
    }

    #[test]
    fn alerts_fire_on_permission_and_on_a_finished_turn() {
        use Status::*;
        assert_eq!(alert_for(Working, NeedsPermission, false), Some(Alert::Permission));
        assert_eq!(alert_for(NeedsPermission, NeedsPermission, true), None);
        assert_eq!(alert_for(Working, Waiting, true), Some(Alert::Finished));
        assert_eq!(alert_for(NeedsPermission, Error, true), Some(Alert::Failed));
        assert_eq!(alert_for(Working, Done, false), None, "subagents finishing stay quiet");
        assert_eq!(alert_for(Waiting, Done, true), None, "a session already idle is not news");
        assert_eq!(alert_for(NeedsPermission, Working, true), None);
    }

    #[test]
    fn subagents_and_agents_the_user_did_not_start_can_be_kept_quiet() {
        let mut store = Store::default();
        for (id, source) in [("mine", Source::Spawned), ("terminal", Source::External), ("script", Source::External), ("nested", Source::External)] {
            store.apply(id, AgentEvent::Init { source, folder: "/w".into(), model: "m".into(), mode: String::new() });
        }
        store.apply("mine", AgentEvent::Subagent { id: "sub".into(), title: "look".into(), model: None });
        store.apply_line("mine", &serde_json::json!({"type": "user", "entrypoint": "sdk-cli", "promptSource": "sdk", "message": {"content": "go"}}));
        store.apply_line("terminal", &serde_json::json!({"type": "user", "entrypoint": "cli", "promptSource": "typed", "message": {"content": "go"}}));
        store.apply_line("script", &serde_json::json!({"type": "user", "entrypoint": "sdk-cli", "promptSource": "sdk", "message": {"content": "go"}}));
        store.apply_line("nested", &serde_json::json!({"type": "derived-from", "sessions": [{"id": "x", "via": "subprocess"}]}));
        let told = |c: &Config, id: &str, called: bool| {
            let a = store.get(id).unwrap();
            Told::new(toast::Kind::Finished, a, store.get(root_of(&store, id)).unwrap(), called).wanted(c)
        };
        let on = Config::default();
        assert!(["mine", "sub", "terminal", "script", "nested"].iter().all(|id| told(&on, id, false)), "everything notifies until it is switched off");
        let quiet = Config { alert_scripted: false, ..Config::default() };
        assert_eq!(["mine", "sub", "terminal", "script", "nested"].map(|id| told(&quiet, id, false)), [true, true, true, false, false]);
        assert!(!told(&quiet, "mine", true), "a chat another chat started");
        let quiet = Config { alert_subagents: false, ..Config::default() };
        assert!(told(&quiet, "mine", false) && !told(&quiet, "sub", false));
    }

    #[test]
    fn switching_a_notification_off_takes_back_the_ones_already_sent() {
        let sent = |kind, sub, scripted| Told { kind, sub, scripted };
        let mut toasted = Toasted::from([
            (("mine".into(), "finished"), sent(toast::Kind::Finished, false, false)),
            (("mine".into(), "permission"), sent(toast::Kind::Permission, true, false)),
            (("script".into(), "finished"), sent(toast::Kind::Finished, false, true)),
        ]);
        let mut c = Config::default();
        assert!(unwanted(&mut toasted, &c).is_empty(), "everything is on");
        c.alert_scripted = false;
        assert_eq!(unwanted(&mut toasted, &c), [("script".to_string(), "finished")]);
        c.alert_subagents = false;
        assert_eq!(unwanted(&mut toasted, &c), [("mine".to_string(), "permission")]);
        c.notifications = false;
        assert_eq!(unwanted(&mut toasted, &c), [("mine".to_string(), "finished")]);
        assert!(toasted.is_empty());
    }

    #[test]
    fn a_skipped_kind_of_notification_is_not_wanted() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: "m".into(), mode: String::new() });
        let all = Config::default();
        let mut told = |c: &Config, alert: Alert, tool: &str| {
            let ask = agents::Permission { request_id: "r".into(), tool: tool.into(), description: String::new(), input: Value::Null, tool_use: "t".into(), suggestions: Default::default() };
            store.apply("a", AgentEvent::Permission(Some(ask).filter(|_| !tool.is_empty())));
            let a = store.get("a").unwrap();
            Told::new(toast::kind(alert, a), a, a, false).wanted(c)
        };
        let cases = [
            (Alert::Permission, "Bash", Config { alert_permission: false, ..all.clone() }),
            (Alert::Permission, "AskUserQuestion", Config { alert_question: false, ..all.clone() }),
            (Alert::Permission, "Elicitation", Config { alert_question: false, ..all.clone() }),
            (Alert::Permission, "ExitPlanMode", Config { alert_plan: false, ..all.clone() }),
            (Alert::Finished, "", Config { alert_finished: false, ..all.clone() }),
            (Alert::Failed, "", Config { alert_failed: false, ..all.clone() }),
        ];
        for (i, (alert, tool, _)) in cases.iter().enumerate() {
            assert!(told(&all, *alert, tool) && !told(&Config { notifications: false, ..all.clone() }, *alert, tool));
            for (k, (.., skip)) in cases.iter().enumerate() {
                assert_eq!(told(skip, *alert, tool), *skip != cases[i].2, "{tool} {i} {k}");
            }
        }
    }

    #[test]
    fn a_goal_that_ends_late_is_told_then_and_not_on_a_later_turn() {
        let mut g = goal::Goal::new("tests pass");
        let mut fired = vec![("a".to_string(), Alert::Finished)];
        goals_fired(&HashMap::from([("a".to_string(), g.clone())]), &mut fired);
        assert!(fired.is_empty(), "a round stays quiet");
        g.lapse();
        let mut goals = HashMap::from([("a".to_string(), g)]);
        goals_fired(&goals, &mut fired);
        assert!(fired == [("a".to_string(), Alert::Finished)], "the pause is told without a new turn");
        assert!(goals.get_mut("a").unwrap().news().is_some());
        fired.clear();
        goals_fired(&goals, &mut fired);
        assert!(fired.is_empty());
    }

    #[test]
    fn a_task_that_ended_or_a_waiting_message_means_another_turn() {
        use serde_json::json;
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Text(Message { user: true, text: "fix the typo".into(), id: Some("u1".into()), unread: true, ..Default::default() }));
        let ahead = |store: &Store, line: serde_json::Value, tasks| turn_ahead(store.get("a").unwrap(), &line, tasks);
        let result = json!({"type": "result", "subtype": "success"});
        assert_eq!(ahead(&store, result.clone(), 0), Some(true));
        assert_eq!(ahead(&store, json!({"type": "result", "subtype": "success", "user_message_uuids": ["u1"]}), 0), None, "this turn answered it");
        let tasks = |n: usize| json!({"type": "system", "subtype": "background_tasks_changed", "tasks": vec![json!({}); n]});
        assert_eq!((ahead(&store, tasks(0), 1), ahead(&store, tasks(2), 1)), (Some(true), None));
        assert_eq!(ahead(&store, json!({"type": "system", "subtype": "init"}), 0), Some(false));
        store.apply("a", AgentEvent::Read(Vec::new()));
        assert_eq!(ahead(&store, result, 0), None);
    }

    #[test]
    fn usage_alerts_stay_in_the_app_when_notifications_are_off() {
        let on = Config::default();
        let off = Config { notifications: false, ..Config::default() };
        assert!(!usage_in_app(false, &on), "an unseen window gets a Windows toast");
        assert!(usage_in_app(false, &off) && usage_in_app(true, &on), "with Notifications off, or the window in front, it is an in-app notice");
    }

    #[test]
    fn a_chat_rests_after_its_whole_idle_time_and_any_work_starts_it_over() {
        let (mut since, start, after) = (HashMap::new(), Instant::now(), Duration::from_secs(300));
        let mut at = |idle: &[&str], secs: u64| rested(&mut since, idle.iter().map(|s| s.to_string()).collect(), start + Duration::from_secs(secs), after);
        assert!(at(&["a", "b"], 0).is_empty());
        assert!(at(&["a"], 200).is_empty(), "b works again");
        assert_eq!(at(&["a", "b"], 300), ["a"], "b starts over");
        assert!(at(&["b"], 599).is_empty());
        assert_eq!(at(&["b"], 600), ["b"]);
    }

    #[test]
    fn a_start_lasts_until_the_first_turn_begins() {
        let line = |t: &str, sub: &str| serde_json::json!({"type": t, "subtype": sub});
        assert!([line("system", "hook_started"), line("system", "hook_response"), line("control_response", "")].iter().all(|l| !turn_began(l)));
        assert!([line("system", "init"), line("stream_event", ""), line("assistant", ""), line("result", "success")].iter().all(turn_began));
    }

    #[test]
    fn node_ids_are_stable_and_never_the_root() {
        assert_eq!(node_id("bar:1"), node_id("bar:1"));
        assert_ne!(node_id("bar:1"), node_id("bar:2"));
        assert_ne!(node_id(""), NodeId(0));
    }
}
