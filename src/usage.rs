use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub mod outcomes;
mod providers;
mod sqlite;

const HEADER: &str = "nova usage history 3";
const OLD_HEADER: &str = "nova usage history 2";
const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub write: u64,
    pub read: u64,
}

impl Tokens {
    pub fn counted(&self) -> u64 {
        self.input + self.output + self.write
    }

    fn add(&mut self, o: &Tokens) {
        (self.input, self.output, self.write, self.read) = (self.input + o.input, self.output + o.output, self.write + o.write, self.read + o.read);
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Reply {
    pub id: u64,
    pub at: u64,
    pub model: String,
    pub tokens: Tokens,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Transcript {
    pub path: PathBuf,
    pub size: u64,
    pub modified: u64,
    pub session: bool,
    pub provider: String,
    pub project: String,
    pub prompts: Vec<u64>,
    pub replies: Vec<Reply>,
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

pub fn parse_codex(mut read: impl BufRead, key: &str) -> Transcript {
    let mut t = Transcript { session: true, provider: "codex".into(), ..Transcript::default() };
    let (mut model, mut last, mut buf) = (String::new(), Tokens::default(), Vec::new());
    while read.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
        let line = std::str::from_utf8(&buf).unwrap_or_default();
        let wanted = ["session_meta", "turn_context", "token_count", "user_message"].iter().any(|k| line.contains(k));
        if let Some(v) = wanted.then(|| serde_json::from_str::<Value>(line).ok()).flatten() {
            let (p, at) = (&v["payload"], v["timestamp"].as_str().and_then(crate::agents::parse::instant).unwrap_or(0));
            if t.project.is_empty() {
                t.project = p["cwd"].as_str().unwrap_or_default().replace(['\t', '\n', '\r'], " ");
            }
            match (v["type"].as_str(), p["type"].as_str()) {
                (Some("turn_context"), _) => model = p["model"].as_str().map_or(model, |m| format!("codex:{m}")),
                (_, Some("user_message")) => t.prompts.push(at),
                (_, Some("token_count")) => {
                    let u = &p["info"]["total_token_usage"];
                    let n = |k: &str| u[k].as_u64().unwrap_or(0);
                    let cached = n("cached_input_tokens");
                    let now = Tokens { input: n("input_tokens").saturating_sub(cached + n("cache_write_input_tokens")), output: n("output_tokens"), write: n("cache_write_input_tokens"), read: cached };
                    let base = if now.counted() + now.read < last.counted() + last.read { Tokens::default() } else { last };
                    let grew = Tokens { input: now.input.saturating_sub(base.input), output: now.output.saturating_sub(base.output), write: now.write.saturating_sub(base.write), read: now.read.saturating_sub(base.read) };
                    last = now;
                    if grew.counted() + grew.read > 0 {
                        let id = fnv(&format!("{key}#{}", t.replies.len()));
                        t.replies.push(Reply { id, at, model: if model.is_empty() { "codex:".into() } else { model.clone() }, tokens: grew });
                    }
                }
                _ => {}
            }
        }
        buf.clear();
    }
    t
}

pub fn parse(mut read: impl BufRead, session: bool) -> Transcript {
    let mut t = Transcript { session, provider: "claude".into(), ..Transcript::default() };
    let (mut at_id, mut buf) = (HashMap::<u64, usize>::new(), Vec::new());
    while read.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
        let line = std::str::from_utf8(&buf).unwrap_or_default();
        // a raw `"tool_result"` only appears as JSON syntax, so it marks tool output rather than a typed prompt
        let wanted = (line.contains("\"type\":\"assistant\"") && line.contains("\"usage\"")) || (line.contains("\"type\":\"user\"") && !line.contains("\"tool_result\""));
        if let Some(v) = wanted.then(|| serde_json::from_str::<Value>(line).ok()).flatten() {
            if t.project.is_empty() {
                t.project = v["cwd"].as_str().unwrap_or_default().replace(['\t', '\n', '\r'], " ");
            }
            let at = v["timestamp"].as_str().and_then(crate::agents::parse::instant).unwrap_or(0);
            match v["type"].as_str() {
                Some("assistant") => {
                    if let Some(r) = reply(&v["message"], at) {
                        match at_id.get(&r.id) {
                            Some(&i) => {
                                let (old, new) = (&mut t.replies[i].tokens, r.tokens);
                                *old =Tokens { input: old.input.max(new.input), output: old.output.max(new.output), write: old.write.max(new.write), read: old.read.max(new.read) };
                            }
                            None => {
                                at_id.insert(r.id, t.replies.len());
                                t.replies.push(r);
                            }
                        }
                    }
                }
                Some("user") if prompt(&v) => t.prompts.push(at),
                _ => {}
            }
        }
        buf.clear();
    }
    t
}

fn reply(m: &Value, at: u64) -> Option<Reply> {
    let u = m["usage"].as_object()?;
    let model = m["model"].as_str().filter(|m| !m.starts_with('<'))?;
    let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
    let tokens = Tokens { input: n("input_tokens"), output: n("output_tokens"), write: n("cache_creation_input_tokens"), read: n("cache_read_input_tokens") };
    Some(Reply { id: fnv(m["id"].as_str()?), at, model: model.trim_end_matches("[1m]").to_string(), tokens })
}

fn prompt(v: &Value) -> bool {
    v["isSidechain"] != true
        && v["isMeta"] != true
        && match &v["message"]["content"] {
            Value::String(_) => true,
            Value::Array(blocks) => !blocks.iter().any(|b| b["type"] == "tool_result"),
            _ => false,
        }
}

fn list(dir: &Path) -> Vec<(PathBuf, bool)> {
    std::fs::read_dir(dir).map_or_else(|_| Vec::new(), |d| d.flatten().map(|e| (e.path(), e.file_type().is_ok_and(|t| t.is_dir()))).collect())
}

fn jsonl(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "jsonl")
}

fn rollout(p: &Path) -> bool {
    jsonl(p) && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rollout-"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Claude(bool),
    Codex,
    Gemini,
    Copilot,
    Grok,
    Kiro,
    Opencode,
    Antigravity,
    Chats,
}

pub fn transcripts(roots: &[PathBuf], home: Option<&Path>, chats: Option<&Path>) -> Vec<(PathBuf, Kind)> {
    let mut found = Vec::new();
    for (project, _) in roots.iter().flat_map(|r| list(&r.join("projects"))).filter(|e| e.1) {
        for (path, dir) in list(&project) {
            if dir {
                found.extend(list(&path.join("subagents")).into_iter().filter(|(p, d)| !d && jsonl(p)).map(|(p, _)| (p, Kind::Claude(false))));
            } else if jsonl(&path) {
                found.push((path, Kind::Claude(true)));
            }
        }
    }
    let mut rollouts = Vec::new();
    roots.iter().for_each(|r| crate::agents::import::rollouts(&r.join("sessions"), &mut rollouts));
    found.extend(rollouts.into_iter().filter(|p| rollout(p)).map(|p| (p, Kind::Codex)));
    found.extend(home.map(providers::found).unwrap_or_default());
    found.extend(home.map(|_| crate::accounts::homes()).into_iter().flatten().flat_map(|h| providers::found(&h)));
    found.extend(chats.map(|p| (p.to_path_buf(), Kind::Chats)));
    found
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let of = |p: &Path| std::fs::metadata(p).ok().and_then(|m| Some((m.len(), m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)));
    let (size, modified) = of(path)?;
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let extra = path.extension().filter(|e| *e == "db").and_then(|_| of(Path::new(&wal))).unwrap_or_default();
    Some((size + extra.0, modified.max(extra.1)))
}

fn local(path: &Path, session: bool, mut t: Transcript) -> Transcript {
    let chat = if session { path.file_stem() } else { path.parent().and_then(Path::parent).and_then(Path::file_name) };
    let own = chat.and_then(|c| crate::local::chat(&c.to_string_lossy()));
    if let Some((server, _)) = own.as_deref().and_then(crate::local::split) {
        t.provider = crate::local::ID.into();
        t.replies.iter_mut().for_each(|r| r.model = crate::local::id(server, &r.model));
    }
    t
}

fn read(path: &Path, kind: Kind) -> Vec<Transcript> {
    let file = || std::fs::File::open(path).ok().map(std::io::BufReader::new);
    match kind {
        Kind::Claude(session) => file().map(|r| local(path, session, parse(r, session))).into_iter().collect(),
        Kind::Codex => file().map(|r| parse_codex(r, &path.display().to_string())).into_iter().collect(),
        other => providers::read(path, other),
    }
}

pub fn scan(found: Vec<(PathBuf, Kind)>, old: Vec<Transcript>, progress: &(dyn Fn(usize, usize) + Sync)) -> (Vec<Transcript>, bool) {
    let before = old.len();
    let mut kept: HashMap<PathBuf, Vec<Transcript>> = HashMap::new();
    old.into_iter().for_each(|t| kept.entry(t.path.clone()).or_default().push(t));
    let (mut out, mut todo) = (Vec::new(), Vec::new());
    for (path, kind) in found {
        let Some((size, modified)) = stamp(&path) else { continue };
        match kept.remove(&path).filter(|all| all.iter().all(|t| t.size == size && t.modified == modified)) {
            Some(all) => out.extend(all),
            None => todo.push((path, kind, size, modified)),
        }
    }
    let changed = !todo.is_empty() || out.len() != before;
    let (next, done, parsed) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(Vec::new()));
    progress(0, todo.len());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4) {
            s.spawn(|| {
                crate::platform::low_priority(false);
                while let Some((path, kind, size, modified)) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut all = read(path, *kind);
                    if all.is_empty() {
                        all.push(Transcript::default());
                    }
                    let all = all.into_iter().map(|t| Transcript { path: path.clone(), size: *size, modified: *modified, ..t });
                    parsed.lock().unwrap_or_else(|e| e.into_inner()).extend(all);
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1, todo.len());
                }
            });
        }
    });
    out.extend(parsed.into_inner().unwrap_or_else(|e| e.into_inner()));
    out.sort_by(|a, b| a.path.cmp(&b.path));
    (out, changed)
}

