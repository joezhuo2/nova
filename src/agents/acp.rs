use serde_json::{Value, json};
use crate::modes::{self, Modes};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub cmd: &'static str,
    args: &'static [&'static str],
    list: &'static [&'static str],
    pub install: &'static str,
    pub login: &'static [&'static str],
    pkg: &'static str,
    check: &'static [&'static str],
    update: &'static [&'static str],
}

pub const PROVIDERS: [Provider; 8] = [
    Provider { id: "codex", name: "Codex", cmd: "codex", args: &["app-server"], list: &["debug", "models"], install: "npm install -g @openai/codex", login: &["login"], pkg: "@openai/codex", check: &[], update: &["update"] },
    Provider { id: "opencode", name: "opencode", cmd: "opencode", args: &["acp"], list: &["models"], install: "npm install -g opencode-ai", login: &["auth", "login"], pkg: "opencode-ai", check: &[], update: &["upgrade"] },
    Provider { id: "kiro", name: "Kiro", cmd: "kiro-cli", args: &["acp"], list: &["chat", "--list-models", "--format", "json"], install: "https://kiro.dev/cli/", login: &["login"], pkg: "", check: &["update", "--check"], update: &["update"] },
    Provider { id: "copilot", name: "Copilot", cmd: "copilot", args: &["--acp"], list: &[], install: "npm install -g @github/copilot", login: &["login"], pkg: "@github/copilot", check: &[], update: &["update"] },
    Provider { id: "gemini", name: "Gemini", cmd: "gemini", args: &["--acp"], list: &["--list-models"], install: "npm install -g @google/gemini-cli", login: &[], pkg: "@google/gemini-cli", check: &[], update: &[] },
    Provider { id: "qwen", name: "Qwen", cmd: "qwen", args: &["--acp"], list: &[], install: "npm install -g @qwen-code/qwen-code", login: &[], pkg: "@qwen-code/qwen-code", check: &[], update: &["update"] },
    Provider { id: "antigravity", name: "Antigravity", cmd: "agy", args: &["acp"], list: &["models"], install: "irm https://antigravity.google/cli/install.ps1 | iex", login: &["acp", "--login"], pkg: "", check: &[], update: &["update"] },
    Provider { id: "grok", name: "Grok", cmd: "grok", args: &["agent", "stdio"], list: &["models"], install: "irm https://x.ai/cli/install.ps1 | iex", login: &["login"], pkg: "", check: &["update", "--check", "--json"], update: &["update"] },
];

static MAKER: Provider = Provider { id: crate::make::ID, name: crate::make::HEAD, cmd: "", args: &[crate::make::FLAG], list: &[], install: "", login: &[], pkg: "", check: &[], update: &[] };

static SESSIONS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static WINDOWS: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
static LOADS: Mutex<Option<HashMap<&'static str, bool>>> = Mutex::new(None);

pub enum Msg {
    Nova(Value),
    Agent(Value),
    Eof,
}

pub fn provider(model: &str) -> Option<(&'static Provider, &str)> {
    let (id, bare) = model.split_once(':')?;
    PROVIDERS.iter().chain([&MAKER]).find(|p| p.id == id).map(|p| (p, bare))
}

pub fn find(cmd: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    let kinds: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    let found = std::env::split_paths(&paths).flat_map(|d| kinds.iter().map(move |e| d.join(format!("{cmd}{e}")))).find(|p| p.is_file());
    // these installers add their folder to the user PATH, which a Nova started before the install does not see
    let home = match cmd {
        "agy" => std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"agy\bin\agy.exe")),
        "grok" => std::env::var_os("USERPROFILE").map(|d| PathBuf::from(d).join(r".grok\bin\grok.exe")),
        _ => None,
    };
    found.or(home.filter(|p| p.is_file()))
}

fn learn_modes(p: &Provider, catalog: &Value) {
    for m in catalog["models"].as_array().into_iter().flatten() {
        let Some(id) = m["slug"].as_str().or(m["model_id"].as_str()).map(|s| format!("{}:{s}", p.id)) else { continue };
        if m["supported_reasoning_levels"].as_array().into_iter().flatten().any(|l| l["effort"] == modes::PERSISTENT) {
            modes::learn(modes::PERSISTENT, id.clone(), modes::PERSISTENT);
        }
        let quick = |t: &&Value| ["id", "name"].iter().any(|k| t[*k].as_str().is_some_and(|s| matches!(s.to_lowercase().as_str(), "fast" | "priority")));
        if let Some(tier) = m["service_tiers"].as_array().into_iter().flatten().find(quick).and_then(|t| t["id"].as_str()) {
            modes::learn(modes::FAST, id, tier);
        }
    }
}

/// Lets a chat Nova did not start, such as an imported one, resume the provider's session `sid`.
pub fn remember(id: &str, sid: &str) {
    SESSIONS.lock().unwrap().get_or_insert_default().insert(id.into(), sid.into());
}

pub fn session(id: &str) -> Option<String> {
    SESSIONS.lock().unwrap().get_or_insert_default().get(id).cloned().filter(|s| !s.is_empty())
}

pub fn loads(provider: &str) -> bool {
    provider == "codex" || LOADS.lock().unwrap().get_or_insert_default().get(provider).copied().unwrap_or(false)
}

pub fn window(model: &str) -> u64 {
    WINDOWS.lock().unwrap().get_or_insert_default().get(model).copied().unwrap_or(1_000_000)
}

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd, 0x0800_0000);
    cmd
}

pub fn pretty(id: &str) -> String {
    let last = id.rsplit('/').next().unwrap_or(id);
    let words = last.strip_prefix("claude-").unwrap_or(last).split(['-', '_']).filter(|w| !w.is_empty());
    let word = |w: &str| match w {
        "gpt" => "GPT".to_string(),
        w => {
            let mut rest = w.chars();
            rest.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + rest.as_str())
        }
    };
    words.map(word).collect::<Vec<_>>().join(" ")
}

fn listed(out: &str) -> Vec<String> {
    if let Ok(v) = serde_json::from_str::<Value>(out) {
        let shown = v["models"].as_array().into_iter().flatten().filter(|m| m["visibility"] != "hide");
        return shown.filter_map(|m| m["model_id"].as_str().or(m["slug"].as_str()).map(Into::into)).collect();
    }
    if let Some((_, rest)) = out.split_once("Available models:") {
        return rest.lines().filter_map(|l| l.trim().trim_start_matches(['*', '-', ' ']).split_whitespace().next().map(Into::into)).collect();
    }
    let id = |l: &str| match l.split_once(' ') {
        _ if l.contains('\t') => l.split('\t').next().map(Into::into),
        None => Some(l.to_string()),
        Some((id, rest)) => rest.starts_with('(').then(|| id.to_string()),
    };
    out.lines().filter(|l| !l.is_empty() && !l.starts_with(char::is_whitespace)).filter_map(id).collect()
}

fn version_words(out: &str) -> impl Iterator<Item = &str> {
    out.split(|c: char| !c.is_ascii_digit() && c != '.').map(|w| w.trim_matches('.')).filter(|w| w.contains('.') && w.len() <= 40)
}

fn said(p: &Provider, args: &[&str]) -> Option<String> {
    let out = hidden(Command::new(find(p.cmd)?).args(args).stdin(Stdio::null()).stderr(Stdio::null())).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn newest_in(p: &Provider, out: &str) -> Option<String> {
    if !p.pkg.is_empty() {
        return serde_json::from_str::<Value>(out).ok()?["version"].as_str().and_then(|v| version_words(v).next()).map(Into::into);
    }
    version_words(out).max_by_key(|v| crate::update::numbers(v)).map(Into::into)
}

pub fn versions(p: &Provider) -> (Option<String>, Option<String>) {
    let have = said(p, &["--version"]).and_then(|o| version_words(&o).next().map(String::from));
    let newest = match (have.is_some(), p.pkg, p.check) {
        (false, ..) | (_, "", []) => None,
        (_, "", check) => said(p, check),
        (_, pkg, _) => crate::update::curl(&["--max-time", "15", &format!("https://registry.npmjs.org/{pkg}/latest")]).map(|b| String::from_utf8_lossy(&b).into_owned()),
    };
    (have, newest.and_then(|o| newest_in(p, &o)))
}

pub fn shares_npm(p: &Provider) -> bool {
    !p.pkg.is_empty()
}

pub fn checks_itself(p: &Provider) -> bool {
    p.pkg.is_empty() && p.check.is_empty()
}

pub fn update_line(p: &Provider) -> String {
    let run = match (find(p.cmd), p.update) {
        (_, []) | (None, _) => format!("{}@latest", p.install),
        (Some(exe), args) => format!("\"{}\" {}", exe.display(), args.join(" ")),
    };
    if cfg!(windows) { format!("cmd.exe /c \"{run}\"") } else { run }
}

pub fn models(p: &Provider, login: Vec<(String, String)>) -> Vec<String> {
    let out = find(p.cmd).filter(|_| !p.list.is_empty()).and_then(|exe| hidden(Command::new(exe).args(p.list).envs(login).stdin(Stdio::null()).stderr(Stdio::null())).output().ok());
    let out = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    if let Ok(v) = serde_json::from_str::<Value>(&out) {
        let found = v["models"].as_array().into_iter().flatten().filter_map(|m| Some((format!("{}:{}", p.id, m["model_id"].as_str()?), m["context_window_tokens"].as_u64()?)));
        WINDOWS.lock().unwrap().get_or_insert_default().extend(found);
        learn_modes(p, &v);
    }
    let mut ids = listed(&out);
    if ids.is_empty() {
        ids.push(String::new());
    }
    ids.into_iter().map(|m| format!("{}:{m}", p.id)).collect()
}

fn filled(v: &Value) -> bool {
    v.as_object().is_some_and(|o| !o.is_empty()) || v.as_array().is_some_and(|a| !a.is_empty()) || v.as_str().is_some_and(|s| !s.is_empty())
}

pub fn signed_in(p: &Provider, home: &Path) -> bool {
    signed_at(p, &crate::accounts::main_base(p.id, home).unwrap_or_default())
}

pub fn signed_at(p: &Provider, base: &Path) -> bool {
    let json = |rel: &str| crate::accounts::json(&base.join(rel));
    match p.id {
        "codex" => {
            let auth = json("auth.json");
            filled(&auth["tokens"]) || filled(&auth["OPENAI_API_KEY"])
        }
        "opencode" => filled(&json("opencode/auth.json")),
        "copilot" => {
            let config = json("config.json");
            filled(&config["loggedInUsers"]) || filled(&config["logged_in_users"])
        }
        "gemini" => base.join(".gemini/oauth_creds.json").is_file(),
        "qwen" => base.join("oauth_creds.json").is_file() || filled(&json("subscription_credentials.json")["tokens"]),
        "grok" => filled(&json("auth.json")),
        // shortcut: on Linux its keyring entry is filed under "username", which this lookup misses, so it stays unmarked there
        "antigravity" => crate::accounts::has_key(if cfg!(windows) { "gemini:antigravity" } else { "gemini" }, "antigravity"),
        "kiro" => find(p.cmd).and_then(|exe| hidden(Command::new(exe).arg("whoami").stdin(Stdio::null()).stderr(Stdio::null())).output().ok()).is_some_and(|o| o.status.success() && o.stdout.starts_with(b"Logged in")),
        _ => false,
    }
}

pub fn pays(p: &Provider, base: &Path) -> bool {
    let json = |rel: &str| crate::accounts::json(&base.join(rel));
    let picked = |rel: &str, free: &[&str]| json(rel)["security"]["auth"]["selectedType"].as_str().is_some_and(|t| !free.contains(&t));
    match p.id {
        "codex" => {
            let auth = json("auth.json");
            auth["auth_mode"] == "apikey" || (filled(&auth["OPENAI_API_KEY"]) && !filled(&auth["tokens"]))
        }
        "gemini" => picked(".gemini/settings.json", &["oauth-personal"]),
        "qwen" => picked("settings.json", &["qwen-oauth", "qwen-subscription"]),
        "opencode" => json("opencode/auth.json").as_object().into_iter().flatten().any(|(_, a)| a["type"] != "oauth"),
        _ => false,
    }
}

pub fn unbase64(text: &str) -> Vec<u8> {
    let digit = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'-' | b'+' => Some(62),
        b'_' | b'/' => Some(63),
        _ => None,
    };
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for d in text.bytes().map_while(digit) {
        (acc, bits) = (acc << 6 | d as u32, bits + 6);
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

pub fn codex_plan(base: &Path) -> Option<String> {
    let auth = std::fs::read_to_string(base.join("auth.json")).ok()?;
    let token = serde_json::from_str::<Value>(&auth).ok()?["tokens"]["id_token"].as_str()?.to_string();
    let claims: Value = serde_json::from_slice(&unbase64(token.split('.').nth(1)?)).ok()?;
    let plan = claims["https://api.openai.com/auth"]["chatgpt_plan_type"].as_str()?;
    (plan.len() <= 40 && plan.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then(|| plan.to_lowercase())
}

pub fn kiro_usage(exe: &Path) -> Option<Value> {
    let dir = std::env::temp_dir();
    let mut child = hidden(Command::new(exe).args(["acp", "--agent-engine", "v2"]).env_remove("CLAUDE_CODE_SESSION_ID").current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())).spawn().ok()?;
    let (mut input, out) = (child.stdin.take()?, child.stdout.take()?);
    let child = std::sync::Arc::new(Mutex::new(child));
    let late = child.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(30));
        let _ = late.lock().unwrap().kill();
    });
    let mut heard = BufReader::new(out).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str::<Value>(&l).ok());
    let mut ask = |id: u64, method: &str, params: Value| {
        writeln!(input, "{}", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).ok()?;
        heard.find(|v| v["id"] == id)
    };
    let said = ask(1, "initialize", json!({"protocolVersion": 1, "clientCapabilities": {}})).and_then(|_| {
        let sid = text(&ask(2, "session/new", json!({"cwd": &dir, "mcpServers": []}))?["result"]["sessionId"]);
        Some((ask(3, "_kiro.dev/commands/execute", json!({"sessionId": sid, "command": {"command": "usage", "args": {}}})), sid))
    });
    let _ = child.lock().unwrap().kill();
    let _ = child.lock().unwrap().wait();
    let (said, sid) = said?;
    if !sid.is_empty() {
        let _ = hidden(Command::new(exe).args(["chat", "--delete-session", &sid, "--session-source", "v2"]).current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())).status();
    }
    let result = said?["result"].clone();
    crate::accounts::heard_plan("kiro", result["data"]["planName"].as_str().unwrap_or_default());
    Some(result)
}

