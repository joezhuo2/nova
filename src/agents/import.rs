use super::{AgentEvent, Message, Source, Status, Store};
use crate::config::{home_of, owner_of};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

const MOST: usize = 300;
const HEAD_LINES: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Old {
    pub id: String,
    pub provider: &'static str,
    pub title: String,
    pub folder: PathBuf,
    pub home: PathBuf,
    pub by: Option<String>,
    pub hand: bool,
    pub model: String,
    pub when: SystemTime,
    pub path: PathBuf,
}

pub type Found = Arc<Mutex<Option<Vec<Old>>>>;
pub type Growing = Arc<Mutex<(Option<Vec<Old>>, bool)>>;

type Heads = HashMap<PathBuf, (SystemTime, Option<Old>)>;

static HEADS: LazyLock<Mutex<Heads>> = LazyLock::new(Mutex::default);

static HOMES: LazyLock<Mutex<HashMap<PathBuf, PathBuf>>> = LazyLock::new(Mutex::default);

pub fn home(folder: &Path) -> PathBuf {
    let known = HOMES.lock().unwrap_or_else(|e| e.into_inner()).get(folder).cloned();
    known.unwrap_or_else(|| {
        let found = home_of(folder);
        HOMES.lock().unwrap_or_else(|e| e.into_inner()).insert(folder.into(), found.clone());
        found
    })
}

static OWNERS: LazyLock<Mutex<HashMap<PathBuf, Option<PathBuf>>>> = LazyLock::new(Mutex::default);

pub fn owner(home: &Path) -> Option<PathBuf> {
    let known = OWNERS.lock().unwrap_or_else(|e| e.into_inner()).get(home).cloned();
    known.unwrap_or_else(|| {
        let found = owner_of(home);
        OWNERS.lock().unwrap_or_else(|e| e.into_inner()).insert(home.into(), found.clone());
        found
    })
}

fn kept(path: PathBuf, read: impl FnOnce(&Path, SystemTime) -> Option<Old>) -> Option<Old> {
    let when = modified(&path)?;
    let mut heads = HEADS.lock().unwrap_or_else(|e| e.into_inner());
    match heads.get_mut(&path) {
        Some((at, old)) if *at == when || old.as_ref().is_some_and(|o| !o.title.is_empty()) => {
            *at = when;
            old.as_mut().map(|o| {
                o.when = when;
                o.clone()
            })
        }
        _ => {
            let old = read(&path, when);
            heads.insert(path, (when, old.clone()));
            old
        }
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

fn head(path: &Path) -> impl Iterator<Item = Value> {
    let lines = fs::File::open(path).into_iter().flat_map(|f| BufReader::new(f).lines().map_while(Result::ok).take(HEAD_LINES));
    lines.filter_map(|l| serde_json::from_str(&l).ok())
}

fn said(content: &Value) -> Option<String> {
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join(" "),
        _ => return None,
    };
    let text = crate::context::typed(&text).trim();
    let first = text.lines().next()?.trim();
    (!first.is_empty() && !first.starts_with('<') && !first.starts_with("# AGENTS.md")).then(|| super::named(text))
}

fn projects(root: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(root.join("projects")).into_iter().flatten().flatten().map(|d| d.path())
}

fn claude(root: &Path) -> Vec<Old> {
    projects(root).flat_map(|d| claude_project(&d)).collect()
}

fn claude_project(dir: &Path) -> Vec<Old> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path());
    let one = |path: &Path, when| {
        let id = path.file_name()?.to_str()?.strip_suffix(".jsonl").filter(|n| !n.starts_with("agent-"))?.to_string();
        let (mut folder, mut title, mut by, mut sdk) = (None, None, None, None);
        for v in head(path) {
            by = by.or(super::parse::maker(&v).map(String::from));
            sdk = sdk.or(v["entrypoint"].as_str().map(|e| e.starts_with("sdk")));
            folder = folder.or(v["cwd"].as_str().map(PathBuf::from));
            if title.is_none() && v["type"] == "user" && v["isMeta"] != true {
                title = said(&v["message"]["content"]);
            }
            if folder.is_some() && title.is_some() {
                break;
            }
        }
        Some(Old { id, provider: "claude", title: title.unwrap_or_default(), home: home_of(folder.as_deref()?), folder: folder?, hand: by.is_none() && sdk != Some(true), by, model: String::new(), when, path: path.into() })
    };
    files.filter_map(|f| kept(f, one)).collect()
}

pub(crate) fn rollouts(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rollouts(&path, out);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            out.push(path);
        }
    }
}

