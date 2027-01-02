use crate::util::lock;
use std::collections::BTreeMap;
use crate::privacy;
use crate::remote::{Host, Remote};
use crate::schedule::Schedule;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use toml::{Table, Value};

const RECENT_MAX: usize = 8;
const QUIET: &str = "22:00-07:00";
pub static DEMO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub const HOTKEYS: [(&str, &str, &str); 62 + 2 * cfg!(windows) as usize] = [
    ("allow", "Allow", "Ctrl+Y"),
    ("deny", "Deny", "Ctrl+N"),
    ("stop", "Stop agent", "Ctrl+."),
    ("pin", "Pin chat", "Ctrl+P"),
    ("export", "Export transcript", "Ctrl+E"),
    ("remote", "Remote control on or off", "Alt+R"),
    ("handoff", "Hand this chat off to a fresh one", "Alt+G"),
    ("chrome", "Claude in Chrome on or off", "Alt+B"),
    ("dictate", "Dictate with the microphone", "Alt+V"),
    ("talk", "Voice chat on or off", "Alt+Shift+V"),
    ("cloud", "Send a prompt to a new cloud session", "Alt+K"),
    ("teleport", "Teleport a cloud session into a local chat", "Alt+T"),
    ("dispatch", "Dispatch from phone on or off", "Alt+D"),
    ("messages", "Messages tab", "Ctrl+1"),
    ("tools", "Tool calls tab", "Ctrl+2"),
    ("files", "Files tab", "Ctrl+3"),
    ("diff", "Diff tab", "Ctrl+4"),
    ("terminal", "Terminal tab", "Ctrl+5"),
    ("preview", "Open or close the preview", "Ctrl+6"),
    #[cfg(windows)]
    ("markup", "Mark up the page in the preview on or off", "Alt+A"),
    ("context", "Context tab", "Ctrl+7"),
    ("next_tab", "Next tab", "Ctrl+Tab"),
    ("prev_tab", "Previous tab", "Ctrl+Shift+Tab"),
    ("save", "Save the open file", "Ctrl+S"),
    ("fold", "Show or hide the open card's history", "Alt+Z"),
    ("focus", "Focus mode: the open chat fills the window", "Alt+O"),
    ("next_agent", "Select the next agent in the scene", "Alt+N"),
    ("prev_agent", "Select the previous agent in the scene", "Alt+Shift+N"),
    ("peek", "Hold on a strand to peek at its chat", "Space"),
    ("model", "Next model", "Alt+M"),
    ("effort", "Next effort", "Alt+E"),
    ("mode", "Next permission mode", "Alt+P"),
    ("folder", "Next recent folder", "Alt+F"),
    ("workflow", "Use the bar's model, not the workflow rule", "Alt+W"),
    ("coordinate", "Start a new coordinator chat for the project", "Alt+L"),
    ("settings", "Settings", "Ctrl+,"),
    ("palette", "Command palette", "Ctrl+K"),
    ("sessions", "Session list", "Ctrl+B"),
    ("tasks", "Background tasks", "Ctrl+J"),
    ("needs", "Open the next agent that needs you", "Alt+U"),
    ("tips", "Hover tooltips on or off", "Alt+H"),
    ("layout", "Switch between the Orbit, Console and Vault layouts", "Alt+Shift+O"),
    ("theme", "Switch Console between dark and light", "Alt+Shift+T"),
    ("privacy", "Hide private details always, or not", "Alt+Shift+P"),
    ("zoom_in", "Zoom in (Console)", "Ctrl+="),
    ("zoom_out", "Zoom out (Console)", "Ctrl+-"),
    ("zoom_reset", "Zoom back to 100% (Console)", "Ctrl+0"),
    ("back", "Previous chat you had open (Console)", "Ctrl+Left"),
    ("forward", "Next chat you had open (Console)", "Ctrl+Right"),
    ("reopen", "Reopen the chat you closed last (Console)", "Ctrl+Shift+T"),
    ("close", "Close the card in focus", "Ctrl+W"),
    ("close_all", "Close every open card", "Ctrl+Shift+W"),
    ("show", "Show or hide Nova from anywhere", "Ctrl+Alt+N"),
    ("quick", "Start a chat from anywhere", "Ctrl+Alt+Space"),
    #[cfg(windows)]
    ("pilot", "Hold and say what to do on your computer, from anywhere (needs Computer use)", "Ctrl+Alt+V"),
    ("auto_fix", "Auto-fix CI on or off", "Alt+Shift+F"),
    ("auto_merge", "Auto-merge when green on or off", "Alt+Shift+M"),
    ("auto_comments", "Auto-send review comments on or off", "Alt+Shift+C"),
    ("comments", "Address review comments", "Alt+C"),
    ("review", "Review (/review)", "Alt+Shift+R"),
    ("security", "Security review (/security-review)", "Alt+Shift+S"),
    ("editor", "Write the message in your editor", "Ctrl+G"),
    ("stash", "Put the draft aside or bring it back", "Ctrl+Shift+S"),
    ("quote", "Reply to the selected text of a message", "Alt+Q"),
];

pub const CLAUDE_MODELS: [(&str, &str); 4] = [("Fable 5.2", "claude-fable-5-2"), ("Opus 5.5", "claude-opus-5-5"), ("Sonnet 5.5", "claude-sonnet-5-5"), ("Haiku 5.5", "claude-haiku-5-5")];

/// Whether the plan of the model's own provider can pick `model`: Claude `subscriptionType` or Codex `chatgpt_plan_type`; an unknown plan allows everything.
pub fn plan_allows(plan: Option<&str>, model: &str) -> bool {
    match (plan, model.strip_prefix("codex:")) {
        (Some("free" | "go"), Some(slug)) => slug.starts_with("gpt-6-luna"),
        (Some("pro"), None) => !model.starts_with("claude-fable"),
        _ => true,
    }
}

pub fn plan_name(plan: &str) -> String {
    if privacy::on() {
        return privacy::HIDDEN.into();
    }
    match plan {
        "prolite" => "Pro".into(),
        "promax" => "Pro Max".into(),
        "edu" | "education" => "Edu".into(),
        "ent26" | "hc" => "Enterprise".into(),
        _ => {
            let words = plan.replace('_', " ");
            let mut c = words.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        }
    }
}

pub const FRAME_RATES: [(&str, &str); 6] = [("15 fps", "15"), ("30 fps", "30"), ("60 fps", "60"), ("120 fps", "120"), ("240 fps", "240"), ("Adaptive", "adaptive")];
pub const THEMES: [(&str, &str); 3] = [("Dark", "dark"), ("Light", "light"), ("Follow system", "system")];
pub const LAYOUTS: [(&str, &str); 3] = [("Orbit", "orbit"), ("Console", "console"), ("Vault", "vault")];
pub const STAR_DENSITIES: [(&str, &str); 3] = [("Low", "low"), ("Medium", "medium"), ("High", "high")];

pub fn next_layout(now: &str) -> &'static str {
    let at = LAYOUTS.iter().position(|l| l.1 == now).unwrap_or(0);
    LAYOUTS[(at + 1) % LAYOUTS.len()].1
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub providers: Vec<String>,
    pub models: Vec<(String, String)>,
    pub hidden_models: Vec<String>,
    pub model: String,
    pub effort: String,
    pub mode: String,
    pub folder: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub folder_order: Vec<PathBuf>,
    pub merged_folders: Vec<(PathBuf, PathBuf)>,
    pub notifications: bool,
    pub alert_permission: bool,
    pub alert_question: bool,
    pub alert_plan: bool,
    pub alert_finished: bool,
    pub alert_failed: bool,
    pub alert_limit: bool,
    pub alert_updates: bool,
    pub alert_running: bool,
    pub alert_subagents: bool,
    pub alert_scripted: bool,
    pub reduced_motion: Option<bool>,
    pub frame_rate: String,
    pub alert_sound: bool,
    pub tray_notice: bool,
    pub auto_update: bool,
    pub install_updates: bool,
    pub hover_tips: bool,
    pub diff_split: bool,
    pub vim: bool,
    pub tools_in_messages: bool,
    pub expand_steps: bool,
    pub cost_estimate: bool,
    pub fade_minutes: u32,
    pub empty_hint: bool,
    pub cursor_trail: bool,
    pub bend_space: bool,
    pub bend_strands: bool,
    pub open_on_send: bool,
    pub links_in_preview: bool,
    pub preview_share: f32,
    pub blinking_stars: bool,
    pub star_density: String,
    pub privacy: String,
    pub keep_awake: bool,
    pub quiet_fullscreen: bool,
    pub quiet_hours: String,
    pub quiet_kept: String,
    pub max_strands: u32,
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
    pub hotkeys: BTreeMap<String, String>,
    pub strand_colors: BTreeMap<String, u32>,
    pub worktree: bool,
    pub thinking: bool,
    pub fast_mode: bool,
    pub persistent: bool,
    pub eco: bool,
    pub feather: bool,
    pub ultracode: bool,
    pub run_size: u32,
    pub heavy_places: u32,
    pub idle_end: u32,
    pub cpu_limit: u32,
    pub auto_ultracode: bool,
    pub build_standards: bool,
    pub thread_eco: bool,
    pub standards_off: Vec<String>,
    pub design_on: bool,
    pub design: crate::design::Fields,
    pub idle_cpu: f64,
    pub idle_memory: f64,
    pub last_mode: String,
    pub role: String,
    pub bar_pins: Vec<String>,
    pub dashboard: Vec<String>,
    pub system_details: bool,
    pub chrome: bool,
    pub open_chrome: bool,
    pub wide_context: bool,
    pub compact_early: Option<bool>,
    pub max_turns: u32,
    pub max_budget: u32,
    pub append_prompt: String,
    pub over: Vec<(PathBuf, String)>,
    pub message_pins: Vec<(String, String)>,
    pub ping_words: String,
    pub second_opinion: bool,
    pub second_model: String,
    pub add_dirs: Vec<PathBuf>,
    pub account: Option<String>,
    pub logins: BTreeMap<String, String>,
    pub switch_on_limit: bool,
    pub switch_login: bool,
    pub provider_order: Vec<String>,
    pub step_text: String,
    pub terminal_shell: String,
    pub voice: crate::voice::Setup,
    pub file_editor: String,
    pub catch_up: bool,
    pub schedules: Vec<Schedule>,
    pub remotes: Vec<Host>,
    pub servers: Vec<crate::local::Server>,
    pub auto_fix: bool,
    pub auto_merge: bool,
    pub auto_comments: bool,
    pub merge_method: String,
    pub suggestions: bool,
    pub usage_rings: String,
    pub rings_shown: String,
    pub usage_numbers: bool,
    pub usage_letters: bool,
    pub usage_alerts: bool,
    pub dispatch: Option<PathBuf>,
    pub dispatch_all: bool,
    pub remote_default: bool,
    pub remote_scope: String,
    pub remote_folders: Vec<PathBuf>,
    pub projects_parent: Option<PathBuf>,
    pub projects: Vec<Project>,
    pub calls: bool,
    pub status_channel: bool,
    pub shared_memory: bool,
    pub lessons: bool,
    pub accept_lessons: bool,
    pub notes_folder: Option<PathBuf>,
    pub notes_never: Vec<PathBuf>,
    pub vault_hidden: Vec<PathBuf>,
    pub notes_auto: bool,
    pub unified_instructions: bool,
    pub artifacts: bool,
    pub timeline: bool,
    pub estimates: bool,
    pub computer: bool,
    pub share: bool,
    pub continue_on_reset: bool,
    pub starred: Vec<String>,
    pub archived: Vec<String>,
    pub archived_folders: Vec<(PathBuf, u64)>,
    pub group_sessions: bool,
    pub layout: String,
    pub theme: String,
    pub zoom: u32,
    pub first_run: bool,
    pub workflows: Vec<crate::workflows::Rule>,
}

const MOST_THREADS: usize = 100;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Project {
    pub name: String,
    pub folder: PathBuf,
    pub folders: Vec<PathBuf>,
    pub pinned: Vec<PathBuf>,
    pub model: String,
    pub effort: String,
    pub mode: String,
    pub paused: bool,
    pub coordinator: String,
    pub threads: Vec<Thread>,
    pub design_off: bool,
    pub design_file: String,
    pub design: crate::design::Fields,
    pub notes: Option<PathBuf>,
    pub budget: [String; 2],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Thread {
    pub id: String,
    pub title: String,
    pub resolved: bool,
}

impl Project {
    pub fn own_design(&self) -> bool {
        !self.design_file.is_empty() || self.design.iter().any(|v| !v.is_empty())
    }

    pub fn has(&self, id: &str) -> bool {
        !id.is_empty() && (self.coordinator == id || self.threads.iter().any(|t| t.id == id))
    }

    pub fn add_thread(&mut self, id: &str, title: &str) {
        self.threads.push(Thread { id: id.into(), title: title.into(), resolved: false });
        if self.threads.len() > MOST_THREADS {
            self.threads.remove(self.threads.iter().position(|t| t.resolved).unwrap_or(0));
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            providers: Vec::new(),
            hidden_models: Vec::new(),
            models: CLAUDE_MODELS.iter().map(|m| (m.1.to_string(), m.0.to_string())).collect(),
            model: "claude-fable-5-2".into(),
            effort: "high".into(),
            mode: "auto".into(),
            folder: None,
            recent: Vec::new(),
            folder_order: Vec::new(),
            merged_folders: Vec::new(),
            notifications: true,
            alert_permission: true,
            alert_question: true,
            alert_plan: true,
            alert_finished: true,
            alert_failed: true,
            alert_limit: true,
            alert_updates: true,
            alert_running: true,
            alert_subagents: true,
            alert_scripted: true,
            reduced_motion: None,
            frame_rate: "adaptive".into(),
            alert_sound: true,
            tray_notice: false,
            auto_update: true,
            install_updates: true,
            hover_tips: true,
            diff_split: false,
            vim: false,
            tools_in_messages: true,
            expand_steps: true,
            cost_estimate: false,
            fade_minutes: 10,
            empty_hint: true,
            cursor_trail: true,
            bend_space: true,
            bend_strands: true,
            open_on_send: true,
            links_in_preview: true,
            preview_share: 0.5,
            blinking_stars: true,
            star_density: "medium".into(),
            privacy: privacy::DEFAULT.into(),
            keep_awake: false,
            quiet_fullscreen: false,
            quiet_hours: String::new(),
            quiet_kept: String::new(),
            max_strands: 0,
            window: None,
            maximized: false,
            hotkeys: BTreeMap::new(),
            strand_colors: BTreeMap::new(),
            worktree: false,
            thinking: false,
            fast_mode: false,
            persistent: false,
            eco: false,
            feather: false,
            ultracode: false,
            run_size: RUN_SIZE,
            heavy_places: crate::joint::PLACES,
            idle_end: IDLE_END,
            cpu_limit: 0,
            auto_ultracode: false,
            build_standards: false,
            thread_eco: true,
            standards_off: Vec::new(),
            design_on: false,
            design: Default::default(),
            idle_cpu: IDLE_CPU,
            idle_memory: 0.0,
            last_mode: String::new(),
            role: String::new(),
            bar_pins: Vec::new(),
            dashboard: crate::ui::bar::dashboard::every(),
            system_details: false,
            chrome: false,
            open_chrome: false,
            wide_context: true,
            compact_early: None,
            max_turns: 0,
            max_budget: 0,
            append_prompt: String::new(),
            over: Vec::new(),
            message_pins: Vec::new(),
            ping_words: String::new(),
            second_opinion: false,
            second_model: String::new(),
            add_dirs: Vec::new(),
            account: None,
            logins: BTreeMap::new(),
            switch_on_limit: false,
            switch_login: false,
            provider_order: Vec::new(),
            step_text: "auto".into(),
            terminal_shell: String::new(),
            voice: crate::voice::Setup::default(),
            file_editor: "system".into(),
            catch_up: false,
            schedules: Vec::new(),
            remotes: Vec::new(),
            servers: Vec::new(),
            auto_fix: false,
            auto_merge: false,
            auto_comments: false,
            merge_method: "squash".into(),
            suggestions: false,
            usage_rings: "side".into(),
            rings_shown: String::new(),
            usage_numbers: true,
            usage_letters: true,
            usage_alerts: true,
            dispatch: None,
            dispatch_all: false,
            remote_default: false,
            remote_scope: "all".into(),
            remote_folders: Vec::new(),
            projects_parent: None,
            projects: Vec::new(),
            calls: false,
            status_channel: false,
            shared_memory: false,
            lessons: false,
            accept_lessons: false,
            notes_folder: None,
            notes_never: Vec::new(),
            vault_hidden: Vec::new(),
            notes_auto: false,
            unified_instructions: false,
            artifacts: false,
            timeline: false,
            estimates: false,
            computer: false,
            share: false,
            continue_on_reset: false,
            starred: Vec::new(),
            archived: Vec::new(),
            archived_folders: Vec::new(),
            group_sessions: false,
            layout: "orbit".into(),
            theme: "dark".into(),
            zoom: 100,
            first_run: false,
            workflows: Vec::new(),
        }
    }
}

pub const COMPACT_AT: u64 = 400_000;
pub const IDLE_END: u32 = 5;
const PINNED_CHARS: usize = 400;
const PINNED_MOST: usize = 200;
pub const WORK_MODES: [(&str, &str); 5] = [("Fast", "fast"), ("Persistent", "persistent"), ("Eco", "eco"), ("Feather", "feather"), ("Ultracode", crate::modes::ULTRACODE)];
pub const RUN_SIZE: u32 = 10;
pub const IDLE_CPU: f64 = 1.0;
pub const REMOTE_SCOPES: [(&str, &str); 3] = [("All folders", "all"), ("Only these", "only"), ("All except these", "except")];
pub const NO_MODE: &str = "none";

pub const DIR_UNSET: &str = if cfg!(windows) { "APPDATA is not set" } else { "HOME is not set" };

pub fn dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir().map(|h| h.join("Library").join("Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|d| d.is_absolute()).or_else(|| Some(std::env::home_dir()?.join(".config")));
    base.map(|d| d.join("nova"))
}

pub fn own_file(name: impl AsRef<Path>) -> Option<PathBuf> {
    dir().filter(|_| !cfg!(test)).map(|d| d.join(name))
}

pub fn config_path() -> Option<PathBuf> {
    dir().map(|d| d.join("config.toml"))
}

pub fn freeze(path: &Path) {
    lock(&UNREAD).push(path.into());
}

static TROUBLE: Mutex<Vec<String>> = Mutex::new(Vec::new());
static UNREAD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub fn trouble() -> Option<String> {
    let mut all = lock(&TROUBLE);
    (!all.is_empty()).then(|| all.remove(0))
}

fn tell_trouble(said: String) {
    crate::crash::log(&said);
    let mut all = lock(&TROUBLE);
    if !all.contains(&said) {
        all.push(said);
    }
}

/// The text of a settings file, or None when there is none. A damaged file is copied aside before anything can overwrite it.
pub fn read_kept(path: &Path, good: impl Fn(&str) -> bool) -> Option<String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            lock(&UNREAD).push(path.into());
            tell_trouble(format!("Nova could not read {name} ({e}), so its settings are not used and changes to them are not saved. Close what blocks the file and restart Nova"));
            return Some(String::new());
        }
    };
    let whole = std::str::from_utf8(&bytes).is_ok_and(&good);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if !whole {
        let bad = path.with_file_name(format!("{name}.bad"));
        if std::fs::copy(path, &bad).is_err() {
            lock(&UNREAD).push(path.into());
        }
        tell_trouble(format!("{name} is damaged, so Nova uses only what it could read. The old file is kept as {name}.bad"));
    }
    Some(text)
}

