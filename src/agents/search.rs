use super::{AgentEvent, Message, Source, Store, parse::parse};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const MOST: usize = 50;
const MAGIC: &[u8; 8] = b"NOVAIDX1";
const VERSION: u32 = 1;
const TAIL: usize = 64;
const SAVE_EVERY: Duration = Duration::from_secs(30);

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

fn read_on(path: &Path, e: &mut Entry) {
    let Ok(mut file) = fs::File::open(path) else { return };
    if file.seek(SeekFrom::Start(e.read)).is_err() {
        return;
    }
    let (mut lines, mut line) = (BufReader::with_capacity(1 << 16, file), Vec::new());
    while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
        e.read += line.len() as u64;
        e.tail.extend_from_slice(&line[line.len().saturating_sub(TAIL)..]);
        e.tail.drain(..e.tail.len().saturating_sub(TAIL));
        if let Ok(v) = serde_json::from_slice::<Value>(&line) {
            if e.folder.is_empty() {
                e.folder = v["cwd"].as_str().unwrap_or_default().into();
            }
            for (_, ev) in parse(&v, &e.id) {
                match ev {
                    AgentEvent::Title(t) if !t.is_empty() => e.title = t,
                    AgentEvent::Text(m) if !m.thinking && !m.marker => {
                        if m.user && e.first.is_empty() {
                            e.first = m.text.chars().take(60).collect();
                        }
                        e.said.push(m.text);
                    }
                    _ => {}
                }
            }
        }
        line.clear();
    }
}

fn refresh(path: &Path, e: &mut Entry, size: u64, mtime: u64) -> bool {
    if e.size == size && e.mtime == mtime && !e.id.is_empty() {
        return false;
    }
    if e.id.is_empty() || size < e.read || !same_tail(path, e) {
        let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
        *e = Entry { id, ..Entry::default() };
    }
    read_on(path, e);
    (e.size, e.mtime) = (size, mtime);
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

fn search(kept: &mut Kept, roots: &[PathBuf], query: &str, found: &std::sync::Weak<Mutex<Found>>) {
    let files = transcripts(roots);
    let index = kept.index.get_or_insert_with(|| load(index_file().as_deref()));
    let (mut hits, mut whole) = (0, true);
    for (mtime, size, path) in &files {
        let Some(out) = found.upgrade() else {
            whole = false;
            break;
        };
        let e = index.entry(path.clone()).or_default();
        kept.dirty |= refresh(path, e, *size, *mtime);
        if hits < MOST && let Some(h) = hit(e, query) {
            let mut f = out.lock().unwrap_or_else(|e| e.into_inner());
            f.hits.push(h);
            hits += 1;
            f.done = hits == MOST;
        }
    }
    if whole {
        let listed: HashSet<&PathBuf> = files.iter().map(|f| &f.2).collect();
        let before = index.len();
        index.retain(|p, _| listed.contains(p));
        kept.dirty |= index.len() != before;
    }
    if let Some(out) = found.upgrade() {
        out.lock().unwrap_or_else(|e| e.into_inner()).done = true;
    }
    if kept.dirty && kept.saved.is_none_or(|t| t.elapsed() > SAVE_EVERY) && let Some(file) = index_file() {
        kept.saved = Some(Instant::now());
        kept.dirty = save(&file, index).is_err();
    }
}

pub fn start(roots: Vec<PathBuf>, query: String) -> Arc<Mutex<Found>> {
    let found = Arc::new(Mutex::new(Found::default()));
    let out = Arc::downgrade(&found);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        if out.strong_count() == 0 {
            return;
        }
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        search(&mut kept, &roots, &query, &out);
    });
    found
}