fn tool_name(kind: &str) -> &'static str {
    match kind {
        "execute" => "Bash",
        "read" => "Read",
        "edit" => "Edit",
        "delete" => "Delete",
        "move" => "Move",
        "search" => "Grep",
        "fetch" => "WebFetch",
        "think" => "Think",
        _ => "Tool",
    }
}

struct Tool {
    name: &'static str,
    title: String,
    input: Value,
    said: bool,
}

struct Session<F, W> {
    p: &'static Provider,
    id: String,
    out: W,
    emit: F,
    folder: String,
    model: String,
    mode: String,
    resume: Option<String>,
    sid: String,
    ready: bool,
    failed: bool,
    next: u64,
    waiting: HashMap<u64, &'static str>,
    queued: Vec<Value>,
    images: bool,
    busy: bool,
    model_option: Option<String>,
    mode_option: Option<String>,
    modes: Vec<String>,
    allow: Option<(String, String)>,
    tools: HashMap<String, Tool>,
    asks: HashMap<String, (Value, Vec<Value>)>,
    text: String,
    thought: String,
    used: u64,
    size: u64,
    turn: Instant,
    turns: u32,
    prompt_rpc: Value,
    turn_id: String,
    thoughts: bool,
    picked: Modes,
    standards: String,
    subtasks: HashMap<String, String>,
    under: Option<String>,
    back: Option<Sender<Msg>>,
    mcp: Value,
    early: u8,
    armed: bool,
    squeezes: bool,
    squeezing: bool,
    windows: super::limits::Limits,
    limited: bool,
    heard: crate::context::Heard,
}

const LIMIT_SAID: [&str; 4] = ["usage limit", "exhausted your", "quota exceeded", "quota exhausted"];

fn out_of_usage(error: &Value) -> bool {
    let said = format!("{} {}", error["message"].as_str().unwrap_or_default(), error["data"]).to_lowercase();
    error["usage"] == true || (!said.contains("disk quota") && LIMIT_SAID.iter().any(|l| said.contains(l)))
}