/// Replaces a file in one step, so a crash or a full disk leaves the old one.
pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    if lock(&UNREAD).iter().any(|p| p == path) {
        return Err(std::io::Error::other("the file could not be read at start"));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    static PARTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let nth = PARTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = path.with_file_name(format!("{}.{}-{nth}.part", path.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let mut wrote = std::fs::File::create(&part).and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()).and_then(|()| f.sync_all()));
    if wrote.is_ok() {
        for wait in [0, 20, 100] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            wrote = std::fs::rename(&part, &path);
            if wrote.is_ok() {
                break;
            }
        }
    }
    wrote.inspect_err(|_| _ = std::fs::remove_file(&part))
}

#[derive(Default)]
struct Saves {
    due: Vec<(PathBuf, String)>,
    writing: bool,
    begun: bool,
}

static SAVES: (Mutex<Saves>, std::sync::Condvar) = (Mutex::new(Saves { due: Vec::new(), writing: false, begun: false }), std::sync::Condvar::new());

fn write_saves() {
    let (saves, changed) = &SAVES;
    loop {
        let mut s = lock(saves);
        while s.due.is_empty() {
            s = changed.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        let (path, text) = s.due.remove(0);
        s.writing = true;
        drop(s);
        if let Err(e) = write_whole(&path, &text) {
            tell_trouble(format!("Could not save {}: {e}", path.file_name().unwrap_or_default().to_string_lossy()));
        }
        lock(saves).writing = false;
        changed.notify_all();
    }
}

/// Saves on a thread of its own, since a busy disk can hold a write for seconds; of several texts for one file the last one is written.
pub fn save_whole(path: &Path, text: &str) {
    let (saves, changed) = &SAVES;
    let mut s = lock(saves);
    if !std::mem::replace(&mut s.begun, true) {
        std::thread::spawn(write_saves);
    }
    match s.due.iter_mut().find(|d| d.0 == path) {
        Some(d) => d.1 = text.into(),
        None => s.due.push((path.into(), text.into())),
    }
    changed.notify_all();
}

/// Waits until everything given to `save_whole` is on disk, for the way out.
pub fn finish_saves() {
    let (saves, changed) = &SAVES;
    let busy = |s: &mut Saves| s.writing || !s.due.is_empty();
    drop(changed.wait_timeout_while(lock(saves), std::time::Duration::from_secs(20), busy));
}

fn kept(text: Option<&str>) -> Config {
    let lost = text.is_some_and(|t| t.trim().is_empty() || t.parse::<Table>().is_err());
    let c = parse(text.unwrap_or_default());
    if lost { Config { mode: "default".into(), ..c } } else { c }
}

fn parse(text: &str) -> Config {
    let mut c = Config::default();
    let Ok(t) = text.parse::<Table>() else { return c };
    let text_of = |k: &str| t.get(k).and_then(Value::as_str).map(str::to_owned);
    c.model = text_of("model").unwrap_or(c.model);
    c.effort = text_of("effort").unwrap_or(c.effort);
    c.mode = text_of("mode").unwrap_or(c.mode);
    c.folder = text_of("folder").map(PathBuf::from);
    c.dispatch = text_of("dispatch").map(PathBuf::from);
    c.dispatch_all = t.get("dispatch_all").and_then(Value::as_bool).unwrap_or(false);
    c.projects_parent = text_of("projects_parent").map(PathBuf::from);
    c.remote_scope = text_of("remote_scope").filter(|s| REMOTE_SCOPES.iter().any(|x| x.1 == s)).unwrap_or(c.remote_scope);
    c.remote_folders = t.get("remote_folders").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).collect();
    c.folder_order = t.get("folder_order").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).collect();
    c.merged_folders = t.get("merged_folders").and_then(Value::as_array).into_iter().flatten().filter_map(|m| Some((m.get(0)?.as_str()?.into(), m.get(1)?.as_str()?.into()))).collect();
    if let Some(list) = t.get("recent").and_then(Value::as_array) {
        c.recent = list.iter().filter_map(Value::as_str).map(PathBuf::from).take(RECENT_MAX).collect();
    }
    let flag = |k: &str, default| t.get(k).and_then(Value::as_bool).unwrap_or(default);
    let (asks, ends) = (flag("alert_permission", true), flag("alert_finished", true));
    c.notifications = flag("notifications", asks || ends);
    let old = !t.contains_key("notifications") && !asks && !ends;
    (c.alert_permission, c.alert_question, c.alert_plan) = (asks || old, flag("alert_question", asks || old), flag("alert_plan", asks || old));
    (c.alert_finished, c.alert_failed) = (ends || old, flag("alert_failed", ends || old));
    (c.alert_limit, c.alert_updates, c.alert_running) = (flag("alert_limit", true), flag("alert_updates", true), flag("alert_running", true));
    c.maximized = flag("maximized", false);
    c.reduced_motion = t.get("reduced_motion").and_then(Value::as_bool);
    (c.alert_sound, c.tray_notice) = (flag("alert_sound", true), flag("tray_notice", false));
    // adaptive_frame_rate = false drew at the display's rate, which 240 fps now does on any display up to 240 Hz
    let old = t.get("adaptive_frame_rate").and_then(Value::as_bool).map(|on| if on { "adaptive" } else { "240" }.to_string());
    c.frame_rate = text_of("frame_rate").filter(|r| FRAME_RATES.iter().any(|x| x.1 == r)).or(old).unwrap_or(c.frame_rate);
    (c.auto_update, c.hover_tips, c.diff_split, c.vim) = (flag("auto_update", true), flag("hover_tips", true), flag("diff_split", false), flag("vim_keys", false));
    c.install_updates = flag("install_updates", true);
    c.tools_in_messages = flag("tools_in_messages", true);
    c.expand_steps = flag("expand_steps", true);
    c.cost_estimate = flag("cost_estimate", false);
    let numbers: Option<Vec<i32>> = t.get("window").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_integer()?.try_into().ok()).collect());
    c.fade_minutes = t.get("fade_minutes").and_then(Value::as_integer).and_then(|n| n.try_into().ok()).unwrap_or(c.fade_minutes);
    c.max_strands = t.get("max_strands").and_then(Value::as_integer).and_then(|n| n.try_into().ok()).unwrap_or(0);
    (c.empty_hint, c.cursor_trail) = (flag("empty_hint", true), flag("cursor_trail", true));
    (c.bend_space, c.bend_strands, c.open_on_send) = (flag("bend_space", true), flag("bend_strands", true), flag("open_on_send", true));
    c.blinking_stars = flag("blinking_stars", true);
    c.star_density = text_of("star_density").filter(|d| STAR_DENSITIES.iter().any(|x| x.1 == d)).unwrap_or(c.star_density);
    c.keep_awake = flag("keep_awake", false);
    c.quiet_fullscreen = flag("quiet_fullscreen", false);
    c.privacy = text_of("privacy").filter(|m| privacy::MODES.iter().any(|x| x.1 == m)).unwrap_or(c.privacy);
    (c.alert_subagents, c.alert_scripted) = (flag("alert_subagents", true), flag("alert_scripted", true));
    [c.quiet_hours, c.quiet_kept] = ["quiet_hours", "quiet_kept"].map(|k| text_of(k).filter(|h| crate::toast::hours(h).is_some()).unwrap_or_default());
    c.window = numbers.and_then(|n| n.try_into().ok());
    let keys = t.get("hotkeys").and_then(Value::as_table).into_iter().flatten();
    (c.worktree, c.fast_mode, c.wide_context, c.persistent, c.eco, c.feather) = (flag("worktree", false), flag("fast_mode", false), flag("wide_context", true), flag("persistent", false), flag("eco", false), flag("feather", false));
    (c.ultracode, c.auto_ultracode) = (flag("ultracode", false), flag("auto_ultracode", false));
    c.heavy_places = t.get("heavy_places").and_then(Value::as_integer).and_then(|n| n.try_into().ok()).filter(|n| *n > 0).unwrap_or(crate::joint::PLACES);
    c.idle_end = t.get("idle_end").and_then(Value::as_integer).and_then(|n| n.try_into().ok()).unwrap_or(IDLE_END);
    c.cpu_limit = t.get("cpu_limit").and_then(Value::as_integer).and_then(|n| n.try_into().ok()).filter(|n| *n <= 100).unwrap_or(0);
    c.run_size = t.get("run_size").and_then(Value::as_integer).and_then(|n| n.try_into().ok()).unwrap_or(RUN_SIZE);
    let on = c.mode_on().map_or("", |i| WORK_MODES[i].1);
    c.set_mode(on);
    c.last_mode = text_of("last_mode").filter(|m| WORK_MODES.iter().any(|x| x.1 == m)).unwrap_or(on.into());
    (c.thinking, c.chrome) = (flag("thinking", false), flag("chrome", false));
    let count = |k: &str| t.get(k).and_then(Value::as_integer).and_then(|n| n.try_into().ok()).unwrap_or(0);
    (c.max_turns, c.max_budget) = (count("max_turns"), count("max_budget"));
    c.build_standards = flag("build_standards", false);
    (c.design_on, c.design) = (flag("design_system", false), crate::design::read(t.get("design")));
    c.thread_eco = flag("thread_eco", true);
    c.standards_off = t.get("standards_off").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    let target = |k: &str| t.get(k).and_then(|v| v.as_float().or(v.as_integer().map(|n| n as f64))).and_then(crate::standards::sane).unwrap_or(0.0);
    (c.idle_cpu, c.idle_memory) = (if t.contains_key("idle_cpu") { target("idle_cpu").min(100.0) } else { IDLE_CPU }, target("idle_memory"));
    c.append_prompt = t.get("append_prompt").and_then(Value::as_str).unwrap_or_default().to_string();
    c.message_pins = t.get("message_pins").and_then(Value::as_array).into_iter().flatten().filter_map(|p| Some((p.get(0)?.as_str()?.to_string(), p.get(1)?.as_str()?.to_string()))).collect();
    (c.ping_words, c.second_model, c.second_opinion) = (text_of("ping_words").unwrap_or_default(), text_of("second_model").unwrap_or_default(), flag("second_opinion", false));
    if let Some(list) = t.get("add_dirs").and_then(Value::as_array) {
        c.add_dirs = list.iter().filter_map(Value::as_str).map(PathBuf::from).collect();
    }
    c.account = text_of("account");
    c.logins = t.get("logins").and_then(Value::as_table).into_iter().flatten().filter(|(k, _)| crate::accounts::login(k).is_some()).filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
    (c.switch_on_limit, c.switch_login) = (flag("switch_on_limit", false), flag("switch_login", false));
    c.provider_order = t.get("provider_order").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    c.providers = t.get("providers").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    c.hidden_models = t.get("hidden_models").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    c.starred = t.get("starred").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    c.archived = t.get("archived").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    c.archived_folders = t.get("archived_folders").and_then(Value::as_array).into_iter().flatten().filter_map(|f| Some((f.get(0)?.as_str().filter(|f| !f.is_empty())?.into(), f.get(1)?.as_integer()?.try_into().ok()?))).collect();
    c.bar_pins = t.get("bar_pins").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    c.bar_pins.retain(|p| !["dispatch", "configure", "history", "system"].contains(&p.as_str()));
    if let Some(list) = t.get("dashboard").and_then(Value::as_array) {
        let names = |list: &Vec<Value>| list.iter().filter_map(Value::as_str).map(str::to_owned).collect();
        c.dashboard = crate::ui::bar::dashboard::known(names(list), t.get("dashboard_known").and_then(Value::as_array).map(names));
    }
    c.system_details = flag("system_details", false);
    c.remote_default = flag("remote_default", false);
    c.group_sessions = flag("group_sessions", false);
    c.layout = text_of("layout").filter(|l| LAYOUTS.iter().any(|x| x.1 == l)).unwrap_or(c.layout);
    c.theme = text_of("theme").filter(|l| THEMES.iter().any(|x| x.1 == l)).unwrap_or(c.theme);
    c.links_in_preview = flag("links_in_preview", true);
    c.preview_share = t.get("preview_share").and_then(Value::as_float).map_or(0.5, |s| s.clamp(0.1, 0.9) as f32);
    c.set_zoom(t.get("zoom").and_then(Value::as_integer).unwrap_or(100));
    let pair = |m: &Value| Some((m.get(0)?.as_str()?.to_string(), m.get(1)?.as_str()?.to_string()));
    let models: Vec<(String, String)> = t.get("models").and_then(Value::as_array).into_iter().flatten().filter_map(pair).collect();
    if !models.is_empty() {
        c.models = models;
        for (name, id) in CLAUDE_MODELS {
            if !c.models.iter().any(|m| m.0 == id) {
                c.models.push((id.into(), name.into()));
            }
        }
    }
    c.step_text = text_of("step_text").unwrap_or(c.step_text);
    c.terminal_shell = text_of("terminal_shell").unwrap_or_default();
    let whole = |k: &str, unset: i64| t.get(k).and_then(Value::as_integer).unwrap_or(unset).clamp(-10, 100_000);
    c.voice = crate::voice::Setup { mic: text_of("microphone").unwrap_or_default(), voice: text_of("reading_voice").unwrap_or_default(), rate: whole("reading_speed", 0) as i32, volume: whole("reading_volume", 100).max(0) as u32, pause: whole("speech_pause_ms", 800).max(0) as u32 }.clamped();
    c.file_editor = text_of("file_editor").unwrap_or(c.file_editor);
    (c.catch_up, c.suggestions, c.calls, c.status_channel) = (flag("catch_up", false), flag("suggestions", false), flag("calls", false), flag("status_channel", false));
    c.compact_early = match t.get("compact_early") {
        Some(Value::Boolean(true)) => Some(true),
        Some(Value::String(s)) if s == "off" => Some(false),
        _ => None,
    };
    c.shared_memory = flag("shared_memory", false);
    c.lessons = flag("lessons", false);
    c.accept_lessons = flag("accept_lessons", false);
    (c.notes_folder, c.notes_auto) = (text_of("notes_folder").filter(|f| !f.is_empty()).map(PathBuf::from), flag("notes_auto", false));
    [c.notes_never, c.vault_hidden] = ["notes_never", "vault_hidden"].map(|k| t.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).collect());
    c.unified_instructions = flag("unified_instructions", false);
    c.artifacts = flag("artifacts", false);
    c.timeline = flag("timeline", false);
    c.estimates = flag("estimates", false);
    c.open_chrome = flag("open_chrome", false);
    c.computer = flag("computer", false);
    c.share = flag("share_with_clis", false);
    c.continue_on_reset = flag("continue_on_reset", false);
    let schedule = |s: &Value| {
        let text = |k: &str| s.get(k).and_then(Value::as_str).map(str::to_owned);
        let when = crate::schedule::parse(&text("when")?)?.0;
        Some(Schedule { when, prompt: text("prompt")?, folder: text("folder").map(PathBuf::from), model: text("model")?, effort: text("effort")?, mode: text("mode")?, next: s.get("next")?.as_integer()?.try_into().ok()?, chat: text("chat"), title: text("chat_title").unwrap_or_default(), failed: text("failed"), waiting: s.get("waiting").and_then(Value::as_integer).and_then(|w| w.try_into().ok()), queued: false, stall: None, news: text("news").unwrap_or_default() })
    };
    c.schedules = t.get("schedules").and_then(Value::as_array).into_iter().flatten().filter_map(schedule).collect();
    let remote = |r: &Value| {
        let text = |k: &str| r.get(k).and_then(Value::as_str);
        let kind = match text("kind")? {
            "wsl" => Remote::Wsl { distro: text("distro").filter(|d| crate::remote::valid_distro(d))?.into() },
            _ => Remote::Ssh { target: text("target").filter(|t| crate::remote::valid_target(t))?.into(), port: r.get("port").and_then(Value::as_integer).and_then(|p| u16::try_from(p).ok()).filter(|&p| p > 0) },
        };
        Some(Host { name: text("name")?.chars().filter(|c| !c.is_control()).take(40).collect(), remote: kind, folder: text("folder").filter(|f| crate::remote::valid_folder(f)).unwrap_or("~").into(), password: r.get("password").and_then(Value::as_bool).unwrap_or(false) })
    };
    c.remotes = t.get("remotes").and_then(Value::as_array).into_iter().flatten().filter_map(remote).collect();
    let server = |s: &Value| crate::local::typed(&format!("{} {}", s.get("name")?.as_str()?, s.get("url")?.as_str()?)).ok();
    for s in t.get("servers").and_then(Value::as_array).into_iter().flatten().filter_map(server) {
        _ = c.add_server(s);
    }
    let project = |p: &Value| {
        let text = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let paths = |k: &str| p.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).collect();
        let thread = |t: &Value| Some(Thread { id: t.get("id")?.as_str()?.into(), title: t.get("title").and_then(Value::as_str).unwrap_or_default().into(), resolved: t.get("resolved").and_then(Value::as_bool).unwrap_or(false) });
        let threads = p.get("threads").and_then(Value::as_array).into_iter().flatten().filter_map(thread).collect();
        let paused = p.get("paused").and_then(Value::as_bool).unwrap_or(false);
        let design_off = p.get("design_off").and_then(Value::as_bool).unwrap_or(false);
        Some(Project { budget: [text("budget_day"), text("budget_month")], notes: Some(text("notes")).filter(|f| !f.is_empty()).map(PathBuf::from), design_off, design_file: crate::design::clean(0, &text("design_file")), design: crate::design::read(p.get("design")), name: text("name"), folder: PathBuf::from(p.get("folder")?.as_str()?), folders: paths("folders"), pinned: paths("pinned"), model: text("model"), effort: text("effort"), mode: text("mode"), paused, coordinator: text("coordinator"), threads })
    };
    c.projects = t.get("projects").and_then(Value::as_array).into_iter().flatten().filter_map(project).collect();
    (c.auto_fix, c.auto_merge, c.auto_comments) = (flag("auto_fix", false), flag("auto_merge", false), flag("auto_comments", false));
    c.merge_method = text_of("merge_method").filter(|m| crate::pr::METHODS.iter().any(|x| x.1 == m)).unwrap_or(c.merge_method);
    let colors = t.get("strand_colors").and_then(Value::as_table).into_iter().flatten();
    c.strand_colors = colors.filter_map(|(k, v)| Some((k.clone(), u32::from_str_radix(v.as_str()?.strip_prefix('#')?, 16).ok().filter(|&n| n > 0 && n <= 0xFF_FFFF)?))).collect();
    c.hotkeys = keys.filter(|(k, _)| HOTKEYS.iter().any(|h| h.0 == *k)).filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
    c.usage_rings = text_of("usage_rings").filter(|r| r == "cycle").unwrap_or(c.usage_rings);
    c.usage_numbers = flag("usage_numbers", true);
    c.usage_letters = flag("usage_letters", true);
    c.usage_alerts = flag("usage_alerts", true);
    c.rings_shown = text_of("rings_shown").filter(|p| crate::agents::acp::PROVIDERS.iter().any(|x| x.id == p)).unwrap_or_default();
    c.workflows = crate::workflows::parse(t.get("workflows"));
    c
}

