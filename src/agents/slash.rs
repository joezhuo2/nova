use serde_json::{Value, json};

/// Commands Nova answers itself, because the CLI only runs them in its interactive terminal.
pub const NATIVE: [(&str, &str); 29] = [
    ("clear", "Start a new agent in this folder"),
    ("goal", "Keep working until a condition is met: /goal CONDITION, /goal to edit it, /goal clear"),
    ("context", "Show what fills the context window"),
    ("status", "Show the session, account and environment"),
    ("cost", "Show this session's cost and time"),
    ("btw", "Ask a side question; the running turn carries on"),
    ("mcp", "Show MCP servers; /mcp enable, disable or login NAME"),
    ("permissions", "Show the permission rules"),
    ("hooks", "Show the hooks for each event"),
    ("memory", "Open the Memory card: CLAUDE.md files and auto memory"),
    ("agents", "Create and edit subagents in the Claude Code settings card"),
    ("plugin", "Install plugins and switch them on or off in the Library card"),
    ("output-style", "Pick the output style in the Claude Code settings card"),
    ("config", "Open Settings"),
    ("add-dir", "Give this chat, or new agents, another folder"),
    ("export", "Save the transcript to Downloads"),
    ("rename", "Name this session: /rename NEW NAME"),
    ("schedule", "Run a prompt in this chat on a timer: /schedule every 30m PROMPT or daily 09:00 PROMPT, or when something happens: /schedule on ci-failed PROMPT (also comment, issue, chat-done, signal:NAME); /schedule new every 30m PROMPT starts a new chat each time"),
    ("cloud", "Send a prompt to a new cloud session on claude.ai/code: /cloud PROMPT, or to another cloud: /cloud codex: PROMPT, kiro: or copilot:"),
    ("login", "Sign in to Claude in the Installation card"),
    ("doctor", "Check the Claude Code install, sign-in, settings and MCP servers"),
    ("stats", "Show tokens by day and by project in the Usage history card"),
    ("insights", "Create Claude Code's insights report in the background and open it"),
    ("logout", "Sign out of Claude in the Installation card"),
    ("release-notes", "Show what changed in Nova and in Claude Code"),
    ("feedback", "Open a new Nova issue on GitHub: /feedback TITLE"),
    ("bug", "Report a Nova bug: see the details first, then open the issue on GitHub: /bug TITLE"),
    ("issue", "Write a GitHub issue for one of your projects: /issue TITLE"),
    ("vim", "Turn Vim keys in the message box on or off"),
];

pub fn native(prompt: &str) -> Option<(&str, &str)> {
    let rest = prompt.strip_prefix('/')?;
    let (name, args) = rest.split_once(char::is_whitespace).map_or((rest, ""), |(n, a)| (n, a.trim()));
    NATIVE.iter().any(|c| c.0 == name).then_some((name, args))
}

pub fn named(prompt: &str) -> bool {
    let word = prompt.strip_prefix('/').and_then(|r| r.split(char::is_whitespace).next());
    word.is_some_and(|w| !w.is_empty() && w.chars().all(|c| c.is_alphanumeric() || "-_:.".contains(c)))
}

/// The control request that answers `name`, for the commands that ask the running session.
pub fn request(name: &str, args: &str) -> Option<Value> {
    Some(match (name, args.split_once(' ')) {
        ("context", _) => json!({"subtype": "get_context_usage"}),
        ("status", _) => json!({"subtype": "get_status"}),
        ("cost", _) => json!({"subtype": "get_session_cost"}),
        ("btw", _) if !args.trim().is_empty() => json!({"subtype": "side_question", "question": args.trim()}),
        ("mcp", Some((on @ ("enable" | "disable"), server))) => json!({"subtype": "mcp_toggle", "serverName": server.trim(), "enabled": on == "enable"}),
        ("mcp", _) => json!({"subtype": "mcp_status"}),
        ("permissions", _) => json!({"subtype": "list_permission_rules"}),
        ("hooks", _) => json!({"subtype": "get_hooks_listing"}),
        _ => return None,
    })
}

fn tokens(n: f64) -> String {
    match n {
        n if n >= 1_000_000.0 => format!("{:.1}M", n / 1_000_000.0),
        n if n >= 1_000.0 => format!("{:.1}k", n / 1_000.0),
        n => format!("{n:.0}"),
    }
}

/// What `claude auth status` reports for the account `env` selects.
pub fn auth_status(env: &[(String, String)]) -> Option<Value> {
    let mut cmd = std::process::Command::new("claude");
    cmd.args(["auth", "status", "--json"]).envs(env.iter().map(|(k, v)| (k, v)));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    serde_json::from_slice(&cmd.output().ok()?.stdout).ok()
}

