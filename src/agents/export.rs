use super::parse::{main_arg, tidy, typed};
use serde_json::Value;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn markdown(title: &str, transcript: &str) -> String {
    let mut out = format!("# {}\n", if title.is_empty() { "Claude Code session" } else { title });
    let mut last = "";
    let mut say = |out: &mut String, who: &'static str, text: &str| {
        if last != who {
            out.push_str(&format!("\n## {who}\n"));
            last = who;
        }
        out.push_str(&format!("\n{}\n", text.trim()));
    };
    for line in transcript.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let content = &line["message"]["content"];
        match line["type"].as_str() {
            Some("user") if line["isMeta"] != true => {
                if let Some(said) = typed(content).map(tidy).filter(|s| !s.is_empty()) {
                    say(&mut out, "You", &said);
                }
            }
            Some("assistant") => {
                for b in content.as_array().into_iter().flatten() {
                    match b["type"].as_str() {
                        Some("text") => say(&mut out, "Claude", b["text"].as_str().unwrap_or_default()),
                        Some("tool_use") => say(&mut out, "Claude", &format!("- `{}` {}", b["name"].as_str().unwrap_or_default(), main_arg(&b["input"]))),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// A session's transcript under a Claude config folder, such as `~/.claude`.
pub fn find_in(root: &Path, id: &str) -> Option<PathBuf> {
    let projects = fs::read_dir(root.join("projects")).ok()?.flatten();
    projects.map(|dir| dir.path().join(format!("{id}.jsonl"))).find(|p| p.exists())
}

/// Names a stored session the way the CLI's own rename does: a `custom-title` entry at the end of its transcript.
pub fn retitle(transcript: &Path, id: &str, title: &str) -> io::Result<()> {
    use io::{Read, Seek, Write};
    let mut file = fs::OpenOptions::new().read(true).append(true).open(transcript)?;
    let mut last = [b'\n'];
    if file.seek(io::SeekFrom::End(-1)).is_ok() {
        file.read_exact(&mut last)?;
    }
    let entry = serde_json::json!({"type": "custom-title", "customTitle": title, "sessionId": id});
    file.write_all(format!("{}{entry}\n", if last[0] == b'\n' { "" } else { "\n" }).as_bytes())
}

/// The entry before message `uuid` in a transcript, where a fork that drops that message resumes.
pub fn parent_of(transcript: &Path, uuid: &str) -> Option<String> {
    parent_in(&fs::read_to_string(transcript).ok()?, uuid)
}

pub fn parent_in(text: &str, uuid: &str) -> Option<String> {
    let line = text.lines().filter(|l| l.contains(uuid)).filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).find(|v| v["uuid"] == uuid)?;
    line["parentUuid"].as_str().map(Into::into)
}

/// Writes the session's transcript as Markdown to Downloads, looking for it under each Claude config folder in `roots`.
pub fn place(home: &Path, id: &str, title: &str, kind: &str) -> PathBuf {
    let name: String = title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = if name.is_empty() { id.to_string() } else { name.chars().take(60).collect() };
    home.join("Downloads").join(format!("{name}.{kind}"))
}

pub fn save(home: &Path, roots: &[PathBuf], id: &str, title: &str) -> io::Result<PathBuf> {
    let source = roots.iter().find_map(|r| find_in(r, id)).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no transcript for this session yet"))?;
    let path = place(home, id, title, "md");
    fs::write(&path, markdown(title, &fs::read_to_string(source)?))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fork_resumes_at_the_entry_before_the_message() {
        let path = std::env::temp_dir().join(format!("nova-parent-{}.jsonl", std::process::id()));
        fs::write(&path, "{\"uuid\":\"a\",\"parentUuid\":null}\n{\"uuid\":\"b\",\"parentUuid\":\"a\",\"text\":\"a\"}\n").unwrap();
        let (b, a) = (parent_of(&path, "b"), parent_of(&path, "a"));
        _ = fs::remove_file(path);
        assert_eq!((b.as_deref(), a), (Some("a"), None));
    }

    #[test]
    fn a_stored_session_is_renamed_by_a_title_entry_on_its_own_line() {
        let path = std::env::temp_dir().join(format!("nova-retitle-{}.jsonl", std::process::id()));
        fs::write(&path, "{\"type\":\"user\"}").unwrap();
        retitle(&path, "s", "Fix the \"bar\"").unwrap();
        retitle(&path, "s", "Again").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        _ = fs::remove_file(path);
        let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert!(text.ends_with('\n') && lines.len() == 3, "an unfinished last line is closed first: {text}");
        assert_eq!(lines[1], serde_json::json!({"type": "custom-title", "customTitle": "Fix the \"bar\"", "sessionId": "s"}));
    }

    #[test]
    fn transcript_becomes_markdown() {
        let lines = [
            r#"{"type":"user","message":{"content":"fix it<system-reminder>x</system-reminder>"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"hm"},{"type":"text","text":"On it."},{"type":"tool_use","name":"Read","input":{"file_path":"C:\\w\\a.rs"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#,
        ];
        assert_eq!(markdown("Fix", &lines.join("\n")), "# Fix\n\n## You\n\nfix it\n\n## Claude\n\nOn it.\n\n- `Read` a.rs\n");
    }
}
