use super::{Agent, AgentEvent, By, Message, Source, Status, Store};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{LazyLock, Mutex};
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

fn short(said: &[(bool, String, u64)]) -> Vec<(bool, String, u64)> {
    said[said.len().saturating_sub(KEPT)..].iter().map(|(user, text, at)| (*user, text.chars().take(KEPT_CHARS).collect(), *at)).collect()
}

fn to_json(c: &Chat) -> Value {
    let said: Vec<Value> = short(&c.said).iter().map(|(user, text, at)| json!([user, text, at])).collect();
    json!({"id": c.id, "sid": c.sid, "title": c.title, "folder": c.folder, "model": c.model, "mode": c.mode, "when": c.when, "resumable": c.resumable, "history": c.history, "said": said, "titled": true})
}

fn messages(v: &Value) -> Vec<(bool, String, u64)> {
    v.as_array().into_iter().flatten().filter_map(|m| Some((m[0].as_bool()?, m[1].as_str()?.to_string(), m[2].as_u64().unwrap_or(0)))).collect()
}

fn from_json(v: &Value) -> Option<Chat> {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let title = if v["titled"] == true { s("title") } else { super::named(&s("title")) };
    let chat = Chat { id: s("id"), sid: s("sid"), title, folder: v["folder"].as_str()?.into(), model: s("model"), mode: s("mode"), when: v["when"].as_u64()?, resumable: v["resumable"] == true, history: v["history"].as_str().map(PathBuf::from), said: messages(&v["said"]) };
    (!chat.id.is_empty() && !chat.sid.is_empty()).then_some(chat)
}

fn read(path: &Path) -> Vec<Chat> {
    let Ok(bytes) = std::fs::read(path) else { return Vec::new() };
    match serde_json::from_slice::<Vec<Value>>(&bytes) {
        Ok(all) => all.iter().filter_map(from_json).collect(),
        Err(_) => {
            _ = std::fs::copy(path, path.with_extension("json.bad"));
            Vec::new()
        }
    }
}

fn replace(path: &Path, v: Value) {
    _ = path.parent().map(std::fs::create_dir_all);
    let tmp = path.with_extension("json.tmp");
    _ = std::fs::write(&tmp, v.to_string()).and_then(|()| std::fs::rename(&tmp, path));
}

fn write(path: &Path, chats: &[Chat]) {
    replace(path, Value::Array(chats.iter().map(to_json).collect()));
}

fn whole(path: &Path, id: &str) -> Option<PathBuf> {
    let safe = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    safe.then(|| path.with_extension("").join(format!("{id}.json")))
}

fn write_whole(path: &Path, c: &Chat) {
    if let Some(at) = whole(path, &c.id) {
        replace(&at, c.said.iter().map(|m| json!([m.0, m.1, m.2])).collect());
    }
}

fn read_whole(path: &Path, id: &str) -> Vec<(bool, String, u64)> {
    let text = whole(path, id).and_then(|at| std::fs::read(at).ok()).unwrap_or_default();
    messages(&serde_json::from_slice(&text).unwrap_or_default())
}

fn with<T>(f: impl FnOnce(&mut Vec<Chat>) -> T) -> T {
    let mut held = CHATS.lock().unwrap_or_else(|e| e.into_inner());
    f(held.get_or_insert_with(|| file().map(|p| read(&p)).unwrap_or_default()))
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn of(a: &Agent, sid: String, resumable: bool) -> Chat {
    let shown = a.past.iter().chain(&a.messages).filter(|m| !m.thinking && !m.marker && !m.text.trim().is_empty());
    let said = shown.map(|m| (m.user, m.text.clone(), m.at)).collect();
    let when = secs(a.ended.unwrap_or_else(SystemTime::now));
    Chat { id: a.id.clone(), sid, title: a.title.clone(), folder: a.folder.clone(), model: a.model.clone(), mode: a.mode.clone(), when, resumable, history: None, said }
}

pub fn live(a: &Agent) -> Option<Chat> {
    let (p, _) = super::acp::provider(&a.model)?;
    let sid = super::acp::session(&a.id)?;
    let resumable = super::acp::loads(p.id) || get(&a.id).filter(|c| c.sid == sid).map_or(p.id == "kiro", |c| c.resumable);
    let mut c = of(a, sid, resumable);
    let note = why(&c);
    c.said.retain(|m| m.1 != note);
    Some(c)
}

fn upsert(chats: &mut Vec<Chat>, mut c: Chat, own: impl FnOnce(&Chat) -> Option<PathBuf>) -> Vec<Chat> {
    let old = chats.iter().position(|o| o.id == c.id).map(|i| chats.remove(i));
    c.history = old.and_then(|o| o.history.filter(|_| o.sid == c.sid)).or_else(|| own(&c));
    if c.history.is_some() {
        c.said.clear();
    }
    chats.insert(0, c);
    chats.split_off(MOST.min(chats.len()))
}

fn rollout_of(sid: &str, home: &Path) -> Option<PathBuf> {
    let mut files = Vec::new();
    super::import::rollouts(&home.join(".codex").join("sessions"), &mut files);
    crate::accounts::bases("codex").iter().skip(1).for_each(|b| super::import::rollouts(&b.join("sessions"), &mut files));
    files.into_iter().find(|f| f.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.ends_with(sid)))
}

