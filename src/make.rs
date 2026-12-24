use crate::agents::acp::{self, Msg, Provider};
use crate::local;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

pub const ID: &str = "make";
pub const FLAG: &str = "--maker";
pub const IMAGE: &str = "make_image";
pub const VIDEO: &str = "make_video";
pub const HEAD: &str = "Images and video";
pub const WAIT: u64 = 900;
const NO_CREDITS: &str = "credits left";
const TOLD: &str = "The user already sees it in the chat, so do not show it again. Read the file to check it.";
const PLANS: [(&str, bool); 4] = [("antigravity", false), ("codex", false), ("grok", false), ("grok", true)];
const ASKED: [&str; 7] = ["image_gen", "image_edit", "generate_image", "video_gen", "image_to_video", "reference_to_video", "invoke_subagent"];
const IMAGE_EXTS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
const IMAGE_WORDS: [&str; 13] = ["image", "flux", "sdxl", "stable-diffusion", "stablediffusion", "sd-", "sd3", "dall-e", "dalle", "hidream", "kolors", "pixart", "dreamshaper"];
const VIDEO_NODES: [&str; 5] = ["SaveVideo", "SaveWEBM", "SaveAnimatedWEBP", "SaveAnimatedPNG", "VHS_VideoCombine"];
const CHECKPOINT: &str = "checkpoint/";
const WORKFLOWS: usize = 40;
const MOST_BYTES: &str = "500000000";
const NOTE_SECS: u64 = 24 * 3600;

#[derive(Clone, Debug, PartialEq)]
pub enum Maker {
    Plan { provider: String, video: bool },
    Server { server: String, model: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub name: String,
    pub video: bool,
}

pub struct Ask<'a> {
    pub prompt: &'a str,
    pub from: Option<&'a Path>,
    pub must: bool,
    pub into: &'a Path,
}

#[derive(Clone, Default)]
pub struct Stop(Arc<(AtomicBool, Mutex<Option<Child>>)>);

impl Stop {
    pub fn now(&self) {
        self.0.0.store(true, Relaxed);
        self.end();
    }

    fn end(&self) {
        if let Some(mut c) = self.0.1.lock().unwrap_or_else(|e| e.into_inner()).take() {
            _ = c.kill();
            _ = c.wait();
        }
    }

    fn holds(&self, child: Child) {
        *self.0.1.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
        if self.asked() {
            self.now();
        }
    }

    fn asked(&self) -> bool {
        self.0.0.load(Relaxed)
    }
}

pub fn parse(id: &str) -> Option<Maker> {
    let rest = id.strip_prefix(ID)?.strip_prefix(':')?;
    if let Some(own) = rest.strip_prefix('@') {
        let (server, model) = own.split_once('/')?;
        return Some(Maker::Server { server: server.into(), model: model.into() });
    }
    let (provider, kind) = rest.split_once('/')?;
    let video = kind == "video";
    PLANS.contains(&(provider, video)).then(|| Maker::Plan { provider: provider.into(), video })
}

pub fn is(id: &str) -> bool {
    id.strip_prefix(ID).is_some_and(|r| r.starts_with(':'))
}

fn plan_id(provider: &str, video: bool) -> String {
    format!("{ID}:{provider}/{}", if video { "video" } else { "image" })
}

pub fn server_id(server: &str, model: &str) -> String {
    format!("{ID}:@{server}/{model}")
}

fn cli(id: &str) -> Option<&'static Provider> {
    acp::PROVIDERS.iter().find(|p| p.id == id)
}

pub fn label(id: &str) -> Option<String> {
    match parse(id)? {
        Maker::Plan { provider, video } => Some(format!("{} {}", cli(&provider)?.name, if video { "video" } else { "image" })),
        Maker::Server { server, model } => Some(format!("{} ({server})", model.strip_prefix(CHECKPOINT).unwrap_or(&model))),
    }
}

pub fn plan_lacks(codex: Option<&str>, id: &str) -> bool {
    codex == Some("free") && matches!(parse(id), Some(Maker::Plan { provider, .. }) if provider == "codex")
}

pub fn choices(providers: &[String]) -> Vec<(String, String)> {
    let notes = notes();
    let plans = PLANS.iter().filter(|(p, _)| providers.iter().any(|on| on == p)).map(|(p, video)| plan_id(p, *video));
    let served = local::media().into_iter().map(|(server, m)| server_id(&server, &m.name));
    plans
        .chain(served)
        .filter_map(|id| {
            let note = notes.get(&id).map_or(String::new(), |n| format!(" · {n}"));
            Some((format!("{}{note}", label(&id)?), id))
        })
        .collect()
}

pub fn usable(providers: &[String], video: bool) -> Vec<(String, String)> {
    choices(providers).into_iter().filter(|(_, id)| crate::ui::bar::locked(id).is_none() && films(id) == video).collect()
}

pub fn films(id: &str) -> bool {
    match parse(id) {
        Some(Maker::Plan { video, .. }) => video,
        Some(Maker::Server { server, model }) => local::media().iter().any(|(s, m)| *s == server && m.name == model && m.video),
        None => false,
    }
}

