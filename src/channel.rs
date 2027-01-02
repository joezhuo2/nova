use crate::util::lock;
use crate::agents::{Agent, Permission, Source, Status, Store, Usage, driver, limits::Limits};
use crate::ui::{ask, inspect};
use crate::{accounts, config, platform, privacy};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const FILE: &str = "status-channel.json";
const VERSION: u64 = 1;
const LINE: usize = 64 * 1024;
const MOST_CLIENTS: usize = 4;
const MOST_OPEN: usize = 16;
const MOST_CHATS: usize = 100;
const QUEUE: usize = 256;
const HELLO: Duration = Duration::from_secs(5);
const STUCK: Duration = Duration::from_secs(5);
const STALE: &str = "stale";
const UNKNOWN: &str = "unknown_chat";
pub const NO_SIGNAL: &str = "unknown_signal";
const BAD: &str = "bad_request";
pub const FAILED: &str = "failed";

type Line = Arc<str>;
type Peers = Arc<Mutex<Option<Vec<Peer>>>>;
pub type Said = Result<(), &'static str>;

struct Peer {
    id: usize,
    socket: TcpStream,
    lines: Option<SyncSender<Line>>,
    fresh: bool,
}

impl Peer {
    fn send(&mut self, lines: &[Line]) {
        if !lines.iter().all(|l| self.lines.as_ref().is_some_and(|tx| tx.try_send(l.clone()).is_ok())) {
            self.lines = None;
            platform::end_socket(&self.socket);
        }
    }
}

#[derive(Debug, PartialEq)]
struct Reply {
    choices: Vec<String>,
    text: String,
}

#[derive(Debug, PartialEq)]
enum What {
    Permission { request: String, allow: bool },
    Answer { request: String, answers: Vec<Reply> },
    Open,
    Run { signal: String, text: String },
}

pub struct Act {
    pub chat: String,
    what: What,
    said: Sender<Said>,
}

impl Act {
    pub fn opens(&self) -> bool {
        self.what == What::Open
    }

    pub fn signal(&self) -> Option<(&str, &str)> {
        if let What::Run { signal, text } = &self.what { Some((signal, text)) } else { None }
    }

    pub fn answer(&self, said: Said) {
        _ = self.said.send(said);
    }
}

struct Told {
    mark: u64,
    status: Status,
    at: u64,
    chat: Value,
}

type Plans = (usize, Option<Usage>, BTreeMap<String, Option<Usage>>, BTreeMap<String, Limits>);

pub struct Channel {
    port: u16,
    token: String,
    file: PathBuf,
    peers: Peers,
    acts: Receiver<Act>,
    told: HashMap<String, Told>,
    plans: Option<Plans>,
}

fn line(v: &Value) -> Line {
    format!("{v}\n").into()
}

fn save(file: &Path, text: &str) -> io::Result<()> {
    let part = file.with_extension("part");
    file.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    _ = std::fs::remove_file(&part);
    let written = platform::private_file(&part).and_then(|mut f| f.write_all(text.as_bytes()));
    written.and_then(|()| std::fs::rename(&part, file)).inspect_err(|_| _ = std::fs::remove_file(&part))
}

impl Channel {
    pub fn start(dir: &Path, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Channel> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let (port, token, file) = (listener.local_addr()?.port(), crate::calls::random(), dir.join(FILE));
        let (peers, (tx, acts), wake) = (Peers::new(Mutex::new(Some(Vec::new()))), mpsc::channel(), Arc::new(wake));
        save(&file, &json!({"v": VERSION, "port": port, "token": token, "pid": std::process::id()}).to_string())?;
        let (open, key) = (peers.clone(), token.clone());
        std::thread::spawn(move || {
            for (id, socket) in listener.incoming().flatten().enumerate() {
                let Ok(twin) = socket.try_clone() else { continue };
                match &mut *lock(&open) {
                    None => return,
                    Some(all) if all.len() >= MOST_OPEN => continue,
                    Some(all) => all.push(Peer { id, socket: twin, lines: None, fresh: false }),
                }
                let (peers, key, tx, wake) = (open.clone(), key.clone(), tx.clone(), wake.clone());
                std::thread::spawn(move || {
                    serve(id, &socket, &peers, &key, &tx, &*wake);
                    platform::end_socket(&socket);
                    lock(&peers).iter_mut().for_each(|all| all.retain(|p| p.id != id));
                });
            }
        });
        Ok(Channel { port, token, file, peers, acts, told: HashMap::new(), plans: None })
    }

    pub fn asked(&self) -> Vec<Act> {
        self.acts.try_iter().collect()
    }

