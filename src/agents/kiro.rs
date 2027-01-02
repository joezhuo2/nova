use crate::util::text;
use super::{AgentEvent, Message, Step, Store};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const SESSION_VAR: &str = "CLAUDE_CODE_SESSION_ID=";
const USAGE_EVERY: Duration = Duration::from_secs(60);
const FRESH: Duration = Duration::from_secs(300);

struct Worker {
    pid: u32,
    parent: String,
    legacy: bool,
    dir: Option<PathBuf>,
    offset: u64,
    tools: HashSet<String>,
    model: String,
    started: bool,
    ended: bool,
}

pub struct Workers {
    home: PathBuf,
    seen: HashSet<String>,
    live: HashMap<String, Worker>,
    usage_due: bool,
    asked: Option<Instant>,
    usage: Option<Receiver<Option<super::limits::Limits>>>,
}

#[cfg(all(windows, target_pointer_width = "64"))]
fn environment(pid: u32) -> Vec<String> {
    use std::ffi::c_void;
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn ReadProcessMemory(process: *mut c_void, at: *const c_void, into: *mut c_void, len: usize, read: *mut usize) -> i32;
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(process: *mut c_void, class: u32, info: *mut c_void, len: u32, written: *mut u32) -> i32;
    }
    const QUERY_AND_READ: u32 = 0x0400 | 0x0010;
    let process = unsafe { OpenProcess(QUERY_AND_READ, 0, pid) };
    if process.is_null() {
        return Vec::new();
    }
    let read = |at: usize, into: &mut [u8]| unsafe { ReadProcessMemory(process, at as *const c_void, into.as_mut_ptr().cast(), into.len(), std::ptr::null_mut()) != 0 };
    let word = |at: usize| {
        let mut b = [0u8; 8];
        read(at, &mut b).then(|| usize::from_le_bytes(b))
    };
    let mut basic = [0usize; 6];
    let peb = (unsafe { NtQueryInformationProcess(process, 0, basic.as_mut_ptr().cast(), 48, std::ptr::null_mut()) } == 0).then_some(basic[1]);
    let block = peb.and_then(|peb| word(peb + 0x20)).and_then(|params| Some((word(params + 0x80)?, word(params + 0x3F0)?)));
    let mut bytes = Vec::new();
    if let Some((at, size)) = block.filter(|b| b.0 != 0) {
        bytes.resize(size.min(1 << 20) & !1, 0);
        if !read(at, &mut bytes) {
            bytes.clear();
        }
    }
    unsafe { CloseHandle(process) };
    let wide: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    wide.split(|c| *c == 0).filter(|v| !v.is_empty()).map(String::from_utf16_lossy).collect()
}

#[cfg(target_os = "linux")]
fn environment(pid: u32) -> Vec<String> {
    let bytes = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    bytes.split(|b| *b == 0).filter(|v| !v.is_empty()).map(|v| String::from_utf8_lossy(v).into_owned()).collect()
}

#[cfg(target_os = "macos")]
fn environment(pid: u32) -> Vec<String> {
    let out = std::process::Command::new("ps").args(["-E", "-ww", "-o", "command=", "-p", &pid.to_string()]).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().map(String::from).collect()).unwrap_or_default()
}

#[cfg(not(any(all(windows, target_pointer_width = "64"), target_os = "linux", target_os = "macos")))]
fn environment(_pid: u32) -> Vec<String> {
    Vec::new()
}

fn claude_session(pid: u32) -> Option<String> {
    environment(pid).into_iter().find_map(|v| v.strip_prefix(SESSION_VAR).filter(|id| !id.is_empty()).map(String::from))
}

fn alive(pid: u32) -> bool {
    !environment(pid).is_empty()
}

fn tool(name: &str) -> &str {
    match name {
        "execute_pwsh" | "execute_bash" | "execute_cmd" | "shell" | "control_pwsh_process" | "control_bash_process" => "Bash",
        "read_file" | "read_files" | "read_code" | "fs_read" | "read" => "Read",
        "str_replace" | "write" => "Edit",
        "fs_write" | "fs_append" => "Write",
        "grep_search" | "grep" => "Grep",
        "file_search" | "list_directory" | "glob" => "Glob",
        "web_fetch" => "WebFetch",
        "remote_web_search" => "WebSearch",
        "delete_file" => "Delete",
        other => other,
    }
}