pub fn cache_path() -> Option<PathBuf> {
    crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join("usage-history.txt"))
}

pub fn render(files: &[Transcript]) -> String {
    let mut s = format!("{HEADER}\n");
    for t in files {
        _ = writeln!(s, "F\t{}\t{}\t{}\t{}\t{}\t{}", t.size, t.modified, u8::from(t.session), t.provider, t.path.display(), t.project);
        if !t.prompts.is_empty() {
            _ = writeln!(s, "P\t{}", t.prompts.iter().map(u64::to_string).collect::<Vec<_>>().join(","));
        }
        for r in &t.replies {
            let k = &r.tokens;
            _ = writeln!(s, "R\t{:x}\t{}\t{}\t{}\t{}\t{}\t{}", r.id, r.at, r.model, k.input, k.output, k.write, k.read);
        }
    }
    s
}

pub fn load(text: &str) -> Vec<Transcript> {
    let mut lines = text.lines();
    let fields = match lines.next() {
        Some(HEADER) => 7,
        Some(OLD_HEADER) => 6,
        _ => return Vec::new(),
    };
    let mut files: Vec<Transcript> = Vec::new();
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok());
        match (f[0], files.last_mut()) {
            ("F", _) if f.len() == fields => {
                let (Some(size), Some(modified)) = (n(1), n(2)) else { continue };
                let (path, project) = (PathBuf::from(f[fields - 2]), f[fields - 1].into());
                let provider = match fields {
                    7 => f[4].to_string(),
                    _ if rollout(&path) => "codex".into(),
                    _ => "claude".into(),
                };
                files.push(Transcript { path, size, modified, session: f[3] == "1", provider, project, ..Transcript::default() });
            }
            ("P", Some(t)) if f.len() == 2 => t.prompts = f[1].split(',').filter_map(|v| v.parse().ok()).collect(),
            ("R", Some(t)) if f.len() == 8 => {
                let (Ok(id), Some(at), Some(input), Some(output), Some(write), Some(read)) = (u64::from_str_radix(f[1], 16), n(2), n(4), n(5), n(6), n(7)) else { continue };
                t.replies.push(Reply { id, at, model: f[3].to_string(), tokens: Tokens { input, output, write, read } });
            }
            _ => {}
        }
    }
    files
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Range {
    Today,
    Week,
    #[default]
    Month,
    All,
}