pub fn history(roots: &[PathBuf], id: &str) -> Vec<Message> {
    let Some(file) = roots.iter().find_map(|r| super::export::find_in(r, id)).and_then(|p| fs::File::open(p).ok()) else { return Vec::new() };
    let mut store = Store::default();
    store.apply(id, AgentEvent::Init { source: Source::External, folder: PathBuf::new(), model: String::new(), mode: String::new() });
    let mut all = Vec::new();
    for line in BufReader::with_capacity(1 << 16, file).split(b'\n').map_while(Result::ok) {
        if let Ok(v) = serde_json::from_slice::<Value>(&line) {
            store.apply_line(id, &v);
        }
        if let Some(a) = store.agents.iter_mut().find(|a| a.id == id) {
            all.extend(a.messages.drain(..a.messages.len().saturating_sub(8)));
        }
    }
    all.extend(store.agents.into_iter().find(|a| a.id == id).map(|a| a.messages).unwrap_or_default());
    all
}

pub fn window_start(all: &[Message], shown: &VecDeque<Message>) -> usize {
    let real = |m: &&Message| !m.marker && !m.thinking;
    let head: Vec<&Message> = shown.iter().filter(real).take_while(|m| !m.live).take(8).collect();
    let fits = |j: &usize| real(&&all[*j]) && all[*j..].iter().filter(real).zip(&head).all(|(a, m)| a.user == m.user && a.text == m.text);
    (0..all.len()).find(fits).unwrap_or(0)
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
        assert!(refresh(&file, &mut e, 1, 1));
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
        refresh(&file, &mut e, 10, 1);
        let read = e.read;
        assert!(!refresh(&file, &mut e, 10, 1), "an unchanged file is not read");
        write(&file, &[said("new answer", false)], true);
        fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(b"{\"type\":\"assist").unwrap();
        refresh(&file, &mut e, 20, 2);
        assert_eq!(e.said, ["first ask", "old answer", "new answer"], "only the appended line is added, the half-written one waits");
        assert!(e.read > read && e.read < fs::metadata(&file).unwrap().len());
        write(&file, &[said("other ask", true), said("same size answer......", false)], false);
        refresh(&file, &mut e, 30, 3);
        assert_eq!((e.said.as_slice(), e.first.as_str()), (&["other ask".to_string(), "same size answer......".into()][..], "other ask"), "a rewritten file is read from the start");
        fs::remove_dir_all(&dir).ok();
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
    fn history_replays_every_message_and_finds_where_the_loaded_window_starts() {
        let home = std::env::temp_dir().join(format!("nova-history-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        let lines: Vec<Value> = (0..100).map(|i| said(&format!("line {}", i % 50), i % 2 == 0)).collect();
        write(&project.join("s3.jsonl"), &lines, false);
        let all = history(std::slice::from_ref(&home), "s3");
        assert_eq!(all.len(), 100);
        assert_eq!(all[99].text, "line 49");
        let shown: VecDeque<Message> = all[36..].iter().cloned().collect();
        assert_eq!(window_start(&all, &shown), 36);
        let mut noted = shown.clone();
        noted.insert(2, Message { text: "Compacted".into(), marker: true, ..Message::default() });
        noted.insert(4, Message { text: "hmm".into(), thinking: true, ..Message::default() });
        noted.back_mut().unwrap().live = true;
        assert_eq!(window_start(&all, &noted), 36, "markers and thinking in the chat do not hide where it starts");
        assert_eq!(window_start(&all, &VecDeque::from([Message { text: "nowhere".into(), ..Message::default() }])), 0);
        fs::remove_dir_all(&home).ok();
    }

    #[test]
    #[ignore]
    fn timing_on_real_transcripts() {
        let roots = vec![std::env::home_dir().unwrap().join(".claude")];
        let mut kept = Kept::default();
        for q in ["zqxjvnomatch", "retry-after", "zqxjvnomatch", "retry-after"] {
            let t = Instant::now();
            let found = Arc::new(Mutex::new(Found::default()));
            search(&mut kept, &roots, q, &Arc::downgrade(&found));
            eprintln!("{q}: {:?}, {} hits", t.elapsed(), found.lock().unwrap().hits.len());
        }
        let index = kept.index.as_ref().unwrap();
        let bytes = encode(index);
        let t = Instant::now();
        assert_eq!(decode(&bytes).map(|i| i.len()), Some(index.len()));
        eprintln!("{} transcripts, index {} MB, decoded in {:?}", index.len(), bytes.len() >> 20, t.elapsed());
    }
}