fn codex(home: &Path) -> Vec<Old> {
    let mut files = Vec::new();
    rollouts(&home.join("sessions"), &mut files);
    let one = |path: &Path, when| {
        let (mut id, mut folder, mut title, mut model, mut hand) = (None, None, None, String::new(), true);
        for v in head(path) {
            let p = &v["payload"];
            match v["type"].as_str() {
                Some("session_meta") => (id, folder, hand) = (p["id"].as_str().map(String::from), p["cwd"].as_str().map(PathBuf::from), p["source"] != "exec"),
                Some("turn_context") if model.is_empty() => model = p["model"].as_str().unwrap_or_default().to_string(),
                Some("response_item") if title.is_none() && p["type"] == "message" && p["role"] == "user" => title = said(&p["content"]),
                _ => {}
            }
            if title.is_some() && !model.is_empty() {
                break;
            }
        }
        Some(Old { id: id?, provider: "codex", title: title.unwrap_or_default(), home: home_of(folder.as_deref()?), folder: folder?, by: None, hand, model: format!("codex:{model}"), when, path: path.into() })
    };
    files.into_iter().filter_map(|f| kept(f, one)).collect()
}

fn kiro(home: &Path) -> Vec<Old> {
    let one = |(id, title, folder, model, dir): (String, String, PathBuf, String, PathBuf)| {
        let lease = fs::read_to_string(home.join("session-leases").join(dir.file_name()?).with_extension("lease"));
        Some(Old { id, provider: "kiro", title, home: home_of(&folder), folder, by: None, hand: !lease.is_ok_and(|l| l.contains("(non-interactive)")), model, when: modified(&dir.join("messages.jsonl")).or(modified(&dir))?, path: dir })
    };
    super::kiro::saved(home).into_iter().filter_map(one).collect()
}

fn all(claude_roots: &[PathBuf], providers: &[String]) -> Vec<Old> {
    finish(claude_roots.iter().flat_map(|r| claude(r)).collect(), providers)
}

fn finish(mut all: Vec<Old>, providers: &[String]) -> Vec<Old> {
    let home = std::env::home_dir().unwrap_or_default();
    if providers.iter().any(|p| p == "codex") {
        all.extend(codex(&home.join(".codex")));
    }
    if providers.iter().any(|p| p == "kiro") {
        all.extend(kiro(&home.join(".kiro")));
    }
    let kept = super::chats::saved();
    all.retain(|o| !kept.iter().any(|c| c.sid == o.id));
    let ours = |c: super::chats::Chat| {
        let p = super::acp::provider(&c.model).filter(|p| providers.iter().any(|x| x == p.0.id))?.0;
        let when = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(c.when);
        Some(Old { id: c.id, provider: p.id, title: c.title, home: home_of(&c.folder), folder: c.folder, by: None, hand: true, model: c.model, when, path: c.history.unwrap_or_default() })
    };
    all.extend(kept.into_iter().filter_map(ours));
    all.sort_by(|a, b| b.when.cmp(&a.when));
    all.dedup_by(|a, b| a.id == b.id);
    all
}

fn spawn(list: impl FnOnce() -> Vec<Old> + Send + 'static) -> Found {
    let found: Found = Arc::new(Mutex::new(None));
    let out = found.clone();
    std::thread::spawn(move || {
        let all = list();
        *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(all);
    });
    found
}

/// Every saved session of the enabled providers that is not in `known`, newest first, read on a thread of its own.
pub fn find(claude_roots: Vec<PathBuf>, providers: Vec<String>, known: HashSet<String>) -> Found {
    spawn(move || {
        let mut all = all(&claude_roots, &providers);
        all.retain(|o| !known.contains(&o.id));
        all.truncate(MOST);
        all
    })
}

/// Every saved session of the enabled providers, newest first, read on a thread of its own. The list so far is
/// put in the first slot after each Claude project folder, and the second turns true with the whole list.
pub fn every(claude_roots: Vec<PathBuf>, providers: Vec<String>) -> Growing {
    let found: Growing = Arc::default();
    let out = found.clone();
    std::thread::spawn(move || {
        let mut got: Vec<Old> = Vec::new();
        let mut told = Instant::now();
        for dir in claude_roots.iter().flat_map(|r| projects(r)) {
            let new = claude_project(&dir);
            new.iter().for_each(|o| _ = owner(&o.home));
            got.extend(new);
            if told.elapsed() < Duration::from_millis(400) {
                continue;
            }
            told = Instant::now();
            let mut sofar = got.clone();
            sofar.sort_by(|a, b| b.when.cmp(&a.when));
            out.lock().unwrap_or_else(|e| e.into_inner()).0 = Some(sofar);
        }
        let all = finish(got, &providers);
        all.iter().for_each(|o| _ = owner(&o.home));
        *out.lock().unwrap_or_else(|e| e.into_inner()) = (Some(all), true);
    });
    found
}