pub const RANGES: [(Range, &str); 4] = [(Range::Today, "Today"), (Range::Week, "7 days"), (Range::Month, "30 days"), (Range::All, "All time")];

#[derive(Default, Debug)]
pub struct Bucket {
    pub label: String,
    pub by: HashMap<String, Tokens>,
}

impl Bucket {
    pub fn total(&self) -> Tokens {
        let mut t = Tokens::default();
        self.by.values().for_each(|b| t.add(b));
        t
    }
}

pub type Models = HashMap<String, [u64; 2]>;

fn mix(into: &mut Models, from: &Models) {
    for (m, [tokens, replies]) in from {
        let to = into.entry(m.clone()).or_default();
        *to = [to[0] + tokens, to[1] + replies];
    }
}

pub fn bands(by: &Models) -> Vec<(&str, f32)> {
    let unit = usize::from(by.values().all(|v| v[0] == 0));
    let total: u64 = by.values().map(|v| v[unit]).sum();
    let mut all: Vec<(&str, u64)> = by.iter().map(|(m, v)| (m.as_str(), v[unit])).filter(|b| b.1 > 0).collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    all.into_iter().map(|(m, v)| (m, v as f32 / total as f32)).collect()
}

#[derive(Default, Debug)]
pub struct Project {
    pub path: String,
    pub name: String,
    pub sessions: usize,
    pub tokens: Tokens,
    pub by: Models,
}

#[derive(Default, Debug, PartialEq)]
pub struct Provider {
    pub id: String,
    pub sessions: usize,
    pub messages: usize,
    pub tokens: Tokens,
    pub reported: bool,
    pub fixes: [usize; 3],
    pub hunks: [usize; 2],
    pub by: Models,
}

impl Provider {
    pub fn name(&self) -> &str {
        match self.id.as_str() {
            "claude" => "Claude",
            crate::local::ID => "Local models",
            id => crate::agents::acp::PROVIDERS.iter().find(|p| p.id == id).map_or(id, |p| p.name),
        }
    }
}

#[derive(Default, Debug)]
pub struct Summary {
    pub step: &'static str,
    pub models: Vec<String>,
    pub buckets: Vec<Bucket>,
    pub projects: Vec<Project>,
    pub temporary: Models,
    pub providers: Vec<Provider>,
    pub sessions: usize,
    pub messages: usize,
    pub tokens: Tokens,
}

pub fn civil(day: i64) -> (i64, usize, i64) {
    let z = day + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m as usize, doy - (153 * mp + 2) / 5 + 1)
}

fn first_of(y: i64, m: usize) -> i64 {
    let (y, m) = if m > 12 { (y + 1, 1) } else { (y, m) };
    crate::agents::parse::instant(&format!("{y}-{m:02}-01T00:00Z")).map_or(0, |t| t as i64 / DAY)
}

pub fn label(day: i64, step: &str) -> String {
    if step == "hour" {
        return format!("{:02}:00", day.rem_euclid(24));
    }
    let (y, m, d) = civil(day);
    if step == "month" { format!("{} {y}", MONTHS[m - 1]) } else { format!("{} {d}", MONTHS[m - 1]) }
}

pub fn placed(folder: &str) -> bool {
    let f = folder.replace('\\', "/").to_lowercase() + "/";
    ["/tmp/", "/private/tmp/", "/var/folders/"].iter().any(|t| f.starts_with(t)) || ["/appdata/local/temp/", "/nova/scratch/", "/scratch-workspaces/"].iter().any(|t| f.contains(t))
}

pub fn temporary(folder: &str) -> bool {
    let f = folder.replace('\\', "/").to_lowercase();
    let marked = f.split('/').any(|p| p.starts_with("scratch-") || p.starts_with("agent-") || p == "scratchpad");
    marked || placed(folder) || f.contains("/.claude/worktrees")
}

fn from_chats(f: &Transcript) -> bool {
    f.path.file_name().is_some_and(|n| n == "chats.json")
}