pub fn render(c: &Config) -> String {
    let path = |p: &PathBuf| Value::String(p.to_string_lossy().into_owned());
    let mut t = Table::new();
    t.insert("model".into(), Value::String(c.model.clone()));
    t.insert("providers".into(), Value::Array(c.providers.iter().cloned().map(Value::String).collect()));
    t.insert("hidden_models".into(), Value::Array(c.hidden_models.iter().cloned().map(Value::String).collect()));
    t.insert("starred".into(), Value::Array(c.starred.iter().cloned().map(Value::String).collect()));
    t.insert("archived".into(), Value::Array(c.archived.iter().cloned().map(Value::String).collect()));
    t.insert("archived_folders".into(), Value::Array(c.archived_folders.iter().map(|(f, at)| Value::Array(vec![path(f), Value::Integer(*at as i64)])).collect()));
    t.insert("bar_pins".into(), Value::Array(c.bar_pins.iter().cloned().map(Value::String).collect()));
    t.insert("system_details".into(), Value::Boolean(c.system_details));
    t.insert("dashboard_known".into(), Value::Array(crate::ui::bar::dashboard::SECTIONS.iter().map(|s| Value::String(s.0.into())).collect()));
    t.insert("dashboard".into(), Value::Array(c.dashboard.iter().cloned().map(Value::String).collect()));
    t.insert("group_sessions".into(), Value::Boolean(c.group_sessions));
    t.insert("layout".into(), Value::String(c.layout.clone()));
    t.insert("theme".into(), Value::String(c.theme.clone()));
    t.insert("links_in_preview".into(), Value::Boolean(c.links_in_preview));
    t.insert("preview_share".into(), Value::Float((f64::from(c.preview_share) * 1000.0).round() / 1000.0));
    t.insert("zoom".into(), Value::Integer(c.zoom.into()));
    let pair = |(id, name): &(String, String)| Value::Array(vec![Value::String(id.clone()), Value::String(name.clone())]);
    t.insert("models".into(), Value::Array(c.models.iter().map(pair).collect()));
    t.insert("effort".into(), Value::String(c.effort.clone()));
    t.insert("mode".into(), Value::String(c.mode.clone()));
    if let Some(f) = &c.folder {
        t.insert("folder".into(), path(f));
    }
    if let Some(f) = &c.projects_parent {
        t.insert("projects_parent".into(), path(f));
    }
    if let Some(f) = &c.dispatch {
        t.insert("dispatch".into(), path(f));
    }
    t.insert("dispatch_all".into(), Value::Boolean(c.dispatch_all));
    t.insert("remote_default".into(), Value::Boolean(c.remote_default));
    t.insert("remote_scope".into(), Value::String(c.remote_scope.clone()));
    t.insert("remote_folders".into(), Value::Array(c.remote_folders.iter().map(path).collect()));
    t.insert("recent".into(), Value::Array(c.recent.iter().map(path).collect()));
    t.insert("merged_folders".into(), Value::Array(c.merged_folders.iter().map(|(from, to)| Value::Array(vec![path(from), path(to)])).collect()));
    t.insert("folder_order".into(), Value::Array(c.folder_order.iter().map(path).collect()));
    let alerts = [("notifications", c.notifications), ("alert_permission", c.alert_permission), ("alert_question", c.alert_question), ("alert_plan", c.alert_plan), ("alert_finished", c.alert_finished), ("alert_failed", c.alert_failed), ("alert_limit", c.alert_limit), ("alert_updates", c.alert_updates), ("alert_running", c.alert_running)];
    t.extend(alerts.map(|(k, on)| (k.into(), Value::Boolean(on))));
    t.insert("alert_subagents".into(), Value::Boolean(c.alert_subagents));
    t.insert("alert_scripted".into(), Value::Boolean(c.alert_scripted));
    if let Some(on) = c.reduced_motion {
        t.insert("reduced_motion".into(), Value::Boolean(on));
    }
    t.insert("frame_rate".into(), Value::String(c.frame_rate.clone()));
    t.insert("alert_sound".into(), Value::Boolean(c.alert_sound));
    t.insert("tray_notice".into(), Value::Boolean(c.tray_notice));
    t.insert("auto_update".into(), Value::Boolean(c.auto_update));
    t.insert("install_updates".into(), Value::Boolean(c.install_updates));
    t.insert("hover_tips".into(), Value::Boolean(c.hover_tips));
    t.insert("diff_split".into(), Value::Boolean(c.diff_split));
    t.insert("vim_keys".into(), Value::Boolean(c.vim));
    t.insert("tools_in_messages".into(), Value::Boolean(c.tools_in_messages));
    t.insert("expand_steps".into(), Value::Boolean(c.expand_steps));
    t.insert("cost_estimate".into(), Value::Boolean(c.cost_estimate));
    t.insert("fade_minutes".into(), Value::Integer(c.fade_minutes.into()));
    t.insert("empty_hint".into(), Value::Boolean(c.empty_hint));
    t.insert("cursor_trail".into(), Value::Boolean(c.cursor_trail));
    t.insert("bend_space".into(), Value::Boolean(c.bend_space));
    t.insert("bend_strands".into(), Value::Boolean(c.bend_strands));
    t.insert("open_on_send".into(), Value::Boolean(c.open_on_send));
    t.insert("blinking_stars".into(), Value::Boolean(c.blinking_stars));
    t.insert("star_density".into(), Value::String(c.star_density.clone()));
    t.insert("privacy".into(), Value::String(c.privacy.clone()));
    t.insert("keep_awake".into(), Value::Boolean(c.keep_awake));
    t.insert("quiet_fullscreen".into(), Value::Boolean(c.quiet_fullscreen));
    t.insert("quiet_hours".into(), Value::String(c.quiet_hours.clone()));
    t.insert("quiet_kept".into(), Value::String(c.quiet_kept.clone()));
    t.insert("max_strands".into(), Value::Integer(c.max_strands.into()));
    if let Some(w) = c.window {
        t.insert("window".into(), Value::Array(w.iter().map(|&n| Value::Integer(n.into())).collect()));
    }
    t.insert("maximized".into(), Value::Boolean(c.maximized));
    t.insert("worktree".into(), Value::Boolean(c.worktree));
    t.insert("thinking".into(), Value::Boolean(c.thinking));
    t.insert("fast_mode".into(), Value::Boolean(c.fast_mode));
    t.insert("persistent".into(), Value::Boolean(c.persistent));
    t.insert("eco".into(), Value::Boolean(c.eco));
    t.insert("feather".into(), Value::Boolean(c.feather));
    t.insert("ultracode".into(), Value::Boolean(c.ultracode));
    t.insert("auto_ultracode".into(), Value::Boolean(c.auto_ultracode));
    t.insert("build_standards".into(), Value::Boolean(c.build_standards));
    t.insert("design_system".into(), Value::Boolean(c.design_on));
    if let Some(design) = crate::design::write(&c.design) {
        t.insert("design".into(), design);
    }
    t.insert("thread_eco".into(), Value::Boolean(c.thread_eco));
    t.insert("standards_off".into(), Value::Array(c.standards_off.iter().cloned().map(Value::String).collect()));
    for (k, n) in [("idle_cpu", c.idle_cpu), ("idle_memory", c.idle_memory)] {
        t.insert(k.into(), if n.fract() == 0.0 { Value::Integer(n as i64) } else { Value::Float(n) });
    }
    t.insert("run_size".into(), Value::Integer(c.run_size.into()));
    t.insert("heavy_places".into(), Value::Integer(c.heavy_places.into()));
    t.insert("idle_end".into(), Value::Integer(c.idle_end.into()));
    t.insert("cpu_limit".into(), Value::Integer(c.cpu_limit.into()));
    t.insert("last_mode".into(), Value::String(c.last_mode.clone()));
    t.insert("chrome".into(), Value::Boolean(c.chrome));
    t.insert("wide_context".into(), Value::Boolean(c.wide_context));
    if let Some(on) = c.compact_early {
        t.insert("compact_early".into(), if on { Value::Boolean(true) } else { Value::String("off".into()) });
    }
    t.insert("max_turns".into(), Value::Integer(c.max_turns.into()));
    t.insert("max_budget".into(), Value::Integer(c.max_budget.into()));
    t.insert("append_prompt".into(), Value::String(c.append_prompt.clone()));
    t.insert("message_pins".into(), Value::Array(c.message_pins.iter().map(|(id, said)| Value::Array(vec![Value::String(id.clone()), Value::String(said.clone())])).collect()));
    t.insert("ping_words".into(), Value::String(c.ping_words.clone()));
    t.insert("second_model".into(), Value::String(c.second_model.clone()));
    t.insert("second_opinion".into(), Value::Boolean(c.second_opinion));
    t.insert("add_dirs".into(), Value::Array(c.add_dirs.iter().map(path).collect()));
    if let Some(a) = &c.account {
        t.insert("account".into(), Value::String(a.clone()));
    }
    if !c.logins.is_empty() {
        t.insert("logins".into(), Value::Table(c.logins.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()));
    }
    t.insert("switch_on_limit".into(), Value::Boolean(c.switch_on_limit));
    t.insert("switch_login".into(), Value::Boolean(c.switch_login));
    t.insert("provider_order".into(), Value::Array(c.provider_order.iter().cloned().map(Value::String).collect()));
    t.insert("step_text".into(), Value::String(c.step_text.clone()));
    t.insert("terminal_shell".into(), Value::String(c.terminal_shell.clone()));
    t.insert("microphone".into(), Value::String(c.voice.mic.clone()));
    t.insert("reading_voice".into(), Value::String(c.voice.voice.clone()));
    t.insert("reading_speed".into(), Value::Integer(c.voice.rate.into()));
    t.insert("reading_volume".into(), Value::Integer(c.voice.volume.into()));
    t.insert("speech_pause_ms".into(), Value::Integer(c.voice.pause.into()));
    t.insert("file_editor".into(), Value::String(c.file_editor.clone()));
    if !c.hotkeys.is_empty() {
        t.insert("hotkeys".into(), Value::Table(c.hotkeys.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()));
    }
    if !c.strand_colors.is_empty() {
        t.insert("strand_colors".into(), Value::Table(c.strand_colors.iter().map(|(k, v)| (k.clone(), Value::String(format!("#{v:06X}")))).collect()));
    }
    t.insert("catch_up".into(), Value::Boolean(c.catch_up));
    t.insert("suggestions".into(), Value::Boolean(c.suggestions));
    t.insert("calls".into(), Value::Boolean(c.calls));
    t.insert("status_channel".into(), Value::Boolean(c.status_channel));
    t.insert("shared_memory".into(), Value::Boolean(c.shared_memory));
    t.insert("lessons".into(), Value::Boolean(c.lessons));
    t.insert("accept_lessons".into(), Value::Boolean(c.accept_lessons));
    t.insert("notes_auto".into(), Value::Boolean(c.notes_auto));
    t.insert("notes_never".into(), Value::Array(c.notes_never.iter().map(path).collect()));
    t.insert("vault_hidden".into(), Value::Array(c.vault_hidden.iter().map(path).collect()));
    if let Some(f) = &c.notes_folder {
        t.insert("notes_folder".into(), path(f));
    }
    t.insert("unified_instructions".into(), Value::Boolean(c.unified_instructions));
    t.insert("artifacts".into(), Value::Boolean(c.artifacts));
    t.insert("timeline".into(), Value::Boolean(c.timeline));
    t.insert("estimates".into(), Value::Boolean(c.estimates));
    t.insert("open_chrome".into(), Value::Boolean(c.open_chrome));
    t.insert("computer".into(), Value::Boolean(c.computer));
    t.insert("share_with_clis".into(), Value::Boolean(c.share));
    t.insert("continue_on_reset".into(), Value::Boolean(c.continue_on_reset));
    let schedule = |s: &Schedule| {
        let mut row = Table::new();
        for (k, v) in [("when", &s.when.label()), ("prompt", &s.prompt), ("model", &s.model), ("effort", &s.effort), ("mode", &s.mode)] {
            row.insert(k.into(), Value::String(v.clone()));
        }
        if let Some(f) = &s.folder {
            row.insert("folder".into(), path(f));
        }
        for (k, v) in [("chat", s.chat.as_ref()), ("chat_title", Some(&s.title).filter(|t| !t.is_empty())), ("failed", s.failed.as_ref()), ("news", Some(&s.news).filter(|n| !n.is_empty()))] {
            v.map(|v| row.insert(k.into(), Value::String(v.clone())));
        }
        row.insert("next".into(), Value::Integer(s.next as i64));
        s.waiting.map(|w| row.insert("waiting".into(), Value::Integer(w as i64)));
        Value::Table(row)
    };
    if !c.schedules.is_empty() {
        t.insert("schedules".into(), Value::Array(c.schedules.iter().map(schedule).collect()));
    }
    let remote = |h: &Host| {
        let mut row = Table::new();
        row.insert("name".into(), Value::String(h.name.clone()));
        match &h.remote {
            Remote::Ssh { target, port } => {
                row.insert("kind".into(), Value::String("ssh".into()));
                row.insert("target".into(), Value::String(target.clone()));
                if let Some(p) = port {
                    row.insert("port".into(), Value::Integer((*p).into()));
                }
            }
            Remote::Wsl { distro } => {
                row.insert("kind".into(), Value::String("wsl".into()));
                row.insert("distro".into(), Value::String(distro.clone()));
            }
        }
        row.insert("folder".into(), Value::String(h.folder.clone()));
        row.insert("password".into(), Value::Boolean(h.password));
        Value::Table(row)
    };
    if !c.servers.is_empty() {
        let table = |s: &crate::local::Server| Value::Table([("name", &s.name), ("url", &s.url)].into_iter().map(|(k, v)| (k.to_string(), Value::String(v.clone()))).collect());
        t.insert("servers".into(), Value::Array(c.servers.iter().map(table).collect()));
    }
    if !c.remotes.is_empty() {
        t.insert("remotes".into(), Value::Array(c.remotes.iter().map(remote).collect()));
    }
    let project = |p: &Project| {
        let mut row = Table::new();
        for (k, v) in [("name", &p.name), ("model", &p.model), ("effort", &p.effort), ("mode", &p.mode)] {
            row.insert(k.into(), Value::String(v.clone()));
        }
        row.insert("folder".into(), path(&p.folder));
        row.insert("pinned".into(), Value::Array(p.pinned.iter().map(path).collect()));
        row.insert("folders".into(), Value::Array(p.folders.iter().map(path).collect()));
        row.insert("paused".into(), Value::Boolean(p.paused));
        row.insert("coordinator".into(), Value::String(p.coordinator.clone()));
        for (k, v) in ["budget_day", "budget_month"].into_iter().zip(&p.budget).filter(|b| !b.1.is_empty()) {
            row.insert(k.into(), Value::String(v.clone()));
        }
        let thread = |t: &Thread| Value::Table(Table::from_iter([("id".to_string(), Value::String(t.id.clone())), ("title".into(), Value::String(t.title.clone())), ("resolved".into(), Value::Boolean(t.resolved))]));
        row.insert("threads".into(), Value::Array(p.threads.iter().map(thread).collect()));
        if p.design_off {
            row.insert("design_off".into(), Value::Boolean(true));
        }
        if let Some(f) = &p.notes {
            row.insert("notes".into(), path(f));
        }
        if !p.design_file.is_empty() {
            row.insert("design_file".into(), Value::String(p.design_file.clone()));
        }
        if let Some(design) = crate::design::write(&p.design) {
            row.insert("design".into(), design);
        }
        Value::Table(row)
    };
    if !c.projects.is_empty() {
        t.insert("projects".into(), Value::Array(c.projects.iter().map(project).collect()));
    }
    t.insert("auto_fix".into(), Value::Boolean(c.auto_fix));
    t.insert("auto_merge".into(), Value::Boolean(c.auto_merge));
    t.insert("auto_comments".into(), Value::Boolean(c.auto_comments));
    t.insert("merge_method".into(), Value::String(c.merge_method.clone()));
    t.insert("usage_rings".into(), Value::String(c.usage_rings.clone()));
    t.insert("rings_shown".into(), Value::String(c.rings_shown.clone()));
    t.insert("usage_numbers".into(), Value::Boolean(c.usage_numbers));
    t.insert("usage_letters".into(), Value::Boolean(c.usage_letters));
    t.insert("usage_alerts".into(), Value::Boolean(c.usage_alerts));
    if !c.workflows.is_empty() {
        t.insert("workflows".into(), crate::workflows::render(&c.workflows));
    }
    t.to_string()
}

