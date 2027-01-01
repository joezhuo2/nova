use super::{Agent, AgentEvent, Source, Status, Store, fade_time};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::time::{Duration, Instant, SystemTime};

type Recent = Vec<(PathBuf, SystemTime, u64)>;
type Moves = HashMap<PathBuf, PathBuf>;
type Scan = (Option<Recent>, Vec<Value>, Moves);
type Folders = HashMap<PathBuf, (Option<SystemTime>, Recent)>;
type Tails = HashMap<PathBuf, (String, u64)>;
pub(super) type Loaded = (Vec<Agent>, Tails);

const STALL: Duration = Duration::from_secs(300);
// most transcripts handed to the loader thread at once, so little is read past a strand limit
const IN_FLIGHT: usize = 1024;
const ACTIVE: Duration = Duration::from_secs(600);
const FULL_SCAN: usize = 30;
const QUIET_SCAN: usize = 10;
const KEPT_WHOLE: usize = 8;
// how long one poll may spend reading transcripts it has not seen when no loader thread does it
const ADMIT_BUDGET: Duration = Duration::from_millis(30);

pub struct Watcher {
    pub home: PathBuf,
    tails: Tails,
    live: Vec<String>,
    scans: Option<Receiver<Scan>>,
    apart: Moves,
    compare: Option<Sender<Moves>>,
    running: Vec<Value>,
    turn: usize,
    recent: Recent,
    unsettled: bool,
    pub skip: Vec<String>,
    /// Most agents worth rebuilding from transcripts, 0 for all: the scene shows no more than this.
    pub limit: usize,
    /// Recent sessions left on disk because of `limit`.
    pub waiting: usize,
    scanned: usize,
    loader: Option<(Sender<(PathBuf, bool)>, Receiver<(PathBuf, Option<Loaded>)>)>,
    loading: HashSet<PathBuf>,
    wanted: HashSet<String>,
    quiet: HashMap<PathBuf, u64>,
    missing: HashSet<String>,
    used: Vec<String>,
    afar: HashMap<String, (Option<PathBuf>, u64)>,
    pictures: bool,
}

/// Whether the process still runs; `born` is when it started, so another process that got its number does not count.
#[cfg(windows)]
pub fn alive(pid: u32, born: Option<u64>) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    const SECOND: u64 = 10_000_000;
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return false;
    }
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    let timed = unsafe { GetProcessTimes(handle, &mut start, &mut end, &mut kernel, &mut user) } != 0;
    unsafe { CloseHandle(handle) };
    let start = u64::from(start.dwHighDateTime) << 32 | u64::from(start.dwLowDateTime);
    !timed || born.is_none_or(|b| b.abs_diff(start) < SECOND)
}

#[cfg(not(windows))]
pub fn alive(_pid: u32, _born: Option<u64>) -> bool {
    true
}