pub fn summary(files: &[Transcript], outcomes: &[outcomes::Outcome], range: Range, now: u64, offset: i64) -> Summary {
    let hourly = range == Range::Today;
    let day = |t: u64| (t as i64 + offset).div_euclid(if hourly { HOUR } else { DAY });
    let today = if hourly { (now as i64 + offset).div_euclid(DAY) * 24 + 23 } else { day(now) };
    let week = |d: i64| d - (d + 3).rem_euclid(7);
    let first = files.iter().flat_map(|f| f.replies.iter().map(|r| r.at).chain(f.prompts.iter().copied())).filter(|&t| t > 0).min().map_or(today, day).min(today);
    let (step, mut d) = match range {
        Range::Today => ("hour", today - 23),
        Range::Week => ("day", today - 6),
        Range::Month => ("day", today - 29),
        Range::All if today - first <= 26 * 7 => ("week", week(first)),
        Range::All => ("month", first_of(civil(first).0, civil(first).1)),
    };
    let mut starts = Vec::new();
    while d <= today {
        starts.push(d);
        d = match step {
            "hour" | "day" => d + 1,
            "week" => d + 7,
            _ => first_of(civil(d).0, civil(d).1 + 1),
        };
    }
    let slot = |t: u64| Some(day(t)).filter(|&k| t > 0 && k >= starts[0] && k <= today).map(|k| starts.partition_point(|&b| b <= k) - 1);
    let mut s = Summary { step, buckets: starts.iter().map(|&d| Bucket { label: label(d, step), ..Bucket::default() }).collect(), ..Summary::default() };
    let (mut seen, mut projects, mut rows) = (HashSet::new(), HashMap::<String, Project>::new(), HashMap::<String, Provider>::new());
    let own: HashSet<&str> = files.iter().filter(|f| !from_chats(f)).map(|f| f.provider.as_str()).collect();
    for f in files.iter().filter(|f| !from_chats(f) || !own.contains(f.provider.as_str())) {
        let (mut tokens, mut messages, mut by) = (Tokens::default(), 0, Models::new());
        for r in f.replies.iter().filter(|r| seen.insert(r.id)) {
            if let Some(i) = slot(r.at) {
                s.buckets[i].by.entry(r.model.clone()).or_default().add(&r.tokens);
                tokens.add(&r.tokens);
                messages += 1;
                let of = by.entry(r.model.clone()).or_default();
                *of = [of[0] + r.tokens.counted(), of[1] + 1];
            }
        }
        messages += f.prompts.iter().filter(|&&t| slot(t).is_some()).count();
        let used = f.session && messages > 0;
        s.tokens.add(&tokens);
        s.sessions += usize::from(used);
        s.messages += messages;
        if messages > 0 {
            let row = rows.entry(f.provider.clone()).or_insert_with(|| Provider { id: f.provider.clone(), ..Provider::default() });
            (row.sessions, row.messages) = (row.sessions + usize::from(used), row.messages + messages);
            row.tokens.add(&tokens);
            mix(&mut row.by, &by);
        }
        if temporary(&f.project) {
            mix(&mut s.temporary, &by);
            continue;
        }
        let (key, name) = match crate::config::folder_name(Path::new(&f.project)) {
            Some(n) => (f.project.as_str(), n),
            None if f.project.is_empty() => ("", "Unknown folder".into()),
            None => ("scratch", "Scratch folders".into()),
        };
        let path = if key == f.project { key.to_string() } else { String::new() };
        let row = projects.entry(key.to_string()).or_insert_with(|| Project { path, name, ..Project::default() });
        row.tokens.add(&tokens);
        mix(&mut row.by, &by);
        row.sessions += usize::from(used);
    }
    let mut models: HashMap<&String, u64> = HashMap::new();
    s.buckets.iter().flat_map(|b| &b.by).for_each(|(m, t)| *models.entry(m).or_default() += t.counted());
    let mut models: Vec<(&String, u64)> = models.into_iter().filter(|m| m.1 > 0).collect();
    models.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    s.models = models.into_iter().map(|m| m.0.clone()).collect();
    s.projects = projects.into_values().filter(|p| p.sessions > 0 || p.tokens.counted() > 0).collect();
    s.projects.sort_by(|a, b| b.tokens.counted().cmp(&a.tokens.counted()).then(b.sessions.cmp(&a.sessions)).then(a.name.cmp(&b.name)));
    for o in outcomes.iter().filter(|o| slot(o.at).is_some()) {
        let row = rows.entry(o.provider.clone()).or_insert_with(|| Provider { id: o.provider.clone(), ..Provider::default() });
        match (o.kind.as_str(), o.result.as_str()) {
            ("ci", "sent") => row.fixes[0] += 1,
            ("ci", "pass") => row.fixes[1] += 1,
            ("ci", "fail") => row.fixes[2] += 1,
            ("hunk", "accept") => row.hunks[0] += 1,
            ("hunk", "reject") => row.hunks[1] += 1,
            _ => {}
        }
    }
    s.providers = rows.into_values().map(|p| Provider { reported: own.contains(p.id.as_str()) && !providers::QUIET.contains(&p.id.as_str()), ..p }).collect();
    s.providers.sort_by(|a, b| b.sessions.cmp(&a.sessions).then(b.messages.cmp(&a.messages)).then(a.id.cmp(&b.id)));
    for p in s.providers.iter().filter(|p| p.tokens.counted() == 0) {
        for (m, _) in bands(&p.by) {
            if !s.models.iter().any(|k| k == m) {
                s.models.push(m.to_string());
            }
        }
    }
    s
}

#[derive(Default)]
pub struct History {
    pub files: Arc<Vec<Transcript>>,
    pub outcomes: Arc<Vec<outcomes::Outcome>>,
    pub version: u64,
    pub loaded: bool,
    pub scanning: Option<(usize, usize)>,
    pub insights: Option<Instant>,
    pub report: Option<Result<PathBuf, String>>,
}

