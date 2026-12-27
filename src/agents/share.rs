use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Mcp {
    pub cli: &'static str,
    pub file: &'static str,
    toml: bool,
    key: &'static str,
}

pub const MCP: [Mcp; 7] = [
    Mcp { cli: "codex", file: ".codex/config.toml", toml: true, key: "mcp_servers" },
    Mcp { cli: "opencode", file: ".config/opencode/opencode.json", toml: false, key: "mcp" },
    Mcp { cli: "kiro", file: ".kiro/settings/mcp.json", toml: false, key: "mcpServers" },
    Mcp { cli: "copilot", file: ".copilot/mcp-config.json", toml: false, key: "mcpServers" },
    Mcp { cli: "gemini", file: ".gemini/settings.json", toml: false, key: "mcpServers" },
    Mcp { cli: "qwen", file: ".qwen/settings.json", toml: false, key: "mcpServers" },
    Mcp { cli: "antigravity", file: ".gemini/config/mcp_config.json", toml: false, key: "mcpServers" },
];
pub const MCP_BUILT_IN: [&str; 1] = ["grok"];

pub const SKILLS: [(&str, &str); 7] = [
    ("codex", ".agents/skills"),
    ("kiro", ".agents/skills"),
    ("copilot", ".agents/skills"),
    ("gemini", ".agents/skills"),
    ("qwen", ".agents/skills"),
    ("grok", ".agents/skills"),
    ("antigravity", ".gemini/config/skills"),
];
pub const SKILLS_BUILT_IN: [&str; 1] = ["opencode"];

#[derive(Clone, Debug, PartialEq)]
pub enum St {
    Missing,
    Ours,
    Theirs,
    Clash,
    Edited,
    Builtin,
    Skip(String),
    Broken(String),
}

impl St {
    pub fn has(&self) -> bool {
        matches!(self, St::Ours | St::Theirs | St::Edited | St::Builtin)
    }

    pub fn said(&self) -> String {
        match self {
            St::Missing => "missing".into(),
            St::Ours => "has it, Nova added it".into(),
            St::Theirs => "has its own copy".into(),
            St::Clash => "has a different folder of that name".into(),
            St::Edited => "has it, changed by hand since Nova added it".into(),
            St::Builtin => "reads Claude's own copy".into(),
            St::Skip(why) => format!("skipped, {why}"),
            St::Broken(why) => format!("not changed, {why}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Roots {
    pub home: PathBuf,
    pub state: PathBuf,
    pub claude: PathBuf,
    pub skills: PathBuf,
}

pub type States = Vec<(&'static str, St)>;

static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn writing() -> std::sync::MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, Default)]
pub struct Survey {
    pub mcp: HashMap<String, States>,
    pub skills: HashMap<String, States>,
}

pub fn name(cli: &str) -> &'static str {
    super::acp::PROVIDERS.iter().find(|p| p.id == cli).map_or("", |p| p.name)
}

fn refs(s: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(at) = rest.find("${") {
        let Some(close) = rest[at..].find('}') else { break };
        let inner = &rest[at + 2..at + close];
        let (var, default) = inner.split_once(":-").map_or((inner, false), |(v, _)| (v, true));
        if !var.is_empty() && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            out.push((var.to_string(), default));
        }
        rest = &rest[at + close + 1..];
    }
    out
}

fn whole(s: &str) -> Option<&str> {
    s.strip_prefix("${")?.strip_suffix('}').filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

fn pairs(v: &Value) -> Vec<(String, String)> {
    v.as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_str()?.to_string()))).collect()
}

fn object(p: &[(String, String)], f: impl Fn(&str) -> Result<String, String>) -> Result<Value, String> {
    p.iter().map(|(k, v)| Ok((k.clone(), Value::String(f(v)?)))).collect::<Result<Map<_, _>, String>>().map(Value::Object)
}

