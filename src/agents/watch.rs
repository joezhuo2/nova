use super::{AgentEvent, Source, Status, Store, fade_time};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant, SystemTime};

type Recent = Vec<(PathBuf, SystemTime)>;

const STALL: Duration = Duration::from_secs(300);
// how long one poll may spend reading transcripts it has not seen, so "never fade" loads them over several polls
const ADMIT_BUDGET: Duration = Duration::from_millis(30);

pub struct Watcher {
    pub home: PathBuf,
    tails: HashMap<PathBuf, (String, u64)>,
    live: Vec<String>,
    scans: Option<Receiver<Recent>>,
    recent: Recent,
    pub skip: Vec<String>,
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    use std::ffi::c_void;
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return false;
    }
    unsafe { CloseHandle(handle) };
    true
}

#[cfg(not(windows))]
fn alive(_pid: u32) -> bool {
    true
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn cwd_of(path: &Path) -> Option<PathBuf> {
    let lines = BufReader::new(fs::File::open(path).ok()?).lines().map_while(Result::ok).take(50);
    let cwd = |line: String| Some(serde_json::from_str::<Value>(&line).ok()?["cwd"].as_str()?.into());
    lines.filter_map(cwd).next()
}

fn scan(home: &Path) -> Recent {
    let now = SystemTime::now();
    let projects = fs::read_dir(home.join("projects")).into_iter().flatten().flatten();
    let files = projects.flat_map(|dir| fs::read_dir(dir.path()).into_iter().flatten().flatten());
    let recent = files.filter_map(|file| {
        let name = file.file_name();
        name.to_str()?.strip_suffix(".jsonl").filter(|id| !id.starts_with("agent-"))?;
        let written = file.metadata().and_then(|m| m.modified()).ok()?;
        (now.duration_since(written).unwrap_or_default() < fade_time()).then(|| (file.path(), written))
    });
    let mut recent: Recent = recent.collect();
    recent.sort_by(|a, b| b.1.cmp(&a.1));
    recent
}

impl Watcher {
    pub fn new(home: PathBuf) -> Self {
        Watcher { home, tails: HashMap::new(), live: Vec::new(), scans: None, recent: Vec::new(), skip: Vec::new() }
    }

    /// Walks the project folders on its own thread: hundreds of them cost about 0.1 s, too long for a frame.
    pub fn background(home: PathBuf) -> Self {
        let (tx, rx) = sync_channel(1);
        let dir = home.clone();
        std::thread::spawn(move || {
            while tx.send(scan(&dir)).is_ok() {
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        Watcher { scans: Some(rx), ..Watcher::new(home) }
    }

    pub fn poll(&mut self, store: &mut Store) {
        let mut live = Vec::new();
        for entry in fs::read_dir(self.home.join("sessions")).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(session) = read_json(&path) else { continue };
            let (Some(id), Some(pid)) = (session["sessionId"].as_str(), session["pid"].as_u64()) else { continue };
            if !alive(pid as u32) || store.get(id).is_some_and(|a| a.source == Source::Spawned) || self.skip.iter().any(|s| s == id) {
                continue;
            }
            if store.get(id).is_none() {
                self.admit(store, id, session["cwd"].as_str().unwrap_or_default().into());
            }
            self.tail_session(store, id);
            if let Some(name) = session["name"].as_str() {
                store.apply(id, AgentEvent::Title(name.into()));
            }
            store.apply(id, AgentEvent::Status(if session["status"] == "busy" { Status::Working } else { Status::Waiting }));
            live.push(id.to_string());
        }
        for id in self.live.iter().filter(|id| !live.contains(id)) {
            store.apply(id, AgentEvent::Status(Status::Done));
        }
        self.recent(store, &live);
        self.live = live;
    }

    fn admit(&mut self, store: &mut Store, id: &str, folder: PathBuf) {
        self.tails.retain(|path, _| !path.to_string_lossy().contains(id));
        store.apply(id, AgentEvent::Init { source: Source::External, folder, model: String::new(), mode: String::new() });
    }

    fn recent(&mut self, store: &mut Store, live: &[String]) {
        match &self.scans {
            Some(scans) => self.recent = scans.try_iter().last().unwrap_or(std::mem::take(&mut self.recent)),
            None => self.recent = scan(&self.home),
        }
        let (now, started) = (SystemTime::now(), Instant::now());
        for (path, written) in self.recent.clone() {
            let Some(id) = path.file_stem().and_then(|n| n.to_str()) else { continue };
            let age = now.duration_since(written).unwrap_or_default();
            if age >= fade_time() || live.iter().any(|l| l == id) {
                continue;
            }
            match store.get(id) {
                Some(a) if a.source == Source::Spawned => continue,
                Some(a) if a.ended.is_some() && self.tails.get(&path).is_some_and(|t| fs::metadata(&path).is_ok_and(|m| m.len() <= t.1)) => continue,
                Some(_) => {}
                None if started.elapsed() >= ADMIT_BUDGET => continue,
                None => {
                    let Some(folder) = cwd_of(&path) else { continue };
                    self.admit(store, id, folder);
                }
            }
            self.tails.entry(path.clone()).or_insert((id.into(), 0));
            self.tail_session(store, id);
            let Some(a) = store.agents.iter_mut().find(|a| a.id == id) else { continue };
            if a.title.is_empty() {
                a.title = a.messages.iter().find(|m| m.user).map_or(String::new(), |m| m.text.chars().take(60).collect());
            }
            if a.ended.is_none() && !(a.status == Status::Working && age < STALL) {
                a.set_status(Status::Done);
                a.ended = Some(written);
                for child in store.agents.iter_mut().filter(|c| c.parent.as_deref() == Some(id) && c.busy()) {
                    child.set_status(Status::Done);
                }
            }
        }
    }

    fn transcript(&mut self, id: &str) -> Option<PathBuf> {
        if let Some((path, _)) = self.tails.iter().find(|(_, tail)| tail.0 == id) {
            return Some(path.clone());
        }
        let projects = fs::read_dir(self.home.join("projects")).ok()?.flatten();
        let path = projects.map(|dir| dir.path().join(format!("{id}.jsonl"))).find(|p| p.exists())?;
        self.tails.insert(path.clone(), (id.into(), 0));
        Some(path)
    }

    fn tail_session(&mut self, store: &mut Store, id: &str) {
        let Some(path) = self.transcript(id) else { return };
        self.tail(store, &path);
        for entry in fs::read_dir(path.with_extension("").join("subagents")).into_iter().flatten().flatten() {
            let meta = entry.path();
            let Some(stem) = meta.to_str().and_then(|p| p.strip_suffix(".meta.json")) else { continue };
            let path = PathBuf::from(format!("{stem}.jsonl"));
            let known = self.tails.get(&path).map(|tail| tail.0.clone());
            let open = known.as_ref().is_none_or(|id| store.get(id).is_some_and(|a| a.ended.is_none()));
            let info = if open { read_json(&meta) } else { None };
            let Some(child) = known.or_else(|| Some(info.as_ref()?["toolUseId"].as_str()?.to_string())) else { continue };
            self.tails.entry(path.clone()).or_insert((child.clone(), 0));
            self.tail(store, &path);
            if info.is_some_and(|m| m["finished"] == true) {
                store.apply(&child, AgentEvent::Status(Status::Done));
            }
        }
    }

    fn tail(&mut self, store: &mut Store, path: &Path) {
        let Some((id, offset)) = self.tails.get_mut(path) else { return };
        if store.get(id).is_none() || fs::metadata(path).map_or(true, |m| m.len() <= *offset) {
            return;
        }
        let mut new = Vec::new();
        let read = fs::File::open(path).and_then(|mut f| {
            f.seek(SeekFrom::Start(*offset))?;
            f.read_to_end(&mut new)
        });
        let Some(end) = new.iter().rposition(|b| *b == b'\n').filter(|_| read.is_ok()) else { return };
        *offset += end as u64 + 1;
        for line in new[..end].split(|b| *b == b'\n') {
            if let Ok(line) = serde_json::from_slice::<Value>(line) {
                store.apply_line(id, &line);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::tests::{CHILD, SESSION};
    use serde_json::json;

    #[test]
    fn follows_a_registered_session() {
        let home = std::env::temp_dir().join(format!("nova-watch-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        let subagents = project.join(SESSION).join("subagents");
        fs::create_dir_all(home.join("sessions")).unwrap();
        fs::create_dir_all(&subagents).unwrap();

        let transcript = include_str!("fixtures/transcript.jsonl");
        let split = transcript.rfind("{\"type\":\"user\"").unwrap();
        let file = project.join(format!("{SESSION}.jsonl"));
        fs::write(&file, &transcript[..split + 20]).unwrap();
        fs::write(subagents.join("agent-a1.jsonl"), include_str!("fixtures/subagent.jsonl")).unwrap();
        fs::write(subagents.join("agent-a1.meta.json"), include_str!("fixtures/subagent.meta.json")).unwrap();
        let registry = home.join("sessions").join("1.json");
        let entry = |status: &str| json!({"pid": std::process::id(), "sessionId": SESSION, "cwd": "C:\\work", "name": "Spike", "status": status}).to_string();
        fs::write(&registry, entry("busy")).unwrap();
        fs::write(home.join("sessions").join("1.abc.key"), "secret").unwrap();
        #[cfg(windows)]
        fs::write(home.join("sessions").join("2.json"), json!({"pid": u32::MAX, "sessionId": "dead", "cwd": "."}).to_string()).unwrap();
        fs::write(home.join("sessions").join("3.json"), json!({"pid": std::process::id(), "sessionId": "probe", "cwd": "."}).to_string()).unwrap();

        let mut store = Store::default();
        let mut watcher = Watcher::new(home.clone());
        watcher.skip.push("probe".into());
        watcher.poll(&mut store);
        assert_eq!(store.agents.len(), 2);
        let a = store.get(SESSION).unwrap();
        assert_eq!((a.source, a.status, a.title.as_str(), a.files.len()), (Source::External, Status::Working, "Spike", 1));
        let before = a.context_tokens;
        let c = store.get(CHILD).unwrap();
        assert_eq!((c.parent.as_deref(), c.status), (Some(SESSION), Status::Done));

        fs::write(&file, transcript).unwrap();
        fs::write(&registry, entry("idle")).unwrap();
        watcher.poll(&mut store);
        let a = store.get(SESSION).unwrap();
        assert_eq!(a.status, Status::Waiting);
        assert_ne!(a.context_tokens, before);
        assert_eq!(a.steps.len(), 3, "old lines must not replay");

        fs::remove_file(&registry).unwrap();
        watcher.poll(&mut store);
        assert_eq!(store.get(SESSION).unwrap().status, Status::Done);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn rebuilds_recent_sessions_that_are_not_registered() {
        let home = std::env::temp_dir().join(format!("nova-recent-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        let transcript = include_str!("fixtures/transcript.jsonl");
        let file = project.join(format!("{SESSION}.jsonl"));
        fs::write(&file, transcript).unwrap();
        let old = project.join("22222222-2222-4222-8222-222222222222.jsonl");
        fs::write(&old, transcript).unwrap();
        let stale = SystemTime::now() - fade_time() - Duration::from_secs(5);
        fs::File::options().write(true).open(&old).unwrap().set_modified(stale).unwrap();

        let mut store = Store::default();
        let mut watcher = Watcher::new(home.clone());
        watcher.poll(&mut store);
        let roots: Vec<_> = store.agents.iter().filter(|a| a.parent.is_none()).collect();
        assert_eq!(roots.len(), 1, "only the session written in the last ten minutes");
        let a = roots[0];
        assert_eq!((a.id.as_str(), a.source, a.status), (SESSION, Source::External, Status::Done));
        assert_eq!(a.folder, PathBuf::from("C:\\work"));
        assert!(a.ended.is_some() && !a.title.is_empty() && a.steps.len() == 3);

        store.touch(SESSION);
        let touched = store.get(SESSION).unwrap().ended;
        watcher.poll(&mut store);
        let a = store.get(SESSION).unwrap();
        assert_eq!((a.ended, a.steps.len()), (touched, 3), "a second poll neither replays nor resets the fade");
        fs::remove_dir_all(&home).unwrap();
    }
}
