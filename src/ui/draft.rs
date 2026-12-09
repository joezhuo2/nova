use std::path::PathBuf;
use std::time::SystemTime;

// the message box shows 6 lines, so a longer paste would flood it
const PASTE_CHARS: usize = 800;
const PASTE_LINES: usize = 6;
const LOOK_SECS: f32 = 0.5;
const PREFIX: &str = "[Pasted text #";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub text: String,
    pub pastes: Vec<String>,
    pub images: Vec<PathBuf>,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.images.is_empty()
    }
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
            std::process::Command::new("explorer").arg(&path).spawn().map_err(|e| format!("Could not open your editor: {e}"))?;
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
}