const TODO_TOOLS: [(&str, &str); 2] = [("CLAUDE_CODE_ENABLE_TODO_TOOLS", "1"), ("CLAUDE_CODE_ENABLE_TASKS", "0")];
pub const PLAN_LINE: &str = "For any task with more than two steps, start by writing the plan with TodoWrite, then keep it current as you go.";

impl Config {
    pub fn load() -> Config {
        let text = config_path().and_then(|p| read_kept(&p, |t| t.parse::<Table>().is_ok()));
        let first_run = text.is_none() && !cfg!(test);
        let mut c = Config { first_run, ..kept(text.as_deref()) };
        let text = text.unwrap_or_default();
        // until the switch is first saved, keep what the user chose with /chrome in the CLI
        if !text.parse::<Table>().is_ok_and(|t| t.contains_key("chrome")) {
            let claude = std::env::home_dir().and_then(|h| std::fs::read_to_string(h.join(".claude.json")).ok());
            c.chrome = claude.and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).is_some_and(|j| j["claudeInChromeDefaultEnabled"] == true);
        }
        c
    }

    pub fn save(&self) {
        // the demo's projects and remotes are made up and must never replace the real ones on disk
        if cfg!(test) || DEMO.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let Some(p) = config_path() else { return };
        save_whole(&p, &render(self));
    }

    pub fn frame_cap(&self) -> Option<std::time::Duration> {
        self.frame_rate.parse::<u32>().ok().filter(|&n| n > 0).map(|n| std::time::Duration::from_secs(1) / n)
    }

    pub fn light(&self, system: bool) -> bool {
        self.theme == "light" || (self.theme == "system" && system)
    }

    pub fn set_zoom(&mut self, percent: i64) {
        self.zoom = (percent.clamp(50, 200) as u32 + 5) / 10 * 10;
    }

    pub fn key(&self, action: &str) -> &str {
        let default = || HOTKEYS.iter().find(|h| h.0 == action).map(|h| h.2).filter(|d| !self.hotkeys.iter().any(|(k, v)| k != action && v == d));
        self.hotkeys.get(action).map(String::as_str).or_else(default).unwrap_or_default()
    }

    pub fn bind(&mut self, action: &str, chord: &str) -> Option<&'static str> {
        let old = self.key(action).to_string();
        let other = HOTKEYS.iter().map(|h| h.0).find(|a| *a != action && self.key(a) == chord);
        if let Some(other) = other {
            self.put(other, if old == "Space" { "" } else { &old });
        }
        self.put(action, chord);
        other
    }

    fn put(&mut self, action: &str, chord: &str) {
        match HOTKEYS.iter().find(|h| h.0 == action) {
            Some(h) if h.2 == chord => _ = self.hotkeys.remove(action),
            Some(_) => _ = self.hotkeys.insert(action.into(), chord.into()),
            None => {}
        }
    }

    pub fn tells(&self, kind: crate::toast::Kind) -> bool {
        use crate::toast::Kind::*;
        let on = match kind {
            Permission => self.alert_permission,
            Question => self.alert_question,
            Plan => self.alert_plan,
            Finished => self.alert_finished,
            Failed => self.alert_failed,
            Usage => self.usage_alerts,
            Limit => self.alert_limit,
            Update => self.alert_updates,
            Running => self.alert_running,
            Asked => return true,
        };
        on && self.notifications
    }

    pub fn remote_in(&self, folder: &Path) -> bool {
        let listed = || self.remote_folders.iter().any(|l| covers(l, folder));
        self.remote_default
            && match self.remote_scope.as_str() {
                "only" => listed(),
                "except" => !listed(),
                _ => true,
            }
    }

    pub fn toggle_quiet(&mut self) {
        if self.quiet_hours.is_empty() {
            let kept = std::mem::take(&mut self.quiet_kept);
            self.quiet_hours = if kept.is_empty() { QUIET.into() } else { kept };
        } else {
            self.quiet_kept = std::mem::take(&mut self.quiet_hours);
        }
    }

    pub fn pick_mode(&mut self, i: usize) {
        self.last_mode = WORK_MODES[i].1.into();
        self.set_mode(if self.mode_on() == Some(i) { "" } else { WORK_MODES[i].1 });
    }

    pub fn set_mode(&mut self, id: &str) {
        let all = [&mut self.fast_mode, &mut self.persistent, &mut self.eco, &mut self.feather, &mut self.ultracode];
        all.into_iter().zip(WORK_MODES).for_each(|(on, m)| *on = m.1 == id);
    }

    pub fn mode_on(&self) -> Option<usize> {
        self.modes().on()
    }

    pub fn as_thread(&mut self, chosen: bool) {
        if self.thread_eco && !chosen && self.mode_on().is_none() {
            self.set_mode(WORK_MODES[2].1);
        }
        self.build_standards |= self.thread_eco && self.eco;
    }

    pub fn as_lead(&mut self) {
        if self.thread_eco {
            self.append_prompt = format!("{}\n\n{}", self.append_prompt.trim(), crate::calls::LEAD).trim_start().into();
        }
    }

    pub fn modes(&self) -> crate::modes::Modes {
        crate::modes::Modes { fast: self.fast_mode, persistent: self.persistent, eco: self.eco, feather: self.feather, ultracode: self.ultracode, size: self.run_size }
    }

    /// Extra `claude` arguments from the launch options; worktrees only for a fresh session in a git folder.
    pub fn standards(&self) -> String {
        if !self.build_standards {
            return String::new();
        }
        crate::standards::text(|id| !self.standards_off.iter().any(|g| g == id), [self.idle_cpu, self.idle_memory], !self.eco && !self.feather, crate::standards::edited)
    }

    pub fn design(&self) -> String {
        let global = Some(&self.design).filter(|_| self.design_on);
        let folder = self.folder.as_deref().filter(|_| self.projects.iter().any(|p| p.design_off || p.own_design()));
        let home = folder.map(home_of);
        let near = |p: &Project| {
            let over = |f: &&PathBuf| [folder, home.as_deref()].into_iter().flatten().any(|x| under(f, x));
            std::iter::once(&p.folder).chain(&p.folders).filter(over).map(|f| f.components().count()).max()
        };
        let known = [folder, home.as_deref()].into_iter().flatten().find_map(|f| self.project_at(f)).map(|i| &self.projects[i]);
        let Some(p) = known.or_else(|| self.projects.iter().rev().filter_map(|p| Some((near(p)?, p))).max_by_key(|p| p.0).map(|p| p.1)) else {
            return global.map_or(String::new(), |g| crate::design::text(g, None));
        };
        if p.design_off {
            return String::new();
        }
        let file = self.design_path(p, folder.zip(home.as_deref()));
        crate::design::text(&crate::design::merge(global, Some(&p.design)), file.as_deref())
    }

    fn design_path(&self, p: &Project, chat: Option<(&Path, &Path)>) -> Option<String> {
        let rel = crate::design::inside(&p.folder, &p.design_file)?;
        let root = |(folder, home): (&Path, &Path)| folder.ancestors().nth(home.components().count() - p.folder.components().count()).map(Path::to_path_buf);
        let copy = chat.filter(|c| under(&p.folder, c.1)).and_then(root);
        let mut roots = copy.into_iter().chain([p.folder.clone()]);
        if let Some((_, at)) = crate::remote::split(&p.folder) {
            let at = roots.next().and_then(|r| crate::remote::split(&r)).map_or(at, |r| r.1);
            return Some(format!("{}/{rel}", at.trim_end_matches('/')));
        }
        roots.map(|r| rel.split('/').fold(r, |r, part| r.join(part))).find(|f| in_wsl(f) || f.is_file()).map(|f| f.display().to_string())
    }

    pub fn rules(&self) -> String {
        [self.standards(), self.design()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    pub fn launch_args(&self, fresh_in: Option<&std::path::Path>) -> Vec<String> {
        let mut args = vec![if self.chrome { "--chrome" } else { "--no-chrome" }.to_string()];
        for dir in &self.add_dirs {
            args.extend(["--add-dir".to_string(), dir.to_string_lossy().into_owned()]);
        }
        let own = self.modes().own(&self.model);
        let settings: serde_json::Map<String, serde_json::Value> = [("fastMode", self.fast_mode && !own.fast), ("ultracode", own.ultracode && crate::modes::claude(&self.model))].into_iter().filter(|s| s.1).map(|s| (s.0.into(), true.into())).collect();
        if !settings.is_empty() {
            args.extend(["--settings".to_string(), serde_json::Value::Object(settings).to_string()]);
        }
        if let Some(on) = self.compact_early {
            args.extend(["--autocompact".to_string(), if on { format!("{}k", COMPACT_AT / 1000) } else { "1M".into() }]);
        }
        if self.thinking {
            args.extend(["--thinking-display".to_string(), "summarized".to_string()]);
        }
        for (flag, n) in [("--max-turns", self.max_turns), ("--max-budget-usd", self.max_budget)] {
            if n > 0 {
                args.extend([flag.to_string(), n.to_string()]);
            }
        }
        let said = [if self.timeline { PLAN_LINE } else { "" }, self.append_prompt.trim(), &self.rules(), &self.modes().text(&self.model)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
        if !said.is_empty() {
            args.extend(["--append-system-prompt".to_string(), said]);
        }
        if self.suggestions {
            args.extend(["--prompt-suggestions".to_string(), "true".to_string()]);
        }
        if self.worktree && fresh_in.is_some_and(|f| f.join(".git").exists()) {
            args.push("--worktree".into());
        }
        args
    }

    pub fn model_rows(&self) -> Vec<(String, String, bool)> {
        let of = |id: &str| crate::agents::acp::provider(id).map(|p| p.0);
        let shown: Vec<&(String, String)> = self.models.iter().filter(|m| of(&m.0).is_none_or(|p| self.providers.iter().any(|x| x == p.id)) && crate::local::split(&m.0).is_none_or(|l| crate::local::up(l.0))).collect();
        let label = |(id, name): &&(String, String)| {
            let shared = shown.iter().any(|o| o.1.eq_ignore_ascii_case(name) && of(&o.0).map(|p| p.id) != of(id).map(|p| p.id));
            let on = !self.hidden_models.contains(id);
            match of(id).filter(|_| shared) {
                Some(p) => (format!("{name} ({})", p.name), id.clone(), on),
                None => (name.clone(), id.clone(), on),
            }
        };
        shown.iter().map(label).collect()
    }

    pub fn model_choices(&self) -> Vec<(String, String)> {
        self.model_rows().into_iter().filter(|m| m.2).map(|m| (m.0, m.1)).collect()
    }

    pub fn picks(&self) -> Vec<(String, String)> {
        self.model_choices().into_iter().chain(crate::make::choices(&self.providers)).collect()
    }

    /// Adds the Claude models the CLI offers that the list lacks, after the other Claude models.
    pub fn add_claude_models(&mut self, found: &[(String, String)]) -> bool {
        let before = self.models.len();
        for (id, name) in found {
            if !self.models.iter().any(|m| m.0 == *id) {
                let at = self.models.iter().rposition(|m| m.0.starts_with("claude-")).map_or(0, |k| k + 1);
                self.models.insert(at, (id.clone(), name.clone()));
            }
        }
        self.models.len() != before
    }

    pub fn add_models(&mut self, ids: &[String]) -> bool {
        let before = self.models.len();
        for id in ids {
            if let Some((p, bare)) = crate::agents::acp::provider(id).filter(|_| !self.models.iter().any(|m| m.0 == *id)) {
                let name = match bare {
                    "" => p.name.to_string(),
                    "auto" => format!("{} Auto", p.name),
                    _ => crate::agents::acp::pretty(bare),
                };
                self.models.push((id.clone(), name));
            }
        }
        self.models.len() != before
    }

    pub fn add_server(&mut self, s: crate::local::Server) -> Result<(), String> {
        if self.servers.iter().any(|o| o.name.eq_ignore_ascii_case(&s.name)) {
            return Err(format!("There already is a server named {}: type another name before the address", s.name));
        }
        self.servers.push(s);
        Ok(())
    }

    pub fn sync_local(&mut self) -> bool {
        let (servers, live) = (crate::local::all(&self.servers), crate::local::listed());
        let before = self.models.clone();
        self.models.retain(|(id, _)| crate::local::split(id).is_none_or(|(s, _)| servers.iter().any(|o| o.name == s) && (live.contains(id) || !crate::local::up(s))));
        for id in live {
            if !self.models.iter().any(|m| m.0 == id) {
                let name = crate::local::label(&id).unwrap_or_default();
                self.models.push((id, name));
            }
        }
        self.models != before
    }

    pub fn drop_models(&mut self, live: &[String]) -> bool {
        let named = |id: &str| crate::agents::acp::provider(id).filter(|p| !p.1.is_empty()).map(|p| p.0.id);
        let listed: Vec<&str> = live.iter().filter_map(|id| named(id)).collect();
        let gone = |id: &str| named(id).is_some_and(|p| listed.contains(&p) && !live.iter().any(|l| l == id));
        let (before, lost) = (self.models.len(), gone(&self.model));
        self.models.retain(|m| !gone(&m.0));
        if let Some(first) = self.model_choices().into_iter().next().filter(|_| lost) {
            self.model = first.1;
        }
        self.models.len() != before
    }

    pub fn move_model(&mut self, id: &str, up: bool, far: bool) {
        let shown: Vec<String> = self.model_rows().into_iter().map(|m| m.1).collect();
        let Some(k) = shown.iter().position(|m| m == id) else { return };
        let to = match (up, far) {
            (true, true) => 0,
            (true, false) => k.saturating_sub(1),
            (false, true) => shown.len() - 1,
            (false, false) => (k + 1).min(shown.len() - 1),
        };
        let at = |x: &str| self.models.iter().position(|m| m.0 == x);
        if let (Some(a), Some(b)) = (at(id), at(&shown[to])) {
            let m = self.models.remove(a);
            self.models.insert(b, m);
        }
    }

    pub fn toggle_model(&mut self, id: &str) {
        if self.hidden_models.iter().any(|h| h == id) {
            self.hidden_models.retain(|h| h != id);
        } else if self.model_choices().len() > 1 {
            self.hidden_models.push(id.into());
            if self.model == id {
                self.model = self.model_choices().swap_remove(0).1;
            }
        }
    }

    pub fn rename_model(&mut self, id: &str, name: &str) {
        if let Some(m) = self.models.iter_mut().find(|m| m.0 == id) {
            m.1 = name.into();
        }
    }

    pub fn model_for(&self, model: &str) -> String {
        match self.wide_context && model.contains("sonnet") && !model.ends_with("[1m]") && !model.contains(':') {
            true => format!("{model}[1m]"),
            false => model.to_string(),
        }
    }

    pub fn login_of(&self, provider: &str) -> Option<&str> {
        if provider == crate::accounts::CLAUDE { self.account.as_deref() } else { self.logins.get(provider).map(String::as_str) }
    }

    pub fn use_login(&mut self, provider: &str, name: Option<&str>) {
        let name = name.filter(|n| *n != crate::accounts::main_name(provider)).map(str::to_string);
        match name {
            name if provider == crate::accounts::CLAUDE => self.account = name,
            Some(name) => _ = self.logins.insert(provider.into(), name),
            None => _ = self.logins.remove(provider),
        }
    }

    pub fn settle_logins(&mut self, exists: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        let all = self.account.iter().map(|n| (crate::accounts::CLAUDE.to_string(), n.clone())).chain(self.logins.clone());
        let gone: Vec<(String, String)> = all.filter(|(_, n)| n != crate::accounts::DEFAULT && !exists(n)).collect();
        gone.iter().for_each(|(p, _)| self.use_login(p, None));
        gone
    }

    pub fn stay_on(&mut self, saved: Option<&str>, model: &str, exists: impl Fn(&str) -> bool) {
        self.settle_logins(&exists);
        let main = crate::agents::acp::provider(model).map(|p| p.0.id);
        match saved.or(main).map(crate::accounts::split) {
            Some((_, Some(name))) if !exists(name) => {}
            Some((provider, name)) => self.use_login(provider, name),
            None => {}
        }
    }

    pub fn login_key(&self, model: &str) -> String {
        let provider = crate::agents::acp::provider(model).map_or(crate::accounts::CLAUDE, |p| p.0.id);
        crate::agents::handoff::key(model, self.login_of(provider))
    }

    /// env.txt, then the active account's variables, for every agent Nova starts.
    pub fn agent_env(&self) -> Vec<(String, String)> {
        let mut env: Vec<_> = self.artifacts.then(|| ("CLAUDE_CODE_ARTIFACT".to_string(), "1".to_string())).into_iter().collect();
        if self.timeline {
            env.extend(TODO_TOOLS.map(|(k, v)| (k.to_string(), v.to_string())));
        }
        env.extend(launch_env());
        env.extend(crate::accounts::env(self.account.as_deref()));
        if self.compact_early.is_some() {
            env.extend(crate::agents::compact::unset(&env));
        }
        env
    }

    pub fn own_compact(&self, folder: Option<&std::path::Path>) -> crate::agents::compact::Own {
        let model = if crate::local::claude(&self.model) { &self.model } else { "" };
        crate::agents::compact::of(model, folder, &Config { compact_early: None, ..self.clone() }.agent_env())
    }

    pub fn toggle_compact(&mut self, own: bool) {
        let on = !self.compact_early.unwrap_or(own);
        self.compact_early = (on != own).then_some(on);
    }

    pub fn merge_folder(&mut self, from: &Path, to: &Path) {
        self.merged_folders.retain(|m| m.0 != from && m.0 != to);
        self.merged_folders.iter_mut().filter(|m| m.1 == from).for_each(|m| m.1 = to.into());
        self.merged_folders.push((from.into(), to.into()));
        self.folder_order.retain(|f| f != from);
    }

    pub fn merged_into(&self, folder: &Path) -> Option<&PathBuf> {
        self.merged_folders.iter().find(|m| m.0 == folder).map(|m| &m.1)
    }

    pub fn put_away(&self, folder: &Path) -> bool {
        self.archived_folders.iter().any(|f| folder.starts_with(&f.0))
    }

    pub fn archive_folder(&mut self, folder: &Path) {
        self.archived_folders.retain(|f| !f.0.starts_with(folder));
        self.archived_folders.push((folder.into(), crate::util::now()));
    }

    pub fn bring_back(&mut self, folder: &Path) -> bool {
        let before = self.archived_folders.len();
        self.archived_folders.retain(|f| !folder.starts_with(&f.0));
        before != self.archived_folders.len()
    }

    pub fn set_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(f) = &folder {
            self.recent.retain(|r| r != f);
            self.recent.insert(0, f.clone());
            self.recent.truncate(RECENT_MAX);
        }
        self.folder = folder;
    }

    /// The bar's folder becomes the project's, and each default it has replaces the bar's.
    pub fn use_project(&mut self, i: usize) {
        let Some(p) = self.projects.get(i).cloned() else { return };
        self.set_folder(Some(p.folder));
        for (bar, own) in [(&mut self.model, p.model), (&mut self.effort, p.effort), (&mut self.mode, p.mode)] {
            if !own.is_empty() {
                *bar = own;
            }
        }
    }

    pub fn stars(&self) -> usize {
        match self.star_density.as_str() {
            "low" => 1500,
            "high" => 6000,
            _ => 3000,
        }
    }

    pub fn threads_of(&self, coordinator: &str) -> &[Thread] {
        self.project_of(coordinator).filter(|p| p.coordinator == coordinator).map_or(&[], |p| &p.threads)
    }

    pub fn project_of(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.has(id))
    }

    pub fn notes_for(&self, id: &str, folder: &Path) -> Option<crate::vault::Place> {
        let project = self.project_of(id).or_else(|| self.project_at(folder).map(|i| &self.projects[i]));
        let root = project.and_then(|p| p.notes.clone()).or_else(|| self.notes_folder.clone())?;
        Some(crate::vault::Place { root, never: self.notes_never.clone() })
    }

    pub fn notes_places(&self) -> Vec<crate::vault::Place> {
        let mut out: Vec<crate::vault::Place> = Vec::new();
        for root in self.notes_folder.iter().chain(self.projects.iter().filter_map(|p| p.notes.as_ref())) {
            if !out.iter().any(|p| p.root == *root) {
                out.push(crate::vault::Place { root: root.clone(), never: self.notes_never.clone() });
            }
        }
        out
    }

    pub fn project_at(&self, folder: &Path) -> Option<usize> {
        let own = self.projects.iter().position(|p| p.folder == folder || p.folders.iter().any(|f| f == folder));
        own.or_else(|| (0..self.projects.len()).filter(|&i| folder.starts_with(&self.projects[i].folder)).max_by_key(|&i| self.projects[i].folder.components().count()))
    }

    pub fn lead(&mut self, i: usize, id: &str) {
        (self.projects[i].coordinator, self.projects[i].paused) = (id.into(), false);
    }

    pub fn paused(&self, id: &str) -> bool {
        self.project_of(id).is_some_and(|p| p.paused || self.over.iter().any(|o| o.0 == p.folder))
    }

    pub fn thread(&mut self, id: &str) -> Option<&mut Thread> {
        self.projects.iter_mut().flat_map(|p| &mut p.threads).find(|t| t.id == id)
    }

    pub fn pin_message(&mut self, id: &str, said: &str) {
        let said: String = said.chars().take(PINNED_CHARS).collect();
        match self.message_pins.iter().position(|p| p.0 == id && p.1 == said) {
            Some(k) => _ = self.message_pins.remove(k),
            None => self.message_pins.push((id.into(), said)),
        }
        self.message_pins.drain(..self.message_pins.len().saturating_sub(PINNED_MOST));
        self.save();
    }

    pub fn relink(&mut self, from: &str, to: &str) -> bool {
        let mut moved = false;
        for p in self.message_pins.iter_mut().filter(|p| p.0 == from) {
            (p.0, moved) = (to.into(), true);
        }
        for s in self.schedules.iter_mut().filter(|s| s.chat.as_deref() == Some(from)) {
            (s.chat, moved) = (Some(to.into()), true);
        }
        let Some(p) = self.projects.iter_mut().find(|p| p.has(from)) else { return moved };
        if p.coordinator == from {
            p.coordinator = to.into();
        }
        p.threads.iter_mut().filter(|t| t.id == from).for_each(|t| t.id = to.into());
        true
    }

    pub fn forget(&mut self, gone: &[&str]) -> bool {
        let before = self.projects.clone();
        for p in &mut self.projects {
            p.threads.retain(|t| !gone.contains(&t.id.as_str()));
            if gone.contains(&p.coordinator.as_str()) {
                p.coordinator.clear();
            }
        }
        before != self.projects
    }

    pub fn dirs_for(&self, folder: &Path) -> Vec<PathBuf> {
        let mut dirs = self.add_dirs.clone();
        for d in self.projects.iter().filter(|p| p.folder == folder).flat_map(|p| &p.folders) {
            if !dirs.contains(d) {
                dirs.push(d.clone());
            }
        }
        dirs
    }

    /// `prompt` after an `@` mention of each file pinned in the project whose folder is `folder`; a slash command goes as it is.
    pub fn with_pins(&self, folder: &Path, prompt: &str) -> String {
        if prompt.is_empty() || prompt.starts_with('/') {
            return prompt.into();
        }
        let pins = self.pins_said(folder);
        let gap = if !pins.is_empty() && prompt.starts_with('>') { "\n\n" } else { "" };
        crate::goal::pinned(prompt, &pins).unwrap_or_else(|| format!("{pins}{gap}{prompt}"))
    }

    /// The `@` mentions `with_pins` puts before a prompt in `folder`, so a sent message can be shown without them.
    pub fn pins_said(&self, folder: &Path) -> String {
        let at = |f: &PathBuf| {
            let name = f.strip_prefix(folder).unwrap_or(f).to_string_lossy().replace('\\', "/");
            if name.contains(char::is_whitespace) { format!("@\"{name}\" ") } else { format!("@{name} ") }
        };
        self.projects.iter().find(|p| p.folder == folder).map_or(String::new(), |p| p.pinned.iter().map(at).collect())
    }
}

