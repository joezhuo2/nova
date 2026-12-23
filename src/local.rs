use crate::make::{self, Media};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Error, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, RwLock};
use std::time::Duration;

pub const ID: &str = "local";
pub const OLLAMA: &str = "Ollama";
const OLLAMA_URL: &str = "http://127.0.0.1:11434";
const PRESETS: [(u16, &str); 6] = [(11434, OLLAMA), (1234, "LM Studio"), (9931, "llama.cpp"), (8000, "vLLM"), (4000, "LiteLLM"), (8188, "ComfyUI")];
const KEY: &str = "nova/server/";
const WINDOW: u64 = 64_000;
const LEAST: u64 = 16_000;
const WAIT: &str = "1800000";

#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Up(Vec<(String, Option<u64>)>),
    Down(String),
}

static SERVERS: RwLock<Vec<Server>> = RwLock::new(Vec::new());
static FOUND: Mutex<Option<HashMap<String, Found>>> = Mutex::new(None);
static MEDIA: Mutex<Vec<(String, Media)>> = Mutex::new(Vec::new());
static CHATS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);
static FRESH: AtomicBool = AtomicBool::new(false);

pub fn split(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("local:")?.split_once('/')
}

pub fn is(id: &str) -> bool {
    split(id).is_some()
}

pub fn claude(model: &str) -> bool {
    !is(model) && crate::agents::acp::provider(model).is_none()
}

pub fn id(server: &str, model: &str) -> String {
    format!("{ID}:{server}/{model}")
}

pub fn label(id: &str) -> Option<String> {
    split(id).map(|(server, model)| format!("{model} ({server})"))
}

pub fn all(added: &[Server]) -> Vec<Server> {
    let own = !added.iter().any(|s| s.name.eq_ignore_ascii_case(OLLAMA));
    own.then(|| Server { name: OLLAMA.into(), url: OLLAMA_URL.into() }).into_iter().chain(added.iter().cloned()).collect()
}

pub fn set_servers(added: &[Server]) {
    *SERVERS.write().unwrap() = all(added);
}

fn host(url: &str) -> Option<(&str, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let place = rest.split('/').next()?;
    let port = if scheme == "https" { 443 } else { 80 };
    match place.strip_prefix('[').and_then(|v6| v6.split_once(']')) {
        Some((v6, "")) => Some((v6, port)),
        Some((v6, p)) => Some((v6, p.strip_prefix(':')?.parse().ok()?)),
        None => match place.split_once(':') {
            Some((h, p)) => Some((h, p.parse().ok()?)),
            None => Some((place, port)),
        },
    }
    .filter(|h| !h.0.is_empty() && h.1 > 0)
}

fn address(text: &str) -> Option<String> {
    let text = if text.contains("://") { text.to_string() } else { format!("http://{text}") };
    let (scheme, rest) = text.split_once("://")?;
    let scheme = scheme.to_lowercase();
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '~' | ':' | '/' | '[' | ']');
    let rest = rest.trim_end_matches('/');
    let url = format!("{scheme}://{}", rest.strip_suffix("/v1").unwrap_or(rest).trim_end_matches('/'));
    (matches!(scheme.as_str(), "http" | "https") && rest.chars().all(plain) && host(&url).is_some()).then_some(url)
}

pub fn typed(text: &str) -> Result<Server, String> {
    let (name, at) = text.trim().rsplit_once(char::is_whitespace).unwrap_or(("", text.trim()));
    let url = address(at).ok_or("Type an http or https address, like http://localhost:1234, with a name before it if you like")?;
    let (place, port) = host(&url).unwrap_or_default();
    let known = PRESETS.iter().find(|p| p.0 == port).map_or_else(|| format!("{place} {port}"), |p| p.1.to_string());
    let name: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')).take(40).collect();
    Ok(Server { name: Some(name.trim()).filter(|n| !n.is_empty()).map_or(known, String::from), url })
}