pub fn convert(cli: &str, d: &Value) -> Result<Value, String> {
    let kind = match d["type"].as_str() {
        None | Some("stdio") => "stdio",
        Some("http" | "streamable-http") => "http",
        Some("sse") => "sse",
        Some(t) => return Err(format!("its transport {t} is unknown")),
    };
    let (command, args, env) = (d["command"].as_str().unwrap_or_default().to_string(), strings(&d["args"]), pairs(&d["env"]));
    let (url, headers) = (d["url"].as_str().unwrap_or_default().to_string(), pairs(&d["headers"]));
    match kind {
        "stdio" if command.is_empty() => return Err("it has no command".into()),
        "http" | "sse" if url.is_empty() => return Err("it has no URL".into()),
        _ => {}
    }
    let stdio = kind == "stdio";
    let start: Vec<&String> = std::iter::once(&command).chain(&args).chain(std::iter::once(&url)).collect();
    let fixed = || start.iter().all(|s| refs(s).is_empty());
    let any = |p: &[(String, String)]| p.iter().any(|(_, v)| !refs(v).is_empty());
    let defaults = |p: &[(String, String)]| start.iter().map(|s| s.as_str()).chain(p.iter().map(|(_, v)| v.as_str())).any(|s| refs(s).iter().any(|r| r.1));
    let same = |v: &str| Ok::<String, String>(v.to_string());
    let mut o = Map::new();
    let mut put = |k: &str, v: Value| {
        let empty = v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(Map::is_empty);
        if !empty {
            o.insert(k.into(), v);
        }
    };
    let both: Vec<(String, String)> = env.iter().chain(&headers).cloned().collect();
    match cli {
        _ if kind == "sse" && matches!(cli, "codex" | "opencode" | "kiro" | "antigravity") => return Err("it has no SSE transport".into()),
        "codex" => {
            if !fixed() {
                return Err("it cannot read environment variables in the command, arguments or URL".into());
            }
            if stdio {
                put("command", json!(command));
                put("args", json!(args));
                let (mut plain, mut vars) = (Map::new(), Vec::new());
                for (k, v) in &env {
                    match whole(v) {
                        Some(n) if n == k => vars.push(json!(k)),
                        _ if refs(v).is_empty() => _ = plain.insert(k.clone(), json!(v)),
                        _ => return Err("it can pass on a variable only under its own name".into()),
                    }
                }
                put("env", Value::Object(plain));
                put("env_vars", Value::Array(vars));
            } else {
                put("url", json!(url));
                let (mut plain, mut from) = (Map::new(), Map::new());
                for (h, v) in &headers {
                    let bearer = v.strip_prefix("Bearer ").and_then(whole).filter(|_| h.eq_ignore_ascii_case("authorization"));
                    match (bearer, whole(v)) {
                        (Some(n), _) => put("bearer_token_env_var", json!(n)),
                        (_, Some(n)) => _ = from.insert(h.clone(), json!(n)),
                        _ if refs(v).is_empty() => _ = plain.insert(h.clone(), json!(v)),
                        _ => return Err("it reads a variable in a header only as the whole value or a Bearer token".into()),
                    }
                }
                put("http_headers", Value::Object(plain));
                put("env_http_headers", Value::Object(from));
            }
        }
        "opencode" => {
            if defaults(&both) {
                return Err("it has no default values for variables".into());
            }
            let swap = |s: &str| {
                let mut s = s.to_string();
                for (v, _) in refs(&s.clone()) {
                    s = s.replace(&format!("${{{v}}}"), &format!("{{env:{v}}}"));
                }
                Ok::<String, String>(s)
            };
            if stdio {
                put("type", json!("local"));
                put("command", Value::Array(start[..start.len() - 1].iter().map(|s| json!(swap(s).unwrap_or_default())).collect()));
                put("environment", object(&env, swap)?);
            } else {
                put("type", json!("remote"));
                put("url", json!(swap(&url)?));
                put("headers", object(&headers, swap)?);
            }
        }
        "kiro" | "copilot" | "gemini" | "qwen" | "antigravity" => {
            let reason = match cli {
                "antigravity" if !fixed() || any(&both) => Some("it cannot read environment variables"),
                "kiro" | "copilot" if !fixed() => Some("it cannot read environment variables in the command, arguments or URL"),
                "kiro" | "qwen" if defaults(&both) => Some("it has no default values for variables"),
                "copilot" if headers.iter().any(|(_, v)| refs(v).iter().any(|r| r.1)) => Some("it has no default values for variables in headers"),
                _ => None,
            };
            if let Some(why) = reason {
                return Err(why.into());
            }
            if cli == "copilot" {
                put("type", json!(if stdio { "local" } else { kind }));
            }
            if stdio {
                put("command", json!(command));
                put("args", json!(args));
                put("env", object(&env, same)?);
            } else {
                let at = match cli {
                    "gemini" | "qwen" if kind == "http" => "httpUrl",
                    "antigravity" => "serverUrl",
                    _ => "url",
                };
                put(at, json!(url));
                put("headers", object(&headers, same)?);
            }
            if cli == "copilot" {
                put("tools", json!(["*"]));
            }
        }
        _ => return Err("Nova does not know its config".into()),
    }
    Ok(Value::Object(o))
}

