use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const KEEP: usize = 7;
const MARKER: &str = "running";
const STATE: &str = "running.json";
const UPDATE: &str = "update";

#[derive(Clone, Debug, PartialEq)]
pub struct Chat {
    pub id: String,
    pub session: String,
    pub model: String,
    pub effort: Option<String>,
    pub mode: String,
    pub folder: PathBuf,
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Last {
    Clean,
    Update,
    Crash,
}

fn logs() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("logs"))
}

fn stamp(secs: i64) -> (String, String) {
    let (y, m, d) = crate::usage::civil(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    (format!("{y}-{m:02}-{d:02}"), format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60))
}

fn is_log(p: &Path) -> bool {
    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("nova-") && n.ends_with(".log"))
}

fn log_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_log(p)).collect();
    files.sort();
    files
}

pub fn files() -> Vec<PathBuf> {
    logs().map_or(Vec::new(), |d| log_files(&d))
}

fn append(dir: &Path, day: &str, entry: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("nova-{day}.log"));
    if !path.exists() {
        for old in log_files(dir).iter().rev().skip(KEEP - 1) {
            _ = fs::remove_file(old);
        }
    }
    fs::OpenOptions::new().create(true).append(true).open(&path)?.write_all(entry.as_bytes())?;
    Ok(path)
}

pub fn log(text: &str) {
    let Some(dir) = logs() else { return };
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + crate::platform::utc_offset();
    let (day, time) = stamp(secs);
    _ = append(&dir, &day, &format!("{day} {time} {}\n", text.trim_end()));
}

pub fn hook(shown: bool) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let at = info.location().map_or(String::new(), |l| format!(" at {}:{}:{}", l.file(), l.line(), l.column()));
        let payload = info.payload();
        let said = payload.downcast_ref::<&str>().copied().or_else(|| payload.downcast_ref::<String>().map(String::as_str)).unwrap_or("no message");
        log(&format!("Panic on thread '{}'{at}: {said}\n{}", thread.name().unwrap_or("unnamed"), std::backtrace::Backtrace::force_capture()));
        default(info);
        if shown && thread.name() == Some("main") {
            crate::platform::tell("Nova had a problem and has to close. Open it again to go on: your chats and drafts are kept. The details are in the logs folder next to Nova's settings.");
        }
    }));
}

fn chat_entry(id: &str, title: &str, folder: &Path, error: Option<&str>, stderr: &[String]) -> String {
    let why = error.unwrap_or("the agent stopped in the middle of a turn");
    let mut entry = format!("Chat {id} \"{title}\" in {} ended with an error: {why}", folder.display());
    for line in stderr {
        entry.push_str("\n  stderr: ");
        entry.push_str(line);
    }
    entry
}

pub fn chat_failed(id: &str, title: &str, folder: &Path, error: Option<&str>, stderr: &[String]) {
    log(&chat_entry(id, title, folder, error, stderr));
}

fn find_in(dir: &Path, id: &str) -> Option<(PathBuf, usize)> {
    let mark = format!(" Chat {id} ");
    log_files(dir).into_iter().rev().find_map(|p| {
        let text = fs::read_to_string(&p).ok()?;
        let (at, _) = text.lines().enumerate().filter(|(_, l)| l.contains(&mark)).last()?;
        Some((p, at + 1))
    })
}

pub fn find(id: &str) -> Option<(PathBuf, usize)> {
    find_in(&logs()?, id)
}

fn to_json(c: &Chat) -> Value {
    json!({"id": c.id, "session": c.session, "model": c.model, "effort": c.effort, "mode": c.mode, "folder": c.folder.to_string_lossy(), "title": c.title})
}

fn from_json(v: &Value) -> Option<Chat> {
    let text = |k: &str| v[k].as_str().map(String::from);
    Some(Chat { id: text("id")?, session: text("session")?, model: text("model")?, effort: text("effort"), mode: text("mode")?, folder: PathBuf::from(text("folder")?), title: text("title")? })
}

fn listed(chats: &[Chat]) -> String {
    Value::Array(chats.iter().map(to_json).collect()).to_string()
}

fn save(dir: &Path, chats: &[Chat]) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join(STATE).with_extension("json.tmp");
    fs::write(&tmp, listed(chats))?;
    fs::rename(tmp, dir.join(STATE))
}