fn steps(name: &str, args: &Value) -> Vec<AgentEvent> {
    let keys: &[&str] = if tool(name) == "Bash" { &["command"] } else { &["path", "file_path", "targetFile", "query", "pattern", "url"] };
    let path = keys.iter().find_map(|k| args[*k].as_str()).or(args["files"][0]["path"].as_str()).or(args["operations"][0]["path"].as_str()).unwrap_or_default();
    let whole = if path.chars().count() > 200 { path.chars().take(super::parse::WHOLE).collect() } else { String::new() };
    let mut out = vec![AgentEvent::Step(Step { tool: tool(name).into(), arg: path.chars().take(200).collect(), whole, ..Default::default() })];
    let (old, new) = match (args["oldStr"].as_str(), name) {
        (Some(old), _) => (old.to_string(), text(&args["newStr"])),
        (None, "fs_write" | "fs_append") => (String::new(), text(&args["text"])),
        _ => return out,
    };
    let hunks = super::diff::hunks(&old, &new);
    let count = |c: char| hunks.iter().flat_map(|h| &h.lines).filter(|l| l.starts_with(c)).count() as u32;
    out.push(AgentEvent::File { path: path.into(), added: count('+'), removed: count('-'), hunks });
    out
}

fn read_legacy(line: &Value) -> Vec<AgentEvent> {
    let parts = line["data"]["content"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut out = Vec::new();
    for c in parts {
        let (kind, data) = (c["kind"].as_str().unwrap_or_default(), &c["data"]);
        match (line["kind"].as_str().unwrap_or_default(), kind) {
            ("Prompt", "text") => {
                let (whole, said) = (text(data), text(data));
                let said = crate::context::typed(&said).trim_start_matches('\u{feff}').trim();
                if !said.is_empty() || whole.trim().is_empty() {
                    out.push(AgentEvent::Text(Message { user: true, text: said.into(), ..Default::default() }));
                }
            }
            ("AssistantMessage", "text") if !text(data).trim().is_empty() => out.push(AgentEvent::Text(Message { text: text(data).trim().into(), ..Default::default() })),
            ("AssistantMessage", "thinking") if !text(&data["text"]).trim().is_empty() => out.push(AgentEvent::Text(Message { text: text(&data["text"]).trim().into(), thinking: true, ..Default::default() })),
            ("AssistantMessage", "toolUse") => out.extend(steps(data["name"].as_str().unwrap_or_default(), &data["input"])),
            _ => {}
        }
    }
    out
}

fn read(line: &Value, w: &mut Worker) -> Vec<AgentEvent> {
    if w.legacy {
        return read_legacy(line);
    }
    let p = &line["payload"];
    let mut out = Vec::new();
    match p["type"].as_str().unwrap_or_default() {
        "user" => out.push(AgentEvent::Text(Message { user: true, text: crate::context::typed(&text(&p["content"])).trim_start_matches('\u{feff}').trim().into(), ..Default::default() })),
        "assistant" => {
            let said = text(&p["content"]);
            if !said.trim().is_empty() {
                out.push(AgentEvent::Text(Message { text: said.trim().into(), thinking: p["operationType"] == "Reasoning", ..Default::default() }));
            }
        }
        "tool_call" if w.tools.insert(text(&p["toolCallId"])) => out.extend(steps(&text(&p["toolName"]), &p["args"])),
        "session_metadata" if p["key"] == "contextUsage" => {
            if let Some(pct) = p["value"]["usagePercentage"].as_f64().filter(|p| p.is_finite() && *p >= 0.0) {
                let window = super::acp::window(&w.model);
                out.push(AgentEvent::Message { id: String::new(), context: (pct / 100.0 * window as f64).round() as u64, output: 0 });
            }
        }
        "turn_end" => {
            w.ended = true;
            out.push(AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: p["stopReason"] != "end_turn" });
        }
        _ => {}
    }
    out
}

impl Workers {
    pub fn new(home: PathBuf) -> Self {
        Workers { home, seen: HashSet::new(), live: HashMap::new(), usage_due: false, asked: None, usage: None }
    }