pub fn pick(asked: Option<&str>, from: &[(String, String)], what: &str) -> Result<String, String> {
    let names = || from.iter().map(|m| format!("{} ({})", m.1, m.0)).collect::<Vec<_>>().join(", ");
    match (asked.map(str::trim).filter(|a| !a.is_empty()), from) {
        (_, []) => Err(format!("Nothing the user has can make {what}: they can turn on a provider whose plan includes it, or add a local server, in Settings > Providers")),
        (None, _) => Ok(from.iter().find(|m| !m.0.contains(" · ")).unwrap_or(&from[0]).1.clone()),
        (Some(a), _) => from.iter().find(|m| m.1.eq_ignore_ascii_case(a) || m.0.eq_ignore_ascii_case(a)).map(|m| m.1.clone()).ok_or_else(|| format!("{a} cannot make {what} here. Use one of: {}", names())),
    }
}

pub fn tools() -> Value {
    let tool = |name: &str, what: &str| {
        json!({
            "name": name,
            "description": format!("Make {what} from a description with one of the user's own plans or local models, and show it to them in the chat. Uses their plan's quota, so make only what they asked for. Takes from half a minute to several minutes. Returns the path of the saved file."),
            "inputSchema": {"type": "object", "properties": {
                "prompt": {"type": "string", "description": "What to make, in full sentences: subject, style, framing, light, any words to show"},
                "from": {"type": "string", "description": "Absolute path of a picture to change or start from"},
                "model": {"type": "string", "description": "Which model to use; leave it out for the user's first one. A wrong name lists what they have"}
            }, "required": ["prompt"]}
        })
    };
    json!([tool(IMAGE, "one picture"), tool(VIDEO, "one short video")])
}

pub fn folder(name: &str) -> PathBuf {
    let own = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("nova")).or_else(crate::config::dir);
    let base = own.filter(|_| !cfg!(test)).unwrap_or_else(|| std::env::temp_dir().join("nova-test"));
    let plain: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect();
    base.join("made").join(if plain.is_empty() { "other".into() } else { plain })
}

fn has_ext(path: &str, video: bool) -> bool {
    match video {
        true => crate::ui::media::video(path),
        false => path.rsplit_once('.').is_some_and(|(_, e)| IMAGE_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x))),
    }
}

fn paths_in(v: &Value, video: bool, found: &mut Vec<PathBuf>) {
    match v {
        Value::Array(a) => a.iter().for_each(|v| paths_in(v, video, found)),
        Value::Object(o) => o.values().for_each(|v| paths_in(v, video, found)),
        Value::String(s) => {
            let pieces = std::iter::once(s.as_str()).chain(s.split(['`', '"', '\n', '(', ')', '<', '>'])).chain(s.split_whitespace());
            for p in pieces.map(|p| p.trim().trim_end_matches(['.', ',', ';', ':'])).filter(|p| p.len() < 1000 && has_ext(p, video)) {
                let path = PathBuf::from(crate::ui::media::locate(p, Path::new("")));
                if path.is_absolute() && !found.contains(&path) {
                    found.push(path);
                }
            }
        }
        _ => {}
    }
}

fn is_real(path: &Path, video: bool) -> bool {
    let mut head = [0u8; 16];
    let read = std::fs::File::open(path).and_then(|mut f| io::Read::read(&mut f, &mut head)).unwrap_or(0);
    let film = head[4..8] == *b"ftyp" || head[..4] == [0x1a, 0x45, 0xdf, 0xa3] || head.starts_with(b"RIFF");
    read == head.len() && if video { film } else { image::guess_format(&head).is_ok() }
}

fn next_name(into: &Path, ext: &str) -> PathBuf {
    let ms = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    (0..).map(|n| into.join(format!("{}.{ext}", ms + n))).find(|p| !p.exists()).unwrap_or_else(|| into.join(format!("{ms}.{ext}")))
}

