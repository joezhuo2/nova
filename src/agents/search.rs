use super::{AgentEvent, Store, parse::parse};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime};

const MOST: usize = 50;
const MAGIC: &[u8; 8] = b"NOVAIDX1";
const VERSION: u32 = 1;
const TAIL: usize = 64;
const SAVE_EVERY: Duration = Duration::from_secs(30);
const BIG: usize = 16 << 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub title: String,
    pub folder: PathBuf,
    pub line: String,
}

#[derive(Default)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    size: u64,
    mtime: u64,
    read: u64,
    tail: Vec<u8>,
    id: String,
    title: String,
    first: String,
    folder: String,
    said: Vec<String>,
}

type Index = HashMap<PathBuf, Entry>;

#[derive(Default)]
struct Kept {
    index: Option<Index>,
    saved: Option<Instant>,
    dirty: bool,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept { index: None, saved: None, dirty: false });
static TURN: Mutex<()> = Mutex::new(());
static ASKING: AtomicUsize = AtomicUsize::new(0);

pub fn snippet(text: &str, q: &str) -> String {
    let line = text.lines().find(|l| l.to_lowercase().contains(q)).unwrap_or(text).trim();
    let low = line.to_lowercase();
    let at = low.find(q).map_or(0, |i| low[..i].chars().count());
    let skip = at.saturating_sub(12);
    let cut: String = line.chars().skip(skip).take(160).collect();
    if skip > 0 { format!("…{}", cut.trim_start()) } else { cut }
}

pub fn in_store(store: &Store, q: &str) -> Vec<Hit> {
    let hit = |a: &super::Agent| {
        let m = a.messages.iter().rev().find(|m| !m.thinking && !m.marker && m.text.to_lowercase().contains(q))?;
        Some(Hit { id: a.id.clone(), title: a.title.clone(), folder: a.folder.clone(), line: snippet(&m.text, q) })
    };
    store.agents.iter().filter(|a| a.parent.is_none()).filter_map(hit).collect()
}

fn has(text: &str, q: &str) -> bool {
    if !q.is_ascii() {
        return text.to_lowercase().contains(q);
    }
    let (t, q) = (text.as_bytes(), q.as_bytes());
    let Some(&lead) = q.first() else { return true };
    t.len() >= q.len() && (0..=t.len() - q.len()).any(|i| t[i].to_ascii_lowercase() == lead && t[i..i + q.len()].eq_ignore_ascii_case(q))
}

fn hit(e: &Entry, q: &str) -> Option<Hit> {
    let said = e.said.iter().find(|t| has(t, q))?;
    Some(Hit { id: e.id.clone(), title: if e.title.is_empty() { e.first.clone() } else { e.title.clone() }, folder: e.folder.clone().into(), line: snippet(said, q) })
}

fn same_tail(path: &Path, e: &Entry) -> bool {
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut got = vec![0; e.tail.len()];
    f.seek(SeekFrom::Start(e.read - e.tail.len() as u64)).is_ok() && f.read_exact(&mut got).is_ok() && got == e.tail
}

fn has_raw(line: &[u8], pat: &[u8]) -> bool {
    line.windows(pat.len()).any(|w| w == pat)
}

fn no_said_text(line: &[u8]) -> bool {
    line.len() > BIG
        && !has_raw(line, b"\"is_error\":true")
        && !has_raw(line, b"\"kind\":\"human\"")
        && (has_raw(line, b"\"type\":\"tool_result\"") || (has_raw(line, b"\"type\":\"tool_use\"") && !has_raw(line, b"\"type\":\"text\"") && !has_raw(line, b"\"error\":\"")))
}

