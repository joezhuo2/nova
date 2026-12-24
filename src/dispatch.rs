use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const FIRST_WAIT: u64 = 5;
const LAST_WAIT: u64 = 300;
const ASK: &str = "Enable Remote Control? (y/n)";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dispatch {
    pub folder: Option<PathBuf>,
    pub status: String,
    pub url: Option<String>,
    pub running: u32,
    pub failed: Option<String>,
    pub news: Option<(bool, String)>,
    loud: bool,
    run: u64,
}

pub type Hub = Arc<Mutex<Dispatch>>;

pub fn lock(hub: &Hub) -> MutexGuard<'_, Dispatch> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

impl Dispatch {
    pub fn up(&self) -> bool {
        matches!(self.status.as_str(), "Connected" | "Ready")
    }

    pub fn state(&self) -> &'static str {
        match (&self.folder, &self.failed) {
            (None, _) => "off",
            _ if self.up() => "on",
            (_, Some(_)) => "failed",
            _ => "starting",
        }
    }
}

/// Keeps `claude remote-control` running hidden in `folder`, starting it again with a growing wait whenever it ends.
pub fn start(hub: &Hub, folder: PathBuf, mode: &str, env: Vec<(String, String)>, demo: bool, loud: bool) {
    let mode = if mode == "manual" { "default" } else { mode }.to_string();
    let run = {
        let mut d = lock(hub);
        *d = Dispatch { folder: Some(folder.clone()), status: "Starting".into(), loud, run: d.run + 1, ..Dispatch::default() };
        if demo || cfg!(test) {
            (d.status, d.url) = ("Ready".into(), Some("https://claude.ai/code?environment=env_01DEMO".into()));
            d.news = loud.then(|| (true, "The demo starts no Remote Control server: this one is pretend".into()));
            return;
        }
        d.run
    };
    let hub = hub.clone();
    std::thread::spawn(move || {
        let mut wait = FIRST_WAIT;
        while lock(&hub).run == run {
            if serve(&hub, run, &folder, &mode, &env) {
                wait = FIRST_WAIT;
            }
            for _ in 0..wait * 5 {
                if lock(&hub).run != run {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            wait = (wait * 2).min(LAST_WAIT);
        }
    });
}

pub fn stop(hub: &Hub) {
    let mut d = lock(hub);
    *d = Dispatch { run: d.run + 1, ..Dispatch::default() };
}

fn serve(hub: &Hub, run: u64, folder: &Path, mode: &str, env: &[(String, String)]) -> bool {
    let argv = ["claude", "remote-control", "--no-create-session-in-dir", "--permission-mode", mode];
    let spawned = crate::remote::command(folder, &argv, env).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return fail(hub, run, "the Claude CLI was not found: install it from More > Manage > Installation".into()),
        Err(e) => return fail(hub, run, format!("could not start claude remote-control: {e}")),
    };
    let (Some(mut stdin), Some(mut out), Some(mut err)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else { return false };
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = err.read_to_string(&mut text);
        text
    });
    let reader = {
        let hub = hub.clone();
        std::thread::spawn(move || {
            let (mut raw, mut buf, mut answered, mut reached) = (Vec::new(), [0u8; 4096], false, false);
            while let Ok(n @ 1..) = out.read(&mut buf) {
                raw.extend_from_slice(&buf[..n]);
                raw.drain(..raw.len().saturating_sub(8192));
                let screen = strip(&String::from_utf8_lossy(&raw));
                // turning Dispatch on is the user's yes; the CLI keeps it and never asks again
                if !answered && screen.contains(ASK) {
                    answered = true;
                    let _ = stdin.write_all(b"y\n").and_then(|()| stdin.flush());
                }
                let mut d = lock(&hub);
                if d.run != run {
                    break;
                }
                read(&screen, &mut d);
                if d.up() && !reached {
                    reached = true;
                    d.failed = None;
                    if std::mem::take(&mut d.loud) {
                        let name = d.folder.as_deref().and_then(crate::config::folder_name).unwrap_or_default();
                        d.news = Some((true, format!("Dispatch from phone is on in {name}: start agents from the Claude app, or paste the copied claude.ai link")));
                    }
                }
            }
            reached
        })
    };
    let code = loop {
        if lock(hub).run != run {
            kill(&mut child);
            return false;
        }
        match child.try_wait() {
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Ok(Some(status)) => break status.code(),
            Err(_) => break None,
        }
    };
    let reached = reader.join().unwrap_or(false);
    fail(hub, run, why(&said.join().unwrap_or_default(), code));
    reached
}

