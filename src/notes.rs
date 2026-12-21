use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

pub const NOVA: &str = include_str!("../CHANGELOG.md");
const SOURCE: &str = "https://raw.githubusercontent.com/anthropics/claude-code/main/CHANGELOG.md";
const NEW_ISSUE: &str = "https://github.com/joezhuo2/nova/issues/new";
const KEEP_VERSIONS: usize = 25;
const KEEP_BYTES: usize = 120_000;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const TITLE_CHARS: usize = 120;
pub const DEMO: &str = "# Changelog\n\n## 2.1.340\n\n- Added `lockedEffortLevel` to managed settings\n- Fixed pasted text being lost when you paste twice in quick succession\n\n## 2.1.339\n\n- Fixed Claude Code hanging when git doesn't respond\n- Improved startup time in large repositories\n\n## 2.1.337\n\n- Added Google sign-in in `/login` for organizations that use Vertex AI\n- Fixed messages missing from a resumed conversation, see [the docs](https://code.claude.com/docs)\n";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    pub text: Option<String>,
    pub loading: bool,
    pub failed: bool,
}

pub type Hub = Arc<Mutex<Notes>>;

pub fn lock(hub: &Hub) -> MutexGuard<'_, Notes> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn trim(text: &str) -> String {
    let (mut out, mut seen) = (String::new(), 0);
    for line in text.lines() {
        seen += line.starts_with("## ") as usize;
        let line: String = line.chars().filter(|c| *c == '\t' || !c.is_control()).collect();
        if seen > KEEP_VERSIONS || out.len() + line.len() >= KEEP_BYTES {
            break;
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

pub fn sections(text: &str, current: Option<&str>, tag: &str) -> Vec<String> {
    let (mut out, mut waiting): (Vec<String>, bool) = (Vec::new(), false);
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            waiting = head.trim().trim_matches(['[', ']']).eq_ignore_ascii_case("unreleased");
            if waiting {
                continue;
            }
            let head = head.trim().replacen('[', "", 1).replacen(']', "", 1);
            let version = head.split_whitespace().next().unwrap_or_default().trim_start_matches('v');
            let mark = if current.is_some_and(|c| c.trim_start_matches('v') == version) { format!(" · {tag}") } else { String::new() };
            out.push(format!("## {head}{mark}\n"));
        } else if let Some(s) = out.last_mut().filter(|_| !waiting) {
            s.push_str(line);
            s.push('\n');
        }
    }
    out
}

fn cache() -> Option<PathBuf> {
    crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join("claude-changelog.md"))
}

fn fresh(path: &Path, now: SystemTime) -> bool {
    path.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age < DAY))
}

pub fn obtain(path: Option<&Path>, again: bool, fetch: impl FnOnce() -> Option<Vec<u8>>) -> (Option<String>, bool) {
    let saved = || path.and_then(|p| std::fs::read_to_string(p).ok()).map(|t| trim(&t)).filter(|t| t.contains("## "));
    if let Some(t) = saved().filter(|_| !again && path.is_some_and(|p| fresh(p, SystemTime::now()))) {
        return (Some(t), false);
    }
    match fetch().map(|b| trim(&String::from_utf8_lossy(&b))).filter(|t| t.contains("## ")) {
        Some(t) => {
            if let Some(p) = path {
                _ = p.parent().map(std::fs::create_dir_all);
                _ = std::fs::write(p, &t);
            }
            (Some(t), false)
        }
        None => (saved(), true),
    }
}