fn load(dir: &Path) -> Vec<Chat> {
    let saved = fs::read_to_string(dir.join(STATE)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    saved.as_ref().and_then(Value::as_array).into_iter().flatten().filter_map(from_json).collect()
}

fn begin_in(dir: &Path) -> (Last, Vec<Chat>) {
    let last = match fs::read_to_string(dir.join(MARKER)) {
        Err(_) => Last::Clean,
        Ok(s) if s.trim() == UPDATE => Last::Update,
        Ok(_) => Last::Crash,
    };
    let chats = if last == Last::Clean { Vec::new() } else { load(dir) };
    if last == Last::Clean {
        _ = save(dir, &[]);
    }
    _ = fs::write(dir.join(MARKER), std::process::id().to_string());
    (last, chats)
}

fn end_in(dir: &Path, update: bool) {
    _ = if update { fs::write(dir.join(MARKER), UPDATE) } else { fs::remove_file(dir.join(MARKER)) };
}

pub fn begin() -> (Last, Vec<Chat>) {
    crate::config::dir().map_or((Last::Clean, Vec::new()), |d| begin_in(&d))
}

pub fn without(chats: &mut Vec<Chat>, ids: &[String]) {
    chats.retain(|c| !ids.contains(&c.id));
}

pub fn offer(n: usize) -> Option<String> {
    (n > 0).then(|| format!("Nova closed unexpectedly while {n} chat{} running", if n == 1 { " was" } else { "s were" }))
}

pub fn record(chats: &[Chat]) {
    if let Some(d) = crate::config::dir() {
        crate::config::save_whole(&d.join(STATE), &listed(chats));
    }
}

pub fn end(update: bool) {
    crate::config::finish_saves();
    if let Some(d) = crate::config::dir() {
        end_in(&d, update);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-crash-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        dir
    }

    fn chat(id: &str) -> Chat {
        Chat { id: id.into(), session: format!("s-{id}"), model: "codex:gpt-6".into(), effort: Some("high".into()), mode: "auto".into(), folder: Path::new("work").join("nova"), title: "Fix \"the\" bar".into() }
    }

    #[test]
    fn a_deleted_chat_leaves_the_resume_offer() {
        let mut chats = vec![chat("a"), chat("b"), chat("c")];
        without(&mut chats, &["b".into(), "x".into()]);
        assert_eq!(chats, [chat("a"), chat("c")]);
        assert_eq!(offer(chats.len()).as_deref(), Some("Nova closed unexpectedly while 2 chats were running"));
        assert_eq!(offer(1).as_deref(), Some("Nova closed unexpectedly while 1 chat was running"));
        assert_eq!(offer(0), None, "nothing is left to offer");
    }

    #[test]
    fn running_chats_round_trip_and_only_an_unclean_exit_offers_them() {
        let dir = temp("marker");
        assert_eq!(begin_in(&dir), (Last::Clean, Vec::new()), "a first run has nothing to offer");
        let chats = vec![chat("a"), Chat { effort: None, ..chat("b") }];
        save(&dir, &chats).unwrap();
        assert_eq!(load(&dir), chats);
        assert!(!dir.join(STATE).with_extension("json.tmp").exists());
        assert_eq!(begin_in(&dir), (Last::Crash, chats.clone()), "the marker was left behind");
        assert_eq!(begin_in(&dir), (Last::Crash, chats.clone()), "a second crash before anyone answered still offers them");
        save(&dir, &chats).unwrap();
        end_in(&dir, false);
        assert_eq!(begin_in(&dir), (Last::Clean, Vec::new()), "a clean quit offers nothing");
        save(&dir, &chats).unwrap();
        end_in(&dir, true);
        assert_eq!(begin_in(&dir), (Last::Update, chats), "the updater's exit resumes its chats");
        fs::write(dir.join(STATE), "not json").unwrap();
        assert_eq!(begin_in(&dir).1, Vec::new());
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn logs_rotate_by_day_and_keep_the_last_week() {
        let dir = temp("rotate");
        for day in 1..=9 {
            append(&dir, &format!("2026-12-{day:02}"), "x\n").unwrap();
        }
        let names: Vec<String> = log_files(&dir).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, (3..=9).map(|d| format!("nova-2026-12-{d:02}.log")).collect::<Vec<_>>());
        append(&dir, "2026-12-09", "y\n").unwrap();
        assert_eq!(fs::read_to_string(dir.join("nova-2026-12-09.log")).unwrap(), "x\ny\n");
        assert_eq!(log_files(&dir).len(), KEEP, "the same day appends without pruning");
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_chat_is_found_at_its_last_entry() {
        let dir = temp("find");
        let entry = |id: &str| format!("2026-12-12 10:00:00 {}\n", chat_entry(id, "Fix it", Path::new("work"), Some("API error: overloaded"), &["boom".into()]));
        append(&dir, "2026-12-11", &entry("a")).unwrap();
        append(&dir, "2026-12-12", &format!("{}{}{}", entry("a"), entry("b"), entry("a"))).unwrap();
        assert_eq!(find_in(&dir, "a"), Some((dir.join("nova-2026-12-12.log"), 5)));
        assert_eq!(find_in(&dir, "b"), Some((dir.join("nova-2026-12-12.log"), 3)));
        assert_eq!(find_in(&dir, "c"), None);
        assert!(entry("a").contains("ended with an error: API error: overloaded\n  stderr: boom"));
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stamps_are_local_dates_and_times() {
        assert_eq!(stamp(0), ("1970-01-01".into(), "00:00:00".into()));
        assert_eq!(stamp(1_797_033_600 + 18_123), ("2026-12-12".into(), "05:02:03".into()));
    }
}
