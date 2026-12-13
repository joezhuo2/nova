use crate::agents::{Agent, Status};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

pub const ENV: &str = "NOVA_CALLS";
pub const NAME: &str = "nova";
pub const MOST_CHATS: usize = 5;
pub const MOST_WAIT: u64 = 600;
const WAIT: u64 = 30;
const PROMPT_CHARS: usize = 20_000;
const REPLY_CHARS: usize = 30_000;
const MODES: [&str; 4] = ["plan", "manual", "acceptEdits", "auto"];

pub type Reply = mpsc::Sender<Result<String, String>>;

pub struct Call {
    pub caller: String,
    pub tool: String,
    pub args: Value,
    pub reply: Reply,
}

pub struct Server {
    port: u16,
    tokens: Arc<Mutex<HashMap<String, (String, bool)>>>,
    pub calls: mpsc::Receiver<Call>,
    stop: Arc<AtomicBool>,
}

fn random() -> String {
    format!("{}{}", crate::agents::driver::uuid(), crate::agents::driver::uuid()).replace('-', "")
}

impl Server {
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> io::Result<Server> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let (tokens, stop, (tx, calls)) = (Arc::new(Mutex::new(HashMap::new())), Arc::new(AtomicBool::new(false)), mpsc::channel());
        let (known, done, wake) = (tokens.clone(), stop.clone(), Arc::new(wake));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if done.load(Ordering::Relaxed) {
                    break;
                }
                let (known, tx, wake) = (known.clone(), tx.clone(), wake.clone());
                std::thread::spawn(move || serve(stream, &known, &tx, &*wake));
            }
        });
        Ok(Server { port, tokens, calls, stop })
    }

    pub fn token(&self) -> String {
        random()
    }

    pub fn bind(&self, token: String, caller: &str, calls: bool) {
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).insert(token, (caller.into(), calls));
    }

    pub fn keep(&self, live: impl Fn(&str) -> bool) {
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).retain(|_, c| live(&c.0));
    }

    pub fn idle(&self) -> bool {
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }

    pub fn args(&self, token: &str, calls: bool) -> Vec<String> {
        let exe = std::env::current_exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let server = json!({"type": "stdio", "command": exe, "args": ["--mcp"], "env": {ENV: format!("{} {token}{}", self.port, if calls { "" } else { " preview" })}});
        vec!["--mcp-config".into(), json!({"mcpServers": {NAME: server}}).to_string()]
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn serve(stream: TcpStream, tokens: &Mutex<HashMap<String, (String, bool)>>, tx: &mpsc::Sender<Call>, wake: &dyn Fn()) {
    _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut line = String::new();
    if BufReader::new(&stream).take(256 * 1024).read_line(&mut line).is_err() {
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(&line) else { return };
    let caller = v["token"].as_str().and_then(|t| tokens.lock().unwrap_or_else(|e| e.into_inner()).get(t).cloned());
    let (tool, args) = (v["tool"].as_str().unwrap_or_default().to_string(), v["args"].clone());
    let Some(caller) = caller.filter(|c| c.1 || tool.starts_with("preview_")).map(|c| c.0) else {
        _ = writeln!(&stream, "{}", json!({"error": "This chat can no longer call other chats"}));
        return;
    };
    let ask = |args: Value, within: u64| {
        let (reply, answer) = mpsc::channel();
        tx.send(Call { caller: caller.clone(), tool: tool.clone(), args, reply }).map_err(|_| "Nova is closing".to_string())?;
        wake();
        answer.recv_timeout(Duration::from_secs(within)).map_err(|_| "Nova did not answer in time".to_string())?
    };
    let wait = if tool == "read_reply" { wait_of(&args) } else { 0 };
    let mut said = ask(args.clone(), if wait > 0 { wait } else { 15 });
    if wait > 0 && said.as_ref().is_err_and(|e| e.starts_with("Nova did not answer")) {
        let mut now = args;
        now["wait_seconds"] = 0.into();
        said = ask(now, 15);
    }
    _ = writeln!(&stream, "{}", match said {
        Ok(text) => json!({"text": text}),
        Err(e) => json!({"error": e}),
    });
}

pub fn wait_of(args: &Value) -> u64 {
    args["wait_seconds"].as_u64().unwrap_or(WAIT).min(MOST_WAIT)
}

pub fn tools(calls: bool) -> Value {
    let text = |what: &str| json!({"type": "string", "description": what});
    let preview = crate::preview::tools();
    if !calls {
        return preview;
    }
    let mut all = json!([
        {
            "name": "list_targets",
            "description": "List what you can call through Nova: Claude accounts, models (with their provider), folders, and the chats you started with their status.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "start_chat",
            "description": "Start a new Nova chat on another model, provider or account and send it a prompt. Returns the chat id at once; use read_reply to get its answer. The user sees the chat in Nova and answers its permission requests there.",
            "inputSchema": {"type": "object", "properties": {
                "prompt": text("The first message for the new chat"),
                "model": text("Model id or name from list_targets; defaults to Nova's default model"),
                "account": text("Claude account name from list_targets; only for Claude models; defaults to Nova's account"),
                "folder": text("Folder from list_targets; defaults to your own folder"),
                "mode": text("Permission mode: plan, manual, acceptEdits or auto; never more permissive than yours")
            }, "required": ["prompt"]}
        },
        {
            "name": "send_message",
            "description": "Send a follow-up message to a chat you started. Returns at once; use read_reply to get the answer.",
            "inputSchema": {"type": "object", "properties": {"chat": text("Chat id from start_chat"), "prompt": text("The message")}, "required": ["chat", "prompt"]}
        },
        {
            "name": "read_reply",
            "description": "Read the status and latest reply of a chat you started, waiting up to wait_seconds for its turn to end.",
            "inputSchema": {"type": "object", "properties": {
                "chat": text("Chat id from start_chat"),
                "wait_seconds": {"type": "integer", "minimum": 0, "maximum": MOST_WAIT, "description": "How long to wait for the turn to end, 0 to 600; default 30"}
            }, "required": ["chat"]}
        }
    ]);
    all.as_array_mut().into_iter().for_each(|a| a.extend(preview.as_array().into_iter().flatten().cloned()));
    all
}

pub fn answer(msg: &Value, calls: bool, forward: impl FnOnce(&str, &Value) -> Result<String, String>) -> Option<Value> {
    let id = msg.get("id").filter(|_| msg["method"].is_string())?.clone();
    let result = match msg["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let version = msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18");
            json!({"protocolVersion": version, "capabilities": {"tools": {}}, "serverInfo": {"name": NAME, "version": env!("CARGO_PKG_VERSION")}})
        }
        "tools/list" => json!({"tools": tools(calls)}),
        "tools/call" => {
            let tool = msg["params"]["name"].as_str().unwrap_or_default();
            let said = forward(tool, &msg["params"]["arguments"]);
            let shot = said.as_ref().ok().filter(|_| tool == "preview_screenshot").and_then(|s| s.split_once('\n')).and_then(|(path, what)| Some((std::fs::read(path).ok()?, path, what)));
            match shot {
                Some((png, path, what)) => json!({"content": [{"type": "image", "data": crate::agents::attach::base64(&png), "mimeType": "image/png"}, {"type": "text", "text": format!("{what}\nSaved as {path}")}], "isError": false}),
                None => json!({"content": [{"type": "text", "text": said.as_ref().unwrap_or_else(|e| e)}], "isError": said.is_err()}),
            }
        }
        "ping" => json!({}),
        m => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("{m} is not offered")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn forward(port: u16, token: &str, tool: &str, args: &Value) -> Result<String, String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|_| "Nova is not running".to_string())?;
    writeln!(s, "{}", json!({"token": token, "tool": tool, "args": args})).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&line).map_err(|_| "Nova closed the call".to_string())?;
    match (v["text"].as_str(), v["error"].as_str()) {
        (Some(t), _) => Ok(t.into()),
        (_, e) => Err(e.unwrap_or("Nova gave no answer").into()),
    }
}