fn read_on(path: &Path, e: &mut Entry, alive: &dyn Fn() -> bool) -> bool {
    let Ok(mut file) = fs::File::open(path) else { return true };
    if file.seek(SeekFrom::Start(e.read)).is_err() {
        return true;
    }
    let (mut lines, mut line) = (BufReader::with_capacity(1 << 16, file), Vec::new());
    while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
        e.read += line.len() as u64;
        e.tail.extend_from_slice(&line[line.len().saturating_sub(TAIL)..]);
        e.tail.drain(..e.tail.len().saturating_sub(TAIL));
        if !alive() {
            return false;
        }
        if no_said_text(&line) {
            line.clear();
            continue;
        }
        if let Ok(v) = serde_json::from_slice::<Value>(&line) {
            if e.folder.is_empty() {
                e.folder = v["cwd"].as_str().unwrap_or_default().into();
            }
            for (_, ev) in parse(&v, &e.id) {
                match ev {
                    AgentEvent::Title(t) if !t.is_empty() => e.title = t,
                    AgentEvent::Text(m) if !m.thinking && !m.marker => {
                        if m.user && e.first.is_empty() {
                            e.first = super::named(&m.text);
                        }
                        e.said.push(m.text);
                    }
                    _ => {}
                }
            }
        }
        line.clear();
    }
    true
}

fn refresh(path: &Path, e: &mut Entry, size: u64, mtime: u64, alive: &dyn Fn() -> bool) -> bool {
    if e.size == size && e.mtime == mtime && !e.id.is_empty() {
        return false;
    }
    if e.id.is_empty() || size < e.read || !same_tail(path, e) {
        let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
        *e = Entry { id, ..Entry::default() };
    }
    if read_on(path, e, alive) {
        (e.size, e.mtime) = (size, mtime);
    }
    true
}

fn put(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

fn encode(index: &Index) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(index.len() as u32).to_le_bytes());
    for (path, e) in index {
        put(&mut out, path.to_string_lossy().as_bytes());
        for n in [e.size, e.mtime, e.read] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        put(&mut out, &e.tail);
        for s in [&e.id, &e.title, &e.first, &e.folder] {
            put(&mut out, s.as_bytes());
        }
        out.extend_from_slice(&(e.said.len() as u32).to_le_bytes());
        for s in &e.said {
            put(&mut out, s.as_bytes());
        }
    }
    out
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (got, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(got)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }

    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }
}

fn decode(b: &[u8]) -> Option<Index> {
    let mut r = Bytes(b);
    if r.take(MAGIC.len())? != MAGIC || r.u32()? != VERSION {
        return None;
    }
    let mut index = Index::new();
    for _ in 0..r.u32()? {
        let path = PathBuf::from(r.text()?);
        let (size, mtime, read) = (r.u64()?, r.u64()?, r.u64()?);
        let tail = r.bytes()?.to_vec();
        let (id, title, first, folder) = (r.text()?, r.text()?, r.text()?, r.text()?);
        let said = (0..r.u32()?).map(|_| r.text()).collect::<Option<Vec<_>>>()?;
        index.insert(path, Entry { size, mtime, read, tail, id, title, first, folder, said });
    }
    r.0.is_empty().then_some(index)
}

fn index_file() -> Option<PathBuf> {
    crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join("search-index.bin"))
}

fn load(file: Option<&Path>) -> Index {
    file.and_then(|f| fs::read(f).ok()).and_then(|b| decode(&b)).unwrap_or_default()
}

fn save(file: &Path, index: &Index) -> std::io::Result<()> {
    let part = file.with_extension("part");
    fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
    fs::File::create(&part)?.write_all(&encode(index))?;
    fs::rename(&part, file)
}

fn transcripts(roots: &[PathBuf]) -> Vec<(u64, u64, PathBuf)> {
    let projects = roots.iter().flat_map(|r| fs::read_dir(r.join("projects")).into_iter().flatten().flatten());
    let files = projects.flat_map(|d| fs::read_dir(d.path()).into_iter().flatten().flatten());
    let named = |f: &fs::DirEntry| f.file_name().to_str().is_some_and(|n| n.ends_with(".jsonl") && !n.starts_with("agent-"));
    let stamp = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mut files: Vec<(u64, u64, PathBuf)> = files.filter(named).filter_map(|f| {
        let meta = f.metadata().ok()?;
        Some((stamp(meta.modified().ok()?), meta.len(), f.path()))
    }).collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files
}

fn publish(found: Option<&Weak<Mutex<Found>>>, ranked: &[(usize, Hit)], done: bool) {
    if let Some(out) = found.and_then(Weak::upgrade) {
        let mut f = out.lock().unwrap_or_else(|e| e.into_inner());
        f.hits = ranked.iter().take(MOST).map(|r| r.1.clone()).collect();
        f.done = done;
    }
}

struct Asking;