pub fn rollout(id: &str) -> Option<(String, PathBuf)> {
    let sid = super::acp::session(id).or_else(|| Some(get(id)?.sid)).filter(|s| !s.is_empty())?;
    let path = rollout_of(&sid, &std::env::home_dir()?)?;
    Some((sid, path))
}

fn own(c: &Chat, home: &Path) -> Option<PathBuf> {
    match super::acp::provider(&c.model)?.0.id {
        "codex" => rollout_of(&c.sid, home),
        "kiro" => super::kiro::saved(&home.join(".kiro")).into_iter().find(|s| s.0 == c.sid).map(|s| s.4),
        _ => None,
    }
}

fn save(path: &Path, c: Chat, home: &Path) {
    let known = with(|chats| chats.iter().any(|o| o.id == c.id && o.sid == c.sid && o.history.is_some()));
    let found = if known { None } else { own(&c, home) };
    let _writing = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    if !known && found.is_none() {
        write_whole(path, &c);
    }
    let c = Chat { said: short(&c.said), ..c };
    let (chats, gone) = with(|chats| {
        let gone = upsert(chats, c, |_| found);
        (chats.clone(), gone)
    });
    write(path, &chats);
    gone.iter().filter_map(|c| whole(path, &c.id)).for_each(|at| _ = std::fs::remove_file(at));
}

static SAVER: LazyLock<Sender<Chat>> = LazyLock::new(|| {
    let (tx, rx) = channel::<Chat>();
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let Some(path) = file() else { continue };
            let due: Vec<Chat> = std::iter::once(first).chain(rx.try_iter()).collect();
            let last = |i: usize, c: &Chat| !due[i + 1..].iter().any(|o| o.id == c.id);
            for (_, c) in due.iter().enumerate().filter(|(i, c)| last(*i, c)) {
                save(&path, c.clone(), &std::env::home_dir().unwrap_or_default());
            }
        }
    });
    tx
});

pub fn keep(c: Chat) {
    _ = SAVER.send(c);
}

pub fn forget(c: &Chat) -> Result<(), &'static str> {
    let Some(path) = file() else { return Ok(()) };
    let known = get(&c.id);
    let bin = |at: &Path| if crate::platform::recycle(at) { Ok(()) } else { Err("Could not move the session to the Recycle Bin") };
    let history = known.as_ref().and_then(|k| k.history.clone()).or_else(|| own(c, &std::env::home_dir().unwrap_or_default()));
    let _writing = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = history.filter(|h| h.exists()) {
        bin(&at)?;
    }
    if let Some(at) = whole(&path, &c.id) {
        if let Some(k) = known.as_ref().filter(|k| !at.exists() && !k.said.is_empty()) {
            write_whole(&path, k);
        }
        if at.exists() {
            bin(&at)?;
        }
    }
    if known.is_some() {
        write(&path, &with(|chats| {
            chats.retain(|o| o.id != c.id);
            chats.clone()
        }));
    }
    Ok(())
}

pub fn saved() -> Vec<Chat> {
    with(|chats| chats.clone())
}

pub fn get(id: &str) -> Option<Chat> {
    with(|chats| chats.iter().find(|c| c.id == id).cloned())
}

