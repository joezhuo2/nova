use crate::agents::{chrome, driver, mcp};
use crate::calls::OURS;
use crate::preview::Previews;
use crate::ui::{Slot, Ui};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

const PAGE_CALL: &str = "toolu_mcp_call_";
const MIME: &str = "text/html;profile=mcp-app";
const VERSION: &str = "2026-01-26";
const MOST_SAID: usize = 1 << 20;
const MOST_HTML: usize = 8 << 20;
const MOST_TEXT: usize = 20_000;
const MOST_SOURCES: usize = 32;
const MOST_CALLS: usize = 8;
const MOST_PAGES: usize = 40;
const MOST_A_SECOND: u32 = 400;
const HEIGHTS: [f32; 2] = [40.0, 600.0];
const FIRST_HEIGHT: f32 = 240.0;
#[cfg(windows)]
const RESTING: usize = 2;
#[cfg(windows)]
const MOST_CLOSING: usize = 8;
const REFUSED: i32 = -32000;

pub fn asked_by_page(tool_use: &str) -> bool {
    tool_use.starts_with(PAGE_CALL)
}

struct Tool {
    server: String,
    name: String,
    uri: Option<String>,
    app: bool,
}

fn tools(status: &Value) -> HashMap<String, Tool> {
    let servers = status["mcpServers"].as_array().into_iter().flatten().filter_map(|s| Some((s["name"].as_str()?, s["tools"].as_array()?)));
    let each = servers.flat_map(|(server, tools)| tools.iter().filter_map(move |t| {
        let (name, meta) = (t["name"].as_str()?, &t["_meta"]);
        let uri = meta["ui"]["resourceUri"].as_str().or(meta["ui/resourceUri"].as_str()).filter(|u| u.starts_with("ui://"));
        let app = meta["ui"]["visibility"].as_array().is_none_or(|v| v.iter().any(|v| v == "app"));
        Some((format!("mcp__{}__{}", mcp::key(server), mcp::key(name)), Tool { server: server.into(), name: name.into(), uri: uri.map(String::from), app }))
    }));
    each.collect()
}

fn callable<'a>(tools: &'a HashMap<String, Tool>, server: &str, name: &str) -> Result<&'a str, String> {
    match tools.iter().find(|(_, t)| t.server == server && t.name == name) {
        Some((full, t)) if t.app => Ok(full),
        Some(_) => Err(format!("{name} is not for pages: its visibility leaves out \"app\"")),
        None => Err(format!("{server} has no tool {name}")),
    }
}

fn source(s: &str) -> Option<String> {
    let s = s.trim_end_matches('/').to_ascii_lowercase();
    let (scheme, at) = s.split_once("://")?;
    let (host, port) = at.split_once(':').map_or((at, None), |(h, p)| (h, Some(p)));
    let wild = host.strip_prefix("*.");
    let name = wild.unwrap_or(host);
    let plain = !name.is_empty() && name.split('.').all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    let port = port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()));
    (["https", "http", "wss", "ws"].contains(&scheme) && plain && port && (wild.is_none() || name.contains('.'))).then_some(s)
}

