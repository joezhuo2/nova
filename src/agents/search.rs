use super::{AgentEvent, Store, parse::parse};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const MOST: usize = 50;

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

fn scan(path: &Path, q: &str, live: &dyn Fn() -> bool) -> Option<Hit> {
    let id = path.file_stem()?.to_str()?;
    let raw = !q.contains(['"', '\\']);
    let (mut title, mut first, mut folder) = (String::new(), String::new(), PathBuf::new());
    for line in BufReader::new(fs::File::open(path).ok()?).lines().map_while(Result::ok) {
        if !live() {
            return None;
        }
        let wanted = !raw || line.to_lowercase().contains(q) || (first.is_empty() && line.contains("\"type\":\"user\"")) || line.contains("-title\"");
        let Some(v) = wanted.then(|| serde_json::from_str::<Value>(&line).ok()).flatten() else { continue };
        if folder.as_os_str().is_empty() {
            folder = v["cwd"].as_str().unwrap_or_default().into();
        }
        for (_, e) in parse(&v, id) {
            match e {
                AgentEvent::Title(t) if !t.is_empty() => title = t,
                AgentEvent::Text(m) if !m.thinking && !m.marker => {
                    if m.user && first.is_empty() {
                        first = m.text.chars().take(60).collect();
                    }
                    if m.text.to_lowercase().contains(q) {
                        return Some(Hit { id: id.into(), title: if title.is_empty() { first } else { title }, folder, line: snippet(&m.text, q) });
                    }
                }
                _ => {}
            }
        }
    }
    None
}

pub fn start(roots: Vec<PathBuf>, query: String) -> Arc<Mutex<Found>> {
    let found = Arc::new(Mutex::new(Found::default()));
    let out = Arc::downgrade(&found);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        let live = || out.strong_count() > 0;
        let projects = roots.iter().flat_map(|r| fs::read_dir(r.join("projects")).into_iter().flatten().flatten());
        let files = projects.flat_map(|d| fs::read_dir(d.path()).into_iter().flatten().flatten());
        let named = |f: &fs::DirEntry| f.file_name().to_str().is_some_and(|n| n.ends_with(".jsonl") && !n.starts_with("agent-"));
        let mut files: Vec<(SystemTime, PathBuf)> = files.filter(named).filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, path) in files {
            let hit = scan(&path, &query, &live);
            let Some(found) = out.upgrade() else { return };
            let mut f = found.lock().unwrap_or_else(|e| e.into_inner());
            f.hits.extend(hit);
            if f.hits.len() >= MOST {
                break;
            }
        }
        if let Some(found) = out.upgrade() {
            found.lock().unwrap_or_else(|e| e.into_inner()).done = true;
        }
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_said_text_in_transcripts_but_not_tool_noise() {
        let home = std::env::temp_dir().join(format!("nova-search-{}", std::process::id()));
        let project = home.join("projects").join("C--work");
        fs::create_dir_all(&project).unwrap();
        let lines = [
            json!({"type": "user", "cwd": "C:\\work", "message": {"role": "user", "content": "Make the bar faster"}}),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "content": "zebra in a file"}]}}),
            json!({"type": "assistant", "message": {"content": [{"type": "thinking", "thinking": "zebra thoughts"}, {"type": "text", "text": "Done.\nThe Retry-After header now waits"}]}}),
        ];
        let file = project.join("s1.jsonl");
        fs::write(&file, lines.iter().map(|l| l.to_string() + "\n").collect::<String>()).unwrap();
        let live = || true;
        let hit = scan(&file, "retry-after", &live).expect("a match in the assistant text");
        assert_eq!((hit.id.as_str(), hit.title.as_str(), hit.folder.to_str(), hit.line.as_str()), ("s1", "Make the bar faster", Some("C:\\work"), "The Retry-After header now waits"));
        assert_eq!(scan(&file, "zebra", &live), None, "tool results and thinking are not searched");
        assert_eq!(snippet(&format!("{}needle", "x".repeat(40)), "needle"), format!("…{}needle", "x".repeat(12)));
        let found = start(vec![home.clone()], "faster".into());
        for _ in 0..200 {
            if found.lock().unwrap().done {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(found.lock().unwrap().hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), ["s1"]);
        fs::remove_dir_all(&home).ok();
    }
}