pub fn mcp() -> i32 {
    let spec = std::env::var(ENV).unwrap_or_default();
    let mut words = spec.split(' ');
    let (Some(Ok(port)), Some(token)) = (words.next().map(str::parse::<u16>), words.next().map(String::from)) else { return 1 };
    let calls = words.next() != Some("preview");
    let (out, mut running) = (Arc::new(Mutex::new(io::stdout())), Vec::new());
    for line in io::stdin().lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let (out, token) = (out.clone(), token.clone());
        let reply = move || {
            if let Some(v) = answer(&msg, calls, |tool, args| forward(port, &token, tool, args)) {
                let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
                _ = writeln!(o, "{v}");
                _ = o.flush();
            }
        };
        if line.contains("\"tools/call\"") {
            running.push(std::thread::spawn(reply));
        } else {
            reply();
        }
    }
    running.into_iter().for_each(|t| _ = t.join());
    0
}

fn rank(mode: &str) -> usize {
    match mode {
        "default" => 1,
        m => MODES.iter().position(|x| *x == m).unwrap_or(MODES.len()),
    }
}

pub fn mode(asked: Option<&str>, caller: &str, default: &str) -> Result<String, String> {
    let asked = match asked.filter(|m| !m.is_empty()) {
        Some(m) if rank(m) >= MODES.len() => return Err(format!("{m} is not a permission mode: use plan, manual, acceptEdits or auto")),
        Some(m) => rank(m),
        None => MODES.len(),
    };
    Ok(MODES[asked.min(rank(caller)).min(rank(default)).min(MODES.len() - 1)].into())
}

