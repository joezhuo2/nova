pub mod overlap;
pub mod queue;
pub mod tree;

use crate::util::lock;
use crate::agents::relay::clean;
use crate::agents::{Agent, Source, Store};
use crate::config::{Config, Project};
use queue::{Place, Queue};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tree::{Ask, Item};

pub const JOIN: &str = "join_threads";
pub const CLEAN: &str = "clean_up";
pub const ALLOW: &str = "allow_merge";
pub const HEAVY: &str = "heavy";
pub const EDIT: &str = "edit_files";
pub const PLACES: u32 = 2;
const KEPT: usize = 2_000;
const PLAN_SECS: u64 = 60 * 60;
const LOOK_EVERY: Duration = Duration::from_secs(3);
const ENOUGH: f64 = 0.2;
const MOST_ALSO: usize = 200;
const BUILT: [&str; 14] = ["target", "node_modules", "dist", "build", "out", "coverage", "__pycache__", ".venv", "venv", ".next", ".turbo", ".cache", ".gradle", ".pytest_cache"];

pub fn tools(lead: bool) -> Vec<Value> {
    let text = |what: &str| json!({"type": "string", "description": what});
    let texts = |what: &str| json!({"type": "array", "items": {"type": "string"}, "description": what});
    let mut all = vec![
        json!({
            "name": HEAVY,
            "description": "One queue for heavy commands (builds, full test runs) of all chats on this PC: take a place before one, free it right after. It works by agreement, nothing is enforced.",
            "inputSchema": {"type": "object", "properties": {
                "do": {"type": "string", "enum": ["take", "free", "look"]},
                "what": text("For take: the command, in a few words"),
                "minutes": {"type": "integer", "minimum": 1, "maximum": queue::MOST_MINUTES, "description": format!("For take: the place frees itself after this long; default {}", queue::MINUTES)}
            }, "required": ["do"]}
        }),
        json!({
            "name": EDIT,
            "description": "Say which files you are about to edit when other chats work in the same repository. Chats that edit or announce the same file are warned, nothing is locked; it ends with your turn.",
            "inputSchema": {"type": "object", "properties": {"files": texts("File paths")}, "required": ["files"]}
        }),
    ];
    if lead {
        all.push(json!({
            "name": JOIN,
            "description": "Merge the commits of finished threads' worktrees into one combined branch in a worktree of its own, then run a test command there. A conflicting merge is undone and its files are named. Never touches the user's checkout, main or a remote.",
            "inputSchema": {"type": "object", "properties": {
                "chats": texts("Chat ids to join; default all your threads that are not working"),
                "test": text("Shell command that tests the project, run in the combined worktree (cmd on Windows, sh elsewhere); it waits for a place in the heavy queue")
            }}
        }));
        all.push(json!({
            "name": CLEAN,
            "description": "Remove the worktrees with every file git ignores in them, such as builds, test folders and .env files, and the branches of your resolved threads whose work is merged into the main branch. Without confirm it only lists what would go and what stays, with the reason.",
            "inputSchema": {"type": "object", "properties": {"confirm": texts("Exactly the ids the dry run listed as ready")}}
        }));
        all.push(json!({
            "name": ALLOW,
            "description": "Give your OK for Nova's auto-merge of a pull request at one commit while threads or checks are still open. A newer commit needs a new OK.",
            "inputSchema": {"type": "object", "properties": {"pull": {"type": "integer", "minimum": 1}, "commit": text("The commit you checked, at least 7 characters")}, "required": ["pull", "commit"]}
        }));
    }
    all
}

pub fn is(tool: &str) -> bool {
    open(tool) || slow(tool) || tool == ALLOW
}

pub fn open(tool: &str) -> bool {
    tool == HEAVY || tool == EDIT
}

pub fn slow(tool: &str) -> bool {
    tool == JOIN || tool == CLEAN
}

pub fn harmless(tool: &str, input: &Value) -> bool {
    let keys: &[&str] = if tool == HEAVY { &["do", "what", "minutes"] } else { &["files"] };
    input.as_object().is_some_and(|o| o.contains_key(keys[0]) && o.keys().all(|k| keys.contains(&k.as_str())))
}

fn level(id: &str) -> u8 {
    let id = id.to_lowercase();
    let has = |words: &[&str]| id.split(|c: char| !c.is_ascii_alphabetic()).any(|w| words.contains(&w));
    match () {
        _ if has(&["haiku", "mini", "nano", "flash", "luna", "lite", "small", "low"]) => 0,
        _ if has(&["opus", "fable", "astra", "pro", "max", "ultra", "high"]) => 2,
        _ => 1,
    }
}

pub fn difficulty(word: &str) -> Result<u8, String> {
    ["easy", "medium", "hard"].iter().position(|d| d.eq_ignore_ascii_case(word.trim())).map(|i| i as u8).ok_or_else(|| format!("{word} is not a difficulty: use easy, medium or hard"))
}

pub fn suggest(want: u8, choices: &[(String, String)], left: &dyn Fn(&str) -> Option<f64>) -> Option<String> {
    let fits: Vec<_> = choices.iter().map(|c| (c, level(&c.1).abs_diff(want), left(&c.1))).collect();
    let first = |near: u8| fits.iter().find(|f| f.1 == near && f.2.is_some_and(|l| l >= ENOUGH)).or_else(|| fits.iter().find(|f| f.1 == near && f.2.is_none()));
    let most = || fits.iter().filter(|f| f.2.is_some_and(|l| l > 0.0)).max_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    let ((name, id), _, left) = first(0).or_else(|| first(1)).or_else(most)?;
    let room = left.map_or("how much of its plan is left is not known".into(), |l| format!("{:.0}% of its plan is left", l * 100.0));
    Some(format!("{name} ({id}), {room}"))
}

pub fn left(store: &Store, c: &Config, model: &str, now: u64) -> Option<f64> {
    if crate::local::is(model) {
        return Some(1.0);
    }
    let key = c.login_key(model);
    let room = |w: &crate::agents::Window| if w.resets_at > 0 && w.resets_at <= now { 1.0 } else { 1.0 - w.used };
    let least = |all: Vec<f64>| all.into_iter().reduce(f64::min).map(|l| l.clamp(0.0, 1.0));
    match crate::agents::acp::provider(model) {
        Some(_) => least(store.limits.get(&key)?.iter().map(|l| room(&l.1)).collect()),
        None => {
            let u = store.usage_of(&key)?;
            least([Some(u.five_hour), Some(u.seven_day), u.fable.filter(|_| model.contains("fable"))].iter().flatten().map(room).collect())
        }
    }
}