pub fn latest(into: &Path) -> Option<PathBuf> {
    let files = std::fs::read_dir(into).ok()?.flatten().map(|f| f.path()).filter(|p| has_ext(&p.to_string_lossy(), false));
    files.max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

fn wish(ask: &Ask, video: bool) -> String {
    let (what, tool) = if video { ("short video", "your video generation tool") } else { ("picture", "your image generation tool, or your image generator subagent if you have that instead") };
    let from = ask.from.map_or(String::new(), |f| format!(" Start from this picture and keep what the request does not change: {}.", f.display()));
    format!(
        "Make exactly one {what} with {tool}. Never draw it with code, SVG, HTML or a command, and change no other files. If you have no such tool, or it fails, say why in one sentence and stop.{from} When it is saved, answer with the full path of the file and nothing else.\n\nThe request:\n{}",
        ask.prompt
    )
}

fn reads(request: &Value, picture: Option<&Path>) -> bool {
    let mut paths = Vec::new();
    paths_in(request, false, &mut paths);
    request["tool_name"] == "Read" && !paths.is_empty() && paths.iter().all(|p| Some(p.as_path()) == picture)
}

fn allowed(request: &Value) -> bool {
    let raw = request["nova_acp"]["raw"].as_object();
    let named = [&request["description"], &request["input"]["name"], &request["input"]["variant"]];
    let words = |v: &&Value| v.as_str().unwrap_or_default().to_lowercase().replace("run ", "");
    let known = named.iter().any(|v| ASKED.iter().any(|a| words(v) == *a || words(v).replace('_', "") == a.replace('_', "")));
    let drawing = request["description"].as_str().is_some_and(|d| d.starts_with("imagine: "));
    let helper = raw.and_then(|o| o.get("TypeName")).is_none_or(|t| t.as_str().is_some_and(|t| t.ends_with("-generator")));
    let runs = raw.is_some_and(|o| ["command", "CommandLine", "nova_command"].iter().any(|k| o.contains_key(*k)));
    request["tool_name"] == "Tool" && (known || drawing) && helper && !runs
}

fn with_plan(provider: &str, video: bool, ask: &Ask, stop: &Stop) -> Result<Vec<PathBuf>, String> {
    let p = cli(provider).ok_or("Nova does not know this provider")?;
    let started = SystemTime::now().checked_sub(Duration::from_secs(2)).unwrap_or(SystemTime::UNIX_EPOCH);
    let work = ask.into.join("work");
    std::fs::create_dir_all(&work).map_err(|e| format!("Could not make {}: {e}", work.display()))?;
    let from = match ask.from {
        Some(f) => {
            let own = work.join(format!("start.{}", f.extension().map_or("png".into(), |e| e.to_string_lossy())));
            std::fs::copy(f, &own).map_err(|e| format!("Could not read {}: {e}", f.display()))?;
            Some(own)
        }
        None => None,
    };
    let ask = &Ask { from: from.as_deref(), ..*ask };
    let (tx, lines) = mpsc::channel();
    let (agent, heard) = mpsc::channel();
    let child = acp::spawn(p, &crate::agents::driver::uuid(), &work, ("", "manual", false), Default::default(), None, json!([]), None, crate::accounts::env(crate::config::Config::load().login_of(p.id)), (agent.clone(), heard), move |_, line| _ = tx.send(line)).map_err(|e| e.to_string())?;
    stop.holds(child);
    let said = agent.send(Msg::Nova(json!({"type": "user", "message": {"role": "user", "content": wish(ask, video)}})));
    said.map_err(|_| format!("{} stopped", p.name))?;
    let (end, mut found, mut words, mut failed) = (Instant::now() + Duration::from_secs(WAIT), Vec::new(), String::new(), None);
    let out = loop {
        let line = match lines.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(Some(line)) => line,
            Ok(None) => break Err(format!("{} ended before it was done", p.name)),
            Err(_) => break Err(format!("{} was not done after {} minutes", p.name, WAIT / 60)),
        };
        if line["type"] == "control_request" {
            let behavior = if allowed(&line["request"]) || reads(&line["request"], ask.from) { "allow" } else { "deny" };
            _ = agent.send(Msg::Nova(json!({"type": "control_response", "response": {"request_id": line["request_id"], "response": {"behavior": behavior}}})));
            continue;
        }
        paths_in(&line["message"]["content"], video, &mut found);
        for b in line["message"]["content"].as_array().into_iter().flatten() {
            match b["type"].as_str() {
                Some("text") => words = b["text"].as_str().unwrap_or_default().into(),
                Some("tool_result") if b["is_error"] == true => failed = b["content"].as_str().map(String::from),
                _ => {}
            }
        }
        if line["type"] == "result" {
            break Ok(());
        }
    };
    stop.end();
    if stop.asked() {
        return Err("Stopped".into());
    }
    let fresh = |f: &PathBuf| Some(f.as_path()) != ask.from && std::fs::metadata(f).and_then(|m| m.modified()).is_ok_and(|t| t >= started) && is_real(f, video);
    let made: Vec<PathBuf> = found.into_iter().filter(fresh).collect();
    let Some(file) = made.first() else {
        let why = failed.unwrap_or(words);
        let why = why.split_whitespace().collect::<Vec<_>>().join(" ");
        return Err(match (out, why.is_empty()) {
            (Err(e), _) => e,
            (_, true) => format!("{} gave no file back", p.name),
            _ if broke(&why) => format!("{} has no {NO_CREDITS} for this. Add credits or upgrade there, or pick another model", p.name),
            _ => format!("{} made nothing: {}", p.name, why.chars().take(400).collect::<String>()),
        });
    };
    let ext = file.extension().map_or("png".into(), |e| e.to_string_lossy().to_lowercase());
    let to = next_name(ask.into, &ext);
    std::fs::copy(file, &to).map_err(|e| format!("Could not save {}: {e}", to.display()))?;
    _ = std::fs::remove_dir_all(&work);
    Ok(vec![to])
}

fn curl(url: &str, key: Option<&str>, args: &[&str], secs: u64, stop: &Stop) -> Result<Vec<u8>, String> {
    let mut cmd = local::curl();
    cmd.args(["-sS", "--connect-timeout", "4", "--max-filesize", MOST_BYTES, "--proto", "=http,https", "--noproxy", "*", "-w", "\n%{http_code}", "-H", "@-", "--max-time", &secs.to_string()]);
    let mut child = cmd.args(args).arg(url).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    if let Some(mut i) = child.stdin.take() {
        _ = i.write_all(key.map_or(String::new(), |k| format!("Authorization: Bearer {k}\n")).as_bytes());
    }
    let mut out = child.stdout.take().ok_or("curl gave no output")?;
    stop.holds(child);
    let mut said = Vec::new();
    _ = io::Read::read_to_end(&mut out, &mut said);
    if stop.asked() {
        return Err("Stopped".into());
    }
    if let Some(mut c) = stop.0.1.lock().unwrap_or_else(|e| e.into_inner()).take() {
        _ = c.wait();
    }
    let at = said.iter().rposition(|b| *b == b'\n').ok_or("The server did not answer")?;
    let code = String::from_utf8_lossy(&said[at + 1..]).into_owned();
    said.truncate(at);
    match code.as_str() {
        c if c.starts_with('2') => Ok(said),
        "000" => Err("The server did not answer".into()),
        "401" | "403" => Err("The server wants a key: click it in Settings > Providers to set one".into()),
        _ => Err(format!("The server answered {code}: {}", reason(&said))),
    }
}