pub fn projects_dir(demo: bool) -> Option<PathBuf> {
    match () {
        _ if cfg!(test) => Some(std::env::temp_dir().join(format!("nova-projects-{}", std::process::id()))),
        _ if demo => dir().map(|d| d.join("demo").join("Nova")),
        // shortcut: the Documents folder under home, not one OneDrive moved elsewhere; ask the shell for FOLDERID_Documents if someone needs it
        _ => std::env::home_dir().map(|h| h.join("Documents").join("Nova")),
    }
}

/// Makes the folder `name` in `base` for a new project, refusing a name that is empty, has a path separator or is taken.
pub fn new_project(base: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\', ':']) || name == "." || name == ".." {
        return Err("Type a folder name with no slashes or colons".into());
    }
    let dir = base.join(name);
    match std::fs::create_dir_all(base).and_then(|()| std::fs::create_dir(&dir)) {
        Ok(()) => Ok(dir),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(format!("{} already exists", dir.display())),
        Err(e) => Err(format!("Could not make {}: {e}", dir.display())),
    }
}

pub fn drafts_path() -> Option<PathBuf> {
    config_path().map(|p| p.with_file_name("drafts.json"))
}

pub fn env_path() -> Option<PathBuf> {
    dir().map(|d| d.join("env.txt"))
}

pub fn prompts_path() -> Option<PathBuf> {
    own_file("prompts.json")
}

pub fn env_vars(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        .filter(|(k, _)| !k.is_empty() && !k.contains(char::is_whitespace))
        .collect()
}

pub fn launch_env() -> Vec<(String, String)> {
    env_path().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Vec::new, |t| env_vars(&t))
}

pub fn covers(listed: &Path, folder: &Path) -> bool {
    under(listed, folder) || under(listed, &home_of(folder))
}

pub fn under(listed: &Path, folder: &Path) -> bool {
    let key = |p: &Path| if cfg!(windows) { PathBuf::from(p.to_string_lossy().to_lowercase()) } else { p.to_path_buf() };
    key(folder).starts_with(key(listed))
}

pub fn in_wsl(folder: &Path) -> bool {
    let f = folder.to_string_lossy().replace('\\', "/").to_lowercase();
    ["//wsl.localhost/", "//wsl$/", "//?/unc/wsl"].iter().any(|s| f.starts_with(s))
}

fn on_disk(folder: &Path) -> bool {
    folder.is_absolute() && !in_wsl(folder)
}

