use super::settings;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub type Status = HashMap<String, (String, Vec<String>)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    pub user: Vec<String>,
    pub other: Vec<(usize, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Switch {
    On,
    Off,
    Locked(String),
}

pub fn key(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

pub fn clean(s: &str, n: usize) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(n).collect::<String>().trim().to_string()
}

pub fn config_dir(env: &[(String, String)]) -> Option<PathBuf> {
    env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v))
}

pub fn status(reply: &Value) -> Option<(Status, bool)> {
    let servers = reply["response"]["response"]["mcpServers"].as_array()?;
    let pending = servers.iter().any(|s| s["status"] == "pending");
    let tools = |s: &Value| s["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).filter(|t| !t.is_empty() && t.len() <= 64).map(key).take(500).collect();
    let listed = servers.iter().filter_map(|s| Some((key(s["name"].as_str()?), (clean(s["status"].as_str().unwrap_or_default(), 40), tools(s)))));
    Some((listed.collect(), pending))
}

// a claude with no prompt connects its servers and answers mcp_status without tokens or a saved session
pub fn look_up(folder: Option<&Path>, env: &[(String, String)]) -> Result<Status, String> {
    let mut cmd = Command::new("claude");
    cmd.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--session-id", &super::driver::uuid()]);
    cmd.args(["--no-session-persistence", "--settings", r#"{"disableAllHooks":true}"#]).envs(env.iter().map(|(k, v)| (k, v)));
    if let Some(folder) = folder {
        cmd.current_dir(folder);
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("Could not run claude: {e}"))?;
    let (Some(mut stdin), Some(out)) = (child.stdin.take(), child.stdout.take()) else { return Err("Could not talk to claude".into()) };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || BufReader::new(out).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str::<Value>(&l).ok()).filter(|v| v["type"] == "control_response").try_for_each(|v| tx.send(v)));
    let mut ask = |request: Value| writeln!(stdin, "{}", json!({"type": "control_request", "request_id": super::driver::uuid(), "request": request})).ok().and_then(|()| rx.recv_timeout(Duration::from_secs(30)).ok());
    let start = Instant::now();
    let got = match ask(json!({"subtype": "initialize"})) {
        None => Err("claude did not answer".to_string()),
        Some(_) => loop {
            match ask(json!({"subtype": "mcp_status"})).as_ref().and_then(status) {
                None => break Err("claude did not report its MCP servers".to_string()),
                Some((servers, pending)) if !pending || start.elapsed() > Duration::from_secs(40) => break Ok(servers),
                Some(_) => std::thread::sleep(Duration::from_secs(1)),
            }
        },
    };
    let _ = child.kill();
    let _ = child.wait();
    got
}

// shortcut: managed settings are not read, so a tool a policy denies shows as on; read managed-settings.json when someone needs it
pub fn rules(folder: Option<&Path>, user: Option<&Path>) -> Rules {
    let deny = |l: usize| settings::path(l, folder, user).and_then(|p| settings::load(&p).ok()).map_or(Vec::new(), |v| settings::entries(&v, 2));
    Rules { user: deny(0), other: (1..3).flat_map(|l| deny(l).into_iter().map(move |r| (l, r))).collect() }
}

fn covers(rule: &str, server: &str, tool: Option<&str>) -> bool {
    let base = format!("mcp__{server}");
    rule == base || rule == format!("{base}__*") || tool.is_some_and(|t| rule == format!("{base}__{t}"))
}

pub fn state(r: &Rules, server: &str, tool: &str) -> Switch {
    let s = key(server);
    if let Some((level, rule)) = r.other.iter().find(|(_, rule)| covers(rule, &s, Some(tool))) {
        return Switch::Locked(format!("Turned off in the {} settings by {rule}", settings::LEVELS[*level]));
    }
    if r.user.iter().any(|rule| covers(rule, &s, Some(tool))) { Switch::Off } else { Switch::On }
}

pub fn tools(status: Option<&Status>, r: &Rules, server: &str) -> Vec<String> {
    let s = key(server);
    let prefix = format!("mcp__{s}__");
    let mut all: Vec<String> = status.and_then(|m| m.get(&s)).map_or(Vec::new(), |t| t.1.clone());
    let named = r.user.iter().chain(r.other.iter().map(|o| &o.1)).filter_map(|rule| rule.strip_prefix(&prefix)).filter(|t| *t != "*" && !t.is_empty());
    for t in named {
        if !all.iter().any(|a| a == t) {
            all.push(t.to_string());
        }
    }
    all
}

pub fn switch(v: &mut Value, server: &str, known: &[String], tool: Option<&str>, on: bool) {
    let s = key(server);
    let mut deny: Vec<Value> = v["permissions"]["deny"].as_array().cloned().unwrap_or_default();
    let wide = |r: &Value| r.as_str().is_some_and(|r| covers(r, &s, None));
    let mine = |r: &Value| wide(r) || r.as_str().is_some_and(|r| r.starts_with(&format!("mcp__{s}__")));
    let rule = |t: &str| Value::from(format!("mcp__{s}__{t}"));
    match tool {
        None => {
            deny.retain(|r| !mine(r));
            if !on {
                deny.push(rule("*"));
            }
        }
        Some(t) if !on => {
            if !deny.iter().any(|r| wide(r) || *r == rule(t)) {
                deny.push(rule(t));
            }
        }
        Some(t) => {
            let all_off = deny.iter().any(wide);
            deny.retain(|r| !wide(r) && *r != rule(t));
            for other in known.iter().filter(|k| all_off && *k != t) {
                if !deny.contains(&rule(other)) {
                    deny.push(rule(other));
                }
            }
        }
    }
    settings::set(v, &["permissions", "deny"], (!deny.is_empty()).then(|| deny.into()));
}

fn dashed(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

// shortcut: the CLI shortens very long folder names in a way not copied here, so their logs are not found; copy it when someone hits it
pub fn log_dir(folder: Option<&Path>, server: &str) -> Option<PathBuf> {
    if folder.is_some_and(|f| crate::remote::split(f).is_some()) {
        return None;
    }
    let cwd = folder.map(Path::to_path_buf).or_else(|| std::env::current_dir().ok())?;
    #[cfg(windows)]
    let cache = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("claude-cli-nodejs").join("Cache");
    #[cfg(target_os = "macos")]
    let cache = std::env::home_dir()?.join("Library").join("Caches").join("claude-cli-nodejs");
    #[cfg(all(unix, not(target_os = "macos")))]
    let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|d| d.is_absolute()).or_else(|| Some(std::env::home_dir()?.join(".cache")))?.join("claude-cli-nodejs");
    Some(cache.join(dashed(&cwd.to_string_lossy())).join(format!("mcp-logs-{}", dashed(server))))
}

fn entry(line: &str) -> (bool, String) {
    let v: Value = serde_json::from_str(line).unwrap_or_default();
    let (kind, said) = ["error", "warn", "info", "debug"].iter().find_map(|k| Some((*k, v[k].as_str()?))).unwrap_or(("", line));
    let time = v["timestamp"].as_str().and_then(|t| t.get(11..19)).unwrap_or_default();
    (kind == "error" && !said.starts_with("Server stderr"), clean(&format!("{time}  {said}"), 400))
}

pub fn tail(dir: &Path, bytes: u64, lines: usize) -> Result<Vec<(bool, String)>, String> {
    let none = || "No log yet: the server has not started in this folder".to_string();
    let newest = std::fs::read_dir(dir).map_err(|_| none())?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).max().ok_or_else(none)?;
    let mut file = std::fs::File::open(&newest).map_err(|e| format!("Could not read the log: {e}"))?;
    let from = file.metadata().map_or(0, |m| m.len()).saturating_sub(bytes);
    let mut buf = Vec::new();
    file.seek(SeekFrom::Start(from)).and_then(|_| file.take(bytes).read_to_end(&mut buf)).map_err(|e| format!("Could not read the log: {e}"))?;
    let text = String::from_utf8_lossy(&buf);
    let whole = if from > 0 { text.split_once('\n').map_or("", |(_, rest)| rest) } else { &text };
    let mut out: Vec<(bool, String)> = whole.lines().filter(|l| !l.trim().is_empty()).map(entry).collect();
    out.drain(..out.len().saturating_sub(lines));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_switched_off_and_on_adds_and_removes_only_its_deny_rule() {
        let mut v = json!({"model": "opus", "permissions": {"allow": ["Bash(ls)"], "deny": ["Read(.env)"]}});
        let known = ["echo".to_string(), "add".to_string()];
        switch(&mut v, "claude.ai Docs", &known, Some("echo"), false);
        assert_eq!(v["permissions"]["deny"], json!(["Read(.env)", "mcp__claude_ai_Docs__echo"]));
        switch(&mut v, "claude.ai Docs", &known, Some("echo"), true);
        assert_eq!(v, json!({"model": "opus", "permissions": {"allow": ["Bash(ls)"], "deny": ["Read(.env)"]}}));
        switch(&mut v, "tiny", &known, None, false);
        assert_eq!(state(&rules_of(&v), "tiny", "add"), Switch::Off);
        switch(&mut v, "tiny", &known, Some("add"), true);
        assert_eq!(v["permissions"]["deny"], json!(["Read(.env)", "mcp__tiny__echo"]), "turning one on under all off keeps the others off");
        switch(&mut v, "tiny", &known, None, true);
        assert_eq!(v, json!({"model": "opus", "permissions": {"allow": ["Bash(ls)"], "deny": ["Read(.env)"]}}));
        let mut empty = json!({});
        switch(&mut empty, "tiny", &known, Some("add"), false);
        switch(&mut empty, "tiny", &known, Some("add"), true);
        assert_eq!(empty, json!({}), "an emptied deny list is dropped");
    }

    fn rules_of(v: &Value) -> Rules {
        Rules { user: settings::entries(v, 2), other: Vec::new() }
    }

    #[test]
    fn a_tool_denied_in_another_settings_level_is_locked_with_the_reason() {
        let r = Rules { user: vec!["mcp__tiny__echo".into()], other: vec![(1, "mcp__tiny__add".into()), (2, "mcp__docs".into())] };
        assert_eq!(state(&r, "tiny", "echo"), Switch::Off);
        assert_eq!(state(&r, "tiny", "add"), Switch::Locked("Turned off in the Project settings by mcp__tiny__add".into()));
        assert_eq!(state(&r, "docs", "search"), Switch::Locked("Turned off in the Local settings by mcp__docs".into()));
        assert_eq!(state(&r, "tiny", "ping"), Switch::On);
        let reply = json!({"type": "control_response", "response": {"response": {"mcpServers": [
            {"name": "tiny", "status": "connected", "tools": [{"name": "ping"}, {"name": "bad name\u{7}"}]},
            {"name": "slow", "status": "pending"}
        ]}}});
        let (found, pending) = status(&reply).unwrap();
        assert!(pending);
        assert_eq!(found["tiny"], ("connected".to_string(), vec!["ping".to_string(), "bad_name_".to_string()]));
        assert_eq!(tools(Some(&found), &r, "tiny"), ["ping", "bad_name_", "echo", "add"], "denied tools a server no longer lists still show");
    }

    #[test]
    fn the_log_tail_reads_only_the_end_of_the_newest_file() {
        let dir = std::env::temp_dir().join(format!("nova-mcp-logs-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        assert!(tail(&dir, 1000, 10).unwrap_err().starts_with("No log yet"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("2026-01-01T00-00-00-000Z.jsonl"), "{\"error\":\"old\"}\n").unwrap();
        let lines: String = (0..200).map(|i| format!("{{\"debug\":\"line {i}\\u001b[0m\",\"timestamp\":\"2026-12-08T23:03:31.433Z\"}}\n")).collect();
        std::fs::write(dir.join("2026-12-08T23-03-31-432Z.jsonl"), lines + "{\"error\":\"Connection failed\",\"timestamp\":\"2026-12-08T23:04:00.000Z\"}\n").unwrap();
        let got = tail(&dir, 2000, 5).unwrap();
        _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got.len(), 5);
        assert_eq!(got[3], (false, "23:03:31  line 199 [0m".to_string()), "control characters are dropped");
        assert_eq!(got[4], (true, "23:04:00  Connection failed".to_string()));
        assert!(log_dir(Some(Path::new("C:\\Users\\Joe\\.claude\\x")), "claude.ai Gmail").is_none_or(|d| d.ends_with(Path::new("C--Users-Joe--claude-x").join("mcp-logs-claude-ai-Gmail"))));
    }
}