    pub fn poll(&mut self, store: &mut Store, kiro_on: bool) {
        let _step = crate::stall::step("Kiro chats");
        self.find();
        let ids: Vec<String> = self.live.keys().cloned().collect();
        for id in ids {
            let Some(w) = self.live.get_mut(&id) else { continue };
            let Some(parent) = store.get(&w.parent) else {
                if !alive(w.pid) {
                    self.live.remove(&id);
                }
                continue;
            };
            if w.dir.is_none() {
                let sessions = self.home.join("sessions");
                w.dir = match w.legacy {
                    true => Some(sessions.join("cli")),
                    false => fs::read_dir(&sessions).into_iter().flatten().flatten().map(|d| d.path().join(&id)).find(|d| d.join("session.json").is_file()),
                };
            }
            let Some(dir) = w.dir.clone() else { continue };
            let (info_file, log) = if w.legacy { (dir.join(format!("{id}.json")), dir.join(format!("{id}.jsonl"))) } else { (dir.join("session.json"), dir.join("messages.jsonl")) };
            let info: Value = fs::read_to_string(info_file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let rts = &info["session_state"]["rts_model_state"];
            if let Some(m) = info["modelId"].as_str().or(rts["model_info"]["model_id"].as_str()) {
                w.model = format!("kiro:{m}");
            }
            let title = info["title"].as_str().map(|t| super::named(t.trim_start_matches('\u{feff}').lines().next().unwrap_or_default())).filter(|t| !t.is_empty());
            if !w.started {
                w.started = true;
                let folder = info["workspacePaths"][0].as_str().or(info["cwd"].as_str()).map(PathBuf::from).unwrap_or_else(|| parent.folder.clone());
                store.apply(&w.parent, AgentEvent::Subagent { id: id.clone(), title: String::new(), model: Some(w.model.clone()) });
                store.apply(&id, AgentEvent::Kind("Kiro".into()));
                if let Some(a) = store.agents.iter_mut().find(|a| a.id == id) {
                    a.folder = folder;
                }
            }
            store.apply(&id, AgentEvent::Title(title.unwrap_or_else(|| "Kiro".into())));
            let window = rts["model_info"]["context_window_tokens"].as_u64().unwrap_or_else(|| super::acp::window(&w.model));
            if let Some(a) = store.agents.iter_mut().find(|a| a.id == id) {
                (a.model, a.context_window) = (w.model.clone(), window);
            }
            for e in tail(&log, w) {
                store.apply(&id, e);
            }
            if let Some(pct) = rts["context_usage_percentage"].as_f64() {
                store.apply(&id, AgentEvent::Message { id: String::new(), context: (pct / 100.0 * window as f64).round() as u64, output: 0 });
            }
            if !w.ended && !alive(w.pid) {
                w.ended = true;
                let turns = info["session_state"]["conversation_metadata"]["user_turn_metadatas"].as_array().and_then(|t| t.last().cloned());
                store.apply(&id, match turns.as_ref().and_then(|t| t["end_reason"].as_str()) {
                    Some(why) => AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: why != "UserTurnEnd" },
                    None => AgentEvent::Exited,
                });
            }
            if w.ended {
                self.usage_due = true;
                self.live.remove(&id);
            }
        }
        self.ask_usage(store, kiro_on);
    }

    fn find(&mut self) {
        let (leases, locks) = (fs::read_dir(self.home.join("session-leases")), fs::read_dir(self.home.join("sessions").join("cli")));
        for entry in leases.into_iter().flatten().chain(locks.into_iter().flatten()).flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let (legacy, id) = match (name.strip_suffix(".lease"), name.strip_suffix(".lock")) {
                (Some(id), _) => (false, id),
                (_, Some(id)) => (true, id),
                _ => continue,
            };
            if !self.seen.insert(id.to_string()) {
                continue;
            }
            let fresh = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < FRESH));
            if !(fresh(entry.path()) || (legacy && fresh(entry.path().with_extension("json")))) {
                continue;
            }
            let lease: Value = fs::read_to_string(entry.path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            if lease["clientName"] == "Nova" {
                continue;
            }
            let Some(pid) = lease["pid"].as_u64().map(|p| p as u32) else { continue };
            if let Some(parent) = claude_session(pid) {
                self.live.insert(id.to_string(), Worker { pid, parent, legacy, dir: None, offset: 0, tools: HashSet::new(), model: "kiro:".into(), started: false, ended: false });
            }
        }
    }

    fn ask_usage(&mut self, store: &mut Store, kiro_on: bool) {
        if let Some(found) = self.usage.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.usage = None;
            if let Some(l) = found {
                store.limits.insert("kiro".into(), l);
            }
        }
        if !(kiro_on && self.usage_due) || self.usage.is_some() || self.asked.is_some_and(|t| t.elapsed() < USAGE_EVERY) {
            return;
        }
        let Some(exe) = super::acp::find("kiro-cli") else { return };
        let (tx, rx) = channel();
        std::thread::spawn(move || _ = tx.send(super::acp::kiro_usage(&exe).and_then(|r| super::limits::read("kiro", &r))));
        (self.usage, self.asked, self.usage_due) = (Some(rx), Some(Instant::now()), false);
    }
}