pub fn prompt(text: &str) -> Result<String, String> {
    let text: String = text.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).collect();
    match text.trim() {
        "" => Err("The prompt is empty".into()),
        t if t.starts_with('/') => Err("Start the prompt with words: a called chat runs no slash commands".into()),
        t if t.chars().count() > PROMPT_CHARS => Err(format!("The prompt is longer than {PROMPT_CHARS} characters")),
        t => Ok(t.into()),
    }
}

fn same(a: &Path, b: &Path) -> bool {
    let key = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    if cfg!(windows) { key(a) == key(b) } else { a == b }
}

pub fn folder(asked: Option<&str>, own: &Path, allowed: &[PathBuf]) -> Result<PathBuf, String> {
    let Some(asked) = asked.map(str::trim).filter(|a| !a.is_empty()) else { return Ok(own.to_path_buf()) };
    let found = std::iter::once(own).chain(allowed.iter().map(PathBuf::as_path)).find(|f| same(f, Path::new(asked)));
    found.map(Path::to_path_buf).ok_or_else(|| format!("{asked} is not a folder you can use: pick one from list_targets"))
}

pub fn pick<'a>(asked: &str, choices: &'a [(String, String)]) -> Option<&'a (String, String)> {
    let asked = asked.trim();
    choices.iter().find(|c| c.1 == asked).or_else(|| choices.iter().find(|c| c.0.eq_ignore_ascii_case(asked)))
}

pub fn reply(a: &Agent) -> String {
    let status = match a.status {
        Status::Working => "is still working",
        Status::NeedsPermission => "is waiting for the user to answer a permission request or question in Nova",
        Status::Waiting | Status::Done => "has finished its turn",
        Status::Error => "stopped with an error",
    };
    let said: Vec<&str> = a.messages.iter().rev().take_while(|m| !m.user).filter(|m| !m.thinking && !m.text.trim().is_empty()).map(|m| m.text.as_str()).collect();
    let mut text: String = said.into_iter().rev().collect::<Vec<_>>().join("\n\n");
    if let Some(cut) = text.char_indices().rev().nth(REPLY_CHARS).map(|(i, _)| i) {
        text = format!("…{}", &text[cut..]);
    }
    let error = a.error.as_deref().filter(|_| a.status == Status::Error).map_or(String::new(), |e| format!(" ({e})"));
    match text.is_empty() {
        true => format!("Chat {} {status}{error}. It has no reply yet.", a.id),
        false => format!("Chat {} {status}{error}. Its reply:\n\n{text}", a.id),
    }
}