fn ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn end(b: &[u8], mut i: usize) -> usize {
    match b[i] {
        b'"' => {
            i += 1;
            while b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i + 1
        }
        b'{' | b'[' => {
            let mut depth = 0;
            loop {
                match b[i] {
                    b'"' => {
                        i = end(b, i);
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return i + 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        }
        _ => {
            while i < b.len() && !b",}] \t\r\n".contains(&b[i]) {
                i += 1;
            }
            i
        }
    }
}

struct Member {
    key: String,
    start: usize,
    value: usize,
    end: usize,
}

fn members(text: &str, open: usize) -> (Vec<Member>, usize) {
    let b = text.as_bytes();
    let (mut i, mut out) = (ws(b, open + 1), Vec::new());
    while b[i] != b'}' {
        let ke = end(b, i);
        let key = serde_json::from_str(&text[i..ke]).unwrap_or_default();
        let value = ws(b, ws(b, ke) + 1);
        let e = end(b, value);
        out.push(Member { key, start: i, value, end: e });
        i = ws(b, e);
        if b[i] == b',' {
            i = ws(b, i + 1);
        }
    }
    (out, i)
}

fn line_indent(text: &str, at: usize) -> (&str, bool) {
    let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let lead = &text[start..at];
    let indent = &lead[..lead.len() - lead.trim_start().len()];
    (indent, lead.trim().is_empty())
}

fn render(v: &Value, indent: &str, unit: &str, nl: &str) -> String {
    let pretty = serde_json::to_string_pretty(v).unwrap_or_default();
    let lines = pretty.lines().enumerate().map(|(n, l)| {
        let spaces = l.len() - l.trim_start_matches(' ').len();
        if n == 0 { l.to_string() } else { format!("{indent}{}{}", unit.repeat(spaces / 2), &l[spaces..]) }
    });
    lines.collect::<Vec<_>>().join(nl)
}

fn put(text: &str, open: usize, key: &str, v: &Value) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let unit = text.split('\n').skip(1).map(|l| &l[..l.len() - l.trim_start_matches([' ', '\t']).len()]).find(|w| !w.is_empty()).unwrap_or("  ");
    let (ms, close) = members(text, open);
    let base = line_indent(text, open).0;
    let name = serde_json::to_string(key).unwrap_or_default();
    match ms.last() {
        Some(last) => {
            let (indent, own_line) = line_indent(text, ms[0].start);
            let member = if own_line { format!(",{nl}{indent}{name}: {}", render(v, indent, unit, nl)) } else { format!(",{name}:{}", serde_json::to_string(v).unwrap_or_default()) };
            format!("{}{member}{}", &text[..last.end], &text[last.end..])
        }
        None => format!("{}{nl}{base}{unit}{name}: {}{nl}{base}{}", &text[..open + 1], render(v, &format!("{base}{unit}"), unit, nl), &text[close..]),
    }
}

fn cut(text: &str, open: usize, k: usize) -> String {
    let (ms, close) = members(text, open);
    match k {
        _ if ms.len() == 1 => format!("{}{}", &text[..open + 1], &text[close..]),
        _ if k == ms.len() - 1 => format!("{}{}", &text[..ms[k - 1].end], &text[ms[k].end..]),
        _ => format!("{}{}", &text[..ms[k].start], &text[ms[k + 1].start..]),
    }
}

fn json_open(text: &str, path: &[&str]) -> Result<Option<usize>, String> {
    let mut open = ws(text.as_bytes(), 0);
    for key in path {
        match members(text, open).0.into_iter().find(|m| m.key == *key) {
            Some(m) if text.as_bytes()[m.value] == b'{' => open = m.value,
            Some(_) => return Err(format!("its {key} is not an object")),
            None => return Ok(None),
        }
    }
    Ok(Some(open))
}

fn json_parse(text: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("it does not parse as JSON: {e}"))?;
    if v.is_object() { Ok(v) } else { Err("it does not hold a JSON object".into()) }
}

fn json_set(text: &str, path: &[&str], name: &str, v: Option<&Value>, drop: bool) -> Result<(String, bool), String> {
    let src = if text.trim().is_empty() { "{}" } else { text };
    json_parse(src)?;
    let Some(open) = json_open(src, path)? else {
        let Some(v) = v else { return Ok((text.to_string(), false)) };
        let mut open = ws(src.as_bytes(), 0);
        let mut nested = json!({ name: v });
        let mut at = 0;
        while let Some(o) = json_open(src, &path[..=at])? {
            (open, at) = (o, at + 1);
        }
        for k in path[at + 1..].iter().rev() {
            nested = json!({ *k: nested });
        }
        return Ok((put(src, open, path[at], &nested), true));
    };
    let at = members(src, open).0.iter().position(|m| m.key == name);
    match (v, at) {
        (Some(_), Some(_)) => Err(format!("it already has a server named {name}")),
        (Some(v), None) => Ok((put(src, open, name, v), false)),
        (None, None) => Ok((text.to_string(), false)),
        (None, Some(k)) => {
            let out = cut(src, open, k);
            let empty = json_open(&out, path)?.is_some_and(|o| members(&out, o).0.is_empty());
            if drop && empty && path.len() == 1 {
                let root = ws(out.as_bytes(), 0);
                if let Some(k) = members(&out, root).0.iter().position(|m| m.key == path[0]) {
                    return Ok((cut(&out, root, k), false));
                }
            }
            Ok((out, false))
        }
    }
}

fn toml_item(v: &Value) -> toml_edit::Item {
    use toml_edit::{Array, InlineTable, Item, Table, value};
    let text = |x: &Value| x.as_str().unwrap_or_default().to_string();
    let mut t = Table::new();
    for (k, x) in v.as_object().into_iter().flatten() {
        let item = match x {
            Value::Array(a) => value(a.iter().map(text).collect::<Array>()),
            Value::Object(m) => value(m.iter().map(|(k, x)| (k.as_str(), text(x))).collect::<InlineTable>()),
            x => value(text(x)),
        };
        t.insert(k, item);
    }
    Item::Table(t)
}

fn toml_set(text: &str, key: &str, name: &str, v: Option<&Value>) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| format!("it does not parse as TOML: {}", e.message()))?;
    match v {
        Some(v) => {
            let servers = doc.entry(key).or_insert_with(|| {
                let mut t = toml_edit::Table::new();
                t.set_implicit(true);
                toml_edit::Item::Table(t)
            });
            let t = servers.as_table_mut().ok_or(format!("its {key} is written in a form Nova does not edit"))?;
            if t.contains_key(name) {
                return Err(format!("it already has a server named {name}"));
            }
            t.insert(name, toml_item(v));
        }
        None => {
            if let Some(t) = doc.get_mut(key).and_then(toml_edit::Item::as_table_mut) {
                t.remove(name);
            }
        }
    }
    Ok(doc.to_string())
}