/// Kiro sessions saved on disk, as (id, title, folder, model, folder of the session), for importing.
pub fn saved(home: &Path) -> Vec<(String, String, PathBuf, String, PathBuf)> {
    let dirs = fs::read_dir(home.join("sessions")).into_iter().flatten().flatten().flat_map(|d| fs::read_dir(d.path()).into_iter().flatten().flatten());
    let read = |dir: PathBuf| {
        let info: Value = serde_json::from_str(&fs::read_to_string(dir.join("session.json")).ok()?).ok()?;
        let title = super::named(info["title"].as_str().unwrap_or_default().trim_start_matches('\u{feff}').lines().next().unwrap_or_default());
        let folder = info["workspacePaths"][0].as_str().or(info["cwd"].as_str())?.into();
        Some((info["id"].as_str()?.to_string(), title, folder, format!("kiro:{}", info["modelId"].as_str().unwrap_or_default()), dir))
    };
    dirs.filter_map(|d| read(d.path())).collect()
}

/// What a saved Kiro session said, read from its `messages.jsonl`.
pub fn replay(dir: &Path, model: &str) -> Vec<AgentEvent> {
    let mut w = Worker { pid: 0, parent: String::new(), legacy: false, dir: None, offset: 0, tools: HashSet::new(), model: model.into(), started: true, ended: false };
    tail(&dir.join("messages.jsonl"), &mut w)
}