fn kill(child: &mut Child) {
    let pid = child.id().to_string();
    let _ = crate::remote::command(Path::new(""), &["taskkill", "/T", "/F", "/PID", &pid], &[]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}

fn fail(hub: &Hub, run: u64, why: String) -> bool {
    let mut d = lock(hub);
    if d.run == run {
        d.status = "Stopped".into();
        if d.failed.as_ref() != Some(&why) {
            let place = d.folder.as_deref().and_then(crate::config::folder_name).unwrap_or_default();
            d.news = Some((false, format!("Dispatch stopped in {place}: {}", why.split(". ").next().unwrap_or_default().trim_end_matches('.'))));
        }
        d.failed = Some(why);
    }
    false
}

pub fn why(err: &str, code: Option<i32>) -> String {
    let err = strip(err);
    let lines: Vec<&str> = err.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let line = lines.iter().find(|l| l.starts_with("Error:") || l.contains("did not start")).or(lines.last());
    match line {
        Some(l) => l.strip_prefix("Error:").unwrap_or(l).trim().chars().take(300).collect(),
        None => format!("claude remote-control ended with exit code {}", code.map_or("unknown".into(), |c| c.to_string())),
    }
}

pub fn strip(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => _ = chars.by_ref().find(|c| ('@'..='~').contains(c)),
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == '\u{1b}' && chars.next().is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn read(screen: &str, d: &mut Dispatch) {
    if let Some(at) = screen.rfind("https://claude.ai/code?environment=") {
        d.url = screen[at..].split_whitespace().next().map(str::to_string);
    }
    if let Some(line) = screen.lines().rev().map(str::trim).find(|l| l.starts_with('·') && l.contains(" · ")) {
        d.status = line.split(" · ").next().unwrap_or_default().trim_start_matches(|c: char| !c.is_alphanumeric()).to_string();
    }
    if let Some(at) = screen.rfind("Capacity: ") {
        d.running = screen[at + 10..].split('/').next().and_then(|n| n.trim().parse().ok()).unwrap_or(d.running);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_screen_gives_its_state_link_and_running_sessions() {
        let first = "\n·|· Connecting · nova-cloud-probe · master\n";
        let mut d = Dispatch::default();
        read(&strip(first), &mut d);
        assert_eq!((d.status.as_str(), d.up(), d.url.as_deref()), ("Connecting", false, None));
        let more = "\u{1b}[1A\u{1b}[J·✔\u{fe0e}· Connected · nova-cloud-probe · master\n    Capacity: 0/32 · New sessions will be created in the current directory\n\nContinue coding in the Claude mobile app or https://claude.ai/code?environment=env_01Uvd5kMw9CgTfTnGEzbuJV7\nOr ask Claude to work in this folder from your projects on claude.ai\nspace to show QR code · w to toggle spawn mode\n\u{1b}[7A\u{1b}[J·✔\u{fe0e}· Connected · nova-cloud-probe · master\n    Capacity: 1/32 · New sessions will be created in the current directory\n    \u{1b}]8;;https://claude.ai/code/session_01W8GsjRXQgK5oH6xCvVycCa?from=cli\u{7}Attached\u{1b}]8;;\u{7}\n";
        let screen = strip(&format!("{first}{more}"));
        assert!(!screen.contains('\u{1b}') && screen.contains("    Attached\n"), "{screen:?}");
        read(&screen, &mut d);
        assert_eq!((d.status.as_str(), d.running), ("Connected", 1));
        assert_eq!(d.url.as_deref(), Some("https://claude.ai/code?environment=env_01Uvd5kMw9CgTfTnGEzbuJV7"));
        read("\u{1b}[8A\u{1b}[J[08:21:31] Session failed: Process exited with error cse_01\n·✔\u{fe0e}· Ready · nova-cloud-probe · master\n    Capacity: 0/32 · New sessions\n", &mut d);
        assert_eq!((d.status.as_str(), d.running, d.up()), ("Ready", 0, true));
        assert!(!strip("control · ctrl+c to stop\n\nEnable Remote Control? (y/n) ").lines().any(|l| l.starts_with('·')));
    }

    #[test]
    fn a_failure_says_the_cli_s_own_reason() {
        let trust = "Error: Workspace not trusted. Please run `claude` in C:\\work first to review and accept the workspace trust dialog.\n";
        assert_eq!(why(trust, Some(1)), "Workspace not trusted. Please run `claude` in C:\\work first to review and accept the workspace trust dialog.");
        let served = "Error: This folder is already served by a terminal `claude remote-control` on this device. Stop it first.\nExiting in about 73 seconds.\n";
        assert!(why(served, Some(1)).starts_with("This folder is already served"));
        let asked = "\nRemote Control did not start: \"Enable Remote Control?\" got no answer. Run `claude remote-control` at a terminal and answer y once; it won't ask again.\n";
        assert!(why(asked, Some(1)).starts_with("Remote Control did not start"));
        assert_eq!(why("", Some(3)), "claude remote-control ended with exit code 3");
        assert_eq!(why("\u{1b}[31msomething broke\u{1b}[0m\n", None), "something broke");
    }

    #[test]
    fn the_switch_flips_without_a_real_claude_in_tests_and_the_state_follows() {
        let hub: Hub = Arc::default();
        assert_eq!(lock(&hub).state(), "off");
        start(&hub, Path::new("work").join("api"), "manual", Vec::new(), false, true);
        let d = lock(&hub).clone();
        assert_eq!((d.state(), d.folder.as_deref()), ("on", Some(Path::new("work").join("api").as_path())));
        assert!(d.news.is_some_and(|n| n.0));
        fail(&hub, d.run, why("Error: Workspace not trusted. Please run `claude` in C:\\work first.", Some(1)));
        let mut f = lock(&hub).clone();
        assert_eq!((f.state(), f.news.take()), ("failed", Some((false, "Dispatch stopped in api: Workspace not trusted".to_string()))), "the notice keeps the first sentence");
        lock(&hub).news = None;
        fail(&hub, d.run, why("Error: Workspace not trusted. Please run `claude` in C:\\work first.", Some(1)));
        assert!(lock(&hub).news.is_none(), "the same failure on a retry says nothing new");
        let failed = Dispatch { folder: d.folder.clone(), status: "Stopped".into(), failed: Some("x".into()), ..Dispatch::default() };
        assert_eq!(failed.state(), "failed");
        assert_eq!(Dispatch { status: "Connecting".into(), ..failed.clone() }.state(), "failed", "a retry after a failure keeps saying so until it is up");
        assert_eq!(Dispatch { status: "Starting".into(), failed: None, ..failed }.state(), "starting");
        stop(&hub);
        let d = lock(&hub).clone();
        assert_eq!((d.state(), d.run), ("off", 2), "a stop ends the running loop");
    }
}