pub fn cli(args: &[String], folder: Option<&std::path::Path>, env: &[(String, String)]) -> Result<String, String> {
    let argv: Vec<&str> = std::iter::once("claude").chain(args.iter().map(String::as_str)).collect();
    let mut cmd = crate::remote::command(folder.unwrap_or(std::path::Path::new("")), &argv, env);
    let out = cmd.stdin(std::process::Stdio::null()).output().map_err(|e| format!("Could not run claude: {e}"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if out.status.success() {
        return Ok(text(&out.stdout));
    }
    let said = Some(text(&out.stderr)).filter(|e| !e.is_empty()).unwrap_or_else(|| text(&out.stdout));
    if let Some(f) = folder {
        crate::remote::refused(f, &said);
    }
    Err(said.lines().last().unwrap_or("claude did not say why it failed").to_string())
}

/// `claude mcp login NAME` in a console nobody sees: the CLI wants a terminal, opens the browser and ends on the OAuth callback.
pub fn mcp_login(name: &str, folder: Option<&std::path::Path>, env: &[(String, String)]) -> Result<(), String> {
    if !super::settings::mcp_name(name) {
        return Err(format!("{name} is not a server name"));
    }
    let here = folder.unwrap_or(std::path::Path::new(""));
    let far = crate::remote::shell_line(here, Some(&["claude", "mcp", "login", name]));
    let (start, mut opened) = (std::time::Instant::now(), far.is_none());
    let (line, env) = far.unwrap_or_else(|| (format!("claude mcp login \"{name}\""), env.to_vec()));
    let t = crate::term::Term::run(here, 400, 40, &line, &env).map_err(|e| format!("Could not start the sign-in: {e}"))?;
    while t.alive() && start.elapsed().as_secs() < 600 {
        // shortcut: over SSH the browser's localhost callback does not reach the remote claude, forward its port when someone needs SSH connector sign-in
        if let Some(url) = crate::setup::link(&t.text()).filter(|_| !opened) {
            crate::platform::browse(&url);
            opened = true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    match t.exit_code() {
        Some(0) => Ok(()),
        None => Err("The sign-in was not finished within 10 minutes".into()),
        Some(_) => Err(said(&t.text())),
    }
}

fn said(screen: &str) -> String {
    let why = screen.lines().rev().find_map(|l| l.find("Couldn't").map(|i| l[i..].to_string()));
    why.or_else(|| screen.lines().last().map(str::to_string)).unwrap_or_else(|| "The sign-in failed".into())
}

pub struct ContextPart {
    pub name: String,
    pub tokens: u64,
    pub slot: Option<usize>,
}

pub struct ContextUse {
    pub parts: Vec<ContextPart>,
    pub used: u64,
    pub max: u64,
    pub free: u64,
}

fn room(r: &Value) -> f64 {
    let max = r["maxTokens"].as_f64().unwrap_or(0.0).max(0.0);
    r["autoWindowAhead"].as_f64().filter(|w| *w > 0.0).map_or(max, |w| w.min(max))
}

pub fn context_use(reply: &Value) -> Result<ContextUse, String> {
    let r = &reply["response"];
    let Some(list) = r["categories"].as_array().filter(|_| reply["subtype"] != "error") else {
        return Err(format!("Claude did not say what fills it: {}", reply["error"].as_str().unwrap_or("no reason given")));
    };
    let count = |v: &Value| v.as_f64().unwrap_or(0.0).max(0.0) as u64;
    let (used, max) = (count(&r["totalTokens"]), room(r) as u64);
    let (mut parts, mut slots, mut free) = (Vec::new(), 0.., None);
    for c in list {
        let tokens = count(&c["tokens"]);
        if c["kind"] == "free" {
            free = Some(tokens.saturating_sub(count(&r["maxTokens"]) - max));
            continue;
        }
        let slot = if c["kind"] == "used" { slots.next() } else { None };
        if tokens > 0 {
            parts.push(ContextPart { name: c["name"].as_str().unwrap_or("Other").into(), tokens, slot });
        }
    }
    parts.sort_by_key(|p| p.slot.is_none());
    Ok(ContextUse { parts, used, max, free: free.unwrap_or(max.saturating_sub(used)) })
}

/// A chat note from the answer to the request for `name`.
pub fn note(name: &str, args: &str, reply: &Value) -> String {
    let r = &reply["response"];
    if reply["subtype"] == "error" {
        return format!("**/{name} failed:** {}", reply["error"].as_str().unwrap_or("no reason given"));
    }
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    match name {
        "context" => {
            let (used, max) = (r["totalTokens"].as_f64().unwrap_or(0.0), room(r));
            let cats: Vec<&Value> = r["categories"].as_array().into_iter().flatten().filter(|c| c["kind"] != "free" && c["tokens"].as_f64().unwrap_or(0.0) > 0.0).collect();
            let top = cats.iter().filter_map(|c| c["tokens"].as_f64()).fold(1.0, f64::max);
            let width = cats.iter().map(|c| text(&c["name"]).chars().count()).max().unwrap_or(0);
            let rows: Vec<String> = cats
                .iter()
                .map(|c| {
                    let n = c["tokens"].as_f64().unwrap_or(0.0);
                    let bar = "█".repeat(((n / top) * 24.0).round().max(1.0) as usize);
                    let tag = if c["kind"] == "used" { "" } else { " (not in use)" };
                    format!("{:<width$}  {bar} {}{tag}", text(&c["name"]), tokens(n))
                })
                .collect();
            format!("**Context:** {} of {} tokens ({}%)\n```\n{}\n```", tokens(used), tokens(max), (used / max.max(1.0) * 100.0).round(), rows.join("\n"))
        }
        "status" => r["sections"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| {
                let rows: Vec<String> = s["rows"].as_array().into_iter().flatten().map(|row| match row["label"].as_str() {
                    Some(label) => format!("- {label}: {}", text(&row["value"])),
                    None => format!("- {}", text(&row["value"])),
                }).collect();
                format!("**{}**\n{}", text(&s["title"]), rows.join("\n"))
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
        "cost" => format!("**Cost**\n```\n{}\n```", text(&r["text"])),
        "btw" => format!("**Side question:** {args}\n\n{}", text(&r["response"])),
        "mcp" if request(name, args).is_some_and(|q| q["subtype"] == "mcp_toggle") => format!("**MCP:** {args}d"),
        "mcp" => {
            let rows: Vec<String> = r["mcpServers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    let tools = s["tools"].as_array().map_or(String::new(), |t| format!(", {} tools", t.len()));
                    format!("- `{}`: {}{tools}", text(&s["name"]), text(&s["status"]))
                })
                .collect();
            format!("**MCP servers**\n{}\n\n`/mcp enable NAME` or `/mcp disable NAME` turns one on or off and `/mcp login NAME` signs in to one. **Connectors** in the bar's ⋯ menu adds, removes, signs in to and switches them all.", rows.join("\n"))
        }
        "permissions" => {
            let rows: Vec<String> = r["state"]["rules"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|rule| format!("- {} `{}` ({})", text(&rule["behavior"]), text(&rule["rule"]), text(&rule["source"])))
                .collect();
            if rows.is_empty() { "**Permission rules:** none".into() } else { format!("**Permission rules**\n{}", rows.join("\n")) }
        }
        "hooks" => {
            let rows: Vec<String> = r["events"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| e["hookCount"].as_u64().unwrap_or(0) > 0)
                .map(|e| format!("- {}: {} ({})", text(&e["name"]), e["hookCount"], text(&e["summary"]).to_lowercase()))
                .collect();
            if rows.is_empty() { "**Hooks:** none".into() } else { format!("**Hooks**\n{}", rows.join("\n")) }
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_commands_parse_and_become_notes() {
        assert_eq!(native("/mcp disable context7"), Some(("mcp", "disable context7")));
        assert_eq!(native("/compact keep the plan"), None, "the CLI runs /compact itself");
        assert_eq!(request("mcp", "disable context7").unwrap()["enabled"], false);
        assert!(request("memory", "").is_none());
        assert_eq!(request("btw", "which file has the parser?").unwrap(), json!({"subtype": "side_question", "question": "which file has the parser?"}));
        assert!(request("btw", " ").is_none(), "nothing to ask");
        let aside = note("btw", "which file?", &json!({"subtype": "success", "response": {"response": "parse.rs", "synthetic": false}}));
        assert_eq!(aside, "**Side question:** which file?\n\nparse.rs");
        let reply = json!({"subtype": "success", "response": {"totalTokens": 30883, "maxTokens": 1000000, "percentage": 3, "categories": [
            {"name": "System prompt", "tokens": 2681, "kind": "used"}, {"name": "Messages", "tokens": 5223, "kind": "used"}, {"name": "Free space", "tokens": 936117, "kind": "free"}
        ]}});
        let read = context_use(&reply).ok().unwrap();
        assert_eq!((read.used, read.max, read.free, read.parts.len(), read.parts[1].slot), (30883, 1_000_000, 936_117, 2, Some(1)));
        let mut ahead = reply.clone();
        ahead["response"]["autoWindowAhead"] = json!(400_000);
        let read = context_use(&ahead).ok().unwrap();
        assert_eq!((read.max, read.free), (400_000, 336_117), "the window Claude Code compacts at counts from the first turn");
        assert!(note("context", "", &ahead).starts_with("**Context:** 30.9k of 400.0k tokens (8%)"), "{}", note("context", "", &ahead));
        assert!(context_use(&json!({"subtype": "error", "error": "no session"})).is_err_and(|e| e.ends_with("no session")));
        let context = note("context", "", &reply);
        assert!(context.starts_with("**Context:** 30.9k of 1.0M tokens (3%)"), "{context}");
        assert!(context.contains("Messages       ████████████████████████ 5.2k") && !context.contains("Free space"), "{context}");
        let failed = note("status", "", &json!({"subtype": "error", "error": "no session"}));
        assert_eq!(failed, "**/status failed:** no session");
    }

    #[test]
    fn a_failed_sign_in_reports_the_line_that_says_why() {
        let screen = "Starting authentication for \"linear\"…\nWaiting for authorization… (^C to cancel)\nOr paste the redirect URL here: Couldn't complete authentication for \"linear\": Issuer mismatch";
        assert_eq!(said(screen), "Couldn't complete authentication for \"linear\": Issuer mismatch");
        assert_eq!(said("Error: unknown server"), "Error: unknown server");
        assert!(mcp_login("x\" & calc", None, &[]).is_err(), "a name that could break out of its quotes never runs");
    }
}