fn reason(body: &[u8]) -> String {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let node = v["node_errors"].as_object().and_then(|n| n.values().next()).and_then(|n| n["errors"][0]["details"].as_str());
    let said = node.or(v["error"]["message"].as_str()).or(v["error"].as_str()).map(String::from).unwrap_or_else(|| String::from_utf8_lossy(body).into_owned());
    said.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect()
}

fn encoded(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn draws(model: &str) -> bool {
    let name = model.to_lowercase();
    !name.contains("embed") && IMAGE_WORDS.iter().any(|w| name.rsplit('/').next().is_some_and(|n| n.contains(w)))
}

fn graph(v: &Value) -> bool {
    v.as_object().is_some_and(|o| !o.is_empty() && o.values().all(|n| n["class_type"].is_string() && n["inputs"].is_object()))
}

fn graph_films(v: &Value) -> bool {
    v.as_object().into_iter().flat_map(|o| o.values()).any(|n| VIDEO_NODES.iter().any(|c| n["class_type"] == *c))
}

pub fn checkpoints(info: &Value) -> Vec<String> {
    let field = &info["CheckpointLoaderSimple"]["input"]["required"]["ckpt_name"];
    let list = field[0].as_array().or(field[1]["options"].as_array());
    list.into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect()
}

pub fn comfy(url: &str, get: &dyn Fn(&str) -> Result<String, String>) -> Option<Vec<Media>> {
    let stats: Value = serde_json::from_str(&get(&format!("{url}/system_stats")).ok()?).ok()?;
    if !stats["system"].is_object() {
        return None;
    }
    let read = |path: &str| get(&format!("{url}{path}")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
    let saved = read("/userdata?dir=workflows&recurse=true");
    let names = saved.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|n| n.ends_with(".json")).take(WORKFLOWS);
    let flows = names.filter_map(|n| {
        let flow = read(&format!("/userdata/{}", encoded(&format!("workflows/{n}"))));
        graph(&flow).then(|| Media { name: n.trim_end_matches(".json").into(), video: graph_films(&flow) })
    });
    let mut all: Vec<Media> = flows.collect();
    all.extend(checkpoints(&read("/object_info/CheckpointLoaderSimple")).into_iter().map(|c| Media { name: format!("{CHECKPOINT}{c}"), video: false }));
    Some(all)
}

fn basic(checkpoint: &str) -> Value {
    json!({
        "1": {"class_type": "CheckpointLoaderSimple", "inputs": {"ckpt_name": checkpoint}},
        "2": {"class_type": "CLIPTextEncode", "inputs": {"text": "", "clip": ["1", 1]}},
        "3": {"class_type": "CLIPTextEncode", "inputs": {"text": "blurry, low quality, watermark", "clip": ["1", 1]}},
        "4": {"class_type": "EmptyLatentImage", "inputs": {"width": 1024, "height": 1024, "batch_size": 1}},
        "5": {"class_type": "KSampler", "inputs": {"seed": 0, "steps": 25, "cfg": 7.0, "sampler_name": "euler", "scheduler": "normal", "denoise": 1.0, "model": ["1", 0], "positive": ["2", 0], "negative": ["3", 0], "latent_image": ["4", 0]}},
        "6": {"class_type": "VAEDecode", "inputs": {"samples": ["5", 0], "vae": ["1", 2]}},
        "7": {"class_type": "SaveImage", "inputs": {"filename_prefix": "nova", "images": ["6", 0]}}
    })
}

fn filled(mut flow: Value, prompt: &str, seed: u64, picture: Option<&str>) -> Result<Value, String> {
    let (mut placed, mut starts) = (false, false);
    let first = flow.as_object().into_iter().flatten().find_map(|(_, n)| n["inputs"]["positive"][0].as_str().map(String::from));
    let nodes = flow.as_object_mut().ok_or("This workflow is not in ComfyUI's API format")?;
    for n in nodes.values_mut() {
        for v in n["inputs"].as_object_mut().into_iter().flat_map(|i| i.values_mut()) {
            if let Some(t) = v.as_str().filter(|t| t.contains("{prompt}")) {
                (*v, placed) = (t.replace("{prompt}", prompt).into(), true);
            }
        }
        for name in ["seed", "noise_seed"] {
            if n["inputs"][name].is_u64() {
                n["inputs"][name] = seed.into();
            }
        }
        if let Some(p) = picture.filter(|_| n["class_type"] == "LoadImage" && !starts) {
            (n["inputs"]["image"], starts) = (p.into(), true);
        }
    }
    let mut at = first;
    for _ in 0..12 {
        let Some(n) = at.take().filter(|_| !placed).and_then(|id| nodes.get_mut(&id)) else { break };
        match n["inputs"]["text"].is_string() {
            true => (n["inputs"]["text"], placed) = (prompt.into(), true),
            false => at = ["text", "positive", "conditioning"].iter().find_map(|k| n["inputs"][*k][0].as_str().map(String::from)),
        }
    }
    if placed { Ok(flow) } else { Err("Nova found no place for your words in this workflow: write {prompt} in its text box and export it again".into()) }
}

fn outputs(done: &Value, video: bool) -> Vec<(String, String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let files = done["outputs"].as_object().into_iter().flat_map(|o| o.values()).filter_map(Value::as_object).flat_map(|n| n.values()).filter_map(Value::as_array).flatten();
    let all: Vec<_> = files.map(|f| (text(&f["filename"]), text(&f["subfolder"]), text(&f["type"]))).filter(|f| f.2 != "temp" && (has_ext(&f.0, false) || has_ext(&f.0, true))).collect();
    let films: Vec<_> = all.iter().filter(|f| has_ext(&f.0, true)).cloned().collect();
    if video && !films.is_empty() { films } else { all }
}

fn with_comfy(url: &str, key: Option<&str>, model: &str, ask: &Ask, stop: &Stop) -> Result<Vec<PathBuf>, String> {
    let json_of = |b: Vec<u8>| serde_json::from_slice::<Value>(&b).map_err(|_| "ComfyUI gave an answer Nova cannot read".to_string());
    let flow = match model.strip_prefix(CHECKPOINT) {
        Some(c) => basic(c),
        None => json_of(curl(&format!("{url}/userdata/{}", encoded(&format!("workflows/{model}.json"))), key, &[], 20, stop)?)?,
    };
    let video = graph_films(&flow);
    let takes = flow.as_object().into_iter().flat_map(|o| o.values()).any(|n| n["class_type"] == "LoadImage");
    if ask.must && !takes {
        return Err("This workflow takes no picture: pick one with a Load Image node".into());
    }
    let sent = match ask.from.filter(|_| takes) {
        Some(f) => {
            let own = next_name(ask.into, "upload");
            std::fs::copy(f, &own).map_err(|e| format!("Could not read {}: {e}", f.display()))?;
            let said = curl(&format!("{url}/upload/image"), key, &["-F", &format!("image=@{};filename=nova-{}.png", own.display(), crate::agents::driver::uuid())], 120, stop);
            _ = std::fs::remove_file(&own);
            Some(json_of(said?)?["name"].as_str().ok_or("ComfyUI did not take the picture")?.to_string())
        }
        None => None,
    };
    let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 >> 12);
    let body = next_name(ask.into, "json");
    let flow = filled(flow, ask.prompt, seed, sent.as_deref())?;
    std::fs::write(&body, json!({"prompt": flow}).to_string()).map_err(|e| e.to_string())?;
    let said = curl(&format!("{url}/prompt"), key, &["-H", "Content-Type: application/json", "--data-binary", &format!("@{}", body.display())], 60, stop);
    _ = std::fs::remove_file(&body);
    let id = json_of(said?)?["prompt_id"].as_str().map(encoded).ok_or("ComfyUI did not start the workflow")?;
    let end = Instant::now() + Duration::from_secs(WAIT);
    let done = loop {
        std::thread::sleep(Duration::from_millis(700));
        if stop.asked() || Instant::now() > end {
            _ = curl(&format!("{url}/interrupt"), key, &["-X", "POST"], 5, &Stop::default());
            return Err(if stop.asked() { "Stopped".into() } else { format!("ComfyUI was not done after {} minutes", WAIT / 60) });
        }
        let all = json_of(curl(&format!("{url}/history/{id}"), key, &[], 20, stop)?)?;
        if all[&id]["status"]["status_str"] == "error" {
            let told = all[&id]["status"]["messages"].as_array().into_iter().flatten().find_map(|m| m[1]["exception_message"].as_str().map(String::from));
            return Err(format!("ComfyUI stopped: {}", told.unwrap_or_else(|| "see its console".into()).trim()));
        }
        if all[&id]["outputs"].is_object() {
            break all[&id].clone();
        }
    };
    let mut made = Vec::new();
    for (name, sub, kind) in outputs(&done, video).into_iter().take(4) {
        let got = curl(&format!("{url}/view?filename={}&subfolder={}&type={}", encoded(&name), encoded(&sub), encoded(&kind)), key, &[], 300, stop)?;
        made.push(kept(&got, name.rsplit('.').next().unwrap_or("png"), ask.into)?);
    }
    if made.is_empty() { Err("The workflow ended with no picture or video: does it have a Save node?".into()) } else { Ok(made) }
}

