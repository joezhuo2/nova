#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod agents;
mod app;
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
mod events;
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
#[cfg(windows)]
mod pilot;
#[cfg(windows)]
mod pill;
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
#[cfg(windows)]
mod habits;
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
mod util;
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
use std::time::{Duration, Instant, SystemTime};
use toast::Alert;
use util::lock;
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

const CALM_FRAME: Duration = Duration::from_millis(250);
const INPUT_ACTIVE: Duration = Duration::from_millis(1500);
const POLL_SOON: Duration = Duration::from_millis(100);
const CALLS_WAIT: Duration = Duration::from_millis(50);
const HIDDEN_CHECK: Duration = Duration::from_secs(20);
const PUMP_LATE: Duration = Duration::from_millis(100);
const UPDATE_EVERY: Duration = Duration::from_secs(6 * 3600);
const TRIM_SETTLED: Duration = Duration::from_secs(8);
const TRIM_UNFOCUSED: Duration = Duration::from_secs(30);
const TRIM_IDLE: Duration = Duration::from_secs(60);
const OPEN_WAIT: Duration = Duration::from_secs(30);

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

fn rested(since: &mut HashMap<String, Instant>, idle: Vec<String>, now: Instant, after: Duration) -> Vec<String> {
    since.retain(|id, _| idle.contains(id));
    let over: Vec<String> = idle.into_iter().filter(|id| now.duration_since(*since.entry(id.clone()).or_insert(now)) >= after).collect();
    since.retain(|id, _| !over.contains(id));
    over
}

fn owes(a: &Agent, live: bool, owed: bool) -> bool {
    a.busy() || (live && (owed || !a.tasks.is_empty()))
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
    events: events::Events,
    clouds: HashMap<String, String>,
    #[cfg(windows)]
    pilot_key: String,
    #[cfg(windows)]
    flight: Option<pilot::Flight>,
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
    quoted: bool,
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
            events: Default::default(),
            clouds: HashMap::new(),
            #[cfg(windows)]
            pilot_key: String::new(),
            #[cfg(windows)]
            flight: None,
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
            quoted: false,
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
            for (id, by) in &s.shell.team.called {
                s.store.called.entry(id.clone()).or_insert_with(|| by.clone());
            }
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
    fn a_thread_owes_a_report_while_it_works_is_on_hold_or_watches_in_the_background() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        let owes = |store: &Store, live: bool, owed: bool| super::owes(store.get("a").unwrap(), live, owed);
        store.agents[0].status = Status::Waiting;
        assert!(!owes(&store, true, false), "nothing more comes from it");
        assert!(owes(&store, true, true) && !owes(&store, false, true));
        store.agents[0].tasks.push(Default::default());
        assert!(owes(&store, true, false), "a watcher still runs after the result was given");
        assert!(!owes(&store, false, false), "its process is gone, and the watcher with it");
        store.agents[0].status = Status::Working;
        assert!(owes(&store, false, false));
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