impl Asking {
    fn new() -> Self {
        ASKING.fetch_add(1, Ordering::SeqCst);
        Asking
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        ASKING.fetch_sub(1, Ordering::SeqCst);
    }
}

fn pool(jobs: usize) -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, jobs.max(1))
}

fn search(roots: &[PathBuf], query: &str, found: Option<&Weak<Mutex<Found>>>, warm: bool) -> bool {
    let alive = || found.is_none_or(|f| f.strong_count() > 0) && (!warm || ASKING.load(Ordering::SeqCst) == 0);
    let _asking = (!warm).then(Asking::new);
    let files = transcripts(roots);
    let (mut ranked, stale) = {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        let index = kept.index.get_or_insert_with(|| load(index_file().as_deref()));
        let (mut ranked, mut stale) = (Vec::new(), Vec::new());
        for (rank, (mtime, size, path)) in files.iter().enumerate() {
            match index.get(path) {
                Some(e) if e.size == *size && e.mtime == *mtime && !e.id.is_empty() => ranked.extend(hit(e, query).filter(|_| !warm).map(|h| (rank, h))),
                _ => stale.push(rank),
            }
        }
        (ranked, stale)
    };
    publish(found, &ranked, stale.is_empty());
    let mut whole = alive();
    if !stale.is_empty() && whole {
        let turn = loop {
            match TURN.try_lock() {
                Ok(t) => break Some(t),
                Err(std::sync::TryLockError::Poisoned(p)) => break Some(p.into_inner()),
                Err(_) if alive() => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => break None,
            }
        };
        whole = turn.is_some() && alive();
        if turn.is_some() {
            let work: Vec<Mutex<(usize, Entry)>> = {
                let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
                let index = kept.index.get_or_insert_with(Index::new);
                stale.iter().map(|&r| Mutex::new((r, index.remove(&files[r].2).unwrap_or_default()))).collect()
            };
            let state = Mutex::new((stale.iter().copied().collect::<BTreeSet<usize>>(), std::mem::take(&mut ranked)));
            let (next, stop, changed) = (AtomicUsize::new(0), AtomicBool::new(false), AtomicBool::new(false));
            let worker = || {
                if warm {
                    low_priority();
                }
                while !stop.load(Ordering::SeqCst) && alive() {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(slot) = work.get(i) else { break };
                    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
                    let rank = slot.0;
                    let (mtime, size, path) = &files[rank];
                    changed.fetch_or(refresh(path, &mut slot.1, *size, *mtime, &alive), Ordering::SeqCst);
                    let new = (!warm && alive()).then(|| hit(&slot.1, query)).flatten();
                    let fresh = new.is_some();
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.0.remove(&rank);
                    if let Some(h) = new {
                        st.1.push((rank, h));
                        st.1.sort_by_key(|r| r.0);
                        st.1.truncate(MOST);
                    }
                    let enough = st.1.len() >= MOST && st.1[MOST - 1].0 < st.0.first().copied().unwrap_or(usize::MAX);
                    if enough {
                        stop.store(true, Ordering::SeqCst);
                    }
                    if enough || st.0.is_empty() {
                        publish(found, &st.1, true);
                    } else if fresh {
                        publish(found, &st.1, false);
                    }
                }
            };
            std::thread::scope(|sc| {
                for _ in 1..pool(work.len()) {
                    sc.spawn(worker);
                }
                worker();
            });
            whole = alive();
            let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            kept.dirty |= changed.load(Ordering::SeqCst);
            let index = kept.index.get_or_insert_with(Index::new);
            for (slot, &r) in work.into_iter().zip(&stale) {
                let (_, e) = slot.into_inner().unwrap_or_else(|e| e.into_inner());
                if !e.id.is_empty() {
                    index.insert(files[r].2.clone(), e);
                }
            }
            ranked = state.into_inner().unwrap_or_else(|e| e.into_inner()).1;
        }
    }
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if whole {
        let listed: HashSet<&PathBuf> = files.iter().map(|f| &f.2).collect();
        let index = kept.index.get_or_insert_with(Index::new);
        let before = index.len();
        index.retain(|p, _| listed.contains(p));
        kept.dirty |= kept.index.as_ref().is_some_and(|i| i.len() != before);
    }
    publish(found, &ranked, true);
    if kept.dirty && kept.saved.is_none_or(|t| t.elapsed() > SAVE_EVERY) && let Some(file) = index_file() && let Some(index) = kept.index.take() {
        kept.saved = Some(Instant::now());
        kept.dirty = save(&file, &index).is_err();
        kept.index = Some(index);
    }
    whole
}

