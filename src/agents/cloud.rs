use std::path::Path;
#[cfg(unix)]
use crate::remote::quote;

#[cfg(windows)]
fn quote(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => out.extend(std::iter::repeat_n('\\', std::mem::take(&mut slashes) + 1)),
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

pub const HOSTS: [(&str, &str, &str); 4] = [("claude", "Claude", "on claude.ai/code"), ("codex", "Codex", "on Codex Cloud"), ("kiro", "Kiro", "in Kiro's cloud"), ("copilot", "Copilot", "on GitHub")];

pub fn aimed(args: &str) -> (&'static str, &str) {
    let named = args.trim().split_once(':').and_then(|(h, rest)| Some((HOSTS.iter().find(|x| x.0 == h)?.0, rest.trim())));
    named.unwrap_or((HOSTS[0].0, args.trim()))
}

pub fn place(cloud: &str) -> &'static str {
    let host = HOSTS.iter().find(|h| cloud.strip_prefix(h.0).is_some_and(|r| r.starts_with(':'))).unwrap_or(&HOSTS[0]);
    host.2
}

pub fn ours(cloud: &str) -> bool {
    id(cloud).is_some()
}

pub fn url(cloud: &str) -> Option<&str> {
    cloud.find("https://").map(|i| &cloud[i..])
}

pub enum Told {
    Begun(String),
    Said(String),
}

fn first_link(text: &str) -> Option<String> {
    let at = text.find("https://github.com/").or_else(|| text.find("https://chatgpt.com/"))?;
    Some(text[at..].split(|c: char| c.is_whitespace() || "\"')>".contains(c)).next()?.trim_end_matches(['.', ',']).to_string())
}

fn read(host: &str, line: &str) -> Option<Told> {
    let plain = line.trim();
    match host {
        "kiro" => plain.strip_prefix("[cloud] session ").map(|id| Told::Begun(format!("kiro:{}", id.trim()))),
        "copilot" => first_link(plain).map(|l| Told::Begun(format!("copilot:{l}"))),
        _ => {
            let v: serde_json::Value = serde_json::from_str(plain).ok()?;
            match v["type"].as_str()? {
                "thread.started" => Some(Told::Begun(format!("codex:{}", first_link(plain).or_else(|| v["thread_id"].as_str().map(String::from))?))),
                "item.completed" if v["item"]["type"] == "agent_message" => Some(Told::Said(v["item"]["text"].as_str()?.into())),
                _ => None,
            }
        }
    }
}

pub fn run(host: &'static str, folder: &Path, prompt: &str, env: &[(String, String)], tell: impl Fn(Told) + Sync) -> Result<(), String> {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::Stdio;
    let (cmd, name) = match host {
        "copilot" => ("gh", "GitHub CLI"),
        "kiro" => ("kiro-cli", "Kiro"),
        _ => ("codex", "Codex"),
    };
    let exe = super::acp::find(cmd).ok_or_else(|| format!("{name} is not installed"))?;
    let repo = crate::pulls::origin_of(folder);
    let mut c = std::process::Command::new(exe);
    match host {
        "copilot" => _ = c.args(["agent-task", "create", "-F", "-"]),
        "kiro" => {
            c.args(["chat", "--cloud", "--no-interactive"]);
            repo.iter().for_each(|r| _ = c.args(["--repo", r]));
            c.args(["--", prompt]);
        }
        _ => _ = c.args(["exec", "--cloud", "--json", "--skip-git-repo-check", "-"]),
    }
    if host == "copilot" && repo.is_none() {
        return Err("Copilot works in a GitHub repository: pick a folder that has one".into());
    }
    c.envs(env.iter().map(|(k, v)| (k, v))).current_dir(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::remote::hidden(&mut c);
    let mut child = c.spawn().map_err(|e| format!("Could not run {name}: {e}"))?;
    if let Some(mut input) = child.stdin.take().filter(|_| host != "kiro") {
        _ = input.write_all(prompt.as_bytes());
    }
    let (out, err) = (child.stdout.take().ok_or("no output")?, child.stderr.take().ok_or("no output")?);
    let (mut said, mut wrong) = (String::new(), String::new());
    let begun = std::sync::atomic::AtomicBool::new(false);
    let pass = |line: &str| match read(host, line) {
        Some(Told::Begun(_)) if begun.swap(true, std::sync::atomic::Ordering::Relaxed) => {}
        Some(t) => tell(t),
        None => {}
    };
    std::thread::scope(|s| {
        s.spawn(|| {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                pass(&line);
                if !line.starts_with('[') {
                    wrong = format!("{wrong}{line}\n");
                }
            }
        });
        if host == "kiro" {
            _ = BufReader::new(out).read_to_string(&mut said);
        } else {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                pass(&line);
            }
        }
    });
    let ended = child.wait().map_err(|e| e.to_string())?;
    if !ended.success() {
        let why = wrong.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("it gave no reason");
        let denied = if host == "codex" && why.contains("code: 7,") { ". Your OpenAI account or workspace may not have Codex Cloud: check chatgpt.com/codex" } else { "" };
        return Err(format!("{name} could not run it: {}{denied}", crate::ui::inspect::short(why, 200)));
    }
    if !begun.load(std::sync::atomic::Ordering::Relaxed) {
        tell(Told::Begun(format!("{host}:{}", crate::calls::random())));
    }
    if !said.trim().is_empty() {
        tell(Told::Said(said.trim().into()));
    }
    Ok(())
}