fn kept(bytes: &[u8], ext: &str, into: &Path) -> Result<PathBuf, String> {
    let ext = ext.to_lowercase();
    let to = next_name(into, if IMAGE_EXTS.contains(&ext.as_str()) || crate::ui::media::video(&format!("x.{ext}")) { &ext } else { "png" });
    std::fs::write(&to, bytes).map_err(|e| format!("Could not save {}: {e}", to.display()))?;
    Ok(to)
}

fn with_openai(url: &str, key: Option<&str>, model: &str, ask: &Ask, stop: &Stop) -> Result<Vec<PathBuf>, String> {
    let said = match ask.from.filter(|_| ask.must) {
        Some(f) => {
            let own = next_name(ask.into, "upload");
            std::fs::copy(f, &own).map_err(|e| format!("Could not read {}: {e}", f.display()))?;
            let (picture, model, prompt) = (format!("image=@{};filename=picture.png", own.display()), format!("model={model}"), format!("prompt={}", ask.prompt));
            let said = curl(&format!("{url}/v1/images/edits"), key, &["-F", &picture, "--form-string", &model, "--form-string", &prompt], WAIT, stop);
            _ = std::fs::remove_file(&own);
            said?
        }
        None => {
            let body = next_name(ask.into, "json");
            std::fs::write(&body, json!({"model": model, "prompt": ask.prompt, "n": 1, "response_format": "b64_json"}).to_string()).map_err(|e| e.to_string())?;
            let said = curl(&format!("{url}/v1/images/generations"), key, &["-H", "Content-Type: application/json", "--data-binary", &format!("@{}", body.display())], WAIT, stop);
            _ = std::fs::remove_file(&body);
            said?
        }
    };
    let v: Value = serde_json::from_slice(&said).map_err(|_| "The server gave an answer Nova cannot read".to_string())?;
    let first = &v["data"][0];
    let bytes = match (first["b64_json"].as_str(), first["url"].as_str()) {
        (Some(b), _) => acp::unbase64(b),
        (_, Some(u)) if u.starts_with(&format!("{url}/")) => curl(u, key, &[], 120, stop)?,
        (_, Some(u)) if u.starts_with('/') => curl(&format!("{url}{u}"), key, &[], 120, stop)?,
        _ => return Err("The server sent no picture".into()),
    };
    let ext = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::Jpeg) => "jpg",
        Ok(image::ImageFormat::WebP) => "webp",
        Ok(image::ImageFormat::Gif) => "gif",
        Ok(_) => "png",
        Err(_) => return Err("The server sent something that is not a picture".into()),
    };
    Ok(vec![kept(&bytes, ext, ask.into)?])
}