pub(super) fn codex_replay(path: &Path) -> Vec<AgentEvent> {
    let lines = fs::File::open(path).into_iter().flat_map(|f| BufReader::new(f).lines().map_while(Result::ok));
    let at = |v: &Value| v["timestamp"].as_str().and_then(super::parse::instant).unwrap_or(0);
    let said = |v: Value| {
        let p = &v["payload"];
        let user = p["role"] == "user";
        let keep = v["type"] == "response_item" && p["type"] == "message" && (user || p["role"] == "assistant");
        let text: String = p["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n");
        let text = crate::context::typed(&text).trim();
        (keep && !text.is_empty() && !(user && (text.starts_with('<') || text.starts_with("# AGENTS.md")))).then(|| AgentEvent::Text(Message { user, text: text.into(), at: at(&v), ..Default::default() }))
    };
    lines.filter_map(|l| serde_json::from_str(&l).ok()).filter_map(said).collect()
}

/// Puts a chat Nova kept, or a saved Codex or Kiro session, in the store as a finished chat; Claude sessions go through the watcher instead.
pub fn load(store: &mut Store, old: &Old) {
    if let Some(c) = super::chats::get(&old.id) {
        return super::chats::put(store, &c, super::chats::events(&c));
    }
    let events = match old.provider {
        "codex" => codex_replay(&old.path),
        "kiro" => super::kiro::replay(&old.path, &old.model),
        _ => return,
    };
    store.apply(&old.id, AgentEvent::Init { source: Source::External, folder: old.folder.clone(), model: old.model.clone(), mode: String::new() });
    for e in events {
        store.apply(&old.id, e);
    }
    if !old.title.is_empty() {
        store.apply(&old.id, AgentEvent::Title(old.title.clone()));
    }
    if let Some(a) = store.agents.iter_mut().find(|a| a.id == old.id) {
        a.set_status(Status::Done);
        a.ended.get_or_insert_with(SystemTime::now);
    }
    super::acp::remember(&old.id, &old.id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_claude_and_codex_sessions_newest_first_and_replays_codex() {
        let home = std::env::temp_dir().join(format!("nova-import-{}", std::process::id()));
        _ = fs::remove_dir_all(&home);
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("a1.jsonl"), "{\"type\":\"user\",\"cwd\":\"C:\\\\work\",\"message\":{\"content\":\"<command-name>/clear</command-name>\"}}\n{\"type\":\"user\",\"cwd\":\"C:\\\\work\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Fix the bar\"}]}}\n").unwrap();
        fs::write(project.join("agent-x.jsonl"), "{}\n").unwrap();
        let rollout = home.join("sessions").join("2026").join("rollout-1.jsonl");
        fs::create_dir_all(rollout.parent().unwrap()).unwrap();
        let lines = [
            r#"{"type":"session_meta","payload":{"id":"T1","cwd":"C:\\code"}}"#,
            r#"{"type":"turn_context","payload":{"model":"gpt-6-luna"}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"text":"You are Codex"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"text":"<environment_context>x"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"text":"Add a test"}]}}"#,
            r#"{"timestamp":"2026-01-01T00:00:09.500Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"text":"Done."}]}}"#,
        ];
        fs::write(&rollout, lines.join("\n")).unwrap();
        let mut found = claude(&home);
        found.extend(codex(&home));
        assert_eq!(found.iter().map(|o| (o.id.as_str(), o.title.as_str(), o.model.as_str())).collect::<Vec<_>>(), [("a1", "Fix the bar", ""), ("T1", "Add a test", "codex:gpt-6-luna")]);
        fs::write(project.join("a1.jsonl"), "{}\n").unwrap();
        assert_eq!(claude(&home)[0].title, "Fix the bar", "a session whose title is known is not read again");
        let mut store = Store::default();
        load(&mut store, &found[1]);
        let a = store.get("T1").unwrap();
        _ = fs::remove_dir_all(&home);
        assert_eq!(a.messages.iter().map(|m| (m.user, m.text.as_str())).collect::<Vec<_>>(), [(true, "Add a test"), (false, "Done.")]);
        assert_eq!(a.messages.back().unwrap().at, 1_767_225_609, "a message keeps the time it was said");
        assert_eq!((a.title.as_str(), a.status, a.model.as_str()), ("Add a test", Status::Done, "codex:gpt-6-luna"));
    }

    #[test]
    fn a_scripted_kiro_run_is_not_a_chat_the_user_started() {
        let home = std::env::temp_dir().join(format!("nova-import-kiro-{}", std::process::id()));
        _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("session-leases")).unwrap();
        for (id, client) in [("sess_a", Some("Kiro CLI (non-interactive)")), ("sess_b", Some("Nova")), ("sess_c", None)] {
            let dir = home.join("sessions").join("x").join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("session.json"), format!(r#"{{"id":"{id}","title":"T","workspacePaths":["/w"]}}"#)).unwrap();
            if let Some(c) = client {
                fs::write(home.join("session-leases").join(format!("{id}.lease")), format!(r#"{{"clientName":"{c}"}}"#)).unwrap();
            }
        }
        let mut found: Vec<_> = kiro(&home).into_iter().map(|o| (o.id, o.hand)).collect();
        found.sort();
        _ = fs::remove_dir_all(&home);
        assert_eq!(found, [("sess_a".into(), false), ("sess_b".into(), true), ("sess_c".into(), true)]);
    }
}