#[derive(Default)]
struct Told {
    file: Option<PathBuf>,
    seen: Vec<String>,
    trees: HashMap<String, PathBuf>,
}

impl Told {
    fn load(file: Option<PathBuf>) -> Told {
        let v: Value = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let seen = v["seen"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect();
        let trees = v["trees"].as_object().into_iter().flatten().filter_map(|(k, p)| Some((k.clone(), PathBuf::from(p.as_str()?)))).collect();
        Told { file, seen, trees }
    }

    fn save(&self) {
        let trees: serde_json::Map<String, Value> = self.trees.iter().map(|(k, p)| (k.clone(), p.to_string_lossy().into())).collect();
        if let Some(f) = &self.file {
            crate::config::save_whole(f, &json!({"seen": self.seen, "trees": trees}).to_string());
        }
    }

    fn has(&self, chat: &str, key: &str) -> bool {
        self.seen.iter().any(|s| s == key || s.strip_suffix(chat).and_then(|s| s.strip_suffix('>')) == Some(key))
    }

    fn mark(&mut self, chat: &str, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        self.seen.extend(keys.iter().map(|k| format!("{k}>{chat}")));
        let over = self.seen.len().saturating_sub(KEPT);
        self.seen.drain(..over);
        self.save();
    }
}

type Hits = (String, String, Vec<(String, String)>);

#[derive(Default)]
pub struct Shared {
    queue: Mutex<Option<Queue>>,
    pub list: Mutex<(Vec<Place>, Option<Instant>)>,
    waiting: Mutex<(HashSet<String>, bool)>,
    places: AtomicUsize,
    news: Mutex<Vec<(String, String)>>,
    turns: Mutex<HashSet<String>>,
    found: Mutex<Vec<Hits>>,
}

fn dir() -> Option<PathBuf> {
    crate::config::own_file("joint")
}

impl Shared {
    fn with<T>(&self, act: impl FnOnce(&Queue, usize, u64) -> Result<(T, Vec<Place>), String>) -> Result<(T, Vec<Place>), String> {
        let mut q = lock(&self.queue);
        if q.is_none() {
            *q = Some(Queue::open(&dir().ok_or("Nova has no settings folder for its queue")?)?);
        }
        let q = q.as_ref().ok_or("Nova has no queue")?;
        let (out, list) = act(q, self.places.load(Ordering::Relaxed), crate::util::now())?;
        *lock(&self.list) = (list.clone(), Some(Instant::now()));
        Ok((out, list))
    }

    pub fn look(self: &Arc<Self>) {
        let mut l = lock(&self.list);
        if l.1.is_some_and(|t| t.elapsed() < LOOK_EVERY) || dir().is_none_or(|d| !d.join("heavy.json").exists()) {
            return;
        }
        l.1 = Some(Instant::now());
        let me = self.clone();
        std::thread::spawn(move || _ = me.with(|q, places, now| q.with(places, now, |_| ())));
    }

    fn free(&self, chats: &[String]) -> Result<bool, String> {
        lock(&self.waiting).0.retain(|c| !chats.contains(c));
        lock(&self.turns).retain(|c| !chats.contains(c));
        self.with(|q, places, now| q.free(chats, places, now)).map(|r| r.0)
    }

    pub fn in_line(&self, chat: &str) -> bool {
        self.waiting.try_lock().map_or(true, |w| w.0.contains(chat)) || lock(&self.turns).contains(chat)
    }

    fn watch(self: &Arc<Self>, chat: &str, wake: impl Fn() + Send + 'static) {
        let mut w = lock(&self.waiting);
        w.0.insert(chat.into());
        if std::mem::replace(&mut w.1, true) {
            return;
        }
        drop(w);
        let me = self.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let mut w = lock(&me.waiting);
                let seen = me.with(|q, places, now| q.with(places, now, |_| ()));
                if let Ok((_, list)) = seen {
                    let had = w.0.len();
                    w.0.retain(|c| match queue::ahead(&list, c) {
                        Some(0) => {
                            lock(&me.turns).insert(c.clone());
                            false
                        }
                        Some(_) => true,
                        None => {
                            lock(&me.turns).insert(c.clone());
                            false
                        }
                    });
                    if w.0.len() < had {
                        wake();
                    }
                }
                if w.0.is_empty() {
                    w.1 = false;
                    return;
                }
            }
        });
    }

    fn turn(&self, chat: &str) {
        let said = match self.with(|q, places, now| q.renew(chat, places, now)) {
            Ok((Some(p), _)) => format!("It is your turn for: {}. The place frees itself in {} minutes; free it with heavy when the command ends.", p.what, p.limit / 60),
            _ => "Your place in the heavy queue ran out before you could be told. Take a new one if you still need it.".into(),
        };
        lock(&self.news).push((chat.into(), said));
    }

    fn rename(&self, from: &str, to: &str) {
        let mut waiting = lock(&self.waiting);
        _ = self.with(|q, places, now| q.rename(from, to, places, now));
        if waiting.0.remove(from) {
            waiting.0.insert(to.into());
        }
        let mut turns = lock(&self.turns);
        if turns.remove(from) {
            turns.insert(to.into());
        }
    }

    fn hold(&self, chat: &str, title: &str, what: &str) -> Option<String> {
        let key = format!("{chat}#join");
        let had = self.with(|q, places, now| q.with(places, now, |l| l.iter().any(|p| p.chat == chat && p.began > 0))).is_ok_and(|r| r.0);
        if had || self.with(|q, places, now| q.take(&key, title, what, queue::MOST_MINUTES, places, now).map(|l| ((), l))).is_err() {
            return None;
        }
        while queue::ahead(&lock(&self.list).0.clone(), &key).is_some_and(|n| n > 0) {
            std::thread::sleep(Duration::from_secs(2));
            _ = self.with(|q, places, now| q.with(places, now, |_| ()));
        }
        Some(key)
    }
}

struct Plan {
    chat: String,
    root: PathBuf,
    file: String,
    at: u64,
}

