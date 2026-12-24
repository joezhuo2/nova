use crate::marks::{self, Mark};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

// the message box shows 6 lines, so a longer paste would flood it
const PASTE_CHARS: usize = 800;
const PASTE_LINES: usize = 6;
const LOOK_SECS: f32 = 0.5;
const PREFIX: &str = "[Pasted text #";
const KEEP_CHATS: usize = 50;
const KEEP_BYTES: usize = 100_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub text: String,
    pub pastes: Vec<String>,
    pub images: Vec<PathBuf>,
    pub quotes: Vec<String>,
    pub marks: Vec<Mark>,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.images.is_empty() && self.quotes.is_empty() && self.marks.is_empty()
    }
}

pub fn kept(id: &str, draft: Draft) -> Option<(String, Draft)> {
    let mut draft = Draft { images: Vec::new(), ..draft };
    let mut size = draft.text.len() + draft.pastes.iter().map(String::len).sum::<usize>();
    if size > KEEP_BYTES {
        (draft.text, draft.pastes, size) = (String::new(), Vec::new(), 0);
    }
    draft.quotes.retain(|q| {
        let fits = size + q.len() <= KEEP_BYTES;
        size += if fits { q.len() } else { 0 };
        fits
    });
    draft.marks.iter_mut().for_each(|m| (m.tab, m.doc) = (0, 0));
    (!draft.is_empty()).then(|| (id.into(), draft))
}

pub fn merge(old: &[(String, Draft)], now: Vec<(String, Draft)>) -> Vec<(String, Draft)> {
    let mut out: Vec<(String, Draft)> = old.iter().filter(|e| now.contains(e)).cloned().collect();
    let fresh: Vec<_> = now.into_iter().filter(|n| !out.contains(n)).collect();
    out.extend(fresh);
    out.split_off(out.len().saturating_sub(KEEP_CHATS))
}

pub fn read(path: &Path) -> Vec<(String, Draft)> {
    let Some(Value::Array(items)) = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()) else { return Vec::new() };
    let all: Vec<_> = items
        .iter()
        .filter_map(|v| {
            let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
            let list = |k: &str| v.get(k).and_then(Value::as_array).map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect());
            kept(&text("id")?, Draft { text: text("text")?, pastes: list("pastes"), quotes: list("quotes"), marks: marks::load(&v["marks"]), ..Draft::default() })
        })
        .collect();
    merge(&[], all)
}

pub fn write(path: &Path, list: &[(String, Draft)]) -> std::io::Result<()> {
    let body = Value::Array(list.iter().map(|(id, d)| json!({"id": id, "text": d.text, "pastes": d.pastes, "quotes": d.quotes, "marks": marks::save(&d.marks)})).collect());
    let tmp = path.with_extension("json.tmp");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&tmp, body.to_string())?;
    std::fs::rename(&tmp, path)
}

pub fn token(n: usize, text: &str) -> String {
    match text.matches('\n').count() {
        0 => format!("{PREFIX}{n}]"),
        breaks => format!("{PREFIX}{n} +{breaks} lines]"),
    }
}

pub fn is_token(s: &str) -> bool {
    let Some(rest) = s.strip_prefix(PREFIX).and_then(|r| r.strip_suffix(']')) else { return false };
    let (n, breaks) = rest.split_once(" +").unwrap_or((rest, "0 lines"));
    let digits = |d: &str| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit());
    digits(n) && breaks.strip_suffix(" lines").is_some_and(digits)
}

pub fn tokens(line: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(s) = line[from..].find(PREFIX).map(|s| s + from) {
        let end = line[s..].find(']').map(|e| s + e + 1).filter(|&e| is_token(&line[s..e]));
        found.extend(end.map(|e| (s, e)));
        from = end.unwrap_or(s + 1);
    }
    found
}

pub fn fold(pastes: &mut Vec<String>, text: &str) -> String {
    if text.chars().count() <= PASTE_CHARS && text.lines().count() <= PASTE_LINES {
        return text.to_string();
    }
    pastes.push(text.to_string());
    token(pastes.len(), text)
}