pub type Hub = Arc<Mutex<History>>;

pub fn lock(hub: &Hub) -> MutexGuard<'_, History> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

fn publish(hub: &Hub, files: Vec<Transcript>, scanning: Option<(usize, usize)>) {
    let mut h = lock(hub);
    (h.files, h.scanning, h.loaded) = (Arc::new(files), scanning, true);
    h.version += 1;
}

pub fn refresh(hub: &Hub, roots: Vec<PathBuf>, home: Option<PathBuf>, cache: Option<PathBuf>) {
    let old = {
        let mut h = lock(hub);
        if h.scanning.is_some() {
            return;
        }
        h.scanning = Some((0, 0));
        h.loaded.then(|| h.files.clone())
    };
    let hub = hub.clone();
    std::thread::spawn(move || {
        let said = outcomes::path().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Vec::new, |t| outcomes::parse(&t));
        lock(&hub).outcomes = Arc::new(said);
        let old = match old {
            Some(files) => (*files).clone(),
            None => {
                let files = cache.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Vec::new, |t| load(&t));
                publish(&hub, files.clone(), Some((0, 0)));
                files
            }
        };
        let chats = crate::config::dir().filter(|_| cache.is_some()).map(|d| d.join("chats.json"));
        let found = transcripts(&roots, home.as_deref(), chats.as_deref());
        let (files, changed) = scan(found, old, &|done, total| lock(&hub).scanning = Some((done, total)));
        if let Some(path) = cache.filter(|_| changed) {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, render(&files)).is_ok() {
                _ = std::fs::rename(&tmp, &path);
            }
        }
        publish(&hub, files, None);
    });
}

pub fn newest_report(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    let since = since - std::time::Duration::from_secs(2);
    let fresh = |p: &Path| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("report-") && n.ends_with(".html"));
    list(dir).into_iter().filter(|(p, d)| !d && fresh(p)).filter_map(|(p, _)| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p))).filter(|(m, _)| *m >= since).max().map(|(_, p)| p)
}

pub fn insights(hub: &Hub, folder: PathBuf, env: Vec<(String, String)>) {
    {
        let mut h = lock(hub);
        if h.insights.is_some() {
            return;
        }
        (h.insights, h.report) = (Some(Instant::now()), None);
    }
    let hub = hub.clone();
    std::thread::spawn(move || {
        let since = SystemTime::now();
        let home = env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v)).or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from)).or_else(|| std::env::home_dir().map(|h| h.join(".claude")));
        let said = crate::agents::slash::cli(&["-p".into(), "/insights".into(), "--no-session-persistence".into()], Some(&folder), &env);
        let report = match (home.and_then(|h| newest_report(&h.join("usage-data"), since)), said) {
            (Some(path), _) => {
                _ = crate::platform::open(&path);
                Ok(path)
            }
            (None, Ok(text)) => Err(text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Claude Code wrote no report").to_string()),
            (None, Err(e)) => Err(e),
        };
        let mut h = lock(&hub);
        (h.insights, h.report) = (None, Some(report));
    });
}

pub fn demo(now: u64) -> Vec<Transcript> {
    let projects = [("C:/Users/you/Documents/nova", 9), ("C:/Users/you/Documents/portfolio", 4), ("C:/Users/you/Documents/tickr", 3), ("C:/Users/you/Documents/crystal-os", 2), ("C:/Users/you/AppData/Local/nova/scratch/1-2", 1)];
    let mut seed = 7u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let mut files = Vec::new();
    for (p, (folder, weight)) in projects.iter().enumerate() {
        for day in 0..120u64 {
            if next(10) >= *weight + 2 || (day >= 70 && p >= 3) {
                continue;
            }
            let start = now - day * 86_400 - next(30_000);
            let model = ["claude-opus-5-5", "claude-sonnet-5-5", "codex:gpt-6.2-astra", "claude-haiku-5-5", "claude-fable-5-2", "gemini:gemini-3.8-flash", "kiro:claude-opus-5.5"][(next(7) as usize + p) % 7];
            let provider = crate::agents::acp::provider(model).map_or("claude", |p| p.0.id);
            let scale = u64::from(!providers::QUIET.contains(&provider));
            let replies = (0..2 + next(14)).map(|i| Reply { id: fnv(&format!("{folder}{day}{i}")), at: start + i * 90, model: model.into(), tokens: Tokens { input: (40 + next(400)) * scale, output: (300 + next(2_400)) * scale, write: (2_000 + next(9_000)) * scale, read: (30_000 + next(160_000)) * scale } }).collect();
            files.push(Transcript { path: PathBuf::from(format!("demo/{p}/{day}.jsonl")), session: true, provider: provider.into(), project: folder.to_string(), prompts: vec![start; 1 + next(4) as usize], replies, ..Transcript::default() });
        }
    }
    files
}