#[derive(Default)]
pub struct Joint {
    pub shared: Arc<Shared>,
    told: Option<Told>,
    plans: Vec<Plan>,
    notes: Vec<Note>,
    approved: HashSet<(String, String)>,
    asked: HashSet<String>,
    steps: HashMap<String, (u32, bool, usize)>,
}

struct Note {
    chat: String,
    text: String,
    keys: Vec<String>,
}

pub struct Gate {
    home: PathBuf,
    lead: Option<String>,
    open: Vec<(String, Option<String>)>,
    pending: bool,
}

impl Gate {
    pub fn waits(&self, home: &Path, head: &str) -> Option<Vec<String>> {
        if self.home != home {
            return Some(Vec::new());
        }
        if self.pending {
            return None;
        }
        let own = self.lead.as_deref().is_none_or(|b| b == head);
        Some(self.open.iter().filter(|t| own || t.1.as_deref() == Some(head)).map(|t| t.0.clone()).collect())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Crew {
    pub roots: Vec<PathBuf>,
    pub threads: Vec<(PathBuf, String, bool)>,
    pub held: Vec<(PathBuf, String)>,
}

impl Crew {
    pub fn check(&self) -> Vec<Item> {
        let real = |p: &Path| p.ancestors().find_map(|d| Some(d.canonicalize().ok()?.join(p.strip_prefix(d).ok()?))).unwrap_or_else(|| p.into());
        let place = |all: &[(PathBuf, String, bool)]| all.iter().map(|t| (real(&t.0), t.1.clone(), t.2)).collect::<Vec<_>>();
        let (threads, held) = (place(&self.threads), self.held.iter().map(|h| (real(&h.0), &h.1)).collect::<Vec<_>>());
        let mut out: Vec<Item> = Vec::new();
        for root in &self.roots {
            let all = tree::run(root, &["worktree", "list", "--porcelain"]).map_or(Vec::new(), |s| crate::agents::git::linked_trees(&s));
            for t in all.iter().filter(|t| t.path.parent().is_some_and(|p| real(p) == real(&tree::trees(root)))) {
                let path = real(&t.path);
                let own: Vec<_> = threads.iter().filter(|o| o.0.starts_with(&path)).collect();
                if own.is_empty() || !own.iter().all(|o| o.2) || out.iter().any(|i| i.ask.path == t.path) {
                    continue;
                }
                let held = held.iter().find(|h| h.0.starts_with(&path)).map(|h| format!("the chat \"{}\" still works there", h.1));
                out.push(tree::verify(&Ask { root: root.clone(), path: t.path.clone(), title: own[0].1.clone(), held }));
            }
        }
        out
    }
}

pub fn told(items: &[Item]) -> String {
    let (keep, go): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|i| i.keep.is_some());
    let row = |i: &&Item| {
        let (made, own): (Vec<&String>, Vec<&String>) = i.also.iter().partition(|f| BUILT.iter().any(|b| f.rsplit('/').next() == Some(b)));
        let shown: Vec<String> = own.into_iter().chain(made).take(MOST_ALSO).map(|f| clean(f, 200)).collect();
        let more = i.also.len() - shown.len();
        let also = if shown.is_empty() { String::new() } else { format!(", with its ignored {}{}", shown.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }) };
        format!("- {} ({}): worktree{}{also}", i.key(), clean(&i.ask.title, 60), i.branch.as_ref().map_or(String::new(), |b| format!(" and branch {b}")))
    };
    let kept = |i: &&Item| format!("- {} ({}): {}", tree::name(&i.ask.path), clean(&i.ask.title, 60), i.keep.as_deref().unwrap_or_default());
    let list = |head: &str, rows: Vec<String>| if rows.is_empty() { format!("{head}: none") } else { format!("{head}:\n{}", rows.join("\n")) };
    format!("{}\n\n{}", list("Ready to remove", go.iter().map(row).collect()), list("Kept", keep.iter().map(kept).collect()))
}

pub fn sweep(crew: &Crew, confirm: Option<&[String]>) -> String {
    let items = crew.check();
    let mut ready: Vec<String> = items.iter().filter(|i| i.keep.is_none()).map(Item::key).collect();
    let Some(confirm) = confirm.filter(|c| !c.is_empty()) else { return format!("Dry run, nothing was removed. To remove the ready ones, call {CLEAN} again with confirm set to exactly their ids.\n\n{}", told(&items)) };
    let mut asked = confirm.to_vec();
    ready.sort();
    asked.sort();
    if ready != asked {
        return format!("Nothing was removed: confirm is not exactly the list that is ready now.\n\n{}", told(&items));
    }
    items.iter().filter(|i| i.keep.is_none()).map(|i| match tree::remove(i) {
        Ok(()) => format!("- {}: removed", i.key()),
        Err(e) => format!("- {}: {e}", i.key()),
    }).collect::<Vec<_>>().join("\n")
}

fn title_in(p: &Project, id: &str) -> String {
    p.threads.iter().find(|t| t.id == id).map_or_else(|| if p.coordinator == id { format!("Coordinator: {}", p.name) } else { String::new() }, |t| t.title.clone())
}

impl Joint {
    fn told(&mut self) -> &mut Told {
        self.told.get_or_insert_with(|| Told::load(dir().map(|d| d.join("told.json"))))
    }

    fn note(&mut self, chat: &str, text: String, keys: Vec<String>) {
        self.notes.push(Note { chat: chat.into(), text, keys });
    }

    fn untold(&mut self, chat: &str, key: &str) -> bool {
        !self.notes.iter().any(|n| n.chat == chat && n.keys.iter().any(|k| k == key)) && !self.told().has(chat, key)
    }

    pub fn approve(&mut self, chat: &str, tool: &str, input: &Value) {
        if let Some(test) = input["test"].as_str().filter(|_| tool.strip_prefix("mcp__").and_then(|t| t.strip_prefix(crate::calls::NAME)).and_then(|t| t.strip_prefix("__")) == Some(JOIN)) {
            self.approved.insert((chat.into(), test.trim().into()));
        }
    }

    pub fn remember(&mut self, id: &str, folder: &Path) {
        if folder.components().any(|c| c.as_os_str() == "worktrees") {
            let told = self.told();
            told.trees.insert(id.into(), folder.into());
            told.save();
        }
    }