pub fn id(url: &str) -> Option<&str> {
    let tail = url.split("/code/").nth(1)?;
    let id = tail.split(['?', '#', '/']).next()?;
    (id.starts_with("session_") || id.starts_with("cse_")).then_some(id)
}

fn link(screen: &str) -> Option<String> {
    let at = screen.find("https://claude.ai/code/")?;
    let url = screen[at..].split(|c: char| c.is_whitespace() || c == '"' || c == ')').next()?;
    id(url).map(|id| format!("https://claude.ai/code/{id}"))
}

fn said(screen: &str) -> String {
    let lines: Vec<&str> = screen.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let error = lines.iter().position(|l| l.starts_with("Error") || l.contains("Couldn't") || l.contains("Not uploading"));
    match error {
        Some(i) => lines[i..].iter().take(3).copied().collect::<Vec<_>>().join(" "),
        None => lines.last().map_or("claude stopped without saying why".into(), |l| l.to_string()),
    }
}

fn created(screen: &str) -> Option<(String, String)> {
    let title = screen.lines().find_map(|l| l.trim().strip_prefix("Created cloud session:")).map(str::trim).unwrap_or_default();
    link(screen).map(|url| (url, title.to_string()))
}

pub fn start(folder: &Path, prompt: &str, env: &[(String, String)]) -> Result<(String, String), String> {
    if super::slash::auth_status(env).is_some_and(|s| s["loggedIn"] != true) {
        return Err("Not signed in to Claude: sign in from More > Manage > Installation, then send it again".into());
    }
    let line = format!("claude --cloud {}", quote(prompt));
    let mut t = crate::term::Term::run(folder, 400, 60, &line, env).map_err(|e| format!("Could not run claude: {e}"))?;
    let (start, mut trusted) = (std::time::Instant::now(), false);
    while t.alive() && start.elapsed().as_secs() < 180 {
        if !trusted && t.text().contains("Yes, I trust this folder") {
            t.write(b"\x1b[B");
            std::thread::sleep(std::time::Duration::from_millis(300));
            t.write(b"\r");
            trusted = true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    let screen = t.text();
    match created(&screen) {
        Some(made) => Ok(made),
        None if t.alive() => Err(format!("No cloud session after 3 minutes: {}", said(&screen))),
        None => Err(said(&screen)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn arguments_are_quoted_for_the_windows_argv_parser() {
        assert_eq!(quote("Reply with ok"), r#""Reply with ok""#);
        assert_eq!(quote(r#"say "hi" in C:\dir\"#), r#""say \"hi\" in C:\dir\\""#);
        assert_eq!(quote(r#"a\"b"#), r#""a\\\"b""#);
    }

    #[test]
    fn a_prompt_names_its_cloud_and_each_cli_tells_its_session() {
        assert_eq!(aimed("kiro: fix it"), ("kiro", "fix it"));
        assert_eq!(aimed("Fix this: it breaks"), ("claude", "Fix this: it breaks"));
        assert_eq!(aimed("codex docs are old"), ("claude", "codex docs are old"));
        let begun = |host: &str, line: &str| match read(host, line) {
            Some(Told::Begun(c)) => c,
            _ => String::new(),
        };
        assert_eq!(begun("kiro", "[cloud] session 6c0d-1\r"), "kiro:6c0d-1");
        assert_eq!(begun("copilot", "https://github.com/a/b/pull/27/agent-sessions/5e."), "copilot:https://github.com/a/b/pull/27/agent-sessions/5e");
        assert_eq!(begun("codex", r#"{"type":"thread.started","thread_id":"t1"}"#), "codex:t1");
        assert!(matches!(read("codex", r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}"#), Some(Told::Said(t)) if t == "ok"));
        assert!(read("codex", "not json").is_none() && read("kiro", "[tool] status: Completed").is_none());
        assert_eq!((place("kiro:1"), place("https://claude.ai/code/session_1")), ("in Kiro's cloud", "on claude.ai/code"));
        assert_eq!((url("copilot:https://github.com/a"), url("kiro:1")), (Some("https://github.com/a"), None));
        assert!(ours("https://claude.ai/code/session_1") && !ours("kiro:1"));
    }

    #[test]
    fn the_session_link_and_errors_are_read_off_the_screen() {
        let screen = "Created cloud session: Acknowledgment\nView: https://claude.ai/code/session_01W8?from=cli&m=0\nResume with: claude --teleport session_01W8";
        assert_eq!(created(screen), Some(("https://claude.ai/code/session_01W8".into(), "Acknowledgment".into())));
        assert_eq!(id("claude.ai/code/cse_9x"), Some("cse_9x"));
        assert_eq!(id("https://claude.ai/code/onboarding"), None);
        assert_eq!(said("Welcome\nError: --cloud requires a claude.ai account.\nRun claude auth login.\n"), "Error: --cloud requires a claude.ai account. Run claude auth login.");
    }
}
