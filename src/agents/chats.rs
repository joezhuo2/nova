use super::{Agent, AgentEvent, Message, Source, Status, Store};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MOST: usize = 300;
const KEPT: usize = 20;
const KEPT_CHARS: usize = 1000;

static CHATS: Mutex<Option<Vec<Chat>>> = Mutex::new(None);
static WRITE: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    pub id: String,
    pub sid: String,
    pub title: String,
    pub folder: PathBuf,
    pub model: String,
    pub mode: String,
    pub when: u64,
    pub resumable: bool,
    pub history: Option<PathBuf>,
    pub said: Vec<(bool, String, u64)>,
}

fn file() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("chats.json"))
}

fn to_json(c: &Chat) -> Value {
    let said: Vec<Value> = c.said.iter().map(|(user, text, at)| json!([user, text, at])).collect();
    json!({"id": c.id, "sid": c.sid, "title": c.title, "folder": c.folder, "model": c.model, "mode": c.mode, "when": c.when, "resumable": c.resumable, "history": c.history, "said": said})
}

fn from_json(v: &Value) -> Option<Chat> {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let said = v["said"].as_array().into_iter().flatten().filter_map(|m| Some((m[0].as_bool()?, m[1].as_str()?.to_string(), m[2].as_u64().unwrap_or(0)))).collect();
    let chat = Chat { id: s("id"), sid: s("sid"), title: super::named(&s("title")), folder: v["folder"].as_str()?.into(), model: s("model"), mode: s("mode"), when: v["when"].as_u64()?, resumable: v["resumable"] == true, history: v["history"].as_str().map(PathBuf::from), said };
    (!chat.id.is_empty() && !chat.sid.is_empty()).then_some(chat)
}

fn read(path: &Path) -> Vec<Chat> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    serde_json::from_str::<Value>(&text).ok().and_then(|v| v.as_array().map(|a| a.iter().filter_map(from_json).collect())).unwrap_or_default()
}

fn write(path: &Path, chats: &[Chat]) {
    _ = path.parent().map(std::fs::create_dir_all);
    let tmp = path.with_extension("json.tmp");
    _ = std::fs::write(&tmp, Value::Array(chats.iter().map(to_json).collect()).to_string()).and_then(|()| std::fs::rename(&tmp, path));
}

fn with<T>(f: impl FnOnce(&mut Vec<Chat>) -> T) -> T {
    let mut held = CHATS.lock().unwrap_or_else(|e| e.into_inner());
    f(held.get_or_insert_with(|| file().map(|p| read(&p)).unwrap_or_default()))
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn of(a: &Agent, sid: String, resumable: bool) -> Chat {
    let shown = a.messages.iter().filter(|m| !m.thinking && !m.marker && !m.text.trim().is_empty());
    let mut said: Vec<(bool, String, u64)> = shown.rev().take(KEPT).map(|m| (m.user, m.text.chars().take(KEPT_CHARS).collect(), m.at)).collect();
    said.reverse();
    let when = secs(a.ended.unwrap_or_else(SystemTime::now));
    Chat { id: a.id.clone(), sid, title: a.title.clone(), folder: a.folder.clone(), model: a.model.clone(), mode: a.mode.clone(), when, resumable, history: None, said }
}

pub fn live(a: &Agent) -> Option<Chat> {
    let (p, _) = super::acp::provider(&a.model)?;
    let sid = super::acp::session(&a.id)?;
    Some(of(a, sid, super::acp::loads(p.id)))
}

fn upsert(chats: &mut Vec<Chat>, mut c: Chat, own: impl FnOnce(&Chat) -> Option<PathBuf>) {
    let old = chats.iter().position(|o| o.id == c.id).map(|i| chats.remove(i));
    c.history = old.and_then(|o| o.history.filter(|_| o.sid == c.sid)).or_else(|| own(&c));
    if c.history.is_some() {
        c.said.clear();
    }
    chats.insert(0, c);
    chats.truncate(MOST);
}

fn own(c: &Chat, home: &Path) -> Option<PathBuf> {
    match super::acp::provider(&c.model)?.0.id {
        "codex" => {
            let mut files = Vec::new();
            super::import::rollouts(&home.join(".codex").join("sessions"), &mut files);
            files.into_iter().find(|f| f.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.ends_with(&c.sid)))
        }
        "kiro" => super::kiro::saved(&home.join(".kiro")).into_iter().find(|s| s.0 == c.sid).map(|s| s.4),
        _ => None,
    }
}

pub fn keep(c: Chat) {
    let Some(path) = file() else { return };
    std::thread::spawn(move || {
        let known = with(|chats| chats.iter().any(|o| o.id == c.id && o.sid == c.sid && o.history.is_some()));
        let found = if known { None } else { own(&c, &std::env::home_dir().unwrap_or_default()) };
        let _writing = WRITE.lock().unwrap_or_else(|e| e.into_inner());
        let chats = with(|chats| {
            upsert(chats, c, |_| found);
            chats.clone()
        });
        write(&path, &chats);
    });
}

pub fn saved() -> Vec<Chat> {
    with(|chats| chats.clone())
}

pub fn get(id: &str) -> Option<Chat> {
    with(|chats| chats.iter().find(|c| c.id == id).cloned())
}