pub fn events(c: &Chat) -> Vec<AgentEvent> {
    let from_history = match (c.history.as_deref(), super::acp::provider(&c.model).map(|p| p.0.id)) {
        (Some(path), Some("codex")) => super::import::codex_replay(path),
        (Some(dir), Some("kiro")) => super::kiro::replay(dir, &c.model),
        _ => Vec::new(),
    };
    if !from_history.is_empty() {
        return from_history;
    }
    let all = file().map(|p| read_whole(&p, &c.id)).filter(|m| !m.is_empty()).unwrap_or_else(|| c.said.clone());
    said(&all)
}

fn said(all: &[(bool, String, u64)]) -> Vec<AgentEvent> {
    all.iter().map(|(user, text, at)| AgentEvent::Text(Message { user: *user, text: text.clone(), at: *at, by: if *user { super::relay::by(text) } else { By::User }, ..Default::default() })).collect()
}

pub fn why(c: &Chat) -> String {
    let name = super::acp::provider(&c.model).map_or("This provider", |p| p.0.name);
    format!("**{name} cannot resume this chat:** it does not load saved sessions, so these are the messages Nova kept. Sending a message starts a new chat in this folder that carries a short handoff of them.")
}

pub fn put(store: &mut Store, c: &Chat, events: Vec<AgentEvent>) {
    store.apply(&c.id, AgentEvent::Init { source: Source::External, folder: c.folder.clone(), model: c.model.clone(), mode: c.mode.clone() });
    for e in events {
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

fn recent(chats: Vec<Chat>, pinned: &[String], now: SystemTime) -> Vec<Chat> {
    let since = secs(now).saturating_sub(super::fade_time().as_secs());
    chats.into_iter().filter(|c| c.when > since || pinned.contains(&c.id)).collect()
}

pub fn restore(pinned: Vec<String>, each: impl Fn(Chat, Vec<AgentEvent>) + Send + 'static) {
    std::thread::spawn(move || {
        for c in recent(saved(), &pinned, SystemTime::now()) {
            let events = events(&c);
            each(c, events);
        }
    });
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
        let listed = recent(vec![gone.clone(), c.clone()], &[], SystemTime::now());
        assert_eq!(listed.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["n1"]);
        assert_eq!(recent(vec![gone], &["old".into()], SystemTime::now()).len(), 1, "a pinned chat comes back however old it is");
        put(&mut fresh, &listed[0], said(&c.said));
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

    #[test]
    fn a_long_chat_comes_back_whole_and_its_index_entry_stays_short() {
        let dir = std::env::temp_dir().join(format!("nova-chats-whole-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("chats.json");
        let mut store = Store::default();
        agent(&mut store, "n1", "grok:grok-5");
        for i in 0..super::super::MESSAGES {
            store.apply("n1", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("{i} {}", "word ".repeat(400)), at: 7, ..Default::default() }));
        }
        let c = of(store.get("n1").unwrap(), "g-7".into(), true);
        write_whole(&path, &c);
        write(&path, std::slice::from_ref(&c));
        let (short, long) = (read(&path).remove(0), read_whole(&path, "n1"));
        assert_eq!((long.len(), &long), (super::super::MESSAGES + 3, &c.said), "older messages and long ones are kept in full");
        assert!(short.said.len() == KEPT && short.said.iter().all(|m| m.1.chars().count() == KEPT_CHARS));
        assert_eq!((whole(&path, "../../x"), read_whole(&path, "n2").len()), (None, 0), "an id is never a path");
        std::fs::write(&path, "[{\"id\":").unwrap();
        assert!(read(&path).is_empty() && path.with_extension("json.bad").exists(), "an index that cannot be read is set aside, not lost");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_the_user_gave_is_kept_as_typed() {
        let mut c = of(&agent(&mut Store::default(), "n1", "codex:gpt-6"), "T9".into(), true);
        c.title = "src/main.rs: tidy the start of the window code and the loader thread too".into();
        assert_eq!(from_json(&to_json(&c)).unwrap().title, c.title);
        let old = json!({"id": "n1", "sid": "T9", "title": "C:\\work\\shot.png fix the bar", "folder": "C:\\work", "when": 5});
        assert_eq!(from_json(&old).unwrap().title, "fix the bar", "an entry an older Nova wrote still reads");
    }
}