fn spelled(folder: &Path) -> PathBuf {
    let fold = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let read = || {
        let (known, real) = folder.ancestors().find_map(|d| Some((d, d.canonicalize().ok()?)))?;
        let real = real.to_string_lossy();
        let real = real.strip_prefix(r"\\?\UNC\").map(|r| format!(r"\\{r}")).or(real.strip_prefix(r"\\?\").map(String::from))?;
        let all: PathBuf = Path::new(&real).components().chain(folder.strip_prefix(known).ok()?.components()).collect();
        (fold(&all) == fold(folder)).then_some(all)
    };
    Some(folder).filter(|f| cfg!(windows) && on_disk(f)).and_then(|_| read()).unwrap_or_else(|| folder.into())
}

fn linked(folder: &Path) -> Option<(PathBuf, PathBuf)> {
    let checked = || {
        let tree = folder.ancestors().filter(|_| on_disk(folder)).find(|d| d.join(".git").exists()).filter(|d| d.join(".git").is_file())?;
        let main = crate::memory::repo_root(tree).components().fold(PathBuf::new(), |mut p, c| {
            if c == std::path::Component::ParentDir {
                p.pop();
            } else {
                p.push(c);
            }
            p
        });
        (main != tree && main.join(".git").exists()).then(|| (tree.to_path_buf(), spelled(&main)))
    };
    let named = || {
        let trees = folder.ancestors().filter(|d| d.ends_with(".claude/worktrees")).last()?;
        let tree = trees.join(folder.strip_prefix(trees).ok()?.components().next()?);
        Some((tree, trees.parent()?.parent()?.to_path_buf()))
    };
    checked().or_else(named)
}

pub fn home_of(folder: &Path) -> PathBuf {
    let folder = &spelled(folder);
    let Some((tree, main)) = linked(folder) else { return folder.into() };
    let inner = folder.strip_prefix(&tree).ok().filter(|r| !r.as_os_str().is_empty()).map(|r| main.join(r));
    inner.filter(|d| d.is_dir()).unwrap_or(main)
}

pub fn owner_of(home: &Path) -> Option<PathBuf> {
    const TOOLS: [&str; 7] = ["target", "node_modules", "dist", "build", ".claude", ".git", ".nova"];
    let repo = |d: &&Path| d.join(".git").exists();
    let dirs: Vec<&Path> = home.ancestors().filter(|_| on_disk(home)).collect();
    let tool = dirs.iter().rev().filter(|d| d.file_name().is_some_and(|n| TOOLS.iter().any(|t| n == *t)));
    let below = || tool.filter_map(|d| d.parent()?.ancestors().find(repo)).next().map(Path::to_path_buf);
    let removed = || {
        let gone = dirs.iter().take_while(|d| !d.exists()).last()?;
        let name = gone.file_name()?.to_str()?;
        let known = name.rmatch_indices('-').map(|(i, _)| gone.with_file_name(&name[..i])).find(|d| d.join(".git").exists());
        known.or_else(|| name.split_once("-wt-").filter(|n| !n.0.is_empty()).map(|n| gone.with_file_name(n.0)))
    };
    below().or_else(removed)
}

pub fn carried_to(folder: &Path, home: &Path) -> PathBuf {
    let Some((tree, main)) = linked(&spelled(folder)).filter(|l| l.0.is_dir() || crate::remote::split(folder).is_some()) else { return home.into() };
    let Ok(inner) = home.strip_prefix(&main) else { return home.into() };
    Some(tree.join(inner)).filter(|d| !inner.as_os_str().is_empty() && d.is_dir()).unwrap_or(tree)
}

pub fn folder_shown(folder: &Path) -> Option<String> {
    if !privacy::on() {
        return folder_name(folder);
    }
    folder_name(folder)?;
    let name = privacy::dir(folder);
    Some(crate::remote::name(folder).map_or(name.clone(), |r| format!("{name} ({})", privacy::server(&r))))
}

pub fn folder_name(folder: &Path) -> Option<String> {
    let scratch = folder.parent().is_some_and(|p| p.ends_with("nova/scratch"));
    let name = folder.file_name().filter(|_| !scratch).map(|n| n.to_string_lossy().into_owned())?;
    Some(crate::remote::name(folder).map_or(name.clone(), |r| format!("{name} ({r})")))
}

pub fn cache_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir().map(|h| h.join("Library").join("Caches"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|d| d.is_absolute()).or_else(|| Some(std::env::home_dir()?.join(".cache")));
    base.unwrap_or_else(std::env::temp_dir).join("nova")
}

pub fn scratch_dir() -> std::io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let dir = cache_dir().join("scratch").join(format!("{}-{nanos}", std::process::id()));
    let mut make = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.recursive(true).create(&dir)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_servers_are_kept_and_their_models_follow_what_they_serve() {
        use crate::local::{Found, Server, pretend};
        let mut c = parse("[[servers]]\nname = 'Sync box'\nurl = 'http://box:1234/v1/'\n[[servers]]\nname = 'bad'\nurl = 'file:///x'\n[[servers]]\nname = 'sync BOX'\nurl = 'http://b'");
        assert_eq!(c.servers, [Server { name: "Sync box".into(), url: "http://box:1234".into() }], "no other scheme, no name twice");
        assert_eq!(parse(&render(&c)), c);
        let shown = |c: &Config| c.model_choices().into_iter().filter(|m| m.1.contains("Sync box")).map(|m| m.0).collect::<Vec<_>>();
        pretend("Sync box", "http://box:1234", Found::Up(vec![("a".into(), None), ("b".into(), None)]));
        assert!(c.sync_local() && !c.sync_local());
        assert_eq!(shown(&c), ["a (Sync box)", "b (Sync box)"]);
        c.model = "local:Sync box/b".into();
        pretend("Sync box", "http://box:1234", Found::Up(vec![("a".into(), None)]));
        assert!(c.sync_local());
        assert_eq!((shown(&c).len(), c.model.as_str()), (1, "local:Sync box/b"), "the next prompt must not move to Anthropic by itself");
        pretend("Sync box", "http://box:1234", Found::Down("Not running".into()));
        assert!(!c.sync_local() && shown(&c).is_empty(), "a server that is off leaves the picker but keeps its place");
        c.servers.clear();
        assert!(c.sync_local() && !c.models.iter().any(|m| m.0.contains("Sync box")));
    }

    #[test]
    fn plans_lock_the_models_they_lack_and_unknown_plans_lock_nothing() {
        let cases = [(Some("pro"), "claude-fable-5-2", false), (Some("max"), "claude-fable-5-2", true), (Some("pro"), "claude-opus-5-5", true), (Some("free"), "codex:gpt-6.3-astra", false), (Some("go"), "codex:gpt-6-luna", true), (Some("pro"), "codex:gpt-6.3-astra", true), (None, "claude-fable-5-2", true)];
        for (plan, model, want) in cases {
            assert_eq!(plan_allows(plan, model), want, "{plan:?} {model}");
        }
        assert_eq!([plan_name("max"), plan_name("prolite"), plan_name("edu_plus")], ["Max", "Pro", "Edu plus"]);
    }

    #[test]
    fn a_model_its_provider_stops_listing_leaves_the_list() {
        let mut c = Config { providers: vec!["kiro".into(), "opencode".into()], ..Config::default() };
        let id = |s: &[&str]| s.iter().map(|m| m.to_string()).collect::<Vec<_>>();
        c.add_models(&id(&["kiro:old", "kiro:kept", "kiro:", "opencode:x/free"]));
        c.toggle_model("kiro:kept");
        c.model = "kiro:old".into();
        let had = c.models.len();
        assert!(!c.drop_models(&id(&["kiro:"])) && c.models.len() == had, "a listing that failed names no model, so nothing leaves");
        assert!(c.drop_models(&id(&["kiro:kept", "kiro:new"])) && !c.drop_models(&id(&["kiro:kept", "kiro:new"])));
        let left: Vec<&str> = c.models.iter().map(|m| m.0.as_str()).filter(|m| m.contains(':')).collect();
        assert_eq!(left, ["kiro:kept", "kiro:", "opencode:x/free"], "only that provider's named models leave; Claude's and the others stay");
        assert_eq!(c.model, "claude-fable-5-2", "a default that left hands over to the first model shown");
        assert!(c.hidden_models.contains(&"kiro:kept".to_string()), "a model that is off stays off");
        assert!(c.add_models(&id(&["kiro:old"])), "a model that comes back joins again");
    }

    #[test]
    fn provider_models_join_the_list() {
        let mut c = Config::default();
        let found = ["kiro:claude-opus-5.5".to_string(), "kiro:auto".into(), "gemini:auto".into(), "copilot:".into(), "nope:x".into()];
        assert!(c.add_models(&found) && !c.add_models(&found), "each model joins once");
        assert_eq!(c.model_choices().len(), 4, "a provider that is off adds nothing to the picker");
        c.providers = vec!["kiro".into(), "gemini".into(), "copilot".into()];
        let names: Vec<String> = c.model_choices().into_iter().map(|m| m.0).collect();
        assert_eq!(names[..4], ["Fable 5.2", "Opus 5.5", "Sonnet 5.5", "Haiku 5.5"]);
        assert_eq!(names[4..], ["Opus 5.5 (Kiro)", "Kiro Auto", "Gemini Auto", "Copilot"]);
        c.move_model("kiro:auto", true, false);
        c.rename_model("kiro:auto", "Kiro picks");
        c.toggle_model("claude-fable-5-2");
        let names: Vec<String> = c.model_choices().into_iter().map(|m| m.0).collect();
        assert_eq!(names, ["Opus 5.5", "Sonnet 5.5", "Haiku 5.5", "Kiro picks", "Opus 5.5 (Kiro)", "Gemini Auto", "Copilot"]);
        assert_eq!(c.model, "claude-opus-5-5", "a default that is switched off hands over to the first model left");
        assert_eq!(c.model_rows()[0], ("Fable 5.2".into(), "claude-fable-5-2".into(), false), "a model that is off keeps its row");
        assert_eq!(parse(&render(&c)), c);
        c.toggle_model("kiro:auto");
        assert!(!c.add_models(&found), "a model that is off stays off when its provider lists it again");
        c.move_model("copilot:", true, true);
        c.move_model("claude-opus-5-5", false, true);
        let ids: Vec<String> = c.model_rows().into_iter().map(|m| m.1).collect();
        assert_eq!((ids[0].as_str(), ids[1].as_str(), ids[7].as_str()), ("copilot:", "claude-fable-5-2", "claude-opus-5-5"), "to the top and to the bottom");
        c.toggle_model("claude-fable-5-2");
        assert_eq!(c.model_choices()[1].1, "claude-fable-5-2", "switched on again, it is back in its place");
        let mut one = Config::default();
        CLAUDE_MODELS.iter().for_each(|m| one.toggle_model(m.1));
        assert_eq!(one.model_choices(), [("Haiku 5.5".to_string(), "claude-haiku-5-5".to_string())], "the last model on stays on");
        let old = parse("models = [[\"claude-opus-5-5\", \"Opus\"]]
hidden_models = [\"claude-fable-5-2\"]");
        assert_eq!(old.model_rows().iter().filter(|m| m.2).count(), 3, "a model an older version removed comes back switched off");
    }

    #[test]
    fn quiet_hours_switched_off_come_back_as_they_were() {
        let mut c = Config::default();
        c.toggle_quiet();
        assert_eq!(c.quiet_hours, QUIET, "never set, so the usual night");
        c.quiet_hours = "21:15-06:00".into();
        c.toggle_quiet();
        assert!(c.quiet_hours.is_empty());
        c.toggle_quiet();
        assert_eq!(c.quiet_hours, "21:15-06:00");
    }

    #[test]
    fn launch_options_become_claude_arguments() {
        let mut c = parse("");
        assert_eq!(c.launch_args(None), ["--no-chrome"], "Claude in Chrome is off unless the switch is on, whatever /chrome says");
        assert_eq!(c.model_for("claude-sonnet-5-5"), "claude-sonnet-5-5[1m]");
        assert_eq!(c.model_for("claude-fable-5-2"), "claude-fable-5-2");
        assert_eq!(c.model_for("kiro:claude-sonnet-5.5"), "kiro:claude-sonnet-5.5");
        (c.fast_mode, c.worktree, c.add_dirs, c.chrome, c.persistent, c.timeline) = (true, true, vec![PathBuf::from(r"C:\work")], true, true, true);
        let c = parse(&render(&c));
        assert!(c.fast_mode && !c.persistent, "one mode at a time, also from an older config");
        assert_eq!(c.launch_args(None), ["--chrome", "--add-dir", r"C:\work", "--settings", r#"{"fastMode":true}"#, "--append-system-prompt", PLAN_LINE]);
        assert!(!parse("").cost_estimate && parse(&render(&Config { cost_estimate: true, ..Config::default() })).cost_estimate);
        assert!(parse("").expand_steps && !parse(&render(&Config { expand_steps: false, ..Config::default() })).expand_steps);
        assert!(parse("").tools_in_messages && !parse(&render(&Config { tools_in_messages: false, ..Config::default() })).tools_in_messages);
        let pinned = Config { bar_pins: vec!["tasks".into(), "notes".into()], ..Config::default() };
        assert_eq!((parse(&render(&pinned)).bar_pins, parse("").bar_pins), (pinned.bar_pins, Vec::<String>::new()));
        assert_eq!((c.last_mode.as_str(), parse("last_mode = \"eco\"").last_mode, parse("last_mode = \"x\"").last_mode), ("fast", "eco".into(), String::new()));
        assert_eq!((parse("").run_size, parse("").auto_ultracode), (RUN_SIZE, false));
        assert_eq!(["", "heavy_places = 0", "heavy_places = 5"].map(|t| parse(t).heavy_places), [2, 2, 5]);
        assert_eq!(parse(&render(&Config { heavy_places: 3, ..Config::default() })).heavy_places, 3);
        assert_eq!(["", "idle_end = 0", "idle_end = 30", "idle_end = -1"].map(|t| parse(t).idle_end), [5, 0, 30, 5]);
        assert_eq!(["", "cpu_limit = 40", "cpu_limit = 400"].map(|t| parse(t).cpu_limit), [0, 40, 0]);
        let kept = parse(&render(&Config { idle_end: 0, cpu_limit: 25, ..Config::default() }));
        assert_eq!((kept.idle_end, kept.cpu_limit), (0, 25));
        let ultra = parse(&render(&Config { ultracode: true, run_size: 4, auto_ultracode: true, ..Config::default() }));
        assert_eq!((ultra.mode_on(), ultra.run_size, ultra.auto_ultracode), (Some(4), 4, true));
        assert_eq!(ultra.launch_args(None)[1..3], ["--settings".to_string(), r#"{"ultracode":true}"#.into()], "Claude Code's own ultracode");
        assert!(!Config { model: "codex:gpt-6.3".into(), ..ultra.clone() }.launch_args(None).iter().any(|a| a.contains("ultracode\":")), "other providers are run by Nova");
        let c = Config { eco: true, fast_mode: false, ..c };
        assert_eq!(c.launch_args(None)[3..], ["--append-system-prompt".to_string(), format!("{PLAN_LINE}\n\n{}", c.modes().text(&c.model))]);
        assert_eq!(c.launch_args(Some(std::path::Path::new("."))).last().map(String::as_str), Some("--worktree"), "this repo is a git folder");
        let capped = Config { max_turns: 12, max_budget: 5, append_prompt: " Answer in French. ".into(), ..Config::default() };
        assert_eq!(parse(&render(&capped)).launch_args(None), ["--no-chrome", "--max-turns", "12", "--max-budget-usd", "5", "--append-system-prompt", "Answer in French."]);
        assert_eq!((parse("").build_standards, parse("").idle_cpu, parse("").standards()), (false, IDLE_CPU, String::new()));
        let team = |c: Config, chosen| {
            let mut c = c;
            c.as_thread(chosen);
            (c.eco, c.build_standards)
        };
        assert_eq!(team(parse(""), false), (true, true), "a coordinator's thread starts in Eco with the rules");
        assert_eq!(team(parse(""), true), (false, false), "a mode that was picked stays, none included");
        assert_eq!(team(parse("eco = true"), true), (true, true), "a resumed Eco thread keeps the rules");
        assert_eq!((team(parse("feather = true"), false), team(parse("thread_eco = false"), false)), ((false, false), (false, false)));
        assert_eq!(team(parse("thread_eco = false\nbuild_standards = true"), false), (false, true));
        let lead = |text: &str| {
            let mut c = parse(text);
            c.as_lead();
            c.append_prompt
        };
        assert_eq!((lead(""), lead("thread_eco = false")), (crate::calls::LEAD.to_string(), String::new()));
        assert!(lead("append_prompt = \"Answer in French.\"").starts_with("Answer in French.\n\n# Threads"));
        let small = parse("idle_cpu = 0.3\nidle_memory = 2");
        assert_eq!((small.idle_cpu, small.idle_memory, parse(&render(&small)) == small), (0.3, 2.0, true));
        assert!(render(&small).contains("idle_cpu = 0.3\n") && render(&small).contains("idle_memory = 2\n"), "whole numbers stay whole for older versions");
        assert_eq!((parse("idle_cpu = -4").idle_cpu, parse("idle_cpu = nan").idle_cpu, parse("idle_cpu = 900").idle_cpu), (0.0, 0.0, 100.0));
        let strict = Config { build_standards: true, standards_off: crate::standards::GROUPS.iter().map(|g| g.id.to_string()).filter(|id| id != "performance").collect(), idle_cpu: 0.0, idle_memory: 300.0, ..Config::default() };
        let strict = parse(&render(&strict));
        assert!((strict.idle_cpu, strict.idle_memory) == (0.0, 300.0) && strict.launch_args(None)[1] == "--append-system-prompt" && strict.launch_args(None)[2] == strict.standards());
        assert!(!strict.standards().contains("Reliability:") && strict.standards().starts_with("# Build standards"));
        for (chosen, size) in [(true, "400k"), (false, "1M")] {
            let early = Config { compact_early: Some(chosen), ..Config::default() };
            assert_eq!(parse(&render(&early)).launch_args(None), ["--no-chrome", "--autocompact", size]);
            assert_eq!(parse(&render(&early)), early);
        }
        assert_eq!(["true", "false", "\"off\"", "3"].map(|v| parse(&format!("compact_early = {v}")).compact_early), [Some(true), None, Some(false), None], "an old false was only the default");
        let mut c = Config::default();
        let said = [true, true, false, false, false].map(|own| {
            c.toggle_compact(own);
            c.compact_early
        });
        assert_eq!(said, [Some(false), None, Some(true), None, Some(true)], "back to what Claude Code does means following it again");
        let shown = Config { thinking: true, suggestions: true, ..Config::default() };
        assert_eq!(parse(&render(&shown)).launch_args(None), ["--no-chrome", "--thinking-display", "summarized", "--prompt-suggestions", "true"]);
        assert_eq!(env_vars("# note
FOO=1
 BAR = \"two words\" 
bad line
=x"), [("FOO".into(), "1".into()), ("BAR".into(), "two words".into())]);
    }

    #[test]
    fn a_removed_sibling_worktree_and_a_build_folder_belong_to_their_repo() {
        let root = std::env::temp_dir().join(format!("nova-owner-of-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&root);
        for d in ["api/.git", "api/src", "api/target/check/work/.git", "api-web/.git", "api-notes", "plain"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let of = |f: &str| owner_of(&root.join(f)).map(|o| o.strip_prefix(&root).unwrap().to_str().unwrap().to_string());
        let (api, web) = (Some("api".to_string()), Some("api-web".to_string()));
        assert_eq!(["api-fix", "api-wt/mail", "api-web-fix"].map(of), [api.clone(), api.clone(), web], "the longest name wins");
        assert_eq!(of("ghost-wt-ui").as_deref(), Some("ghost"), "a worktree by its name, though the repo is gone too");
        assert_eq!(["api/target/check/work", "api/.nova/x", "api/node_modules"].map(of), [(); 3].map(|_| api.clone()));
        assert_eq!(["api", "api/src", "api/gone", "api-web", "api-notes", "plain", "plain-old", "plain/target/x", "other"].map(of), [(); 9].map(|_| None));
        _ = std::fs::remove_dir_all(&root);
        assert_eq!(owner_of(Path::new("//wsl.localhost/None/api/target/x")), None, "a look at a WSL folder would start WSL");
    }

    #[test]
    fn a_chat_stays_on_the_login_it_was_made_on_and_a_missing_login_falls_back_to_main() {
        let key = |saved: Option<&str>, model: &str, there: &[&str]| {
            let mut c = Config { account: Some("Home".into()), logins: [("codex".to_string(), "Work".to_string())].into(), ..Config::default() };
            c.stay_on(saved, model, |n| there.contains(&n));
            c.login_key(model)
        };
        let all = ["Home", "Work", "Side"];
        assert_eq!(key(None, "codex:gpt-6", &all), "codex", "a chat from before logins were saved ran on the main login");
        assert_eq!(key(None, "claude-opus-5-5", &all), "claude/Home", "a Claude chat with none saved uses the account in use, as before");
        assert_eq!((key(Some("codex/Side"), "codex:gpt-6", &all), key(Some("claude"), "claude-opus-5-5", &all)), ("codex/Side".into(), "claude".into()));
        assert_eq!(key(Some("codex/Side"), "codex:gpt-6", &["Work"]), "codex/Work", "a removed login gives way to the one in use");
        assert_eq!(key(Some("codex/Side"), "codex:gpt-6", &[]), "codex");
        let mut c = Config { account: Some("Home".into()), logins: [("codex".to_string(), "Work".to_string())].into(), ..Config::default() };
        assert_eq!(c.settle_logins(|n| n == "Home"), [("codex".to_string(), "Work".to_string())]);
        assert!(c.settle_logins(|n| n == "Home").is_empty() && c.login_key("codex:gpt-6") == "codex" && c.account.as_deref() == Some("Home"), "it says so once");
    }

    #[test]
    fn a_worktree_is_listed_under_its_main_folder_and_a_handoff_stays_in_it() {
        let root = std::env::temp_dir().join(format!("nova-home-of-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&root);
        let api = root.join("api");
        let (near, far, gone) = (api.join(".claude").join("worktrees").join("fix"), root.join("trees").join("far"), api.join(".claude").join("worktrees").join("gone"));
        for d in [&api.join("src"), &api.join("target"), &near.join("src"), &near.join("new"), &far] {
            std::fs::create_dir_all(d).unwrap();
        }
        for (tree, link) in [(&near, "../../../.git/worktrees/fix".to_string()), (&far, api.join(".git").join("worktrees").join("far").display().to_string())] {
            std::fs::create_dir_all(api.join(".git").join("worktrees").join(tree.file_name().unwrap())).unwrap();
            std::fs::write(tree.join(".git"), format!("gitdir: {link}\n")).unwrap();
            std::fs::write(api.join(".git").join("worktrees").join(tree.file_name().unwrap()).join("gitdir"), tree.join(".git").display().to_string()).unwrap();
        }
        assert_eq!([&near, &far, &gone, &near.join("new"), &api].map(|f| home_of(f)), [(); 5].map(|_| api.clone()), "a removed worktree and a folder only the worktree has count as the main folder");
        assert_eq!(home_of(&near).as_os_str(), api.as_os_str());
        assert_eq!([home_of(&near.join("src")), home_of(&api.join("src")), home_of(&root)], [api.join("src"), api.join("src"), root.clone()]);
        assert_eq!(home_of(Path::new("ssh://joe@dev/srv/api/.claude/worktrees/fix")), Path::new("ssh://joe@dev/srv/api"));

        assert_eq!(carried_to(&near.join("src"), &api), near, "the new chat works at the top of the worktree");
        assert_eq!(carried_to(&near, &api.join("src")), near.join("src"));
        assert_eq!(carried_to(&far, &api), far);
        assert_eq!(carried_to(&far, &root), root, "a chat that moved into another project's worktree hands off in its own folder");
        if cfg!(windows) {
            let long = api.canonicalize().unwrap();
            let api = PathBuf::from(long.to_string_lossy().trim_start_matches(r"\\?\"));
            let odd = PathBuf::from(api.join("src").to_string_lossy().to_uppercase());
            assert_eq!([home_of(&odd), home_of(&odd.join("Gone"))], [api.join("src"), api.join("src").join("Gone")], "one folder in two spellings is one folder");
            assert_eq!(home_of(Path::new("//wsl.localhost/None/Srv")), Path::new("//wsl.localhost/None/Srv"));
        }
        assert_eq!([carried_to(&gone, &api), carried_to(&api.join("target"), &api)], [api.clone(), api.clone()], "a removed worktree or a cd elsewhere goes back to the chat's folder");
        _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remote_control_starts_by_itself_only_in_the_folders_chosen() {
        let root = std::env::temp_dir().join(format!("nova-remote-default-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&root);
        let (api, other, tree) = (root.join("api"), root.join("api-two"), root.join("trees").join("fix"));
        let link = api.join(".git").join("worktrees").join("fix");
        for d in [&link, &api.join("src"), &other, &tree.join("src")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", link.display())).unwrap();
        std::fs::write(link.join("gitdir"), tree.join(".git").display().to_string()).unwrap();
        let places = [api.clone(), api.join("src"), other.clone(), tree.clone(), tree.join("src")];
        let on = |c: &Config| places.each_ref().map(|p| c.remote_in(p));
        let mut c = Config { remote_folders: vec![api.clone()], ..Config::default() };
        assert_eq!(on(&c), [false; 5], "off until switched on");
        c.remote_default = true;
        assert_eq!(on(&c), [true; 5]);
        c.remote_scope = "only".into();
        assert_eq!(on(&c), [true, true, false, true, true], "subfolders and worktrees count, a folder with a longer name does not");
        c.remote_scope = "except".into();
        assert_eq!(on(&c), [false, false, true, false, false]);
        c.remote_folders = vec![api.join("src")];
        assert_eq!(on(&c), [true, false, true, true, false], "a worktree's subfolder is the main folder's subfolder");
        assert_eq!(parse(&render(&c)), c);
        assert_eq!(parse("remote_scope = \"x\"").remote_scope, "all");
        assert_eq!(parse("dashboard = [\"tasks\", \"gone\", 3, \"usage\", \"tasks\"]").dashboard, ["tasks", "usage", "updates"], "an unknown section or a second copy is left out, and a section newer than the list joins it");
        assert_eq!((parse("dashboard = []").dashboard, parse("dashboard = 1").dashboard), (vec!["updates".to_string()], Config::default().dashboard));
        let mut chosen = parse("dashboard = [\"worktrees\", \"usage\"]");
        chosen.dashboard.retain(|s| s != "updates");
        assert_eq!(parse(&render(&chosen)).dashboard, ["worktrees", "usage"], "a section switched off stays off");
        chosen.dashboard.clear();
        assert!(parse(&render(&chosen)).dashboard.is_empty());
        assert_eq!(parse("bar_pins = [\"tasks\", \"dispatch\", \"notes\"]").bar_pins, ["tasks", "notes"], "its More row is gone, so its pin goes too");
        _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn each_kind_of_notification_has_its_switch_under_the_one_for_all() {
        use crate::toast::Kind::{self, *};
        let kinds: [Kind; 9] = [Permission, Question, Plan, Finished, Failed, Usage, Limit, Update, Running];
        let told = |text: &str| parse(text).tells(Asked).then(|| kinds.map(|k| parse(text).tells(k))).unwrap();
        assert_eq!(told(""), [true; 9]);
        let keys = ["alert_permission", "alert_question", "alert_plan", "alert_finished", "alert_failed", "usage_alerts", "alert_limit", "alert_updates", "alert_running"];
        for (i, key) in keys.iter().enumerate() {
            let c = parse(&format!("notifications = true\nalert_question = true\nalert_plan = true\nalert_failed = true\n{key} = false").replacen(&format!("{key} = true\n"), "", 1));
            assert_eq!(kinds.map(|k| c.tells(k)), std::array::from_fn(|k| k != i), "{key}");
            assert_eq!(parse(&render(&c)), c);
        }
        assert_eq!(told("notifications = false"), [false; 9], "all of them at once, and only what you asked for by hand still answers");
        let off = parse("alert_permission = false\nalert_finished = false");
        assert!(!off.notifications && kinds.iter().all(|k| Config { notifications: true, ..off.clone() }.tells(*k)), "an older config with notifications off stays off, and turning them on brings every kind");
        assert_eq!(told("alert_permission = false"), [false, false, false, true, true, true, true, true, true], "the old switch covered questions and plans too");
        assert_eq!(told("alert_finished = false")[3..5], [false, false]);
    }

    #[test]
    fn a_scratch_folder_has_no_name_to_show() {
        assert_eq!(folder_name(&Path::new(r"C:\work").join("nova")).as_deref(), Some("nova"));
        assert_eq!(folder_name(&Path::new(r"C:\Users\me\AppData\Local").join("nova").join("scratch").join("222124-1796693993000000000")), None);
    }

    #[test]
    fn updates_install_by_themselves_unless_turned_off() {
        assert!(parse("").install_updates);
        let off = Config { install_updates: false, ..Config::default() };
        assert!(!parse(&render(&off)).install_updates);
    }

    #[test]
    fn empty_text_gives_defaults() {
        let c = parse("");
        assert_eq!(c, Config::default());
        assert_eq!((c.model.as_str(), c.effort.as_str(), c.mode.as_str()), ("claude-fable-5-2", "high", "auto"));
        assert_eq!(parse("not [valid"), Config::default());
    }

    #[test]
    fn the_theme_follows_the_setting_and_the_zoom_keeps_to_steps_of_ten() {
        let of = |theme: &str| parse(&format!("theme = '{theme}'"));
        assert_eq!(["dark", "light", "system", "beige"].map(|t| [of(t).light(false), of(t).light(true)]), [[false; 2], [true; 2], [false, true], [false; 2]]);
        assert_eq!(parse("").theme, "dark");
        assert_eq!(["", "zoom = 10", "zoom = 126", "zoom = 124", "zoom = 9000", "zoom = -4", "zoom = 'big'"].map(|t| parse(t).zoom), [100, 50, 130, 120, 200, 50, 100]);
    }

    #[test]
    fn round_trips_awkward_paths() {
        let mut c = Config::default();
        c.model = "claude-opus-4".into();
        c.set_folder(Some(PathBuf::from("C:\\Users\\Joe's Stuff\\my project")));
        (c.alert_finished, c.reduced_motion, c.window, c.maximized) = (false, Some(true), Some([-1200, 40, 1280, 800]), true);
        (c.frame_rate, c.alert_sound, c.tray_notice, c.hover_tips) = ("30".into(), false, true, false);
        (c.alert_subagents, c.alert_scripted, c.artifacts, c.computer) = (false, false, true, true);
        (c.diff_split, c.fade_minutes, c.account, c.step_text) = (true, 0, Some("Work key".into()), "error".into());
        (c.empty_hint, c.max_strands, c.cursor_trail, c.chrome) = (false, 12, false, true);
        (c.blinking_stars, c.star_density, c.privacy) = (false, "high".into(), "always".into());
        (c.theme, c.zoom, c.preview_share, c.links_in_preview) = ("system".into(), 130, 0.625, false);
        (c.bend_space, c.bend_strands, c.open_on_send) = (false, false, false);
        (c.keep_awake, c.quiet_fullscreen, c.quiet_hours, c.quiet_kept) = (true, true, "22:30-07:00".into(), "23:00-06:00".into());
        c.hotkeys.insert("model".into(), "Ctrl+Shift+M".into());
        c.strand_colors.insert("opus".into(), 0x7FE3C4);
        let every = Schedule { when: crate::schedule::When::Every(1800), prompt: "run the \"tests\"\nthen report".into(), folder: c.folder.clone(), model: "claude-haiku-5-5".into(), effort: "low".into(), mode: "auto".into(), next: 1_800_000_000, chat: None, title: String::new(), failed: None, waiting: None, queued: false, stall: None, news: String::new() };
        let kept = Schedule { chat: Some("s-1".into()), title: "Fix \"it\"".into(), failed: Some(crate::schedule::NOT_FOUND.into()), waiting: Some(1_800_000_001), ..every.clone() };
        c.schedules = vec![every.clone(), kept, Schedule { chat: Some(String::new()), ..every.clone() }, Schedule { when: crate::schedule::When::Daily(545), folder: None, ..every.clone() }, Schedule { when: crate::schedule::When::On(crate::schedule::Event::Issue), next: crate::schedule::FAR, waiting: Some(5), news: "> New issue #7".into(), ..every }];
        (c.catch_up, c.calls, c.status_channel, c.shared_memory, c.unified_instructions, c.share, c.continue_on_reset) = (true, true, true, true, true, true, true);
        assert!(!parse("").artifacts && !Config::default().agent_env().iter().any(|v| v.0 == "CLAUDE_CODE_ARTIFACT"), "Claude Artifacts are off until switched on");
        assert_eq!(c.agent_env()[0], ("CLAUDE_CODE_ARTIFACT".into(), "1".into()));
        let planned = parse(&render(&Config { timeline: true, ..Config::default() })).agent_env();
        assert!(TODO_TOOLS.iter().all(|(k, v)| planned.iter().any(|e| e.0 == *k && e.1 == *v)), "newer Claude models get no todo tool unless Nova asks for it");
        assert!(!Config::default().agent_env().iter().any(|e| TODO_TOOLS[0].0 == e.0), "the timeline is off until switched on");
        assert!(!Config::default().estimates && !parse("").estimates && parse(&render(&Config { estimates: true, ..Config::default() })).estimates, "time estimates are off until switched on");
        assert!(!Config::default().open_chrome && !parse("").open_chrome && parse(&render(&Config { open_chrome: true, ..Config::default() })).open_chrome, "Chrome opens by itself only once switched on");
        assert!(!Config::default().lessons && !parse("").lessons && parse(&render(&Config { lessons: true, ..Config::default() })).lessons, "learning is off until switched on");
        assert!(!Config::default().accept_lessons && !parse("").accept_lessons && parse(&render(&Config { accept_lessons: true, ..Config::default() })).accept_lessons, "lessons wait for the user until switched on");
        assert!(!Config::default().unified_instructions && !parse("").unified_instructions, "one instructions file is off until switched on");
        (c.switch_on_limit, c.provider_order) = (true, vec!["codex".into(), "claude/Work key".into(), "claude".into()]);
        c.switch_login = true;
        c.use_login("codex", Some("Work"));
        assert_eq!((c.login_key("codex:gpt-6"), c.login_key("gemini:auto"), c.login_key("claude-opus-5-5")), ("codex/Work".into(), "gemini".into(), "claude/Work key".into()));
        (c.terminal_shell, c.file_editor) = ("cmd".into(), "zed".into());
        c.voice = crate::voice::Setup { mic: "{0.0.1.00000000}.{a1}".into(), voice: "HKEY_LOCAL_MACHINE\\Voices\\DAVID".into(), rate: -3, volume: 50, pause: 2000 };
        assert_eq!(parse("reading_speed = 99\nreading_volume = -5\nspeech_pause_ms = 9000000000").voice, crate::voice::Setup { rate: 10, volume: 10, pause: 3000, ..Default::default() });
        c.remotes = vec![
            Host { name: "Dev box".into(), remote: Remote::Ssh { target: "joe@dev.example.com".into(), port: Some(2222) }, folder: "/home/joe/it's here".into(), password: true },
            Host { name: "Ubuntu".into(), remote: Remote::Wsl { distro: "Ubuntu-24.04".into() }, folder: "~".into(), password: false },
        ];
        (c.dispatch, c.dispatch_all) = (c.folder.clone(), true);
        c.projects_parent = c.folder.clone();
        c.set_folder(Some(c.remotes[0].remote.path("/home/joe/api")));
        assert_eq!(parse(&render(&c)), c);
        assert!(!render(&c).contains("hunter2") && !render(&c).contains("secret"), "a remote stores a switch, never a password");
        let bad = parse("[[remotes]]
name = \"x\"
kind = \"ssh\"
target = \"-oProxyCommand=calc\"
[[remotes]]
name = \"y\"
kind = \"wsl\"
distro = \"Ubuntu\"
folder = \"relative\"");
        assert_eq!((bad.remotes.len(), bad.remotes[0].folder.as_str()), (1, "~"), "a target that could become an ssh option is dropped, a bad folder falls back to home");
        assert_eq!(parse("[strand_colors]
opus = \"#7fe3c4\"
bogus = \"#GGGGGG\"
haiku = \"blue\"").strand_colors, c.strand_colors, "bad colours are dropped");
        assert_eq!((c.key("model"), c.key("allow"), c.key("nope")), ("Ctrl+Shift+M", "Ctrl+Y", ""));
        assert!(parse("[hotkeys]\nbogus = \"Ctrl+B\"").hotkeys.is_empty(), "unknown actions are dropped");
        assert_eq!(parse("window = [1, 2, 3]").window, None, "a short window list is ignored");
    }

    #[test]
    fn a_project_keeps_its_threads_through_a_handoff_and_drops_the_oldest_resolved_one() {
        let work = Path::new("work").join("api");
        let mut c = Config { add_dirs: vec!["shared".into()], ..Config::default() };
        c.projects = vec![Project { folder: work.clone(), folders: vec!["web".into(), "shared".into()], coordinator: "lead".into(), ..Project::default() }, Project::default()];
        for n in 0..MOST_THREADS {
            c.projects[0].add_thread(&format!("t{n}"), "job");
        }
        c.thread("t3").unwrap().resolved = true;
        c.projects[0].add_thread("new", "job");
        assert!(c.projects[0].threads.len() == MOST_THREADS && c.project_of("t3").is_none() && c.project_of("t0").is_some());
        assert!(c.project_of("").is_none(), "a project with no coordinator owns no chat");
        assert!(c.relink("lead", "lead2") && c.relink("t0", "t0b") && !c.relink("stranger", "x"));
        assert!(c.projects[0].coordinator == "lead2" && c.project_of("t0b").is_some() && c.project_of("t0").is_none());
        c.projects[0].paused = true;
        assert!(c.paused("t0b") && c.paused("lead2") && !c.paused("stranger"));
        assert_eq!((c.dirs_for(&work), c.dirs_for(Path::new("else"))), (vec!["shared".into(), "web".into()], vec![PathBuf::from("shared")]), "only the project's main folder brings its other folders");
        c.projects.push(Project { folder: work.join("deep"), ..Project::default() });
        assert_eq!([work.join("tree"), "web".into(), work.join("deep").join("x")].map(|f| c.project_at(&f)), [Some(0), Some(0), Some(2)], "a folder inside a project belongs to the closest one");
        c.projects.remove(1);
        assert_eq!(c.project_at(Path::new("else")), None);
        c.lead(0, "lead3");
        assert!(c.projects[0].coordinator == "lead3" && !c.paused("t0b") && c.relink("lead3", "lead2"));
        assert!(c.forget(&["lead2", "t0b"]) && !c.forget(&["lead2"]));
        assert!(c.projects[0].coordinator.is_empty() && c.project_of("t0b").is_none());
    }

    #[test]
    fn notes_folders_round_trip_and_a_project_uses_its_own() {
        let off = parse("");
        assert!(off.notes_folder.is_none() && !off.notes_auto && off.notes_for("", Path::new("/work/api")).is_none(), "off until chosen");
        let own = Project { name: "api".into(), folder: "/work/api".into(), notes: Some("/notes/api".into()), coordinator: "c1".into(), ..Project::default() };
        let c = parse(&render(&Config { notes_folder: Some("/notes/all".into()), notes_never: vec!["/notes/all/private".into()], notes_auto: true, projects: vec![own], ..Config::default() }));
        assert!(c.notes_auto && c.notes_never == [PathBuf::from("/notes/all/private")]);
        let root = |id: &str, folder: &str| c.notes_for(id, Path::new(folder)).unwrap().root;
        assert_eq!([root("", "/work/api/src"), root("c1", "/else"), root("", "/else")], ["/notes/api", "/notes/api", "/notes/all"].map(PathBuf::from));
        assert_eq!(c.notes_places().len(), 2);
    }

    #[test]
    fn the_design_system_round_trips_and_a_project_overrides_it_in_all_its_folders() {
        assert_eq!((parse("").design_on, parse("").rules()), (false, String::new()));
        let base = std::env::temp_dir().join(format!("nova-design-{}", std::process::id()));
        let (api, docs) = (base.join("api"), base.join("docs"));
        let odd = "Say \"hi\" \\ ''' \"\"\" $HOME %PATH%\n[projects]\nkey = 1 # 🎨";
        let mut c = Config { design_on: true, ..parse("") };
        (c.design[0], c.design[4], c.design[crate::design::NOTES]) = ("Inter".into(), "not a colour".into(), odd.into());
        let mut p = Project { name: "api".into(), folder: api.clone(), folders: vec![docs.clone()], design_file: "docs/DESIGN.md".into(), ..Project::default() };
        p.design[0] = "Söhne".into();
        c.projects = vec![p];
        let back = parse(&render(&c));
        assert_eq!((back.design_on, &back.design, &back.projects), (true, &c.design, &c.projects));
        let at = |c: &Config, f: Option<PathBuf>| Config { folder: f, ..c.clone() }.design();
        assert!([None, Some(base.clone())].into_iter().all(|f| at(&c, f).contains("Heading font: Inter\n")));
        for f in [api.clone(), docs.clone(), docs.join("deep"), api.join(".claude").join("worktrees").join("x")] {
            assert!(at(&c, Some(f.clone())).contains("Heading font: Söhne\n- Notes: Say \"hi\""), "{f:?}");
        }
        let tree = api.join(".claude").join("worktrees").join("x");
        let file = |root: &Path| root.join("docs").join("DESIGN.md");
        let tells = |c: &Config, f: &Path, root: &Path| at(c, Some(f.into())).contains(&format!("read `{}`", file(root).display()));
        assert!(!at(&c, Some(api.clone())).contains("Design file"), "a file that is not there is not sent");
        std::fs::create_dir_all(api.join("docs")).unwrap();
        std::fs::create_dir_all(api.join("src")).unwrap();
        std::fs::write(file(&api), "x").unwrap();
        assert!([&api, &docs, &api.join("src"), &tree].iter().all(|f| tells(&c, f, &api)), "the project's copy, from any folder");
        std::fs::create_dir_all(tree.join("docs")).unwrap();
        std::fs::write(file(&tree), "x").unwrap();
        assert!(tells(&c, &tree, &tree) && tells(&c, &tree.join("src"), &tree) && tells(&c, &api.join("src"), &api), "a worktree has its own copy");
        _ = std::fs::remove_dir_all(&base);
        let mut far = c.clone();
        (far.projects[0].folder, far.projects[0].folders) = ("ssh://me@box/srv/api".into(), Vec::new());
        assert!(at(&far, Some("ssh://me@box/srv/api/src".into())).contains("read `/srv/api/docs/DESIGN.md`"));
        let mut guest = Project { name: "guest".into(), folder: base.join("guest"), folders: vec![api.clone()], ..Project::default() };
        guest.design[0] = "Guest".into();
        let shared = Config { projects: vec![c.projects[0].clone(), guest], ..c.clone() };
        assert!([api.clone(), tree.clone()].into_iter().all(|f| at(&shared, Some(f)).contains("Söhne")), "the folder's own project wins");
        let args = Config { folder: Some(api.clone()), ..c.clone() }.launch_args(None);
        assert_eq!((args.len(), args[1].as_str()), (3, "--append-system-prompt"));
        assert!(args[2].ends_with("key = 1 # 🎨") && !args[2].contains("not a colour"));
        c.design_on = false;
        assert!(at(&c, None).is_empty() && at(&c, Some(api.clone())).contains("Söhne") && !at(&c, Some(api.clone())).contains("Notes"), "a project's own values do not need the global ones");
        (c.design_on, c.projects[0].design_off) = (true, true);
        assert!(at(&c, Some(api)).is_empty() && parse(&render(&c)).projects[0].design_off);
    }

    #[test]
    fn projects_round_trip_open_with_their_defaults_and_pin_files_on_a_new_chat() {
        let work = Path::new("Joe's Stuff").join("Taxes 2026");
        let mut c = Config::default();
        c.projects = vec![
            Project { name: "Taxes 2026".into(), folder: work.clone(), folders: vec![PathBuf::from(r"D:\ref")], pinned: vec![work.join("notes.md"), work.join("receipts").join("march list.txt"), PathBuf::from(r"D:\ref\rates.md")], model: "claude-opus-5-5".into(), effort: String::new(), mode: "plan".into(), paused: true, coordinator: "lead".into(), threads: vec![Thread { id: "t1".into(), title: "Sort \"March\"".into(), resolved: true }], ..Project::default() },
            Project { name: "api".into(), folder: PathBuf::from(r"C:\work\api"), ..Project::default() },
        ];
        assert_eq!(parse(&render(&c)), c);
        assert!(parse("[[projects]]\nname = \"no folder\"").projects.is_empty(), "a project without a folder is dropped");
        c.use_project(0);
        assert_eq!((c.folder.as_ref(), c.model.as_str(), c.effort.as_str(), c.mode.as_str()), (Some(&work), "claude-opus-5-5", "high", "plan"), "an unset default leaves the bar's");
        assert_eq!(c.with_pins(&work, "sum it up"), "@notes.md @\"receipts/march list.txt\" @D:/ref/rates.md sum it up");
        assert_eq!(c.with_pins(&work, "/review"), "/review", "a slash command keeps its place");
        assert_eq!(c.with_pins(Path::new(r"C:\work\api"), "hi"), "hi");
        assert_eq!(c.with_pins(Path::new(r"C:\elsewhere"), "hi"), "hi");
        let base = projects_dir(false).unwrap().join("config");
        _ = std::fs::remove_dir_all(&base);
        assert_eq!(new_project(&base, " Taxes "), Ok(base.join("Taxes")));
        assert!(base.join("Taxes").is_dir());
        assert!(new_project(&base, "Taxes").is_err_and(|e| e.ends_with("already exists")));
        for bad in ["", "  ", "a/b", r"a\b", "c:", ".."] {
            assert!(new_project(&base, bad).is_err(), "{bad:?} is refused");
        }
        _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_old_adaptive_switch_maps_to_a_frame_rate_and_each_choice_caps_the_frame_interval() {
        let rate = |text: &str| parse(text).frame_rate;
        assert_eq!((rate(""), rate("adaptive_frame_rate = true"), rate("adaptive_frame_rate = false")), ("adaptive".into(), "adaptive".into(), "240".into()));
        assert_eq!(rate("adaptive_frame_rate = false\nframe_rate = \"60\""), "60", "the new key wins");
        assert_eq!(rate("frame_rate = \"0\"\nadaptive_frame_rate = false"), "240", "an unknown rate falls back to the old key");
        assert!(!render(&parse("adaptive_frame_rate = false")).contains("adaptive_frame_rate"), "the old key is not written back");
        let cap = |r: &str| Config { frame_rate: r.into(), ..Config::default() }.frame_cap().map(|d| d.as_secs_f64() * 1000.0);
        let ms: Vec<_> = FRAME_RATES.iter().map(|r| cap(r.1).map(|m| (m * 100.0).round() / 100.0)).collect();
        assert_eq!(ms, [Some(66.67), Some(33.33), Some(16.67), Some(8.33), Some(4.17), None]);
    }

    #[test]
    fn binding_a_taken_chord_swaps_and_defaults_are_not_stored() {
        let mut c = Config::default();
        assert_eq!(c.bind("allow", "Ctrl+N"), Some("deny"));
        assert_eq!((c.key("allow"), c.key("deny")), ("Ctrl+N", "Ctrl+Y"));
        assert_eq!(c.bind("allow", "Ctrl+Y"), Some("deny"));
        assert!(c.hotkeys.is_empty(), "both are back on their defaults");
        assert_eq!(c.bind("model", "Alt+J"), None);
        assert_eq!(c.hotkeys.get("model").map(String::as_str), Some("Alt+J"));
        assert_eq!(c.bind("peek", "Alt+N"), Some("next_agent"));
        assert_eq!((c.key("peek"), c.key("next_agent")), ("Alt+N", ""), "only Peek works on a bare Space");
    }

    #[test]
    fn tab_is_not_a_default_hotkey_and_a_saved_binding_beats_a_new_default() {
        assert!(HOTKEYS.iter().all(|h| !h.2.ends_with("Tab") || h.2.starts_with("Ctrl+")), "bare Tab and Shift+Tab move focus");
        let c = parse("[hotkeys]\nstop = \"Alt+Z\"");
        assert_eq!((c.key("stop"), c.key("fold")), ("Alt+Z", ""), "the saved binding wins and the default steps aside");
        assert_eq!(Config::default().key("fold"), "Alt+Z");
    }

    #[test]
    fn starred_and_archived_sessions_and_grouping_round_trip() {
        let c = Config { starred: vec!["a".into()], archived: vec!["b".into(), "c".into()], archived_folders: vec![("/w/old".into(), 1_766_000_000)], group_sessions: true, folder_order: vec!["/w/b".into(), "/w/a".into()], ..Config::default() };
        assert_eq!(parse(&render(&c)), c);
        let d = parse("");
        assert!(d.starred.is_empty() && d.archived.is_empty() && d.archived_folders.is_empty() && !d.group_sessions && d.folder_order.is_empty());
    }

    #[test]
    fn an_archived_folder_takes_everything_under_it_and_comes_back_whole() {
        let mut c = Config::default();
        c.archive_folder(Path::new("/work/api/docs"));
        c.archive_folder(Path::new("/work/api"));
        assert_eq!(c.archived_folders.len(), 1, "the folder above takes in the one below");
        assert_eq!(["/work/api", "/work/api/src", "/work/api2", "/work"].map(|f| c.put_away(Path::new(f))), [true, true, false, false]);
        assert!(!c.bring_back(Path::new("/work/api2")) && c.bring_back(Path::new("/work/api/src")) && c.archived_folders.is_empty());
    }

    #[test]
    fn pull_request_automation_defaults_round_trip_and_a_bad_merge_method_falls_back() {
        let c = Config { auto_fix: true, auto_merge: true, auto_comments: true, merge_method: "rebase".into(), ..Config::default() };
        assert_eq!(parse(&render(&c)), c);
        let d = parse("");
        assert_eq!((d.auto_fix, d.auto_merge, d.auto_comments, d.merge_method.as_str()), (false, false, false, "squash"));
        assert_eq!(parse("merge_method = \"--admin\"").merge_method, "squash");
    }

    #[test]
    fn the_usage_ring_layout_and_the_shown_provider_round_trip_and_bad_values_fall_back() {
        let c = Config { usage_rings: "cycle".into(), rings_shown: "kiro".into(), ..Config::default() };
        assert_eq!(parse(&render(&c)), c);
        assert_eq!((parse("").usage_rings.as_str(), parse("").rings_shown.as_str()), ("side", ""), "side by side is the default");
        assert!(parse("").usage_numbers && !parse("usage_numbers = false").usage_numbers);
        assert!(parse("").usage_letters && !parse("usage_letters = false").usage_letters);
        assert!(parse("").usage_alerts && !parse("usage_alerts = false").usage_alerts);
        let c = Config { usage_numbers: false, usage_letters: false, usage_alerts: false, ..Config::default() };
        assert_eq!(parse(&render(&c)), c);
        assert_eq!((parse("usage_rings = \"x\"\nrings_shown = \"nope\"").usage_rings.as_str(), parse("rings_shown = \"nope\"").rings_shown.as_str()), ("side", ""));
    }

    #[test]
    fn set_folder_orders_dedupes_and_caps() {
        let mut c = Config::default();
        for i in 0..10 {
            c.set_folder(Some(PathBuf::from(format!("f{i}"))));
        }
        assert_eq!(c.recent.len(), 8);
        assert_eq!(c.recent[0], PathBuf::from("f9"));
        c.set_folder(Some(PathBuf::from("f5")));
        assert_eq!(c.recent[0], PathBuf::from("f5"));
        assert_eq!(c.recent.iter().filter(|p| **p == PathBuf::from("f5")).count(), 1);
        assert_eq!(c.recent.len(), 8);
        c.set_folder(None);
        assert_eq!(c.folder, None);
        assert_eq!(c.recent.len(), 8);
    }

    #[cfg(unix)]
    #[test]
    fn scratch_folders_are_the_users_own() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch_dir().unwrap();
        assert!(!dir.starts_with("/tmp") && folder_name(&dir).is_none(), "{}", dir.display());
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn a_damaged_settings_file_is_kept_aside_and_an_unreadable_one_is_never_written() {
        let dir = std::env::temp_dir().join(format!("nova-kept-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (path, whole) = (dir.join("config.toml"), |t: &str| t.parse::<Table>().is_ok());
        assert_eq!(read_kept(&path, whole), None);
        write_whole(&path, "a = 1").unwrap();
        assert_eq!(read_kept(&path, whole).as_deref(), Some("a = 1"));
        assert!(!dir.join("config.toml.bad").exists());
        std::fs::write(&path, b"a = \xff").unwrap();
        assert_eq!([None, Some(""), Some("a = \u{fffd}"), Some("a = 1"), Some("mode = \"plan\"")].map(|t| kept(t).mode), ["auto", "default", "default", "auto", "plan"]);
        assert!(read_kept(&path, whole).is_some());
        write_whole(&path, "a = 2").unwrap();
        assert_eq!(std::fs::read(dir.join("config.toml.bad")).unwrap(), b"a = \xff");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "no half-written file is left");
        let blocked = dir.join("rules.toml");
        std::fs::create_dir(&blocked).unwrap();
        assert_eq!(read_kept(&blocked, whole).as_deref(), Some(""));
        assert!(write_whole(&blocked, "x").is_err() && blocked.is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saves_run_on_their_own_thread_and_the_last_text_of_each_file_is_on_disk_at_the_end() {
        let dir = std::env::temp_dir().join(format!("nova-saves-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        for n in 0..50 {
            save_whole(&dir.join("a.toml"), &format!("n = {n}"));
            save_whole(&dir.join("b.json"), &n.to_string());
        }
        finish_saves();
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        assert_eq!((read("a.toml"), read("b.json")), ("n = 49".into(), "49".into()));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "no half-written file is left");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