    pub fn publish(&mut self, store: &Store) {
        let mut open = lock(&self.peers);
        let mut peers: Vec<&mut Peer> = open.iter_mut().flatten().filter(|p| p.lines.is_some()).collect();
        if peers.is_empty() {
            self.told.clear();
            self.plans = None;
            return;
        }
        let (listed, mut news) = (listed(store), Vec::new());
        for &(a, asks) in &listed {
            let status = if asks.is_some() { Status::NeedsPermission } else { a.status };
            let (mark, old) = (mark(a, asks, status), self.told.get(&a.id));
            if old.is_some_and(|t| t.mark == mark) {
                continue;
            }
            let at = old.filter(|t| t.status == status).map_or_else(|| asks.unwrap_or(a).since.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()), |t| t.at);
            let chat = chat(a, asks, status, at);
            news.push(line(&json!({"type": "chat", "chat": chat})));
            self.told.insert(a.id.clone(), Told { mark, status, at, chat });
        }
        if self.told.len() > listed.len() {
            self.told.retain(|id, _| {
                let here = listed.iter().any(|l| l.0.id == *id);
                if !here {
                    news.push(line(&json!({"type": "gone", "id": id})));
                }
                here
            });
        }
        let stamp = privacy::stamp();
        if !self.plans.as_ref().is_some_and(|(s, usage, usages, limits)| (*s, usage, usages, limits) == (stamp, &store.usage, &store.usages, &store.limits)) {
            self.plans = Some((stamp, store.usage, store.usages.clone(), store.limits.clone()));
            news.push(line(&json!({"type": "limits", "limits": limits(store)})));
        }
        if peers.iter().any(|p| p.fresh) {
            let whole = snapshot(listed.iter().filter_map(|l| self.told.get(&l.0.id)).map(|t| &t.chat), limits(store));
            peers.iter_mut().filter(|p| p.fresh).for_each(|p| p.send(&whole));
        }
        for p in peers {
            if !std::mem::take(&mut p.fresh) {
                p.send(&news);
            }
        }
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        let open = lock(&self.peers).take();
        open.iter().flatten().for_each(|p| platform::end_socket(&p.socket));
        _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_secs(1));
        if std::fs::read_to_string(&self.file).is_ok_and(|t| t.contains(&self.token)) {
            _ = std::fs::remove_file(&self.file);
        }
    }
}

fn read(input: &mut BufReader<&TcpStream>, by: Option<Instant>) -> Option<Vec<u8>> {
    let mut line = Vec::new();
    loop {
        let left = by.map(|t| t.saturating_duration_since(Instant::now()));
        input.get_ref().set_read_timeout(left).ok()?;
        let part = input.fill_buf().ok()?;
        let end = part.iter().position(|b| *b == b'\n');
        let n = end.map_or(part.len(), |i| i + 1);
        if n == 0 || line.len() + n > LINE {
            return None;
        }
        line.extend_from_slice(&part[..n]);
        input.consume(n);
        if end.is_some() {
            return Some(line);
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && std::hint::black_box(a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y))) == 0
}

fn serve(id: usize, socket: &TcpStream, peers: &Peers, token: &str, acts: &Sender<Act>, wake: &dyn Fn()) -> Option<()> {
    let mut input = BufReader::new(socket);
    let hello: Value = serde_json::from_slice(&read(&mut input, Some(Instant::now() + HELLO))?).ok()?;
    if hello["v"] != VERSION || hello["type"] != "hello" || !same(hello["token"].as_str()?, token) {
        return None;
    }
    let (tx, rx) = mpsc::sync_channel::<Line>(QUEUE);
    let mut out = socket.try_clone().ok()?;
    out.set_write_timeout(Some(STUCK)).ok()?;
    _ = out.set_nodelay(true);
    {
        let mut open = lock(peers);
        let all = open.as_mut()?;
        if all.iter().filter(|p| p.lines.is_some()).count() >= MOST_CLIENTS {
            return None;
        }
        let me = all.iter_mut().find(|p| p.id == id)?;
        (me.lines, me.fresh) = (Some(tx.clone()), true);
    }
    std::thread::spawn(move || {
        _ = rx.into_iter().try_for_each(|l| out.write_all(l.as_bytes()));
        platform::end_socket(&out);
    });
    wake();
    while let Some(line) = read(&mut input, None) {
        let msg: Value = serde_json::from_slice(&line).unwrap_or_default();
        let id = Some(&msg["id"]).filter(|i| i.is_i64() || i.is_u64());
        let said = match id.and_then(|_| act(&msg)) {
            Some((chat, what)) => {
                let (said, answer) = mpsc::channel();
                acts.send(Act { chat, what, said }).ok()?;
                wake();
                answer.recv().ok()?
            }
            None => Err(BAD),
        };
        let mut result = json!({"type": "result", "id": id, "ok": said.is_ok()});
        if let Err(e) = said {
            result["error"] = e.into();
        }
        tx.try_send(self::line(&result)).ok()?;
    }
    None
}