pub fn chips(text: &str, pastes: &[String]) -> Vec<(usize, usize, usize)> {
    let mut found: Vec<(usize, usize, usize)> = pastes.iter().enumerate().flat_map(|(i, p)| {
        let t = token(i + 1, p);
        text.match_indices(&t).map(|(at, m)| (at, at + m.len(), i)).collect::<Vec<_>>()
    }).collect();
    found.sort();
    found
}

pub fn unfold(text: &str, pastes: &[String]) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for (s, e, i) in chips(text, pastes) {
        out.push_str(&text[at..s]);
        out.push_str(&pastes[i]);
        at = e;
    }
    out + &text[at..]
}

impl Draft {
    pub fn join(&mut self, other: Draft) {
        if self.is_empty() {
            return *self = other;
        }
        let text = unfold(&other.text, &other.pastes);
        self.text = [self.text.trim_end(), text.trim()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join("\n\n");
        self.images.extend(other.images);
        self.quotes.extend(other.quotes);
        self.marks.extend(other.marks);
    }
}

pub struct Outside {
    path: PathBuf,
    stamp: Option<SystemTime>,
    looked: f32,
    pub before: String,
}

fn stamp(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Outside {
    pub fn open(text: &str, input: usize, demo: bool, now: f32) -> Result<Outside, String> {
        let path = std::env::temp_dir().join(format!("nova-draft-{}-{input}.md", std::process::id()));
        if !demo {
            std::fs::write(&path, text).map_err(|e| format!("Could not write the draft: {e}"))?;
            crate::platform::open(&path).map_err(|e| format!("Could not open your editor: {e}"))?;
        }
        Ok(Outside { stamp: stamp(&path), path, looked: now, before: text.to_string() })
    }

    pub fn saved(&mut self, now: f32) -> Option<String> {
        if now - self.looked < LOOK_SECS {
            return None;
        }
        self.looked = now;
        let s = stamp(&self.path);
        if s == self.stamp {
            return None;
        }
        self.stamp = s;
        self.read()
    }

    pub fn read(&self) -> Option<String> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        Some(text.trim_start_matches('\u{feff}').replace("\r\n", "\n").trim_end_matches('\n').to_string())
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_paste_folds_into_a_token_and_comes_back_whole_in_its_place() {
        let mut pastes = Vec::new();
        assert_eq!(fold(&mut pastes, "short\ntext"), "short\ntext", "a small paste stays as it is");
        let log: String = (1..=142).map(|i| format!("line {i}\n")).collect();
        let wide = "x".repeat(801);
        let (a, b) = (fold(&mut pastes, log.trim_end()), fold(&mut pastes, &wide));
        assert_eq!((a.as_str(), b.as_str()), ("[Pasted text #1 +141 lines]", "[Pasted text #2]"));
        assert!(is_token(&a) && is_token(&b) && !is_token("[Pasted text #x]") && !is_token("[Pasted text #1 +2 line]"));
        let text = format!("see {b} then {a} and {a}");
        assert_eq!(chips(&text, &pastes).iter().map(|c| c.2).collect::<Vec<_>>(), [1, 0, 0], "chips keep the order they have in the text");
        assert_eq!(unfold(&text, &pastes), format!("see {wide} then {} and {}", log.trim_end(), log.trim_end()));
        let line = format!("a [Pasted text #9 {a}");
        assert_eq!(tokens(&line), [(line.rfind('[').unwrap(), line.len())], "a broken token is plain text, the next one still counts");
    }

    #[test]
    fn a_save_in_the_outside_editor_comes_back_and_the_temp_file_goes_with_it() {
        let path = std::env::temp_dir().join(format!("nova-draft-test-{}.md", std::process::id()));
        std::fs::write(&path, "draft").unwrap();
        let mut o = Outside { stamp: stamp(&path), path: path.clone(), looked: 0.0, before: "draft".into() };
        assert_eq!(o.saved(1.0), None, "nothing until the file changes");
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, "\u{feff}better\r\ndraft\r\n").unwrap();
        assert_eq!(o.saved(1.2), None, "looked at most twice a second");
        assert_eq!(o.saved(2.0).as_deref(), Some("better\ndraft"));
        drop(o);
        assert!(!path.exists());
    }

    fn kept(id: &str, text: String, pastes: Vec<String>) -> Option<(String, Draft)> {
        super::kept(id, Draft { text, pastes, ..Draft::default() })
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-drafts-test-{}-{name}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        dir.join("drafts.json")
    }

    #[test]
    fn drafts_come_back_from_disk_without_the_text_that_was_sent_or_emptied() {
        let file = scratch("round");
        let a = kept("a", "half a thought".into(), vec!["pasted".into()]).unwrap();
        let b = super::kept("b", Draft { quotes: vec!["first".into(), "two\nlines".into()], marks: marks::load(&json!([{"id": "m", "note": "smaller", "name": "#save", "lines": ["Selector: #save"]}])), ..Draft::default() }).unwrap();
        assert!(kept("c", "  \n".into(), Vec::new()).is_none(), "an empty box is no draft");
        write(&file, &[a.clone(), b.clone()]).unwrap();
        assert_eq!(read(&file), [a.clone(), b.clone()]);
        assert!(!file.with_extension("json.tmp").exists(), "the temp file is renamed away");
        write(&file, &merge(&[a.clone(), b.clone()], vec![b.clone()])).unwrap();
        assert_eq!(read(&file), [b], "a draft that was sent is gone for good");
        _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn a_missing_or_corrupt_file_is_ignored() {
        let file = scratch("corrupt");
        assert!(read(&file).is_empty());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        for bad in ["{not json", "{\"id\":\"a\"}", "[1, {\"id\": \"a\"}, {\"text\": \"x\"}]", ""] {
            std::fs::write(&file, bad).unwrap();
            assert!(read(&file).is_empty(), "{bad}");
        }
        std::fs::write(&file, "[{\"id\": \"a\", \"text\": \"fine\"}, 7]").unwrap();
        assert_eq!(read(&file).len(), 1, "one good entry survives a bad one");
        _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn the_file_is_capped_in_chats_and_in_bytes_per_draft() {
        assert!(kept("big", "x".repeat(KEEP_BYTES + 1), Vec::new()).is_none());
        assert!(kept("big", "x".into(), vec!["y".repeat(KEEP_BYTES)]).is_none(), "pastes count toward the cap");
        let quotes = vec!["q".repeat(KEEP_BYTES + 1), "short".into()];
        let (_, long) = super::kept("quoted", Draft { text: "typed".into(), quotes, ..Draft::default() }).unwrap();
        assert_eq!((long.text.as_str(), long.quotes), ("typed", vec!["short".to_string()]), "a quote too long to save never takes the typed text with it");
        assert!(kept("ok", "x".repeat(KEEP_BYTES), Vec::new()).is_some());
        let notes = vec![Mark { id: "m".into(), note: "n".repeat(2000), ..Mark::default() }; 300];
        assert!(super::kept("notes", Draft { text: "x".repeat(KEEP_BYTES + 1), marks: notes, ..Draft::default() }).is_some_and(|(_, d)| d.marks.len() == 300 && d.text.is_empty()), "notes are always kept");
        let many: Vec<_> = (0..KEEP_CHATS + 5).map(|i| kept(&i.to_string(), format!("t{i}"), Vec::new()).unwrap()).collect();
        let merged = merge(&[], many.clone());
        assert_eq!((merged.len(), merged[0].0.as_str()), (KEEP_CHATS, "5"), "the oldest go first");
        let edited = kept("10", "changed".into(), Vec::new()).unwrap();
        let mut now = merged.clone();
        now[5] = edited.clone();
        assert_eq!(merge(&merged, now).last(), Some(&edited), "a draft just changed is the newest");
        let file = scratch("cap");
        write(&file, &many).unwrap();
        assert_eq!(read(&file).len(), KEEP_CHATS, "a hand-made file is capped on load too");
        _ = std::fs::remove_dir_all(file.parent().unwrap());
    }
}