fn back_at(windows: &super::limits::Limits, now: u64) -> u64 {
    windows.iter().filter(|w| w.1.used >= 1.0 && w.1.resets_at > now).map(|w| w.1.resets_at).max().unwrap_or(now + 3600)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

impl<F: Fn(&str, Option<Value>), W: Write> Session<F, W> {
    fn new(p: &'static Provider, id: &str, out: W, emit: F, folder: &Path, model: &str, mode: &str, resume: Option<String>) -> Self {
        Session {
            p,
            id: id.into(),
            out,
            emit,
            folder: folder.to_string_lossy().into_owned(),
            model: model.into(),
            mode: mode.into(),
            resume,
            sid: String::new(),
            ready: false,
            failed: false,
            next: 0,
            waiting: HashMap::new(),
            queued: Vec::new(),
            images: false,
            busy: false,
            model_option: None,
            mode_option: None,
            modes: Vec::new(),
            allow: None,
            tools: HashMap::new(),
            asks: HashMap::new(),
            text: String::new(),
            thought: String::new(),
            used: 0,
            size: 0,
            turn: Instant::now(),
            turns: 0,
            prompt_rpc: Value::Null,
            turn_id: String::new(),
            thoughts: true,
            picked: Modes::default(),
            standards: String::new(),
            subtasks: HashMap::new(),
            under: None,
            back: None,
            mcp: json!([]),
            early: 0,
            armed: true,
            squeezes: p.id == "opencode",
            squeezing: false,
            windows: Vec::new(),
            limited: false,
            heard: Default::default(),
        }
    }

    fn write(&mut self, v: Value) {
        let lines = if self.p.id == "codex" { self.to_codex(v) } else { vec![v] };
        for line in lines {
            let _ = writeln!(self.out, "{line}");
        }
        let _ = self.out.flush();
    }

    fn to_codex(&mut self, v: Value) -> Vec<Value> {
        let (id, params) = (v["id"].clone(), &v["params"]);
        let thread = || json!(self.sid);
        let env = |s: &Value| s["env"].as_array().into_iter().flatten().map(|e| (text(&e["name"]), e["value"].clone())).collect::<serde_json::Map<_, _>>();
        let servers = params["mcpServers"].as_array().into_iter().flatten().map(|s| (format!("mcp_servers.{}", text(&s["name"])), json!({"command": s["command"], "args": s["args"], "env": env(s), "tool_timeout_sec": 660})));
        let early = (self.early > 0).then(|| ("model_post_turn_compact_threshold_percent".to_string(), self.early.into()));
        let config = Some(Value::Object(servers.chain(early).collect())).filter(|c| c.as_object().is_some_and(|o| !o.is_empty()));
        let told = Some(self.told()).filter(|t| !t.is_empty());
        match v["method"].as_str() {
            Some("initialize") => vec![json!({"id": id, "method": "initialize", "params": {"clientInfo": params["clientInfo"]}})],
            Some("session/new") => {
                let policy = if matches!(self.mode.as_str(), "manual" | "default") { "untrusted" } else { "on-request" };
                vec![json!({"method": "initialized"}), json!({"id": id, "method": "thread/start", "params": {"cwd": params["cwd"], "approvalPolicy": policy, "config": config, "developerInstructions": told}})]
            }
            Some("session/load") => vec![json!({"method": "initialized"}), json!({"id": id, "method": "thread/resume", "params": {"threadId": params["sessionId"], "config": config, "developerInstructions": told}})],
            Some("session/prompt") => {
                self.prompt_rpc = id.clone();
                let input = |b: &Value| match b["type"].as_str() {
                    Some("image") => json!({"type": "image", "url": format!("data:{};base64,{}", text(&b["mimeType"]), text(&b["data"]))}),
                    _ => json!({"type": "text", "text": b["text"]}),
                };
                let mut start = json!({"threadId": thread(), "input": params["prompt"].as_array().into_iter().flatten().map(input).collect::<Vec<_>>()});
                if !self.model.is_empty() {
                    start["model"] = self.model.clone().into();
                }
                let (model, own) = (self.shown(), self.picked.own(&self.shown()));
                if let Some(level) = modes::native(modes::PERSISTENT, &model).filter(|_| self.picked.persistent) {
                    start["effort"] = level.into();
                } else if own.fast || own.feather {
                    start["effort"] = self.picked.effort(&model, "high").into();
                }
                if let Some(tier) = modes::native(modes::FAST, &model).filter(|_| self.picked.fast) {
                    start["serviceTier"] = tier.into();
                }
                vec![json!({"id": id, "method": "turn/start", "params": start})]
            }
            Some(m @ "account/rateLimits/read") => vec![json!({"id": id, "method": m, "params": params})],
            Some("session/cancel") => {
                self.next += 1;
                vec![json!({"id": self.next, "method": "turn/interrupt", "params": {"threadId": thread(), "turnId": self.turn_id}})]
            }
            Some(_) => Vec::new(),
            None if v["result"]["outcome"].is_object() => {
                let decision = v["result"]["outcome"]["optionId"].as_str().unwrap_or("cancel");
                match decision.strip_prefix("mcp:") {
                    Some(action) => vec![json!({"id": id, "result": {"action": action, "content": {}}})],
                    None => vec![json!({"id": id, "result": {"decision": decision}})],
                }
            }
            None => vec![v],
        }
    }

    fn from_codex(&mut self, v: &Value) -> Vec<Value> {
        let (p, item) = (&v["params"], &v["params"]["item"]);
        let update = |u: Value| vec![json!({"method": "session/update", "params": {"update": u}})];
        let Some(method) = v["method"].as_str() else {
            let turn = &v["result"]["turn"];
            return match (v["id"] == self.prompt_rpc, turn["id"].as_str(), v["result"]["thread"]["id"].as_str()) {
                (true, Some(turn), _) => {
                    self.turn_id = turn.into();
                    Vec::new()
                }
                (_, _, Some(thread)) => vec![json!({"id": v["id"], "result": {"sessionId": thread}})],
                _ => vec![v.clone()],
            };
        };
        match (method, item["type"].as_str().unwrap_or_default()) {
            ("item/agentMessage/delta", _) => update(json!({"sessionUpdate": "agent_message_chunk", "content": {"text": p["delta"]}})),
            (m, _) if m.starts_with("item/reasoning/") && p["delta"].is_string() => update(json!({"sessionUpdate": "agent_thought_chunk", "content": {"text": p["delta"]}})),
            ("item/started" | "item/completed", kind @ ("commandExecution" | "fileChange" | "mcpToolCall" | "webSearch")) => {
                let paths: Vec<&str> = item["changes"].as_array().into_iter().flatten().filter_map(|c| c["path"].as_str()).collect();
                let (tool, title, input) = match kind {
                    "commandExecution" => ("execute", text(&item["command"]), json!({"command": item["command"]})),
                    "fileChange" => ("edit", paths.join(", "), json!({"file_path": paths.first()})),
                    "webSearch" => ("fetch", text(&item["query"]), json!({"query": item["query"]})),
                    _ => ("other", format!("{} {}", text(&item["server"]), text(&item["tool"])), json!({})),
                };
                let status = match (method, item["status"].as_str()) {
                    ("item/started", _) => "in_progress",
                    (_, Some("failed" | "declined")) => "failed",
                    _ => "completed",
                };
                let out = json!([{"type": "content", "content": {"type": "text", "text": item["aggregatedOutput"].as_str().unwrap_or_default()}}]);
                update(json!({"sessionUpdate": "tool_call_update", "toolCallId": item["id"], "kind": tool, "title": title, "status": status, "rawInput": input, "content": out}))
            }
            ("item/completed", "imageGeneration") => match item["savedPath"].as_str() {
                Some(path) => update(json!({"sessionUpdate": "agent_message_chunk", "content": {"text": format!("\n\n{}\n\n", crate::make::shown(&[path.into()], item["revisedPrompt"].as_str().unwrap_or("Picture")))}})),
                None => Vec::new(),
            },
            ("thread/tokenUsage/updated", _) => update(json!({"sessionUpdate": "usage_update", "used": p["tokenUsage"]["last"]["inputTokens"], "size": p["tokenUsage"]["modelContextWindow"]})),
            ("account/rateLimits/updated", _) => {
                self.windows = super::limits::read("codex", p).unwrap_or(std::mem::take(&mut self.windows));
                Vec::new()
            }
            ("turn/completed", _) => match p["turn"]["error"]["message"].as_str() {
                Some(e) => vec![json!({"id": self.prompt_rpc, "error": {"message": e, "usage": p["turn"]["error"]["codexErrorInfo"] == "usageLimitExceeded"}})],
                None => vec![json!({"id": self.prompt_rpc, "result": {"stopReason": p["turn"]["status"]}})],
            },
            ("item/commandExecution/requestApproval" | "item/fileChange/requestApproval", _) if v.get("id").is_some() => {
                let command = p["commandActions"][0]["command"].as_str().or(p["command"].as_str());
                let actions: Vec<&str> = p["commandActions"].as_array().into_iter().flatten().filter_map(|a| a["command"].as_str()).collect();
                let whole = p["command"].as_str().map_or_else(|| actions.join("\n"), crate::rules::unwrap_shell);
                let call = match command {
                    Some(c) => json!({"toolCallId": p["itemId"], "kind": "execute", "title": c, "rawInput": {"command": c, "nova_command": whole}}),
                    None => json!({"toolCallId": p["itemId"], "kind": "edit", "title": p["reason"].as_str().unwrap_or("Change files")}),
                };
                let offered = |d: &str| p["availableDecisions"].as_array().is_none_or(|a| a.iter().any(|x| x == d));
                let kinds = [("accept", "allow_once"), ("acceptForSession", "allow_always"), ("decline", "reject_once"), ("cancel", "reject_always")];
                let options: Vec<Value> = kinds.iter().filter(|k| offered(k.0)).map(|k| json!({"optionId": k.0, "kind": k.1})).collect();
                vec![json!({"id": v["id"], "method": "session/request_permission", "params": {"toolCall": call, "options": options}})]
            }
            ("mcpServer/elicitation/request", _) if v.get("id").is_some() && p["_meta"]["codex_approval_kind"] == "mcp_tool_call" => {
                let call = json!({"toolCallId": format!("mcp-{}", v["id"]), "kind": "other", "title": p["message"], "rawInput": p["_meta"]["tool_params"]});
                let options = json!([{"optionId": "mcp:accept", "kind": "allow_once"}, {"optionId": "mcp:decline", "kind": "reject_once"}]);
                vec![json!({"id": v["id"], "method": "session/request_permission", "params": {"toolCall": call, "options": options}})]
            }
            _ if v.get("id").is_some() => vec![v.clone()],
            _ => Vec::new(),
        }
    }

    fn call(&mut self, kind: &'static str, method: &str, params: Value) {
        self.next += 1;
        self.waiting.insert(self.next, kind);
        self.write(json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params}));
    }

    fn line(&self, mut v: Value) {
        if let Some(t) = &self.under {
            v["parent_tool_use_id"] = t.as_str().into();
        }
        (self.emit)(&self.id, Some(v));
    }

    fn context(&mut self, pct: Option<f64>) {
        let Some(pct) = pct.filter(|p| p.is_finite() && *p >= 0.0) else { return };
        self.size = window(&self.shown());
        self.used = (pct / 100.0 * self.size as f64).round() as u64;
    }

    fn say(&self, words: String) {
        self.line(json!({"type": "assistant", "message": {"content": [{"type": "text", "text": words}]}}));
    }

    fn shown(&self) -> String {
        format!("{}:{}", self.p.id, self.model)
    }

    fn told(&self) -> String {
        let time = if crate::calls::timed(&self.mcp) { crate::calls::TIME_LINE } else { "" };
        [time, &self.standards, &self.picked.text(&self.shown())].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    fn init(&self) {
        self.line(json!({"type": "system", "subtype": "init", "cwd": self.folder, "model": self.shown(), "permissionMode": self.mode}));
    }

    fn start(&mut self) {
        let caps = json!({"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false, "_meta": {"github.com/copilot": {"interactive": true}}});
        let info = json!({"name": "nova", "title": "Nova", "version": env!("CARGO_PKG_VERSION")});
        self.call("init", "initialize", json!({"protocolVersion": 1, "clientCapabilities": caps, "clientInfo": info}));
    }

    fn pump(&mut self) {
        if !self.ready || self.busy || self.queued.is_empty() {
            return;
        }
        let content = self.queued.remove(0);
        let mut prompt = vec![json!({"type": "text", "text": content.as_str().or(content[0]["text"].as_str()).unwrap_or_default()})];
        let images = content.as_array().into_iter().flatten().filter(|b| self.images && b["type"] == "image");
        prompt.extend(images.map(|b| json!({"type": "image", "mimeType": b["source"]["media_type"], "data": b["source"]["data"]})));
        let images = prompt.len() - 1;
        let told = self.told();
        if self.turns == 0 && self.p.id != "codex" && self.p.id != MAKER.id && !told.is_empty() {
            prompt.insert(0, json!({"type": "text", "text": told}));
        }
        if let Some(known) = self.recall(content.as_str().or(content[0]["text"].as_str()).unwrap_or_default()) {
            prompt.insert(prompt.len() - images, json!({"type": "text", "text": known}));
        }
        (self.busy, self.turn, self.turns) = (true, Instant::now(), self.turns + 1);
        self.init();
        self.call("prompt", "session/prompt", json!({"sessionId": self.sid, "prompt": prompt}));
    }

    fn recall(&mut self, asked: &str) -> Option<String> {
        let dir = crate::calls::memory(&self.mcp).filter(|_| self.p.id != MAKER.id)?;
        let limit = if self.early > 0 { self.size * u64::from(self.early) / 100 } else { self.size };
        crate::context::before_prompt(&dir, &mut self.heard, asked, (self.used, limit), crate::context::now())
    }

    fn squeeze(&mut self) -> bool {
        let full = self.early > 0 && self.size > 0 && self.used * 100 >= self.size * u64::from(self.early);
        if !(full && self.armed && self.squeezes) {
            self.armed |= !full;
            return false;
        }
        (self.busy, self.squeezing, self.armed) = (true, true, false);
        self.line(json!({"type": "system", "subtype": "status", "status": "compacting"}));
        match self.p.id {
            "kiro" => self.call("compact", "_kiro/session/compact", json!({"sessionId": self.sid})),
            _ => self.call("compact", "session/prompt", json!({"sessionId": self.sid, "prompt": [{"type": "text", "text": "/compact"}]})),
        }
        true
    }

    fn flush(&mut self) {
        let mut content = Vec::new();
        if !self.thought.trim().is_empty() {
            content.push(json!({"type": "thinking", "thinking": self.thought}));
        }
        if !self.text.trim().is_empty() {
            content.push(json!({"type": "text", "text": self.text}));
        }
        (self.thought, self.text) = (String::new(), String::new());
        if !content.is_empty() {
            self.line(json!({"type": "assistant", "message": {"content": content}}));
        }
    }

    fn set_model(&mut self, model: &str) {
        let bare = model.split_once(':').map_or(model, |m| m.1);
        if bare.is_empty() {
            return;
        }
        self.model = bare.into();
        if !self.ready {
            return;
        }
        match self.model_option.clone() {
            Some(option) => self.call("set", "session/set_config_option", json!({"sessionId": self.sid, "configId": option, "value": bare})),
            None => self.call("set", "session/set_model", json!({"sessionId": self.sid, "modelId": bare})),
        }
    }

    fn own_auto(&self) -> bool {
        self.allow.is_some() || self.modes.iter().any(|m| m == "auto")
    }

    fn set_mode(&mut self, mode: &str) {
        self.mode = mode.into();
        if let Some((option, was)) = self.allow.clone().filter(|_| self.ready) {
            let value = if mode == "auto" { "auto".to_string() } else { was };
            self.call("set", "session/set_config_option", json!({"sessionId": self.sid, "configId": option, "value": value}));
        }
        let plan = self.modes.iter().find(|m| m.to_lowercase().contains("plan"));
        let auto = self.modes.iter().find(|m| *m == "auto");
        let target = match mode {
            "plan" => plan,
            "auto" => auto.or(self.modes.first()),
            _ => self.modes.first(),
        };
        let Some(target) = target.cloned().filter(|_| self.ready) else { return };
        match self.mode_option.clone() {
            Some(option) => self.call("set", "session/set_config_option", json!({"sessionId": self.sid, "configId": option, "value": target})),
            None => self.call("set", "session/set_mode", json!({"sessionId": self.sid, "modeId": target})),
        }
    }

    fn reply(&mut self, kind: &'static str, v: &Value) {
        let error = v["error"]["message"].as_str();
        let r = &v["result"];
        match (kind, error) {
            ("init", None) => {
                LOADS.lock().unwrap().get_or_insert_default().insert(self.p.id, r["agentCapabilities"]["loadSession"] == true);
                self.squeezes |= r["agentCapabilities"]["_meta"]["kiro"]["extensionMethods"].as_array().is_some_and(|m| m.iter().any(|m| m == "_kiro/session/compact"));
                self.images = self.p.id == "codex" || r["agentCapabilities"]["promptCapabilities"]["image"] == true;
                match self.resume.take() {
                    Some(sid) => {
                        self.sid = sid;
                        self.call("session", "session/load", json!({"sessionId": self.sid, "cwd": self.folder, "mcpServers": self.mcp}));
                    }
                    None => self.call("session", "session/new", json!({"cwd": self.folder, "mcpServers": self.mcp})),
                }
            }
            ("session", None) => {
                if let Some(sid) = r["sessionId"].as_str() {
                    self.sid = sid.into();
                }
                SESSIONS.lock().unwrap().get_or_insert_default().insert(self.id.clone(), self.sid.clone());
                let options = r["configOptions"].as_array().map(Vec::as_slice).unwrap_or_default();
                // Antigravity's model option drops the effort variants that session/set_model and `agy models` use
                let skip = |category: &str| category == "model" && self.p.id == "antigravity";
                let by = |category: &str| options.iter().find(|o| (o["category"] == category || o["id"] == category) && !skip(category));
                let values = |o: &Value, key: &str| o.as_array().into_iter().flatten().map(|m| text(&m[key])).collect::<Vec<_>>();
                let models = by("model").map_or_else(|| values(&r["models"]["availableModels"], "modelId"), |o| values(&o["options"], "value"));
                self.modes = by("mode").map_or_else(|| values(&r["modes"]["availableModes"], "id"), |o| values(&o["options"], "value"));
                (self.model_option, self.mode_option) = (by("model").map(|o| text(&o["id"])), by("mode").map(|o| text(&o["id"])));
                self.allow = by("permissions").filter(|o| values(&o["options"], "value").iter().any(|v| v == "auto")).map(|o| (text(&o["id"]), text(&o["currentValue"])));
                self.ready = true;
                if !models.is_empty() {
                    self.line(json!({"type": "nova_models", "models": models.iter().map(|m| format!("{}:{m}", self.p.id)).collect::<Vec<_>>()}));
                }
                let (model, mode) = (self.model.clone(), self.mode.clone());
                self.set_model(&model);
                if mode == "plan" || (mode == "auto" && self.own_auto()) {
                    self.set_mode(&mode);
                }
                self.pump();
            }
            ("session", Some(e)) if !self.sid.is_empty() && v["error"]["code"] != -32000 => {
                SESSIONS.lock().unwrap().get_or_insert_default().remove(&self.id);
                self.init();
                self.say(format!("**{0} could not open this chat again:** {e}\n\nSend the message again to carry on in a new chat with a short handoff of this one. If {0} wants you to sign in, run `{1}` in a terminal first.", self.p.name, self.p.cmd));
                self.failed = true;
            }
            ("init" | "session", Some(e)) => {
                self.init();
                self.say(format!("**{} could not start:** {e}\n\nRun `{}` in a terminal to sign in or finish its setup, then send the message again.", self.p.name, self.p.cmd));
                self.failed = true;
            }
            ("prompt", _) => {
                self.flush();
                self.under = None;
                if let Some(e) = error {
                    self.say(format!("**{} stopped:** {e}", self.p.name));
                }
                let out = error.is_some() && out_of_usage(&v["error"]);
                if out || self.limited {
                    let info = if out { json!({"status": "rejected", "resetsAt": back_at(&self.windows, crate::context::now())}) } else { json!({"status": "allowed"}) };
                    self.line(json!({"type": "rate_limit_event", "rate_limit_info": info}));
                }
                self.limited = out;
                let used = if self.used > 0 { self.used } else { r["usage"]["inputTokens"].as_u64().unwrap_or(0) };
                let usage = json!({"input_tokens": used, "output_tokens": r["usage"]["outputTokens"].as_u64().unwrap_or(0)});
                self.line(json!({"type": "assistant", "message": {"id": format!("acp-{}", self.turns), "content": [], "usage": usage, "stop_reason": "end_turn"}}));
                let ms = self.turn.elapsed().as_millis() as u64;
                self.line(json!({"type": "result", "duration_ms": ms, "is_error": error.is_some(), "queued_turn_count": self.queued.len(), "modelUsage": {(self.shown()): {"contextWindow": self.size}}}));
                self.busy = false;
                if error.is_some() || !self.squeeze() {
                    self.pump();
                }
            }
            ("compact", _) => {
                (self.busy, self.squeezing) = (false, false);
                let failed = error.or((r["success"] == false).then(|| r["error"].as_str().unwrap_or("no reason given")));
                if failed.is_none() {
                    self.heard.compacted();
                }
                self.line(match failed {
                    Some(e) => json!({"type": "system", "subtype": "status", "status": null, "compact_result": "failed", "compact_error": e}),
                    None => json!({"type": "system", "subtype": "compact_boundary", "compact_metadata": {"trigger": "auto", "pre_tokens": self.used}}),
                });
                self.pump();
            }
            ("set", Some(e)) => self.say(format!("**{} did not change it:** {e}", self.p.name)),
            ("limits", None) => {
                if let Some(l) = super::limits::read(self.p.id, r) {
                    self.line(json!({"type": "nova_limits", "provider": self.p.id, "windows": super::limits::save(&l)}));
                    self.windows = l;
                }
            }
            _ => {}
        }
    }

    fn tool(&mut self, u: &Value) {
        let id = text(&u["toolCallId"]);
        let t = self.tools.entry(id.clone()).or_insert(Tool { name: "Tool", title: String::new(), input: json!({}), said: false });
        if let Some(kind) = u["kind"].as_str() {
            t.name = if u["_meta"]["kiro"]["kind"] == "agent-subtask" { "Agent" } else { tool_name(kind) };
        }
        if let Some(title) = u["title"].as_str() {
            t.title = title.into();
        }
        if u["rawInput"].is_object() {
            t.input = u["rawInput"].clone();
            self.heard.wrote(&t.input);
            self.heard.wrote(&t.input["arguments"]);
        }
        if let Some(path) = u["locations"][0]["path"].as_str().filter(|_| matches!(t.name, "Read" | "Edit" | "Delete") && t.input["file_path"].is_null()) {
            t.input["file_path"] = path.into();
        }
        self.heard.touched(t.input["file_path"].as_str().unwrap_or_default());
        let status = u["status"].as_str().unwrap_or("pending");
        let done = matches!(status, "completed" | "failed");
        if status == "pending" || (t.said && !done) {
            return;
        }
        let (name, said) = (t.name, t.said);
        let mut input = t.input.clone();
        if input["description"].is_null() {
            input["description"] = t.title.clone().into();
        }
        if name == "Bash" && input["command"].is_null() {
            input["command"] = t.title.clone().into();
        }
        if !said {
            t.said = true;
            self.flush();
            self.line(json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}}));
        }
        if !done {
            return;
        }
        self.tools.remove(&id);
        let parts = u["content"].as_array().map(Vec::as_slice).unwrap_or_default();
        let mut out: Vec<&str> = parts.iter().filter_map(|c| c["content"]["text"].as_str()).collect();
        if out.is_empty() {
            // Grok puts a tool's output only in rawOutput
            out.extend(u["rawOutput"]["Content"]["content"].as_str().or(u["rawOutput"]["output"].as_str()).or(u["rawOutput"].as_str()));
        }
        let mut line = json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": out.join("\n"), "is_error": status == "failed"}]}});
        if let Some(d) = parts.iter().find(|c| c["type"] == "diff") {
            line["toolUseResult"] = json!({"filePath": d["path"], "oldText": d["oldText"].as_str().unwrap_or_default(), "newText": d["newText"]});
        }
        if name == "Agent" && status == "completed" {
            line["toolUseResult"] = json!({"status": "completed", "agentId": id, "canContinueAgent": false});
        }
        self.line(line);
    }

    fn update(&mut self, u: &Value) {
        if self.squeezing && !matches!(u["sessionUpdate"].as_str(), Some("usage_update" | "session_info_update" | "available_commands_update")) {
            return;
        }
        let kiro = &u["_meta"]["kiro"];
        let task = kiro["agentSubtaskId"].as_str().unwrap_or_default();
        let owner = if kiro["kind"] == "agent-subtask" {
            self.subtasks.insert(task.into(), text(&u["toolCallId"]));
            None
        } else {
            self.subtasks.get(task).cloned()
        };
        if owner != self.under {
            self.flush();
            self.under = owner;
        }
        match u["sessionUpdate"].as_str().unwrap_or_default() {
            "agent_message_chunk" => {
                if let Some(more) = u["content"]["text"].as_str() {
                    if self.text.is_empty() {
                        self.flush();
                    }
                    self.text.push_str(more);
                    self.line(json!({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": more}}}));
                }
            }
            "agent_thought_chunk" if self.thoughts => self.thought.push_str(u["content"]["text"].as_str().unwrap_or_default()),
            "tool_call" | "tool_call_update" => self.tool(u),
            "plan" => {
                let todo = |e: &Value| json!({"content": e["content"], "activeForm": e["content"], "status": e["status"]});
                let todos: Vec<Value> = u["entries"].as_array().into_iter().flatten().map(todo).collect();
                self.flush();
                self.line(json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "", "name": "TodoWrite", "input": {"todos": todos}}]}}));
            }
            "session_info_update" if u["title"].is_string() => self.line(json!({"type": "ai-title", "aiTitle": u["title"]})),
            "session_info_update" if self.under.is_none() => self.context(kiro["contextUsage"]["usagePercentage"].as_f64()),
            "available_commands_update" => self.squeezes |= self.p.id == "copilot" && u["availableCommands"].as_array().is_some_and(|l| l.iter().any(|c| c["name"] == "compact")),
            "usage_update" => (self.used, self.size) = (u["used"].as_u64().unwrap_or(self.used), u["size"].as_u64().unwrap_or(self.size)),
            _ => {}
        }
    }

    fn ask(&mut self, rpc: Value, params: &Value) {
        let options = params["options"].as_array().cloned().unwrap_or_default();
        let auto = self.mode == "auto" && !self.own_auto() && options.iter().any(|o| o["kind"] == "allow_once");
        let call = &params["toolCall"];
        let id = text(&call["toolCallId"]);
        let known = self.tools.get(&id);
        let title = call["title"].as_str().map_or_else(|| known.map(|t| t.title.clone()).unwrap_or_default(), Into::into);
        let name = call["kind"].as_str().map(tool_name).or(known.map(|t| t.name)).unwrap_or("Tool");
        let mut input = if call["rawInput"].is_object() { call["rawInput"].clone() } else { known.map_or(json!({}), |t| t.input.clone()) };
        let raw = input.clone();
        if name == "Bash" && input["command"].is_null() {
            input["command"] = title.clone().into();
        }
        let paths: Vec<&Value> = call["locations"].as_array().into_iter().flatten().map(|l| &l["path"]).filter(|p| p.is_string()).collect();
        let nova = json!({"raw": raw, "paths": paths});
        self.next += 1;
        let request = format!("acp-{}", self.next);
        self.asks.insert(request.clone(), (rpc, options));
        self.line(json!({"type": "control_request", "request_id": request, "request": {"subtype": "can_use_tool", "tool_name": name, "description": title, "input": input, "tool_use_id": id, "nova_acp": nova, "nova_auto": auto}}));
    }

    fn answer(&mut self, rpc: Value, options: &[Value], kinds: &[&str]) {
        let outcome = match kinds.iter().find_map(|k| options.iter().find(|o| o["kind"] == *k)) {
            Some(o) => json!({"outcome": "selected", "optionId": o["optionId"]}),
            None => json!({"outcome": "cancelled"}),
        };
        self.write(json!({"jsonrpc": "2.0", "id": rpc, "result": {"outcome": outcome}}));
    }

    fn agent(&mut self, v: &Value) {
        if self.p.id != "codex" {
            return self.heard(v);
        }
        for message in self.from_codex(v) {
            self.heard(&message);
        }
    }

    fn heard(&mut self, v: &Value) {
        match (v["method"].as_str(), v.get("id")) {
            (Some("session/update"), _) if self.ready || v["params"]["update"]["sessionUpdate"] == "available_commands_update" => self.update(&v["params"]["update"]),
            (Some("_kiro.dev/metadata"), None) => self.context(v["params"]["contextUsagePercentage"].as_f64()),
            (Some("session/request_permission"), Some(rpc)) => self.ask(rpc.clone(), &v["params"]),
            (Some(_), Some(rpc)) => self.write(json!({"jsonrpc": "2.0", "id": rpc, "error": {"code": -32601, "message": "Nova does not offer this"}})),
            (None, Some(rpc)) => {
                if let Some(kind) = rpc.as_u64().and_then(|n| self.waiting.remove(&n)) {
                    self.reply(kind, v);
                }
            }
            _ => {}
        }
    }

    fn nova(&mut self, v: &Value) {
        let r = if v["type"] == "control_request" { &v["request"] } else { &v["response"] };
        match (v["type"].as_str().unwrap_or_default(), r["subtype"].as_str().unwrap_or_default()) {
            ("user", _) => {
                self.queued.push(v["message"]["content"].clone());
                self.pump();
            }
            ("control_response", _) => {
                if let Some((rpc, options)) = self.asks.remove(r["request_id"].as_str().unwrap_or_default()) {
                    let kinds: &[&str] = if r["response"]["behavior"] == "allow" { &["allow_once", "allow_always"] } else { &["reject_once", "reject_always"] };
                    self.answer(rpc, &options, kinds);
                }
            }
            ("control_request", "interrupt") => {
                for (_, (rpc, options)) in std::mem::take(&mut self.asks) {
                    self.answer(rpc, &options, &[]);
                }
                if !self.busy && !std::mem::take(&mut self.queued).is_empty() {
                    self.line(json!({"type": "result", "subtype": "success", "is_error": false, "duration_ms": 0}));
                }
                if self.busy {
                    self.write(json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": self.sid}}));
                }
            }
            ("control_request", "set_model") => self.set_model(r["model"].as_str().unwrap_or_default()),
            ("control_request", "set_permission_mode") => self.set_mode(r["mode"].as_str().unwrap_or_default()),
            ("control_request", "get_usage") if self.ready => match self.p.id {
                "codex" => self.call("limits", "account/rateLimits/read", json!({"excludeResetCreditDetails": true})),
                "kiro" => {
                    self.next += 1;
                    self.waiting.insert(self.next, "limits");
                    if let (Some(back), Some(exe)) = (self.back.clone(), find(self.p.cmd)) {
                        let id = self.next;
                        std::thread::spawn(move || back.send(Msg::Agent(json!({"id": id, "result": kiro_usage(&exe)}))));
                    }
                }
                _ => {}
            },
            ("control_request", "initialize" | "get_usage" | "apply_flag_settings") => {}
            ("control_request", _) => {
                let error = format!("{} chats do not have this", self.p.name);
                self.line(json!({"type": "control_response", "response": {"subtype": "error", "request_id": v["request_id"], "error": error}}));
            }
            _ => {}
        }
    }
}