fn act(msg: &Value) -> Option<(String, What)> {
    let text = |k: &str| msg[k].as_str().map(String::from);
    let what = match msg["type"].as_str()? {
        "permission" => What::Permission { request: text("request")?, allow: msg["allow"].as_bool()? },
        "answer" => What::Answer { request: text("request")?, answers: msg["answers"].as_array()?.iter().map(reply).collect::<Option<_>>()? },
        "open" => What::Open,
        "run" => return Some((String::new(), What::Run { signal: text("signal")?, text: text("text").unwrap_or_default() })),
        _ => return None,
    };
    Some((text("chat")?, what))
}

fn reply(v: &Value) -> Option<Reply> {
    let choices = v["choices"].as_array()?.iter().map(|c| c.as_str().map(String::from)).collect::<Option<_>>()?;
    let text = if v["text"].is_null() { "" } else { v["text"].as_str()?.trim() };
    Some(Reply { choices, text: text.into() })
}

fn served(a: &Agent) -> bool {
    a.parent.is_none() && a.source == Source::Spawned
}

fn listed(store: &Store) -> Vec<(&Agent, Option<&Agent>)> {
    let mut asking: HashMap<&str, &Agent> = HashMap::new();
    for a in store.agents.iter().filter(|a| a.pending_permission.is_some()) {
        let first = asking.entry(crate::root_of(store, &a.id)).or_insert(a);
        if a.parent.is_none() {
            *first = a;
        }
    }
    let mut all: Vec<_> = store.agents.iter().filter(|a| served(a)).map(|a| (a, asking.get(a.id.as_str()).copied())).collect();
    all.sort_by_key(|(a, asks)| (asks.is_none() && !a.busy(), Reverse(a.since)));
    all.truncate(MOST_CHATS);
    all
}

fn mark(a: &Agent, asks: Option<&Agent>, status: Status) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    let request = asks.and_then(|b| b.pending_permission.as_ref()).map(request);
    (&a.title, &a.model, &a.home, session(a), status as u8, request, privacy::stamp()).hash(&mut h);
    h.finish()
}

fn session(a: &Agent) -> Option<String> {
    match crate::agents::acp::provider(&a.model) {
        Some(_) if !crate::local::is(&a.model) => crate::agents::acp::session(&a.id),
        _ => Some(a.id.clone()),
    }
}

fn chat(a: &Agent, asks: Option<&Agent>, status: Status, at: u64) -> Value {
    let provider = if crate::local::is(&a.model) { crate::local::ID } else { crate::agents::acp::provider(&a.model).map_or(accounts::CLAUDE, |p| p.0.id) };
    let mut chat = json!({
        "id": a.id,
        "title": inspect::short(&privacy::agent(a), 200),
        "project": config::folder_shown(&a.home).unwrap_or_default(),
        "provider": provider,
        "session": session(a),
        "model": crate::ui::bar::model_label(&a.model),
        "status": status.label().replace(' ', "_"),
        "changed_at": at,
        "pending": asks.and_then(|b| b.pending_permission.as_ref()).map(pending),
    });
    if chat.to_string().len() > LINE / 2 {
        chat["pending"]["questions"] = json!([]);
    }
    chat
}

fn snapshot<'a>(chats: impl Iterator<Item = &'a Value>, limits: Value) -> Vec<Line> {
    let (mut size, mut fit, mut later) = (limits.to_string().len() + 100, Vec::new(), Vec::new());
    for chat in chats {
        size += chat.to_string().len() + 1;
        match size < LINE {
            true => fit.push(chat),
            false => later.push(line(&json!({"type": "chat", "chat": chat}))),
        }
    }
    later.insert(0, line(&json!({"v": VERSION, "type": "snapshot", "chats": fit, "limits": limits})));
    later
}

fn limits(store: &Store) -> Value {
    let claude = store.usage.map(|u| (accounts::CLAUDE, u)).into_iter().chain(store.usages.iter().filter_map(|(k, u)| Some((k.as_str(), (*u)?))));
    let claude = claude.map(|(k, u)| (k, [("5h", Some(u.five_hour)), ("7d", Some(u.seven_day)), ("Fable", u.fable)].into_iter().filter_map(|(l, w)| Some((l.to_string(), w?))).collect::<Limits>()));
    let all = claude.chain(store.limits.iter().map(|(k, l)| (k.as_str(), l.clone())));
    let row = |(key, windows): (&str, Limits)| {
        let (provider, login) = accounts::split(key);
        let windows: Vec<Value> = windows.iter().map(|(label, w)| json!({"label": label, "used": w.used.clamp(0.0, 1.0), "resets_at": Some(w.resets_at).filter(|t| *t > 0)})).collect();
        json!({"provider": provider, "login": login.map_or("".into(), privacy::account), "windows": windows})
    };
    all.map(row).collect()
}

fn question(p: &Permission) -> bool {
    matches!(p.tool.as_str(), "AskUserQuestion" | "Elicitation")
}