fn models(text: &str) -> Option<Vec<(String, Option<u64>)>> {
    let v: Value = serde_json::from_str(text).ok()?;
    let embeds = |m: &Value, id: &str| {
        let family = m["details"]["family"].as_str().unwrap_or_default();
        family.contains("bert") || id.contains("embed") || matches!(m["type"].as_str(), Some("embedding" | "embeddings"))
    };
    let window = |m: &Value| [&m["max_model_len"], &m["loaded_context_length"], &m["context_length"], &m["meta"]["n_ctx"]].into_iter().find_map(Value::as_u64);
    let list = v["models"].as_array().or(v["data"].as_array())?;
    Some(list.iter().filter_map(|m| m["model"].as_str().or(m["id"].as_str()).or(m["name"].as_str()).filter(|id| !id.is_empty() && !id.chars().any(char::is_control) && !embeds(m, id)).map(|id| (id.to_string(), window(m)))).collect())
}

pub fn curl() -> Command {
    let exe = if cfg!(windows) { std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("curl.exe")).unwrap_or("curl".into()) } else { "curl".into() };
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    cmd
}

fn get(url: &str, key: Option<&str>) -> Result<String, String> {
    let mut cmd = curl();
    cmd.args(["-sS", "--connect-timeout", "2", "--max-time", "4", "--max-filesize", "4000000", "--proto", "=http,https", "--noproxy", "*", "-w", "\n%{http_code}", "-H", "@-", url]);
    let silent = || "Not running".to_string();
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| silent())?;
    if let Some(mut stdin) = child.stdin.take() {
        _ = stdin.write_all(key.map_or(String::new(), |k| format!("Authorization: Bearer {k}\n")).as_bytes());
    }
    let out = child.wait_with_output().map_err(|_| silent())?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    match said.rsplit_once('\n') {
        Some((body, "200")) if out.status.success() => Ok(body.into()),
        Some((_, "401" | "403")) => Err("Needs a key".into()),
        Some((_, code)) if out.status.success() => Err(format!("Answered {code}")),
        _ => Err(silent()),
    }
}

pub fn media() -> Vec<(String, Media)> {
    MEDIA.lock().unwrap().clone()
}

pub fn server(name: &str) -> Option<Server> {
    SERVERS.read().unwrap().iter().find(|s| s.name == name).cloned()
}

fn sorted(found: Found) -> (Found, Vec<Media>) {
    let Found::Up(list) = found else { return (found, Vec::new()) };
    let (draw, chat): (Vec<_>, Vec<_>) = list.into_iter().partition(|m| make::draws(&m.0));
    (Found::Up(chat), draw.into_iter().map(|m| Media { name: m.0, video: false }).collect())
}

fn survey(s: &Server, key: Option<&str>) -> (Found, Vec<Media>) {
    let ollama = s.name.eq_ignore_ascii_case(OLLAMA) || host(&s.url).is_some_and(|h| h.1 == 11434);
    match look(s, key) {
        Found::Down(why) if why != "Not running" && !ollama => match make::comfy(&s.url, &|u| get(u, key)) {
            Some(all) => (Found::Up(Vec::new()), all),
            None => (Found::Down(why), Vec::new()),
        },
        found if ollama => (found, Vec::new()),
        found => sorted(found),
    }
}

fn look(s: &Server, key: Option<&str>) -> Found {
    let ollama = s.name.eq_ignore_ascii_case(OLLAMA) || host(&s.url).is_some_and(|h| h.1 == 11434);
    let read = |path: &str| get(&format!("{}{path}", s.url), key).and_then(|t| models(&t).ok_or_else(|| "Gives no model list".to_string()));
    let mut found = match read(if ollama { "/api/tags" } else { "/v1/models" }) {
        Ok(list) => list,
        Err(why) => return Found::Down(why),
    };
    if ollama {
        for (id, window) in read("/api/ps").unwrap_or_default() {
            found.iter_mut().filter(|m| m.0 == id).for_each(|m| m.1 = window);
        }
    }
    Found::Up(found)
}

pub fn refresh() {
    if cfg!(test) || crate::config::DEMO.load(Relaxed) {
        return;
    }
    if BUSY.swap(true, Relaxed) {
        return AGAIN.store(true, Relaxed);
    }
    std::thread::spawn(|| {
        loop {
            AGAIN.store(false, Relaxed);
            let servers = SERVERS.read().unwrap().clone();
            let found = std::thread::scope(|t| {
                let jobs: Vec<_> = servers.iter().map(|s| t.spawn(|| (s.name.clone(), survey(s, key(&s.name).as_deref())))).collect();
                jobs.into_iter().filter_map(|j| j.join().ok()).collect::<Vec<_>>()
            });
            let (found, media): (HashMap<_, _>, Vec<_>) = found.into_iter().map(|(n, (f, m))| ((n.clone(), f), (n, m))).unzip();
            *MEDIA.lock().unwrap() = media.into_iter().flat_map(|(n, all)| all.into_iter().map(move |m| (n.clone(), m))).collect();
            *FOUND.lock().unwrap() = Some(found);
            FRESH.store(true, Relaxed);
            if !AGAIN.load(Relaxed) {
                return BUSY.store(false, Relaxed);
            }
        }
    });
}