fn events(c: &Chat) -> Vec<AgentEvent> {
    let from_history = match (c.history.as_deref(), super::acp::provider(&c.model).map(|p| p.0.id)) {
        (Some(path), Some("codex")) => super::import::codex_replay(path),
        (Some(dir), Some("kiro")) => super::kiro::replay(dir, &c.model),
        _ => Vec::new(),
    };
    if !from_history.is_empty() {
        return from_history;
    }
    c.said.iter().map(|(user, text, at)| AgentEvent::Text(Message { user: *user, text: text.clone(), at: *at, ..Default::default() })).collect()
}

pub fn why(c: &Chat) -> String {
    let name = super::acp::provider(&c.model).map_or("This provider", |p| p.0.name);
    format!("**{name} cannot resume this chat:** it does not load saved sessions, so these are the last messages Nova kept. Sending a message starts a new chat in this folder that carries a short handoff of them.")
}

pub fn put(store: &mut Store, c: &Chat) {
    store.apply(&c.id, AgentEvent::Init { source: Source::External, folder: c.folder.clone(), model: c.model.clone(), mode: c.mode.clone() });
    for e in events(c) {
        store.apply(&c.id, e);
    }
    if !c.resumable {
        store.apply(&c.id, AgentEvent::Text(Message { user: false, text: why(c), ..Default::default() }));
    }
    if !c.title.is_empty() {
        store.apply(&c.id, AgentEvent::Title(c.title.clone()));
    }
    if let Some(a) = store.agents.iter_mut().find(|a| a.id == c.id) {
        a.set_status(Status::Done);
        a.ended = Some(UNIX_EPOCH + Duration::from_secs(c.when));
    }
    super::acp::remember(&c.id, &c.sid);
}

fn recent(chats: Vec<Chat>, store: &Store, now: SystemTime) -> Vec<Chat> {
    let since = secs(now).saturating_sub(super::fade_time().as_secs());
    chats.into_iter().filter(|c| c.when > since && store.get(&c.id).is_none()).collect()
}

pub fn restore(store: &mut Store) {
    for c in recent(saved(), store, SystemTime::now()) {
        put(store, &c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(store: &mut Store, id: &str, model: &str) -> Agent {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: model.into(), mode: "auto".into() });
        store.apply(id, AgentEvent::Title("Fix the bar".into()));
        for (user, text) in [(true, "Fix the bar"), (false, "Looking."), (false, "Fixed it.")] {
            store.apply(id, AgentEvent::Text(Message { user, text: text.into(), at: 5, ..Default::default() }));
        }
        store.apply(id, AgentEvent::Text(Message { text: "hmm".into(), thinking: true, ..Default::default() }));
        store.get(id).unwrap().clone()
    }

    #[test]
    fn a_chat_round_trips_through_the_index_and_lists_again_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("nova-chats-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("chats.json");
        let mut store = Store::default();
        let a = agent(&mut store, "n1", "gemini:gemini-3-pro");
        let c = of(&a, "g-7".into(), false);
        assert_eq!(c.said.iter().map(|m| (m.0, m.1.as_str())).collect::<Vec<_>>(), [(true, "Fix the bar"), (false, "Looking."), (false, "Fixed it.")]);
        let mut chats = read(&path);
        upsert(&mut chats, c.clone(), |_| None);
        upsert(&mut chats, of(&agent(&mut store, "n2", "codex:gpt-6"), "T9".into(), true), |_| Some(PathBuf::from("rollout-T9.jsonl")));
        write(&path, &chats);
        assert!(!path.with_extension("json.tmp").exists(), "the index is written whole and renamed into place");
        let back = read(&path);
        _ = std::fs::remove_dir_all(&dir);
        assert_eq!(back.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["n2", "n1"]);
        assert_eq!(back[1], c);
        assert!(back[0].said.is_empty() && back[0].history.is_some(), "a provider that keeps its own transcript is not copied");

        let mut fresh = Store::default();
        let gone = Chat { id: "old".into(), when: 1, ..c.clone() };
        let listed = recent(vec![gone, c.clone()], &fresh, SystemTime::now());
        assert_eq!(listed.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["n1"]);
        put(&mut fresh, &listed[0]);
        let r = fresh.get("n1").unwrap();
        assert_eq!((r.title.as_str(), r.model.as_str(), r.folder.as_path(), r.status, r.source), ("Fix the bar", "gemini:gemini-3-pro", Path::new("C:\\work"), Status::Done, Source::External));
        assert_eq!(r.messages.len(), 4);
        assert!(r.messages.back().unwrap().text.starts_with("**Gemini cannot resume this chat:**"));
        assert_eq!(super::super::acp::session("n1").as_deref(), Some("g-7"));
    }

    #[test]
    fn saving_again_keeps_the_found_transcript_and_the_newest_first() {
        let mut store = Store::default();
        let a = agent(&mut store, "n1", "kiro:auto");
        let mut chats = Vec::new();
        upsert(&mut chats, of(&a, "k1".into(), true), |_| Some(PathBuf::from("k1")));
        upsert(&mut chats, of(&agent(&mut store, "n2", "qwen:coder"), "q1".into(), true), |_| None);
        upsert(&mut chats, of(&a, "k1".into(), true), |_| panic!("looked up again"));
        assert_eq!(chats.iter().map(|c| (c.id.as_str(), c.history.is_some())).collect::<Vec<_>>(), [("n1", true), ("n2", false)]);
    }
}