fn tail(path: &Path, w: &mut Worker) -> Vec<AgentEvent> {
    let mut out = Vec::new();
    let Ok(mut file) = fs::File::open(path) else { return out };
    if fs::metadata(path).map_or(true, |m| m.len() <= w.offset) || file.seek(SeekFrom::Start(w.offset)).is_err() {
        return out;
    }
    let (mut lines, mut line) = (BufReader::new(file), Vec::new());
    while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
        w.offset += line.len() as u64;
        if let Ok(v) = serde_json::from_slice::<Value>(&line) {
            let when = v["timestamp"].as_str().and_then(super::parse::instant).unwrap_or(0);
            out.extend(read(&v, w).into_iter().map(|e| match e {
                AgentEvent::Text(m) => AgentEvent::Text(Message { at: when, ..m }),
                e => e,
            }));
        }
        line.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{Source, Status};
    use serde_json::json;

    #[test]
    fn a_kiro_run_from_a_claude_chat_becomes_its_subagent_with_steps_edits_and_context() {
        let home = std::env::temp_dir().join(format!("nova-kiro-{}", std::process::id()));
        let id = "sess_1";
        let dir = home.join("sessions").join("abc").join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(home.join("session-leases")).unwrap();
        fs::write(dir.join("session.json"), json!({"id": id, "title": "Fix the parser", "modelId": "claude-sonnet-5.5", "workspacePaths": ["C:\\work\\wt"]}).to_string()).unwrap();
        let lines = [
            json!({"payload": {"type": "user", "content": "\u{feff}Fix it"}}),
            json!({"payload": {"type": "tool_call", "toolCallId": "t1", "toolName": "execute_pwsh", "args": {"command": "cargo test"}, "status": "pending"}}),
            json!({"payload": {"type": "tool_call", "toolCallId": "t1", "toolName": "execute_pwsh", "args": {"command": "cargo test"}, "status": "approved"}}),
            json!({"payload": {"type": "tool_call", "toolCallId": "t2", "toolName": "str_replace", "args": {"path": "src/a.rs", "oldStr": "a\n", "newStr": "b\nc\n"}}}),
            json!({"payload": {"type": "session_metadata", "key": "contextUsage", "value": {"usagePercentage": 2.5}}}),
            json!({"payload": {"type": "assistant", "content": "Done.", "operationType": "Say"}}),
        ];
        let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
        fs::write(dir.join("messages.jsonl"), &body).unwrap();
        let mut store = Store::default();
        store.apply("chat", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        let mut workers = Workers::new(home.clone());
        workers.live.insert(id.into(), Worker { pid: std::process::id(), parent: "chat".into(), legacy: false, dir: None, offset: 0, tools: HashSet::new(), model: "kiro:".into(), started: false, ended: false });
        workers.poll(&mut store, false);
        let k = store.get(id).unwrap();
        assert_eq!((k.parent.as_deref(), k.title.as_str(), k.model.as_str(), k.kind.as_str(), k.status), (Some("chat"), "Fix the parser", "kiro:claude-sonnet-5.5", "Kiro", Status::Working));
        assert_eq!((k.folder.clone(), k.steps.iter().map(|s| (s.tool.as_str(), s.arg.as_str())).collect::<Vec<_>>()), (PathBuf::from("C:\\work\\wt"), vec![("Bash", "cargo test"), ("Edit", "src/a.rs")]));
        assert_eq!((k.files["src/a.rs"].added, k.files["src/a.rs"].removed, k.context_tokens), (2, 1, 25_000));
        assert_eq!(k.messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["Fix it", "Done."]);
        fs::write(dir.join("messages.jsonl"), format!("{body}{}\n", json!({"payload": {"type": "turn_end", "stopReason": "end_turn"}}))).unwrap();
        workers.poll(&mut store, false);
        assert_eq!((store.get(id).unwrap().status, store.get(id).unwrap().steps.len(), workers.live.len(), workers.usage_due), (Status::Done, 2, 0, true), "its turn's end finishes it, and nothing replays");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_run_on_kiros_older_session_files_is_followed_too_and_its_recorded_turn_ends_it() {
        let home = std::env::temp_dir().join(format!("nova-kiro-cli-{}", std::process::id()));
        let cli = home.join("sessions").join("cli");
        fs::create_dir_all(&cli).unwrap();
        let id = "d4b9";
        let info = |turns: Value| json!({"session_id": id, "cwd": "C:\\probe", "title": "\u{feff}Read a.txt\nand more", "session_state": {"rts_model_state": {"model_info": {"model_id": "claude-haiku-5.5", "context_window_tokens": 1_000_000}, "context_usage_percentage": 1.5}, "conversation_metadata": {"user_turn_metadatas": turns}}}).to_string();
        fs::write(cli.join(format!("{id}.json")), info(json!([]))).unwrap();
        let lines = [
            json!({"kind": "Prompt", "data": {"content": [{"kind": "text", "data": "\u{feff}Read a.txt"}]}}),
            json!({"kind": "AssistantMessage", "data": {"content": [{"kind": "thinking", "data": {"text": "Reading it"}}, {"kind": "toolUse", "data": {"toolUseId": "t1", "name": "read", "input": {"operations": [{"mode": "Line", "path": "a.txt"}]}}}, {"kind": "toolUse", "data": {"toolUseId": "t2", "name": "write", "input": {"command": "strReplace", "path": "b.txt", "oldStr": "x\n", "newStr": "y\n"}}}]}}),
            json!({"kind": "AssistantMessage", "data": {"content": [{"kind": "text", "data": "hello"}]}}),
        ];
        fs::write(cli.join(format!("{id}.jsonl")), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        let mut store = Store::default();
        store.apply("chat", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        let mut workers = Workers::new(home.clone());
        workers.live.insert(id.into(), Worker { pid: std::process::id(), parent: "chat".into(), legacy: true, dir: None, offset: 0, tools: HashSet::new(), model: "kiro:".into(), started: false, ended: false });
        workers.poll(&mut store, false);
        let k = store.get(id).unwrap();
        assert_eq!((k.title.as_str(), k.model.as_str(), k.folder.clone(), k.context_tokens, k.context_pct(), k.status), ("Read a.txt", "kiro:claude-haiku-5.5", PathBuf::from("C:\\probe"), 15_000, 1.5, Status::Working));
        assert_eq!((k.messages.len(), k.steps.iter().map(|s| (s.tool.as_str(), s.arg.as_str())).collect::<Vec<_>>(), k.files["b.txt"].added), (3, vec![("Read", "a.txt"), ("Edit", "b.txt")], 1));
        fs::write(cli.join(format!("{id}.json")), info(json!([{"end_reason": "UserTurnEnd"}]))).unwrap();
        workers.live.get_mut(id).unwrap().pid = u32::MAX;
        workers.poll(&mut store, false);
        assert_eq!(store.get(id).unwrap().status, Status::Done, "a recorded turn end is a clean finish, not a crash");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_process_environment_names_the_claude_chat_that_started_it() {
        let (cmd, args): (&str, &[&str]) = if cfg!(windows) { ("ping", &["-n", "30", "127.0.0.1"]) } else { ("sleep", &["30"]) };
        let mut cmd = std::process::Command::new(cmd);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
        let mut child = cmd.args(args).env("CLAUDE_CODE_SESSION_ID", "abc-123").stdout(std::process::Stdio::null()).spawn().unwrap();
        let mut found = None;
        for _ in 0..50 {
            found = claude_session(child.id());
            if found.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        _ = child.kill();
        _ = child.wait();
        assert_eq!(found.as_deref(), Some("abc-123"));
        assert!(!alive(child.id()), "an ended process has no environment");
    }
}