pub fn run(id: &str, ask: &Ask, stop: &Stop) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(ask.into).map_err(|e| format!("Could not make {}: {e}", ask.into.display()))?;
    if let Some(f) = ask.from.filter(|f| !is_real(f, false)) {
        return Err(format!("{} is not a picture Nova can read", f.display()));
    }
    let made = match parse(id).ok_or("Nova does not know this image or video model")? {
        Maker::Plan { provider, video } => with_plan(&provider, video, ask, stop),
        Maker::Server { server, model } => {
            let s = local::server(&server).ok_or_else(|| format!("{server} is no longer a server in Settings > Providers"))?;
            let key = local::key(&server);
            match curl(&format!("{}/system_stats", s.url), key.as_deref(), &[], 6, stop) {
                Ok(b) if serde_json::from_slice::<Value>(&b).is_ok_and(|v| v["system"].is_object()) => with_comfy(&s.url, key.as_deref(), &model, ask, stop),
                Err(e) if e == "The server did not answer" => Err(format!("{server} is not running at {}: start it, then send again", s.url)),
                _ => with_openai(&s.url, key.as_deref(), &model, ask, stop),
            }
        }
    };
    note(id, made.as_ref().err().map(String::as_str));
    made
}

fn notes_file() -> Option<PathBuf> {
    (!cfg!(test) && !crate::config::DEMO.load(Relaxed)).then(|| folder("notes").join("credits.json"))
}

fn kept_notes() -> HashMap<String, u64> {
    notes_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn notes() -> HashMap<String, &'static str> {
    let now = crate::context::now();
    kept_notes().into_iter().filter(|n| n.1 + NOTE_SECS > now).map(|n| (n.0, "no credits left")).collect()
}

fn broke(why: &str) -> bool {
    let why = why.to_lowercase();
    ["spending-limit", "out of credits", "quota", "insufficient credit", NO_CREDITS].iter().any(|w| why.contains(w))
}

fn note(id: &str, failed: Option<&str>) {
    let Some(file) = notes_file().filter(|_| matches!(parse(id), Some(Maker::Plan { .. }))) else { return };
    let mut all = kept_notes();
    let changed = match failed {
        Some(why) if broke(why) => all.insert(id.into(), crate::context::now()) != Some(crate::context::now()),
        Some(_) => false,
        None => all.remove(id).is_some(),
    };
    if changed {
        _ = file.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(file, serde_json::to_string(&all).unwrap_or_default());
    }
}

pub fn told(made: &[PathBuf]) -> String {
    let list = made.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join("\n");
    format!("{list}\n{TOLD}")
}

pub fn reported(said: &str) -> Option<String> {
    let (list, _) = said.trim_end().split_once(TOLD).filter(|r| r.1.is_empty())?;
    let root = folder("x").parent()?.to_path_buf();
    let ours = |p: &PathBuf| p.starts_with(&root) && !p.components().any(|c| c == std::path::Component::ParentDir);
    let files: Vec<PathBuf> = list.lines().map(PathBuf::from).filter(ours).take(4).collect();
    let film = files.first().is_some_and(|f| has_ext(&f.to_string_lossy(), true));
    (!files.is_empty()).then(|| shown(&files, if film { "Video" } else { "Picture" }))
}

pub fn shown(made: &[PathBuf], prompt: &str) -> String {
    let alt: String = prompt.chars().filter(|c| !c.is_control() && !matches!(c, '[' | ']' | '\\' | '`' | '*' | '_' | '<' | '>' | '!')).take(120).collect();
    let link = |p: &PathBuf| p.display().to_string().replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('(', "%28").replace(')', "%29");
    made.iter().map(|p| format!("![{}]({})", alt.trim(), link(p))).collect::<Vec<_>>().join("\n\n")
}

struct Room {
    model: String,
    sid: String,
    seen: Option<PathBuf>,
}

fn request(room: &Room, params: &Value) -> (String, Option<PathBuf>, bool) {
    let blocks = params["prompt"].as_array().map(Vec::as_slice).unwrap_or_default();
    let words = blocks.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n");
    let given = blocks.iter().find(|b| b["type"] == "image").and_then(|b| crate::agents::attach::keep(b["data"].as_str()?, b["mimeType"].as_str()?));
    let must = given.is_some();
    (words, given.or_else(|| room.seen.clone()), must)
}