pub fn fresh() -> bool {
    FRESH.swap(false, Relaxed)
}

pub fn found(server: &str) -> Option<Found> {
    FOUND.lock().unwrap().as_ref()?.get(server).cloned()
}

pub fn listed() -> Vec<String> {
    let names: Vec<String> = SERVERS.read().unwrap().iter().map(|s| s.name.clone()).collect();
    names.iter().filter_map(|n| Some((n, found(n)?))).flat_map(|(n, f)| if let Found::Up(list) = f { list.iter().map(|m| id(n, &m.0)).collect() } else { Vec::new() }).collect()
}

pub fn up(server: &str) -> bool {
    matches!(found(server), Some(Found::Up(_)))
}

pub fn told(id: &str) -> Option<u64> {
    let (server, model) = split(id)?;
    match found(server)? {
        Found::Up(list) => list.into_iter().find(|m| m.0 == model)?.1,
        Found::Down(_) => None,
    }
}

pub fn window(id: &str) -> u64 {
    told(id).unwrap_or(WINDOW)
}

pub fn too_small(id: &str) -> Option<String> {
    let (server, model) = split(id)?;
    let n = told(id).filter(|n| *n < LEAST)?;
    let fix = if server.eq_ignore_ascii_case(OLLAMA) { "set the context length to 64K or more in Ollama's settings, or OLLAMA_CONTEXT_LENGTH=64000, and restart it" } else { "load it with 64K or more" };
    Some(format!("{server} runs {model} with a context of {} tokens, too small for Claude Code: {fix}", crate::ui::inspect::compact(n)))
}

pub fn key(server: &str) -> Option<String> {
    crate::accounts::stored(&format!("{KEY}{server}"), server)
}

pub fn ask_key(server: &str) -> Result<Option<String>, String> {
    crate::accounts::ask_for(&format!("{KEY}{server}"), server)
}

pub fn forget_key(server: &str) {
    crate::accounts::forget(&format!("{KEY}{server}"), server);
}

fn elsewhere(name: &str) -> bool {
    let name = name.to_uppercase();
    let starts = ["ANTHROPIC_", "CLAUDE_CODE_OAUTH_", "CLAUDE_CODE_SKIP_", "CLAUDE_CODE_USE_"].iter().any(|p| name.starts_with(p));
    (starts && name != "CLAUDE_CODE_USE_POWERSHELL_TOOL") || matches!(name.as_str(), "AWS_BEARER_TOKEN_BEDROCK" | "CLAUDE_CODE_ARTIFACT" | "CLAUDE_CODE_SUBAGENT_MODEL" | "CLAUDE_CODE_WEB_SEARCH_MODEL")
}

fn env(url: &str, model: &str, key: Option<&str>, window: u64, launch: &[(String, String)], no_proxy: Option<String>) -> Vec<(String, String)> {
    let bypass = [no_proxy.unwrap_or_default(), host(url).map_or(String::new(), |h| h.0.to_string())].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(",");
    let (window, answer) = (window.to_string(), (window / 4).clamp(4_000, 32_000).to_string());
    let ours = [
        ("ANTHROPIC_BASE_URL", url),
        ("ANTHROPIC_AUTH_TOKEN", key.unwrap_or(ID)),
        ("ANTHROPIC_DEFAULT_OPUS_MODEL", model),
        ("ANTHROPIC_DEFAULT_SONNET_MODEL", model),
        ("ANTHROPIC_DEFAULT_HAIKU_MODEL", model),
        ("ANTHROPIC_DEFAULT_FABLE_MODEL", model),
        ("ANTHROPIC_SMALL_FAST_MODEL", model),
        ("CLAUDE_CODE_SUBAGENT_MODEL", model),
        ("CLAUDE_CODE_SUBAGENT_MODEL_FORCE", "1"),
        ("CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST", "1"),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
        ("CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS", "1"),
        ("CLAUDE_CODE_ATTRIBUTION_HEADER", "0"),
        ("CLAUDE_CODE_MAX_CONTEXT_TOKENS", &window),
        ("CLAUDE_CODE_MAX_OUTPUT_TOKENS", &answer),
        ("CLAUDE_CODE_MAX_RETRIES", "2"),
        ("API_TIMEOUT_MS", WAIT),
        ("API_FORCE_IDLE_TIMEOUT", "0"),
        ("CLAUDE_STREAM_IDLE_TIMEOUT_MS", WAIT),
        ("NO_PROXY", &bypass),
        ("no_proxy", &bypass),
    ];
    launch.iter().filter(|(k, _)| !elsewhere(k)).cloned().chain(ours.map(|(k, v)| (k.to_string(), v.to_string()))).collect()
}