#[cfg(windows)]
fn low_priority() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_IDLE};
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE) };
}

#[cfg(target_os = "linux")]
fn low_priority() {
    unsafe { libc::nice(19) };
}

#[cfg(not(any(windows, target_os = "linux")))]
fn low_priority() {}

pub fn warm(roots: Vec<PathBuf>) {
    std::thread::spawn(move || {
        for _ in 0..20 {
            if search(&roots, "", None, true) {
                return;
            }
            while ASKING.load(Ordering::SeqCst) > 0 {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    });
}

pub fn start(roots: Vec<PathBuf>, query: String) -> Arc<Mutex<Found>> {
    let found = Arc::new(Mutex::new(Found::default()));
    let out = Arc::downgrade(&found);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        if out.strong_count() > 0 {
            search(&roots, &query, Some(&out), false);
        }
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(text: &str, user: bool) -> Value {
        if user {
            json!({"type": "user", "cwd": "C:\\work", "message": {"role": "user", "content": text}})
        } else {
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}})
        }
    }

    fn write(file: &Path, lines: &[Value], append: bool) {
        let body: String = lines.iter().map(|l| l.to_string() + "\n").collect();
        let mut f = fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(file).unwrap();
        f.write_all(body.as_bytes()).unwrap();
    }

    fn wait(found: &Arc<Mutex<Found>>) -> Vec<String> {
        for _ in 0..500 {
            if found.lock().unwrap().done {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        found.lock().unwrap().hits.iter().map(|h| h.id.clone()).collect()
    }

    #[test]
    fn finds_said_text_in_transcripts_but_not_tool_noise() {
        let home = std::env::temp_dir().join(format!("nova-search-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        let lines = [
            said("Make the bar faster", true),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "content": "zebra in a file"}]}}),
            json!({"type": "assistant", "message": {"content": [{"type": "thinking", "thinking": "zebra thoughts"}, {"type": "text", "text": "Done.\nThe Retry-After header now waits"}]}}),
        ];
        let file = project.join("s1.jsonl");
        write(&file, &lines, false);
        let mut e = Entry::default();
        assert!(refresh(&file, &mut e, 1, 1, &|| true));
        let hit = hit(&e, "retry-after").expect("a match in the assistant text");
        assert_eq!((hit.id.as_str(), hit.title.as_str(), hit.folder.to_str(), hit.line.as_str()), ("s1", "Make the bar faster", Some("C:\\work"), "The Retry-After header now waits"));
        assert_eq!(super::hit(&e, "zebra"), None, "tool results and thinking are not searched");
        assert_eq!(snippet(&format!("{}needle", "x".repeat(40)), "needle"), format!("…{}needle", "x".repeat(12)));
        assert!(has("Ünïcode Straße", "straße") && has("ÜNÏ", "ünï") && !has("abc", "abcd"));
        assert_eq!(wait(&start(vec![home.clone()], "faster".into())), ["s1"]);
        fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn an_appended_transcript_reads_only_its_new_lines_and_a_rewritten_one_reads_again() {
        let dir = std::env::temp_dir().join(format!("nova-index-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s2.jsonl");
        write(&file, &[said("first ask", true), said("old answer", false)], false);
        let mut e = Entry::default();
        refresh(&file, &mut e, 10, 1, &|| true);
        let read = e.read;
        assert!(!refresh(&file, &mut e, 10, 1, &|| true), "an unchanged file is not read");
        write(&file, &[said("new answer", false)], true);
        fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(b"{\"type\":\"assist").unwrap();
        refresh(&file, &mut e, 20, 2, &|| true);
        assert_eq!(e.said, ["first ask", "old answer", "new answer"], "only the appended line is added, the half-written one waits");
        assert!(e.read > read && e.read < fs::metadata(&file).unwrap().len());
        write(&file, &[said("other ask", true), said("same size answer......", false)], false);
        refresh(&file, &mut e, 30, 3, &|| true);
        assert_eq!((e.said.as_slice(), e.first.as_str()), (&["other ask".to_string(), "same size answer......".into()][..], "other ask"), "a rewritten file is read from the start");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn only_lines_that_cannot_hold_said_text_are_skipped_before_parsing() {
        let blob = "x".repeat(BIG + 10);
        let line = |v: Value| v.to_string().into_bytes();
        assert!(no_said_text(&line(json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "content": blob}]}}))));
        assert!(no_said_text(&line(json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t", "name": "Write", "input": {"content": blob}}]}}))));
        assert!(!no_said_text(&line(json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "is_error": true, "content": blob}]}}))), "a blocked note comes from an error result");
        assert!(!no_said_text(&line(json!({"type": "user", "origin": {"kind": "human"}, "message": {"content": [{"type": "tool_result", "content": blob}]}}))));
        assert!(!no_said_text(&line(said(&blob, true))) && !no_said_text(&line(said(&blob, false))), "a long message someone wrote is read");
        assert!(!no_said_text(&line(json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "content": "short"}]}}))));
        let file = std::env::temp_dir().join(format!("nova-skip-{}.jsonl", std::process::id()));
        write(&file, &[said("ask", true), json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "content": format!("{blob} needle")}]}}), said("answer", false)], false);
        let mut e = Entry::default();
        refresh(&file, &mut e, 1, 1, &|| true);
        assert_eq!(e.said, ["ask", "answer"]);
        let mut cut = Entry::default();
        assert!(refresh(&file, &mut cut, 1, 1, &|| false) && cut.size == 0, "a read that is cancelled keeps what it has and stays stale");
        fs::remove_file(&file).ok();
    }

    #[test]
    fn hits_keep_the_newest_first_order_when_changed_and_new_files_are_read_after_the_index() {
        let home = std::env::temp_dir().join(format!("nova-order-{}", std::process::id()));
        let project = home.join("projects").join("C--order");
        fs::create_dir_all(&project).unwrap();
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let stamp = |f: &Path, n: u64| fs::OpenOptions::new().append(true).open(f).unwrap().set_modified(t0 + Duration::from_secs(n)).unwrap();
        let make = |id: &str, n: u64, text: &str| {
            let f = project.join(format!("{id}.jsonl"));
            write(&f, &[said(text, true)], false);
            stamp(&f, n);
            f
        };
        for (id, n) in [("o1", 1), ("o2", 2), ("o3", 3)] {
            make(id, n, "an ordered needle");
        }
        let ids = |roots: &[PathBuf]| {
            let found = Arc::new(Mutex::new(Found::default()));
            let whole = search(roots, "ordered needle", Some(&Arc::downgrade(&found)), false);
            let f = found.lock().unwrap();
            (whole, f.done, f.hits.iter().map(|h| h.id.clone()).collect::<Vec<_>>())
        };
        let roots = vec![home.clone()];
        assert_eq!(ids(&roots), (true, true, ["o3", "o2", "o1"].map(String::from).to_vec()));
        fs::OpenOptions::new().append(true).open(project.join("o1.jsonl")).unwrap().write_all((said("one more ordered needle", false).to_string() + "\n").as_bytes()).unwrap();
        stamp(&project.join("o1.jsonl"), 10);
        make("o4", 0, "a new ordered needle");
        assert_eq!(ids(&roots), (true, true, ["o1", "o3", "o2", "o4"].map(String::from).to_vec()), "the changed file moves up and the new one joins in its place");
        assert!(!search(&roots, "ordered needle", Some(&Weak::new()), false), "a query nobody waits for stops at once");
        assert_eq!(ids(&roots).2.len(), 4, "and leaves the index as it was");
        fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn the_index_round_trips_and_a_damaged_or_old_one_is_rebuilt() {
        let entry = Entry { size: 5, mtime: 6, read: 7, tail: b"}\n".to_vec(), id: "s".into(), title: "T".into(), first: "f".into(), folder: "C:\\w".into(), said: vec!["a".into(), "ü".into()] };
        let index: Index = [(PathBuf::from("p").join("s.jsonl"), entry)].into();
        let bytes = encode(&index);
        assert_eq!(decode(&bytes), Some(index));
        assert_eq!(decode(&bytes[..bytes.len() - 1]), None);
        let mut old = bytes.clone();
        old[MAGIC.len()] = 0;
        assert_eq!(decode(&old), None);
        let file = std::env::temp_dir().join(format!("nova-index-bad-{}.bin", std::process::id()));
        fs::write(&file, b"garbage").unwrap();
        assert!(load(Some(&file)).is_empty());
        fs::remove_file(&file).ok();
    }

    #[test]
    #[ignore]
    fn timing_on_real_transcripts() {
        let roots = vec![std::env::home_dir().unwrap().join(".claude")];
        *KEPT.lock().unwrap() = Kept::default();
        for q in ["zqxjvnomatch", "retry-after", "zqxjvnomatch", "retry-after"] {
            let t = Instant::now();
            let found = Arc::new(Mutex::new(Found::default()));
            search(&roots, q, Some(&Arc::downgrade(&found)), false);
            eprintln!("{q}: {:?}, {} hits", t.elapsed(), found.lock().unwrap().hits.len());
        }
        let kept = KEPT.lock().unwrap();
        let index = kept.index.as_ref().unwrap();
        let bytes = encode(index);
        let t = Instant::now();
        assert_eq!(decode(&bytes).map(|i| i.len()), Some(index.len()));
        eprintln!("{} transcripts, index {} MB, decoded in {:?}", index.len(), bytes.len() >> 20, t.elapsed());
    }

    fn library(home: &Path) -> Vec<PathBuf> {
        let project = home.join("projects").join("C--lib");
        fs::create_dir_all(&project).unwrap();
        let mut files = Vec::new();
        for n in 0..400 {
            let big = n % 20 == 0;
            let mut lines = vec![said(&format!("Session {n}: please look at the parser {}", if n % 6 == 0 { "needlexyz" } else { "plain" }), true)];
            for k in 0..(if big { 3 } else { 40 }) {
                let blob = "x".repeat(if big { 3 << 20 } else { 8 << 10 });
                lines.push(json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": format!("t{k}"), "name": "Read", "input": {"file_path": "a.rs"}}]}}));
                lines.push(json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": format!("t{k}"), "content": format!("{blob} toolonlyneedle")}]}}));
                lines.push(said(&format!("Step {k} is done and the answer is alphabeta{}", if k == 7 && n % 4 == 0 { " needlexyz" } else { "" }), false));
            }
            let file = project.join(format!("s{n:04}.jsonl"));
            write(&file, &lines, false);
            files.push(file);
        }
        files
    }

    #[test]
    #[ignore]
    fn timing_on_a_synthetic_library() {
        let home = std::env::temp_dir().join(format!("nova-synth-{}", std::process::id()));
        let files = library(&home);
        let roots = vec![home.clone()];
        let run = |q: &str| {
            let t = Instant::now();
            let found = start(roots.clone(), q.into());
            let mut first = None;
            loop {
                {
                    let f = found.lock().unwrap();
                    if first.is_none() && !f.hits.is_empty() {
                        first = Some(t.elapsed());
                    }
                    if f.done {
                        break (first, t.elapsed(), f.hits.len());
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let reset = || *KEPT.lock().unwrap() = Kept::default();
        reset();
        eprintln!("cold first search, rare word (first hit, done, hits): {:?}", run("zqxnomatch"));
        eprintln!("repeat, rare word: {:?}", run("zqxnomatch"));
        reset();
        eprintln!("cold first search, common word: {:?}", run("needlexyz"));
        eprintln!("repeat: {:?}", run("needlexyz"));
        eprintln!("other query: {:?}", run("alphabeta"));
        for n in 0..3 {
            let mut f = fs::OpenOptions::new().append(true).open(&files[n * 7]).unwrap();
            let blob = "y".repeat(2 << 20);
            let body = format!("{}\n{}\n", json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "z", "content": blob}]}}), said("fresh needlexyz line", false));
            f.write_all(body.as_bytes()).unwrap();
        }
        eprintln!("while a chat is working, rare word: {:?}", run("zqxnomatch"));
        reset();
        let abandoned = start(roots.clone(), "needlexyz".into());
        std::thread::sleep(Duration::from_millis(400));
        drop(abandoned);
        eprintln!("after an abandoned cold query: {:?}", run("zqxnomatch"));
        fs::remove_dir_all(&home).ok();
    }
}