fn path_of(m: &Mcp, text: &str) -> Vec<&'static str> {
    let nested = m.cli == "opencode" && serde_json::from_str::<Value>(text).is_ok_and(|v| v["mcp"]["servers"].is_object());
    if nested { vec![m.key, "servers"] } else { vec![m.key] }
}

fn text_of(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("it could not be read: {e}")),
        text => Ok(text.unwrap_or_default()),
    }
}

fn read_entry(home: &Path, m: &Mcp, name: &str) -> Result<Option<Value>, String> {
    let text = text_of(&home.join(m.file))?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    if m.toml {
        let doc: toml::Table = text.parse().map_err(|e: toml::de::Error| format!("it does not parse as TOML: {}", e.message()))?;
        return Ok(doc.get(m.key).and_then(|t| t.get(name)).and_then(|v| serde_json::to_value(v).ok()));
    }
    let v = json_parse(&text)?;
    Ok(path_of(m, &text).iter().try_fold(&v, |at, k| at.get(k)).and_then(|t| t.get(name)).cloned())
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_file_name(format!("{}.nova.tmp", path.file_name().unwrap_or_default().to_string_lossy()));
    fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, path)).map_err(|e| format!("could not save it: {}", e.kind()))
}

fn edit(home: &Path, m: &Mcp, name: &str, v: Option<&Value>, drop: bool) -> Result<bool, String> {
    let path = home.join(m.file);
    let text = text_of(&path)?;
    let (mut out, made) = match m.toml {
        true => (toml_set(&text, m.key, name, v)?, false),
        false => json_set(&text, &path_of(m, &text), name, v, drop)?,
    };
    if text.trim().is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if out != text {
        write(&path, &out)?;
    }
    Ok(made)
}

fn load(r: &Roots) -> Value {
    let v = fs::read_to_string(&r.state).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    if v.is_object() { v } else { json!({}) }
}

fn save(r: &Roots, v: &Value) -> Result<(), String> {
    super::settings::save(&r.state, v)
}

fn claude_servers(r: &Roots) -> Map<String, Value> {
    let doc: Value = fs::read_to_string(&r.claude).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    doc["mcpServers"].as_object().cloned().unwrap_or_default()
}

fn mark(v: &Value) -> String {
    fn flat(v: &Value) -> String {
        match v {
            Value::Object(m) => {
                let mut rows: Vec<String> = m.iter().map(|(k, v)| format!("{k:?}:{}", flat(v))).collect();
                rows.sort();
                format!("{{{}}}", rows.join(","))
            }
            Value::Array(a) => format!("[{}]", a.iter().map(flat).collect::<Vec<_>>().join(",")),
            v => v.to_string(),
        }
    }
    format!("{:016x}", flat(v).bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)))
}

fn mcp_state(r: &Roots, state: &Value, cli: &str, name: &str, def: &Value) -> Option<St> {
    if MCP_BUILT_IN.contains(&cli) {
        return Some(St::Builtin);
    }
    let m = MCP.iter().find(|m| m.cli == cli)?;
    let wrote = &state["mcp"][cli][name]["wrote"];
    Some(match read_entry(&r.home, m, name) {
        Err(e) => St::Broken(e),
        Ok(Some(_)) if wrote.is_null() => St::Theirs,
        Ok(Some(cur)) if *wrote == mark(&cur) => St::Ours,
        Ok(Some(_)) => St::Edited,
        Ok(None) => convert(cli, def).map_or_else(St::Skip, |_| St::Missing),
    })
}