    pub fn follow(&mut self, from: &str, to: &str) {
        self.plans.iter_mut().filter(|p| p.chat == from).for_each(|p| p.chat = to.into());
        self.notes.iter_mut().filter(|n| n.chat == from).for_each(|n| n.chat = to.into());
        if self.asked.remove(from) {
            self.asked.insert(to.into());
            let (shared, from, to) = (self.shared.clone(), from.to_string(), to.to_string());
            std::thread::spawn(move || shared.rename(&from, &to));
        }
        let told = self.told();
        if let Some(path) = told.trees.remove(from) {
            told.trees.insert(to.into(), path);
            told.save();
        }
    }

    pub fn crew(&mut self, c: &Config, store: &Store, live: &dyn Fn(&str) -> bool, lead: Option<&str>) -> Crew {
        let known = &self.told().trees;
        let mut out = Crew::default();
        let shown = |id: &str, title: &str| if lead.is_some() { title.to_string() } else { crate::privacy::chat(id, title).into_owned() };
        let mine = |p: &&Project| crate::remote::split(&p.folder).is_none() && !crate::config::in_wsl(&p.folder) && lead.is_none_or(|l| p.coordinator == l);
        for p in c.projects.iter().filter(mine) {
            let root = overlap::top(&crate::config::home_of(&p.folder)).unwrap_or_else(|| p.folder.clone());
            let place = |id: &str| store.get(id).map(|a| a.folder.clone()).or_else(|| known.get(id).cloned());
            out.threads.extend(p.threads.iter().filter_map(|t| Some((place(&t.id)?, shown(&t.id, &t.title), t.resolved))));
            if !p.threads.is_empty() {
                out.threads.push((tree::joined_at(&root, &p.name), format!("Combined branch of {}", if lead.is_some() { p.name.clone() } else { crate::privacy::project(&p.name).into_owned() }), p.threads.iter().all(|t| t.resolved)));
            }
            let before = tree::joined_before(&root, &p.name);
            if !p.threads.is_empty() && !c.projects.iter().any(|o| tree::joined_at(&root, &o.name) == before || (o.name != p.name && tree::joined_before(&root, &o.name) == before)) {
                out.threads.push((before, format!("Older combined branch of {}", if lead.is_some() { p.name.clone() } else { crate::privacy::project(&p.name).into_owned() }), p.threads.iter().all(|t| t.resolved)));
            }
            if !out.roots.contains(&root) {
                out.roots.push(root);
            }
        }
        let there = |a: &&Agent| a.parent.is_none() && (a.busy() || live(&a.id) || (a.source == Source::External && a.ended.is_none()));
        out.held = store.agents.iter().filter(there).map(|a| (a.folder.clone(), shown(&a.id, &clean(&a.title, 60)))).collect();
        out
    }
}

fn worktree_chat(a: &Agent) -> Option<PathBuf> {
    if a.parent.is_some() || crate::remote::split(&a.folder).is_some() || crate::config::in_wsl(&a.folder) { None } else { overlap::top(&a.folder) }
}

fn listed(args: &Value, key: &str) -> Vec<String> {
    args[key].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect()
}

type Joining = (PathBuf, PathBuf, String, Vec<tree::Part>, Vec<(String, String)>);

