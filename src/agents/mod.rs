pub mod acp;
pub mod chats;
pub mod chrome;
pub mod compact;
pub mod attach;
pub mod cloud;
pub mod debug;
pub mod demo;
pub mod diff;
pub mod dirs;
pub mod driver;
pub mod export;
pub mod git;
pub mod import;
pub mod handoff;
pub mod kiro;
mod lines;
mod lean;
pub mod limits;
pub mod mcp;
pub mod notebook;
pub mod parse;
pub mod search;
pub mod settings;
pub mod share;
pub mod skills;
pub mod slash;
pub mod statusline;
pub mod watch;
pub mod relay;
pub mod undo;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

pub static FADE_SECS: AtomicU64 = AtomicU64::new(600);

// shortcut: "never" is a century, so SystemTime arithmetic cannot overflow
pub fn set_fade_minutes(minutes: u32) {
    FADE_SECS.store(if minutes == 0 { 100 * 365 * 86_400 } else { minutes as u64 * 60 }, Ordering::Relaxed);
}

pub fn fade_time() -> Duration {
    Duration::from_secs(FADE_SECS.load(Ordering::Relaxed))
}

const STEPS: usize = 200;
const EDIT_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
pub const MESSAGES: usize = 64;
const DIFFS: usize = 30;
const DIFF_LINES: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Status {
    Working,
    Waiting,
    NeedsPermission,
    Done,
    Error,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Working => "working",
            Status::Waiting => "waiting",
            Status::NeedsPermission => "needs permission",
            Status::Done => "done",
            Status::Error => "error",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Spawned,
    External,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diff {
    pub path: String,
    pub hunks: Vec<diff::Hunk>,
    pub turn: String,
    pub stat: FileStat,
    pub undone: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileStat {
    pub added: u32,
    pub removed: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub tool: String,
    pub arg: String,
    pub path: String,
    pub at: u64,
    pub detail: String,
    pub id: String,
    pub rule: String,
    pub after: usize,
    pub change: Option<Change>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub path: String,
    pub stat: FileStat,
    pub line: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub user: bool,
    pub text: String,
    pub thinking: bool,
    pub id: Option<String>,
    pub at: u64,
    pub live: bool,
    pub marker: bool,
    pub unread: bool,
    pub note: bool,
    pub draft: bool,
    #[serde(default)]
    pub by: By,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum By {
    #[default]
    User,
    Nova,
    Subagent,
    Chat,
    Task,
}

impl Message {
    pub fn typed(&self) -> bool {
        self.user && self.by == By::User
    }

    pub fn aside(&self) -> bool {
        self.thinking || self.note || self.by != By::User
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub kind: String,
    pub description: String,
    pub started_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub id: String,
    pub text: String,
    pub active: String,
    pub status: String,
    pub at: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub call: String,
    pub id: String,
    pub run: String,
    pub name: String,
    pub state: String,
    pub phases: Vec<String>,
    pub agents: Vec<RunAgent>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RunAgent {
    pub id: String,
    pub label: String,
    pub phase: String,
    pub state: String,
    pub model: String,
}

// an empty `from` or `to` is the agent whose line it was, until the store names it
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mail {
    pub from: String,
    pub to: String,
    pub text: String,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Permission {
    pub request_id: String,
    pub tool: String,
    pub description: String,
    pub input: Value,
    pub tool_use: String,
    pub suggestions: Value,
}

impl Permission {
    pub fn standing(&self) -> Option<Vec<Value>> {
        let all = self.suggestions.as_array().filter(|a| !a.is_empty())?;
        let mut rules: Vec<Value> = all.iter().filter(|s| s["type"] == "addRules").cloned().collect();
        // the CLI offers a Chrome site for this session only; "always" keeps it in the folder's settings.local.json
        for r in rules.iter_mut().filter(|r| r["rules"][0]["toolName"] == SITE_RULE) {
            r["destination"] = "localSettings".into();
        }
        Some(if rules.is_empty() { all.clone() } else { rules })
    }

    pub fn site(&self) -> Option<&str> {
        let rules = self.suggestions.as_array()?.iter().flat_map(|s| s["rules"].as_array().into_iter().flatten());
        rules.filter(|r| r["toolName"] == SITE_RULE || r["toolName"] == crate::rules::PAGE).find_map(|r| r["ruleContent"].as_str()).filter(|s| !s.is_empty())
    }
}

pub const SITE_RULE: &str = "ClaudeInChromeDomain";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub used: f64,
    pub resets_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    pub five_hour: Window,
    pub seven_day: Window,
    pub fable: Option<Window>,
    pub credits: Option<Credits>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Credits {
    pub used: f64,
    pub limit: Option<f64>,
    pub usd: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AgentEvent {
    Init { source: Source, folder: PathBuf, model: String, mode: String },
    Model(String),
    Mode(String),
    Effort(String),
    Title(String),
    Named,
    Status(Status),
    Message { id: String, context: u64, output: u64 },
    Step(Step),
    Detail { arg: String, detail: String },
    Text(Message),
    Delta(String),
    Failed(String),
    Todos(Vec<Todo>),
    Tasks(Vec<Task>),
    Limited(Option<u64>),
    Retry { attempt: u32, max: u32, at: u64, error: String },
    TodoAdd(Todo),
    TodoSet { id: String, status: String },
    File { path: String, added: u32, removed: u32, hunks: Vec<diff::Hunk> },
    Subagent { id: String, title: String, model: Option<String> },
    Permission(Option<Permission>),
    TurnEnd { duration_ms: u64, windows: Vec<(String, u64)>, error: bool },
    Exited,
    Usage(Usage),
    Windows(Window, Window),
    Remote(Option<String>),
    Cloud(Option<String>),
    Chrome(bool),
    Browser { call: String, said: String, failed: bool, at: u64 },
    Browsing { doing: String, at: u64 },
    Browsed { call: String, page: Option<(String, String)>, shot: Option<std::sync::Arc<str>>, at: u64 },
    ContextCap(u64),
    ContextMax(u64),
    Kind(String),
    Suggest(Option<String>),
    AgentId(String),
    Name(String),
    Run(Run),
    Mail(Mail),
    Served(String),
    Made(crate::artifacts::Made),
    Pull(crate::pulls::Touch),
    Linked { call: String, url: String, title: String },
    Shot { call: String, path: PathBuf },
    Scripted(bool),
    MadeBy(String),
    Ruled { tool_use: String, rule: String },
    Doing(String),
    Read(Vec<String>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub parent: Option<String>,
    pub source: Source,
    pub folder: PathBuf,
    pub home: PathBuf,
    pub model: String,
    pub effort: Option<String>,
    pub mode: String,
    pub status: Status,
    pub title: String,
    pub named: bool,
    pub asked: String,
    pub context_tokens: u64,
    pub context_window: u64,
    pub context_cap: u64,
    pub tokens: u64,
    pub duration_ms: u64,
    pub started: SystemTime,
    pub since: SystemTime,
    pub ended: Option<SystemTime>,
    pub files: BTreeMap<String, FileStat>,
    pub steps: VecDeque<Step>,
    pub diffs: VecDeque<Diff>,
    pub steps_total: u32,
    pub edits: u32,
    pub tools: BTreeMap<String, u32>,
    pub messages: VecDeque<Message>,
    pub past: Vec<Message>,
    pub slid: Vec<usize>,
    pub todos: Vec<Todo>,
    pub old_todos: Vec<Vec<Todo>>,
    pub tasks: Vec<Task>,
    pub limited_until: Option<u64>,
    pub retry: Option<(u32, u32, u64, String)>,
    pub pending_permission: Option<Permission>,
    pub asks: VecDeque<Permission>,
    pub error: Option<String>,
    pub unsent: Option<Vec<(String, String)>>,
    pub remote: Option<String>,
    pub cloud: Option<String>,
    pub chrome: Option<bool>,
    pub chrome_away: bool,
    #[serde(skip)]
    pub web: Option<chrome::Web>,
    pub dirs: Vec<PathBuf>,
    last_message: String,
    pub kind: String,
    pub suggestion: Option<String>,
    pub agent_id: String,
    pub name: String,
    pub runs: Vec<Run>,
    pub mail: VecDeque<Mail>,
    pub served: Option<String>,
    pub made: Vec<crate::artifacts::Made>,
    pub pulls: Vec<crate::pulls::Touch>,
    /// Pictures tools sent back, each with the count of messages said before its call.
    pub shots: Vec<(usize, PathBuf)>,
    pub scripted: bool,
    pub made_by: Option<String>,
    ruled: Vec<(String, String)>,
    pub lean: bool,
    pub doing: String,
    pub left: Option<(u64, u64)>,
}

fn path_at(text: &str) -> Option<(&str, &str)> {
    let (mention, bare) = (text.starts_with('@'), text.strip_prefix('@').unwrap_or(text));
    let (path, rest) = match bare.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
        None => bare.split_at(bare.find(char::is_whitespace).unwrap_or(bare.len())),
    };
    let drive = matches!(path.as_bytes(), [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic());
    let rooted = drive || path.starts_with("\\\\") || path.starts_with("~/") || (path.starts_with('/') && path.matches('/').count() > 2);
    (rooted || (mention && path.contains(['/', '\\']))).then_some((path, rest))
}

pub fn named(prompt: &str) -> String {
    let (mut rest, mut files, mut said) = (prompt.trim_start(), Vec::new(), Vec::new());
    while !rest.is_empty() {
        let (word, after) = match path_at(rest) {
            Some((path, after)) => (path.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(path), after),
            None => rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len())),
        };
        let lead = said.is_empty() && path_at(rest).is_some();
        if lead { &mut files } else { &mut said }.push(word);
        rest = after.trim_start();
    }
    if said.is_empty() { files } else { said }.join(" ").chars().take(60).collect()
}

fn fill(old: &mut String, new: String) {
    if !new.is_empty() {
        *old = new;
    }
}

impl Agent {
    fn new(id: &str, parent: Option<&str>, source: Source, folder: PathBuf) -> Self {
        Agent {
            id: id.into(),
            parent: parent.map(Into::into),
            source,
            home: crate::config::home_of(&folder),
            folder,
            model: String::new(),
            effort: None,
            mode: String::new(),
            status: Status::Waiting,
            title: String::new(),
            named: false,
            asked: String::new(),
            context_tokens: 0,
            context_window: 0,
            context_cap: 0,
            tokens: 0,
            duration_ms: 0,
            started: SystemTime::now(),
            since: SystemTime::now(),
            ended: None,
            files: BTreeMap::new(),
            steps: VecDeque::new(),
            diffs: VecDeque::new(),
            steps_total: 0,
            edits: 0,
            tools: BTreeMap::new(),
            messages: VecDeque::new(),
            past: Vec::new(),
            todos: Vec::new(),
            old_todos: Vec::new(),
            tasks: Vec::new(),
            limited_until: None,
            retry: None,
            pending_permission: None,
            asks: VecDeque::new(),
            error: None,
            unsent: None,
            remote: None,
            cloud: None,
            chrome: None,
            chrome_away: false,
            web: None,
            dirs: Vec::new(),
            last_message: String::new(),
            kind: String::new(),
            suggestion: None,
            agent_id: String::new(),
            name: String::new(),
            runs: Vec::new(),
            mail: VecDeque::new(),
            served: None,
            made: Vec::new(),
            pulls: Vec::new(),
            shots: Vec::new(),
            slid: Vec::new(),
            scripted: false,
            made_by: None,
            ruled: Vec::new(),
            lean: false,
            doing: String::new(),
            left: None,
        }
    }

    fn shed(&mut self) {
        let last = self.messages.iter().rposition(|m| !m.thinking).or(self.messages.len().checked_sub(1)).unwrap_or(0);
        let asked = self.messages.iter().rposition(|m| m.user).filter(|_| self.parent.is_none()).unwrap_or(last);
        let kept = std::mem::take(&mut self.messages).into_iter().enumerate().filter(|(i, m)| *i == last || (*i >= asked && !m.thinking));
        self.messages = kept.map(|(_, m)| m).collect::<Vec<_>>().into_boxed_slice().into_vec().into();
        self.steps = self.steps.pop_back().into_iter().collect::<Vec<_>>().into();
        (self.past, self.diffs, self.shots, self.web, self.lean) = (Vec::new(), VecDeque::new(), Vec::new(), None, true);
    }

    fn heavy(&self) -> bool {
        !self.lean || !self.past.is_empty() || self.steps.len() > 8
    }

    pub fn place(&self) -> PathBuf {
        crate::config::carried_to(&self.folder, &self.home)
    }

    pub fn here(&self) -> PathBuf {
        if self.folder.is_dir() || crate::remote::split(&self.folder).is_some() { self.folder.clone() } else { self.home.clone() }
    }

    pub fn known_as(&self) -> &str {
        [&self.name, &self.title, &self.agent_id].into_iter().find(|s| !s.is_empty()).map_or(&self.id, |s| s.as_str())
    }

    fn run(&mut self, r: Run) {
        let same = |o: &Run| [(&o.call, &r.call), (&o.id, &r.id), (&o.run, &r.run)].iter().any(|(a, b)| !b.is_empty() && a == b);
        let Some(o) = self.runs.iter_mut().find(|o| same(o)) else {
            // a state change for a task that is not a workflow names nothing to show
            if !(r.name.is_empty() && r.phases.is_empty() && r.agents.is_empty()) {
                self.runs.push(r);
            }
            return;
        };
        for (old, new) in [(&mut o.call, r.call), (&mut o.id, r.id), (&mut o.run, r.run), (&mut o.name, r.name), (&mut o.state, r.state)] {
            fill(old, new);
        }
        if !r.phases.is_empty() {
            o.phases = r.phases;
        }
        for n in r.agents {
            match o.agents.iter_mut().find(|a| a.id == n.id) {
                Some(a) => [(&mut a.label, n.label), (&mut a.phase, n.phase), (&mut a.state, n.state), (&mut a.model, n.model)].into_iter().for_each(|(old, new)| fill(old, new)),
                None => o.agents.push(n),
            }
        }
    }

    pub fn window(&self) -> u64 {
        if crate::local::is(&self.model) {
            return if self.context_window > 0 { self.context_window } else { crate::local::window(&self.model) };
        }
        let wide = self.context_tokens > 200_000 || ["fable", "mythos", "opus", "sonnet-5", "haiku-5", "[1m]"].iter().any(|m| self.model.contains(m));
        let window = self.context_window.max(if wide { 1_000_000 } else { 200_000 });
        if self.context_cap > 0 { window.min(self.context_cap) } else { window }
    }

    pub fn context_pct(&self) -> f32 {
        self.context_tokens as f32 / self.window() as f32 * 100.0
    }

    pub fn busy(&self) -> bool {
        matches!(self.status, Status::Working | Status::NeedsPermission)
    }

    pub fn fade(&self, now: SystemTime) -> f32 {
        let idle = (self.status == Status::Waiting && self.tasks.is_empty()).then_some(self.since);
        let age = self.ended.or(idle).map_or(Duration::ZERO, |e| now.duration_since(e).unwrap_or_default());
        (1.0 - age.as_secs_f32() / fade_time().as_secs_f32()).max(0.0)
    }

    pub fn last_said(&self) -> Option<SystemTime> {
        let at = self.messages.iter().map(|m| m.at).chain(self.steps.iter().map(|s| s.at)).max().filter(|at| *at > 0)?;
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(at))
    }

    pub fn slot(&mut self, m: Message) {
        let i = self.messages.iter().rposition(|o| o.at < m.at || (o.at == m.at && o.user)).map_or(0, |i| i + 1);
        let here = self.past.len() + i;
        let after = |s: &Step| s.after == here && s.at >= m.at;
        let beside = self.steps.iter().any(after);
        if m.at == 0 || (i == self.messages.len() && !beside) {
            return self.say(m);
        }
        let late = |k: &mut usize| *k += (*k > here || (*k == here && beside)) as usize;
        self.steps.iter_mut().filter(|s| s.after > here || after(s)).for_each(|s| s.after += 1);
        self.shots.iter_mut().for_each(|s| late(&mut s.0));
        self.todos.iter_mut().chain(self.old_todos.iter_mut().flatten()).filter_map(|t| t.at.as_mut()).for_each(late);
        if self.asked.is_empty() {
            self.asked = named(&m.text);
        }
        self.messages.insert(i, m);
        self.slid.push(here);
        if self.messages.len() > MESSAGES {
            self.past.extend(self.messages.pop_front());
        }
    }

    fn say(&mut self, mut m: Message) {
        if m.at == 0 {
            m.at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        }
        if self.messages.len() == MESSAGES {
            self.past.extend(self.messages.pop_front());
        }
        if m.user && self.asked.is_empty() {
            self.asked = named(&m.text);
        }
        self.messages.push_back(m);
    }

    fn set_status(&mut self, status: Status) {
        let status = match status {
            Status::Waiting if self.parent.is_some() => Status::Done,
            Status::Working if self.pending_permission.is_some() => Status::NeedsPermission,
            s => s,
        };
        if status != self.status {
            if status == Status::Working {
                self.suggestion = None;
            } else if status != Status::NeedsPermission {
                self.doing.clear();
                self.left = None;
                self.messages.iter_mut().for_each(|m| m.unread = false);
            }
            self.status = status;
            self.since = SystemTime::now();
            self.ended = matches!(status, Status::Done | Status::Error).then(SystemTime::now);
        }
    }

    fn apply(&mut self, event: AgentEvent) {
        match event {
            AgentEvent::Model(m) => self.model = m,
            AgentEvent::Mode(m) => self.mode = m,
            AgentEvent::Effort(e) => self.effort = Some(e),
            AgentEvent::Title(t) => self.title = t,
            AgentEvent::Named => self.named = !self.title.is_empty(),
            AgentEvent::Status(s) => self.set_status(s),
            AgentEvent::Message { id, context, output } => {
                self.context_tokens = context;
                if id != self.last_message {
                    self.tokens += context + output;
                    self.last_message = id;
                }
            }
            AgentEvent::Step(mut s) => {
                if s.at == 0 {
                    s.at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                }
                if self.steps.len() == STEPS {
                    self.steps.pop_front();
                }
                if let Some(k) = self.ruled.iter().position(|r| !s.id.is_empty() && r.0 == s.id) {
                    s.rule = self.ruled.swap_remove(k).1;
                }
                s.after = self.past.len() + self.messages.len();
                *self.tools.entry(s.tool.clone()).or_default() += 1;
                self.steps.push_back(s);
                self.steps_total += 1;
            }
            AgentEvent::Detail { arg, detail } => {
                if let Some(s) = self.steps.iter_mut().rev().find(|s| s.tool == "Read" && s.arg == arg && s.detail.is_empty()) {
                    s.detail = detail;
                }
            }
            AgentEvent::Text(m) if m.draft => {
                if !self.messages.iter().rev().take_while(|o| !o.user).any(|o| o.draft && o.text == m.text) {
                    self.say(m);
                }
            }
            AgentEvent::Text(m) => {
                if let Some(s) = self.messages.back_mut().filter(|s| m.marker && s.marker && s.text == parse::COMPACTING) {
                    return *s = Message { at: s.at, ..m };
                }
                let streamed = self.messages.iter_mut().rev().find(|s| s.live).filter(|s| !m.user && !m.thinking && m.text.starts_with(s.text.trim()));
                match streamed {
                    Some(s) => *s = Message { at: s.at, ..m },
                    None => self.say(m),
                }
            }
            AgentEvent::Delta(text) => match self.messages.iter_mut().rev().find(|m| m.live) {
                Some(m) => m.text.push_str(&text),
                None if text.trim().is_empty() => {}
                None => self.say(Message { text: text.trim_start().into(), live: true, ..Default::default() }),
            },
            AgentEvent::Failed(e) => self.error = Some(e),
            AgentEvent::Served(url) => self.served = Some(url),
            AgentEvent::Made(mut m) => {
                if m.at == 0 {
                    m.at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                }
                self.made.retain(|o| if m.path.is_empty() { o.call != m.call } else { o.path != m.path });
                if self.made.len() == STEPS {
                    self.made.remove(self.made.iter().position(|o| o.path.is_empty()).unwrap_or(0));
                }
                self.made.push(m);
            }
            AgentEvent::Pull(mut t) => {
                if t.at == 0 {
                    t.at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                }
                crate::pulls::note(&mut self.pulls, t, STEPS);
            }
            AgentEvent::Linked { call, url, title } => {
                let Some(i) = self.made.iter().position(|m| m.call == call) else { return };
                let mut m = self.made.remove(i);
                let old = self.made.iter().position(|o| o.path == url).map(|k| self.made.remove(k).title);
                m.title = [title, m.title, old.unwrap_or_default()].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
                m.path = url;
                self.made.push(m);
            }
            AgentEvent::Shot { call, path } => {
                let after = self.steps.iter().rev().find(|s| s.id == call).map_or(self.past.len() + self.messages.len(), |s| s.after);
                if !self.shots.contains(&(after, path.clone())) {
                    if self.shots.len() == STEPS {
                        self.shots.remove(0);
                    }
                    self.shots.push((after, path));
                }
            }
            AgentEvent::Scripted(on) => self.scripted = on,
            AgentEvent::MadeBy(id) => self.made_by = Some(id),
            AgentEvent::Ruled { tool_use, rule } if !tool_use.is_empty() => match self.steps.iter_mut().rev().find(|s| s.id == tool_use) {
                Some(s) => s.rule = rule,
                None => {
                    if self.ruled.len() == 16 {
                        self.ruled.remove(0);
                    }
                    self.ruled.push((tool_use, rule));
                }
            },
            AgentEvent::Ruled { .. } => {}
            AgentEvent::File { path, added, removed, mut hunks } => {
                let f = self.files.entry(path.clone()).or_default();
                f.added += added;
                f.removed += removed;
                self.edits += 1;
                let change = Some(Change { path: path.clone(), stat: FileStat { added, removed }, line: hunks.first().map_or(1, diff::Hunk::line) });
                let mine = |s: &Step| s.change.is_none() && EDIT_TOOLS.contains(&s.tool.as_str()) && !s.arg.is_empty() && (path.ends_with(&s.arg) || path.starts_with(&s.arg));
                match self.steps.iter_mut().rev().find(|s| mine(s)) {
                    Some(s) => s.change = change,
                    None => {
                        self.apply(AgentEvent::Step(Step { tool: "Edit".into(), arg: path.clone(), change, ..Default::default() }));
                        self.steps_total -= 1;
                        self.tools.entry("Edit".into()).and_modify(|n| *n -= 1);
                    }
                }
                let mut left = DIFF_LINES;
                hunks.retain_mut(|h| {
                    h.lines.truncate(left);
                    left -= h.lines.len();
                    !h.lines.is_empty()
                });
                if !hunks.is_empty() {
                    let turn = self.messages.iter().rev().find(|m| m.user).and_then(|m| m.id.clone()).unwrap_or_default();
                    self.diffs.push_front(Diff { path, hunks, turn, stat: FileStat { added, removed }, undone: false });
                    self.diffs.truncate(DIFFS);
                }
            }
            AgentEvent::Permission(p) => {
                let p = match (p, &self.pending_permission) {
                    // tools run side by side, so a second request can come while the first still waits for its answer
                    (Some(p), Some(now)) if !p.request_id.is_empty() && !now.request_id.is_empty() && p.request_id != now.request_id => {
                        self.asks.retain(|a| a.request_id != p.request_id);
                        self.asks.push_back(p);
                        return;
                    }
                    (None, _) => self.asks.pop_front(),
                    (p, _) => p,
                };
                let waiting = p.is_some();
                self.pending_permission = p;
                self.set_status(if waiting { Status::NeedsPermission } else { Status::Working });
            }
            AgentEvent::Limited(until) => self.limited_until = until,
            AgentEvent::Remote(url) => self.remote = url,
            AgentEvent::Cloud(url) => self.cloud = url,
            AgentEvent::Chrome(on) => {
                self.chrome_away &= self.chrome == Some(on);
                self.chrome = Some(on);
            }
            AgentEvent::Browser { call, said, failed, at } => {
                let Some(tool) = self.steps.iter().rev().find(|s| s.id == call).and_then(|s| s.tool.strip_prefix(chrome::TOOLS)) else { return };
                let away = parse::browser_away(tool, &said);
                if away.is_some() || !failed {
                    if let Some(text) = away.filter(|_| !self.chrome_away) {
                        self.say(Message { text: text.into(), at, ..Default::default() });
                    }
                    self.chrome_away = away.is_some();
                }
            }
            AgentEvent::ContextCap(cap) => self.context_cap = cap,
            AgentEvent::ContextMax(max) => {
                self.context_window = self.context_window.max(max);
                self.context_cap = 0;
                self.context_cap = if max < self.window() { max } else { 0 };
            }
            AgentEvent::Kind(k) => self.kind = k,
            AgentEvent::Suggest(s) => self.suggestion = s,
            AgentEvent::Doing(what) => self.doing = what,
            AgentEvent::Read(ids) => self.messages.iter_mut().filter(|m| ids.is_empty() || m.id.as_ref().is_some_and(|id| ids.contains(id))).for_each(|m| m.unread = false),
            AgentEvent::AgentId(id) => self.agent_id = id,
            AgentEvent::Name(n) => self.name = n,
            AgentEvent::Run(r) => self.run(r),
            AgentEvent::Retry { attempt, max, at, error } => self.retry = Some((attempt, max, at, error)),
            AgentEvent::TurnEnd { duration_ms, windows, error } => {
                self.messages.iter_mut().for_each(|m| m.live = false);
                self.retry = None;
                self.duration_ms += duration_ms;
                if let Some((_, w)) = windows.iter().find(|(m, _)| *m == self.model || crate::local::split(&self.model).is_some_and(|l| l.1 == m)) {
                    self.context_window = *w;
                }
                self.pending_permission = None;
                self.asks.clear();
                self.set_status(if error { Status::Error } else { Status::Waiting });
            }
            AgentEvent::Todos(todos) => {
                let here = self.past.len() + self.messages.len();
                let old = std::mem::replace(&mut self.todos, todos);
                if !old.is_empty() && old.iter().all(|t| t.status == "completed") && !self.todos.iter().any(|t| old.iter().any(|o| o.text == t.text)) {
                    self.old_todos.push(old.clone());
                    self.old_todos.drain(..self.old_todos.len().saturating_sub(8));
                }
                for t in &mut self.todos {
                    let was = old.iter().find(|o| if t.id.is_empty() { o.text == t.text } else { o.id == t.id });
                    t.at = if t.status == "in_progress" && was.is_none_or(|o| o.status != "in_progress") { Some(here) } else { was.and_then(|o| o.at) };
                }
            }
            AgentEvent::Tasks(tasks) => self.tasks = tasks,
            AgentEvent::TodoAdd(mut t) => {
                if t.id.is_empty() {
                    t.id = (self.todos.iter().filter_map(|t| t.id.parse::<u32>().ok()).max().unwrap_or(0) + 1).to_string();
                }
                t.at = (t.status == "in_progress").then(|| self.past.len() + self.messages.len());
                self.todos.push(t);
            }
            AgentEvent::TodoSet { id, status } => {
                if status == "deleted" {
                    self.todos.retain(|t| t.id != id);
                } else if let Some(t) = self.todos.iter_mut().find(|t| t.id == id) {
                    if status == "in_progress" && t.status != status {
                        t.at = Some(self.past.len() + self.messages.len());
                    }
                    t.status = status;
                }
            }
            AgentEvent::Exited => {
                self.messages.iter_mut().for_each(|m| m.live = false);
                self.tasks.clear();
                self.remote = None;
                let busy = matches!(self.status, Status::Working | Status::NeedsPermission);
                self.pending_permission = None;
                self.asks.clear();
                self.set_status(if busy { Status::Error } else { Status::Done });
            }
            AgentEvent::Init { .. } | AgentEvent::Subagent { .. } | AgentEvent::Usage(_) | AgentEvent::Windows(..) | AgentEvent::Mail(_) | AgentEvent::Browsing { .. } | AgentEvent::Browsed { .. } => {}
        }
    }
}

pub struct Touched<'a> {
    pub files: BTreeMap<&'a str, FileStat>,
    pub by: std::collections::HashMap<&'a str, Vec<&'a str>>,
    pub diffs: Vec<&'a Diff>,
}

impl<'a> Touched<'a> {
    pub fn of(a: &'a Agent) -> Self {
        Self { files: a.files.iter().map(|(p, f)| (p.as_str(), *f)).collect(), by: Default::default(), diffs: a.diffs.iter().filter(|d| !d.undone).collect() }
    }

    fn add(&mut self, a: &'a Agent) {
        for (path, stat) in &a.files {
            let f = self.files.entry(path).or_default();
            *f = FileStat { added: f.added + stat.added, removed: f.removed + stat.removed };
            let by = self.by.entry(path).or_default();
            if !by.contains(&a.known_as()) {
                by.push(a.known_as());
            }
        }
        self.diffs.extend(a.diffs.iter().filter(|d| !d.undone));
    }

    pub fn whose(&self, a: &Agent, path: &str) -> Option<String> {
        let by = self.by.get(path)?;
        let names = by.iter().take(3).map(|n| n.lines().next().unwrap_or_default()).collect::<Vec<_>>().join(", ");
        let more = if by.len() > 3 { format!(" and {} more", by.len() - 3) } else { String::new() };
        Some(format!("{} {names}{more}", if a.files.contains_key(path) { "Also changed by" } else { "Changed by" }))
    }

    pub fn line(&self, path: &str) -> u32 {
        self.diffs.iter().find(|d| d.path == path).and_then(|d| d.hunks.first()).map_or(1, diff::Hunk::line)
    }
}

#[derive(Default)]
pub struct Store {
    pub agents: Vec<Agent>,
    pub usage: Option<Usage>,
    pub signed_out: bool,
    pub limits: BTreeMap<String, limits::Limits>,
    pub logins: std::collections::HashMap<String, String>,
    pub usages: BTreeMap<String, Option<Usage>>,
    pub claude_login: Option<String>,
    pub tasks: std::collections::HashMap<String, (PathBuf, bool)>,
    /// Chats pinned open: they keep their strand whole, past the fade time and the strand limit.
    pub pinned: Vec<String>,
    pub leads: std::collections::HashMap<String, String>,
    pub called: std::collections::HashMap<String, String>,
}

impl Store {
    fn usage_mut(&mut self, id: &str) -> &mut Option<Usage> {
        match self.logins.get(id).filter(|k| handoff::split(k).0 == handoff::CLAUDE && k.contains('/')) {
            Some(k) => self.usages.entry(k.clone()).or_default(),
            None => &mut self.usage,
        }
    }

    pub fn usage_of(&self, key: &str) -> Option<Usage> {
        if key == handoff::CLAUDE { self.usage } else { self.usages.get(key).copied().flatten() }
    }

    pub fn get(&self, id: &str) -> Option<&Agent> {
        self.agents.iter().find(|a| a.id == id)
    }

    pub fn left(&self, id: &str) -> Option<(u64, u64)> {
        let counted = |a: &&Agent| a.busy() && (a.id == id || self.called.get(&a.id).is_some_and(|by| by == id));
        self.agents.iter().filter(counted).filter_map(|a| a.left).reduce(|(sum, last), (secs, at)| (sum + secs, last.max(at)))
    }

    pub fn branch_of<'a>(&'a self, a: &'a Agent) -> Option<&'a str> {
        a.parent.as_deref().or_else(|| self.leads.get(&a.id).map(String::as_str).filter(|l| self.get(l).is_some()))
    }

    pub fn lead_run(&self, lead: &str) -> Option<Run> {
        use crate::modes::PHASES;
        let a = self.get(lead)?;
        let workers: Vec<&Agent> = self.agents.iter().filter(|w| self.leads.get(&w.id).is_some_and(|l| l == lead)).collect();
        if workers.is_empty() {
            return None;
        }
        let state = |s: Status| match s {
            Status::Working => "running",
            Status::Error => "failed",
            Status::NeedsPermission => "waiting",
            _ => "done",
        };
        let split = |title: &str| title.split_once(':').and_then(|(p, rest)| Some((*PHASES.iter().find(|x| x.eq_ignore_ascii_case(p.trim()))?, rest.trim().to_string())));
        let busy = workers.iter().any(|w| w.status == Status::Working);
        let working = a.status == Status::Working;
        let me = |phase: &str, state: &str| RunAgent { id: format!("{lead}:{phase}"), label: a.title.clone(), phase: phase.into(), state: state.into(), model: a.model.clone() };
        let mut agents = vec![me(PHASES[0], "done")];
        agents.extend(workers.iter().map(|w| {
            let (phase, label) = split(&w.title).unwrap_or((PHASES[1], w.title.clone()));
            RunAgent { id: w.id.clone(), label, phase: phase.into(), state: state(w.status).into(), model: w.model.clone() }
        }));
        agents.push(me(PHASES[3], if busy { "waiting" } else if working { "running" } else { "done" }));
        let run = if busy || working { "running" } else if agents.iter().any(|r| r.state == "failed") { "failed" } else { "done" };
        Some(Run { id: format!("ultracode:{lead}"), name: "Ultracode".into(), state: run.into(), phases: PHASES.map(String::from).into(), agents, ..Run::default() })
    }

    pub fn lead_runs(&mut self) {
        let leads: std::collections::HashSet<String> = self.leads.values().cloned().collect();
        for lead in leads {
            if let Some(run) = self.lead_run(&lead) {
                self.agents.iter_mut().filter(|a| a.id == lead).for_each(|a| a.run(run.clone()));
            }
        }
    }

    pub fn fade(&self, a: &Agent, now: SystemTime) -> f32 {
        if self.pinned.contains(&a.id) { 1.0 } else { a.fade(now) }
    }

    pub fn touched<'a>(&'a self, a: &'a Agent, threads: &'a [crate::config::Thread]) -> Touched<'a> {
        let mut all = Touched::of(a);
        let mut team: std::collections::HashSet<&str> = threads.iter().map(|t| t.id.as_str()).chain([a.id.as_str()]).collect();
        for c in self.agents.iter().filter(|c| c.id != a.id) {
            if team.contains(c.id.as_str()) || c.parent.as_deref().is_some_and(|p| team.contains(p)) {
                team.insert(&c.id);
                all.add(c);
            }
        }
        all
    }

    pub fn task(&self, id: &str) -> Option<&PathBuf> {
        self.tasks.get(id).or_else(|| self.tasks.get(self.get(id)?.parent.as_deref()?)).map(|t| &t.0)
    }

    pub fn orchestrated(&self, id: &str) -> Option<&PathBuf> {
        let task = self.task(id)?;
        let led = self.tasks.values().any(|t| t.1 && t.0 == *task) || self.agents.iter().any(|c| c.parent.as_deref().and_then(|p| self.tasks.get(p)).is_some_and(|t| t.0 == *task));
        led.then_some(task)
    }

    pub fn touch(&mut self, id: &str) {
        if let Some(a) = self.agents.iter_mut().find(|a| a.id == id) {
            a.since = SystemTime::now();
            a.ended = a.ended.map(|_| a.since);
        }
    }

    pub fn expire(&mut self, now: SystemTime) {
        let pinned = &self.pinned;
        self.agents.retain(|a| a.ended.is_none() || a.fade(now) > 0.0 || pinned.contains(&a.id));
        let roots: std::collections::HashSet<&str> = self.agents.iter().filter(|a| a.parent.is_none()).map(|a| a.id.as_str()).collect();
        let keep: Vec<bool> = self.agents.iter().map(|a| a.parent.as_deref().is_none_or(|p| roots.contains(p))).collect();
        let mut keep = keep.into_iter();
        self.agents.retain(|_| keep.next().unwrap_or(true));
    }

    pub fn house(&mut self, from: &str, to: &str) {
        if let Some(home) = self.get(from).map(|a| a.home.clone()) {
            self.agents.iter_mut().filter(|a| a.id == to).for_each(|a| a.home = home.clone());
        }
    }

    /// Carries `from` on as a Nova session under `to`, in place when they are the same session.
    pub fn fork(&mut self, from: &str, to: &str) {
        if from == to {
            if let Some(a) = self.agents.iter_mut().find(|a| a.id == from) {
                (a.source, a.status, a.since, a.ended, a.pending_permission, a.left) = (Source::Spawned, Status::Waiting, SystemTime::now(), None, None, None);
                a.asks.clear();
            }
            return;
        }
        let Some(mut a) = self.get(from).cloned() else { return };
        (a.id, a.source, a.status, a.since, a.ended, a.pending_permission, a.left) = (to.into(), Source::Spawned, Status::Waiting, SystemTime::now(), None, None, None);
        a.asks.clear();
        self.agents.push(a);
    }

    /// A fork from before message `keep`: what came after it is gone from the copy.
    pub fn fork_at(&mut self, from: &str, to: &str, keep: usize) {
        let Some(mut a) = self.get(from).cloned() else { return };
        (a.id, a.source, a.status, a.since, a.ended, a.pending_permission, a.left) = (to.into(), Source::Spawned, Status::Waiting, SystemTime::now(), None, None, None);
        a.messages.truncate(keep);
        a.asks.clear();
        a.unsent = None;
        (a.steps, a.diffs, a.files, a.todos, a.old_todos, a.tasks, a.steps_total, a.tools) = Default::default();
        a.shots.clear();
        a.web = None;
        self.agents.push(a);
    }

    pub fn older(&mut self, id: &str, n: usize) {
        if let Some(a) = self.agents.iter_mut().find(|a| a.id == id) {
            let from = a.past.len().saturating_sub(n);
            a.past.drain(from..).rev().for_each(|m| a.messages.push_front(m));
        }
    }

    pub fn trim(&mut self, id: &str) {
        if let Some(a) = self.agents.iter_mut().find(|a| a.id == id) {
            let over = a.messages.len().saturating_sub(MESSAGES);
            a.past.extend(a.messages.drain(..over));
        }
    }

    pub fn undo_turn(&mut self, id: &str, turns: &[String], paths: &[PathBuf], back: bool) {
        let Some(a) = self.agents.iter_mut().find(|a| a.id == id) else { return };
        for d in a.diffs.iter_mut().filter(|d| d.undone == back && turns.contains(&d.turn) && paths.iter().any(|p| std::path::Path::new(&d.path) == p || crate::remote::split(p).is_some_and(|s| s.1 == d.path))) {
            d.undone = !back;
            let f = a.files.entry(d.path.clone()).or_default();
            (f.added, f.removed) = if back { (f.added + d.stat.added, f.removed + d.stat.removed) } else { (f.added.saturating_sub(d.stat.added), f.removed.saturating_sub(d.stat.removed)) };
            if *f == FileStat::default() {
                a.files.remove(&d.path);
            }
        }
    }

    fn local(&self, id: &str) -> Option<String> {
        crate::local::chat(id).or_else(|| crate::local::chat(self.get(id)?.parent.as_deref()?))
    }

    fn at_home(&self, id: &str, event: AgentEvent) -> AgentEvent {
        let named = matches!(&event, AgentEvent::Model(m) | AgentEvent::Init { model: m, .. } if !m.is_empty() && !crate::local::is(m));
        if !named && !matches!(event, AgentEvent::Subagent { model: Some(_), .. } | AgentEvent::Limited(Some(_))) {
            return event;
        }
        let Some(own) = self.local(id) else { return event };
        match event {
            AgentEvent::Model(_) => AgentEvent::Model(own),
            AgentEvent::Init { source, folder, mode, .. } => AgentEvent::Init { source, folder, model: own, mode },
            AgentEvent::Subagent { id, title, .. } => AgentEvent::Subagent { id, title, model: None },
            AgentEvent::Limited(_) => AgentEvent::Limited(None),
            other => other,
        }
    }

    pub fn apply(&mut self, id: &str, event: AgentEvent) {
        match self.at_home(id, event) {
            AgentEvent::Usage(u) => *self.usage_mut(id) = Some(u),
            AgentEvent::Windows(five_hour, seven_day) => {
                let slot = self.usage_mut(id);
                let old = *slot;
                *slot = Some(Usage { five_hour, seven_day, fable: old.and_then(|u| u.fable), credits: old.and_then(|u| u.credits) });
            }
            AgentEvent::Init { source, folder, model, mode } => {
                if self.get(id).is_none() {
                    self.agents.push(Agent::new(id, None, source, folder.clone()));
                }
                let a = self.agents.iter_mut().find(|a| a.id == id).unwrap();
                // a remote claude reports its cwd as a path on that machine
                a.folder = match crate::remote::split(&a.folder) {
                    Some((r, _)) if crate::remote::split(&folder).is_none() => r.path(&folder.to_string_lossy()),
                    _ => folder,
                };
                let spelt = |p: &std::path::Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
                if crate::remote::split(&a.home).is_some_and(|s| s.1.starts_with('~')) || spelt(&a.home) == spelt(&a.folder) {
                    a.home = crate::config::home_of(&a.folder);
                }
                if !model.is_empty() {
                    a.model = model;
                }
                if !mode.is_empty() {
                    a.mode = mode;
                }
            }
            AgentEvent::Subagent { id: child, title, model } => {
                let Some(parent) = self.get(id) else { return };
                if self.get(&child).is_some() {
                    return;
                }
                let mut a = Agent::new(&child, Some(id), parent.source, parent.folder.clone());
                a.home = parent.home.clone();
                a.model = model.unwrap_or_else(|| parent.model.clone());
                a.mode = parent.mode.clone();
                a.title = title;
                a.status = Status::Working;
                self.agents.push(a);
            }
            AgentEvent::Mail(mut m) => {
                let Some(a) = self.get(id) else { return };
                let me = if a.parent.is_some() { a.known_as().to_string() } else { String::new() };
                let root = a.parent.clone().unwrap_or_else(|| id.to_string());
                for side in [&mut m.from, &mut m.to] {
                    let mate = self.agents.iter().find(|c| c.parent.as_deref() == Some(&root) && (c.agent_id == *side || c.name == *side));
                    *side = match side.as_str() {
                        "" => me.clone(),
                        "team-lead" => String::new(),
                        _ => mate.map_or(side.clone(), |c| c.known_as().to_string()),
                    };
                }
                if m.at == 0 {
                    m.at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                }
                let Some(r) = self.agents.iter_mut().find(|a| a.id == root) else { return };
                // the sender's SendMessage and the receiver's copy of it are one message
                if !r.mail.iter().any(|o| o.text == m.text && o.at.abs_diff(m.at) <= 5) {
                    if r.mail.len() == MESSAGES {
                        r.mail.pop_front();
                    }
                    r.mail.push_back(m);
                }
            }
            AgentEvent::Browsing { doing, at } => self.browse(id, at, |w| (w.doing, w.by) = (doing, id.into())),
            AgentEvent::Browsed { call, page, shot, at } => {
                if self.get(id).is_some_and(|a| a.steps.iter().rev().any(|s| s.id == call && s.tool.starts_with(chrome::TOOLS))) {
                    self.browse(id, at, |w| {
                        if let Some(p) = page {
                            (w.title, w.host) = p;
                        }
                        if let Some(data) = shot {
                            use std::hash::{Hash, Hasher};
                            let mut key = std::hash::DefaultHasher::new();
                            (id, &data).hash(&mut key);
                            w.shot = Some((key.finish(), data));
                        }
                    });
                }
            }
            other => {
                if let Some(a) = self.agents.iter_mut().find(|a| a.id == id) {
                    a.apply(other);
                }
            }
        }
    }

    fn browse(&mut self, id: &str, at: u64, set: impl FnOnce(&mut chrome::Web)) {
        let root = crate::root_of(self, id).to_string();
        let Some(a) = self.agents.iter_mut().find(|a| a.id == root) else { return };
        let at = if at == 0 { SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()) } else { at };
        let web = a.web.get_or_insert_default();
        if at >= web.at {
            web.at = at;
            set(web);
        }
    }

    fn family<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Agent> {
        self.agents.iter().filter(move |a| a.id == id || (a.parent.is_some() && crate::root_of(self, &a.id) == id))
    }

    pub fn chrome_away(&self, id: &str) -> bool {
        self.agents.iter().any(|a| a.chrome_away && crate::root_of(self, &a.id) == id)
    }

    /// What a line of a running chat, already applied, says about its browser; `known` is whether the chat had been told before that none is connected.
    pub fn needs_chrome(&self, id: &str, line: &Value, known: bool) -> Option<chrome::Need> {
        let blocks = line["message"]["content"].as_array()?;
        if line["type"] == "assistant" {
            let browser = |b: &Value| b["type"] == "tool_use" && b["name"].as_str().is_some_and(|n| n.starts_with(chrome::TOOLS));
            return blocks.iter().any(browser).then_some(chrome::Need::Called);
        }
        let away = |b: &Value| {
            let said = b["content"].as_str().or_else(|| b["content"].as_array()?.iter().find_map(|c| c["text"].as_str()))?;
            let call = b["tool_use_id"].as_str()?;
            let maybe = parse::browser_away("list_connected_browsers", said).filter(|_| !said.contains("third-party provider"));
            maybe.and_then(|_| self.family(id).find_map(|a| a.steps.iter().rev().find(|s| s.id == call))).and_then(|s| parse::browser_away(s.tool.strip_prefix(chrome::TOOLS)?, said))
        };
        (!known && blocks.iter().any(|b| b["type"] == "tool_result" && away(b).is_some())).then_some(chrome::Need::Away)
    }

    pub fn browsing(&self, a: &Agent) -> bool {
        let by = a.web.as_ref().and_then(|w| self.get(&w.by));
        by.is_some_and(|b| b.busy() && b.steps.back().is_some_and(|s| s.tool.starts_with(chrome::TOOLS)))
    }

    /// A line from a running agent; only these say whether Claude is signed in now, an old transcript's error does not.
    pub fn apply_live(&mut self, id: &str, line: &Value) {
        let claude = self.local(id).is_none() && self.logins.get(id).is_none_or(|k| *k == handoff::join(handoff::CLAUDE, self.claude_login.as_deref()));
        if claude && line["type"] == "assistant" && ["authentication_failed", "oauth_org_not_allowed"].iter().any(|e| line["error"] == *e) {
            self.signed_out = true;
        } else if claude && line["type"] == "result" && line["is_error"] != true {
            self.signed_out = false;
        }
        self.apply_line(id, line);
        let pending = self.get(id).and_then(|a| a.pending_permission.as_ref());
        let blocks = line["message"]["content"].as_array().map(Vec::as_slice).unwrap_or_default();
        if line["type"] == "assistant" && line["parent_tool_use_id"].is_null() && pending.is_none() {
            if let Some(b) = blocks.iter().find(|b| b["type"] == "tool_use" && b["name"] == "AskUserQuestion") {
                let early = Permission { request_id: String::new(), tool: "AskUserQuestion".into(), description: String::new(), input: b["input"].clone(), tool_use: b["id"].as_str().unwrap_or_default().into(), suggestions: Default::default() };
                self.apply(id, AgentEvent::Permission(Some(early)));
            }
        } else if line["type"] == "control_cancel_request" && pending.is_some_and(|p| line["request_id"] == p.request_id.as_str()) {
            self.apply(id, AgentEvent::Permission(None));
        } else if line["type"] == "control_cancel_request" {
            self.agents.iter_mut().filter(|a| a.id == id).for_each(|a| a.asks.retain(|p| line["request_id"] != p.request_id.as_str()));
        } else if line["type"] == "user" && pending.is_some_and(|p| p.request_id.is_empty() && blocks.iter().any(|b| b["tool_use_id"] == p.tool_use.as_str())) {
            self.apply(id, AgentEvent::Permission(None));
        }
    }

    pub fn apply_line(&mut self, id: &str, line: &Value) {
        let mut own = None;
        if line["type"] == "assistant" && line["error"].is_string() && self.local(id).is_some() {
            own.insert(line.clone())["error"] = "local_server".into();
        }
        for (to, event) in parse::parse(own.as_ref().unwrap_or(line), id) {
            self.apply(&to, event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SESSION: &str = "11111111-1111-4111-8111-111111111111";
    pub const CHILD: &str = "toolu_01CGkCSyV9ofxZnU4CGXKa91";

    #[test]
    fn a_chat_stays_listed_where_it_started_when_it_moves_or_hands_off() {
        let api = std::env::temp_dir().join("nova-stays").join("api");
        let tree = api.join(".claude").join("worktrees").join("fix");
        let init = |folder: &PathBuf| AgentEvent::Init { source: Source::Spawned, folder: folder.clone(), model: "m".into(), mode: "auto".into() };
        let at = |s: &Store, id: &str| s.get(id).map(|a| (a.folder.clone(), a.home.clone())).unwrap();
        let mut store = Store::default();
        for moved in [&api, &tree, &api.join("target")] {
            store.apply("a", init(moved));
            assert_eq!(at(&store, "a"), (moved.clone(), api.clone()));
        }
        store.apply("a", init(&tree));
        store.apply("a", AgentEvent::Subagent { id: "sub".into(), title: "t".into(), model: None });
        store.fork("a", "b");
        assert_eq!([at(&store, "sub"), at(&store, "b")], [(tree.clone(), api.clone()), (tree.clone(), api.clone())]);
        let other = api.with_file_name("other");
        store.apply("c", init(&other));
        store.house("a", "c");
        store.apply("c", init(&other));
        assert_eq!(at(&store, "c"), (other, api.clone()), "a handoff is listed with the chat it came from");
        store.apply("d", init(&tree));
        assert_eq!(at(&store, "d"), (tree, api.clone()), "a session that starts in a worktree");
        assert_eq!(store.get("d").unwrap().here(), api, "a chat whose worktree is gone resumes in the main folder");
    }

    #[test]
    fn a_chat_on_a_local_model_keeps_its_name_and_has_no_account_limits() {
        let mut store = Store::default();
        crate::local::chose("local-1", "local:Box/opus-mini");
        store.apply("local-1", AgentEvent::Init { source: Source::Spawned, folder: "w".into(), model: "opus-mini".into(), mode: "manual".into() });
        store.apply("local-1", AgentEvent::Subagent { id: "local-kid".into(), title: "t".into(), model: Some("haiku".into()) });
        store.apply("local-kid", AgentEvent::Model("opus-mini".into()));
        assert_eq!(store.agents.iter().map(|a| a.model.as_str()).collect::<Vec<_>>(), ["local:Box/opus-mini"; 2], "whatever the CLI calls it");
        assert_eq!(store.get("local-1").unwrap().window(), 64_000, "until the server tells, never a Claude window");
        store.apply("local-1", AgentEvent::TurnEnd { duration_ms: 1, windows: vec![("opus-mini".into(), 32_768)], error: false });
        store.apply("local-1", AgentEvent::Limited(Some(u64::MAX)));
        assert_eq!((store.get("local-1").unwrap().window(), store.get("local-1").unwrap().limited_until), (32_768, None));
        store.apply_live("local-1", &serde_json::json!({"type": "assistant", "error": "authentication_failed", "message": {"content": []}}));
        let said = store.get("local-1").unwrap().messages.back().unwrap().text.clone();
        assert!(!store.signed_out && said.contains("local model server"), "a key the server refuses is not a Claude sign-in: {said}");
    }

    #[test]
    fn an_ultracode_chat_shows_its_workers_in_four_phases() {
        let mut store = Store::default();
        for (id, title, model) in [("lead", "Audit the API", "codex:gpt-6.3"), ("a", "Fan out: auth", "claude-haiku-5-5"), ("b", "fan out : billing", "claude-haiku-5-5"), ("c", "Verify: auth", "claude-opus-5-5"), ("x", "Not a worker", "claude-opus-5-5")] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: model.into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(title.into()));
            store.apply(id, AgentEvent::Status(Status::Working));
        }
        store.apply("a", AgentEvent::Status(Status::Waiting));
        assert!(store.lead_run("lead").is_none(), "no workers, no run");
        store.leads = [("a", "lead"), ("b", "lead"), ("c", "lead")].map(|(w, l)| (w.to_string(), l.to_string())).into();
        let run = store.lead_run("lead").unwrap();
        let rows: Vec<(&str, &str, &str)> = run.agents.iter().map(|r| (r.phase.as_str(), r.label.as_str(), r.state.as_str())).collect();
        assert_eq!(run.phases, crate::modes::PHASES);
        assert_eq!((run.name.as_str(), run.state.as_str()), ("Ultracode", "running"));
        assert_eq!(rows, [("Plan", "Audit the API", "done"), ("Fan out", "auth", "done"), ("Fan out", "billing", "running"), ("Verify", "auth", "running"), ("Merge", "Audit the API", "waiting")]);
        assert_eq!(store.branch_of(store.get("c").unwrap()), Some("lead"));
        assert_eq!(store.branch_of(store.get("x").unwrap()), None);
        for id in ["b", "c"] {
            store.apply(id, AgentEvent::Status(Status::Error));
        }
        store.apply("lead", AgentEvent::Status(Status::Waiting));
        store.lead_runs();
        store.lead_runs();
        let lead = store.get("lead").unwrap();
        assert_eq!((lead.runs.len(), lead.runs[0].state.as_str(), lead.runs[0].agents.len()), (1, "failed", 5), "refreshed in place");
    }

    #[test]
    fn a_coordinators_files_include_those_of_its_subagents_and_threads_with_their_names() {
        let mut store = Store::default();
        let init = || AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() };
        let file = |path: &str, added| AgentEvent::File { path: path.into(), added, removed: 0, hunks: diff::hunks("", &"x\n".repeat(added as usize)) };
        for (id, title) in [("lead", "Lead"), ("thread", "Limiter"), ("other", "Other")] {
            store.apply(id, init());
            store.apply(id, AgentEvent::Title(title.into()));
        }
        store.apply("lead", AgentEvent::Subagent { id: "sub".into(), title: "Tests".into(), model: None });
        store.apply("thread", AgentEvent::Subagent { id: "deep".into(), title: "Docs".into(), model: None });
        for (id, path, n) in [("lead", "/work/a.rs", 1), ("sub", "/work/a.rs", 2), ("sub", "/work/b.rs", 3), ("thread", "/work/b.rs", 4), ("deep", "/work/c.rs", 5), ("other", "/work/z.rs", 6)] {
            store.apply(id, file(path, n));
        }
        let lead = store.get("lead").unwrap();
        let threads = [crate::config::Thread { id: "thread".into(), title: "Limiter".into(), resolved: false }];
        let alone = store.touched(lead, &[]);
        assert_eq!(alone.files.iter().map(|(p, f)| (*p, f.added)).collect::<Vec<_>>(), [("/work/a.rs", 3), ("/work/b.rs", 3)]);
        let all = store.touched(lead, &threads);
        assert_eq!(all.files.iter().map(|(p, f)| (*p, f.added)).collect::<Vec<_>>(), [("/work/a.rs", 3), ("/work/b.rs", 7), ("/work/c.rs", 5)]);
        assert_eq!(["/work/a.rs", "/work/b.rs", "/work/c.rs"].map(|p| all.whose(lead, p).unwrap()), ["Also changed by Tests", "Changed by Limiter, Tests", "Changed by Docs"]);
        assert_eq!((all.diffs.len(), all.line("/work/c.rs")), (5, 1));
        let sub = store.get("sub").unwrap();
        assert!(store.touched(sub, &[]).by.is_empty(), "a subagent shows its own files only");
    }

    #[test]
    fn a_file_change_goes_to_the_call_that_made_it_with_its_first_changed_line() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        let step = |tool: &str, arg: &str| AgentEvent::Step(Step { tool: tool.into(), arg: arg.into(), ..Default::default() });
        let file = |path: &str| AgentEvent::File { path: path.into(), added: 1, removed: 1, hunks: diff::hunks("a\nb\nc\nd\ne\n", "a\nb\nc\nd\nE\n") };
        for e in [step("Edit", "C:\\work\\a.rs"), step("Read", "C:\\work\\a.rs"), file("C:\\work\\a.rs"), file("C:\\work\\b.rs")] {
            store.apply("a", e);
        }
        let a = store.get("a").unwrap();
        let got: Vec<_> = a.steps.iter().map(|s| (s.tool.as_str(), s.change.as_ref().map(|c| (c.path.as_str(), c.stat.added, c.line)))).collect();
        assert_eq!(got, [("Edit", Some(("C:\\work\\a.rs", 1, 5))), ("Read", None), ("Edit", Some(("C:\\work\\b.rs", 1, 5)))]);
        assert_eq!(a.steps_total, 2, "a change no call reported is not counted as a call");
        assert_eq!(a.tools, [("Edit".to_string(), 1), ("Read".to_string(), 1)].into(), "nor under its tool");
    }

    #[test]
    fn a_chat_is_named_by_its_prompt_and_not_by_the_files_attached_to_it() {
        for (prompt, name) in [
            ("@C:/Users/joe/Documents/notes/nova.md\n\nBuild the scene", "Build the scene"),
            ("\"C:\\my files\\shot 1.png\" C:\\a\\b.png why is this red", "why is this red"),
            ("Explain C:\\work\\src\\main.rs, then stop", "Explain main.rs, then stop"),
            ("look at this \"C:\\my files\\shot 1.png\" ", "look at this shot 1.png"),
            ("@docs/plan.md do it", "do it"),
            ("C:\\work\\a.png", "a.png"),
            ("/home/joe/w/a.rs is slow", "is slow"),
            ("/review src/main.rs", "/review src/main.rs"),
            ("@helper check the and/or case", "@helper check the and/or case"),
        ] {
            assert_eq!(named(prompt), name, "{prompt}");
            assert_eq!(named(&named(prompt)), name);
        }
    }

    #[test]
    fn the_context_share_matches_what_the_cli_reports() {
        let mut store = Store::default();
        let share = |store: &Store| store.get("a").unwrap().context_pct().round();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: "claude-sonnet-5-5".into(), mode: String::new() });
        store.agents[0].context_tokens = 100_000;
        assert_eq!(share(&store), 10.0, "Sonnet 5.5 has a 1M window before its first result says so");
        store.apply("a", AgentEvent::ContextCap(400_000));
        assert_eq!(share(&store), 25.0, "compacting early fills a 400K window");
        store.apply("a", AgentEvent::ContextMax(400_000));
        assert_eq!(share(&store), 25.0);
        store.apply("a", AgentEvent::ContextMax(1_000_000));
        assert_eq!(share(&store), 10.0);
        store.agents[0].model = "claude-sonnet-4-5".into();
        (store.agents[0].context_window, store.agents[0].context_cap) = (0, 0);
        assert_eq!(share(&store), 50.0);
    }

    #[test]
    fn a_rule_marks_its_tool_row_whether_the_row_comes_first_or_after() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "default".into() });
        let call = |id: &str| serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": "Bash", "input": {"command": "cargo test"}}]}});
        store.apply_live("a", &call("t1"));
        store.apply("a", AgentEvent::Ruled { tool_use: "t1".into(), rule: "Bash(cargo test:*)".into() });
        store.apply("a", AgentEvent::Ruled { tool_use: "t2".into(), rule: "Bash".into() });
        store.apply_live("a", &call("t3"));
        store.apply_live("a", &call("t2"));
        let rules: Vec<&str> = store.get("a").unwrap().steps.iter().map(|s| s.rule.as_str()).collect();
        assert_eq!(rules, ["Bash(cargo test:*)", "", "Bash"]);
    }

    #[test]
    fn a_question_shows_from_its_tool_call_before_the_permission_request_arrives() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "default".into() });
        let call = serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "AskUserQuestion", "input": {"questions": []}}]}});
        let pending = |store: &Store| store.get("a").unwrap().pending_permission.clone();
        store.apply_live("a", &call);
        assert_eq!(pending(&store).map(|p| (p.request_id, p.tool_use)), Some((String::new(), "t1".into())));
        let request = serde_json::json!({"type": "control_request", "request_id": "r1", "request": {"subtype": "can_use_tool", "tool_name": "AskUserQuestion", "input": {"questions": []}, "tool_use_id": "t1"}});
        store.apply_live("a", &request);
        assert_eq!(pending(&store).map(|p| (p.request_id, p.tool_use)), Some(("r1".into(), "t1".into())));
        store.apply("a", AgentEvent::Permission(None));
        store.apply_live("a", &call);
        store.apply_live("a", &serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "is_error": true, "content": "Blocked by hook"}]}}));
        assert!(pending(&store).is_none(), "a hook that settles the question clears the early card");
    }

    #[test]
    fn a_rewind_fork_keeps_only_what_came_before_and_user_lines_keep_their_uuid() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        store.apply_line("a", &serde_json::json!({"type": "user", "uuid": "u1", "message": {"content": "first"}}));
        store.apply_line("a", &serde_json::json!({"type": "user", "uuid": "u2", "message": {"content": "second"}}));
        store.apply("a", AgentEvent::Step(Step { tool: "Edit".into(), arg: "x".into(), ..Default::default() }));
        assert_eq!(store.get("a").unwrap().messages.iter().filter_map(|m| m.id.as_deref()).collect::<Vec<_>>(), ["u1", "u2"]);
        store.fork_at("a", "b", 1);
        let b = store.get("b").unwrap();
        assert_eq!((b.messages.len(), b.steps.len(), b.source), (1, 0, Source::Spawned));
    }

    #[test]
    fn an_undone_turn_leaves_the_diffs_and_file_counts_and_comes_back_with_its_undo() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        let edit = |store: &mut Store, path: &str, added| store.apply("a", AgentEvent::File { path: path.into(), added, removed: 1, hunks: diff::hunks("a\n", "b\n") });
        for (uuid, added) in [("u1", 2), ("u2", 3)] {
            store.apply_line("a", &serde_json::json!({"type": "user", "uuid": uuid, "message": {"content": "go"}}));
            edit(&mut store, "C:\\work\\a.rs", added);
        }
        edit(&mut store, "C:\\work\\new.rs", 4);
        let seen = |store: &Store| {
            let a = store.get("a").unwrap();
            (a.files.iter().map(|(k, f)| (k.clone(), f.added)).collect::<Vec<_>>(), a.diffs.iter().filter(|d| !d.undone).count())
        };
        let paths = [PathBuf::from("C:\\work\\a.rs"), PathBuf::from("C:\\work\\new.rs")];
        store.undo_turn("a", &["u2".into()], &paths, false);
        assert_eq!(seen(&store), (vec![("C:\\work\\a.rs".into(), 2)], 1), "only the second turn's edits go");
        store.undo_turn("a", &["u2".into()], &paths, true);
        assert_eq!(seen(&store), (vec![("C:\\work\\a.rs".into(), 5), ("C:\\work\\new.rs".into(), 4)], 3));
    }

    #[test]
    fn a_remote_agent_keeps_its_machine_when_claude_reports_its_folder() {
        let mut store = Store::default();
        let wsl = crate::remote::Remote::Wsl { distro: "Ubuntu".into() };
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: wsl.path("~/api"), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/home/u/api".into(), model: String::new(), mode: String::new() });
        assert_eq!(store.get("a").unwrap().folder, wsl.path("/home/u/api"));
    }

    #[test]
    fn streamed_text_grows_one_message_until_the_finished_text_takes_its_place() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: ".".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Text(Message { user: true, text: "hi".into(), ..Default::default() }));
        store.apply("a", AgentEvent::Delta("\n\n".into()));
        store.apply("a", AgentEvent::Delta("Hel".into()));
        store.apply("a", AgentEvent::Delta("lo **there**".into()));
        let a = store.get("a").unwrap();
        assert_eq!((a.messages.len(), a.messages[1].text.as_str(), a.messages[1].live), (2, "Hello **there**", true), "text streams into one message");
        store.apply("a", AgentEvent::Text(Message { text: "Hello **there**, done".into(), ..Default::default() }));
        let a = store.get("a").unwrap();
        assert_eq!((a.messages.len(), a.messages[1].text.as_str(), a.messages[1].live), (2, "Hello **there**, done", false), "the finished text takes its place");
        store.apply("a", AgentEvent::Delta("cut off".into()));
        store.apply("a", AgentEvent::Text(Message { text: "**Hook changed** `Bash` before it ran".into(), ..Default::default() }));
        store.apply("a", AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: false });
        let said: Vec<_> = store.get("a").unwrap().messages.iter().skip(2).map(|m| (m.text.as_str(), m.live)).collect();
        assert_eq!(said, [("cut off", false), ("**Hook changed** `Bash` before it ran", false)], "a note is not the stream's end, the turn's end is");
        let line = serde_json::json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "more"}}, "parent_tool_use_id": null});
        store.apply_line("a", &line);
        assert_eq!(store.get("a").unwrap().messages.back().map(|m| (m.text.as_str(), m.live)), Some(("more", true)));
    }

    #[test]
    fn a_long_message_is_kept_whole_while_it_streams_and_once_it_is_done() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: ".".into(), model: "m".into(), mode: "auto".into() });
        let long = "word ".repeat(20_000);
        store.apply("a", AgentEvent::Text(Message { user: true, text: long.clone(), ..Default::default() }));
        long.as_bytes().chunks(1000).for_each(|c| store.apply("a", AgentEvent::Delta(String::from_utf8(c.to_vec()).unwrap())));
        let a = store.get("a").unwrap();
        assert_eq!((a.messages[0].text.as_str(), a.messages[1].text.as_str()), (long.as_str(), long.as_str()), "the stream grows to the end");
        store.apply("a", AgentEvent::Text(Message { text: format!("{long}end"), ..Default::default() }));
        assert_eq!(store.get("a").unwrap().messages[1].text, format!("{long}end"));
    }

    fn lines(text: &str) -> impl Iterator<Item = Value> + '_ {        text.lines().map(|l| serde_json::from_str(l).unwrap())
    }

    #[test]
    fn stream_replay() {
        let mut store = Store::default();
        let mut asked = 0;
        for line in lines(include_str!("fixtures/stream.jsonl")) {
            store.apply_line(SESSION, &line);
            if line["type"] == "control_request" {
                asked += 1;
                let a = store.get(SESSION).unwrap();
                assert_eq!(a.status, Status::NeedsPermission);
                assert_eq!(a.pending_permission.as_ref().unwrap().tool, "Write");
            }
        }
        assert_eq!(asked, 2);

        let a = store.get(SESSION).unwrap();
        assert_eq!((a.source, a.status, a.parent.as_deref()), (Source::Spawned, Status::Waiting, None));
        assert_eq!((a.model.as_str(), a.mode.as_str()), ("claude-sonnet-5-5", "acceptEdits"));
        assert_eq!(a.folder, PathBuf::from("C:\\work"));
        assert!(a.pending_permission.is_none());
        assert_eq!(a.files.len(), 1, "the denied write must not count");
        assert_eq!(a.files["C:\\work\\hello.txt"], FileStat { added: 1, removed: 0 });
        assert_eq!(a.steps.iter().map(|s| s.tool.as_str()).collect::<Vec<_>>(), ["Write", "Write", "Agent"]);
        assert_eq!(a.steps[0].arg, "hello.txt");
        assert_eq!(a.context_window, 1_000_000);
        assert_eq!(a.context_tokens, 4 + 601 + 63298);
        assert!((a.context_pct() - 6.39).abs() < 0.01);
        assert_eq!(a.duration_ms, 3936 + 2331 + 5745 + 1851);
        assert!(a.tokens > a.context_tokens);

        let c = store.get(CHILD).unwrap();
        assert_eq!((c.parent.as_deref(), c.status), (Some(SESSION), Status::Done));
        assert_eq!((c.title.as_str(), c.model.as_str(), c.duration_ms), ("Reply pong", "claude-sonnet-5-5", 2137));
        assert!(c.ended.is_some());
        let said: Vec<_> = a.messages.iter().map(|m| (m.user, m.text.as_str())).collect();
        assert_eq!(&said[..2], [(false, "Done."), (false, "Denied.")]);

        let u = store.usage.unwrap();
        assert_eq!((u.five_hour.used, u.seven_day.used, u.five_hour.resets_at), (0.17, 0.41, 1796571000));
    }

    #[test]
    fn transcript_replay_matches_stream() {
        let mut live = Store::default();
        for line in lines(include_str!("fixtures/stream.jsonl")) {
            live.apply_line(SESSION, &line);
        }
        let mut disk = Store::default();
        disk.apply(SESSION, AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: String::new(), mode: String::new() });
        for line in lines(include_str!("fixtures/transcript.jsonl")) {
            disk.apply_line(SESSION, &line);
        }
        for line in lines(include_str!("fixtures/subagent.jsonl")) {
            disk.apply_line(CHILD, &line);
        }
        for id in [SESSION, CHILD] {
            let (a, b) = (live.get(id).unwrap(), disk.get(id).unwrap());
            assert_eq!((a.status, &a.model, &a.parent, &a.title), (b.status, &b.model, &b.parent, &b.title));
            let calls = |s: &VecDeque<Step>| s.iter().map(|s| format!("{} {}", s.tool, s.arg)).collect::<Vec<_>>();
            assert_eq!((&a.files, calls(&a.steps), a.context_tokens), (&b.files, calls(&b.steps), b.context_tokens));
        }
        let b = disk.get(SESSION).unwrap();
        assert_eq!((b.source, b.mode.as_str(), b.effort.as_deref()), (Source::External, "acceptEdits", Some("medium")));
    }

    #[test]
    fn ended_agents_fade_expire_with_their_subagents_and_fork() {
        let mut store = Store::default();
        let init = || AgentEvent::Init { source: Source::External, folder: ".".into(), model: "m".into(), mode: "auto".into() };
        store.apply("a", init());
        store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "t".into(), model: None });
        store.apply("b", init());
        store.apply("a", AgentEvent::Status(Status::Done));
        let now = SystemTime::now();
        let idle = store.get("b").unwrap().fade(now + fade_time() / 2);
        assert!((idle - 0.5).abs() < 0.01, "a waiting chat fades too: {idle}");
        store.apply("b", AgentEvent::Status(Status::Working));
        assert_eq!(store.get("b").unwrap().fade(now + fade_time() * 2), 1.0);
        let half = store.get("a").unwrap().fade(now + fade_time() / 2);
        assert!((half - 0.5).abs() < 0.01, "{half}");

        store.fork("a", "c");
        let c = store.get("c").unwrap();
        assert_eq!((c.source, c.status, c.ended, c.model.as_str()), (Source::Spawned, Status::Waiting, None, "m"));

        store.apply("b", AgentEvent::Status(Status::Done));
        store.fork("b", "b");
        let b = store.get("b").unwrap();
        assert_eq!((b.source, b.status, b.ended), (Source::Spawned, Status::Waiting, None), "resumed in place");

        store.expire(now + fade_time() / 2);
        assert_eq!(store.agents.len(), 4);
        store.touch("a");
        store.pinned = vec!["a".into()];
        assert_eq!(store.fade(store.get("a").unwrap(), now + fade_time() * 2), 1.0, "a pinned chat does not fade");
        store.expire(now + fade_time() * 2);
        assert_eq!(store.agents.len(), 4, "nor does it end");
        store.pinned.clear();
        store.expire(now + fade_time() * 2);
        let left: Vec<_> = store.agents.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(left, ["b", "c"], "the ended root goes with its subagent, waiting chats stay open");
    }

    #[test]
    fn a_chat_belongs_to_its_own_folder_wherever_it_works_now() {
        let repo = std::env::temp_dir().join(format!("nova-place-{}", std::process::id()));
        let tree = repo.join(".claude").join("worktrees").join("busy-bee");
        std::fs::create_dir_all(repo.join(".git").join("worktrees").join("busy-bee")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::create_dir_all(tree.join("src")).unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}", repo.join(".git").join("worktrees").join("busy-bee").display())).unwrap();
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: repo.clone(), model: String::new(), mode: String::new() });
        let home = store.get("a").unwrap().home.clone();
        let mut at = |folder: PathBuf| {
            store.apply("a", AgentEvent::Init { source: Source::Spawned, folder, model: String::new(), mode: String::new() });
            store.get("a").unwrap().place()
        };
        assert_eq!(at(repo.join("src")), home, "a cd into a subfolder does not move the chat");
        assert!(at(tree.join("src")).ends_with("busy-bee"), "a chat in a worktree belongs to that worktree");
        _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn exit_while_working_is_an_error() {
        let mut store = Store::default();
        let init = AgentEvent::Init { source: Source::Spawned, folder: ".".into(), model: "m".into(), mode: "auto".into() };
        store.apply("a", init);
        store.apply("a", AgentEvent::Status(Status::Working));
        store.apply("a", AgentEvent::Exited);
        assert_eq!(store.get("a").unwrap().status, Status::Error);
        store.apply("a", AgentEvent::Status(Status::Waiting));
        store.apply("a", AgentEvent::Exited);
        assert_eq!(store.get("a").unwrap().status, Status::Done);
    }

    #[test]
    fn remote_control_follows_the_stream() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: ".".into(), model: "m".into(), mode: "auto".into() });
        let ask = Permission { request_id: "r1".into(), tool: "Bash".into(), description: String::new(), input: Value::Null, tool_use: "t".into(), suggestions: Default::default() };
        store.apply("a", AgentEvent::Permission(Some(ask)));
        store.apply_live("a", &serde_json::json!({"type": "control_cancel_request", "request_id": "other"}));
        assert!(store.get("a").unwrap().pending_permission.is_some(), "another request's cancel leaves the card");
        store.apply_live("a", &serde_json::json!({"type": "control_cancel_request", "request_id": "r1"}));
        assert!(store.get("a").unwrap().pending_permission.is_none(), "a request answered on the phone clears the card");

        let ask = |id: &str| AgentEvent::Permission(Some(Permission { request_id: id.into(), tool: "Bash".into(), description: String::new(), input: Value::Null, tool_use: id.into(), suggestions: Default::default() }));
        let shown = |store: &Store| store.get("a").unwrap().pending_permission.as_ref().map(|p| p.request_id.clone());
        ["p1", "p2", "p3"].iter().for_each(|id| _ = store.apply("a", ask(id)));
        assert_eq!(shown(&store).as_deref(), Some("p1"), "a second request does not replace the first");
        store.apply_live("a", &serde_json::json!({"type": "control_cancel_request", "request_id": "p2"}));
        store.fork("a", "copy");
        store.apply("copy", AgentEvent::Permission(None));
        assert!(store.get("copy").unwrap().pending_permission.is_none(), "a copy does not wait for the old chat's requests");
        store.apply("a", AgentEvent::Permission(None));
        assert_eq!(shown(&store).as_deref(), Some("p3"), "the next one waiting shows once the first is answered, a cancelled one never");
        store.apply("a", AgentEvent::Permission(None));
        assert_eq!(shown(&store), None);

        store.apply("a", AgentEvent::Remote(Some("https://claude.ai/code/session_1".into())));
        store.apply_live("a", &serde_json::json!({"type": "system", "subtype": "bridge_state", "state": "failed", "failure_kind": "transient"}));
        assert!(store.get("a").unwrap().remote.is_some(), "a dropped connection that retries stays on");
        store.apply_live("a", &serde_json::json!({"type": "system", "subtype": "bridge_state", "state": "failed", "failure_kind": "terminal", "detail": "signed out"}));
        let a = store.get("a").unwrap();
        assert!(a.remote.is_none() && a.messages.back().is_some_and(|m| m.text.contains("signed out")));
        store.apply("a", AgentEvent::Remote(Some("u".into())));
        store.apply("a", AgentEvent::Exited);
        assert!(store.get("a").unwrap().remote.is_none(), "a session that ended is no longer remote");
    }
}