pub fn agent() -> i32 {
    let config = crate::config::Config::load();
    local::set_servers(&config.servers);
    let out = Arc::new(Mutex::new(io::stdout()));
    let say = move |v: Value| {
        let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
        _ = writeln!(o, "{v}").and_then(|()| o.flush());
    };
    let room = Arc::new(Mutex::new(Room { model: config.model.clone(), sid: String::new(), seen: None }));
    let mut stop = Stop::default();
    for line in io::stdin().lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let (id, params) = (v["id"].clone(), v["params"].clone());
        let done = |r: Value| json!({"jsonrpc": "2.0", "id": id, "result": r});
        match v["method"].as_str().unwrap_or_default() {
            "initialize" => say(done(json!({"protocolVersion": 1, "agentCapabilities": {"loadSession": true, "promptCapabilities": {"image": true}}}))),
            "session/new" => {
                let sid = crate::agents::driver::uuid();
                room.lock().unwrap().sid = sid.clone();
                say(done(json!({"sessionId": sid})));
            }
            "session/load" => {
                let sid = params["sessionId"].as_str().unwrap_or_default().to_string();
                let mut r = room.lock().unwrap();
                (r.seen, r.sid) = (latest(&folder(&sid)), sid);
                say(done(json!({})));
            }
            "session/set_model" => {
                let model = format!("{ID}:{}", params["modelId"].as_str().unwrap_or_default());
                match parse(&model) {
                    Some(_) => {
                        room.lock().unwrap().model = model;
                        say(done(json!({})));
                    }
                    None => say(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": "Nova does not know this image or video model"}})),
                }
            }
            "session/cancel" => stop.now(),
            "session/prompt" => {
                stop = Stop::default();
                let (say, room, stop) = (say.clone(), room.clone(), stop.clone());
                std::thread::spawn(move || {
                    let (model, sid, (words, from, must)) = {
                        let r = room.lock().unwrap();
                        (r.model.clone(), r.sid.clone(), request(&r, &params))
                    };
                    let update = |u: Value| say(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}}));
                    let call = crate::agents::driver::uuid();
                    let title = format!("Make it with {}", label(&model).unwrap_or_default());
                    update(json!({"sessionUpdate": "tool_call", "toolCallId": call, "kind": "other", "title": title, "status": "in_progress", "rawInput": {}}));
                    let into = folder(&sid);
                    let made = run(&model, &Ask { prompt: &words, from: from.as_deref(), must, into: &into }, &stop);
                    update(json!({"sessionUpdate": "tool_call_update", "toolCallId": call, "status": if made.is_ok() { "completed" } else { "failed" }, "content": []}));
                    let end = match made {
                        Ok(files) => {
                            update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": shown(&files, &words)}}));
                            if let Some(p) = files.into_iter().find(|p| has_ext(&p.to_string_lossy(), false)) {
                                room.lock().unwrap().seen = Some(p);
                            }
                            json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": "end_turn"}})
                        }
                        Err(_) if stop.asked() => json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": "cancelled"}}),
                        Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": e}}),
                    };
                    say(end);
                });
            }
            _ if !id.is_null() => say(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Not offered"}})),
            _ => {}
        }
    }
    stop.now();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_id_names_a_plan_or_a_server() {
        assert_eq!(parse("make:grok/video"), Some(Maker::Plan { provider: "grok".into(), video: true }));
        assert_eq!(parse("make:codex/video"), None, "Codex makes no video");
        let own = server_id("My box", "flows/a b");
        assert_eq!(parse(&own), Some(Maker::Server { server: "My box".into(), model: "flows/a b".into() }));
        assert_eq!((label(&own).as_deref(), label("make:antigravity/image").as_deref()), (Some("flows/a b (My box)"), Some("Antigravity image")));
        assert!(is(&own) && !is("maker") && acp::provider(&own).is_some_and(|p| p.0.id == ID));
        assert!(!acp::PROVIDERS.iter().any(|p| p.id == ID), "it is no provider to sign in to");
        assert!(plan_lacks(Some("free"), "make:codex/image") && !plan_lacks(Some("plus"), "make:codex/image") && !plan_lacks(Some("free"), "make:grok/image"));
    }

    #[test]
    fn only_providers_that_are_on_offer_their_tools() {
        let ids = |on: &[&str]| choices(&on.iter().map(|p| p.to_string()).collect::<Vec<_>>()).into_iter().map(|m| m.1).filter(|m| !m.contains('@')).collect::<Vec<_>>();
        assert_eq!(ids(&["grok", "kiro"]), ["make:grok/image", "make:grok/video"]);
        assert!(ids(&["kiro"]).is_empty());
        let have = [("Grok image · no credits left".to_string(), "make:grok/image".to_string()), ("Antigravity image".to_string(), "make:antigravity/image".to_string())];
        assert_eq!(pick(None, &have, "a picture").unwrap(), "make:antigravity/image", "one without credits is not the first choice");
        assert_eq!(pick(Some("Antigravity Image"), &have, "a picture").unwrap(), "make:antigravity/image");
        assert!(pick(Some("sora"), &have, "a picture").unwrap_err().contains("make:grok/image") && pick(None, &[], "a video").is_err());
    }

    #[test]
    fn only_media_tools_are_allowed_while_a_plan_works() {
        let ask = |tool: &str, title: &str, raw: Value| allowed(&json!({"tool_name": tool, "description": title, "input": raw, "nova_acp": {"raw": raw}}));
        assert!(ask("Tool", "image_gen", json!({"prompt": "a cat"})) && ask("Tool", "imagine: a cat", json!({"variant": "ImageGen"})));
        assert!(ask("Tool", "Run invoke_subagent", json!({"TypeName": "image-generator"})) && !ask("Tool", "Run invoke_subagent", json!({"TypeName": "coder"})));
        let own = std::env::temp_dir().join("start.png");
        let read = |path: &Path| reads(&json!({"tool_name": "Read", "input": {"file_path": path.display().to_string()}}), Some(&own));
        assert!(read(&own) && !read(&std::env::temp_dir().join("other.png")) && !reads(&json!({"tool_name": "Read", "input": {}}), Some(&own)));
        assert!(!ask("Bash", "image_gen", json!({"command": "rm x"})) && !ask("Tool", "imagine: x", json!({"CommandLine": "del x"})) && !ask("Edit", "a.txt", json!({})));
    }

    #[test]
    fn made_files_are_found_in_what_a_cli_says() {
        let root = std::env::temp_dir().join("nova made").join("a b.jpg");
        let file = root.display().to_string();
        let mut found = Vec::new();
        paths_in(&json!([{"input": {"Path": file}}, {"text": format!("Saved to `{file}`.")}, {"text": "see cat.png"}]), false, &mut found);
        assert_eq!(found, [root], "a relative name is no place Nova can trust");
    }

    #[test]
    fn a_finished_call_shows_its_file_but_only_from_novas_folder() {
        let file = folder("chat-1").join("1.png");
        let text = reported(&told(&[file.clone()])).unwrap();
        assert!(text.starts_with("![Picture](") && text.contains("made/chat-1/1.png"));
        assert_eq!(crate::ui::media::locate(text.split_once("](").unwrap().1.trim_end_matches(')'), Path::new("")).replace('\\', "/"), file.display().to_string().replace('\\', "/"));
        assert_eq!(reported(&told(&[std::env::temp_dir().join("secret.png")])), None);
        assert_eq!(reported(&told(&[folder("chat-1").join("..").join("..").join("x.png")])), None);
        assert_eq!(reported("The user already sees it"), None);
        assert_eq!(shown(&["/a/b (1).png".into()], "a [red] `cat`\nnow"), "![a red catnow](/a/b%20%281%29.png)");
    }

    #[test]
    fn a_workflow_gets_the_words_a_seed_and_the_picture() {
        let flow = filled(basic("x.safetensors"), "a red cat", 7, None).unwrap();
        assert_eq!((flow["2"]["inputs"]["text"].as_str(), flow["5"]["inputs"]["seed"].as_u64()), (Some("a red cat"), Some(7)));
        assert_eq!(flow["3"]["inputs"]["text"], "blurry, low quality, watermark", "the negative words stay");
        let marked = json!({"9": {"class_type": "Text", "inputs": {"text": "photo of {prompt}, 35mm"}}, "8": {"class_type": "LoadImage", "inputs": {"image": "old.png"}}});
        let out = filled(marked, "a dog", 1, Some("new.png")).unwrap();
        assert_eq!((out["9"]["inputs"]["text"].as_str(), out["8"]["inputs"]["image"].as_str()), (Some("photo of a dog, 35mm"), Some("new.png")));
        let through = json!({"1": {"class_type": "KSampler", "inputs": {"positive": ["2", 0]}}, "2": {"class_type": "FluxGuidance", "inputs": {"conditioning": ["3", 0]}}, "3": {"class_type": "CLIPTextEncode", "inputs": {"text": "old"}}});
        assert_eq!(filled(through, "new", 1, None).unwrap()["3"]["inputs"]["text"], "new");
        assert!(filled(json!({"1": {"class_type": "SaveImage", "inputs": {}}}), "x", 1, None).is_err());
    }

    #[test]
    fn comfyui_lists_workflows_in_api_format_and_checkpoints() {
        let get = |url: &str| -> Result<String, String> {
            Ok(match url.trim_start_matches("http://c") {
                "/system_stats" => json!({"system": {"os": "nt"}}),
                "/userdata?dir=workflows&recurse=true" => json!(["clips/walk.json", "drawn.json", "notes.txt"]),
                "/userdata/workflows%2Fclips%2Fwalk.json" => json!({"1": {"class_type": "SaveVideo", "inputs": {}}}),
                "/userdata/workflows%2Fdrawn.json" => json!({"nodes": [], "links": []}),
                "/object_info/CheckpointLoaderSimple" => json!({"CheckpointLoaderSimple": {"input": {"required": {"ckpt_name": [["sd.safetensors"], {}]}}}}),
                _ => return Err("Answered 404".into()),
            }
            .to_string())
        };
        assert_eq!(comfy("http://c", &get).unwrap(), [Media { name: "clips/walk".into(), video: true }, Media { name: "checkpoint/sd.safetensors".into(), video: false }]);
        assert_eq!(comfy("http://other", &get), None);
        assert_eq!(checkpoints(&json!({"CheckpointLoaderSimple": {"input": {"required": {"ckpt_name": ["COMBO", {"options": ["a", "b"]}]}}}})), ["a", "b"]);
        let done = json!({"outputs": {"7": {"images": [{"filename": "p.png", "subfolder": "", "type": "temp"}, {"filename": "v.mp4", "subfolder": "s", "type": "output"}], "animated": [true]}}});
        assert_eq!(outputs(&done, true), [("v.mp4".to_string(), "s".to_string(), "output".to_string())]);
    }

    #[test]
    fn image_models_leave_the_chat_list() {
        assert!(["flux.1-dev", "stabilityai/sdxl-turbo", "gpt-image-2", "sd-3.5"].iter().all(|m| draws(m)));
        assert!(!["qwen3.5:9b", "llama-4", "nomic-embed-image", "image-org/llama-4"].iter().any(|m| draws(m)));
    }
}