fn reach(url: &str) -> bool {
    let mut places: Vec<_> = host(url).and_then(|h| h.to_socket_addrs().ok()).into_iter().flatten().collect();
    places.sort_by_key(|a| a.is_ipv6());
    places.iter().take(2).any(|a| TcpStream::connect_timeout(a, Duration::from_millis(400)).is_ok())
}

pub fn ready(id: &str, folder: &Path, launch: &[(String, String)]) -> Option<Result<(String, Vec<(String, String)>), Error>> {
    let (server, model) = split(id)?;
    let no = |why: String| Some(Err(Error::other(why)));
    if let Some(far) = crate::remote::name(folder) {
        return no(format!("{model} runs on {server}, which a chat on {far} cannot reach: pick a folder on this computer"));
    }
    let Some(s) = SERVERS.read().unwrap().iter().find(|s| s.name == server).cloned() else {
        return no(format!("{server} is no longer a server in Settings > Providers: add it again or pick another model"));
    };
    if !reach(&s.url) {
        return no(format!("{server} is not running at {}: start it, then send again", s.url));
    }
    if let Some(Found::Up(list)) = found(server).filter(|f| matches!(f, Found::Up(l) if !l.iter().any(|m| m.0 == model))) {
        let get = if server.eq_ignore_ascii_case(OLLAMA) { format!("get it with ollama pull {model}") } else { "load it there".into() };
        return no(format!("{server} has no model {model} ({} others): {get}, or pick another model", list.len()));
    }
    if let Some(why) = too_small(id) {
        return no(why);
    }
    let proxy = launch.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case("NO_PROXY")).map(|p| p.1.clone()).or_else(|| std::env::var("NO_PROXY").ok());
    Some(Ok((model.to_string(), env(&s.url, model, key(server).as_deref(), window(id), launch, proxy))))
}

pub fn args(args: &mut Vec<String>) {
    for flag in ["--autocompact", "--max-budget-usd"] {
        while let Some(i) = args.iter().position(|a| a == flag) {
            args.drain(i..(i + 2).min(args.len()));
        }
    }
    let at = args.iter().position(|a| a == "--settings").filter(|i| i + 1 < args.len());
    let mut own: Value = at.and_then(|i| serde_json::from_str(&args[i + 1]).ok()).filter(Value::is_object).unwrap_or_else(|| serde_json::json!({}));
    own["skipWebFetchPreflight"] = true.into();
    match at {
        Some(i) => args[i + 1] = own.to_string(),
        None => args.extend(["--settings".into(), own.to_string()]),
    }
}

pub fn clear(cmd: &mut Command, set: &[(String, String)]) {
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| elsewhere(n) && !set.iter().any(|(k, _)| k.eq_ignore_ascii_case(n))) {
            cmd.env_remove(name);
        }
    }
}

fn file() -> Option<PathBuf> {
    crate::config::dir().filter(|_| !cfg!(test) && !crate::config::DEMO.load(Relaxed)).map(|d| d.join("local-chats.json"))
}

fn with_chats<T>(act: impl FnOnce(&mut HashMap<String, String>) -> T) -> T {
    let load = || file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    act(CHATS.lock().unwrap().get_or_insert_with(load))
}

pub fn chat(id: &str) -> Option<String> {
    with_chats(|c| c.get(id).cloned())
}