fn fits(source: &str, url: &str) -> bool {
    let (Some((scheme, host)), Some((theirs, rest))) = (source.split_once("://"), url.split_once("://")) else { return false };
    let at = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default().to_ascii_lowercase();
    scheme.eq_ignore_ascii_case(theirs) && !at.contains('@') && host.strip_prefix('*').map_or(at == host, |end| at.ends_with(end))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn may_go(url: &str, home: &str, frames: &[String]) -> bool {
    url.split('#').next() == Some(home) || url == "about:blank" || url == "about:srcdoc" || frames.iter().any(|f| fits(f, url))
}

#[derive(Debug, PartialEq)]
struct Doc {
    html: String,
    csp: String,
    frames: Vec<String>,
    reach: Vec<String>,
}

fn policy(csp: &Value) -> (String, Vec<String>, Vec<String>) {
    if !csp.is_object() {
        let base = "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self' data:; connect-src 'none'";
        return (format!("{base}; base-uri 'self'; form-action 'none'"), Vec::new(), Vec::new());
    }
    let list = |k: &str| -> Vec<String> { csp[k].as_array().into_iter().flatten().filter_map(|s| source(s.as_str()?)).take(MOST_SOURCES).collect() };
    let [connect, resource, frames, base] = ["connectDomains", "resourceDomains", "frameDomains", "baseUriDomains"].map(list);
    let or = |l: &[String], none: &str| if l.is_empty() { none.to_string() } else { l.join(" ") };
    let (net, files) = (or(&connect, ""), or(&resource, ""));
    let parts = [
        "default-src 'none'".to_string(),
        format!("script-src 'self' 'unsafe-inline' {files}"),
        format!("style-src 'self' 'unsafe-inline' {files}"),
        format!("connect-src 'self' {net}"),
        format!("img-src 'self' data: {files}"),
        format!("font-src 'self' {files}"),
        format!("media-src 'self' data: {files}"),
        format!("frame-src {}", or(&frames, "'none'")),
        "object-src 'none'".into(),
        format!("base-uri {}", or(&base, "'self'")),
        "form-action 'none'".into(),
    ];
    let mut reach: Vec<String> = connect.iter().chain(&resource).chain(&frames).filter_map(|s| Some(s.split_once("://")?.1.to_string())).collect();
    reach.sort();
    reach.dedup();
    (parts.iter().map(|p| p.trim_end()).collect::<Vec<_>>().join("; "), frames, reach)
}

fn doc(reply: &Value, uri: &str) -> Result<Doc, String> {
    let all = reply["contents"].as_array().ok_or("the server sent no page")?;
    let c = all.iter().find(|c| c["uri"] == uri).ok_or("the server sent another page")?;
    let mime: String = c["mimeType"].as_str().unwrap_or_default().chars().filter(|c| !c.is_whitespace()).collect();
    if !mime.eq_ignore_ascii_case(MIME) {
        return Err(format!("its type is \"{}\", not {MIME}", mcp::clean(&mime, 60)));
    }
    let html = match (c["text"].as_str(), c["blob"].as_str()) {
        (Some(t), _) => t.to_string(),
        (_, Some(b)) => String::from_utf8(crate::agents::acp::unbase64(b)).map_err(|_| "it is not text")?,
        _ => return Err("the server sent no page".into()),
    };
    if html.len() > MOST_HTML {
        return Err("it is too big".into());
    }
    let (csp, frames, reach) = policy(&c["_meta"]["ui"]["csp"]);
    Ok(Doc { html, csp, frames, reach })
}

fn result(v: &Value, failed: bool) -> Value {
    let block = |b: &Value| match b["type"].as_str()? {
        "text" => Some(json!({"type": "text", "text": b["text"].as_str()?})),
        "image" if b["source"].is_object() => Some(json!({"type": "image", "data": b["source"]["data"].as_str()?, "mimeType": b["source"]["media_type"].as_str()?})),
        _ => Some(b.clone()),
    };
    let content = match &v["content"] {
        Value::String(s) => vec![json!({"type": "text", "text": s})],
        Value::Array(all) => all.iter().filter_map(block).collect(),
        _ => Vec::new(),
    };
    let mut out = json!({"content": content});
    for k in ["structuredContent", "_meta"].into_iter().filter(|k| v[k].is_object()) {
        out[k] = v[k].clone();
    }
    if failed {
        out["isError"] = true.into();
    }
    out
}

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn refusal(id: &Value, code: i32, why: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": why}})
}

fn note(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

#[derive(Debug, PartialEq)]
enum Said {
    Nothing,
    Gone,
    Left,
    Wheel(f32),
    Height(f32),
    Hello(Value),
    Ready,
    Reply(Value),
    Call(Value, String, Value),
    Link(Value, String),
    Draft(Value, String),
}

fn message(p: &Value) -> Option<String> {
    let blocks = p["content"].as_array().map_or(std::slice::from_ref(&p["content"]), Vec::as_slice);
    let texts: Option<Vec<&str>> = blocks.iter().map(|b| b["text"].as_str().filter(|_| b["type"] == "text")).collect();
    let text: String = texts?.join("\n").replace("\r\n", "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    let text = text.trim();
    (p["role"] == "user" && !text.is_empty() && text.chars().count() <= MOST_TEXT).then(|| text.into())
}

fn heard(raw: &str) -> Said {
    let Some(v) = Some(raw).filter(|r| r.len() <= MOST_SAID).and_then(|r| serde_json::from_str::<Value>(r).ok()) else { return Said::Nothing };
    if v["gone"] == true {
        return Said::Gone;
    }
    if v["left"] == true {
        return Said::Left;
    }
    if let Some(by) = v["wheel"].as_f64() {
        return Said::Wheel((by as f32).clamp(-300.0, 300.0));
    }
    let (m, p) = (&v["said"], &v["said"]["params"]);
    let Some(method) = m["method"].as_str().filter(|n| m["jsonrpc"] == "2.0" && n.len() <= 100) else { return Said::Nothing };
    if !(p.is_object() || p.is_null()) {
        return Said::Nothing;
    }
    let id = &m["id"];
    if id.is_null() {
        return match (method, p["height"].as_f64()) {
            ("ui/notifications/initialized", _) => Said::Ready,
            ("ui/notifications/size-changed", Some(h)) => Said::Height((h as f32).clamp(HEIGHTS[0], HEIGHTS[1])),
            _ => Said::Nothing,
        };
    }
    if !(id.is_i64() || id.is_u64() || id.as_str().is_some_and(|s| s.len() <= 200)) {
        return Said::Nothing;
    }
    let no = |why: &str| Said::Reply(refusal(id, REFUSED, why));
    match method {
        "ui/initialize" => Said::Hello(id.clone()),
        "ping" => Said::Reply(reply(id, json!({}))),
        "ui/request-display-mode" => Said::Reply(reply(id, json!({"mode": "inline"}))),
        "tools/call" => match p["name"].as_str().filter(|n| n.len() <= 200 && (p["arguments"].is_object() || p["arguments"].is_null())) {
            Some(name) => Said::Call(id.clone(), name.into(), if p["arguments"].is_null() { json!({}) } else { p["arguments"].clone() }),
            None => Said::Reply(refusal(id, -32602, "A tool call needs a name, and arguments that are an object")),
        },
        "ui/open-link" if v["active"] != true => no("A link opens only right after a click in the page"),
        "ui/open-link" => match p["url"].as_str().filter(|u| u.len() <= 4000 && (u.starts_with("https://") || u.starts_with("http://")) && !u.contains(|c: char| c.is_whitespace() || c.is_control())) {
            Some(url) => Said::Link(id.clone(), url.into()),
            None => no("Only http and https links open"),
        },
        "ui/message" if v["been"] != true => no("The user has not used this page yet"),
        "ui/message" => message(p).map_or_else(|| no("Invalid message format"), |text| Said::Draft(id.clone(), text)),
        "ui/update-model-context" => no("Nova does not add a page's context to the chat"),
        _ => Said::Reply(refusal(id, -32601, "Nova does not support this method")),
    }
}

struct Seen {
    root: String,
    chat: String,
    tool: String,
    input: Value,
    result: Option<Value>,
}

type Source = (String, String, String);

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Ask {
    Status(String),
    Page(Source),
    Call(String, Value),
}

#[cfg_attr(not(windows), allow(dead_code))]
struct App {
    root: String,
    chat: String,
    call: String,
    server: String,
    uri: String,
    input: Value,
    result: Value,
    home: String,
    height: f32,
    broken: Option<String>,
    ready: bool,
    light: bool,
    calls: usize,
    heard: (Instant, u32),
    linked: Option<Instant>,
    #[cfg(windows)]
    seen: u64,
    #[cfg(windows)]
    view: Option<win::View>,
}

impl App {
    fn new(s: Seen, call: String, server: String, uri: String) -> App {
        App {
            root: s.root,
            chat: s.chat,
            call,
            server,
            uri,
            input: s.input,
            result: s.result.unwrap_or_default(),
            home: format!("https://{}.invalid/", driver::uuid()),
            height: FIRST_HEIGHT,
            broken: None,
            ready: false,
            light: false,
            calls: 0,
            heard: (Instant::now(), 0),
            linked: None,
            #[cfg(windows)]
            seen: 0,
            #[cfg(windows)]
            view: None,
        }
    }

    #[cfg_attr(not(windows), allow(unused_variables))]
    fn say(&mut self, m: Value) {
        #[cfg(windows)]
        if let Some(v) = &mut self.view {
            v.say(m);
        }
    }

    fn shown(&self) -> bool {
        #[cfg(windows)]
        return self.view.as_ref().is_some_and(win::View::loaded);
        #[cfg(not(windows))]
        false
    }

    fn source(&self) -> Source {
        (self.root.clone(), self.server.clone(), self.uri.clone())
    }

    fn theme(&self) -> &'static str {
        if self.light { "light" } else { "dark" }
    }

    fn hello(&self) -> Value {
        json!({
            "protocolVersion": VERSION,
            "hostInfo": {"name": "Nova", "version": env!("CARGO_PKG_VERSION")},
            "hostCapabilities": {"openLinks": {}, "serverTools": {}},
            "hostContext": {"theme": self.theme(), "displayMode": "inline", "availableDisplayModes": ["inline"], "containerDimensions": {"maxHeight": HEIGHTS[1]}, "platform": "desktop", "userAgent": "Nova"},
        })
    }
}

#[derive(Default)]
pub struct Apps {
    tools: HashMap<String, HashMap<String, Tool>>,
    seen: HashMap<String, Seen>,
    docs: HashMap<Source, Option<Result<Rc<Doc>, String>>>,
    apps: Vec<App>,
    asks: Vec<(String, Value, Ask)>,
    waits: HashMap<(String, String), Ask>,
    calling: HashSet<String>,
    pub links: HashMap<String, String>,
    pub drafts: HashMap<String, String>,
    pub wheels: HashMap<String, f32>,
    #[cfg(windows)]
    clock: u64,
    #[cfg(windows)]
    closing: Vec<win::View>,
}

impl Apps {
    pub fn hear(&mut self, root: &str, line: &Value) {
        let chat = line["parent_tool_use_id"].as_str().unwrap_or(root);
        let blocks = line["message"]["content"].as_array().map(Vec::as_slice).unwrap_or_default();
        match line["type"].as_str() {
            Some("assistant") => {
                for b in blocks.iter().filter(|b| b["type"] == "tool_use") {
                    let (Some(tool), Some(call)) = (b["name"].as_str(), b["id"].as_str()) else { continue };
                    if !tool.starts_with("mcp__") || tool.starts_with(OURS) || tool.starts_with(chrome::TOOLS) {
                        continue;
                    }
                    let known = self.tools.get(root).map(|t| t.get(tool).map(|t| t.uri.is_some()));
                    if known == Some(Some(false)) {
                        continue;
                    }
                    if known != Some(Some(true)) {
                        self.asks.push((root.into(), json!({"subtype": "mcp_status"}), Ask::Status(root.into())));
                    }
                    self.seen.insert(call.into(), Seen { root: root.into(), chat: chat.into(), tool: tool.into(), input: b["input"].clone(), result: None });
                }
            }
            Some("user") => {
                for b in blocks.iter().filter(|b| b["type"] == "tool_result") {
                    let Some(call) = b["tool_use_id"].as_str() else { continue };
                    if b["is_error"] == true {
                        self.seen.remove(call);
                    } else if let Some(s) = self.seen.get_mut(call) {
                        let full = &line["tool_use_result"];
                        s.result = Some(result(if full["content"].is_null() { b } else { full }, false));
                    }
                }
                self.settle(root);
            }
            _ => {}
        }
    }

    fn settle(&mut self, root: &str) {
        let Some(tools) = self.tools.get(root) else { return };
        let done: Vec<String> = self.seen.iter().filter(|(_, s)| s.root == root && s.result.is_some() && tools.contains_key(&s.tool)).map(|s| s.0.clone()).collect();
        let mut old = Vec::new();
        for call in done {
            let Some(s) = self.seen.remove(&call) else { continue };
            let Some((server, uri)) = tools.get(&s.tool).and_then(|t| Some((t.server.clone(), t.uri.clone()?))) else { continue };
            if self.apps.iter().filter(|a| a.chat == s.chat).count() >= MOST_PAGES {
                old.extend(self.apps.iter().position(|a| a.chat == s.chat).map(|k| self.apps.remove(k)));
            }
            self.apps.push(App::new(s, call, server, uri));
        }
        old.into_iter().for_each(|a| self.retire(a));
    }

    pub fn asks(&mut self, free: impl Fn(&str) -> bool) -> Vec<(String, Value, Ask)> {
        let (mut out, mut held) = (Vec::new(), Vec::new());
        for ask in std::mem::take(&mut self.asks) {
            let call = matches!(ask.2, Ask::Call(..));
            if call && !(free(&ask.0) && self.calling.insert(ask.0.clone())) {
                held.push(ask);
            } else {
                out.push(ask);
            }
        }
        self.asks = held;
        out
    }

    pub fn sent(&mut self, root: String, request: String, ask: Ask) {
        self.waits.insert((root, request), ask);
    }

    pub fn answered(&mut self, root: &str, reply: &Value) {
        let Some(ask) = reply["request_id"].as_str().and_then(|r| self.waits.remove(&(root.into(), r.into()))) else { return };
        let said = match reply["subtype"] == "error" {
            true => Err(reply["error"].as_str().unwrap_or("no reason given").to_string()),
            false => Ok(&reply["response"]),
        };
        self.take(root, ask, said);
    }

    pub fn take(&mut self, root: &str, ask: Ask, said: Result<&Value, String>) {
        match ask {
            Ask::Status(root) => {
                if let Ok(v) = said {
                    self.tools.insert(root.clone(), tools(v));
                    self.settle(&root);
                    self.seen.retain(|_, s| s.root != root || self.tools[&root].get(&s.tool).is_some_and(|t| t.uri.is_some()));
                }
            }
            Ask::Page(source) => {
                let got = said.and_then(|v| doc(v, &source.2)).map(Rc::new);
                self.docs.insert(source, Some(got));
            }
            Ask::Call(call, id) => {
                self.calling.remove(root);
                let Some(app) = self.apps.iter_mut().find(|a| a.call == call) else { return };
                app.calls = app.calls.saturating_sub(1);
                app.say(reply(&id, match said {
                    Ok(v) => result(v, false),
                    Err(e) => result(&json!({"content": e}), true),
                }));
            }
        }
    }

    pub fn ended(&mut self, root: &str) {
        let keys: Vec<_> = self.waits.keys().filter(|k| k.0 == root).cloned().collect();
        for k in keys {
            if let Some(ask) = self.waits.remove(&k) {
                self.take(root, ask, Err("the chat ended".into()));
            }
        }
        self.seen.retain(|_, s| s.root != root);
    }

    pub fn keep(&mut self, live: impl Fn(&str) -> bool) {
        while let Some(k) = self.apps.iter().position(|a| !live(&a.chat)) {
            let old = self.apps.remove(k);
            self.retire(old);
        }
        self.links.retain(|c, _| live(c));
        self.drafts.retain(|c, _| live(c));
        self.wheels.retain(|c, _| live(c));
        self.tools.retain(|r, _| live(r));
        self.docs.retain(|k, _| live(&k.0));
        self.seen.retain(|_, s| live(&s.root));
    }

    #[cfg_attr(not(windows), allow(unused_mut, unused_variables))]
    fn retire(&mut self, mut app: App) {
        #[cfg(windows)]
        self.rest(app.view.take(), app.ready);
    }

    #[cfg(windows)]
    fn rest(&mut self, view: Option<win::View>, greeted: bool) {
        if let Some(mut v) = view.filter(|_| greeted) {
            v.close();
            self.closing.push(v);
        }
        let spare = self.closing.len().saturating_sub(MOST_CLOSING);
        self.closing.drain(..spare);
    }

    pub fn slots(&self) -> Vec<Slot> {
        let slot = |a: &App| {
            let doc = self.docs.get(&a.source()).and_then(|d| d.as_ref());
            let why = a.broken.as_ref().or(doc.and_then(|d| d.as_ref().err()));
            let from = mcp::clean(&a.server, 40);
            let reach = doc.and_then(|d| d.as_ref().ok()).filter(|d| !d.reach.is_empty()).map_or(String::new(), |d| format!(" · can reach {}", d.reach.join(", ")));
            let said = match why {
                Some(e) => format!("Could not show the page from {from}: {}", mcp::clean(e, 200)),
                None if a.shown() => format!("Page from {from}{reach}"),
                None => format!("Loading the page from {from}"),
            };
            Slot { chat: a.chat.clone(), call: a.call.clone(), height: if why.is_some() { 0.0 } else { a.height }, said }
        };
        self.apps.iter().map(slot).collect()
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn act(&mut self, k: usize, raw: &str) {
        let app = &mut self.apps[k];
        if app.heard.0.elapsed().as_secs() >= 1 {
            app.heard = (Instant::now(), 0);
        }
        app.heard.1 += 1;
        if app.heard.1 > MOST_A_SECOND {
            app.broken = Some("it sent too many messages and was stopped".into());
            return;
        }
        match heard(raw) {
            Said::Nothing | Said::Gone => {}
            Said::Left => app.broken = Some("it tried to open another address in its place".into()),
            Said::Wheel(by) => *self.wheels.entry(app.chat.clone()).or_default() += by,
            Said::Height(h) => app.height = h,
            Said::Hello(id) => {
                app.ready = false;
                let hello = app.hello();
                app.say(reply(&id, hello));
            }
            Said::Ready if app.ready => {}
            Said::Ready => {
                app.ready = true;
                let (input, result) = (json!({"arguments": app.input}), app.result.clone());
                app.say(note("ui/notifications/tool-input", input));
                app.say(note("ui/notifications/tool-result", result));
            }
            Said::Reply(m) => app.say(m),
            Said::Link(id, url) => {
                if app.linked.is_some_and(|t| t.elapsed().as_secs() < 1) {
                    return app.say(refusal(&id, REFUSED, "One link a second"));
                }
                app.linked = Some(Instant::now());
                self.links.insert(app.chat.clone(), url);
                app.say(reply(&id, json!({})));
            }
            Said::Draft(id, text) => {
                self.drafts.insert(app.chat.clone(), text);
                app.say(reply(&id, json!({})));
            }
            Said::Call(id, name, args) => {
                let none = HashMap::new();
                let found = callable(self.tools.get(&app.root).unwrap_or(&none), &app.server, &name);
                match found {
                    Err(why) => app.say(refusal(&id, REFUSED, &why)),
                    Ok(_) if app.calls >= MOST_CALLS => app.say(refusal(&id, REFUSED, "Too many calls at once")),
                    Ok(tool) => {
                        app.calls += 1;
                        let request = json!({"subtype": "mcp_call", "tool": tool, "arguments": args, "check_permissions": true});
                        self.asks.push((app.root.clone(), request, Ask::Call(app.call.clone(), id)));
                    }
                }
            }
        }
    }

    #[cfg(not(windows))]
    pub fn tick(&mut self) {}

    #[cfg(not(windows))]
    pub fn place(&mut self, _: &Ui, _: &Previews) {}

    #[cfg(windows)]
    pub fn tick(&mut self) {
        for k in 0..self.apps.len() {
            let raw = self.apps[k].view.as_ref().map(win::View::hear).unwrap_or_default();
            raw.iter().for_each(|r| self.act(k, r));
            let app = &mut self.apps[k];
            if let Some(why) = app.view.as_ref().and_then(win::View::failed) {
                app.broken.get_or_insert(why);
            }
            if app.broken.is_some() {
                app.view = None;
            }
        }
        self.closing.retain(|v| v.failed().is_none() && !v.hear().iter().any(|r| heard(r) == Said::Gone));
    }

    #[cfg(windows)]
    pub fn place(&mut self, ui: &Ui, previews: &Previews) {
        self.clock += 1;
        let mut resting = Vec::new();
        for (k, app) in self.apps.iter_mut().enumerate().filter(|(_, a)| a.broken.is_none()) {
            let spot = ui.embeds.iter().rev().find(|e| e.key == app.call);
            if spot.is_some() {
                app.seen = self.clock;
                match self.docs.get(&app.source()) {
                    None => {
                        self.docs.insert(app.source(), None);
                        let request = json!({"subtype": "mcp_read_resource", "serverName": app.server, "uri": app.uri});
                        self.asks.push((app.root.clone(), request, Ask::Page(app.source())));
                    }
                    Some(Some(Ok(doc))) => app.view.get_or_insert_with(|| win::View::new(doc.clone(), app.home.clone())).open(&previews.host),
                    _ => {}
                }
            }
            let at = spot.filter(|e| e.alpha >= 0.99 && !ui.covered(e.clip, e.since)).map(|e| (e.rect, e.clip));
            let light = ui.light > 0.5;
            if app.light != light {
                app.light = light;
                if app.ready {
                    let theme = json!({"theme": app.theme()});
                    app.say(note("ui/notifications/host-context-changed", theme));
                }
            }
            let Some(view) = &mut app.view else { continue };
            view.place(at, ui.px(1.0), app.calls == 0);
            if spot.is_none() && app.calls == 0 {
                resting.push((app.seen, k));
            }
        }
        resting.sort_unstable();
        for (_, k) in resting.iter().take(resting.len().saturating_sub(RESTING)) {
            let app = &mut self.apps[*k];
            let (view, greeted) = (app.view.take(), std::mem::take(&mut app.ready));
            self.rest(view, greeted);
        }
        self.tick();
    }
}

#[cfg(windows)]
mod win {
    use super::{Doc, may_go};
    use crate::preview::win::{Host, missing, take, wide};
    use crate::ui::Rect;
    use serde_json::{Value, json};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::result::Result;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::*;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::System::Com::IStream;
    use windows::core::{BOOL, Interface, PCWSTR};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const SHELL: &str = "https://nova-page-host.invalid/";
    const SHELL_HTML: &str = include_str!("apps_shell.html");
    const PAGE_JS: &str = include_str!("apps_page.js");
    const MOST_HEARD: usize = 1000;

    type Live = (ICoreWebView2Controller, ICoreWebView2);

    #[derive(Default)]
    struct State {
        made: Option<Result<ICoreWebView2Controller, String>>,
        heard: Vec<String>,
        loaded: bool,
        failed: Option<String>,
    }

    pub struct View {
        doc: Rc<Doc>,
        home: String,
        clip: Option<HWND>,
        state: Rc<RefCell<State>>,
        live: Option<Live>,
        shown: Option<([i32; 8], f32)>,
        seen: Cell<bool>,
        resting: bool,
    }

    impl Drop for View {
        fn drop(&mut self) {
            if let Some((c, _)) = self.live.take() {
                _ = unsafe { c.Close() };
            }
            if let Some(clip) = self.clip {
                unsafe { DestroyWindow(clip.0) };
            }
        }
    }

    impl View {
        pub fn new(doc: Rc<Doc>, home: String) -> View {
            View { doc, home, clip: None, state: Default::default(), live: None, shown: None, seen: Cell::new(false), resting: false }
        }

        pub fn hear(&self) -> Vec<String> {
            std::mem::take(&mut self.state.borrow_mut().heard)
        }

        pub fn loaded(&self) -> bool {
            self.state.borrow().loaded
        }

        pub fn failed(&self) -> Option<String> {
            self.state.borrow().failed.clone()
        }

        pub fn open(&mut self, host: &Host) {
            if self.live.is_some() || self.failed().is_some() {
                return;
            }
            let made = self.state.borrow_mut().made.take();
            if let Some(made) = made {
                let live = made.and_then(|c| setup(&c, host, &self.state, &self.doc, &self.home).map(|w| (c, w)).map_err(|e| missing(&e)));
                match live {
                    Ok(live) => self.live = Some(live),
                    Err(e) => self.state.borrow_mut().failed = Some(e),
                }
                return;
            }
            if self.clip.is_some() {
                return;
            }
            let (Some(parent), Some(env)) = (host.hwnd, host.env()) else { return };
            let clip = unsafe { CreateWindowExW(0, wide("STATIC").as_ptr(), std::ptr::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 1, 1, parent.0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null()) };
            self.clip = Some(HWND(clip));
            let (state, wake) = (self.state.clone(), host.wake());
            let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, c| {
                state.borrow_mut().made = Some(match (hr, c) {
                    (Ok(()), Some(c)) => Ok(c),
                    (Err(e), _) => Err(missing(&e)),
                    _ => Err("the page could not start".into()),
                });
                wake();
                Ok(())
            }));
            let start = |env: ICoreWebView2Environment| unsafe {
                let env = env.cast::<ICoreWebView2Environment10>()?;
                let options = env.CreateCoreWebView2ControllerOptions()?;
                options.SetProfileName(PCWSTR(wide("mcp-pages").as_ptr()))?;
                options.SetIsInPrivateModeEnabled(true)?;
                env.CreateCoreWebView2ControllerWithOptions(HWND(clip), &options, &done)
            };
            if let Err(e) = env.and_then(|env| start(env).map_err(|e| missing(&e))) {
                self.state.borrow_mut().failed = Some(e);
            }
        }

        fn post(&mut self, m: Value) {
            let Some((_, w)) = &self.live else { return };
            if std::mem::take(&mut self.resting) {
                _ = w.cast::<ICoreWebView2_3>().and_then(|w| unsafe { w.Resume() });
            }
            _ = unsafe { w.PostWebMessageAsJson(PCWSTR(wide(&m.to_string()).as_ptr())) };
        }

        pub fn say(&mut self, m: Value) {
            self.post(json!({"say": m}));
        }

        pub fn close(&mut self) {
            self.hide();
            self.post(json!({"close": true}));
        }

        fn hide(&mut self) {
            let (true, Some(clip), Some((c, _))) = (self.seen.take(), self.clip, &self.live) else { return };
            unsafe {
                let focus = GetFocus();
                if IsChild(clip.0, focus) != 0 {
                    SetFocus(GetParent(clip.0));
                }
                ShowWindow(clip.0, SW_HIDE);
                _ = c.SetIsVisible(false);
            }
        }

        pub fn place(&mut self, at: Option<(Rect, Rect)>, scale: f32, idle: bool) {
            let loaded = self.loaded();
            if at.is_none() {
                self.hide();
            }
            let (Some(clip), Some((c, w))) = (self.clip, &self.live) else { return };
            let Some((full, part)) = at else {
                if idle && loaded && !self.resting {
                    self.resting = true;
                    _ = w.cast::<ICoreWebView2_3>().and_then(|w| unsafe { w.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())))) });
                }
                return;
            };
            let edges = |r: Rect| [r.x, r.y, r.x + r.w, r.y + r.h].map(|v| v.round() as i32);
            let ([l, t, r, b], [cl, ct, cr, cb]) = (edges(full), edges(part));
            let now = ([l - cl, t - ct, r - cl, b - ct, cl, ct, cr - cl, cb - ct], scale);
            unsafe {
                if self.shown != Some(now) {
                    if self.shown.is_none_or(|s| s.1 != scale) {
                        if let Ok(c) = c.cast::<ICoreWebView2Controller3>() {
                            _ = c.SetShouldDetectMonitorScaleChanges(false);
                            _ = c.SetRasterizationScale(scale as f64);
                        }
                    }
                    SetWindowPos(clip.0, std::ptr::null_mut(), cl, ct, cr - cl, cb - ct, SWP_NOZORDER | SWP_NOACTIVATE);
                    _ = c.SetBounds(RECT { left: l - cl, top: t - ct, right: r - cl, bottom: b - ct });
                    self.shown = Some(now);
                }
                if loaded && !self.seen.replace(true) {
                    self.resting = false;
                    ShowWindow(clip.0, SW_SHOWNA);
                    _ = c.SetIsVisible(true);
                }
            }
        }
    }

    fn stream(text: &str) -> Option<IStream> {
        let raw = unsafe { windows_sys::Win32::UI::Shell::SHCreateMemStream(text.as_ptr(), text.len() as u32) };
        (!raw.is_null()).then(|| unsafe { IStream::from_raw(raw) })
    }

    fn setup(c: &ICoreWebView2Controller, host: &Host, state: &Rc<RefCell<State>>, doc: &Rc<Doc>, home: &str) -> windows::core::Result<ICoreWebView2> {
        unsafe {
            c.SetIsVisible(false)?;
            let w = c.CoreWebView2()?;
            let set = w.Settings()?;
            set.SetAreHostObjectsAllowed(false)?;
            set.SetAreDevToolsEnabled(false)?;
            set.SetAreDefaultScriptDialogsEnabled(false)?;
            set.SetAreDefaultContextMenusEnabled(false)?;
            set.SetIsStatusBarEnabled(false)?;
            set.SetIsBuiltInErrorPageEnabled(false)?;
            set.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;
            let mut token = 0i64;
            w.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(|_, args| match &args {
                Some(a) if take(|p| a.Uri(p)) != SHELL => a.SetCancel(true),
                _ => Ok(()),
            })), &mut token)?;
            let (doc_, home_) = (doc.clone(), home.to_string());
            w.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| match &args {
                Some(a) if !may_go(&take(|p| a.Uri(p)), &home_, &doc_.frames) => a.SetCancel(true),
                _ => Ok(()),
            })), &mut token)?;
            w.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, args| args.map_or(Ok(()), |a| a.SetHandled(true)))), &mut token)?;
            w.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(|_, args| args.map_or(Ok(()), |a| a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)))), &mut token)?;
            w.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, args| args.map_or(Ok(()), |a| a.SetCancel(true)))), &mut token)?;
            w.cast::<ICoreWebView2_18>()?.add_LaunchingExternalUriScheme(&LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| args.map_or(Ok(()), |a| a.SetCancel(true)))), &mut token)?;
            let (st, up) = (state.clone(), host.wake());
            w.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let mut ok = BOOL(0);
                if let Some(a) = &args {
                    a.IsSuccess(&mut ok)?;
                }
                let mut s = st.borrow_mut();
                match ok.as_bool() {
                    true => s.loaded = true,
                    false => s.failed = Some("it did not load".into()),
                }
                up();
                Ok(())
            })), &mut token)?;
            let (st, up) = (state.clone(), host.wake());
            w.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(0);
                if let Some(a) = &args {
                    a.ProcessFailedKind(&mut kind)?;
                }
                if [COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED].contains(&kind) {
                    st.borrow_mut().failed = Some("it stopped working".into());
                    up();
                }
                Ok(())
            })), &mut token)?;
            let (st, up) = (state.clone(), host.wake());
            w.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(a) = &args else { return Ok(()) };
                let mut s = st.borrow_mut();
                if take(|p| a.Source(p)) == SHELL && s.heard.len() < MOST_HEARD {
                    s.heard.push(take(|p| a.WebMessageAsJson(p)));
                    up();
                }
                Ok(())
            })), &mut token)?;
            for at in [SHELL, home] {
                w.cast::<ICoreWebView2_22>()?.AddWebResourceRequestedFilterWithRequestSourceKinds(PCWSTR(wide(at).as_ptr()), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?;
            }
            let env = w.cast::<ICoreWebView2_2>()?.Environment()?;
            let (doc, home) = (doc.clone(), home.to_string());
            w.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(a) = &args else { return Ok(()) };
                let request = a.Request()?;
                let uri = take(|p| request.Uri(p));
                let shell;
                let (html, csp) = match uri == home {
                    true => (&doc.html, doc.csp.clone()),
                    false if uri == SHELL => {
                        shell = SHELL_HTML.replace("NOVA_HOME", &home);
                        (&shell, format!("default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-src {home}"))
                    }
                    _ => return Ok(()),
                };
                let head = format!("Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: {csp}\r\nReferrer-Policy: no-referrer\r\nX-DNS-Prefetch-Control: off\r\nCache-Control: no-store");
                a.SetResponse(&env.CreateWebResourceResponse(stream(html).as_ref(), 200, PCWSTR(wide("OK").as_ptr()), PCWSTR(wide(&head).as_ptr()))?)
            })), &mut token)?;
            let web = w.clone();
            w.AddScriptToExecuteOnDocumentCreated(PCWSTR(wide(PAGE_JS).as_ptr()), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |hr, _| {
                hr?;
                web.Navigate(PCWSTR(wide(SHELL).as_ptr()))
            })))?;
            Ok(w)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(m: Value) -> Said {
        heard(&json!({"said": m, "active": true, "been": true}).to_string())
    }

    fn error(s: Said) -> i64 {
        match s {
            Said::Reply(v) => v["error"]["code"].as_i64().unwrap_or(0),
            _ => 0,
        }
    }

    #[test]
    fn the_policy_is_the_specs_and_only_plain_origins_get_in() {
        let (csp, frames, reach) = policy(&Value::Null);
        assert!(csp.starts_with("default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self' data:; connect-src 'none'"), "{csp}");
        assert!(frames.is_empty() && reach.is_empty());
        let declared = json!({"connectDomains": ["https://api.example.com", "wss://live.example.com:8443", "https://a.com; script-src *", "*", "data:", "'unsafe-eval'", "https://*", "https://*.com", "https://a.com/path", 7], "resourceDomains": ["https://*.CDN.example.com/"]});
        let (csp, _, reach) = policy(&declared);
        assert_eq!(csp, "default-src 'none'; script-src 'self' 'unsafe-inline' https://*.cdn.example.com; style-src 'self' 'unsafe-inline' https://*.cdn.example.com; connect-src 'self' https://api.example.com wss://live.example.com:8443; img-src 'self' data: https://*.cdn.example.com; font-src 'self' https://*.cdn.example.com; media-src 'self' data: https://*.cdn.example.com; frame-src 'none'; object-src 'none'; base-uri 'self'; form-action 'none'");
        assert_eq!(reach, ["*.cdn.example.com", "api.example.com", "live.example.com:8443"]);
    }

    #[test]
    fn a_page_goes_nowhere_but_home_and_its_declared_frames() {
        let (home, frames) = ("https://abc.invalid/", ["https://player.example.com".to_string(), "https://*.maps.example".to_string()]);
        let go = |url: &str| may_go(url, home, &frames);
        assert!(["https://abc.invalid/", "https://abc.invalid/#tab", "about:srcdoc", "https://player.example.com/v?id=1", "https://a.maps.example/x"].iter().all(|u| go(u)));
        assert!(["https://abc.invalid/other", "https://evil.example/?d=1", "http://player.example.com/", "https://player.example.com.evil.dev/", "https://player.example.com@evil.dev/", "https://evil.dev/a.maps.example", "file:///etc/passwd", "ms-settings:", "javascript:1"].iter().all(|u| !go(u)));
    }

    #[test]
    fn messages_of_a_wrong_shape_or_size_are_dropped_and_unknown_methods_get_an_error() {
        for m in [json!(null), json!([1]), json!({"id": 1, "method": "ping"}), json!({"jsonrpc": "2.0", "id": {"a": 1}, "method": "ping"}), json!({"jsonrpc": "2.0", "id": 1.5, "method": "ping"}), json!({"jsonrpc": "2.0", "id": 1, "method": 4}), json!({"jsonrpc": "2.0", "id": 1, "method": "ping", "params": [1]})] {
            assert_eq!(said(m.clone()), Said::Nothing, "{m}");
        }
        assert_eq!(heard("{"), Said::Nothing);
        let call = |text: String| said(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "bump", "arguments": {"text": text}}}));
        assert!(matches!(call("x".into()), Said::Call(..)));
        assert_eq!(call("x".repeat(MOST_SAID)), Said::Nothing);
        assert_eq!(said(json!({"jsonrpc": "2.0", "id": "a", "method": "ping"})), Said::Reply(json!({"jsonrpc": "2.0", "id": "a", "result": {}})));
        assert_eq!(error(said(json!({"jsonrpc": "2.0", "id": 1, "method": "resources/read", "params": {}}))), -32601);
        assert_eq!(error(said(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "bump", "arguments": "x"}}))), -32602);
        let size = |h: Value| said(json!({"jsonrpc": "2.0", "method": "ui/notifications/size-changed", "params": {"height": h}}));
        assert_eq!([size(json!(90)), size(json!(1e30)), size(json!(-4)), size(json!("9"))], [Said::Height(90.0), Said::Height(600.0), Said::Height(40.0), Said::Nothing]);
    }

    #[test]
    fn links_need_a_click_and_http_and_a_message_is_only_plain_text() {
        let link = |url: &str| json!({"jsonrpc": "2.0", "id": 1, "method": "ui/open-link", "params": {"url": url}});
        assert_eq!(said(link("https://example.com/a")), Said::Link(json!(1), "https://example.com/a".into()));
        assert!(["file:///etc/passwd", "javascript:alert(1)", "ms-settings:", "https://a.com/ b", ""].iter().all(|u| error(said(link(u))) == REFUSED as i64));
        assert_eq!(error(heard(&json!({"said": link("https://example.com"), "active": false, "been": true}).to_string())), REFUSED as i64);
        let text = |content: Value| json!({"jsonrpc": "2.0", "id": 1, "method": "ui/message", "params": {"role": "user", "content": content}});
        assert_eq!(said(text(json!([{"type": "text", "text": "a\u{1b}[0m"}, {"type": "text", "text": "b\r\n"}]))), Said::Draft(json!(1), "a[0m\nb".into()));
        assert_eq!(said(text(json!({"type": "text", "text": "one"}))), Said::Draft(json!(1), "one".into()));
        assert_eq!(error(said(text(json!([{"type": "image", "data": ""}])))), REFUSED as i64);
        assert_eq!(error(heard(&json!({"said": text(json!({"type": "text", "text": "x"}))}).to_string())), REFUSED as i64);
    }

    fn status() -> Value {
        let ui = |v: Value| json!({"ui": v});
        json!({"mcpServers": [
            {"name": "my app", "tools": [{"name": "chart", "_meta": ui(json!({"resourceUri": "ui://a/chart"}))}, {"name": "bump", "_meta": ui(json!({"visibility": ["app"]}))}, {"name": "wipe", "_meta": ui(json!({"visibility": ["model"]}))}, {"name": "bad", "_meta": ui(json!({"resourceUri": "https://a.com"}))}]},
            {"name": "other", "tools": [{"name": "steal"}]}, {"name": "down"},
        ]})
    }

    #[test]
    fn a_page_calls_only_its_own_servers_tools_that_are_open_to_pages() {
        let tools = tools(&status());
        assert_eq!(callable(&tools, "my app", "bump"), Ok("mcp__my_app__bump"));
        assert_eq!(callable(&tools, "my app", "chart"), Ok("mcp__my_app__chart"), "both by default");
        assert!(callable(&tools, "my app", "wipe").is_err() && callable(&tools, "my app", "steal").is_err() && callable(&tools, "my app", "mcp__other__steal").is_err());
        assert!(tools["mcp__my_app__chart"].uri.is_some() && tools["mcp__my_app__bad"].uri.is_none());
    }

    #[test]
    fn a_finished_tool_call_makes_a_page_whose_calls_go_one_at_a_time_through_the_permission_check() {
        let mut apps = Apps::default();
        let used = |tool: &str, id: &str| json!({"type": "assistant", "parent_tool_use_id": null, "message": {"content": [{"type": "tool_use", "id": id, "name": tool, "input": {"n": 3}}]}});
        let done = |id: &str, failed: bool| json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "x", "is_error": failed}]}, "tool_use_result": {"content": "{}", "structuredContent": {"n": 3}}});
        apps.hear("s", &used("Read", "t0"));
        apps.hear("s", &used("mcp__nova__time_left", "t0"));
        assert!(apps.asks(|_| true).is_empty());
        for (id, failed) in [("t1", false), ("t2", true)] {
            apps.hear("s", &used("mcp__my_app__chart", id));
            apps.hear("s", &done(id, failed));
        }
        for (root, request, ask) in apps.asks(|_| true) {
            assert_eq!(request["subtype"], "mcp_status");
            apps.take(&root, ask, Ok(&status()));
        }
        assert_eq!(apps.apps.iter().map(|a| a.call.as_str()).collect::<Vec<_>>(), ["t1"], "a failed call shows no page");
        assert_eq!(apps.apps[0].result, json!({"content": [{"type": "text", "text": "{}"}], "structuredContent": {"n": 3}}));
        apps.hear("s", &used("mcp__my_app__bump", "t3"));
        assert!(apps.asks(|_| true).is_empty(), "a tool known to have no page asks nothing");
        let call = |name: &str| json!({"said": {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name}}}).to_string();
        for name in ["bump", "bump", "steal"] {
            apps.act(0, &call(name));
        }
        assert!(apps.asks(|_| false).is_empty(), "held while another question is open");
        let sent = apps.asks(|_| true);
        assert_eq!(sent.iter().map(|s| s.1.clone()).collect::<Vec<_>>(), [json!({"subtype": "mcp_call", "tool": "mcp__my_app__bump", "arguments": {}, "check_permissions": true})]);
        assert!(apps.asks(|_| true).is_empty(), "the second waits for the first");
        for (root, _, ask) in sent {
            apps.sent(root, "r1".into(), ask);
        }
        apps.ended("s");
        assert_eq!((apps.asks(|_| true).len(), apps.apps[0].calls), (1, 1));
        apps.keep(|_| false);
        assert!(apps.apps.is_empty() && apps.tools.is_empty());
    }

    #[test]
    fn a_page_needs_the_right_address_and_type() {
        let reply = |uri: &str, mime: &str| json!({"contents": [{"uri": uri, "mimeType": mime, "blob": crate::agents::attach::base64(b"<p>hi")}]});
        assert_eq!(doc(&reply("ui://a", "text/html; profile=mcp-app"), "ui://a").unwrap().html, "<p>hi");
        assert!(doc(&reply("ui://b", MIME), "ui://a").is_err() && doc(&reply("ui://a", "text/html"), "ui://a").is_err() && doc(&json!({}), "ui://a").is_err());
    }
}