fn born(session: &Value) -> Option<u64> {
    let v = &session["procStart"];
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

const SHORT: u64 = 512 << 10;

fn weight(path: &Path) -> u64 {
    let subagents = fs::read_dir(path.with_extension("").join("subagents")).into_iter().flatten().flatten();
    fs::metadata(path).map_or(0, |m| m.len()) + subagents.filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum::<u64>()
}

fn first_ask(a: &Agent) -> String {
    a.asked.clone()
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn cwd_of(path: &Path) -> Option<PathBuf> {
    let lines = BufReader::new(fs::File::open(path).ok()?).lines().map_while(Result::ok).take(50);
    let cwd = |line: String| Some(serde_json::from_str::<Value>(&line).ok()?["cwd"].as_str()?.into());
    lines.filter_map(cwd).next()
}

fn running(home: &Path) -> Vec<Value> {
    let files = fs::read_dir(home.join("sessions")).into_iter().flatten().flatten().map(|e| e.path());
    let read = files.filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(|p| read_json(&p));
    read.filter(|s| s["pid"].as_u64().is_some_and(|pid| alive(pid as u32, born(s)))).collect()
}

pub fn processes(home: &Path) -> Vec<(String, u32, f64)> {
    running(home).iter().filter_map(|s| Some((s["sessionId"].as_str()?.to_string(), s["pid"].as_u64()? as u32, s["startedAt"].as_f64().map_or(f64::MAX, |ms| ms / 1000.0)))).collect()
}

fn transcripts(dir: &Path) -> Recent {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let found = files.filter_map(|file| {
        let name = file.file_name();
        name.to_str()?.strip_suffix(".jsonl").filter(|id| !id.starts_with("agent-"))?;
        let meta = file.metadata().ok()?;
        Some((file.path(), meta.modified().ok()?, meta.len()))
    });
    found.collect()
}

/// Which followed files are gone, or with `same` also one file with the listed one they are paired with.
fn moved(apart: &Moves, same: bool) -> Moves {
    let one = |from: &Path, to: &Path| fs::canonicalize(from).ok().is_some_and(|real| fs::canonicalize(to).is_ok_and(|other| other == real));
    apart.iter().filter(|(from, to)| matches!(from.try_exists(), Ok(false)) || (same && one(from, to))).map(|(from, to)| (from.clone(), to.clone())).collect()
}

fn scan(home: &Path, seen: &mut Folders, turn: Option<usize>) -> Option<Recent> {
    let now = SystemTime::now();
    let age = |t: &SystemTime| now.duration_since(*t).unwrap_or_default();
    let (mut folders, mut changed) = (Folders::new(), turn.is_none_or(|n| n.is_multiple_of(FULL_SCAN)));
    for (i, dir) in fs::read_dir(home.join("projects")).into_iter().flatten().flatten().enumerate() {
        let path = dir.path();
        let due = |every: usize| turn.is_none_or(|n| i % every == n % every);
        let written = || fs::metadata(&path).and_then(|m| m.modified()).ok();
        let before = seen.remove(&path);
        let known = before.as_ref().is_some_and(|(at, files)| !due(FULL_SCAN) && files.iter().all(|f| age(&f.1) > ACTIVE) && (!due(QUIET_SCAN) || *at == written()));
        let found = match before {
            Some(before) if known => before,
            before => {
                let found = (written(), transcripts(&path));
                changed |= before.is_none_or(|b| b.1 != found.1);
                found
            }
        };
        folders.insert(path, found);
    }
    changed |= !seen.is_empty();
    *seen = folders;
    if !changed {
        return None;
    }
    let mut recent: Recent = seen.values().flat_map(|f| &f.1).filter(|f| age(&f.1) < fade_time()).cloned().collect();
    recent.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut ids = HashSet::new();
    recent.retain(|f| ids.insert(f.0.file_name().map(std::ffi::OsStr::to_owned)));
    Some(recent)
}

fn own(path: &Path, id: &str) -> bool {
    path.file_stem().is_some_and(|s| s == id)
}

fn find(home: &Path, id: &str) -> Option<PathBuf> {
    fs::read_dir(home.join("projects")).ok()?.flatten().map(|dir| dir.path().join(format!("{id}.jsonl"))).find(|p| p.exists())
}

/// Rebuilds one session and its subagents from their transcripts, away from the live store.
pub(super) fn load(path: &Path, whole: bool) -> Option<Loaded> {
    let id = path.file_stem()?.to_str()?;
    let (mut store, mut watcher) = (Store::default(), Watcher { pictures: whole, ..Watcher::new(PathBuf::new()) });
    watcher.admit(&mut store, id, cwd_of(path)?);
    watcher.tails.insert(path.into(), (id.into(), 0));
    watcher.tail_session(&mut store, id);
    if !whole {
        store.agents.iter_mut().for_each(Agent::shed);
    }
    Some((store.agents, watcher.tails))
}

impl Watcher {
    pub fn new(home: PathBuf) -> Self {
        Watcher { home, tails: HashMap::new(), live: Vec::new(), scans: None, apart: Moves::new(), compare: None, running: Vec::new(), turn: 0, recent: Vec::new(), unsettled: false, skip: Vec::new(), limit: 0, scanned: 0, waiting: 0, loader: None, loading: HashSet::new(), wanted: HashSet::new(), quiet: HashMap::new(), missing: HashSet::new(), used: Vec::new(), afar: HashMap::new(), pictures: true }
    }

    /// Walks the project folders and reads old transcripts on threads of its own: a walk of hundreds of folders costs
    /// about 0.1 s and one long transcript more than that, too long for a frame.
    pub fn background(home: PathBuf) -> Self {
        let (tx, rx) = sync_channel(1);
        let (compare, pairs) = channel::<Moves>();
        let dir = home.clone();
        std::thread::spawn(move || {
            crate::platform::low_priority(false);
            let (mut seen, mut apart) = (Folders::new(), Moves::new());
            for n in 0usize.. {
                let list = scan(&dir, &mut seen, Some(n));
                let asked = pairs.try_iter().last().map(|new| apart = new).is_some();
                let same = asked || n.is_multiple_of(FULL_SCAN);
                let moves = if same || n.is_multiple_of(QUIET_SCAN) { moved(&apart, same) } else { Moves::new() };
                if tx.send((list, running(&dir), moves)).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        let (want, wanted) = channel::<(PathBuf, bool)>();
        let (done, loaded) = channel();
        let root = home.clone();
        std::thread::spawn(move || {
            crate::platform::low_priority(false);
            let (mut read, mut kept, mut queue) = (false, super::lean::Kept::open(&root), VecDeque::new());
            loop {
                queue.extend(wanted.try_iter());
                let first = queue.iter().position(|next: &(PathBuf, bool)| next.1).unwrap_or(0);
                let next = queue.remove(first).map_or_else(|| wanted.recv_timeout(Duration::from_secs(5)), Ok);
                let (path, whole) = match next {
                    Ok(next) => next,
                    Err(RecvTimeoutError::Timeout) => {
                        if std::mem::take(&mut read) {
                            kept.save();
                            crate::platform::trim_heap();
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                read = true;
                let placed = if path.parent() == Some(&root) { path.file_stem().and_then(|s| find(&root, s.to_str()?)) } else { Some(path.clone()) };
                let found = placed.and_then(|p| if whole { load(&p, true) } else { kept.load(&p) });
                if done.send((path, found)).is_err() {
                    break;
                }
            }
        });
        Watcher { scans: Some(rx), compare: Some(compare), loader: Some((want, loaded)), ..Watcher::new(home) }
    }

    pub fn poll(&mut self, store: &mut Store) {
        let _step = crate::stall::step("chat files");
        let mut live = Vec::new();
        let news = match &self.scans {
            Some(scans) => scans.try_iter().reduce(|old, new| (new.0.or(old.0), new.1, old.2.into_iter().chain(new.2).collect())),
            None => Some((scan(&self.home, &mut Folders::new(), None), running(&self.home), Moves::new())),
        };
        let mut scanned = news.is_some() && (self.unsettled || self.limit != self.scanned);
        if let Some((recent, running, moves)) = news {
            self.running = running;
            scanned |= self.rename(&moves);
            if let Some(recent) = recent {
                (self.recent, scanned) = (recent, true);
            }
        }
        self.turn += 1;
        scanned |= self.take_loaded(store);
        if scanned {
            self.follow();
        }
        let running = std::mem::take(&mut self.running);
        for session in &running {
            let Some(id) = session["sessionId"].as_str() else { continue };
            if store.get(id).is_some_and(|a| a.source == Source::Spawned) || self.skip.iter().any(|s| s == id) {
                continue;
            }
            if store.get(id).is_none() && self.behind(id) {
                live.push(id.to_string());
                continue;
            }
            if store.get(id).is_none() {
                self.admit(store, id, session["cwd"].as_str().unwrap_or_default().into());
            }
            if session["entrypoint"].as_str().is_some_and(|e| e.starts_with("sdk")) && store.get(id).is_some_and(|a| !a.scripted) {
                store.apply(id, AgentEvent::Scripted(true));
            }
            self.tail_session(store, id);
            if let Some(name) = session["name"].as_str() {
                store.apply(id, AgentEvent::Title(name.into()));
            }
            store.apply(id, AgentEvent::Status(if session["status"] == "busy" { Status::Working } else { Status::Waiting }));
            live.push(id.to_string());
        }
        self.running = running;
        for id in self.live.iter().filter(|id| !live.contains(id)) {
            store.apply(id, AgentEvent::Status(Status::Done));
        }
        self.recent(store, &live, scanned);
        self.live = live;
        self.from_afar(store);
        if self.loader.is_some() {
            self.rest(store);
        }
    }

    pub fn check(&mut self, store: &mut Store, id: &str) -> bool {
        let _step = crate::stall::step("checking a chat");
        let held = processes(&self.home).iter().any(|p| p.0 == id);
        let Some(over) = store.get(id).filter(|a| a.source == Source::External).map(|a| a.ended.is_some()) else { return held };
        self.tail_session(store, id);
        if !held && (over || self.live.iter().any(|l| l == id)) {
            self.live.retain(|l| l != id);
            store.apply(id, AgentEvent::Status(Status::Done));
        }
        held
    }

    fn behind(&mut self, id: &str) -> bool {
        let Some((want, _)) = &self.loader else { return false };
        if self.reading(id) {
            return true;
        }
        let path = self.known(id);
        if path.as_ref().is_some_and(|p| fs::metadata(p).map_or(0, |m| m.len()) <= SHORT) || self.missing.contains(id) {
            return false;
        }
        let path = path.unwrap_or_else(|| self.somewhere(id));
        let asked = want.send((path.clone(), true)).is_ok();
        self.missing.insert(id.into());
        asked && self.loading.insert(path)
    }

    /// Stands for the transcript of a chat whose folder the loader still has to find.
    fn somewhere(&self, id: &str) -> PathBuf {
        self.home.join(format!("{id}.jsonl"))
    }

    fn take_loaded(&mut self, store: &mut Store) -> bool {
        let finished: Vec<_> = self.loader.iter().flat_map(|l| l.1.try_iter()).collect();
        let any = !finished.is_empty();
        for (path, found) in finished {
            self.loading.remove(&path);
            match found {
                Some(found) => self.merge(store, found),
                None => {
                    let len = fs::metadata(&path).map_or(0, |m| m.len());
                    self.quiet.insert(path, len);
                }
            }
        }
        any
    }

    /// Pairs each followed chat with the other file it is listed under. Comparing hundreds of files takes too long for a
    /// frame, so the thread that walks the folders does it.
    fn follow(&mut self) {
        let at: HashMap<&str, &PathBuf> = self.tails.iter().filter(|(path, t)| own(path, &t.0)).map(|(path, t)| (t.0.as_str(), path)).collect();
        let listed = |to: &PathBuf| Some(((*at.get(to.file_stem()?.to_str()?)?).clone(), to.clone()));
        let apart: Moves = self.recent.iter().filter_map(|(to, ..)| listed(to)).filter(|(from, to)| from != to).collect();
        match &self.compare {
            None => {
                self.rename(&moved(&apart, true));
            }
            Some(compare) if apart != self.apart => {
                let _ = compare.send(apart.clone());
                self.apart = apart;
            }
            Some(_) => {}
        }
    }

    /// Goes on reading moved chats, with their subagents, under their new names.
    fn rename(&mut self, moves: &Moves) -> bool {
        if moves.is_empty() {
            return false;
        }
        let moves: Moves = moves.iter().flat_map(|(from, to)| [(from.clone(), to.clone()), (from.with_extension(""), to.with_extension(""))]).collect();
        for (path, tail) in std::mem::take(&mut self.tails) {
            let to = path.ancestors().find_map(|a| Some((moves.get(a)?, path.strip_prefix(a).ok()?)));
            let to = to.map(|(to, rest)| if rest.as_os_str().is_empty() { to.clone() } else { to.join(rest) });
            self.tails.insert(to.unwrap_or(path), tail);
        }
        true
    }

    fn rest(&self, store: &mut Store) {
        let root = |a: &Agent| a.parent.clone().unwrap_or_else(|| a.id.clone());
        let busy: HashSet<String> = store.agents.iter().filter(|a| a.ended.is_none() || a.source == Source::Spawned || a.remote.is_some() || a.diffs.iter().any(|d| d.undone)).map(root).collect();
        let rests = |a: &Agent| a.heavy() && !busy.contains(&root(a)) && !self.used.contains(&root(a));
        let mut due: HashSet<String> = store.agents.iter().filter(|a| rests(a)).map(root).collect();
        if !due.is_empty() {
            let ours: HashSet<&str> = self.tails.iter().filter(|(path, t)| path.file_stem().is_some_and(|s| s == t.0.as_str())).map(|(_, t)| t.0.as_str()).collect();
            due.retain(|id| ours.contains(id.as_str()));
            store.agents.iter_mut().filter(|a| due.contains(&root(a))).for_each(Agent::shed);
        }
    }

    pub fn whole(&mut self, store: &mut Store, id: &str, now: bool) {
        let _step = crate::stall::step("reading a chat");
        let id = crate::root_of(store, id).to_string();
        if store.get(&id).is_none_or(|a| a.source == Source::Spawned) {
            return;
        }
        if self.used.first() != Some(&id) {
            self.used.retain(|u| *u != id);
            self.used.insert(0, id.clone());
            self.used.truncate(KEPT_WHOLE);
        }
        if store.get(&id).is_none_or(|a| !a.lean) {
            return;
        }
        let Some(path) = self.transcript(&id).filter(|p| now || !self.loading.contains(p)) else { return };
        match &self.loader {
            Some((want, _)) if !now && weight(&path) > SHORT => {
                if want.send((path.clone(), true)).is_ok() {
                    self.loading.insert(path);
                }
            }
            _ => {
                if let Some(found) = load(&path, true) {
                    self.restore(store, found);
                }
            }
        }
    }

    pub fn reading(&self, id: &str) -> bool {
        self.loading.iter().any(|p| p.file_stem().is_some_and(|s| s == id))
    }

    fn restore(&mut self, store: &mut Store, (agents, tails): Loaded) {
        for mut new in agents {
            match store.agents.iter_mut().find(|a| a.id == new.id && a.parent == new.parent) {
                Some(a) if a.lean => {
                    (new.status, new.started, new.since, new.ended, new.remote, new.cloud, new.chrome) = (a.status, a.started, a.since, a.ended, a.remote.take(), a.cloud.take(), a.chrome);
                    (new.dirs, new.home) = (std::mem::take(&mut a.dirs), std::mem::take(&mut a.home));
                    if !a.title.is_empty() {
                        new.title = std::mem::take(&mut a.title);
                    }
                    *a = new;
                }
                Some(_) => {}
                None => store.agents.push(new),
            }
        }
        self.tails.extend(tails);
    }

    fn from_afar(&mut self, store: &mut Store) {
        self.afar.retain(|id, _| store.get(id).is_some_and(|a| a.remote.is_some()));
        for a in store.agents.iter_mut().filter(|a| a.source == Source::Spawned && a.remote.is_some()) {
            let found = self.recent.iter().find(|r| r.0.file_stem().is_some_and(|s| s == a.id.as_str()));
            let (path, offset) = self.afar.entry(a.id.clone()).or_insert_with(|| (None, found.map_or(0, |f| f.2)));
            if path.is_none() {
                *path = found.map(|f| f.0.clone());
            }
            let Some(mut file) = path.as_ref().and_then(|p| fs::File::open(p).ok()) else { continue };
            if file.seek(SeekFrom::Start(*offset)).is_err() {
                continue;
            }
            let (mut lines, mut line) = (BufReader::new(file), Vec::new());
            while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
                *offset += line.len() as u64;
                let said = serde_json::from_slice::<Value>(&line).ok().and_then(|v| super::parse::from_afar(&v));
                if let Some(m) = said.filter(|m| m.id.is_none() || !a.messages.iter().any(|o| o.id == m.id)) {
                    a.slot(m);
                }
                line.clear();
            }
        }
    }

    fn admit(&mut self, store: &mut Store, id: &str, folder: PathBuf) {
        self.tails.retain(|path, _| !path.to_string_lossy().contains(id));
        store.apply(id, AgentEvent::Init { source: Source::External, folder, model: String::new(), mode: String::new() });
    }

    // a session asked for by id (a notification click) is read even when it is older than the fade time or past the strand limit
    pub fn want(&mut self, store: &mut Store, id: &str) {
        let _step = crate::stall::step("finding a chat");
        if self.wanted.contains(id) || store.get(id).is_some() {
            return;
        }
        self.wanted.insert(id.into());
        let path = match &self.loader {
            Some(_) => Some(self.known(id).unwrap_or_else(|| self.somewhere(id))),
            None => self.transcript(id),
        };
        if let Some(path) = path {
            self.fetch(store, path);
        }
    }

    pub fn want_at(&mut self, store: &mut Store, id: &str, path: &Path) {
        if path.starts_with(&self.home) && store.get(id).is_none() && self.wanted.insert(id.into()) {
            self.fetch(store, path.to_path_buf());
        }
    }

    fn fetch(&mut self, store: &mut Store, path: PathBuf) {
        match &self.loader {
            Some((want, _)) => {
                if want.send((path.clone(), true)).is_ok() {
                    self.loading.insert(path);
                }
            }
            None => {
                if let Some(found) = load(&path, true) {
                    self.merge(store, found);
                }
            }
        }
    }

    fn merge(&mut self, store: &mut Store, (agents, tails): Loaded) {
        let Some(id) = agents.first().map(|a| a.id.clone()) else { return };
        let wanted = self.wanted.remove(&id);
        let live = self.running.iter().any(|s| s["sessionId"] == id.as_str()) && !self.skip.contains(&id);
        self.missing.remove(&id);
        if !wanted && !agents[0].lean && store.get(&id).is_some_and(|a| a.lean) {
            return self.restore(store, (agents, tails));
        }
        let quiet = agents[0].last_said().is_some_and(|t| t.elapsed().unwrap_or_default() >= fade_time());
        if quiet && !wanted && !live {
            for path in tails.keys().filter(|p| p.file_stem().is_some_and(|s| s == id.as_str())) {
                self.quiet.insert(path.clone(), fs::metadata(path).map_or(0, |m| m.len()));
            }
            return;
        }
        let room = wanted || live || self.limit == 0 || store.agents.len() < self.limit;
        if room && store.get(&id).is_none() {
            store.agents.extend(agents);
            self.tails.extend(tails);
        }
        if let Some(a) = store.agents.iter_mut().find(|a| live && a.id == id && a.title.is_empty()) {
            a.title = first_ask(a);
        }
        if wanted && !live {
            for a in store.agents.iter_mut().filter(|a| (a.id == id && a.ended.is_none()) || (a.parent.as_deref() == Some(&id) && a.busy())) {
                a.set_status(Status::Done);
                a.ended.get_or_insert_with(SystemTime::now);
                if a.title.is_empty() {
                    a.title = first_ask(a);
                }
            }
        }
    }

    fn recent(&mut self, store: &mut Store, live: &[String], scanned: bool) {
        let _step = crate::stall::step("the chat list");
        if !scanned {
            return;
        }
        let (now, started) = (SystemTime::now(), Instant::now());
        let known: HashMap<&str, &Agent> = store.agents.iter().map(|a| (a.id.as_str(), a)).collect();
        let followed: HashMap<&str, &PathBuf> = self.tails.iter().filter(|(path, t)| own(path, &t.0)).map(|(path, t)| (t.0.as_str(), path)).collect();
        // subagents take room in the scene too, so every agent counts
        let mut have = store.agents.len() + self.loading.len();
        let (mut grown, mut unseen) = (Vec::new(), Vec::new());
        (self.waiting, self.scanned) = (0, self.limit);
        for (i, (path, written, len)) in self.recent.iter().enumerate() {
            let Some(id) = path.file_stem().and_then(|n| n.to_str()) else { continue };
            if now.duration_since(*written).unwrap_or_default() >= fade_time() || live.iter().any(|l| l == id) {
                continue;
            }
            match known.get(id) {
                Some(a) if a.source == Source::Spawned => {}
                Some(a) if followed.get(id).is_some_and(|f| *f != path) => {
                    if a.ended.is_none() {
                        grown.push((i, followed.get(id).map(|f| f.to_path_buf())));
                    }
                }
                Some(a) if a.ended.is_some() && self.tails.get(path).is_some_and(|t| *len <= t.1) => {}
                Some(_) => grown.push((i, None)),
                None if self.quiet.get(path).is_some_and(|seen| len <= seen) => {}
                None if self.loading.contains(path) || unseen.len() + self.loading.len() >= IN_FLIGHT => {}
                None if self.limit > 0 && have >= self.limit => self.waiting += 1,
                None => {
                    have += 1;
                    unseen.push(i);
                }
            }
        }
        drop((known, followed));
        self.unsettled = !(grown.is_empty() && unseen.is_empty() && self.loading.is_empty());
        for i in unseen {
            let path = self.recent[i].0.clone();
            match &self.loader {
                Some((want, _)) => {
                    if want.send((path.clone(), false)).is_ok() {
                        self.loading.insert(path);
                    }
                }
                None if started.elapsed() >= ADMIT_BUDGET => {}
                None => {
                    if let Some(found) = load(&path, true) {
                        self.merge(store, found);
                        grown.push((i, None));
                    }
                }
            }
        }
        for (i, copy) in grown {
            let (mut path, mut written, mut len) = self.recent[i].clone();
            if let Some(copy) = copy {
                let Ok(meta) = fs::metadata(&copy) else { continue };
                (path, written, len) = (copy, meta.modified().unwrap_or(written), meta.len());
            }
            let Some(id) = path.file_stem().and_then(|n| n.to_str()) else { continue };
            let age = now.duration_since(written).unwrap_or_default();
            if age < STALL || self.tails.get(&path).is_none_or(|t| len > t.1) {
                self.tails.entry(path.clone()).or_insert((id.into(), 0));
                self.tail_session(store, id);
            }
            let Some(a) = store.agents.iter_mut().find(|a| a.id == id) else { continue };
            if a.title.is_empty() {
                a.title = first_ask(a);
            }
            if a.ended.is_none() && !(a.status == Status::Working && age < STALL) {
                a.set_status(Status::Done);
                a.ended = Some(a.last_said().map_or(written, |said| said.min(written)));
                for child in store.agents.iter_mut().filter(|c| c.parent.as_deref() == Some(id) && c.busy()) {
                    child.set_status(Status::Done);
                }
            }
        }
    }

    fn known(&self, id: &str) -> Option<PathBuf> {
        let tailed = self.tails.iter().find(|(path, tail)| tail.0 == id && own(path, id)).map(|t| t.0);
        tailed.or_else(|| self.recent.iter().map(|r| &r.0).find(|p| own(p, id))).cloned()
    }

    fn transcript(&mut self, id: &str) -> Option<PathBuf> {
        let scanned = self.known(id);
        if scanned.is_none() && (self.loader.is_some() || !self.missing.insert(id.into())) {
            return None;
        }
        let path = scanned.or_else(|| find(&self.home, id))?;
        self.missing.remove(id);
        self.tails.entry(path.clone()).or_insert((id.into(), 0));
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
            if !open && self.scans.is_some() && !self.turn.is_multiple_of(5) {
                continue;
            }
            let info = if open { read_json(&meta) } else { None };
            let Some(child) = known.or_else(|| Some(info.as_ref()?["toolUseId"].as_str()?.to_string())) else { continue };
            self.tails.entry(path.clone()).or_insert((child.clone(), 0));
            self.tail(store, &path);
            if info.is_some_and(|m| m["finished"] == true) {
                store.apply(&child, AgentEvent::Status(Status::Done));
            }
        }
        let dir = path.with_extension("");
        for run in fs::read_dir(dir.join("subagents").join("workflows")).into_iter().flatten().flatten() {
            let journal = run.path().join("journal.jsonl");
            self.tails.entry(journal.clone()).or_insert((id.into(), 0));
            self.tail(store, &journal);
        }
        for entry in fs::read_dir(dir.join("workflows")).into_iter().flatten().flatten() {
            let file = entry.path();
            let len = entry.metadata().map_or(0, |m| m.len());
            if file.extension().is_none_or(|e| e != "json") || self.tails.get(&file).is_some_and(|t| t.1 == len) {
                continue;
            }
            self.tails.insert(file.clone(), (id.into(), len));
            if let Some(v) = read_json(&file) {
                store.apply(id, super::parse::run_file(&v));
            }
        }
    }

    fn tail(&mut self, store: &mut Store, path: &Path) {
        let Some((id, offset)) = self.tails.get_mut(path) else { return };
        if store.get(id).is_none() || fs::metadata(path).map_or(true, |m| m.len() <= *offset) {
            return;
        }
        let Ok(mut file) = fs::File::open(path) else { return };
        if file.seek(SeekFrom::Start(*offset)).is_err() {
            return;
        }
        let run = path.file_name().filter(|n| *n == "journal.jsonl").and(path.parent()).and_then(Path::file_name).map(|r| r.to_string_lossy().into_owned());
        // line by line, so a 60 MB transcript is never held whole
        let (mut lines, mut line) = (BufReader::with_capacity(1 << 16, file), Vec::new());
        while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
            *offset += line.len() as u64;
            match (super::lines::read(&line, self.pictures), &run) {
                (Some(line), Some(run)) => {
                    if let Some(e) = super::parse::journal(run, &line) {
                        store.apply(id, e);
                    }
                }
                (Some(line), None) => store.apply_line(id, &line),
                _ => {}
            }
            line.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::tests::{CHILD, SESSION};
    use serde_json::json;

    #[test]
    fn a_session_without_a_transcript_is_searched_for_once_and_found_when_it_is_written() {
        let home = std::env::temp_dir().join(format!("nova-watch-late-{}", std::process::id()));
        let project = home.join("projects").join("work");
        fs::create_dir_all(home.join("sessions")).unwrap();
        fs::create_dir_all(&project).unwrap();
        fs::write(home.join("sessions").join("1.json"), json!({"pid": std::process::id(), "sessionId": SESSION, "cwd": "/work"}).to_string()).unwrap();
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.poll(&mut store);
        assert!(watcher.missing.contains(SESSION) && store.get(SESSION).is_some());
        fs::write(project.join(format!("{SESSION}.jsonl")), include_str!("fixtures/transcript.jsonl")).unwrap();
        assert!(watcher.transcript(SESSION).is_none(), "the known miss is not searched for again");
        watcher.poll(&mut store);
        assert!(!store.get(SESSION).unwrap().messages.is_empty() && watcher.missing.is_empty(), "the scan brings it");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn messages_sent_through_remote_control_reach_the_chat() {
        let home = std::env::temp_dir().join(format!("nova-watch-afar-{}", std::process::id()));
        let project = home.join("projects").join("work");
        fs::create_dir_all(&project).unwrap();
        let file = project.join(format!("{SESSION}.jsonl"));
        let phone = |id: &str, text: &str| json!({"type": "user", "uuid": id, "origin": {"kind": "human"}, "clientPlatform": "ios", "message": {"role": "user", "content": [{"type": "text", "text": text}]}}).to_string() + "\n";
        let mut log = phone("u0", "before remote control was on");
        fs::write(&file, &log).unwrap();
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        store.apply(SESSION, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: String::new(), mode: String::new() });
        store.apply(SESSION, AgentEvent::Remote(Some("https://claude.ai/code/session_1".into())));
        watcher.poll(&mut store);
        log += &phone("u1", "from the phone");
        log += &(json!({"type": "user", "uuid": "u2", "message": {"role": "user", "content": "typed in Nova"}}).to_string() + "\n");
        log += &(json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": "typed in Nova mid-turn", "source_uuid": "u3", "rowSource": "local"}}).to_string() + "\n");
        log += &(json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": "from the phone mid-turn", "source_uuid": "u4", "origin": {"kind": "human"}}}).to_string() + "\n");
        fs::write(&file, &log).unwrap();
        (0..3).for_each(|_| watcher.poll(&mut store));
        let said: Vec<&str> = store.get(SESSION).unwrap().messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(said, ["from the phone", "from the phone mid-turn"], "Nova already shows its own, and nothing shows twice");
        let fresh = "44444444-4444-4444-8444-444444444444";
        store.apply(fresh, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: String::new(), mode: String::new() });
        store.apply(fresh, AgentEvent::Remote(Some("https://claude.ai/code/session_2".into())));
        watcher.poll(&mut store);
        fs::write(project.join(format!("{fresh}.jsonl")), phone("u5", "first message of the chat")).unwrap();
        watcher.poll(&mut store);
        assert_eq!(store.get(fresh).unwrap().messages.len(), 1, "a chat with no transcript yet misses nothing");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn messages_from_the_phone_go_before_the_replies_that_came_in_first() {
        let home = std::env::temp_dir().join(format!("nova-watch-phone-{}", std::process::id()));
        let project = home.join("projects").join("work");
        fs::create_dir_all(&project).unwrap();
        let file = project.join(format!("{SESSION}.jsonl"));
        fs::write(&file, "").unwrap();
        let time = |s: u64| format!("2026-12-22T01:42:{s:02}.000Z");
        let base = super::super::parse::instant(&time(0)).unwrap();
        let phone = |id: &str, s: u64| json!({"type": "user", "uuid": id, "timestamp": time(s), "origin": {"kind": "human"}, "message": {"role": "user", "content": [{"type": "text", "text": id}]}}).to_string() + "\n";
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        store.apply(SESSION, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: String::new(), mode: String::new() });
        store.apply(SESSION, AgentEvent::Remote(Some("https://claude.ai/code/session_1".into())));
        watcher.poll(&mut store);
        let say = |store: &mut Store, text: &str, thinking: bool, s: u64| store.apply(SESSION, AgentEvent::Text(super::super::Message { text: text.into(), thinking, at: base + s, ..Default::default() }));
        let step = |store: &mut Store, tool: &str, s: u64| store.apply(SESSION, AgentEvent::Step(super::super::Step { tool: tool.into(), at: base + s, ..Default::default() }));
        say(&mut store, "before", false, 1);
        step(&mut store, "Old", 2);
        step(&mut store, "Bash", 11);
        say(&mut store, "thought", true, 12);
        say(&mut store, "answer one", false, 13);
        say(&mut store, "answer two", false, 21);
        step(&mut store, "Read", 22);
        fs::write(&file, phone("one", 10) + &phone("two", 20) + &phone("three", 30)).unwrap();
        (0..3).for_each(|_| watcher.poll(&mut store));
        let a = store.get(SESSION).unwrap();
        assert_eq!(a.messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["before", "one", "thought", "answer one", "two", "answer two", "three"]);
        assert_eq!(a.steps.iter().map(|s| (s.tool.as_str(), s.after)).collect::<Vec<_>>(), [("Old", 1), ("Bash", 2), ("Read", 6)], "tool calls stay in the turn they ran in");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_finished_session_keeps_only_its_end_until_it_is_opened() {
        let home = std::env::temp_dir().join(format!("nova-watch-lean-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        let subagents = project.join(SESSION).join("subagents");
        fs::create_dir_all(&subagents).unwrap();
        fs::write(project.join(format!("{SESSION}.jsonl")), include_str!("fixtures/transcript.jsonl")).unwrap();
        fs::write(subagents.join("agent-a1.jsonl"), include_str!("fixtures/subagent.jsonl")).unwrap();
        fs::write(subagents.join("agent-a1.meta.json"), include_str!("fixtures/subagent.meta.json")).unwrap();
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.poll(&mut store);
        let shape = |store: &Store| store.agents.iter().map(|a| (a.id.clone(), a.status, a.messages.iter().map(|m| crate::agents::Message { at: 0, ..m.clone() }).collect::<Vec<_>>(), a.steps.len(), a.diffs.len(), a.files.clone(), a.lean)).collect::<Vec<_>>();
        let full = shape(&store);
        assert!(full.len() == 2 && full[0].3 > 1);
        let (ended, reply) = (store.get(SESSION).unwrap().ended, crate::calls::reply(store.get(SESSION).unwrap()));
        assert!(ended.is_some());

        watcher.used = vec![SESSION.into()];
        watcher.rest(&mut store);
        assert_eq!(shape(&store), full, "a session that was just opened stays whole");
        watcher.used.clear();
        watcher.rest(&mut store);
        let a = store.get(SESSION).unwrap();
        assert!(a.lean && a.steps.len() == 1 && a.diffs.is_empty() && store.get(CHILD).unwrap().lean);
        assert_eq!((a.files.clone(), crate::calls::reply(a)), (full[0].5.clone(), reply), "what it changed and said last is still there");

        watcher.whole(&mut store, CHILD, true);
        assert_eq!((shape(&store), store.get(SESSION).unwrap().ended), (full.clone(), ended), "opening a subagent brings the whole session back as it was");
        watcher.poll(&mut store);
        assert_eq!(shape(&store), full, "and nothing is read twice");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_long_session_is_read_by_the_loader_even_when_only_its_subagents_are_long() {
        let home = std::env::temp_dir().join(format!("nova-watch-long-{}", std::process::id()));
        let project = home.join("projects").join("work");
        let subagents = project.join(SESSION).join("subagents");
        fs::create_dir_all(&subagents).unwrap();
        let path = project.join(format!("{SESSION}.jsonl"));
        fs::write(&path, include_str!("fixtures/transcript.jsonl")).unwrap();
        fs::write(subagents.join("agent-a1.jsonl"), format!("{}\n{}", include_str!("fixtures/subagent.jsonl").trim_end(), "\n".repeat(SHORT as usize))).unwrap();
        fs::write(subagents.join("agent-a1.meta.json"), include_str!("fixtures/subagent.meta.json")).unwrap();
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.poll(&mut store);
        watcher.rest(&mut store);
        let ((want, wanted), (done, loaded)) = (channel(), channel());
        watcher.loader = Some((want, loaded));

        watcher.whole(&mut store, SESSION, false);
        watcher.whole(&mut store, SESSION, false);
        assert!(watcher.reading(SESSION) && store.get(SESSION).unwrap().lean, "nothing is read on the caller's thread");
        assert_eq!(wanted.try_iter().collect::<Vec<_>>(), [(path.clone(), true)], "asked for once");
        done.send((path.clone(), load(&path, true))).unwrap();
        watcher.poll(&mut store);
        assert!(!watcher.reading(SESSION) && !store.get(SESSION).unwrap().lean);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_chat_found_in_two_project_folders_is_read_once() {
        let home = std::env::temp_dir().join(format!("nova-watch-twice-{}", std::process::id()));
        let text = include_str!("fixtures/transcript.jsonl");
        let write = |folder: &str, secs: u64| {
            let file = home.join("projects").join(folder).join(format!("{SESSION}.jsonl"));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, text).unwrap();
            fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::now() - Duration::from_secs(secs)).unwrap();
            file
        };
        let old = write("old-name", 9);
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.poll(&mut store);
        let said = store.get(SESSION).unwrap().messages.len();
        let new = write("new-name", 5);
        assert_eq!(scan(&home, &mut Folders::new(), None).unwrap().iter().map(|r| &r.0).collect::<Vec<_>>(), [&new], "the copy written last is listed");
        for _ in 0..3 {
            watcher.poll(&mut store);
        }
        assert!(watcher.tails.contains_key(&old) && !watcher.tails.contains_key(&new), "the other copy is not read from its start");
        assert!(said > 0 && store.get(SESSION).unwrap().messages.len() == said && !watcher.unsettled);
        fs::remove_dir_all(&home).unwrap();
    }

    fn half_a_chat(name: &str) -> (PathBuf, PathBuf, &'static str) {
        let home = std::env::temp_dir().join(format!("nova-watch-{name}-{}", std::process::id()));
        let project = home.join("projects").join("z-real");
        let subagents = project.join(SESSION).join("subagents");
        fs::create_dir_all(&subagents).unwrap();
        fs::write(subagents.join("agent-a1.jsonl"), include_str!("fixtures/subagent.jsonl")).unwrap();
        fs::write(subagents.join("agent-a1.meta.json"), include_str!("fixtures/subagent.meta.json")).unwrap();
        let text = include_str!("fixtures/transcript.jsonl");
        let (first, rest) = text.split_at(text.rfind("{\"type\":\"user\"").unwrap());
        fs::write(project.join(format!("{SESSION}.jsonl")), first).unwrap();
        (home, project, rest)
    }

    fn all_said(store: &Store) -> Vec<(Option<String>, Vec<String>)> {
        store.agents.iter().map(|a| (a.parent.clone(), a.messages.iter().map(|m| m.text.clone()).collect())).collect()
    }

    fn goes_on(home: &Path, listed: &Path, rest: &str, store: &mut Store, watcher: &mut Watcher) {
        let file = listed.join(format!("{SESSION}.jsonl"));
        std::io::Write::write_all(&mut fs::File::options().append(true).open(&file).unwrap(), rest.as_bytes()).unwrap();
        (0..3).for_each(|_| watcher.poll(store));
        let (mut once, mut fresh) = (Store::default(), Watcher::new(home.to_path_buf()));
        fresh.poll(&mut once);
        assert_eq!(all_said(store), all_said(&once), "every line shows, and shows once");
        assert!(watcher.tails.keys().all(|p| p.starts_with(listed)), "all of it is followed under the listed name");
        store.apply(SESSION, AgentEvent::Status(Status::Working));
        fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::now() - STALL - Duration::from_secs(60)).unwrap();
        watcher.poll(store);
        assert!(store.get(SESSION).unwrap().ended.is_some(), "it does not work for ever");
    }

    #[test]
    fn a_chat_goes_on_when_its_folder_gets_a_second_name() {
        let (home, project, rest) = half_a_chat("linked");
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.poll(&mut store);
        let link = home.join("projects").join("a-link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&project, &link).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&project).stdout(std::process::Stdio::null()).status().unwrap().success());
        goes_on(&home, &link, rest, &mut store, &mut watcher);
        #[cfg(unix)]
        fs::remove_file(&link).unwrap();
        #[cfg(windows)]
        fs::remove_dir(&link).unwrap();
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_chat_goes_on_when_its_folder_is_renamed() {
        let (home, project, rest) = half_a_chat("renamed");
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.poll(&mut store);
        let new = home.join("projects").join("new-name");
        fs::rename(&project, &new).unwrap();
        goes_on(&home, &new, rest, &mut store, &mut watcher);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_working_chat_ends_when_a_newer_copy_of_it_is_listed() {
        let (home, project, rest) = half_a_chat("copied");
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.poll(&mut store);
        let said = all_said(&store);
        store.apply(SESSION, AgentEvent::Status(Status::Working));
        let name = format!("{SESSION}.jsonl");
        let copy = home.join("projects").join("copy");
        fs::create_dir_all(&copy).unwrap();
        fs::write(copy.join(&name), fs::read_to_string(project.join(&name)).unwrap() + rest).unwrap();
        fs::File::options().write(true).open(project.join(&name)).unwrap().set_modified(SystemTime::now() - STALL * 2).unwrap();
        watcher.poll(&mut store);
        assert!(store.get(SESSION).unwrap().ended.is_some() && all_said(&store) == said);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_followed_chat_is_compared_with_its_listed_copy_off_the_callers_thread() {
        let (home, project, _) = half_a_chat("compare");
        let ((compare, compared), (scans, news)) = (channel(), sync_channel(4));
        let (mut store, mut watcher) = (Store::default(), Watcher { compare: Some(compare), scans: Some(news), ..Watcher::new(home.clone()) });
        let list = || scan(&home, &mut Folders::new(), None);
        scans.send((list(), Vec::new(), Moves::new())).unwrap();
        watcher.poll(&mut store);
        assert!(compared.try_iter().next().is_none(), "a chat with one file is not compared");
        let before = all_said(&store);
        fs::rename(&project, home.join("projects").join("a-new")).unwrap();
        for _ in 0..3 {
            scans.send((list(), Vec::new(), Moves::new())).unwrap();
            watcher.poll(&mut store);
        }
        let asked: Vec<Moves> = compared.try_iter().collect();
        assert_eq!(asked.len(), 1, "the same pair is asked about once, however often a scan brings news");
        assert!(watcher.tails.keys().all(|p| p.starts_with(&project)), "the caller's thread did not look itself");
        scans.send((None, Vec::new(), moved(&asked[0], false))).unwrap();
        watcher.poll(&mut store);
        assert!(!watcher.tails.is_empty() && watcher.tails.keys().all(|p| p.starts_with(home.join("projects").join("a-new"))));
        assert_eq!(all_said(&store), before, "nothing is read twice");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_folder_walk_finds_that_a_followed_chat_was_renamed() {
        let (home, project, rest) = half_a_chat("walk");
        let new = home.join("projects").join("a-new");
        let (mut store, mut watcher) = (Store::default(), Watcher::background(home.clone()));
        let mut until = |done: &dyn Fn(&Watcher) -> bool| {
            for _ in 0..300 {
                watcher.poll(&mut store);
                if done(&watcher) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        };
        assert!(until(&|w| w.tails.keys().any(|p| p.starts_with(&project))));
        fs::rename(&project, &new).unwrap();
        std::io::Write::write_all(&mut fs::File::options().append(true).open(new.join(format!("{SESSION}.jsonl"))).unwrap(), rest.as_bytes()).unwrap();
        assert!(until(&|w| w.tails.keys().all(|p| p.starts_with(&new))));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    #[ignore = "measures"]
    fn time_polls_beside_newer_copies_of_the_followed_chats() {
        let home = std::env::temp_dir().join(format!("nova-watch-cost-{}", std::process::id()));
        let text = include_str!("fixtures/transcript.jsonl");
        let write = |folder: &str, id: &str| {
            let dir = home.join("projects").join(folder);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("{id}.jsonl")), text.replace(SESSION, id)).unwrap();
        };
        let ids: Vec<String> = (0..222).map(|n| format!("chat-{n}")).collect();
        ids.iter().for_each(|id| write("a-first", id));
        write("other", "writer");
        let (mut store, mut watcher) = (Store::default(), Watcher::background(home.clone()));
        let mut run = |name: &str, secs: u64| {
            let (until, mut took) = (Instant::now() + Duration::from_secs(secs), Vec::new());
            while Instant::now() < until {
                write("other", "writer");
                let at = Instant::now();
                watcher.poll(&mut store);
                took.push(at.elapsed().as_secs_f64() * 1000.0);
                std::thread::sleep(Duration::from_millis(50));
            }
            took.sort_by(f64::total_cmp);
            println!("{name}: longest polls {:.1?} ms, over 20 ms {}, sum {:.0} ms in {secs} s, {} agents", &took[took.len() - 3..], took.iter().filter(|t| **t > 20.0).count(), took.iter().sum::<f64>(), store.agents.len());
        };
        run("one folder", 10);
        ids.iter().for_each(|id| write("b-copy", id));
        run("newer copies", 40);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_running_chat_is_looked_for_by_the_loader_and_never_seems_to_end() {
        let (home, project, _) = half_a_chat("running");
        fs::create_dir_all(home.join("sessions")).unwrap();
        let entry = |n: u32, id: &str| fs::write(home.join("sessions").join(format!("{n}.json")), json!({"pid": std::process::id(), "sessionId": id, "cwd": "/work", "status": "busy"}).to_string()).unwrap();
        entry(1, SESSION);
        entry(2, "new");
        let ((want, wanted), (done, loaded), (scans, news)) = (channel(), channel(), sync_channel(4));
        let (mut store, mut watcher) = (Store::default(), Watcher { loader: Some((want, loaded)), scans: Some(news), ..Watcher::new(home.clone()) });
        watcher.want(&mut store, SESSION);
        scans.send((None, running(&home), Moves::new())).unwrap();
        (0..3).for_each(|_| watcher.poll(&mut store));
        let asked: Vec<PathBuf> = wanted.try_iter().map(|w| w.0).collect();
        assert_eq!(asked, [SESSION, "new"].map(|id| watcher.somewhere(id)), "each is looked for once, off the caller's thread");
        assert!(store.agents.is_empty(), "nothing shows before the search ends");
        done.send((asked[0].clone(), load(&project.join(format!("{SESSION}.jsonl")), true))).unwrap();
        done.send((asked[1].clone(), None)).unwrap();
        for _ in 0..3 {
            watcher.poll(&mut store);
            assert!([SESSION, "new"].iter().all(|id| store.get(id).unwrap().status == Status::Working), "a chat that runs never shows as done");
        }
        assert!(!store.get(SESSION).unwrap().messages.is_empty() && wanted.try_iter().next().is_none());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_chat_that_was_not_listed_yet_is_looked_for_by_the_loader() {
        let home = std::env::temp_dir().join(format!("nova-watch-find-{}", std::process::id()));
        let project = home.join("projects").join("work");
        fs::create_dir_all(&project).unwrap();
        let file = project.join(format!("{SESSION}.jsonl"));
        fs::write(&file, include_str!("fixtures/transcript.jsonl")).unwrap();
        let (mut store, mut watcher) = (Store::default(), Watcher::background(home.clone()));
        let ids = [SESSION, "gone"];
        ids.iter().for_each(|id| watcher.want(&mut store, id));
        assert!(ids.iter().all(|id| watcher.reading(id)) && watcher.tails.is_empty() && watcher.missing.is_empty(), "nothing is looked for on the caller's thread");
        for _ in 0..200 {
            watcher.poll(&mut store);
            if !ids.iter().any(|id| watcher.reading(id)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(store.get(SESSION).is_some_and(|a| !a.messages.is_empty()) && store.get("gone").is_none());
        watcher.want(&mut store, "gone");
        assert!(!watcher.reading("gone"), "a chat that is nowhere is looked for once");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_quiet_folder_is_looked_at_in_turn_and_listed_again_when_it_gets_a_file() {
        let home = std::env::temp_dir().join(format!("nova-watch-scan-{}", std::process::id()));
        let project = home.join("projects").join("old");
        fs::create_dir_all(&project).unwrap();
        let write = |name: &str, text: &str, secs: u64| {
            let file = project.join(name);
            fs::write(&file, text).unwrap();
            fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::now() - Duration::from_secs(secs)).unwrap();
        };
        write("a.jsonl", "1", 5000);
        let mut seen = Folders::new();
        let mut sizes = |turn| {
            scan(&home, &mut seen, turn);
            let mut sizes: Vec<u64> = seen.values().flat_map(|f| &f.1).map(|f| f.2).collect();
            sizes.sort();
            sizes
        };
        assert_eq!(sizes(Some(1)), [1], "a folder not seen before is read at once");
        write("a.jsonl", "22", 4000);
        assert_eq!(sizes(Some(QUIET_SCAN)), [1], "a write to an old file waits for the full scan");
        assert_eq!(sizes(Some(FULL_SCAN)), [2]);
        std::thread::sleep(Duration::from_millis(50));
        write("b.jsonl", "333", 3000);
        assert_eq!(sizes(Some(FULL_SCAN + 1)), [2], "between its turns a quiet folder is left alone");
        assert_eq!(sizes(Some(FULL_SCAN + QUIET_SCAN)), [2, 3], "a new file is seen on the next turn");
        write("b.jsonl", "4444", 5);
        assert_eq!(sizes(Some(FULL_SCAN * 2)), [2, 4]);
        write("b.jsonl", "55555", 5);
        assert_eq!(sizes(Some(1)), [2, 5], "a folder in use is read every time");
        fs::remove_dir_all(&home).unwrap();
    }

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
        #[cfg(windows)]
        {
            assert!(alive(std::process::id(), None));
            assert!(!alive(std::process::id(), Some(1)), "another process that got the number of a closed one");
        }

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
    fn a_running_scripted_session_without_a_transcript_is_known_as_scripted() {
        let home = std::env::temp_dir().join(format!("nova-live-sdk-{}", std::process::id()));
        fs::create_dir_all(home.join("sessions")).unwrap();
        for (id, from) in [("script", "sdk-cli"), ("typed", "cli")] {
            fs::write(home.join("sessions").join(format!("{id}.json")), json!({"pid": std::process::id(), "sessionId": id, "cwd": "/bench/work", "entrypoint": from}).to_string()).unwrap();
        }
        let mut store = Store::default();
        Watcher::new(home.clone()).poll(&mut store);
        assert_eq!(["script", "typed"].map(|id| store.get(id).unwrap().scripted), [true, false]);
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

        let other = project.join("33333333-3333-4333-8333-333333333333.jsonl");
        fs::write(&other, transcript).unwrap();
        watcher.limit = 1;
        watcher.poll(&mut store);
        assert_eq!((store.agents.iter().filter(|a| a.parent.is_none()).count(), watcher.waiting), (1, 1), "a full scene leaves the rest on disk");
        fs::remove_file(&other).unwrap();
        watcher.limit = 0;

        store.touch(SESSION);
        let touched = store.get(SESSION).unwrap().ended;
        watcher.poll(&mut store);
        let a = store.get(SESSION).unwrap();
        assert_eq!((a.ended, a.steps.len()), (touched, 3), "a second poll neither replays nor resets the fade");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_check_sees_a_chat_opened_elsewhere_without_a_poll() {
        let home = std::env::temp_dir().join(format!("nova-check-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(home.join("sessions")).unwrap();
        fs::write(project.join(format!("{SESSION}.jsonl")), include_str!("fixtures/transcript.jsonl")).unwrap();
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.want(&mut store, SESSION);
        assert!(!watcher.check(&mut store, SESSION) && store.get(SESSION).unwrap().ended.is_some());
        let open = home.join("sessions").join("1.json");
        fs::write(&open, format!(r#"{{"pid":{},"sessionId":"{SESSION}","cwd":"/work","status":"idle"}}"#, std::process::id())).unwrap();
        assert!(watcher.check(&mut store, SESSION), "another program has it now");
        watcher.poll(&mut store);
        assert!(store.get(SESSION).unwrap().ended.is_none());
        fs::remove_file(&open).unwrap();
        assert!(!watcher.check(&mut store, SESSION) && store.get(SESSION).unwrap().ended.is_some(), "closed there, so it can be resumed in place");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_session_asked_for_by_id_is_read_even_when_old_and_past_the_limit() {
        let home = std::env::temp_dir().join(format!("nova-wanted-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        let file = project.join(format!("{SESSION}.jsonl"));
        fs::write(&file, include_str!("fixtures/transcript.jsonl")).unwrap();
        let stale = SystemTime::now() - fade_time() * 3;
        fs::File::options().write(true).open(&file).unwrap().set_modified(stale).unwrap();
        let mut store = Store::default();
        store.apply("other", AgentEvent::Init { source: Source::Spawned, folder: "C:\\w".into(), model: String::new(), mode: String::new() });
        let mut watcher = Watcher::new(home.clone());
        watcher.limit = 1;
        watcher.poll(&mut store);
        assert!(store.get(SESSION).is_none());
        watcher.want(&mut store, "44444444-4444-4444-8444-444444444444");
        assert_eq!(store.agents.len(), 1, "an unknown id reads nothing");
        watcher.want(&mut store, SESSION);
        let a = store.get(SESSION).unwrap();
        assert_eq!((a.status, a.fade(SystemTime::now()) > 0.9), (Status::Done, true), "it starts its fade now");
        watcher.poll(&mut store);
        store.expire(SystemTime::now());
        assert!(store.get(SESSION).is_some(), "the next poll keeps it");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_long_chat_keeps_its_first_prompt_as_its_name() {
        let home = std::env::temp_dir().join(format!("nova-long-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        let said = |kind: &str, content: Value| json!({"type": kind, "cwd": "/work", "sessionId": SESSION, "message": {"role": kind, "content": content}}).to_string();
        let mut lines = vec![said("user", json!("Plan the release"))];
        lines.extend((0..crate::agents::MESSAGES).map(|n| said("assistant", json!([{"type": "text", "text": format!("Step {n}")}]))));
        let file = project.join(format!("{SESSION}.jsonl"));
        fs::write(&file, lines.join("\n") + "\n").unwrap();
        fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::now() - fade_time() * 3).unwrap();
        let (mut store, mut watcher) = (Store::default(), Watcher::new(home.clone()));
        watcher.want(&mut store, SESSION);
        let a = store.get(SESSION).unwrap();
        assert!(a.messages.len() == crate::agents::MESSAGES && a.messages.iter().all(|m| !m.user), "the first prompt is past the messages a chat keeps");
        assert_eq!(a.title, "Plan the release");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_transcript_that_moves_between_worktrees_is_listed_where_it_started() {
        let home = std::env::temp_dir().join(format!("nova-moved-{}", std::process::id()));
        let project = home.join("projects").join("work");
        fs::create_dir_all(&project).unwrap();
        let repo = home.join("api");
        let tree = |name: &str| repo.join(".claude").join("worktrees").join(name);
        for (id, places) in [("moved", [repo.clone(), tree("a")]), ("inside", [tree("a"), tree("b")])] {
            let line = |cwd: &PathBuf| json!({"type": "user", "cwd": cwd, "message": {"role": "user", "content": "Go"}}).to_string();
            fs::write(project.join(format!("{id}.jsonl")), places.each_ref().map(line).join("\n") + "\n").unwrap();
        }
        let at = |id: &str| load(&project.join(format!("{id}.jsonl")), true).map(|l| (l.0[0].folder.clone(), l.0[0].home.clone()));
        assert_eq!([at("moved"), at("inside")], [Some((repo.clone(), repo.clone())), Some((tree("a"), repo.clone()))]);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn an_old_session_whose_file_was_touched_stays_hidden() {
        let home = std::env::temp_dir().join(format!("nova-touched-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        let old = include_str!("fixtures/transcript.jsonl").replace("{\"type\":", "{\"timestamp\":\"2026-11-24T18:51:25.930Z\",\"type\":");
        let file = project.join(format!("{SESSION}.jsonl"));
        fs::write(&file, format!("{old}{{\"type\":\"cost-state\",\"sessionId\":\"{SESSION}\"}}\n")).unwrap();
        let mut store = Store::default();
        let mut watcher = Watcher::new(home.clone());
        watcher.poll(&mut store);
        assert!(store.agents.is_empty(), "its last message is weeks old, whatever the file time says");
        assert_eq!(watcher.quiet.len(), 1, "and it is not read again until the file grows");
        watcher.want(&mut store, SESSION);
        assert!(store.get(SESSION).is_some_and(|a| a.fade(SystemTime::now()) > 0.9), "asking for it by id still opens it");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_workflow_beside_a_transcript_is_followed_from_its_journal_then_its_run_file() {
        let home = std::env::temp_dir().join(format!("nova-workflow-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        let runs = project.join(SESSION).join("subagents").join("workflows").join("wf_1");
        fs::create_dir_all(&runs).unwrap();
        fs::write(project.join(format!("{SESSION}.jsonl")), include_str!("fixtures/transcript.jsonl")).unwrap();
        let journal = runs.join("journal.jsonl");
        fs::write(&journal, "{\"type\":\"launched\"}\n{\"type\":\"started\",\"agentId\":\"a1\",\"label\":\"scan\",\"phase\":\"Look\"}\n").unwrap();
        let mut store = Store::default();
        let mut watcher = Watcher::new(home.clone());
        watcher.poll(&mut store);
        let run = |store: &Store| store.get(SESSION).unwrap().runs.clone();
        assert_eq!(run(&store).first().map(|r| (r.run.clone(), r.agents[0].state.clone())), Some(("wf_1".into(), "running".into())));
        fs::write(&journal, "{\"type\":\"launched\"}\n{\"type\":\"started\",\"agentId\":\"a1\",\"label\":\"scan\",\"phase\":\"Look\"}\n{\"type\":\"result\",\"agentId\":\"a1\",\"result\":\"x\"}\n").unwrap();
        fs::create_dir_all(project.join(SESSION).join("workflows")).unwrap();
        fs::write(project.join(SESSION).join("workflows").join("wf_1.json"), json!({"runId": "wf_1", "taskId": "k1", "workflowName": "scan-all", "status": "completed", "phases": [{"title": "Look"}, {"title": "Fix"}]}).to_string()).unwrap();
        let note = json!({"type": "user", "message": {"content": "<task-notification>\n<status>completed</status>\n<summary>Dynamic workflow \"scan-all\" completed</summary>\n</task-notification>"}});
        fs::write(project.join(format!("{SESSION}.jsonl")), format!("{}{note}\n", include_str!("fixtures/transcript.jsonl"))).unwrap();
        watcher.poll(&mut store);
        let r = &run(&store)[0];
        assert_eq!((r.name.as_str(), r.state.as_str(), r.phases.len(), r.agents.len(), r.agents[0].state.as_str()), ("scan-all", "done", 2, 1, "done"));
        fs::remove_dir_all(&home).unwrap();
    }
}