pub fn show_demo(hub: &Hub) {
    let mut h = lock(hub);
    if !h.loaded {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        (h.files, h.outcomes, h.loaded, h.version) = (Arc::new(demo(now)), Arc::new(outcomes::demo(now)), true, h.version + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: &str = concat!(
        r#"{"type":"user","cwd":"C:\\work\\nova","timestamp":"2026-12-08T03:00:00Z","message":{"role":"user","content":"hello"}}"#, "\n",
        r#"{"type":"assistant","timestamp":"2026-12-08T03:00:05Z","message":{"id":"msg_1","model":"claude-opus-5","usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000}}}"#, "\n",
        r#"{"type":"assistant","timestamp":"2026-12-08T03:00:06Z","message":{"id":"msg_1","model":"claude-opus-5","usage":{"input_tokens":10,"output_tokens":40,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000}}}"#, "\n",
        r#"{"type":"user","timestamp":"2026-12-08T03:00:07Z","message":{"role":"user","content":[{"type":"tool_result","content":"ok"}]}}"#, "\n",
        r#"{"type":"assistant","timestamp":"2026-12-08T03:00:09Z","message":{"id":"msg_2","model":"<synthetic>","usage":{"input_tokens":0,"output_tokens":0}}}"#, "\n",
        r#"{"type":"assistant","timestamp":"2026-12-08T05:30:00Z","message":{"id":"msg_3","model":"claude-haiku-5-5","usage":{"input_tokens":1,"output_tokens":2}}}"#, "\n",
    );

    #[test]
    fn a_message_split_over_several_lines_counts_once_and_tool_results_are_not_prompts() {
        let t = parse(LINES.as_bytes(), true);
        assert_eq!(t.project, r"C:\work\nova");
        assert_eq!(t.prompts.len(), 1);
        assert_eq!(t.replies.len(), 2, "the synthetic reply is skipped");
        assert_eq!(t.replies[0].tokens, Tokens { input: 10, output: 40, write: 100, read: 1000 });
        assert_eq!((t.replies[0].model.as_str(), t.replies[1].model.as_str()), ("claude-opus-5", "claude-haiku-5-5"));
    }

    #[test]
    fn days_follow_the_local_time_zone_and_projects_merge_by_folder() {
        let t = parse(LINES.as_bytes(), true);
        let now = crate::agents::parse::instant("2026-12-08T12:00:00Z").unwrap();
        let utc = summary(std::slice::from_ref(&t), &[], Range::Week, now, 0);
        assert_eq!(utc.buckets.last().map(|b| (b.label.as_str(), b.total().counted())), Some(("Dec 8", 153)));
        let toronto = summary(std::slice::from_ref(&t), &[], Range::Week, now, -5 * 3600);
        let (dec7, dec8) = (&toronto.buckets[5], &toronto.buckets[6]);
        assert_eq!((dec7.label.as_str(), dec7.total().counted(), dec8.label.as_str(), dec8.total().counted()), ("Dec 7", 150, "Dec 8", 3));
        let again = Transcript { path: "b.jsonl".into(), replies: vec![Reply { id: 9, at: now - 60, model: "claude-sonnet-5-5".into(), tokens: Tokens { input: 1000, ..Tokens::default() } }], ..t.clone() };
        let s = summary(&[t.clone(), again, t], &[], Range::Month, now, 0);
        assert_eq!(s.models, ["claude-sonnet-5-5", "claude-opus-5", "claude-haiku-5-5"], "models go most tokens first");
        assert_eq!((s.projects.len(), s.projects[0].name.as_str(), s.projects[0].sessions, s.projects[0].tokens.counted()), (1, if cfg!(windows) { "nova" } else { r"C:\work\nova" }, 3, 1153), "a Windows folder is one name on Unix");
        assert_eq!((s.sessions, s.tokens.read), (3, 1000), "a message copied into a resumed transcript counts once");
    }

    #[test]
    fn today_counts_by_the_local_hour_and_leaves_yesterday_out() {
        let t = parse(LINES.as_bytes(), true);
        let now = crate::agents::parse::instant("2026-12-08T12:00:00Z").unwrap();
        let s = summary(std::slice::from_ref(&t), &[], Range::Today, now, -5 * 3600);
        let used: Vec<(&str, u64)> = s.buckets.iter().filter(|b| b.total().counted() > 0).map(|b| (b.label.as_str(), b.total().counted())).collect();
        assert_eq!((s.step, s.buckets.len(), used), ("hour", 24, vec![("00:00", 3)]), "the evening before is another day in Toronto");
        assert_eq!((s.sessions, s.messages), (1, 1), "a session begun yesterday and used today counts");
        let utc = summary(std::slice::from_ref(&t), &[], Range::Today, now, 0);
        assert_eq!((utc.sessions, utc.buckets[3].total().counted(), utc.buckets[5].total().counted()), (1, 150, 3));
    }

    #[test]
    fn temporary_folders_count_in_the_totals_but_are_not_listed_as_projects() {
        for f in [r"C:\Users\a\AppData\Local\nova\scratch\1-2", r"C:\Users\a\AppData\Local\Temp\nova148\work", r"C:\work\nova\.claude\worktrees\agent-ac50", r"C:\x\scratch-workspaces\e\scratch-2026-11-12-df0ed7", "/tmp/probe"] {
            assert!(temporary(f), "{f}");
        }
        for f in [r"C:\Users\a\Documents\nova", "/home/a/code/agents", r"C:\work\scratchy"] {
            assert!(!temporary(f), "{f}");
        }
        let t = parse(LINES.as_bytes(), true);
        let now = crate::agents::parse::instant("2026-12-08T12:00:00Z").unwrap();
        let temp = Transcript { path: "t.jsonl".into(), project: r"C:\Users\a\AppData\Local\Temp\probe".into(), replies: vec![Reply { id: 7, at: now - 60, model: "claude-sonnet-5-5".into(), tokens: Tokens { input: 1000, ..Tokens::default() } }], ..t.clone() };
        let s = summary(&[t, temp], &[], Range::Week, now, 0);
        assert_eq!((s.sessions, s.tokens.counted(), s.projects.len()), (2, 1153, 1));
        assert_eq!(bands(&s.temporary), [("claude-sonnet-5-5", 1.0)]);
    }

    #[test]
    fn a_share_splits_by_the_tokens_of_its_models_or_by_their_replies_when_none_are_counted() {
        let t = parse(LINES.as_bytes(), true);
        let now = crate::agents::parse::instant("2026-12-08T12:00:00Z").unwrap();
        let reply = |id, model: &str| Reply { id, at: now - 60, model: model.into(), tokens: Tokens::default() };
        let quiet = Transcript { path: "k.jsonl".into(), provider: "kiro".into(), replies: vec![reply(21, "kiro:a"), reply(22, "kiro:a"), reply(23, "kiro:a"), reply(24, "kiro:b")], ..t.clone() };
        let s = summary(&[Transcript { provider: "claude".into(), ..t }, quiet], &[], Range::Week, now, 0);
        let by = |id: &str| bands(&s.providers.iter().find(|p| p.id == id).unwrap().by);
        assert_eq!(by("claude"), [("claude-opus-5", 150.0 / 153.0), ("claude-haiku-5-5", 3.0 / 153.0)]);
        assert_eq!(by("kiro"), [("kiro:a", 0.75), ("kiro:b", 0.25)]);
        assert_eq!(bands(&s.projects[0].by), by("claude"));
        assert_eq!(s.models, ["claude-opus-5", "claude-haiku-5-5", "kiro:a", "kiro:b"], "the legend names every colour");
    }

    #[test]
    fn the_cache_keeps_unchanged_files_and_reads_changed_ones_again() {
        let root = std::env::temp_dir().join(format!("nova-usage-test-{}", std::process::id()));
        let folder = root.join("projects").join("C--work-nova");
        std::fs::create_dir_all(folder.join("abc").join("subagents")).unwrap();
        let (main, side) = (folder.join("abc.jsonl"), folder.join("abc").join("subagents").join("agent-1.jsonl"));
        let first: String = LINES.lines().take(3).map(|l| format!("{l}\n")).collect();
        std::fs::write(&main, &first).unwrap();
        std::fs::write(&side, LINES.lines().last().unwrap()).unwrap();
        let roots = [root.clone()];
        let found = || transcripts(&roots, None, None);
        let (files, changed) = scan(found(), Vec::new(), &|_, _| {});
        assert!(changed && files.len() == 2 && files.iter().filter(|f| f.session).count() == 1);
        let cached = load(&render(&files));
        assert_eq!(cached, files);
        let reads = AtomicUsize::new(0);
        let (same, changed) = scan(found(), cached, &|_, total| _ = reads.fetch_max(total, Ordering::Relaxed));
        assert!(!changed && same == files && reads.load(Ordering::Relaxed) == 0);
        std::fs::write(&main, LINES).unwrap();
        let (fresh, changed) = scan(found(), same, &|_, total| _ = reads.fetch_max(total, Ordering::Relaxed));
        assert!(changed && reads.load(Ordering::Relaxed) == 1);
        assert_eq!([&files, &fresh].map(|all| all.iter().find(|f| f.session).map(|f| f.replies.len())), [Some(1), Some(2)]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_codex_rollout_counts_what_each_token_count_added_and_is_found_beside_claude() {
        let rollout = concat!(
            r#"{"timestamp":"2026-12-08T03:00:00Z","type":"session_meta","payload":{"id":"s1","cwd":"C:\\work\\tickr"}}"#, "\n",
            r#"{"timestamp":"2026-12-08T03:00:01Z","type":"turn_context","payload":{"cwd":"C:\\work\\tickr","model":"gpt-6-luna"}}"#, "\n",
            r#"{"timestamp":"2026-12-08T03:00:02Z","type":"event_msg","payload":{"type":"user_message","message":"hi"}}"#, "\n",
            r#"{"timestamp":"2026-12-08T03:00:05Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":600,"output_tokens":50}}}}"#, "\n",
            r#"{"timestamp":"2026-12-08T03:00:06Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":600,"output_tokens":50}}}}"#, "\n",
            r#"{"timestamp":"2026-12-08T03:00:09Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":2500,"cached_input_tokens":1800,"output_tokens":90}}}}"#, "\n",
        );
        let t = parse_codex(rollout.as_bytes(), "r");
        assert_eq!((t.project.as_str(), t.prompts.len(), t.replies.len()), (r"C:\work\tickr", 1, 2), "a repeated total adds nothing");
        assert_eq!(t.replies[1].tokens, Tokens { input: 300, output: 40, write: 0, read: 1200 });
        assert!(t.replies.iter().all(|r| r.model == "codex:gpt-6-luna"));
        let root = std::env::temp_dir().join(format!("nova-usage-codex-{}", std::process::id()));
        let day = root.join("sessions").join("2026").join("12").join("08");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(day.join("rollout-2026-12-08T03-00-00-s1.jsonl"), rollout).unwrap();
        std::fs::write(day.join("notes.jsonl"), "").unwrap();
        let (files, _) = scan(transcripts(std::slice::from_ref(&root), None, None), Vec::new(), &|_, _| {});
        assert_eq!(files.iter().map(|f| (f.replies.len(), f.project.as_str())).collect::<Vec<_>>(), [(2, r"C:\work\tickr")]);
        assert_eq!(load(&render(&files)), files, "the cache keeps the model");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_cache_from_the_last_version_still_loads_with_its_providers() {
        let old = "nova usage history 2\nF\t10\t20\t1\tC:/h/.claude/projects/a/s.jsonl\tC:\\work\nR\t1f\t5\tclaude-opus-5\t1\t2\t3\t4\nF\t30\t40\t1\tC:/h/.codex/sessions/rollout-x.jsonl\tC:\\tickr\nP\t7,8\n";
        let files = load(old);
        assert_eq!(files.iter().map(|f| (f.provider.as_str(), f.size, f.project.as_str(), f.replies.len(), f.prompts.len())).collect::<Vec<_>>(), [("claude", 10, r"C:\work", 1, 0), ("codex", 30, r"C:\tickr", 0, 2)]);
        assert_eq!(load(&render(&files)), files, "and is written back in the new format");
        assert!(load("nova usage history 1\nF\t1\t2\t1\tx\ty\n").is_empty(), "an older cache is rebuilt");
    }

    #[test]
    fn providers_share_sessions_and_outcomes_count_per_provider_in_the_range() {
        let now = crate::agents::parse::instant("2026-12-08T12:00:00Z").unwrap();
        let one = |provider: &str, path: &str, tokens: u64| Transcript { path: path.into(), session: true, provider: provider.into(), prompts: vec![now - 60], replies: vec![Reply { id: fnv(path), at: now - 30, model: format!("{provider}:m"), tokens: Tokens { input: tokens, ..Tokens::default() } }], ..Transcript::default() };
        let files = [one("claude", "a", 100), one("claude", "b", 100), one("gemini", "c", 50), one("kiro", "d", 0), one("qwen", "chats.json", 0), one("gemini", "chats.json", 0)];
        let said = [outcomes::of("claude-opus-5-5", "ci", "sent", now - 50), outcomes::of("claude-opus-5-5", "ci", "pass", now - 40), outcomes::of("claude-opus-5-5", "ci", "fail", now - 30), outcomes::of("claude-opus-5-5", "ci", "pass", now - 40 * DAY as u64), outcomes::of("codex:gpt", "hunk", "accept", now - 9), outcomes::of("codex:gpt", "hunk", "reject", now - 8), outcomes::of("codex:gpt", "hunk", "accept", now - 7)];
        let s = summary(&files, &said, Range::Month, now, 0);
        let rows: Vec<(&str, usize, usize, u64, bool)> = s.providers.iter().map(|p| (p.id.as_str(), p.sessions, p.messages, p.tokens.counted(), p.reported)).collect();
        assert_eq!(rows, [("claude", 2, 4, 200, true), ("gemini", 1, 2, 50, true), ("kiro", 1, 2, 0, false), ("qwen", 1, 2, 0, false), ("codex", 0, 0, 0, false)], "a chat Nova kept counts only for a provider with no transcripts of its own");
        assert_eq!(s.sessions, 5);
        assert_eq!((s.providers[0].fixes, s.providers[4].hunks, s.providers[1].fixes), ([1, 1, 1], [2, 1], [0, 0, 0]), "an outcome older than the range is left out");
        assert_eq!(s.providers[3].name(), "Qwen");
    }

    #[test]
    fn other_providers_are_found_under_home_and_kept_in_the_cache() {
        let home = std::env::temp_dir().join(format!("nova-usage-home-{}", std::process::id()));
        let chats = home.join(".gemini").join("tmp").join("nova").join("chats");
        std::fs::create_dir_all(&chats).unwrap();
        std::fs::write(chats.parent().unwrap().join(".project_root"), "C:\\work\\nova\n").unwrap();
        std::fs::write(chats.join("session-1.jsonl"), r#"{"id":"g","timestamp":"2026-12-08T03:00:05Z","type":"gemini","tokens":{"input":10,"output":2},"model":"gemini-3.8-flash"}"#).unwrap();
        let kiro = home.join(".kiro").join("sessions").join("ab").join("sess_1");
        std::fs::create_dir_all(&kiro).unwrap();
        std::fs::write(kiro.join("session.json"), r#"{"workspacePaths":["C:\\work"],"modelId":"claude-opus-5.5"}"#).unwrap();
        std::fs::write(kiro.join("messages.jsonl"), r#"{"timestamp":"2026-12-08T03:00:00Z","payload":{"type":"user"}}"#).unwrap();
        let opencode = home.join(".local").join("share").join("opencode");
        std::fs::create_dir_all(&opencode).unwrap();
        std::fs::write(opencode.join("opencode.db"), "not a database").unwrap();
        let nova = home.join("chats.json");
        std::fs::write(&nova, r#"[{"id":"1","folder":"C:\\a","model":"qwen:q","when":5,"said":[]},{"id":"2","folder":"C:\\b","model":"qwen:q","when":6,"said":[]}]"#).unwrap();
        let found = || transcripts(&[], Some(&home), Some(&nova));
        let (files, _) = scan(found(), Vec::new(), &|_, _| {});
        let mut seen: Vec<(&str, &str)> = files.iter().map(|f| (f.provider.as_str(), f.project.as_str())).collect();
        seen.sort_unstable();
        assert_eq!(seen, [("", ""), ("gemini", r"C:\work\nova"), ("kiro", r"C:\work"), ("qwen", r"C:\a"), ("qwen", r"C:\b")], "files with nothing in them are kept as empty entries so they are not read again");
        let cached = load(&render(&files));
        assert_eq!(cached, files);
        let reads = AtomicUsize::new(0);
        let (same, changed) = scan(found(), cached, &|_, total| _ = reads.fetch_max(total, Ordering::Relaxed));
        assert!(!changed && same == files && reads.load(Ordering::Relaxed) == 0, "two chats from one file stay cached together");
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_newest_report_written_since_the_start_is_found() {
        let dir = std::env::temp_dir().join(format!("nova-insights-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let since = SystemTime::now();
        assert_eq!(newest_report(&dir, since), None);
        std::fs::write(dir.join("report.html"), "x").unwrap();
        std::fs::write(dir.join("report-2026-12-08-120000.html"), "x").unwrap();
        assert_eq!(newest_report(&dir, since), Some(dir.join("report-2026-12-08-120000.html")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