impl crate::State {
    fn waker(&self) -> impl Fn() + Send + 'static {
        let proxy = self.proxy.clone();
        move || _ = proxy.send_event(crate::UserEvent::Lines)
    }

    pub fn joint_call(&mut self, c: crate::calls::Call) {
        let ran = c.args["test"].as_str().map(str::trim).filter(|t| c.tool == JOIN && !t.is_empty()).map(String::from);
        let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
        let screened = ran.as_ref().and_then(|t| match crate::rules::screen(&self.shell.rules, &json!({"tool_name": "Bash", "input": {"command": t}}), &folder) {
            crate::rules::Screen::Deny(rule, _) => Some(format!("Denied by the Nova rule {rule}.")),
            _ => None,
        });
        let agreed = ran.as_ref().is_some_and(|t| self.shell.joint.approved.remove(&(c.caller.clone(), t.clone())));
        let asks = ran.as_ref().filter(|_| !agreed).and_then(|t| {
            let (verdict, rule) = crate::rules::decide(&self.shell.rules, &crate::rules::request("Bash", &json!({"command": t}), None, &folder)?, &folder)?;
            (verdict == crate::rules::Verdict::Ask).then(|| format!("The Nova rule {} asks the user before this test runs, and nobody was asked: join without a test and run it in the combined worktree yourself.", rule.pattern))
        });
        let screened = screened.or(asks);
        let lead = self.shell.config.projects.iter().position(|p| p.coordinator == c.caller);
        let refused = self.denied(&c).or(screened).or_else(|| match (open(&c.tool), lead) {
            _ if self.demo => Some("The demo runs no commands and changes no files".into()),
            (false, None) => Some("Only the coordinator of a Nova project can use this".into()),
            _ => None,
        });
        if let Some(why) = refused {
            _ = c.reply.send(Err(why));
            return;
        }
        let said = match c.tool.as_str() {
            HEAVY => return self.heavy(c),
            JOIN => match self.parts(&c, lead.unwrap_or_default()) {
                Ok((root, from, project, parts, left)) => {
                    let (shared, wake, title) = (self.shell.joint.shared.clone(), self.waker(), format!("Combined branch of {project}"));
                    std::thread::spawn(move || {
                        let mut held = None;
                        let done = tree::join(&root, &from, &project, &parts, ran.as_deref(), || held = shared.hold(&c.caller, &title, ran.as_deref().unwrap_or_default()));
                        held.into_iter().for_each(|h| _ = shared.free(&[h]));
                        let told = done.map(|mut d| {
                            d.left.extend(left);
                            d.told()
                        });
                        let late = told.clone().unwrap_or_else(|e| format!("Joining the threads failed: {e}"));
                        if c.reply.send(told).is_err() {
                            lock(&shared.news).push((c.caller, late));
                            wake();
                        }
                    });
                    return;
                }
                Err(e) => Err(e),
            },
            CLEAN => {
                let live = |id: &str| self.drivers.iter().any(|d| d.id == id);
                let crew = self.shell.joint.crew(&self.shell.config, &self.store, &live, Some(&c.caller));
                let (shared, wake) = (self.shell.joint.shared.clone(), self.waker());
                std::thread::spawn(move || {
                    let confirm = listed(&c.args, "confirm");
                    let told = sweep(&crew, Some(&confirm));
                    if c.reply.send(Ok(told.clone())).is_err() {
                        lock(&shared.news).push((c.caller, told));
                        wake();
                    }
                });
                return;
            }
            ALLOW => match (c.args["pull"].as_u64(), c.args["commit"].as_str().map(|s| s.trim().to_lowercase())) {
                (Some(n), Some(sha)) if (7..=64).contains(&sha.len()) && sha.bytes().all(|b| b.is_ascii_hexdigit()) => {
                    self.shell.pilot.allow(n, &sha);
                    Ok(format!("Auto-merge no longer waits for you on #{n} at {}. Its checks and reviews must still pass, and a newer commit needs a new OK.", tree::short(&sha)))
                }
                _ => Err("Give the number of the pull request and at least 7 characters of the commit".into()),
            },
            _ => self.announce(&c.caller, &c.args),
        };
        _ = c.reply.send(said);
    }

    fn heavy(&mut self, c: crate::calls::Call) {
        let what = clean(c.args["what"].as_str().unwrap_or_default(), 120);
        let act = c.args["do"].as_str().unwrap_or_default().to_string();
        if !["take", "free", "look"].contains(&act.as_str()) || (act == "take" && what.is_empty()) {
            _ = c.reply.send(Err("Set do to take (with what), free or look".into()));
            return;
        }
        if act == "take" {
            self.shell.joint.asked.insert(c.caller.clone());
        }
        let title = self.named(&c.caller);
        let (shared, wake) = (self.shell.joint.shared.clone(), self.waker());
        std::thread::spawn(move || {
            let minutes = c.args["minutes"].as_u64().unwrap_or(queue::MINUTES);
            let row = |p: &Place| format!("- {} ({}): {}", clean(&p.title, 60), p.what, if p.began > 0 { "running" } else { "waiting" });
            let said = match act.as_str() {
                "take" => shared.with(|q, places, now| q.take(&c.caller, &title, &what, minutes, places, now).map(|l| ((), l))).map(|(_, list)| match queue::ahead(&list, &c.caller) {
                    Some(0) => {
                        lock(&shared.turns).remove(&c.caller);
                        format!("Go: you hold a place for {} minutes at most. Free it as soon as the command ends.", list.iter().find(|p| p.chat == c.caller).map_or(0, |p| p.minutes_left(crate::util::now())))
                    }
                    at => {
                        shared.watch(&c.caller, wake);
                        format!("Wait: you are number {} in line. Do other work or end your turn: Nova messages you when it is your turn, so do not poll.", at.unwrap_or(1))
                    }
                }),
                "free" => shared.free(&[c.caller.clone()]).map(|had| if had { "Your place is free".into() } else { "You held no place".into() }),
                _ => shared.with(|q, places, now| q.with(places, now, |_| ())).map(|(_, l)| if l.is_empty() { "Nothing runs and nothing waits".into() } else { l.iter().map(row).collect::<Vec<_>>().join("\n") }),
            };
            _ = c.reply.send(said);
        });
    }

    fn parts(&self, c: &crate::calls::Call, lead: usize) -> Result<Joining, String> {
        let p = &self.shell.config.projects[lead];
        let from = overlap::top(&p.folder).filter(|_| crate::remote::split(&p.folder).is_none()).ok_or("The project's folder is not a git repository on this PC")?;
        let root = crate::config::home_of(&from);
        let named = listed(&c.args, "chats");
        let (mut parts, mut left): (Vec<tree::Part>, Vec<(String, String)>) = Default::default();
        if let Some(id) = named.iter().find(|id| !p.threads.iter().any(|t| t.id == **id)) {
            return Err(format!("{id} is not a thread of your project"));
        }
        for t in p.threads.iter().filter(|t| named.is_empty() || named.contains(&t.id)) {
            let Some(a) = self.store.get(&t.id) else {
                if named.is_empty() {
                    continue;
                }
                return Err(format!("Chat {} is not loaded in Nova: use read_reply on it first", t.id));
            };
            if a.busy() && !named.is_empty() {
                return Err(format!("Chat {} is still working: join it when its turn ends", t.id));
            }
            if let Some(folder) = worktree_chat(a).filter(|f| !a.busy() && *f != root && !parts.iter().any(|p| p.folder == *f)) {
                parts.push(tree::Part { title: t.title.clone(), folder });
            } else if !named.is_empty() {
                left.push((clean(&t.title, 60), "it has no worktree of its own".into()));
            }
        }
        if parts.is_empty() { Err("None of your threads has finished work in a worktree of its own".into()) } else { Ok((root, from, p.name.clone(), parts, left)) }
    }

    fn mates(&self, a: &Agent, root: &Path) -> Vec<(String, PathBuf)> {
        let c = &self.shell.config;
        let open = |id: &str| !c.project_of(id).is_some_and(|p| p.threads.iter().any(|t| t.id == id && t.resolved));
        let live = |b: &&Agent| b.id != a.id && open(&b.id) && self.drivers.iter().any(|d| d.id == b.id);
        self.store.agents.iter().filter(live).filter_map(|b| Some((b.id.clone(), worktree_chat(b)?))).filter(|b| crate::config::home_of(&b.1) == root).collect()
    }

    fn led(&self, id: &str) -> bool {
        self.store.called.contains_key(id) || self.shell.config.project_of(id).is_some()
    }

    fn named(&self, id: &str) -> String {
        let own = self.shell.config.project_of(id).map(|p| title_in(p, id)).filter(|t| !t.is_empty());
        clean(&own.or_else(|| self.store.get(id).map(|a| a.title.clone())).unwrap_or_default(), 60)
    }

    fn warn_editor(&mut self, chat: &str, other: &str, file: &str) {
        let key = format!("edit:{chat}:{other}:{file}");
        if self.led(chat) && self.store.get(chat).is_some_and(Agent::busy) && self.shell.joint.untold(chat, &key) {
            let text = format!("\"{}\" is about to edit {file}, which you edit too. Nothing is locked: keep your change to that file small, or agree through the coordinator.", self.named(other));
            self.shell.joint.note(chat, text, vec![key]);
        }
    }

    fn announce(&mut self, caller: &str, args: &Value) -> Result<String, String> {
        let a = self.store.get(caller).cloned().ok_or("Your chat is gone from Nova")?;
        let top = worktree_chat(&a).ok_or("Your folder is not in a git repository on this PC")?;
        let (root, now) = (crate::config::home_of(&top), crate::util::now());
        let files: Vec<String> = listed(args, "files").iter().take(100).filter_map(|f| overlap::inside(&a.folder, f)).collect();
        if files.is_empty() {
            return Err("Give the paths of files inside your repository".into());
        }
        let plans = &mut self.shell.joint.plans;
        plans.retain(|p| now < p.at + PLAN_SECS && !(p.chat == caller && files.contains(&p.file)));
        let mut hits: Vec<(String, String)> = plans.iter().filter(|p| p.chat != caller && p.root == root && files.contains(&p.file)).map(|p| (p.chat.clone(), p.file.clone())).collect();
        plans.extend(files.iter().map(|f| Plan { chat: caller.into(), root: root.clone(), file: f.clone(), at: now }));
        for (id, _) in self.mates(&a, &root) {
            hits.extend(self.touched(&id).into_iter().filter(|f| files.contains(f)).map(|f| (id.clone(), f)));
        }
        hits.sort();
        hits.dedup();
        let said: Vec<String> = hits.iter().map(|(id, f)| format!("- {f}: \"{}\"", self.named(id))).collect();
        hits.iter().for_each(|(id, f)| self.warn_editor(id, caller, f));
        Ok(match said.is_empty() {
            true => format!("Noted {} until your turn ends. Nobody else edits them now.", files.join(", ")),
            false => format!("Noted, and be careful: others edit or announced the same files. Nothing is locked.\n{}", said.join("\n")),
        })
    }

    fn touched(&self, id: &str) -> Vec<String> {
        let Some((a, top)) = self.store.get(id).and_then(|a| Some((a, worktree_chat(a)?))) else { return Vec::new() };
        let top = overlap::spelled(&top.to_string_lossy());
        let rel = |f: &String| overlap::spelled(f).strip_prefix(top.trim_end_matches('/')).and_then(|r| r.strip_prefix('/')).map(String::from);
        a.files.keys().filter_map(rel).collect()
    }

    fn look_for_overlaps(&self, id: &str) {
        let Some((a, top)) = self.store.get(id).and_then(|a| Some((a, worktree_chat(a)?))) else { return };
        let mut others = self.mates(a, &crate::config::home_of(&top));
        let mut seen = HashSet::from([top.clone()]);
        others.retain(|o| !crate::calls::is_check(&self.named(&o.0)) && (self.led(id) || self.led(&o.0)) && seen.insert(o.1.clone()));
        let Some(dir) = dir().filter(|_| !others.is_empty() && !self.demo && !crate::calls::is_check(&self.named(id))) else { return };
        let (shared, wake, id) = (self.shell.joint.shared.clone(), self.waker(), id.to_string());
        std::thread::spawn(move || {
            for (other, path) in others {
                let hits = overlap::between(&dir, &top, &path);
                if !hits.is_empty() {
                    lock(&shared.found).push((id.clone(), other, hits));
                    wake();
                }
            }
        });
    }

    pub fn joint_turns(&mut self, fired: &[(String, crate::Alert)]) {
        for id in fired.iter().filter(|f| f.1 != crate::Alert::Permission).map(|f| f.0.clone()) {
            self.shell.joint.plans.retain(|p| p.chat != id);
            self.look_for_overlaps(&id);
        }
    }

    pub fn joint_tend(&mut self) {
        let shared = self.shell.joint.shared.clone();
        shared.places.store(self.shell.config.heavy_places.max(1) as usize, Ordering::Relaxed);
        let gone: Vec<String> = self.shell.joint.asked.iter().filter(|id| !self.drivers.iter().any(|d| d.id == **id) && !self.restarts.contains(id)).cloned().collect();
        if !gone.is_empty() {
            self.shell.joint.asked.retain(|id| !gone.contains(id));
            let shared = shared.clone();
            std::thread::spawn(move || _ = shared.free(&gone));
        }
        let (mut looks, mut edits) = (Vec::new(), Vec::new());
        let j = &mut self.shell.joint;
        for a in self.drivers.iter().filter_map(|d| self.store.get(&d.id)) {
            let s = j.steps.entry(a.id.clone()).or_insert((a.steps_total, false, a.files.len()));
            if s.0 != a.steps_total {
                let new = a.steps_total.saturating_sub(s.0) as usize;
                let commits = a.steps.iter().rev().take(new).any(|s| s.arg.contains("git") && ["commit", "merge", "cherry-pick", "rebase"].iter().any(|w| s.arg.contains(w)));
                if std::mem::replace(&mut s.1, commits) || (commits && new > 1) {
                    looks.push(a.id.clone());
                }
                s.0 = a.steps_total;
            }
            if s.2 != a.files.len() {
                s.2 = a.files.len();
                if j.plans.iter().any(|p| p.chat != a.id) {
                    edits.push(a.id.clone());
                }
            }
        }
        j.steps.retain(|id, _| self.drivers.iter().any(|d| d.id == *id));
        looks.iter().for_each(|id| self.look_for_overlaps(id));
        for id in edits {
            let Some(root) = self.store.get(&id).and_then(worktree_chat).map(|t| crate::config::home_of(&t)) else { continue };
            let (files, now) = (self.touched(&id), crate::util::now());
            let hits: Vec<(String, String)> = self.shell.joint.plans.iter().filter(|p| p.chat != id && p.root == root && now < p.at + PLAN_SECS && files.contains(&p.file)).map(|p| (p.chat.clone(), p.file.clone())).collect();
            hits.iter().for_each(|(by, f)| self.warn_editor(&id, by, f));
        }
        let news = std::mem::take(&mut *lock(&shared.news));
        self.shell.joint.notes.extend(news.into_iter().map(|(chat, text)| Note { chat, text, keys: Vec::new() }));
        let ready: Vec<String> = lock(&shared.turns).iter().filter(|c| self.free(c)).cloned().collect();
        for chat in ready {
            lock(&shared.turns).remove(&chat);
            let (shared, wake) = (shared.clone(), self.waker());
            std::thread::spawn(move || {
                shared.turn(&chat);
                wake();
            });
        }
        let found = std::mem::take(&mut *lock(&shared.found));
        for (a, b, hits) in found {
            self.warn_overlap(&a, &b, hits);
        }
    }

    fn warn_overlap(&mut self, a: &str, b: &str, hits: Vec<(String, String)>) {
        let pair = if a < b { format!("{a}:{b}") } else { format!("{b}:{a}") };
        let (one, two) = (self.named(a), self.named(b));
        let new = |joint: &mut Joint, chat: &str| {
            let fresh: Vec<(String, String)> = hits.iter().map(|(f, name)| (format!("same:{pair}:{f}:{name}"), format!("- {f}: {}", if name.is_empty() { "the same lines" } else { name }))).filter(|(key, _)| joint.untold(chat, key)).collect();
            let (keys, rows): (Vec<String>, Vec<String>) = fresh.into_iter().unzip();
            (!keys.is_empty()).then(|| (keys, rows.join("\n")))
        };
        for (chat, other) in [(a, &two), (b, &one)] {
            if let Some((keys, list)) = self.led(chat).then(|| new(&mut self.shell.joint, chat)).flatten() {
                self.shell.joint.note(chat, format!("\"{other}\" changed the same code in another worktree, so joining both may conflict:\n{list}\nIf your work is done, one line is enough as an answer."), keys);
            }
        }
        let leads: HashSet<String> = [a, b].iter().filter_map(|id| self.shell.config.project_of(id).map(|p| p.coordinator.clone())).filter(|l| !l.is_empty() && l != a && l != b).collect();
        for lead in leads {
            let Some((keys, list)) = new(&mut self.shell.joint, &lead) else { continue };
            self.shell.joint.note(&lead, format!("\"{one}\" and \"{two}\" changed the same code in two worktrees:\n{list}\nBoth were told."), keys);
        }
    }

    pub fn joint_notes(&mut self) {
        let mut due: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
        for n in std::mem::take(&mut self.shell.joint.notes) {
            if self.store.get(&n.chat).is_none() {
                continue;
            }
            if !self.free(&n.chat) {
                self.shell.joint.notes.push(n);
            } else if let Some(d) = due.iter_mut().find(|d| d.0 == n.chat) {
                d.1.push(n.text);
                d.2.extend(n.keys);
            } else {
                due.push((n.chat, vec![n.text], n.keys));
            }
        }
        for (chat, texts, keys) in due {
            if self.send_own(&chat, &format!("{}{}", crate::agents::relay::NOTE, texts.join("\n\n")), true).is_some() {
                self.shell.joint.told().mark(&chat, &keys);
            }
        }
        let live = |id: &str| self.drivers.iter().any(|d| d.id == id);
        let config = &self.shell.config;
        self.shell.joint.notes.retain(|n| live(&n.chat) || config.project_of(&n.chat).is_some_and(|p| p.coordinator == n.chat));
    }

    pub fn gates(&mut self) -> Vec<Gate> {
        let (store, s) = (&self.store, &mut self.shell);
        let mut out = Vec::new();
        for p in s.config.projects.iter().filter(|p| !p.coordinator.is_empty() && p.threads.iter().any(|t| !t.resolved)) {
            let repos = &mut s.repos;
            let mut pending = false;
            let mut branch = |id: &str| {
                let folder = &store.get(id)?.folder;
                let found = repos.get(folder);
                pending |= found.is_none() && repos.pending(folder);
                found.map(|r| r.branch)
            };
            let lead = branch(&p.coordinator);
            let open = p.threads.iter().filter(|t| !t.resolved).map(|t| (t.title.clone(), branch(&t.id))).collect();
            out.push(Gate { home: store.get(&p.coordinator).map_or_else(|| p.folder.clone(), |a| a.home.clone()), lead, open, pending });
        }
        out
    }

    pub fn tell_passed(&mut self) {
        let led: Vec<(String, String, PathBuf)> = self.shell.config.projects.iter().filter(|p| self.drivers.iter().any(|d| d.id == p.coordinator)).flat_map(|p| {
            let ids = std::iter::once(&p.coordinator).chain(p.threads.iter().filter(|t| !t.resolved).map(|t| &t.id));
            ids.filter_map(|id| Some((p.coordinator.clone(), id.clone(), self.store.get(id)?.folder.clone()))).collect::<Vec<_>>()
        }).collect();
        for (lead, id, folder) in led {
            let Some((pr, branch)) = self.shell.repos.get(&folder).and_then(|r| Some((r.pr?, r.branch))) else { continue };
            let key = format!("pass:{lead}:{}:{}", pr.number, pr.sha);
            if crate::pr::passed(&pr, &branch) && self.shell.joint.untold(&lead, &key) {
                let whose = if id == lead { String::new() } else { format!(" (\"{}\")", self.named(&id)) };
                self.shell.joint.note(&lead, format!("All checks passed on pull request #{}{whose} at commit {}.", pr.number, tree::short(&pr.sha)), vec![key]);
            }
        }
    }

    pub fn ask_merge(&mut self, id: &str, n: u64, sha: &str, waits: &[String]) {
        let home = self.store.get(id).map(|a| a.home.clone()).unwrap_or_default();
        let ours = self.shell.config.project_of(id).map(|p| p.coordinator.clone());
        let near = || self.shell.config.projects.iter().find(|p| !p.coordinator.is_empty() && self.store.get(&p.coordinator).is_some_and(|a| a.home == home)).map(|p| p.coordinator.clone());
        if let Some(lead) = ours.filter(|l| !l.is_empty()).or_else(near) {
            self.shell.joint.note(&lead, format!("Auto-merge of pull request #{n} at commit {} waits for your OK, because these are not finished: {}. Once you are sure, call {ALLOW} with this pull request and commit, or resolve them.", tree::short(sha), waits.iter().map(|w| clean(w, 60)).collect::<Vec<_>>().join(", ")), Vec::new());
        }
    }

    pub fn suggested(&self, c: &Config, want: u8) -> Option<String> {
        let now = crate::util::now();
        suggest(want, &c.model_choices(), &|m| left(&self.store, c, m, now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_suggested_by_difficulty_and_what_is_left_of_its_plan() {
        let all = [("Fable", "claude-fable-5-2"), ("Haiku", "claude-haiku-5-5"), ("Sonnet", "claude-sonnet-5-5"), ("Astra", "codex:gpt-6.3-astra"), ("Flash", "gemini:gemini-3-flash")].map(|(a, b)| (a.to_string(), b.to_string()));
        let pick = |want: &str, claude: Option<f64>, other: Option<f64>| suggest(difficulty(want).unwrap(), &all, &|m| if m.starts_with("claude") { claude } else { other }).map(|s| s.split(" (").next().unwrap().to_string());
        assert_eq!([pick("easy", Some(0.9), Some(0.9)), pick("medium", Some(0.9), Some(0.9)), pick("hard", Some(0.9), Some(0.9))], ["Haiku", "Sonnet", "Fable"].map(|s| Some(s.into())));
        assert_eq!((pick("hard", Some(0.05), Some(0.5)), pick("easy", Some(0.05), None)), (Some("Astra".into()), Some("Flash".into())), "a plan that is nearly used up gives way");
        assert_eq!(pick("hard", Some(0.1), Some(0.05)).as_deref(), Some("Sonnet"), "nothing has much left: the most there is");
        assert_eq!(pick("hard", Some(0.0), Some(0.0)), None);
        assert!(difficulty("tricky").is_err() && level("gpt-6-promax") == 1);
        let mut store = Store::default();
        store.limits.insert("codex".into(), vec![("7d".into(), crate::agents::Window { used: 0.7, resets_at: 0 }), ("5h".into(), crate::agents::Window { used: 1.0, resets_at: 50 })]);
        let now_left = left(&store, &Config::default(), "codex:gpt-6.3-astra", 100).unwrap();
        assert!((now_left - 0.3).abs() < 1e-9, "a window that has reset no longer counts");
    }

    #[test]
    fn auto_merge_waits_only_for_open_threads_that_belong_to_the_branch() {
        let gate = Gate { home: "work".into(), lead: Some("release".into()), open: vec![("Check: login".into(), Some("release".into())), ("Docs".into(), Some("worktree-docs".into()))], pending: false };
        let waits = |g: &Gate, home: &str, head: &str| g.waits(Path::new(home), head).unwrap();
        assert_eq!(waits(&gate, "work", "release"), ["Check: login", "Docs"], "everything the coordinator still has open feeds its own branch");
        assert_eq!(waits(&gate, "work", "worktree-docs"), ["Docs"]);
        assert!(waits(&gate, "work", "my-own").is_empty() && waits(&gate, "other", "release").is_empty());
        let gate = Gate { lead: None, ..gate };
        assert_eq!(waits(&gate, "work", "x").len(), 2, "an unknown branch waits rather than merges");
        assert_eq!(Gate { pending: true, ..gate }.waits(Path::new("work"), "x"), None, "nothing is merged before the branches are read");
    }

    #[test]
    fn a_warning_is_told_once_also_after_a_restart() {
        let file = std::env::temp_dir().join(format!("nova-told-{}.json", crate::agents::driver::uuid()));
        let mut told = Told::load(Some(file.clone()));
        told.trees.insert("a".into(), "/w/x".into());
        let (x, y) = ("same:a:b:src/a.rs:fn x", "same:a:b:src/a.rs:fn y");
        told.seen.push("old".into());
        assert!(!told.has("a", x));
        told.mark("a", &[x.into()]);
        assert!(told.has("a", x) && !told.has("b", x) && told.has("b", "old"), "each chat is told for itself");
        crate::config::finish_saves();
        let mut again = Told::load(Some(file.clone()));
        assert!(again.has("a", x) && !again.has("a", y) && again.trees.len() == 1);
        again.mark("a", &[]);
        _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_note_waits_unmarked_until_it_is_sent_and_is_not_queued_twice() {
        let mut j = Joint { told: Some(Told::default()), ..Joint::default() };
        assert!(j.untold("a", "k"));
        j.note("a", "text".into(), vec!["k".into()]);
        assert!(!j.untold("a", "k") && j.untold("b", "k"));
        j.notes.clear();
        assert!(j.untold("a", "k"), "a note that was never sent is made again");
        j.approve("a", "mcp__nova__join_threads", &json!({"test": " cargo test "}));
        j.approve("a", "Bash", &json!({"test": "x"}));
        assert_eq!(j.approved, HashSet::from([("a".to_string(), "cargo test".to_string())]));
    }

    #[test]
    fn a_turn_is_told_with_its_whole_time_and_a_lost_place_is_not_promised() {
        let dir = std::env::temp_dir().join(format!("nova-turn-{}", crate::agents::driver::uuid()));
        let shared = Shared { queue: Mutex::new(Some(Queue::open(&dir).unwrap())), places: AtomicUsize::new(1), ..Shared::default() };
        let now = crate::util::now();
        shared.with(|q, places, _| q.take("old", "A", "cargo test", 20, places, now - 19 * 60).map(|l| ((), l))).unwrap();
        lock(&shared.waiting).0.insert("old".into());
        assert!(shared.in_line("old") && !shared.in_line("new"));
        lock(&shared.waiting).0.clear();
        lock(&shared.turns).insert("old".into());
        shared.rename("old", "new");
        assert!(shared.in_line("new") && !shared.in_line("old"));
        shared.turn("new");
        shared.turn("gone");
        let news = std::mem::take(&mut *lock(&shared.news));
        assert!(news[0].1.contains("your turn for: cargo test") && news[0].1.contains("20 minutes") && news[1].1.contains("ran out"), "{news:?}");
        assert!(lock(&shared.list).0.iter().all(|p| p.minutes_left(now) >= 20));
        drop(shared);
        _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn every_ignored_file_that_would_go_is_named_or_counted() {
        let ask = Ask { root: "/r".into(), path: "/r/w".into(), title: "T".into(), held: None };
        let also = ["target", "web/node_modules"].into_iter().map(String::from).chain((0..250).map(|i| format!("f{i}"))).chain([".env".into()]).collect();
        let item = Item { ask, branch: None, sha: "abcdef01".into(), also, keep: None };
        let said = told(&[item.clone()]);
        assert!(said.contains("f0, f1") && said.contains("f199 and 53 more") && !said.contains("target"), "{said}");
        let said = told(&[Item { also: vec!["target".into(), ".env".into()], ..item }]);
        assert!(said.contains(".env, target"), "{said}");
    }

    #[test]
    fn only_a_coordinator_gets_the_tools_that_join_and_remove() {
        let names = |lead| tools(lead).iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!((names(false), names(true).len()), (vec![HEAVY.to_string(), EDIT.into()], 5));
        assert!(names(true).iter().all(|t| is(t)) && !is("start_chat"));
        assert!(harmless(HEAVY, &json!({"do": "take", "what": "cargo build"})) && !harmless(HEAVY, &json!({"what": "x"})) && !harmless(EDIT, &json!({"files": [], "command": "x"})));
    }
}
