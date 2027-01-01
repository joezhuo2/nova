use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub const LEVELS: [&str; 3] = ["User", "Project", "Local"];
pub const SCOPES: [&str; 3] = ["user", "project", "local"];
pub const LISTS: [&str; 5] = ["allow", "ask", "deny", "env", "hooks"];
pub const HOOK_EVENTS: [&str; 14] = [
    "PreToolUse", "PostToolUse", "PostToolUseFailure", "Notification", "UserPromptSubmit", "SessionStart", "Stop", "StopFailure", "SubagentStart", "SubagentStop", "PreCompact", "SessionEnd",
    "PermissionRequest", "Elicitation",
];
pub const STYLES: [&str; 3] = ["default", "Explanatory", "Learning"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subagent {
    pub name: String,
    pub description: String,
    pub model: String,
    pub tools: String,
    pub path: PathBuf,
}

pub fn root(user: Option<&Path>) -> Option<PathBuf> {
    user.map(Path::to_path_buf).or_else(|| Some(std::env::home_dir()?.join(".claude")))
}

fn hook_rows(v: &Value) -> Vec<(String, usize, usize, String)> {
    let mut rows = Vec::new();
    for (event, groups) in v["hooks"].as_object().into_iter().flatten() {
        for (g, group) in groups.as_array().into_iter().flatten().enumerate() {
            let matcher = group["matcher"].as_str().filter(|m| !m.is_empty()).map_or(String::new(), |m| format!(" {m}"));
            for (h, hook) in group["hooks"].as_array().into_iter().flatten().enumerate() {
                let run = match hook["type"].as_str() {
                    Some("command") | None => hook["command"].as_str().unwrap_or_default().to_string(),
                    Some(kind) => format!("{kind} {}", hook["url"].as_str().or(hook["prompt"].as_str()).unwrap_or_default()),
                };
                rows.push((event.clone(), g, h, format!("{event}{matcher} = {run}")));
            }
        }
    }
    rows
}

fn add_hook(v: &mut Value, text: &str) -> Result<(), String> {
    let form = "Write it as Event = command, or Event Matcher = command";
    let (head, command) = text.split_once('=').map(|(h, c)| (h.trim(), c.trim())).filter(|(h, c)| !h.is_empty() && !c.is_empty()).ok_or(form)?;
    let (event, matcher) = head.split_once(char::is_whitespace).map_or((head, ""), |(e, m)| (e, m.trim()));
    let event = HOOK_EVENTS.iter().find(|e| e.eq_ignore_ascii_case(event)).ok_or_else(|| format!("{event} is not a hook event: use one of {}", HOOK_EVENTS.join(", ")))?;
    let mut groups: Vec<Value> = v["hooks"][*event].as_array().cloned().unwrap_or_default();
    let hook = json!({"type": "command", "command": command});
    match groups.iter_mut().find(|g| g["matcher"].as_str().unwrap_or_default() == matcher && g["hooks"].is_array()) {
        Some(group) => group["hooks"].as_array_mut().into_iter().for_each(|hooks| hooks.push(hook.clone())),
        None if matcher.is_empty() => groups.push(json!({"hooks": [hook]})),
        None => groups.push(json!({"matcher": matcher, "hooks": [hook]})),
    }
    set(v, &["hooks", event], Some(groups.into()));
    Ok(())
}

fn remove_hook(v: &mut Value, i: usize) {
    let Some((event, g, h, _)) = hook_rows(v).into_iter().nth(i) else { return };
    let mut groups: Vec<Value> = v["hooks"][event.as_str()].as_array().cloned().unwrap_or_default();
    if let Some(hooks) = groups[g]["hooks"].as_array_mut() {
        hooks.remove(h);
        if hooks.is_empty() {
            groups.remove(g);
        }
    }
    set(v, &["hooks", &event], (!groups.is_empty()).then(|| groups.into()));
}

pub fn text_at(v: &Value, keys: &[&str]) -> Option<String> {
    match keys.iter().try_fold(v, |at, k| at.get(k))? {
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub fn output_styles(folder: Option<&Path>, user: Option<&Path>) -> Vec<String> {
    let dirs = [root(user), folder.map(|f| f.join(".claude"))];
    let custom = dirs.into_iter().flatten().flat_map(|d| fs::read_dir(d.join("output-styles")).into_iter().flatten().flatten());
    let names = custom.filter_map(|e| Some(e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")).and_then(|p| Some(p.file_stem()?.to_string_lossy().into_owned())));
    STYLES.iter().map(|s| s.to_string()).chain(names).collect()
}

pub fn plugins(user: Option<&Path>) -> Vec<String> {
    let file = root(user).map(|r| r.join("plugins").join("installed_plugins.json"));
    let doc: Value = file.and_then(|f| fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    doc["plugins"].as_object().map_or(Vec::new(), |m| m.keys().cloned().collect())
}

pub fn mcp_file(level: usize, folder: Option<&Path>, user: Option<&Path>) -> Option<PathBuf> {
    match (level, user) {
        (1, _) => Some(folder?.join(".mcp.json")),
        (_, Some(user)) => Some(user.join(".claude.json")),
        (_, None) => Some(std::env::home_dir()?.join(".claude.json")),
    }
}

fn mcp_table(level: usize, folder: Option<&Path>, user: Option<&Path>) -> Value {
    let doc: Value = mcp_file(level, folder, user).and_then(|f| fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let project = folder.map(|f| f.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    if level == 2 { doc["projects"][project.as_str()]["mcpServers"].clone() } else { doc["mcpServers"].clone() }
}

pub fn mcp_config(scope: &str, name: &str, folder: Option<&Path>, user: Option<&Path>) -> Option<Value> {
    let level = SCOPES.iter().position(|s| *s == scope)?;
    Some(mcp_table(level, folder, user).get(name)?.clone()).filter(Value::is_object)
}

pub fn mcp_servers(level: usize, folder: Option<&Path>, user: Option<&Path>) -> Vec<(String, String)> {
    let servers = &mcp_table(level, folder, user);
    let about = |s: &Value| match s["url"].as_str() {
        Some(url) => url.to_string(),
        None => std::iter::once(s["command"].as_str().unwrap_or_default()).chain(s["args"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect::<Vec<_>>().join(" "),
    };
    servers.as_object().map_or(Vec::new(), |m| m.iter().map(|(name, s)| (name.clone(), about(s))).collect())
}

pub fn mcp_add(text: &str, scope: &str) -> Result<Vec<String>, String> {
    let mut words = text.split_whitespace().map(String::from);
    let (Some(name), Some(target)) = (words.next(), words.next()) else { return Err("Write it as name URL, or name command and its arguments".into()) };
    if name.starts_with('-') || !name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err("A server name takes letters, digits, dots, - and _".into());
    }
    let mut args: Vec<String> = ["mcp", "add", "--scope", scope].map(String::from).into();
    if target.starts_with("http://") || target.starts_with("https://") {
        args.extend(["--transport".into(), "http".into(), name, target]);
    } else {
        args.extend([name, "--".into(), target]);
        args.extend(words);
    }
    Ok(args)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server {
    pub name: String,
    pub target: String,
    pub state: String,
    pub scope: String,
}

impl Server {
    pub fn added(&self) -> bool {
        SCOPES.contains(&self.scope.as_str())
    }
}

/// The servers `claude mcp list` printed, as `name: target - <mark> status`, with the scope each was added in.
pub fn mcp_list(out: &str, folder: Option<&Path>, user: Option<&Path>) -> Vec<Server> {
    let scopes: Vec<(usize, Vec<String>)> = [2, 1, 0].into_iter().map(|l| (l, mcp_servers(l, folder, user).into_iter().map(|s| s.0).collect())).collect();
    out.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(": ")?;
            let at = [" - ✔", " - !", " - ✘", " - ⊘", " - ⏸", " - - "].iter().filter_map(|m| rest.find(m)).min()?;
            let (target, status) = (rest[..at].trim(), rest[at + 3..].trim());
            let state = match status.chars().next() {
                Some('✔') => "connected".to_string(),
                Some('!') => "needs sign-in".to_string(),
                Some('⊘') => "off".to_string(),
                Some('⏸') => "waiting for approval: run claude in this folder".to_string(),
                Some('✘') => status.split_once('—').map_or("failed".to_string(), |(_, why)| format!("failed: {}", why.trim())),
                _ => status.trim_start_matches(['-', ' ']).split(" (").next().unwrap_or_default().to_lowercase(),
            };
            let scope = match name {
                n if n.starts_with("claude.ai ") => "claude.ai".to_string(),
                n if n.starts_with("plugin:") => "plugin".to_string(),
                n => scopes.iter().find(|(_, names)| names.iter().any(|x| x == n)).map_or(String::new(), |(l, _)| SCOPES[*l].to_string()),
            };
            Some(Server { name: name.to_string(), target: target.trim_end_matches(" (HTTP)").trim_end_matches(" (SSE)").to_string(), state, scope })
        })
        .collect()
}

pub fn mcp_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_alphanumeric() || " .-_:@/".contains(c))
}

pub fn https(url: &str) -> bool {
    url.starts_with("https://") && url.len() <= 500 && url.len() > 8 && !url.chars().any(|c| c.is_whitespace() || c.is_control() || "\"'<>`^|\\{}".contains(c))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub about: String,
    pub url: Option<(String, &'static str)>,
}

/// Servers from the MCP registry's `GET /v0/servers` reply; each `url` is a remote that needs no key, with its transport.
pub fn registry(reply: &str) -> Result<Vec<Found>, String> {
    let v: Value = serde_json::from_str(reply).map_err(|e| format!("The registry sent something unreadable: {e}"))?;
    let clean = |s: &str, n: usize| s.chars().filter(|c| !c.is_control()).take(n).collect::<String>().trim().to_string();
    let found = v["servers"].as_array().ok_or("The registry sent no server list")?.iter().filter_map(|e| {
        let s = &e["server"];
        let full = s["name"].as_str()?;
        let (owner, last) = full.rsplit_once('/').unwrap_or(("", full));
        let short = if last == "mcp" || last == "server" { owner.rsplit('.').next().unwrap_or(last) } else { last };
        let name: String = short.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).take(40).collect();
        let remote = s["remotes"].as_array().into_iter().flatten().find_map(|r| {
            let kind = match r["type"].as_str()? {
                "streamable-http" => "http",
                "sse" => "sse",
                _ => return None,
            };
            let url = r["url"].as_str().filter(|u| https(u) && r.get("headers").is_none())?;
            Some((url.to_string(), kind))
        });
        (!name.trim_matches('-').is_empty()).then(|| Found { id: clean(full, 100), name, about: clean(s["description"].as_str().unwrap_or_default(), 200), url: remote })
    });
    Ok(found.collect())
}

pub fn agents_dir(level: usize, folder: Option<&Path>, user: Option<&Path>) -> Option<PathBuf> {
    match level {
        0 => Some(root(user)?.join("agents")),
        1 => Some(folder?.join(".claude").join("agents")),
        _ => None,
    }
}

pub fn front(text: &str) -> Option<(&str, &str)> {
    let rest = text.trim_start_matches('\u{feff}').strip_prefix("---")?;
    let end = rest.find("\n---")?;
    Some((&rest[..end], rest[end + 4..].trim_start_matches(['\r', '\n'])))
}

fn field(head: &str, key: &str) -> String {
    let line = head.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'));
    line.map_or(String::new(), |v| v.trim().trim_matches('"').to_string())
}

pub fn subagents(dir: &Path) -> Vec<Subagent> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md"));
    let mut all: Vec<Subagent> = files
        .filter_map(|path| {
            let text = fs::read_to_string(&path).ok()?;
            let head = front(&text)?.0;
            let name = Some(field(head, "name")).filter(|n| !n.is_empty()).or_else(|| Some(path.file_stem()?.to_string_lossy().into_owned()))?;
            Some(Subagent { name, description: field(head, "description"), model: field(head, "model"), tools: field(head, "tools"), path })
        })
        .collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

pub fn subagent_set(path: &Path, key: &str, value: &str) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let (head, body) = front(&text).ok_or("That file has no --- header to edit")?;
    let mut lines: Vec<String> = head.lines().map(|l| l.trim_end_matches('\r').to_string()).filter(|l| !l.is_empty()).collect();
    let (at, value) = (lines.iter().position(|l| l.strip_prefix(key).is_some_and(|r| r.starts_with(':'))), value.trim());
    match (at, value.is_empty()) {
        (Some(i), true) => _ = lines.remove(i),
        (Some(i), false) => lines[i] = format!("{key}: {value}"),
        (None, true) => {}
        (None, false) => lines.push(format!("{key}: {value}")),
    }
    fs::write(path, format!("---\n{}\n---\n{body}", lines.join("\n"))).map_err(|e| format!("Could not save {}: {e}", path.display()))
}

pub fn subagent_new(dir: &Path, text: &str) -> Result<PathBuf, String> {
    let (name, about) = text.split_once(':').map_or((text.trim(), ""), |(n, a)| (n.trim(), a.trim()));
    let slug: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() || about.is_empty() {
        return Err("Write it as name: what it is for".into());
    }
    let path = dir.join(format!("{slug}.md"));
    if path.exists() {
        return Err(format!("A subagent called {slug} already exists"));
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let body = format!("---\nname: {slug}\ndescription: {about}\n---\nYou are {slug}. {about}\n");
    fs::write(&path, body).map(|()| path).map_err(|e| format!("Could not create the subagent: {e}"))
}

/// `user` is the account's CLAUDE_CONFIG_DIR, if it has one.
pub fn path(level: usize, folder: Option<&Path>, user: Option<&Path>) -> Option<PathBuf> {
    match level {
        0 => Some(user.map(Path::to_path_buf).or_else(|| Some(std::env::home_dir()?.join(".claude")))?.join("settings.json")),
        1 => Some(folder?.join(".claude").join("settings.json")),
        _ => Some(folder?.join(".claude").join("settings.local.json")),
    }
}

pub fn load(path: &Path) -> Result<Value, String> {
    let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    match fs::read_to_string(path) {
        Ok(s) if s.trim().is_empty() => Ok(json!({})),
        Ok(s) => match serde_json::from_str::<Value>(&s) {
            Ok(v) if v.is_object() => Ok(v),
            Ok(_) => Err(format!("{name} does not hold a JSON object")),
            Err(e) => Err(format!("{name} is not valid JSON: {e}")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(format!("Could not read {name}: {e}")),
    }
}

pub fn save(path: &Path, v: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    _ = fs::remove_file(&tmp);
    fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, path)).map_err(|e| format!("Could not save {}: {e}", path.display()))
}

/// Sets `keys` to `value`, or removes it and an object it leaves empty.
pub fn set(v: &mut Value, keys: &[&str], value: Option<Value>) {
    let Some((last, parents)) = keys.split_last() else { return };
    match value {
        Some(value) => {
            let mut at = v;
            for k in parents {
                if !at[*k].is_object() {
                    at[*k] = json!({});
                }
                at = &mut at[*k];
            }
            at[*last] = value;
        }
        None => {
            let pointer: String = parents.iter().map(|k| format!("/{k}")).collect();
            let Some(parent) = v.pointer_mut(&pointer).and_then(Value::as_object_mut) else { return };
            parent.remove(*last);
            if parent.is_empty() && !parents.is_empty() {
                set(v, parents, None);
            }
        }
    }
}

/// The entries of list `k` of LISTS: permission rules, or env as `KEY=value`.
pub fn entries(v: &Value, k: usize) -> Vec<String> {
    match LISTS[k] {
        "env" => v["env"].as_object().map_or(Vec::new(), |m| m.iter().map(|(k, v)| format!("{k}={}", v.as_str().map_or(v.to_string(), str::to_string))).collect()),
        "hooks" => hook_rows(v).into_iter().map(|r| r.3).collect(),
        list => v["permissions"][list].as_array().map_or(Vec::new(), |a| a.iter().filter_map(|r| r.as_str().map(str::to_string)).collect()),
    }
}

pub fn add(v: &mut Value, k: usize, text: &str) -> Result<(), String> {
    match LISTS[k] {
        "env" => {
            let Some((key, value)) = text.split_once('=').filter(|(key, _)| !key.trim().is_empty()) else { return Err("Write it as KEY=value".into()) };
            set(v, &["env", key.trim()], Some(value.trim().into()));
        }
        "hooks" => add_hook(v, text)?,
        list => {
            let mut rules: Vec<Value> = v["permissions"][list].as_array().cloned().unwrap_or_default();
            if !rules.iter().any(|r| r == text) {
                rules.push(text.into());
            }
            set(v, &["permissions", list], Some(rules.into()));
        }
    }
    Ok(())
}

pub fn remove(v: &mut Value, k: usize, i: usize) {
    match LISTS[k] {
        "env" => {
            if let Some(key) = v["env"].as_object().and_then(|m| m.keys().nth(i).cloned()) {
                set(v, &["env", &key], None);
            }
        }
        "hooks" => remove_hook(v, i),
        list => {
            let mut rules: Vec<Value> = v["permissions"][list].as_array().cloned().unwrap_or_default();
            if i < rules.len() {
                rules.remove(i);
            }
            set(v, &["permissions", list], (!rules.is_empty()).then(|| rules.into()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keep_other_keys_and_drop_emptied_objects() {
        let mut v = json!({"hooks": {"Stop": []}, "model": "claude-opus-5-5", "permissions": {"allow": ["Bash(ls)"]}});
        set(&mut v, &["permissions", "defaultMode"], Some("plan".into()));
        add(&mut v, 0, "Bash(ls)").unwrap();
        add(&mut v, 2, "Read(.env)").unwrap();
        add(&mut v, 3, "FOO = bar=baz").unwrap();
        assert!(add(&mut v, 3, "nothing").is_err());
        assert_eq!(entries(&v, 0), ["Bash(ls)"]);
        assert_eq!(entries(&v, 3), ["FOO=bar=baz"]);
        assert_eq!(text_at(&v, &["permissions", "defaultMode"]).as_deref(), Some("plan"));
        remove(&mut v, 0, 0);
        remove(&mut v, 2, 0);
        set(&mut v, &["permissions", "defaultMode"], None);
        remove(&mut v, 3, 0);
        set(&mut v, &["model"], None);
        assert_eq!(v, json!({"hooks": {"Stop": []}}));
        let parsed: Value = serde_json::from_str(r#"{"z":1,"a":2}"#).unwrap();
        assert_eq!(serde_json::to_string(&parsed).unwrap(), r#"{"z":1,"a":2}"#, "key order survives a save");
    }

    #[test]
    fn hooks_are_added_under_their_event_and_matcher_and_removed_one_at_a_time() {
        let mut v = json!({"hooks": {"Stop": [{"hooks": [{"type": "http", "url": "https://example.com", "headers": {"Authorization": "secret"}}]}]}});
        add(&mut v, 4, "pretooluse Bash = npm run lint").unwrap();
        add(&mut v, 4, "PreToolUse Bash = npm test").unwrap();
        add(&mut v, 4, "Stop = say done").unwrap();
        assert!(add(&mut v, 4, "Sometimes = x").unwrap_err().contains("not a hook event"));
        assert!(add(&mut v, 4, "Stop").is_err());
        let rows = entries(&v, 4);
        assert_eq!(rows, ["Stop = http https://example.com", "Stop = say done", "PreToolUse Bash = npm run lint", "PreToolUse Bash = npm test"]);
        assert!(!rows.concat().contains("secret"), "headers are never listed");
        assert_eq!(v["hooks"]["PreToolUse"], json!([{"matcher": "Bash", "hooks": [{"type": "command", "command": "npm run lint"}, {"type": "command", "command": "npm test"}]}]));
        remove(&mut v, 4, 2);
        remove(&mut v, 4, 2);
        remove(&mut v, 4, 1);
        assert_eq!(entries(&v, 4), ["Stop = http https://example.com"]);
        assert!(v["hooks"]["PreToolUse"].is_null(), "an emptied event is dropped");
    }

    #[test]
    fn mcp_servers_are_read_from_each_scope_and_added_through_the_cli() {
        let dir = std::env::temp_dir().join(format!("nova-mcp-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let project = dir.to_string_lossy().replace('\\', "/");
        fs::write(dir.join(".mcp.json"), r#"{"mcpServers": {"docs": {"type": "http", "url": "https://example.com/mcp"}}}"#).unwrap();
        fs::write(dir.join(".claude.json"), json!({"mcpServers": {"files": {"command": "npx", "args": ["-y", "files"]}}, "projects": {project: {"mcpServers": {"mine": {"command": "run"}}}}}).to_string()).unwrap();
        let listed = [0, 1, 2].map(|level| mcp_servers(level, Some(&dir), Some(&dir)));
        let kept = (mcp_config("local", "mine", Some(&dir), Some(&dir)), mcp_config("user", "mine", Some(&dir), Some(&dir)), mcp_config("plugin", "docs", Some(&dir), Some(&dir)));
        _ = fs::remove_dir_all(&dir);
        assert_eq!(kept, (Some(json!({"command": "run"})), None, None), "a removed server's exact config can be put back with mcp add-json");
        assert_eq!(listed[0], [("files".to_string(), "npx -y files".to_string())]);
        assert_eq!(listed[1], [("docs".to_string(), "https://example.com/mcp".to_string())]);
        assert_eq!(listed[2], [("mine".to_string(), "run".to_string())]);
        assert_eq!(mcp_add("docs https://example.com/mcp", "user").unwrap(), ["mcp", "add", "--scope", "user", "--transport", "http", "docs", "https://example.com/mcp"]);
        assert_eq!(mcp_add("files npx -y files", "local").unwrap(), ["mcp", "add", "--scope", "local", "files", "--", "npx", "-y", "files"]);
        assert!(mcp_add("alone", "user").is_err());
        assert!(mcp_add("--scope project", "user").is_err(), "a name is never read as a flag");
    }

    #[test]
    fn the_mcp_list_output_becomes_servers_with_plain_states_and_scopes() {
        let dir = std::env::temp_dir().join(format!("nova-mcp-list-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(".claude.json"), json!({"mcpServers": {"context7": {"command": "cmd"}}}).to_string()).unwrap();
        let out = "Checking MCP server health…\n\nclaude.ai Gmail: https://gmailmcp.googleapis.com/mcp/v1 - ✔ Connected\n\
            context7: cmd /c npx -y @upstash/context7-mcp@latest - ⊘ Disabled for this project (re-enable via /mcp)\n\
            linear: https://mcp.linear.app/mcp (HTTP) - ! Needs authentication\n\
            broken: nosuchcmd  - ✘ Failed to connect — CONNECTION_CLOSED: Connection closed\n\
            plugin:pdf-viewer:pdf: npx -y @modelcontextprotocol/server-pdf --stdio - - Not checked (folder not trusted; run `claude` here)";
        let servers = mcp_list(out, None, Some(&dir));
        _ = fs::remove_dir_all(&dir);
        let rows: Vec<(&str, &str, &str, &str)> = servers.iter().map(|s| (s.name.as_str(), s.target.as_str(), s.state.as_str(), s.scope.as_str())).collect();
        assert_eq!(rows, [
            ("claude.ai Gmail", "https://gmailmcp.googleapis.com/mcp/v1", "connected", "claude.ai"),
            ("context7", "cmd /c npx -y @upstash/context7-mcp@latest", "off", "user"),
            ("linear", "https://mcp.linear.app/mcp", "needs sign-in", ""),
            ("broken", "nosuchcmd", "failed: CONNECTION_CLOSED: Connection closed", ""),
            ("plugin:pdf-viewer:pdf", "npx -y @modelcontextprotocol/server-pdf --stdio", "not checked", "plugin"),
        ]);
        assert!(servers[1].added() && !servers[0].added());
    }

    #[test]
    fn registry_servers_offer_only_keyless_https_remotes() {
        let reply = json!({"servers": [
            {"server": {"name": "com.notion/mcp", "description": "Notion\u{7}", "remotes": [{"type": "streamable-http", "url": "https://mcp.notion.com/mcp"}]}},
            {"server": {"name": "io.github.someone/files", "description": "Local files", "packages": [{"registryType": "npm"}]}},
            {"server": {"name": "ai.example/keyed", "remotes": [{"type": "sse", "url": "https://example.com/sse", "headers": [{"name": "X-Key"}]}]}},
            {"server": {"name": "ai.example/plain", "remotes": [{"type": "sse", "url": "http://example.com/sse"}]}},
            {"server": {"name": "ai.example/a b;rm", "remotes": [{"type": "streamable-http", "url": "https://example.com/mcp \"x"}]}}
        ]});
        let found = registry(&reply.to_string()).unwrap();
        let rows: Vec<(&str, &str, Option<&str>)> = found.iter().map(|f| (f.name.as_str(), f.about.as_str(), f.url.as_ref().map(|u| u.0.as_str()))).collect();
        assert_eq!(rows, [("notion", "Notion", Some("https://mcp.notion.com/mcp")), ("files", "Local files", None), ("keyed", "", None), ("plain", "", None), ("a-b-rm", "", None)]);
        assert_eq!(found[0].url.as_ref().unwrap().1, "http");
        assert!(registry("<html>").is_err());
    }

    #[test]
    fn a_subagent_is_created_listed_and_edited_without_touching_its_prompt() {
        let dir = std::env::temp_dir().join(format!("nova-subagents-{}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        assert!(subagent_new(&dir, "Reviewer").is_err(), "it needs a description");
        let path = subagent_new(&dir, "Code Reviewer: reviews a diff for bugs").unwrap();
        assert!(subagent_new(&dir, "code reviewer: again").is_err(), "a name is used once");
        subagent_set(&path, "model", "haiku").unwrap();
        subagent_set(&path, "tools", "Read, Grep").unwrap();
        subagent_set(&path, "description", "finds bugs").unwrap();
        subagent_set(&path, "tools", "").unwrap();
        let (all, text) = (subagents(&dir), fs::read_to_string(&path).unwrap());
        _ = fs::remove_dir_all(&dir);
        assert_eq!(all, [Subagent { name: "code-reviewer".into(), description: "finds bugs".into(), model: "haiku".into(), tools: String::new(), path }]);
        assert_eq!(text, "---\nname: code-reviewer\ndescription: finds bugs\nmodel: haiku\n---\nYou are code-reviewer. reviews a diff for bugs\n");
    }
}