fn ordered(clis: &[String]) -> impl Iterator<Item = &'static str> + '_ {
    super::acp::PROVIDERS.iter().map(|p| p.id).filter(move |id| clis.iter().any(|c| c == id))
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn report(name: &str, done: &[&str], verb: &str, left: Vec<String>) -> Result<String, String> {
    let mut said = match done {
        [] => format!("{name} was not {verb} anywhere"),
        d => format!("{} {name} {} {}", if verb == "shared" { "Shared" } else { "Took back" }, if verb == "shared" { "with" } else { "from" }, list(d)),
    };
    if !left.is_empty() {
        said = format!("{said}. {}", left.join(". "));
    }
    if done.is_empty() && !left.is_empty() { Err(said) } else { Ok(said) }
}

pub fn push_mcp(r: &Roots, clis: &[String], name: &str) -> Result<String, String> {
    let _one = writing();
    let mut state = load(r);
    let def = claude_servers(r).get(name).cloned().ok_or(format!("{name} is not in your Claude user config"))?;
    let (mut done, mut left, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for cli in ordered(clis) {
        let Some(m) = MCP.iter().find(|m| m.cli == cli) else { continue };
        match mcp_state(r, &state, cli, name, &def) {
            Some(St::Missing) => {
                let v = convert(cli, &def).map_err(|e| e.to_string())?;
                match edit(&r.home, m, name, Some(&v), false) {
                    Ok(made) => {
                        state["mcp"][cli][name] = json!({"wrote": mark(&v), "made": made});
                        done.push(self::name(cli));
                    }
                    Err(e) => left.push(format!("{}: {e}", self::name(cli))),
                }
            }
            Some(St::Edited) => left.push(format!("{} kept its own edit", self::name(cli))),
            Some(St::Skip(_) | St::Broken(_)) => skipped.push(self::name(cli)),
            _ => {}
        }
    }
    if !skipped.is_empty() {
        left.push(format!("{} skipped, the chip's tip says why", list(&skipped)));
    }
    if !done.is_empty() {
        save(r, &state)?;
    }
    report(name, &done, "shared", left)
}

pub fn take_back_mcp(r: &Roots, name: &str) -> Result<String, String> {
    let _one = writing();
    let mut state = load(r);
    let (mut done, mut left) = (Vec::new(), Vec::new());
    for m in &MCP {
        let Some(rec) = state["mcp"][m.cli].get(name).cloned() else { continue };
        match read_entry(&r.home, m, name) {
            Err(e) => left.push(format!("{}: {e}", self::name(m.cli))),
            Ok(Some(cur)) if rec["wrote"] != mark(&cur) => left.push(format!("{} kept its own edit", self::name(m.cli))),
            Ok(found) => {
                if found.is_some() {
                    if let Err(e) = edit(&r.home, m, name, None, rec["made"] == true) {
                        left.push(format!("{}: {e}", self::name(m.cli)));
                        continue;
                    }
                    done.push(self::name(m.cli));
                }
                if let Some(t) = state["mcp"][m.cli].as_object_mut() {
                    t.remove(name);
                }
            }
        }
    }
    save(r, &state)?;
    report(name, &done, "taken back", left)
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let rel = p.strip_prefix(base).map_or(String::new(), |r| r.to_string_lossy().replace('\\', "/"));
        if p.is_dir() {
            walk(&p, base, out);
        } else {
            out.push((rel, fs::read(&p).unwrap_or_default()));
        }
    }
}

pub fn hash(dir: &Path) -> String {
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in files.iter().flat_map(|(rel, data)| rel.bytes().chain([0]).chain(data.iter().copied()).chain([0])) {
        h = (h ^ byte as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() { copy(&src, &dst)? } else { fs::copy(&src, &dst).map(drop)? }
    }
    Ok(())
}

fn skill_state(r: &Roots, state: &Value, cli: &str, name: &str, source: &str) -> Option<St> {
    if SKILLS_BUILT_IN.contains(&cli) {
        return Some(St::Builtin);
    }
    let dir = SKILLS.iter().find(|s| s.0 == cli)?.1;
    let target = r.home.join(dir).join(name);
    if !target.exists() {
        return Some(St::Missing);
    }
    let now = hash(&target);
    Some(match state["skills"][dir][name].as_str() {
        Some(h) if h == now => St::Ours,
        Some(_) => St::Edited,
        None if now == source => St::Theirs,
        None => St::Clash,
    })
}

pub fn push_skill(r: &Roots, clis: &[String], name: &str, replace: bool, trash: impl Fn(&Path) -> bool) -> Result<String, String> {
    let _one = writing();
    let from = r.skills.join(name);
    if !from.join("SKILL.md").is_file() {
        return Err(format!("{name} has no SKILL.md"));
    }
    let (mut state, source) = (load(r), hash(&from));
    let (mut done, mut left) = (Vec::new(), Vec::new());
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for cli in ordered(clis) {
        let Some(&(_, dir)) = SKILLS.iter().find(|s| s.0 == cli) else { continue };
        match groups.iter_mut().find(|g| g.0 == dir) {
            Some(g) => g.1.push(self::name(cli)),
            None => groups.push((dir, vec![self::name(cli)])),
        }
    }
    for (dir, names) in groups {
        let target = r.home.join(dir).join(name);
        let st = SKILLS.iter().find(|s| s.1 == dir).and_then(|s| skill_state(r, &state, s.0, name, &source));
        match st {
            Some(St::Missing) => {}
            Some(St::Clash) if replace => {
                if !trash(&target) {
                    left.push(format!("Could not move the old {name} in ~/{dir} to the Recycle Bin"));
                    continue;
                }
            }
            Some(St::Clash) => {
                left.push(format!("Kept the other {name} in ~/{dir}"));
                continue;
            }
            Some(St::Edited) => {
                left.push(format!("Kept the edited {name} in ~/{dir}"));
                continue;
            }
            _ => continue,
        }
        let tmp = target.with_file_name(format!("{name}.nova.tmp"));
        _ = fs::remove_dir_all(&tmp);
        match copy(&from, &tmp).and_then(|_| fs::rename(&tmp, &target)) {
            Ok(()) => {
                state["skills"][dir][name] = json!(source);
                done.extend(names);
            }
            Err(e) => {
                _ = fs::remove_dir_all(&tmp);
                left.push(format!("Could not copy it to ~/{dir}: {}", e.kind()));
            }
        }
    }
    if !done.is_empty() {
        save(r, &state)?;
    }
    report(name, &done, "shared", left)
}

pub fn take_back_skill(r: &Roots, name: &str, trash: impl Fn(&Path) -> bool) -> Result<String, String> {
    let _one = writing();
    let mut state = load(r);
    let (mut done, mut left) = (Vec::new(), Vec::new());
    let dirs: Vec<&str> = SKILLS.iter().map(|s| s.1).fold(Vec::new(), |mut v, d| {
        if !v.contains(&d) {
            v.push(d);
        }
        v
    });
    for dir in dirs {
        let Some(h) = state["skills"][dir][name].as_str().map(String::from) else { continue };
        let target = r.home.join(dir).join(name);
        if target.exists() && hash(&target) != h {
            left.push(format!("Kept the edited {name} in ~/{dir}"));
            continue;
        }
        if target.exists() && !trash(&target) {
            left.push(format!("Could not move {name} in ~/{dir} to the Recycle Bin"));
            continue;
        }
        if let Some(t) = state["skills"][dir].as_object_mut() {
            t.remove(name);
        }
        done.push(format!("~/{dir}"));
    }
    save(r, &state)?;
    let done: Vec<&str> = done.iter().map(String::as_str).collect();
    report(name, &done, "taken back", left)
}

pub fn survey(r: &Roots, clis: &[String]) -> Survey {
    let state = load(r);
    let servers = claude_servers(r);
    let mcp = servers.iter().map(|(n, def)| (n.clone(), ordered(clis).filter_map(|cli| Some((cli, mcp_state(r, &state, cli, n, def)?))).collect())).collect();
    let skills = fs::read_dir(&r.skills).into_iter().flatten().flatten().filter(|e| e.path().join("SKILL.md").is_file()).map(|e| {
        let (n, source) = (e.file_name().to_string_lossy().into_owned(), hash(&e.path()));
        let states = ordered(clis).filter_map(|cli| Some((cli, skill_state(r, &state, cli, &n, &source)?))).collect();
        (n, states)
    });
    Survey { mcp, skills: skills.collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(tag: &str) -> Roots {
        let base = std::env::temp_dir().join(format!("nova-share-{tag}-{}", std::process::id()));
        _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        fs::create_dir_all(&home).unwrap();
        Roots { state: base.join("nova").join("shared.json"), claude: home.join(".claude.json"), skills: home.join(".claude").join("skills"), home }
    }

    fn mcp_states(r: &Roots, clis: &[String], name: &str) -> States {
        let (state, def) = (load(r), claude_servers(r).get(name).cloned().unwrap_or_default());
        ordered(clis).filter_map(|cli| Some((cli, mcp_state(r, &state, cli, name, &def)?))).collect()
    }

    fn skill_states(r: &Roots, clis: &[String], name: &str) -> States {
        let (state, source) = (load(r), hash(&r.skills.join(name)));
        ordered(clis).filter_map(|cli| Some((cli, skill_state(r, &state, cli, name, &source)?))).collect()
    }

    fn clis(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    const CLAUDE: &str = r#"{"mcpServers": {
        "files": {"type": "stdio", "command": "npx", "args": ["-y", "fs-server"], "env": {"API_KEY": "${API_KEY}", "MODE": "fast"}},
        "linear": {"type": "http", "url": "https://mcp.linear.app/mcp", "headers": {"Authorization": "Bearer ${LINEAR_TOKEN}"}},
        "old": {"type": "sse", "url": "https://old.example.com/sse"},
        "renamed": {"command": "srv", "env": {"TOKEN": "${OTHER}"}},
        "fallback": {"command": "srv", "env": {"TOKEN": "${T:-none}"}}
    }}"#;

    #[test]
    fn each_cli_gets_its_own_spelling_and_a_reference_stays_a_reference() {
        let d: Value = serde_json::from_str::<Value>(CLAUDE).unwrap()["mcpServers"].clone();
        let codex = convert("codex", &d["files"]).unwrap();
        assert_eq!(codex, json!({"command": "npx", "args": ["-y", "fs-server"], "env": {"MODE": "fast"}, "env_vars": ["API_KEY"]}));
        assert_eq!(convert("codex", &d["linear"]).unwrap(), json!({"url": "https://mcp.linear.app/mcp", "bearer_token_env_var": "LINEAR_TOKEN"}));
        assert!(convert("codex", &d["old"]).is_err() && convert("codex", &d["renamed"]).is_err());
        assert_eq!(convert("opencode", &d["files"]).unwrap(), json!({"type": "local", "command": ["npx", "-y", "fs-server"], "environment": {"API_KEY": "{env:API_KEY}", "MODE": "fast"}}));
        assert_eq!(convert("gemini", &d["linear"]).unwrap()["httpUrl"], "https://mcp.linear.app/mcp");
        assert_eq!(convert("gemini", &d["old"]).unwrap()["url"], "https://old.example.com/sse");
        assert_eq!(convert("copilot", &d["files"]).unwrap()["tools"], json!(["*"]));
        assert_eq!(convert("kiro", &d["linear"]).unwrap()["headers"]["Authorization"], "Bearer ${LINEAR_TOKEN}");
        assert_eq!(convert("antigravity", &d["files"]), Err("it cannot read environment variables".into()));
        assert_eq!(convert("antigravity", &d["old"]), Err("it has no SSE transport".into()));
        assert!(convert("qwen", &d["fallback"]).is_err() && convert("gemini", &d["fallback"]).is_ok());
        let lit = json!({"type": "http", "url": "https://x.example.com", "headers": {"X-Key": "literal-value"}});
        assert_eq!(convert("antigravity", &lit).unwrap()["headers"]["X-Key"], "literal-value", "a literal is copied as written");
    }

    fn round_trip(tag: &str, cli: &str, file: &str, before: &str) {
        let r = roots(tag);
        fs::write(&r.claude, CLAUDE).unwrap();
        let path = r.home.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, before).unwrap();
        let on = clis(&[cli]);
        assert_eq!(mcp_states(&r, &on, "files")[0].1, St::Missing);
        push_mcp(&r, &on, "files").unwrap();
        assert_ne!(fs::read_to_string(&path).unwrap(), before, "{cli}: written");
        assert_eq!(mcp_states(&r, &on, "files")[0].1, St::Ours, "{cli}: re-read as Nova's");
        assert!(!fs::read_to_string(&r.state).unwrap().contains("fs-server"), "the record holds a fingerprint, not the server");
        let m = MCP.iter().find(|m| m.cli == cli).unwrap();
        assert_eq!(read_entry(&r.home, m, "files").unwrap(), Some(convert(cli, &serde_json::from_str::<Value>(CLAUDE).unwrap()["mcpServers"]["files"]).unwrap()));
        take_back_mcp(&r, "files").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), before, "{cli}: byte for byte as before");
        assert!(!path.with_file_name(format!("{}.nova.tmp", path.file_name().unwrap().to_string_lossy())).exists());
    }

    #[test]
    fn push_and_take_back_leave_each_format_byte_for_byte() {
        let toml = "# my codex config\nmodel = \"gpt\"\n\n[mcp_servers.serena]\ncommand = \"serena\" # keep\nargs = [\"start\"]\n\n[tui]\ntheme = \"dark\"\n";
        round_trip("codex", "codex", ".codex/config.toml", toml);
        round_trip("codex-none", "codex", ".codex/config.toml", "model = \"gpt\"\n");
        round_trip("gemini", "gemini", ".gemini/settings.json", "{\n  \"security\": {\"auth\": 1},\n  \"mcpServers\": {\n    \"a\": {\"command\": \"x\"}\n  }\n}\n");
        round_trip("gemini-new", "gemini", ".gemini/settings.json", "{\r\n    \"ui\": {\r\n        \"theme\": \"x\"\r\n    }\r\n}\r\n");
        round_trip("kiro-empty", "kiro", ".kiro/settings/mcp.json", "{\"mcpServers\": {}}");
        round_trip("copilot", "copilot", ".copilot/mcp-config.json", "{\"mcpServers\":{\"m\":{\"type\":\"http\",\"url\":\"u\",\"tools\":[\"*\"]}}}");
        round_trip("opencode", "opencode", ".config/opencode/opencode.json", "{\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"mcp\": {\n    \"motion\": {\"type\": \"remote\", \"url\": \"u\", \"enabled\": true}\n  }\n}\n");
        round_trip("opencode-v2", "opencode", ".config/opencode/opencode.json", "{\n  \"mcp\": {\n    \"servers\": {\n      \"m\": {\"type\": \"remote\", \"url\": \"u\"}\n    }\n  }\n}\n");
    }

    #[test]
    fn a_server_inserted_in_the_middle_and_a_new_container_are_written_in_place() {
        let (out, made) = json_set("{\n  \"a\": 1\n}", &["mcpServers"], "s", Some(&json!({"command": "x"})), false).unwrap();
        assert!(made && serde_json::from_str::<Value>(&out).unwrap()["mcpServers"]["s"]["command"] == "x");
        assert_eq!(out, "{\n  \"a\": 1,\n  \"mcpServers\": {\n    \"s\": {\n      \"command\": \"x\"\n    }\n  }\n}");
        assert_eq!(json_set(&out, &["mcpServers"], "s", None, true).unwrap().0, "{\n  \"a\": 1\n}", "a container Nova made goes with its last server");
        let two = "{\"mcpServers\": {\"s\": {}, \"t\": 2}}";
        assert_eq!(json_set(two, &["mcpServers"], "s", None, false).unwrap().0, "{\"mcpServers\": {\"t\": 2}}");
    }

    #[test]
    fn a_file_that_does_not_parse_is_not_written_and_a_hand_edit_is_kept() {
        let r = roots("broken");
        fs::write(&r.claude, CLAUDE).unwrap();
        let path = r.home.join(".gemini/settings.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ \"a\": 1, }").unwrap();
        let on = clis(&["gemini", "codex", "antigravity", "grok"]);
        let states = mcp_states(&r, &on, "files");
        assert!(matches!(&states.iter().find(|s| s.0 == "gemini").unwrap().1, St::Broken(why) if why.contains("does not parse")), "{states:?}");
        assert_eq!(states.iter().find(|s| s.0 == "antigravity").unwrap().1, St::Skip("it cannot read environment variables".into()));
        assert_eq!(states.iter().find(|s| s.0 == "grok").unwrap().1, St::Builtin);
        let said = push_mcp(&r, &on, "files").unwrap();
        assert!(said.contains("Shared files with Codex") && said.contains("Gemini and Antigravity skipped"), "{said}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ \"a\": 1, }", "a broken file is never written");
        let codex = r.home.join(".codex/config.toml");
        let edited = fs::read_to_string(&codex).unwrap().replace("\"fs-server\"", "\"fs-server\", \"--ro\"");
        fs::write(&codex, &edited).unwrap();
        assert_eq!(mcp_states(&r, &on, "files")[0].1, St::Edited);
        assert!(take_back_mcp(&r, "files").is_err());
        assert_eq!(fs::read_to_string(&codex).unwrap(), edited, "a hand edit is reported, not replaced");
    }

    #[test]
    fn a_new_provider_gets_nothing_until_shared_and_theirs_is_never_touched() {
        let r = roots("theirs");
        fs::write(&r.claude, CLAUDE).unwrap();
        let kiro = r.home.join(".kiro/settings/mcp.json");
        fs::create_dir_all(kiro.parent().unwrap()).unwrap();
        fs::write(&kiro, "{\"mcpServers\": {\"files\": {\"command\": \"mine\"}}}").unwrap();
        push_mcp(&r, &clis(&["codex"]), "files").unwrap();
        let both = clis(&["codex", "copilot", "kiro"]);
        assert_eq!(mcp_states(&r, &both, "files").into_iter().map(|s| s.1).collect::<Vec<_>>(), [St::Ours, St::Theirs, St::Missing]);
        assert!(!r.home.join(".copilot").exists(), "turning a provider on pushes nothing by itself");
        take_back_mcp(&r, "files").unwrap();
        assert_eq!(fs::read_to_string(&kiro).unwrap(), "{\"mcpServers\": {\"files\": {\"command\": \"mine\"}}}");
    }

    #[test]
    fn a_skill_folder_is_copied_once_per_folder_and_a_different_one_waits_for_a_choice() {
        let r = roots("skills");
        let src = r.skills.join("review");
        fs::create_dir_all(src.join("refs")).unwrap();
        fs::write(src.join("SKILL.md"), "---\nname: review\n---\n").unwrap();
        fs::write(src.join("refs").join("a.md"), "a").unwrap();
        let theirs = r.home.join(".gemini/config/skills/review");
        fs::create_dir_all(&theirs).unwrap();
        fs::write(theirs.join("SKILL.md"), "mine").unwrap();
        let on = clis(&["codex", "opencode", "gemini", "antigravity"]);
        let gone = std::cell::RefCell::new(Vec::new());
        let trash = |p: &Path| {
            gone.borrow_mut().push(p.to_path_buf());
            fs::remove_dir_all(p).is_ok()
        };
        let said = push_skill(&r, &on, "review", false, trash).unwrap();
        assert!(said.contains("Codex and Gemini") && said.contains("Kept the other review in ~/.gemini/config/skills"), "{said}");
        assert_eq!(fs::read_to_string(theirs.join("SKILL.md")).unwrap(), "mine", "not overwritten without a choice");
        assert_eq!(skill_states(&r, &on, "review").into_iter().map(|s| s.1).collect::<Vec<_>>(), [St::Ours, St::Builtin, St::Ours, St::Clash]);
        assert_eq!(fs::read_to_string(r.home.join(".agents/skills/review/refs/a.md")).unwrap(), "a");
        push_skill(&r, &on, "review", true, trash).unwrap();
        assert_eq!(gone.borrow().len(), 1);
        assert_eq!(skill_states(&r, &on, "review")[3].1, St::Ours);
        fs::write(r.home.join(".agents/skills/review/SKILL.md"), "changed").unwrap();
        let said = take_back_skill(&r, "review", trash).unwrap();
        assert!(said.contains("Kept the edited review") && r.home.join(".agents/skills/review").exists() && !r.home.join(".gemini/config/skills/review").exists(), "{said}");
    }
}