pub fn spawn(p: &'static Provider, id: &str, folder: &Path, (model, mode, thoughts): (&str, &str, bool), (modes, standards): (Modes, String), resume: Option<&str>, mcp: Value, early: Option<super::compact::Early>, login: Vec<(String, String)>, (tx, rx): (Sender<Msg>, Receiver<Msg>), emit: impl Fn(&str, Option<Value>) + Send + 'static) -> io::Result<Child> {
    let own = std::env::current_exe().ok().filter(|_| p.id == MAKER.id);
    let exe = own.or_else(|| find(p.cmd)).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{} is not installed", p.cmd)))?;
    let (home, nova) = (std::env::home_dir().unwrap_or_default(), crate::config::dir().unwrap_or_else(std::env::temp_dir));
    let (env, early) = super::compact::env_for(p.id, early, &home, &nova, &|k| login.iter().find(|v| v.0 == k).map(|v| v.1.clone()).or_else(|| std::env::var(k).ok()));
    let mut child = hidden(Command::new(exe).args(p.args).envs(env).envs(login).current_dir(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())).spawn()?;
    crate::platform::limited(&child);
    let (out, stdout) = (child.stdin.take().expect("piped stdin"), child.stdout.take().expect("piped stdout"));
    let from_agent = tx.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str(&line) {
                let _ = from_agent.send(Msg::Agent(v));
            }
        }
        let _ = from_agent.send(Msg::Eof);
    });
    let resume = resume.and_then(|from| SESSIONS.lock().unwrap().get_or_insert_default().get(from).cloned());
    let mut s = Session::new(p, id, out, emit, folder, model, mode, resume);
    (s.thoughts, s.back, s.mcp, s.picked, s.standards, s.early) = (thoughts, Some(tx.clone()), mcp, modes, standards, early);
    std::thread::spawn(move || {
        s.start();
        for msg in rx {
            match msg {
                Msg::Nova(v) => s.nova(&super::attach::expand(v)),
                Msg::Agent(v) => s.agent(&v),
                Msg::Eof => break,
            }
            if s.failed {
                break;
            }
        }
        (s.emit)(&s.id, None);
    });
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_what_each_cli_and_registry_prints() {
        let first = |out: &str| version_words(out).next().map(String::from);
        assert_eq!(first("codex-cli 0.172.0\n").as_deref(), Some("0.172.0"));
        assert_eq!(first("GitHub Copilot CLI 1.0.122.\nRun 'copilot update' to check for updates.").as_deref(), Some("1.0.122"));
        assert_eq!(first("grok 1.0.106 (f5c6f2a85b5a) [stable]").as_deref(), Some("1.0.106"));
        assert_eq!(first("no version here"), None);
        let p = |id: &str| PROVIDERS.iter().find(|p| p.id == id).unwrap();
        assert_eq!(newest_in(p("grok"), r#"{"currentVersion":"1.0.106","latestVersion":"1.0.112","updateAvailable":true}"#).as_deref(), Some("1.0.112"));
        assert_eq!(newest_in(p("kiro"), "Checking for updates...\nYou are on the current version (3.10.2)").as_deref(), Some("3.10.2"));
        assert_eq!(newest_in(p("codex"), r#"{"name":"@openai/codex","version":"0.177.4","dependencies":{"x":"9.9.9"}}"#).as_deref(), Some("0.177.4"));
        assert_eq!(newest_in(p("codex"), "<html>down</html>"), None);
        assert!(checks_itself(p("antigravity")) && !checks_itself(p("gemini")));
        assert!(update_line(p("gemini")).contains("npm install -g @google/gemini-cli@latest"), "a CLI with no update command is reinstalled from npm");
    }

    #[test]
    fn names_and_lists() {
        assert_eq!((pretty("claude-opus-5.5"), pretty("opencode/big-pickle"), pretty("gpt-5.6-sol")), ("Opus 5.5".into(), "Big Pickle".into(), "GPT 5.6 Sol".into()));
        assert_eq!(pretty("vendor/émile-über"), "Émile Über");
        assert_eq!(listed("opencode/big-pickle\nopencode/iceman-free\n"), ["opencode/big-pickle", "opencode/iceman-free"]);
        assert_eq!(listed(r#"{"models":[{"model_name":"auto","model_id":"auto"},{"model_id":"claude-opus-5.5"}]}"#), ["auto", "claude-opus-5.5"]);
        assert_eq!(listed("Available Gemini Models:\n\nauto (Auto)\n  Description: x\n\ngemini-2.5-pro (gemini-2.5-pro)\n"), ["auto", "gemini-2.5-pro"]);
        assert_eq!(listed("gemini-4-hydrogen-high\tGemini 4 Hydrogen (High)\ngemini-4-hydrogen-low\tGemini 4 Hydrogen (Low)\n"), ["gemini-4-hydrogen-high", "gemini-4-hydrogen-low"], "agy models");
        assert_eq!(listed("You are logged in with grok.com.\n\nDefault model: grok-4.7\n\nAvailable models:\n  * grok-4.7 (default)\n    grok-4.6\n"), ["grok-4.7", "grok-4.6"], "grok models");
        assert_eq!(provider("kiro:claude-opus-5.5").map(|(p, m)| (p.name, m)), Some(("Kiro", "claude-opus-5.5")));
        assert!(provider("claude-opus-5-5").is_none());
    }

    #[test]
    fn a_turn_reads_like_claude() {
        let lines = Mutex::new(Vec::new());
        let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
        let mut s = Session::new(provider("kiro:").unwrap().0, "chat", Vec::new(), emit, Path::new("C:/work"), "claude-opus-5.5", "manual", None);
        let sent = |s: &Session<_, Vec<u8>>| String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
        s.start();
        s.nova(&json!({"type": "user", "message": {"content": "hi"}}));
        s.agent(&json!({"id": 1, "result": {"protocolVersion": 1}}));
        assert_eq!(sent(&s).last().unwrap()["method"], "session/new", "the prompt waits for the session");
        assert_eq!(sent(&s).last().unwrap()["params"]["mcpServers"], json!([]), "no MCP servers unless Nova offers its tools");
        s.agent(&json!({"id": 2, "result": {"sessionId": "S", "models": {"availableModels": [{"modelId": "auto"}]}}}));
        let out = sent(&s);
        assert_eq!((out[2]["method"].as_str(), out[2]["params"]["modelId"].as_str()), (Some("session/set_model"), Some("claude-opus-5.5")));
        assert_eq!((out[3]["method"].as_str(), out[3]["params"]["prompt"][0]["text"].as_str()), (Some("session/prompt"), Some("hi")));
        let update = |u: Value| json!({"method": "session/update", "params": {"update": u}});
        s.agent(&update(json!({"sessionUpdate": "agent_thought_chunk", "content": {"text": "hm"}})));
        s.agent(&update(json!({"sessionUpdate": "tool_call", "toolCallId": "t", "kind": "execute", "title": "Print pong", "status": "pending", "rawInput": {"command": "echo pong"}})));
        s.agent(&json!({"id": 7, "method": "session/request_permission", "params": {"toolCall": {"toolCallId": "t", "title": "echo pong"}, "options": [{"optionId": "yes", "kind": "allow_once"}, {"optionId": "no", "kind": "reject_once"}]}}));
        let ask = lines.lock().unwrap().last().cloned().unwrap();
        assert_eq!((ask["request"]["tool_name"].as_str(), ask["request"]["input"]["command"].as_str()), (Some("Bash"), Some("echo pong")));
        s.nova(&json!({"type": "control_response", "response": {"request_id": ask["request_id"], "response": {"behavior": "allow"}}}));
        assert_eq!(sent(&s).last().unwrap()["result"]["outcome"]["optionId"], "yes");
        s.agent(&update(json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "completed", "content": [{"type": "content", "content": {"type": "text", "text": "pong"}}]})));
        s.agent(&update(json!({"sessionUpdate": "agent_message_chunk", "content": {"text": "done"}})));
        s.agent(&update(json!({"sessionUpdate": "usage_update", "used": 900, "size": 1000})));
        s.agent(&json!({"id": 4, "result": {"stopReason": "end_turn", "usage": {"outputTokens": 3}}}));
        let mut store = crate::agents::Store::default();
        for line in lines.lock().unwrap().iter() {
            store.apply_live("chat", line);
        }
        let a = store.get("chat").unwrap();
        assert_eq!((a.model.as_str(), a.status, a.context_tokens, a.context_window), ("kiro:claude-opus-5.5", crate::agents::Status::Waiting, 900, 1000));
        let said: Vec<(&str, bool)> = a.messages.iter().map(|m| (m.text.as_str(), m.thinking)).collect();
        assert_eq!(said, [("hm", true), ("done", false)]);
        assert_eq!(a.steps.iter().map(|s| (s.tool.as_str(), s.arg.as_str())).collect::<Vec<_>>(), [("Bash", "echo pong")]);
    }

    #[test]
    fn a_message_carries_the_shared_memory_as_its_own_block_after_the_users_words() {
        let dir = std::env::temp_dir().join(format!("nova-acp-memory-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        crate::context::add(&dir, "failed", "Port 80 is taken", "high", "m", 1).unwrap();
        for model in ["kiro:x", "codex:x"] {
            let (p, bare) = provider(model).unwrap();
            let lines = Mutex::new(Vec::new());
            let mut s = Session::new(p, "chat", Vec::new(), |_: &str, l: Option<Value>| lines.lock().unwrap().extend(l), Path::new("C:/work"), bare, "manual", None);
            s.mcp = json!([{"name": crate::calls::NAME, "env": [{"name": crate::context::ENV, "value": dir.display().to_string()}]}]);
            (s.ready, s.sid) = (true, "S".into());
            s.nova(&json!({"type": "user", "message": {"content": [{"type": "text", "text": "open the port"}]}}));
            let out: Vec<Value> = String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
            let sent = out.iter().find_map(|m| m["params"]["prompt"].as_array().or(m["params"]["input"].as_array())).unwrap();
            let said: Vec<&str> = sent.iter().filter_map(|b| b["text"].as_str()).collect();
            let at = said.iter().position(|t| *t == "open the port").unwrap();
            assert!(said[at + 1].contains("failed#1") && crate::context::typed(said[at + 1]).is_empty(), "{model}: {said:?}");
            assert!(!lines.lock().unwrap().iter().any(|l| l.to_string().contains("failed#1")), "the chat never shows it");
        }
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_chat_past_its_early_limit_is_compacted_once_before_the_next_message() {
        for (model, method) in [("opencode:x", "session/prompt"), ("copilot:x", "session/prompt"), ("kiro:x", "_kiro/session/compact")] {
            let lines = Mutex::new(Vec::new());
            let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
            let mut s = Session::new(provider(model).unwrap().0, "chat", Vec::new(), emit, Path::new("/work"), "", "manual", None);
            s.early = 40;
            let sent = |s: &Session<_, Vec<u8>>| String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
            let update = |u: Value| json!({"method": "session/update", "params": {"update": u}});
            s.start();
            s.agent(&json!({"id": 1, "result": {"agentCapabilities": {"_meta": {"kiro": {"extensionMethods": ["_kiro/session/compact"]}}}}}));
            s.agent(&json!({"id": 2, "result": {"sessionId": "S"}}));
            s.agent(&update(json!({"sessionUpdate": "available_commands_update", "availableCommands": [{"name": "compact"}]})));
            let turn = |s: &mut Session<_, Vec<u8>>, used: u64| {
                s.nova(&json!({"type": "user", "message": {"content": "hi"}}));
                s.agent(&update(json!({"sessionUpdate": "usage_update", "used": used, "size": 1000})));
                let id = sent(s).last().unwrap()["id"].clone();
                s.agent(&json!({"id": id, "result": {"stopReason": "end_turn"}}));
            };
            turn(&mut s, 399);
            assert_eq!(sent(&s).len(), 3, "{model}: under 40% nothing is sent");
            turn(&mut s, 400);
            let ask = sent(&s).last().cloned().unwrap();
            assert_eq!(ask["method"], method);
            assert!(model.starts_with("kiro") || ask["params"]["prompt"][0]["text"] == "/compact");
            s.nova(&json!({"type": "user", "message": {"content": "next"}}));
            s.agent(&update(json!({"sessionUpdate": "agent_message_chunk", "content": {"text": "Summary"}})));
            assert_eq!(sent(&s).last(), Some(&ask), "the next message waits");
            s.agent(&json!({"id": ask["id"], "result": {"success": true}}));
            assert_eq!(sent(&s).last().unwrap()["params"]["prompt"][0]["text"], "next");
            let id = sent(&s).last().unwrap()["id"].clone();
            s.agent(&json!({"id": id, "result": {"stopReason": "end_turn"}}));
            assert_eq!(sent(&s).last().unwrap()["id"], id, "{model}: still over, but not asked again until it has been under");
            turn(&mut s, 100);
            turn(&mut s, 900);
            assert_eq!(sent(&s).last().unwrap()["method"], method);
            let mut store = crate::agents::Store::default();
            for line in lines.lock().unwrap().iter() {
                store.apply_live("chat", line);
            }
            let said: Vec<String> = store.get("chat").unwrap().messages.iter().map(|m| m.text.clone()).collect();
            assert!(said.iter().any(|t| t.starts_with("Conversation compacted · auto")) && !said.iter().any(|t| t == "Summary"), "{said:?}");
        }
    }

    #[test]
    fn codex_is_told_when_to_compact_as_its_thread_starts() {
        let mut s = Session::new(provider("codex:x").unwrap().0, "chat", Vec::new(), |_: &str, _: Option<Value>| {}, Path::new("/work"), "", "manual", None);
        let config = |s: &mut Session<_, Vec<u8>>, method: &str| s.to_codex(json!({"id": 2, "method": method, "params": {"mcpServers": []}}))[1]["params"]["config"].clone();
        assert!(config(&mut s, "session/new").is_null());
        s.early = 40;
        for method in ["session/new", "session/load"] {
            assert_eq!(config(&mut s, method), json!({"model_post_turn_compact_threshold_percent": 40}));
        }
    }

    #[test]
    fn a_kiro_v3_turn_gives_its_context_share_and_its_sub_agent_a_strand_of_its_own() {
        let lines = Mutex::new(Vec::new());
        let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
        let mut s = Session::new(provider("kiro:").unwrap().0, "chat", Vec::new(), emit, Path::new("C:/work"), "claude-haiku-5.5", "manual", None);
        let heard = |s: &mut Session<_, Vec<u8>>, line: &str| s.agent(&serde_json::from_str(line).unwrap());
        let sub = r#""_meta":{"kiro":{"agentSubtaskId":"77ee","replay":true}}"#;
        s.start();
        s.nova(&json!({"type": "user", "message": {"content": "hi"}}));
        heard(&mut s, r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"sess_6d3e","configOptions":[{"type":"select","id":"mode","category":"mode","currentValue":"vibe","options":[{"value":"vibe"},{"value":"plan"}]},{"type":"select","id":"model","category":"model","currentValue":"auto","options":[{"value":"auto"},{"value":"claude-haiku-5.5"}]}]}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess_6d3e","update":{"sessionUpdate":"session_info_update","_meta":{"kiro":{"contextUsage":{"usagePercentage":0.7166},"kind":"context_usage","usagePercentage":0.7166}}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess_6d3e","update":{"sessionUpdate":"tool_call","toolCallId":"invoke_subagent_toolu_1-sub-agent-start","title":"Sub-agent: context-gatherer","kind":"other","status":"in_progress","rawInput":{"prompt":"Find the model flow"},"_meta":{"kiro":{"kind":"agent-subtask","agentSubtaskId":"77ee","replay":true}}}}}"#);
        heard(&mut s, &format!(r#"{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"sess_6d3e","update":{{"sessionUpdate":"tool_call","toolCallId":"toolu_2","title":"Grep Search","kind":"search","status":"in_progress","rawInput":{{"query":"set_model"}},{sub}}}}}}}"#));
        heard(&mut s, &format!(r#"{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"sess_6d3e","update":{{"sessionUpdate":"tool_call_update","toolCallId":"toolu_2","status":"completed","content":[{{"type":"content","content":{{"type":"text","text":"3 hits"}}}}],{sub}}}}}}}"#));
        heard(&mut s, &format!(r#"{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"sess_6d3e","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"Found it"}},{sub}}}}}}}"#));
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess_6d3e","update":{"sessionUpdate":"tool_call_update","toolCallId":"invoke_subagent_toolu_1-sub-agent-start","status":"completed","rawOutput":"Summary: found it","_meta":{"kiro":{"replay":true}}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess_6d3e","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi! What can I help you with today?"}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","id":4,"result":{"stopReason":"end_turn"}}"#);
        let mut store = crate::agents::Store::default();
        for line in lines.lock().unwrap().iter() {
            store.apply_live("chat", line);
        }
        let a = store.get("chat").unwrap();
        assert_eq!((a.status, a.context_tokens, a.context_window, (a.context_pct() * 1000.0).round()), (crate::agents::Status::Waiting, 7166, 1_000_000, 717.0), "Kiro gives only a share of the window");
        assert_eq!(a.messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["Hi! What can I help you with today?"]);
        let child = store.agents.iter().find(|c| c.parent.as_deref() == Some("chat")).unwrap();
        assert_eq!((child.title.as_str(), child.status), ("Sub-agent: context-gatherer", crate::agents::Status::Done));
        assert_eq!(child.steps.iter().map(|s| (s.tool.as_str(), s.arg.as_str())).collect::<Vec<_>>(), [("Grep", "Grep Search")]);
        assert_eq!(child.messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["Found it"]);
    }

    #[test]
    fn an_antigravity_turn_recorded_from_agy_acp_reads_like_claude() {
        let lines = Mutex::new(Vec::new());
        let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
        let mut s = Session::new(provider("antigravity:").unwrap().0, "chat", Vec::new(), emit, Path::new("C:/work"), "gemini-4-hydrogen-low", "manual", None);
        let sent = |s: &Session<_, Vec<u8>>| String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
        let heard = |s: &mut Session<_, Vec<u8>>, line: &str| s.agent(&serde_json::from_str(line).unwrap());
        s.start();
        s.nova(&json!({"type": "user", "message": {"content": "List the files in this folder"}}));
        heard(&mut s, r#"{"jsonrpc":"2.0","result":{"protocolVersion":1,"agentCapabilities":{"loadSession":true},"agentInfo":{"name":"Antigravity ACP Server","version":"1.5.27"},"authMethods":[{"id":"oauth-personal","name":"Log in with Google"}]},"id":1}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","result":{"sessionId":"fea4","models":{"availableModels":[{"modelId":"gemini-4-hydrogen-high","name":"Gemini 4 Hydrogen (High)"},{"modelId":"gemini-4-hydrogen-low","name":"Gemini 4 Hydrogen (Low)"}],"currentModelId":"gemini-4-hydrogen-high"},"modes":{"currentModeId":"default","availableModes":[{"id":"default","name":"Default"},{"id":"plan","name":"Plan"}]},"configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"gemini-4-hydrogen","options":[{"value":"gemini-4-hydrogen","name":"Gemini 4 Hydrogen"}]},{"id":"mode","name":"Mode","category":"mode","type":"select","currentValue":"default","options":[{"value":"default","name":"Default"},{"value":"plan","name":"Plan"}]}]},"id":2}"#);
        let out = sent(&s);
        assert_eq!((out[2]["method"].as_str(), out[2]["params"]["modelId"].as_str()), (Some("session/set_model"), Some("gemini-4-hydrogen-low")), "the effort variants live in the model list, not the model option");
        let models = lines.lock().unwrap().iter().find(|l| l["type"] == "nova_models").cloned().unwrap();
        assert_eq!(models["models"], json!(["antigravity:gemini-4-hydrogen-high", "antigravity:gemini-4-hydrogen-low"]));
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"fea4","update":{"sessionUpdate":"tool_call","toolCallId":"call_28","name":"run_command","args":{"CommandLine":"Get-ChildItem -Force","toolSummary":"List directory contents"},"status":"in_progress","kind":"execute","title":"Get-ChildItem -Force","rawInput":{"CommandLine":"Get-ChildItem -Force","toolSummary":"List directory contents"}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/request_permission","params":{"sessionId":"fea4","toolCall":{"sessionUpdate":"tool_call","toolCallId":"call_28","name":"run_command","status":"pending","kind":"execute","title":"Get-ChildItem -Force","rawInput":{"CommandLine":"Get-ChildItem -Force"}},"options":[{"optionId":"allow","name":"Allow","kind":"allow_once"},{"optionId":"deny","name":"Deny","kind":"reject_once"}]},"id":"1"}"#);
        let ask = lines.lock().unwrap().last().cloned().unwrap();
        assert_eq!((ask["request"]["tool_name"].as_str(), ask["request"]["input"]["command"].as_str()), (Some("Bash"), Some("Get-ChildItem -Force")));
        s.nova(&json!({"type": "control_response", "response": {"request_id": ask["request_id"], "response": {"behavior": "allow"}}}));
        assert_eq!(sent(&s).last().unwrap(), &json!({"jsonrpc": "2.0", "id": "1", "result": {"outcome": {"outcome": "selected", "optionId": "allow"}}}));
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"fea4","update":{"sessionUpdate":"tool_call_update","toolCallId":"call_28","status":"completed","kind":"execute","title":"Get-ChildItem -Force","rawOutput":{"output":"a.txt","exit_code":0},"content":[{"type":"content","content":{"type":"text","text":"Command exited with code 0.\n\na.txt"}}]}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"fea4","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"The files are "}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"fea4","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"a.txt"}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"fea4","update":{"sessionUpdate":"usage_update","used":16090,"size":1048576}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","result":{"stopReason":"end_turn","usage":{"inputTokens":18012,"outputTokens":219,"thoughtTokens":80,"totalTokens":31921}},"id":4}"#);
        s.nova(&json!({"type": "user", "message": {"content": "Count from 1 to 300"}}));
        s.nova(&json!({"type": "control_request", "request_id": "n", "request": {"subtype": "interrupt"}}));
        assert_eq!(sent(&s).last().unwrap(), &json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": "fea4"}}));
        let prompt = sent(&s).iter().rev().find(|m| m["method"] == "session/prompt").unwrap()["id"].clone();
        s.agent(&json!({"jsonrpc": "2.0", "result": {"stopReason": "cancelled"}, "id": prompt}));
        let mut store = crate::agents::Store::default();
        for line in lines.lock().unwrap().iter() {
            store.apply_live("chat", line);
        }
        let a = store.get("chat").unwrap();
        assert_eq!((a.model.as_str(), a.status, a.context_tokens, a.context_window), ("antigravity:gemini-4-hydrogen-low", crate::agents::Status::Waiting, 16090, 1048576));
        assert_eq!(a.messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["The files are a.txt"]);
        assert_eq!(a.steps.iter().map(|s| (s.tool.as_str(), s.arg.as_str())).collect::<Vec<_>>(), [("Bash", "Get-ChildItem -Force")]);
    }

    #[test]
    fn a_grok_turn_recorded_from_grok_agent_stdio_reads_like_claude() {
        let lines = Mutex::new(Vec::new());
        let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
        let mut s = Session::new(provider("grok:").unwrap().0, "chat", Vec::new(), emit, Path::new("C:/work"), "grok-4.7", "plan", None);
        let sent = |s: &Session<_, Vec<u8>>| String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
        let heard = |s: &mut Session<_, Vec<u8>>, line: &str| s.agent(&serde_json::from_str(line).unwrap());
        s.start();
        s.nova(&json!({"type": "user", "message": {"content": "List the files in this folder"}}));
        heard(&mut s, r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":true,"sessionCapabilities":{"list":{},"resume":{},"close":{}},"auth":{}},"authMethods":[{"id":"cached_token","name":"cached_token","description":"Cached token from ~/.grok/auth.json"},{"id":"grok.com","name":"Grok","description":"Sign in with Grok"}]}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"_x.ai/session/setup","params":{"method":"session/new","phase":"auth","sessionId":null}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"01a2","models":{"currentModelId":"grok-4.7","availableModels":[{"modelId":"grok-4.7","name":"Grok 4.7","_meta":{"totalContextTokens":256000}}]},"configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"grok-4.7","options":[{"value":"grok-4.7","name":"Grok 4.7"}]},{"id":"reasoning_effort","name":"Reasoning Effort","category":"thought_level","type":"select","currentValue":"high","options":[{"value":"high","name":"High"}]}]}}"#);
        let out = sent(&s);
        assert_eq!(out.iter().map(|m| m["method"].as_str().unwrap()).collect::<Vec<_>>(), ["initialize", "session/new", "session/set_config_option", "session/prompt"], "Grok offers no modes, so plan asks for nothing");
        assert_eq!((out[2]["params"]["configId"].as_str(), out[2]["params"]["value"].as_str()), (Some("model"), Some("grok-4.7")));
        assert_eq!(lines.lock().unwrap().iter().find(|l| l["type"] == "nova_models").unwrap()["models"], json!(["grok:grok-4.7"]));
        heard(&mut s, r#"{"jsonrpc":"2.0","id":"skills-reload","result":{"result":{"reloaded":1}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"01a2","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"The user wants the files"}},"_meta":{"totalTokens":1441}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"01a2","update":{"sessionUpdate":"tool_call","toolCallId":"call-ead-0","title":"list_dir","rawInput":{"target_directory":"C:\\work"},"_meta":{"x.ai/tool":{"name":"list_dir","kind":"list","read_only":true}}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"_x.ai/session_notification","params":{"sessionId":"01a2","update":{"sessionUpdate":"pending_interaction","tool_call_id":"call-ead-0","kind":"permission"}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"01a2","update":{"sessionUpdate":"tool_call_update","toolCallId":"call-ead-0","kind":"other","title":"List `C:\\work`","locations":[{"path":"C:\\work"}],"rawInput":{"variant":"ListDir","target_directory":"C:\\work"}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"01a2","update":{"sessionUpdate":"tool_call_update","toolCallId":"call-ead-0","status":"completed","rawOutput":{"type":"ListDir","Content":{"content":"- C:\\work/\n  - a.txt\n  - b.txt","absolute_root_path":"C:\\work"}}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"01a2","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"a.txt and b.txt"}}}}"#);
        heard(&mut s, r#"{"jsonrpc":"2.0","id":4,"result":{"stopReason":"end_turn","_meta":{"sessionId":"01a2","modelId":"grok-4.7","usage":{"inputTokens":57332,"outputTokens":105}}}}"#);
        assert_eq!(sent(&s).len(), 4, "Grok's own notifications and replies get no answer");
        let result = lines.lock().unwrap().iter().find(|l| l["message"]["content"][0]["type"] == "tool_result").cloned().unwrap();
        assert_eq!(result["message"]["content"][0]["content"], "- C:\\work/\n  - a.txt\n  - b.txt", "the output comes from rawOutput");
        let mut store = crate::agents::Store::default();
        for line in lines.lock().unwrap().iter() {
            store.apply_live("chat", line);
        }
        let a = store.get("chat").unwrap();
        assert_eq!((a.model.as_str(), a.status), ("grok:grok-4.7", crate::agents::Status::Waiting));
        assert_eq!(a.messages.iter().map(|m| (m.text.as_str(), m.thinking)).collect::<Vec<_>>(), [("The user wants the files", true), ("a.txt and b.txt", false)]);
        assert_eq!(a.steps.iter().map(|s| (s.tool.as_str(), s.arg.as_str())).collect::<Vec<_>>(), [("Tool", "List `C:\\work`")]);
    }

    #[test]
    fn codex_models_get_their_own_modes_and_the_rest_get_novas_instructions() {
        learn_modes(provider("codex:").unwrap().0, &json!({"models": [
            {"slug": "gpt-test-astra", "supported_reasoning_levels": [{"effort": "max"}, {"effort": "persistent"}], "service_tiers": [{"id": "priority", "name": "Fast"}]},
            {"slug": "gpt-test-luna", "supported_reasoning_levels": [{"effort": "max"}], "service_tiers": []}
        ]}));
        let (fast, persistent) = (Modes { fast: true, ..Modes::default() }, Modes { persistent: true, ..Modes::default() });
        for (model, modes, effort, tier, told) in [("gpt-test-astra", fast, None, Some("priority"), false), ("gpt-test-luna", fast, None, None, false), ("gpt-test-astra", persistent, Some("persistent"), None, false), ("gpt-test-luna", persistent, None, None, false), ("gpt-test-astra", Modes::default(), None, None, false)] {
            let mut s = Session::new(provider("codex:").unwrap().0, "chat", Vec::new(), |_: &str, _| {}, Path::new("C:/work"), model, "manual", None);
            s.picked = modes;
            let start = s.to_codex(json!({"id": 3, "method": "session/prompt", "params": {"prompt": [{"text": "go"}]}}));
            assert_eq!((start[0]["params"]["effort"].as_str(), start[0]["params"]["serviceTier"].as_str()), (effort, tier), "{model} with {modes:?}");
            let thread = s.to_codex(json!({"id": 2, "method": "session/new", "params": {"cwd": "/work"}}));
            assert_eq!(thread[1]["params"]["developerInstructions"].is_string(), told, "{model} with {modes:?}");
        }
    }

    #[test]
    fn other_providers_hear_the_mode_once_before_the_first_message() {
        let mut s = Session::new(provider("kiro:").unwrap().0, "chat", Vec::new(), |_: &str, _| {}, Path::new("C:/work"), "claude-opus-5.5", "manual", None);
        (s.picked, s.ready) = (Modes { eco: true, ..Modes::default() }, true);
        for text in ["one", "two"] {
            s.nova(&json!({"type": "user", "message": {"content": text}}));
            s.busy = false;
        }
        let out = String::from_utf8_lossy(&s.out).into_owned();
        let said: Vec<usize> = out.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter_map(|v| v["params"]["prompt"].as_array().map(Vec::len)).collect();
        assert_eq!(said, [2, 1]);
        s.picked = Modes::default();
        assert_eq!(s.told(), "");
        s.standards = "Build standards".into();
        assert_eq!(s.told(), "Build standards", "other providers hear the build standards too");
        s.standards.clear();
        s.mcp = json!([{"name": "nova", "env": [{"name": "NOVA_CALLS", "value": "1 t preview estimates"}]}]);
        assert_eq!(s.told(), crate::calls::TIME_LINE, "a chat with the time tool is told to use it");
    }

    #[test]
    fn images_go_as_blocks_only_to_agents_that_take_them() {
        let user = json!({"type": "user", "message": {"content": [{"type": "text", "text": "see C:\\a.png C:\\b.pdf"}, {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "iVBO"}}, {"type": "document", "source": {"type": "base64", "media_type": "application/pdf", "data": "JVBE"}}]}});
        let prompt = |id: &str, init: Value| {
            let mut s = Session::new(provider(id).unwrap().0, "chat", Vec::new(), |_: &str, _| {}, Path::new("C:/work"), "", "manual", None);
            s.start();
            s.nova(&user);
            s.agent(&json!({"id": 1, "result": init}));
            s.agent(&json!({"id": 2, "result": {"sessionId": "S", "thread": {"id": "S"}}}));
            String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).last().unwrap()
        };
        let text = json!({"type": "text", "text": "see C:\\a.png C:\\b.pdf"});
        assert_eq!(prompt("kiro:", json!({"agentCapabilities": {"promptCapabilities": {"image": true}}}))["params"]["prompt"], json!([text, {"type": "image", "mimeType": "image/png", "data": "iVBO"}]));
        assert_eq!(prompt("kiro:", json!({"agentCapabilities": {"promptCapabilities": {}}}))["params"]["prompt"], json!([text]), "without the capability only the paths go");
        assert_eq!(prompt("codex:", json!({"userAgent": "codex"}))["params"]["input"], json!([text, {"type": "image", "url": "data:image/png;base64,iVBO"}]));
    }

    #[test]
    fn a_codex_turn_reads_like_claude() {
        let lines = Mutex::new(Vec::new());
        let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
        let mut s = Session::new(provider("codex:").unwrap().0, "chat", Vec::new(), emit, Path::new("C:/work"), "gpt-6-luna", "manual", None);
        let sent = |s: &Session<_, Vec<u8>>| String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
        s.mcp = crate::calls::acp_servers(&["--mcp-config".into(), r#"{"mcpServers":{"nova":{"command":"nova.exe","args":["--mcp"],"env":{"NOVA_CALLS":"1 t"}}}}"#.into()]);
        s.start();
        s.nova(&json!({"type": "user", "message": {"content": "hi"}}));
        s.agent(&json!({"id": 1, "result": {"userAgent": "nova"}}));
        s.agent(&json!({"id": 2, "result": {"thread": {"id": "T"}}}));
        let out = sent(&s);
        assert_eq!(out.iter().map(|m| m["method"].as_str().unwrap()).collect::<Vec<_>>(), ["initialize", "initialized", "thread/start", "turn/start"]);
        assert_eq!((out[2]["params"]["approvalPolicy"].as_str(), out[3]["params"]["model"].as_str(), out[3]["params"]["threadId"].as_str()), (Some("untrusted"), Some("gpt-6-luna"), Some("T")));
        let nova = &out[2]["params"]["config"]["mcp_servers.nova"];
        assert_eq!((nova["command"].as_str(), nova["env"]["NOVA_CALLS"].as_str()), (Some("nova.exe"), Some("1 t")), "Nova's tools go in as one dotted key, so Codex's own servers stay");
        s.agent(&json!({"id": out[3]["id"], "result": {"turn": {"id": "U"}}}));
        let ask = json!({"itemId": "x", "command": "powershell -Command 'echo pong'", "commandActions": [{"command": "echo pong"}], "availableDecisions": ["accept", "cancel"]});
        s.agent(&json!({"id": 0, "method": "item/commandExecution/requestApproval", "params": ask}));
        let card = lines.lock().unwrap().last().cloned().unwrap();
        assert_eq!((card["request"]["tool_name"].as_str(), card["request"]["input"]["command"].as_str()), (Some("Bash"), Some("echo pong")));
        s.nova(&json!({"type": "control_response", "response": {"request_id": card["request_id"], "response": {"behavior": "deny"}}}));
        assert_eq!(sent(&s).last().unwrap()["result"]["decision"], "cancel", "with no decline offered, deny cancels");
        let meta = json!({"codex_approval_kind": "mcp_tool_call", "tool_name": "start_chat", "tool_params": {"prompt": "hi"}});
        s.agent(&json!({"id": 5, "method": "mcpServer/elicitation/request", "params": {"serverName": "nova", "mode": "form", "_meta": meta, "message": "Allow the nova MCP server to run tool \"start_chat\"?", "requestedSchema": {"type": "object", "properties": {}}}}));
        let card = lines.lock().unwrap().last().cloned().unwrap();
        assert_eq!((card["request"]["description"].as_str(), card["request"]["input"]["prompt"].as_str()), (Some("Allow the nova MCP server to run tool \"start_chat\"?"), Some("hi")));
        s.nova(&json!({"type": "control_response", "response": {"request_id": card["request_id"], "response": {"behavior": "allow"}}}));
        assert_eq!(sent(&s).last().unwrap(), &json!({"id": 5, "result": {"action": "accept", "content": {}}}), "an MCP tool call is approved the way Codex asks for it");
        s.agent(&json!({"method": "item/completed", "params": {"item": {"type": "commandExecution", "id": "x", "command": "echo pong", "status": "completed", "aggregatedOutput": "pong"}}}));
        s.agent(&json!({"method": "item/agentMessage/delta", "params": {"delta": "done"}}));
        s.agent(&json!({"method": "thread/tokenUsage/updated", "params": {"tokenUsage": {"last": {"inputTokens": 500}, "modelContextWindow": 2000}}}));
        s.nova(&json!({"type": "control_request", "request_id": "n", "request": {"subtype": "interrupt"}}));
        assert_eq!(sent(&s).last().unwrap()["params"]["turnId"], "U");
        s.agent(&json!({"method": "turn/completed", "params": {"turn": {"id": "U", "status": "completed", "error": null}}}));
        let mut store = crate::agents::Store::default();
        for line in lines.lock().unwrap().iter() {
            store.apply_live("chat", line);
        }
        let a = store.get("chat").unwrap();
        assert_eq!((a.model.as_str(), a.status, a.context_tokens, a.context_window), ("codex:gpt-6-luna", crate::agents::Status::Waiting, 500, 2000));
        assert_eq!(a.messages.back().map(|m| m.text.as_str()), Some("done"));
        assert_eq!(a.steps.iter().map(|s| (s.tool.as_str(), s.arg.as_str())).collect::<Vec<_>>(), [("Bash", "echo pong")]);
    }

    #[test]
    fn codex_plan_comes_from_the_id_token_claims() {
        let home = std::env::temp_dir().join(format!("nova-codex-plan-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        let put = |token: &str| std::fs::write(home.join(".codex/auth.json"), format!(r#"{{"tokens": {{"id_token": "{token}"}}}}"#)).unwrap();
        put("e30.eyJodHRwczovL2FwaS5vcGVuYWkuY29tL2F1dGgiOiB7ImNoYXRncHRfcGxhbl90eXBlIjogInBsdXMifX0.sig");
        let plus = codex_plan(&home.join(".codex"));
        put("e30.e30.sig");
        let none = codex_plan(&home.join(".codex"));
        _ = std::fs::remove_dir_all(&home);
        assert_eq!((plus.as_deref(), none), (Some("plus"), None));
    }

    #[test]
    fn signed_in_reads_each_providers_own_auth_file_and_stays_unmarked_when_unsure() {
        let home = std::env::temp_dir().join(format!("nova-signed-{}", std::process::id()));
        let put = |rel: &str, text: &str| {
            let path = home.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        put(".codex/auth.json", r#"{"auth_mode": "chatgpt", "OPENAI_API_KEY": null, "tokens": {"access_token": "x"}}"#);
        put(".grok/auth.json", "{}");
        put(".copilot/config.json", "// managed automatically\n{\n  \"firstLaunchAt\": \"2026-01-01\"\n}");
        put(".gemini/oauth_creds.json", "{}");
        let signed = |id: &str| signed_in(provider(&format!("{id}:")).unwrap().0, &home);
        let found: Vec<bool> = ["codex", "grok", "copilot", "gemini", "qwen", "opencode"].map(signed).to_vec();
        put(".copilot/config.json", "// managed automatically\n{\n  \"loggedInUsers\": [{\"host\": \"https://github.com\", \"login\": \"x\"}]\n}");
        let copilot = signed("copilot");
        _ = std::fs::remove_dir_all(&home);
        assert_eq!(found, [true, false, false, true, false, false]);
        assert!(copilot, "Copilot writes loggedInUsers");
    }

    #[test]
    fn only_a_subscription_login_is_free_to_switch_to() {
        let base = std::env::temp_dir().join(format!("nova-pays-{}", std::process::id()));
        let put = |rel: &str, text: &str| {
            let path = base.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let paid = |id: &str| pays(provider(&format!("{id}:")).unwrap().0, &base);
        put("auth.json", r#"{"auth_mode": "chatgpt", "OPENAI_API_KEY": null, "tokens": {"access_token": "x"}}"#);
        put(".gemini/settings.json", r#"{"security": {"auth": {"selectedType": "oauth-personal"}}}"#);
        put("settings.json", r#"{"security": {"auth": {"selectedType": "qwen-oauth"}}}"#);
        put("opencode/auth.json", r#"{"anthropic": {"type": "oauth"}}"#);
        let free = ["codex", "gemini", "qwen", "opencode"].map(paid);
        put("auth.json", r#"{"auth_mode": "apikey", "OPENAI_API_KEY": "x", "tokens": null}"#);
        put(".gemini/settings.json", r#"{"security": {"auth": {"selectedType": "vertex-ai"}}}"#);
        put("settings.json", r#"{"security": {"auth": {"selectedType": "openai"}}}"#);
        put("opencode/auth.json", r#"{"anthropic": {"type": "oauth"}, "openai": {"type": "api"}}"#);
        let costs = ["codex", "gemini", "qwen", "opencode"].map(paid);
        _ = std::fs::remove_dir_all(&base);
        assert_eq!((free, costs), ([false; 4], [true; 4]));
    }

    #[test]
    fn a_used_up_login_stops_the_chat_on_a_limit_until_it_works_again() {
        let lines = Mutex::new(Vec::new());
        let mut s = Session::new(provider("codex:").unwrap().0, "a", Vec::new(), |_: &str, l: Option<Value>| lines.lock().unwrap().extend(l), Path::new("/work"), "gpt-6", "manual", None);
        (s.ready, s.sid) = (true, "t".into());
        let far = crate::context::now() + 9000;
        s.nova(&json!({"type": "user", "message": {"content": "hi"}}));
        s.agent(&json!({"method": "account/rateLimits/updated", "params": {"rateLimits": {"primary": {"usedPercent": 100, "windowDurationMins": 300, "resetsAt": far}, "secondary": null}}}));
        s.agent(&json!({"method": "turn/completed", "params": {"turn": {"error": {"message": "Stopped", "codexErrorInfo": "usageLimitExceeded"}}}}));
        s.nova(&json!({"type": "user", "message": {"content": "again"}}));
        s.agent(&json!({"method": "turn/completed", "params": {"turn": {"status": "completed"}}}));
        let said: Vec<(Value, Value)> = lines.lock().unwrap().iter().filter(|l| l["type"] == "rate_limit_event").map(|l| (l["rate_limit_info"]["status"].clone(), l["rate_limit_info"]["resetsAt"].clone())).collect();
        assert_eq!(said, [(json!("rejected"), json!(far)), (json!("allowed"), Value::Null)]);
        let error = |m: &str| out_of_usage(&json!({"message": m}));
        assert!(error("You have exhausted your daily quota on this model.") && error("Qwen OAuth quota exceeded: x") && !error("Disk quota exceeded") && !error("Rate limit: slow down"));
        assert_eq!(back_at(&Vec::new(), 100), 3700, "an unknown reset is tried again in an hour");
    }

    #[test]
    fn auto_mode_uses_the_providers_own_auto_or_allows_each_tool_call_once() {
        let ask = json!({"id": 9, "method": "session/request_permission", "params": {"toolCall": {"toolCallId": "t", "title": "echo pong"}, "options": [{"optionId": "always", "kind": "allow_always"}, {"optionId": "yes", "kind": "allow_once"}, {"optionId": "no", "kind": "reject_once"}]}});
        let agy = json!({"sessionId": "S", "modes": {"availableModes": [{"id": "default"}, {"id": "accept-edits"}, {"id": "auto"}, {"id": "plan"}]}, "configOptions": [{"id": "mode", "category": "mode", "options": [{"value": "default"}, {"value": "auto"}]}]});
        let copilot = json!({"sessionId": "S", "configOptions": [{"id": "mode", "category": "mode", "options": [{"value": "agent"}, {"value": "plan"}]}, {"id": "allow_all", "category": "permissions", "currentValue": "off", "options": [{"value": "off"}, {"value": "auto"}, {"value": "on"}]}]});
        for (id, mode, session, carded, set) in [
            ("kiro:", "auto", json!({"sessionId": "S"}), false, vec![]),
            ("kiro:", "manual", json!({"sessionId": "S"}), true, vec![]),
            ("antigravity:", "auto", agy, true, vec![("mode", "auto")]),
            ("copilot:", "auto", copilot.clone(), true, vec![("allow_all", "auto"), ("mode", "agent")]),
            ("copilot:", "acceptEdits", copilot, true, vec![]),
        ] {
            let lines = Mutex::new(Vec::new());
            let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
            let mut s = Session::new(provider(id).unwrap().0, "chat", Vec::new(), emit, Path::new("C:/work"), "", mode, None);
            let sent = |s: &Session<_, Vec<u8>>| String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
            s.start();
            s.agent(&json!({"id": 1, "result": {}}));
            s.agent(&json!({"id": 2, "result": session}));
            let options: Vec<(String, String)> = sent(&s).iter().filter(|m| m["method"] == "session/set_config_option").map(|m| (text(&m["params"]["configId"]), text(&m["params"]["value"]))).collect();
            assert_eq!(options, set.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>(), "{id} {mode}");
            s.agent(&ask);
            let card = lines.lock().unwrap().iter().find(|l| l["type"] == "control_request").cloned().unwrap();
            assert_eq!(card["request"]["nova_auto"] != true, carded, "{id} {mode} shows the card, or lets Nova's rules answer at once");
            if !carded {
                s.nova(&json!({"type": "control_response", "response": {"request_id": card["request_id"], "response": {"behavior": "allow", "updatedInput": {}}}}));
                assert_eq!(sent(&s).last().unwrap()["result"]["outcome"]["optionId"], "yes", "allowed once, not always");
            }
        }
        let lines = Mutex::new(Vec::new());
        let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
        let mut s = Session::new(provider("codex:").unwrap().0, "chat", Vec::new(), emit, Path::new("C:/work"), "", "auto", None);
        s.start();
        s.agent(&json!({"id": 1, "result": {}}));
        s.agent(&json!({"id": 2, "result": {"thread": {"id": "T"}}}));
        s.agent(&json!({"id": 0, "method": "item/commandExecution/requestApproval", "params": {"itemId": "x", "command": "echo pong", "availableDecisions": ["accept", "acceptForSession", "cancel"]}}));
        let card = lines.lock().unwrap().last().cloned().unwrap();
        assert_eq!((card["request"]["nova_auto"].as_bool(), card["request"]["nova_acp"]["raw"]["nova_command"].as_str()), (Some(true), Some("echo pong")));
        let (request, response) = crate::ruling(&card, &crate::rules::Screen::Pass);
        s.nova(&json!({"type": "control_response", "response": {"subtype": "success", "request_id": request, "response": response}}));
        let out = String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).last().unwrap();
        assert_eq!(out, json!({"id": 0, "result": {"decision": "accept"}}), "Codex in Auto accepts the command once, answered the way Nova's rules answer it");
    }

    #[test]
    fn asking_for_usage_reads_codex_rate_limits_and_kiro_usage_and_hands_back_windows() {
        for (id, method, answer) in [
            ("codex:", "account/rateLimits/read", json!({"rateLimits": {"primary": {"usedPercent": 40, "windowDurationMins": 300, "resetsAt": 9}, "secondary": null}})),
            ("kiro:", "session/new", json!({"success": true, "data": {"billingCycleReset": "2027-01-01", "usageBreakdowns": [{"displayName": "Credits", "used": 400.0, "limit": 1000.0, "hasLimit": true}]}})),
        ] {
            let lines = Mutex::new(Vec::new());
            let emit = |_: &str, line: Option<Value>| lines.lock().unwrap().extend(line);
            let mut s = Session::new(provider(id).unwrap().0, "chat", Vec::new(), emit, Path::new("C:/work"), "", "auto", None);
            let sent = |s: &Session<_, Vec<u8>>| String::from_utf8_lossy(&s.out).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
            let usage = json!({"type": "control_request", "request_id": "u", "request": {"subtype": "get_usage"}});
            s.start();
            s.nova(&usage);
            assert_eq!(sent(&s).len(), 1, "{id} not asked before the session is ready");
            s.agent(&json!({"id": 1, "result": {}}));
            s.agent(&json!({"id": 2, "result": {"sessionId": "S", "thread": {"id": "S"}}}));
            s.nova(&usage);
            let ask = sent(&s).last().cloned().unwrap();
            assert_eq!(ask["method"], method);
            let rpc = if id == "kiro:" { json!(s.next) } else { ask["id"].clone() };
            s.agent(&json!({"id": rpc, "result": answer}));
            let said = lines.lock().unwrap().last().cloned().unwrap();
            assert_eq!((said["type"].as_str(), said["provider"].as_str(), said["windows"][0]["used"].as_f64()), (Some("nova_limits"), Some(&id[..id.len() - 1]), Some(0.4)));
        }
    }
}