fn request(p: &Permission) -> String {
    match p.tool == "AskUserQuestion" && !p.tool_use.is_empty() {
        true => p.tool_use.clone(),
        false => format!("{}.{}", p.request_id, p.tool_use),
    }
}

fn shown(v: &Value, most: usize) -> String {
    inspect::middle(&privacy::shown(v.as_str().unwrap_or_default()), most)
}

fn options(q: &Value) -> &[Value] {
    q["options"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn pending(p: &Permission) -> Value {
    if !question(p) {
        let what = match p.tool.as_str() {
            "ExitPlanMode" => "Has a plan ready for review".into(),
            _ => inspect::target(&p.input).unwrap_or_else(|| p.description.clone()),
        };
        return json!({"request": request(p), "kind": "permission", "tool": inspect::short(&p.tool, 100), "summary": shown(&what.into(), 300), "questions": []});
    }
    let option = |o: &Value| json!({"label": shown(&o["label"], 200), "description": shown(&o["description"], 300)});
    let ask = |q: &Value| json!({"question": shown(&q["question"], 1000), "header": shown(&q["header"], 100), "multi": q["multiSelect"] == true, "options": options(q).iter().map(option).collect::<Vec<_>>()});
    json!({"request": request(p), "kind": "question", "tool": "", "summary": "", "questions": ask::questions(p).iter().map(ask).collect::<Vec<_>>()})
}

fn pick(options: &[Value], label: &str) -> Option<usize> {
    let named = options.iter().position(|o| o["label"] == label);
    let mut seen = options.iter().enumerate().filter(|(_, o)| shown(&o["label"], 200) == label).map(|(k, _)| k);
    named.or_else(|| seen.next().filter(|_| seen.next().is_none()))
}

fn answered(p: &Permission, replies: &[Reply]) -> Option<Value> {
    let (questions, mut asked) = (ask::questions(p), ask::Asked::default());
    if questions.len() != replies.len() {
        return None;
    }
    for (q, r) in questions.iter().zip(replies) {
        let options = options(q);
        let mut picks = r.choices.iter().map(|c| pick(options, c)).collect::<Option<Vec<_>>>()?;
        if !r.text.is_empty() {
            picks.push(options.len());
        }
        let closed = matches!(q["kind"].as_str(), Some("confirm" | "boolean"));
        if (picks.len() > 1 && q["multiSelect"] != true) || (closed && !r.text.is_empty()) {
            return None;
        }
        asked.picks.push(picks);
        asked.other.push(r.text.clone());
    }
    if p.tool == "Elicitation" { crate::ui::bar::elicit(p, &asked).ok() } else { ask::answers(p, &asked) }
}

pub fn asker<'a>(store: &'a Store, act: &Act) -> Result<&'a Agent, &'static str> {
    let chat = store.get(&act.chat).filter(|a| served(a)).ok_or(UNKNOWN)?;
    let (What::Permission { request: wanted, .. } | What::Answer { request: wanted, .. }) = &act.what else { return Ok(chat) };
    let asks = |a: &&Agent| a.pending_permission.as_ref().is_some_and(|p| request(p) == *wanted) && crate::root_of(store, &a.id) == act.chat;
    store.agents.iter().find(asks).ok_or(STALE)
}

pub fn response(a: &Agent, act: &Act) -> Result<Value, &'static str> {
    let p = a.pending_permission.as_ref().ok_or(STALE)?;
    match &act.what {
        What::Permission { allow, .. } if !question(p) => Ok(match (p.tool == "ExitPlanMode", allow) {
            (true, true) => ask::approve(p, "default"),
            (true, false) => ask::deny("Keep planning."),
            _ => driver::verdict(p, *allow, None),
        }),
        What::Answer { answers, .. } if question(p) => answered(p, answers).ok_or(BAD),
        _ => Err(BAD),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentEvent as E, Window};
    use std::io::Read;

    const SOON: Duration = Duration::from_secs(10);

    struct Client(BufReader<TcpStream>);

    impl Client {
        fn dial(c: &Channel) -> Client {
            let s = TcpStream::connect((Ipv4Addr::LOCALHOST, c.port)).unwrap();
            s.set_read_timeout(Some(SOON)).unwrap();
            Client(BufReader::new(s))
        }

        fn say(&mut self, text: &str) {
            _ = self.0.get_ref().write_all(text.as_bytes());
        }

        fn hello(&mut self, token: &str) {
            self.say(&format!("{}\n", json!({"v": 1, "type": "hello", "token": token, "client": "test"})));
        }

        fn hear(&mut self) -> Value {
            let mut line = String::new();
            self.0.read_line(&mut line).unwrap();
            assert!(line.len() <= LINE, "a line of {} bytes", line.len());
            serde_json::from_str(&line).unwrap()
        }

        fn result(&mut self) -> Value {
            loop {
                let v = self.hear();
                if v["type"] == "result" {
                    return v;
                }
            }
        }

        fn closed(&mut self) -> bool {
            let mut rest = Vec::new();
            let ended = self.0.read_to_end(&mut rest);
            rest.is_empty() && !ended.is_err_and(|e| matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
        }
    }

    struct Nova {
        channel: Channel,
        woken: Receiver<()>,
        store: Store,
        sent: Vec<Value>,
    }

    impl Nova {
        fn new(name: &str) -> Nova {
            let (tx, woken) = mpsc::channel();
            Nova { channel: Channel::start(&dir(name), move || _ = tx.send(())).unwrap(), woken, store: Store::default(), sent: Vec::new() }
        }

        fn join(&mut self) -> (Client, Value) {
            let mut c = Client::dial(&self.channel);
            c.hello(&self.channel.token);
            self.woken.recv_timeout(SOON).unwrap();
            self.channel.publish(&self.store);
            let first = c.hear();
            (c, first)
        }

        fn add(&mut self, id: &str) {
            self.store.apply(id, E::Init { source: Source::Spawned, folder: format!("/work/{id}").into(), model: "claude-opus-5-5".into(), mode: "manual".into() });
            self.store.apply(id, E::Title(format!("Chat {id}")));
        }

        fn ask(&mut self, id: &str, request: &str, tool: &str, input: Value) {
            let p = Permission { request_id: request.into(), tool: tool.into(), description: "about".into(), input, tool_use: format!("t-{request}"), suggestions: Value::Null };
            self.store.apply(id, E::Permission(Some(p)));
        }

        fn turn(&mut self) {
            self.woken.recv_timeout(SOON).unwrap();
            for act in self.channel.asked() {
                act.answer(asker(&self.store, &act).map(|a| a.id.clone()).and_then(|id| {
                    if !act.opens() {
                        self.sent.push(response(self.store.get(&id).unwrap(), &act)?);
                        self.store.apply(&id, E::Permission(None));
                    }
                    Ok(())
                }));
            }
            self.channel.publish(&self.store);
        }

        fn tell(&mut self, c: &mut Client, msg: Value) -> String {
            c.say(&format!("{msg}\n"));
            self.turn();
            let r = c.result();
            assert_eq!(r["id"], msg["id"]);
            if r["ok"] == true { "ok".into() } else { r["error"].as_str().unwrap().into() }
        }
    }

    fn dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("nova-channel-{}-{name}", std::process::id()))
    }

    fn questions() -> Value {
        json!({"questions": [
            {"question": "Which one?", "header": "Pick", "multiSelect": false, "options": [{"label": "A", "description": "first"}, {"label": "B"}]},
            {"question": "Which ones?", "header": "Many", "multiSelect": true, "options": [{"label": "C"}, {"label": "D"}]},
        ]})
    }

    #[test]
    fn only_a_program_with_the_token_gets_in() {
        let nova = Nova::new("token");
        let file = dir("token").join(FILE);
        let found: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!((&found["v"], &found["port"], &found["token"], &found["pid"]), (&json!(1), &json!(nova.channel.port), &json!(nova.channel.token), &json!(std::process::id())));
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions()) & 0o777, 0o600);
        #[cfg(windows)]
        {
            let said = String::from_utf8_lossy(&std::process::Command::new("icacls").arg(&file).output().unwrap().stdout).into_owned();
            assert_eq!((said.matches(":(").count(), said.matches(":(F)").count()), (1, 1), "only the signed-in user, nothing from the folder: {said}");
        }
        let token = &nova.channel.token;
        let web = format!("POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://example.com\r\n\r\n{}\n", json!({"v": 1, "type": "hello", "token": token}));
        let other = json!({"v": 2, "type": "hello", "token": token}).to_string() + "\n";
        let first = json!({"v": 1, "type": "open", "token": token, "id": 1, "chat": "a"}).to_string() + "\n";
        let long = " ".repeat(LINE) + &json!({"v": 1, "type": "hello", "token": token}).to_string() + "\n";
        for text in [web, other, first, long, "GET / HTTP/1.1\r\n\r\n".into(), "\n".into()] {
            let mut c = Client::dial(&nova.channel);
            c.say(&text);
            assert!(c.closed(), "{}", &text[..text.len().min(80)]);
        }
        for wrong in ["", "guess", &token[1..], &token.replace(&token[..1], "x")] {
            let mut c = Client::dial(&nova.channel);
            c.hello(wrong);
            assert!(c.closed());
        }
        assert!(nova.woken.try_recv().is_err(), "none of them reaches Nova's own thread");
    }

    #[test]
    fn a_program_that_says_no_hello_is_closed() {
        let nova = Nova::new("silent");
        let (began, mut quiet, mut slow) = (Instant::now(), Client::dial(&nova.channel), Client::dial(&nova.channel));
        while began.elapsed() < HELLO + Duration::from_secs(1) {
            slow.say("{");
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(quiet.closed() && slow.closed());
        assert!(lock(&nova.channel.peers).as_ref().unwrap().is_empty(), "and leaves nothing behind");
    }

    #[test]
    fn clients_get_the_whole_list_and_then_each_change() {
        let mut nova = Nova::new("pushes");
        nova.add("a");
        nova.add("b");
        nova.store.apply("terminal", E::Init { source: Source::External, folder: "/work/x".into(), model: "claude-opus-5-5".into(), mode: "manual".into() });
        nova.store.apply("a", E::Subagent { id: "helper".into(), title: "t".into(), model: None });
        nova.store.limits.insert("codex/Work".into(), vec![("5h".into(), Window { used: 0.34, resets_at: 0 })]);
        let ((mut one, first), (mut two, second)) = (nova.join(), nova.join());
        assert_eq!(first, second);
        assert_eq!((&first["v"], &first["type"], first["chats"].as_array().unwrap().len()), (&json!(1), &json!("snapshot"), 2), "no subagent and no session of a terminal");
        assert_eq!(first["limits"], json!([{"provider": "codex", "login": "Work", "windows": [{"label": "5h", "used": 0.34, "resets_at": null}]}]));
        let a = first["chats"].as_array().unwrap().iter().find(|c| c["id"] == "a").unwrap();
        assert_eq!([&a["title"], &a["project"], &a["provider"], &a["session"], &a["status"], &a["pending"]], [&json!("Chat a"), &json!("a"), &json!("claude"), &json!("a"), &json!("waiting"), &Value::Null]);
        nova.channel.publish(&nova.store);
        nova.ask("helper", "r1", "Bash", json!({"command": "npm test\nnpm run lint"}));
        nova.channel.publish(&nova.store);
        let push = one.hear();
        assert_eq!(push, two.hear(), "nothing is sent when nothing changed, and both hear a change");
        assert_eq!((&push["type"], &push["chat"]["id"], &push["chat"]["status"]), (&json!("chat"), &json!("a"), &json!("needs_permission")), "a subagent asks through its chat");
        assert_eq!(push["chat"]["pending"], json!({"request": "r1.t-r1", "kind": "permission", "tool": "Bash", "summary": "npm test ↵ npm run lint", "questions": []}));
        nova.store.agents.retain(|x| x.id != "b");
        nova.store.usage = Some(Usage { five_hour: Window { used: 1.2, resets_at: 50 }, seven_day: Window { used: 0.5, resets_at: 60 }, fable: None, credits: None });
        nova.channel.publish(&nova.store);
        assert_eq!(one.hear(), json!({"type": "gone", "id": "b"}));
        assert_eq!(one.hear()["limits"][0], json!({"provider": "claude", "login": "", "windows": [{"label": "5h", "used": 1.0, "resets_at": 50}, {"label": "7d", "used": 0.5, "resets_at": 60}]}));
        let (mut three, _) = nova.join();
        let _four = nova.join();
        let mut five = Client::dial(&nova.channel);
        five.hello(&nova.channel.token);
        assert!(five.closed(), "one more than the most there may be");
        assert_eq!(nova.tell(&mut three, json!({"type": "open", "id": 1, "chat": "a"})), "ok");
    }

    #[test]
    fn a_chat_that_is_opened_keeps_the_time_of_its_last_change() {
        let mut nova = Nova::new("time");
        nova.add("a");
        nova.store.agents[0].since = UNIX_EPOCH + Duration::from_secs(1000);
        let (mut c, first) = nova.join();
        assert_eq!(first["chats"][0]["changed_at"], 1000);
        nova.store.touch("a");
        nova.store.apply("a", E::Title("New".into()));
        nova.channel.publish(&nova.store);
        assert_eq!(c.hear()["chat"]["changed_at"], 1000);
        nova.store.apply("a", E::Status(Status::Working));
        nova.channel.publish(&nova.store);
        assert!(c.hear()["chat"]["changed_at"].as_u64().unwrap() > 1000);
    }

    #[test]
    fn another_provider_session_is_sent_once_known_and_when_it_changes() {
        let mut nova = Nova::new("session");
        nova.store.apply("session-test", E::Init { source: Source::Spawned, folder: "/work/c".into(), model: "codex:gpt-6".into(), mode: "manual".into() });
        let (mut c, first) = nova.join();
        assert_eq!([&first["chats"][0]["provider"], &first["chats"][0]["session"]], [&json!("codex"), &Value::Null]);
        for sid in ["thread-1", "thread-2"] {
            crate::agents::acp::remember("session-test", sid);
            nova.channel.publish(&nova.store);
            assert_eq!(c.hear()["chat"]["session"], sid);
        }
    }

    #[test]
    fn an_answer_reaches_only_the_request_it_was_given_for() {
        let mut nova = Nova::new("stale");
        nova.add("a");
        nova.add("b");
        nova.ask("a", "acp-1", "Bash", json!({"command": "ls"}));
        let ((mut one, _), (mut two, _)) = (nova.join(), nova.join());
        let allow = |chat: &str, request: &str| json!({"type": "permission", "id": 7, "chat": chat, "request": request, "allow": true});
        assert_eq!(nova.tell(&mut one, allow("b", "acp-1.t-acp-1")), "stale", "another chat's request");
        assert_eq!(nova.tell(&mut one, allow("nope", "acp-1.t-acp-1")), "unknown_chat");
        assert_eq!(nova.tell(&mut one, allow("a", "acp-1.t-acp-1")), "ok");
        assert_eq!(nova.sent.pop().unwrap(), json!({"behavior": "allow", "updatedInput": {"command": "ls"}}));
        assert_eq!(nova.tell(&mut two, allow("a", "acp-1.t-acp-1")), "stale", "the other client is too late");
        nova.ask("a", "acp-2", "Bash", json!({"command": "rm -r x"}));
        assert_eq!(nova.tell(&mut two, allow("a", "acp-1.t-acp-1")), "stale", "and never answers the next request");
        nova.store.apply("a", E::Permission(None));
        let p = Permission { request_id: "acp-1".into(), tool: "Bash".into(), description: String::new(), input: json!({"command": "rm -r y"}), tool_use: "t-new".into(), suggestions: Value::Null };
        nova.store.apply("a", E::Permission(Some(p)));
        assert_eq!(nova.tell(&mut two, allow("a", "acp-1.t-acp-1")), "stale", "a restarted agent counts its requests from one again");
        assert!(nova.sent.is_empty() && nova.store.get("a").unwrap().pending_permission.is_some());
        assert_eq!(nova.tell(&mut two, json!({"type": "permission", "id": 8, "chat": "a", "request": "acp-1.t-new", "allow": false})), "ok");
        assert_eq!(nova.sent.pop().unwrap()["behavior"], "deny");
        for bad in [json!({"type": "permission", "id": 9, "chat": "a", "request": "x"}), json!({"type": "nope", "id": 9}), json!({"type": "open", "id": "9", "chat": "a"}), json!([1])] {
            one.say(&format!("{bad}\n"));
            assert_eq!(one.result()["error"], "bad_request", "{bad}");
        }
    }

    #[test]
    fn a_question_is_answered_with_its_own_choices() {
        let mut nova = Nova::new("question");
        nova.add("a");
        let early = Permission { request_id: String::new(), tool: "AskUserQuestion".into(), description: String::new(), input: questions(), tool_use: "t-q1".into(), suggestions: Value::Null };
        nova.store.apply("a", E::Permission(Some(early)));
        let (mut c, first) = nova.join();
        let pending = &first["chats"][0]["pending"];
        assert_eq!((&pending["kind"], &pending["questions"][0]), (&json!("question"), &json!({"question": "Which one?", "header": "Pick", "multi": false, "options": [{"label": "A", "description": "first"}, {"label": "B", "description": ""}]})));
        nova.ask("a", "q1", "AskUserQuestion", questions());
        let answer = |answers: Value| json!({"type": "answer", "id": 1, "chat": "a", "request": "t-q1", "answers": answers});
        let said = |choices: &[&str], text: Option<&str>| json!({"choices": choices, "text": text});
        for bad in [json!([]), json!([said(&["A"], None)]), json!([said(&["A"], None), said(&[], None)]), json!([said(&["A", "B"], None), said(&["C"], None)]), json!([said(&["Z"], None), said(&["C"], None)])] {
            assert_eq!(nova.tell(&mut c, answer(bad.clone())), "bad_request", "{bad}");
        }
        assert_eq!(nova.tell(&mut c, json!({"type": "permission", "id": 2, "chat": "a", "request": "t-q1", "allow": true})), "bad_request");
        assert_eq!(nova.tell(&mut c, answer(json!([said(&[], Some(" neither ")), said(&["D", "C"], None)]))), "ok");
        assert_eq!(nova.sent.pop().unwrap()["updatedInput"]["answers"], json!({"Which one?": "neither", "Which ones?": "D, C"}));
        nova.ask("a", "e", "Elicitation", json!({"questions": [{"question": "Go on?", "kind": "confirm", "options": [{"label": "Accept"}, {"label": "Decline"}]}]}));
        let answer = |reply: Value| json!({"type": "answer", "id": 3, "chat": "a", "request": "e.t-e", "answers": [reply]});
        assert_eq!(nova.tell(&mut c, answer(said(&[], Some("no")))), "bad_request", "typed text is not a yes");
        assert_eq!(nova.tell(&mut c, answer(said(&["Decline"], None))), "ok");
        assert_eq!(nova.sent.pop().unwrap(), ask::declined());
    }

    #[test]
    fn a_client_that_leaves_or_never_reads_does_not_hold_nova_up() {
        let mut nova = Nova::new("stuck");
        (0..10).for_each(|i| nova.add(&format!("c{i}")));
        let ((mut reads, _), (stuck, _), (left, _)) = (nova.join(), nova.join(), nova.join());
        drop(left);
        let heard = std::thread::spawn(move || {
            let mut n = 0;
            while reads.hear()["chat"]["title"] != "end" {
                n += 1;
            }
            n
        });
        let wide: Vec<Value> = (0..4).map(|q| json!({"question": format!("{q}{}", "x".repeat(900)), "options": (0..4).map(|o| json!({"label": o.to_string(), "description": "y".repeat(300)})).collect::<Vec<_>>()})).collect();
        let (began, mut worst, mut rounds) = (Instant::now(), Duration::ZERO, 0);
        while lock(&nova.channel.peers).as_ref().unwrap().len() > 1 {
            rounds += 1;
            (0..10).for_each(|i| _ = nova.store.apply(&format!("c{i}"), E::Permission(None)));
            (0..10).for_each(|i| nova.ask(&format!("c{i}"), &format!("r{rounds}"), "AskUserQuestion", json!({"questions": wide})));
            let at = Instant::now();
            nova.channel.publish(&nova.store);
            worst = worst.max(at.elapsed());
            assert!(began.elapsed() < Duration::from_secs(60), "the stuck client is still there");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(worst < Duration::from_secs(1), "one round took {worst:?}");
        nova.store.apply("c0", E::Title("end".into()));
        nova.channel.publish(&nova.store);
        assert!(heard.join().unwrap() >= rounds * 10, "the client that reads missed nothing");
        drop(stuck);
    }

    #[test]
    fn a_line_that_is_too_long_ends_the_connection() {
        let mut nova = Nova::new("long");
        let (mut c, _) = nova.join();
        c.say(&"x".repeat(LINE + 1));
        assert!(c.closed());
    }

    #[test]
    fn switching_it_off_ends_every_connection_and_the_next_token_is_new() {
        let mut nova = Nova::new("off");
        nova.add("a");
        let ((mut one, _), mut silent) = (nova.join(), Client::dial(&nova.channel));
        let (file, port, token) = (dir("off").join(FILE), nova.channel.port, nova.channel.token.clone());
        one.say(&format!("{}\n", json!({"type": "open", "id": 1, "chat": "a"})));
        nova.woken.recv_timeout(SOON).unwrap();
        let (at, threads) = (Instant::now(), nova.channel.peers.clone());
        drop(nova);
        while Arc::strong_count(&threads) > 1 {
            assert!(at.elapsed() < Duration::from_secs(3), "a thread still waits for a client that stays open");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(one.closed() && silent.closed() && at.elapsed() < Duration::from_secs(3));
        assert!(!file.exists() && TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_secs(3)).is_err());
        let (old, new) = (Nova::new("off"), Nova::new("off"));
        assert!(old.channel.token != token && new.channel.token != old.channel.token);
        drop(old);
        assert!(std::fs::read_to_string(&file).unwrap().contains(&new.channel.token), "a Nova that closes leaves the file of another one alone");
        drop(new);
        _ = std::fs::remove_dir_all(dir("off"));
    }

    #[test]
    fn a_long_list_is_sent_in_lines_that_fit() {
        let chats: Vec<Value> = (0..5).map(|i| json!({"id": i, "title": "x".repeat(LINE / 3)})).collect();
        let lines: Vec<Value> = snapshot(chats.iter(), json!([])).iter().map(|l| {
            assert!(l.len() <= LINE);
            serde_json::from_str(l).unwrap()
        }).collect();
        assert_eq!((lines.len(), lines[0]["chats"].as_array().unwrap().len()), (4, 2));
        assert!(lines[1..].iter().all(|l| l["type"] == "chat"));
        let mut nova = Nova::new("cap");
        (0..MOST_CHATS + 20).for_each(|i| nova.add(&i.to_string()));
        nova.store.agents[0].since = UNIX_EPOCH;
        nova.ask("0", "r", "Bash", json!({"command": "ls"}));
        assert_eq!((listed(&nova.store).len(), listed(&nova.store)[0].1.is_some()), (MOST_CHATS, true), "a chat that waits for you is never left out");
        let big = json!({"questions": [{"question": "q", "options": vec![json!({"label": "z".repeat(150)}); 900]}]});
        nova.ask("1", "e", "Elicitation", big);
        let row = chat(nova.store.get("1").unwrap(), nova.store.get("1"), Status::NeedsPermission, 0);
        assert_eq!((&row["pending"]["kind"], &row["pending"]["questions"]), (&json!("question"), &json!([])), "one too big to send can still be opened");
    }
}