pub fn acp_servers(args: &[String]) -> Value {
    let config = args.iter().position(|a| a == "--mcp-config").and_then(|i| args.get(i + 1)).and_then(|c| serde_json::from_str::<Value>(c).ok());
    let servers = config.as_ref().and_then(|c| c["mcpServers"].as_object()).into_iter().flatten();
    let env = |e: &Value| e.as_object().into_iter().flatten().map(|(k, v)| json!({"name": k, "value": v})).collect::<Vec<_>>();
    servers.map(|(name, s)| json!({"name": name, "command": s["command"], "args": s["args"], "env": env(&s["env"])})).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_called_chat_never_gets_a_freer_mode_than_its_caller_or_the_default() {
        assert_eq!(mode(None, "auto", "auto").unwrap(), "auto");
        assert_eq!(mode(Some("auto"), "acceptEdits", "auto").unwrap(), "acceptEdits");
        assert_eq!(mode(Some("auto"), "auto", "manual").unwrap(), "manual");
        assert_eq!(mode(None, "default", "auto").unwrap(), "manual", "the CLI reports Manual as default");
        assert_eq!(mode(Some("plan"), "auto", "auto").unwrap(), "plan");
        assert_eq!(mode(None, "bypassPermissions", "auto").unwrap(), "auto", "an unknown caller mode never lifts the cap");
        assert!(mode(Some("bypassPermissions"), "auto", "auto").is_err());
    }

    #[test]
    fn prompts_lose_control_characters_and_folders_must_be_ones_the_user_picked() {
        assert_eq!(prompt(" hi\u{1b}[31m\nthere\0 ").unwrap(), "hi[31m\nthere");
        assert!(prompt(" \u{7} ").is_err() && prompt(&"x".repeat(PROMPT_CHARS + 1)).is_err());
        assert!(prompt(" /logout").is_err(), "no slash commands");
        let own = Path::new("C:\\work\\app");
        let allowed = [PathBuf::from("C:\\work\\lib")];
        assert_eq!(folder(None, own, &allowed).unwrap(), own);
        let spelled = if cfg!(windows) { "c:/Work/lib/" } else { "C:\\work\\lib/" };
        assert_eq!(folder(Some(spelled), own, &allowed).unwrap(), allowed[0]);
        assert!(folder(Some("C:\\work"), own, &allowed).is_err());
        assert!(folder(Some("C:\\work\\lib\\..\\.."), own, &allowed).is_err());
        let choices = [("Opus 5.5".to_string(), "claude-opus-5-5".to_string()), ("Kiro Auto".into(), "kiro:auto".into())];
        assert_eq!(pick("kiro auto", &choices).map(|c| c.1.as_str()), Some("kiro:auto"));
        assert_eq!(pick("claude-opus-5-5", &choices).map(|c| c.0.as_str()), Some("Opus 5.5"));
        assert!(pick("claude-opus-5-5 --dangerously-skip-permissions", &choices).is_none());
    }

    #[test]
    fn the_mcp_server_answers_the_handshake_and_forwards_tool_calls() {
        let init = answer(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}), true, |_, _| unreachable!()).unwrap();
        assert_eq!((init["result"]["protocolVersion"].as_str(), init["result"]["serverInfo"]["name"].as_str()), (Some("2025-06-18"), Some(NAME)));
        assert!(answer(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), true, |_, _| unreachable!()).is_none(), "notifications get no reply");
        let names = |calls: bool| {
            let list = answer(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}), calls, |_, _| unreachable!()).unwrap();
            list["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str().map(String::from)).collect::<Vec<_>>()
        };
        assert_eq!(names(true), ["list_targets", "start_chat", "send_message", "read_reply", "preview_navigate", "preview_screenshot", "preview_console"]);
        assert_eq!(names(false), ["preview_navigate", "preview_screenshot", "preview_console"], "a chat without calls gets only its preview");
        let call = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "read_reply", "arguments": {"chat": "c"}}});
        let ok = answer(&call, true, |tool, args| Ok(format!("{tool} {}", args["chat"]))).unwrap();
        assert_eq!((ok["id"].as_i64(), ok["result"]["content"][0]["text"].as_str(), ok["result"]["isError"].as_bool()), (Some(3), Some("read_reply \"c\""), Some(false)));
        let refused = answer(&call, true, |_, _| Err("no".into())).unwrap();
        assert_eq!(refused["result"]["isError"], true);
        assert_eq!(answer(&json!({"id": 4, "method": "resources/list"}), true, |_, _| unreachable!()).unwrap()["error"]["code"], -32601);
        let png = std::env::temp_dir().join(format!("nova-shot-test-{}.png", std::process::id()));
        std::fs::write(&png, b"\x89PNG").unwrap();
        let shot = json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "preview_screenshot", "arguments": {}}});
        let seen = answer(&shot, false, |_, _| Ok(format!("{}\nhttp://localhost:5173/ (App)", png.display()))).unwrap();
        _ = std::fs::remove_file(&png);
        let content = &seen["result"]["content"];
        assert_eq!((content[0]["type"].as_str(), content[0]["data"].as_str(), content[0]["mimeType"].as_str()), (Some("image"), Some("iVBORw=="), Some("image/png")));
        assert!(content[1]["text"].as_str().unwrap().starts_with("http://localhost:5173/ (App)\nSaved as "));
        assert_eq!(wait_of(&json!({"wait_seconds": 9999})), MOST_WAIT);
    }

    #[test]
    fn a_token_reaches_nova_only_for_a_chat_it_was_bound_to() {
        let s = Server::start(|| {}).unwrap();
        let token = s.token();
        let args = s.args(&token, true);
        assert!(!s.args(&token, false)[1].contains(&format!("{token}\"")), "a chat without calls is marked for its preview only");
        assert_eq!(args[0], "--mcp-config");
        let acp = acp_servers(&args);
        assert_eq!((acp[0]["name"].as_str(), acp[0]["args"][0].as_str(), acp[0]["env"][0]["name"].as_str()), (Some(NAME), Some("--mcp"), Some(ENV)));
        assert_eq!(forward(s.port, &token, "list_targets", &json!({})).unwrap_err(), "This chat can no longer call other chats");
        s.bind(token.clone(), "caller", true);
        let asked = std::thread::spawn({
            let (port, token) = (s.port, token.clone());
            move || forward(port, &token, "read_reply", &json!({"chat": "c", "wait_seconds": 0}))
        });
        let call = s.calls.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((call.caller.as_str(), call.tool.as_str(), call.args["chat"].as_str()), ("caller", "read_reply", Some("c")));
        call.reply.send(Ok("done".into())).unwrap();
        assert_eq!(asked.join().unwrap().unwrap(), "done");
        s.keep(|c| c != "caller");
        assert!(s.idle() && forward(s.port, &token, "list_targets", &json!({})).is_err());
        assert!(forward(s.port, "guess", "list_targets", &json!({})).is_err());
        let viewer = s.token();
        s.bind(viewer.clone(), "viewer", false);
        assert_eq!(forward(s.port, &viewer, "start_chat", &json!({})).unwrap_err(), "This chat can no longer call other chats", "preview-only chats call no chats");
    }
}