pub fn load(hub: &Hub, again: bool) {
    {
        let mut n = lock(hub);
        if n.loading || (n.text.is_some() && !again) || (n.failed && !again) {
            return;
        }
        (n.loading, n.failed) = (true, false);
    }
    let hub = hub.clone();
    std::thread::spawn(move || {
        let got = obtain(cache().as_deref(), again, || crate::update::curl(&["--max-time", "20", "--max-filesize", "8000000", SOURCE]));
        let mut n = lock(&hub);
        (n.text, n.failed, n.loading) = (got.0.or(n.text.take()), got.1, false);
    });
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn feedback_url(title: &str, nova: &str, os: &str, cli: Option<&str>) -> String {
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE_CHARS).collect();
    let body = format!("- Nova: {nova}\n- OS: {os}\n- Claude CLI: {}\n\n## What happened\n\n", cli.unwrap_or("not found"));
    let titled = if title.is_empty() { String::new() } else { format!("&title={}", encode(&title)) };
    format!("{NEW_ISSUE}?body={}{titled}", encode(&body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feedback_link_is_encoded_bounded_and_carries_only_versions() {
        assert_eq!(encode("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
        let url = feedback_url("  Crash   when\nI paste & go ", "0.3.3", "Windows 11 24H2 (build 26300.1)", Some("2.1.337"));
        assert!(url.starts_with("https://github.com/joezhuo2/nova/issues/new?body="), "{url}");
        assert!(url.ends_with("&title=Crash%20when%20I%20paste%20%26%20go"), "{url}");
        assert!(url.contains("Nova%3A%200.3.3") && url.contains("Claude%20CLI%3A%202.1.337") && url.contains("What%20happened"), "{url}");
        assert!(!url.contains(' ') && !url.contains('\n'));
        let bare = feedback_url("", "0.3.3", "Windows 11", None);
        assert!(!bare.contains("title=") && bare.contains("not%20found"));
        let long = feedback_url(&"x".repeat(500), "0.3.3", "Windows 11", None);
        assert!(long.ends_with(&format!("title={}", "x".repeat(TITLE_CHARS))), "the title is cut to {TITLE_CHARS} characters");
    }

    #[test]
    fn changelogs_are_cut_to_the_newest_versions_and_the_running_one_is_marked() {
        let big: String = (0..100).rev().map(|v| format!("## 1.0.{v}\n\n- change \u{1b}[2J{v}\r\n\n")).collect();
        let kept = trim(&format!("# Changelog\n\n{big}"));
        assert_eq!(kept.matches("## ").count(), KEEP_VERSIONS);
        assert!(kept.contains("## 1.0.99") && !kept.contains("## 1.0.74") && !kept.contains('\u{1b}') && !kept.contains('\r'));
        assert!(trim(&"- a long line\n".repeat(20_000)).len() < KEEP_BYTES, "a file with no headings is still bounded");
        let nova = sections("# Changelog\n\n## [0.3.3] - 2026-12-08\n\n- one\n\n## [0.3.2] - 2026-12-07\n\n- two\n", Some("0.3.3"), "running");
        assert_eq!(nova, ["## 0.3.3 - 2026-12-08 · running\n\n- one\n\n", "## 0.3.2 - 2026-12-07\n\n- two\n"]);
        assert_eq!(sections("## [Unreleased]\n\n- next\n\n## [0.3.3] - 2026-12-08\n\n- one\n", None, "running"), ["## 0.3.3 - 2026-12-08\n\n- one\n"], "work not yet released is not in the notes");
        let claude = sections(DEMO, Some("2.1.337"), "installed");
        assert_eq!(claude.len(), 3);
        assert!(claude[2].starts_with("## 2.1.337 · installed\n") && !claude[0].contains("installed"));
        assert!(sections(NOVA, Some(env!("CARGO_PKG_VERSION")), "running")[0].contains("· running"), "the built-in changelog starts with this version");
    }

    #[test]
    fn the_cache_is_used_for_a_day_and_kept_when_the_download_fails() {
        let dir = std::env::temp_dir().join(format!("nova-notes-{}", std::process::id()));
        let path = dir.join("claude-changelog.md");
        _ = std::fs::remove_dir_all(&dir);
        let (text, failed) = obtain(Some(&path), false, || None);
        assert_eq!((text, failed), (None, true), "offline with nothing saved");
        let (text, failed) = obtain(Some(&path), false, || Some(DEMO.as_bytes().to_vec()));
        assert!(text.is_some_and(|t| t.contains("## 2.1.340")) && !failed && path.is_file());
        let (text, _) = obtain(Some(&path), false, || panic!("a copy under a day old is not downloaded again"));
        assert!(text.is_some());
        let (text, failed) = obtain(Some(&path), true, || Some(b"<html>rate limited</html>".to_vec()));
        assert!(failed && text.is_some_and(|t| t.contains("## 2.1.340")), "a page that is not a changelog keeps the saved copy");
        assert!(fresh(&path, SystemTime::now()) && !fresh(&path, SystemTime::now() + DAY + DAY));
        _ = std::fs::remove_dir_all(&dir);
    }
}