pub fn chose(chat: &str, model: &str) {
    let text = with_chats(|c| (c.insert(chat.into(), model.into()).as_deref() != Some(model)).then(|| serde_json::to_string(c).unwrap_or_default()));
    if let Some((f, text)) = file().zip(text) {
        _ = f.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(f, text);
    }
}

#[cfg(test)]
pub fn pretend(server: &str, url: &str, found: Found) {
    let mut servers = SERVERS.write().unwrap();
    servers.retain(|s| s.name != server);
    servers.push(Server { name: server.into(), url: url.into() });
    FOUND.lock().unwrap().get_or_insert_default().insert(server.into(), found);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_server_needs_a_web_address_and_gets_a_name_from_its_port() {
        let s = |name: &str, url: &str| Ok(Server { name: name.into(), url: url.into() });
        assert_eq!(typed("localhost:1234"), s("LM Studio", "http://localhost:1234"));
        assert_eq!(typed(" Big box  https://models.home.arpa/llm/v1/ "), s("Big box", "https://models.home.arpa/llm"));
        assert_eq!(typed("http://10.0.0.5:9000/"), s("10.0.0.5 9000", "http://10.0.0.5:9000"));
        assert_eq!(typed("a/b http://[::1]:8000"), s("ab", "http://[::1]:8000"), "a slash would split the model id");
        for bad in ["", "ftp://localhost", "file:///etc/passwd", "http://", "http://me:pw@host", "http://host:port", "http://host/?q=1", "http://host\"x"] {
            assert!(typed(bad).is_err(), "{bad}");
        }
        assert_eq!((host("https://a.b"), host("http://[::1]:8000/x")), (Some(("a.b", 443)), Some(("::1", 8000))));
        assert_eq!(all(&[]).len(), 1);
        assert_eq!(all(&[Server { name: "ollama".into(), url: "http://pc:11434".into() }]).len(), 1, "one of your own named Ollama moves its address");
    }

    #[test]
    fn model_lists_are_read_from_ollama_and_from_openai_style_servers() {
        let tags = r#"{"models":[{"name":"qwen3.5:9b","model":"qwen3.5:9b","details":{"family":"qwen3"}},{"name":"nomic-embed-text:latest","model":"nomic-embed-text:latest","details":{"family":"nomic-bert"}}]}"#;
        assert_eq!(models(tags), Some(vec![("qwen3.5:9b".into(), None)]), "a model that only embeds cannot chat");
        assert_eq!(models(r#"{"models":[{"model":"qwen3.5:9b","context_length":4096}]}"#), Some(vec![("qwen3.5:9b".into(), Some(4096))]));
        assert_eq!(models(r#"{"object":"list","data":[{"id":"org/big","max_model_len":32768},{"id":"x","meta":null}]}"#), Some(vec![("org/big".into(), Some(32768)), ("x".into(), None)]));
        assert_eq!((models("<html>"), models(r#"{"error":"no"}"#)), (None, None));
    }

    #[test]
    fn a_running_server_is_asked_for_its_models_and_a_refused_key_is_said() {
        use std::io::Read;
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut c in door.incoming().flatten() {
                let (mut said, mut buf) = (String::new(), [0; 1024]);
                while !said.contains("\r\n\r\n") {
                    match c.read(&mut buf) {
                        Ok(n) if n > 0 => said += &String::from_utf8_lossy(&buf[..n]),
                        _ => break,
                    }
                }
                let (code, body) = match said.split(' ').nth(1).unwrap_or_default() {
                    "/api/tags" => ("200 OK", r#"{"models":[{"model":"a"},{"model":"b"}]}"#),
                    "/api/ps" => ("200 OK", r#"{"models":[{"model":"b","context_length":4096}]}"#),
                    "/v1/models" if said.contains("Bearer secret") => ("200 OK", r#"{"data":[{"id":"c"}]}"#),
                    _ => ("401 Unauthorized", "{}"),
                };
                _ = write!(c, "HTTP/1.1 {code}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            }
        });
        let s = |name: &str| Server { name: name.into(), url: url.clone() };
        assert_eq!(look(&s(OLLAMA), None), Found::Up(vec![("a".into(), None), ("b".into(), Some(4096))]));
        assert_eq!(look(&s("Other"), None), Found::Down("Needs a key".into()));
        assert_eq!(look(&s("Other"), Some("secret")), Found::Up(vec![("c".into(), None)]));
        assert_eq!(look(&Server { name: "Off".into(), url: "http://127.0.0.1:9".into() }, None), Found::Down("Not running".into()));
    }

    #[test]
    fn nothing_of_an_account_goes_along_and_every_model_name_is_the_local_one() {
        let given: Vec<(String, String)> = [("ANTHROPIC_API_KEY", "sk-ant"), ("CLAUDE_CODE_OAUTH_TOKEN", "oat"), ("CLAUDE_CODE_USE_BEDROCK", "1"), ("ANTHROPIC_CUSTOM_HEADERS", "x: y"), ("ANTHROPIC_MODEL", "claude-opus-5-5"), ("CLAUDE_CONFIG_DIR", "/work"), ("MY_VAR", "1")].map(|(k, v)| (k.into(), v.into())).to_vec();
        let vars = env("http://localhost:11434", "qwen3.5:9b", None, 65_536, &given, Some("corp".into()));
        let get = |k: &str| vars.iter().filter(|v| v.0 == k).map(|v| v.1.as_str()).collect::<Vec<_>>();
        assert!(!vars.iter().any(|v| ["sk-ant", "oat", "x: y", "claude-opus-5-5"].contains(&v.1.as_str())) && get("CLAUDE_CODE_USE_BEDROCK").is_empty());
        assert_eq!((get("CLAUDE_CONFIG_DIR"), get("MY_VAR")), (vec!["/work"], vec!["1"]), "transcripts stay where the account keeps them");
        assert_eq!((get("ANTHROPIC_BASE_URL"), get("ANTHROPIC_AUTH_TOKEN"), get("NO_PROXY")), (vec!["http://localhost:11434"], vec!["local"], vec!["corp,localhost"]));
        assert!(vars.iter().filter(|v| v.0.ends_with("_MODEL")).all(|v| v.1 == "qwen3.5:9b"));
        assert_eq!((get("CLAUDE_CODE_MAX_CONTEXT_TOKENS"), get("CLAUDE_CODE_MAX_OUTPUT_TOKENS")), (vec!["65536"], vec!["16384"]));
        assert_eq!(env("http://h", "m", Some("secret"), 1, &[], None).iter().find(|v| v.0 == "ANTHROPIC_AUTH_TOKEN").unwrap().1, "secret");
    }

    #[test]
    fn a_local_launch_has_no_budget_and_never_asks_anthropic_about_a_page() {
        let mut given: Vec<String> = ["--chrome", "--autocompact", "400k", "--settings", r#"{"ultracode":true}"#, "--max-budget-usd", "5"].map(String::from).to_vec();
        args(&mut given);
        assert_eq!(given[..2], ["--chrome", "--settings"]);
        assert_eq!(serde_json::from_str::<Value>(&given[2]).unwrap(), serde_json::json!({"ultracode": true, "skipWebFetchPreflight": true}));
        let mut bare = Vec::new();
        args(&mut bare);
        assert_eq!(bare, ["--settings", r#"{"skipWebFetchPreflight":true}"#]);
    }

    #[test]
    fn a_chat_that_cannot_run_says_why_at_once() {
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", door.local_addr().unwrap());
        pretend("Ready box", &url, Found::Up(vec![("big".into(), Some(65_536)), ("small".into(), Some(4_096))]));
        let shut = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        pretend("Shut box", &format!("http://{shut}"), Found::Down("Not running".into()));
        let ask = |id: &str, folder: &str| ready(id, Path::new(folder), &[]).unwrap().map(|r| r.0).map_err(|e| e.to_string());
        assert_eq!(ask("local:Ready box/big", ""), Ok("big".into()));
        for (id, folder, why) in [("local:Ready box/gone", "", "has no model gone"), ("local:Ready box/small", "", "too small"), ("local:Shut box/m", "", "is not running"), ("local:Never/m", "", "no longer a server"), ("local:Ready box/big", "ssh://me@far/srv", "cannot reach")] {
            assert!(ask(id, folder).is_err_and(|e| e.contains(why)), "{id}");
        }
        assert!(ready("claude-opus-5-5", Path::new(""), &[]).is_none() && ready("codex:gpt", Path::new(""), &[]).is_none());
        assert_eq!((window("local:Ready box/big"), window("local:Shut box/m")), (65_536, WINDOW));
    }
}
