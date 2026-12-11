use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Statuslines {
    command: Option<String>,
    lines: Arc<Mutex<HashMap<String, String>>>,
    asked: HashMap<String, Instant>,
}

impl Statuslines {
    // shortcut: settings.json is read once at start, so a changed statusLine needs a restart
    pub fn new(home: &Path) -> Self {
        let settings = std::fs::read_to_string(home.join(".claude").join("settings.json")).ok();
        let command = settings.and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| {
            let line = &v["statusLine"];
            (line["type"] == "command").then(|| line["command"].as_str().map(String::from)).flatten()
        });
        Statuslines { command, ..Default::default() }
    }

    pub fn line(&mut self, id: &str, input: impl FnOnce() -> Value) -> Option<String> {
        let command = self.command.clone()?;
        if self.asked.get(id).is_none_or(|t| t.elapsed() > EVERY) {
            self.asked.insert(id.into(), Instant::now());
            let (lines, id, input) = (self.lines.clone(), id.to_string(), input().to_string());
            std::thread::spawn(move || {
                if let Some(out) = run(&command, &input) {
                    lines.lock().unwrap().insert(id, out);
                }
            });
        }
        self.lines.lock().unwrap().get(id).cloned().filter(|l| !l.is_empty())
    }
}

pub fn shell() -> Command {
    #[cfg(windows)]
    let git_bash = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from).or_else(|| Some(PathBuf::from(r"C:\Program Files\Git\bin\bash.exe")).filter(|p| p.exists()));
    #[cfg(unix)]
    let git_bash = Some(PathBuf::from("/bin/sh"));
    match git_bash {
        Some(bash) => {
            let mut cmd = Command::new(bash);
            cmd.arg("-c");
            cmd
        }
        None => {
            let mut cmd = Command::new("cmd");
            cmd.arg("/C");
            cmd
        }
    }
}

fn run(command: &str, input: &str) -> Option<String> {
    let mut cmd = shell();
    cmd.arg(command).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let mut child = cmd.spawn().ok()?;
    let _ = child.stdin.take()?.write_all(input.as_bytes());
    let out = child.wait_with_output().ok()?;
    Some(plain(&String::from_utf8_lossy(&out.stdout)))
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' if chars.peek() == Some(&'[') => while chars.next().is_some_and(|c| !c.is_ascii_alphabetic()) {},
            '\x1b' if chars.peek() == Some(&']') => while chars.next().is_some_and(|c| c != '\x07' && c != '\x1b') {},
            '\x1b' => {}
            c => out.push(c),
        }
    }
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("  ·  ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_reads_the_session_json() {
        assert_eq!(run("echo ready", "{}").as_deref(), Some("ready"));
    }

    #[test]
    fn colours_and_blank_lines_are_dropped() {
        assert_eq!(plain("\x1b[1;32mOpus\x1b[0m nova\n\n\x1b]8;;http://x\x07link\x1b]8;;\x07 42%\n"), "Opus nova  ·  link 42%");
    }
}
