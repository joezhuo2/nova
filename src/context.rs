use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ENV: &str = "NOVA_CONTEXT";
pub const HELPER: &str = "NOVA_CONTEXT_HELPER";
pub const HUMAN: &str = "human";
pub const CAP: usize = 280;
const OLD: u64 = 86_400;
const MOST: usize = 20;
const NEWS: &str = "context_news";
const NEWS_CHARS: usize = 6_000;
const NEWS_ORDER: [&str; 6] = ["blockers", "failed", "facts", "goal", "decisions", "tests"];
const PROJECT: &str = "project";
const SHARED: [&str; 3] = ["facts", "failed", "blockers"];
const REPLACED: &str = "a newer goal replaced it";
const SAME_GOAL: u64 = 600;
static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Mutex::default);

type Seen = HashMap<String, HashMap<String, bool>>;

const MEMBERS: &str = ".chats";
const SURE: [&str; 3] = ["high", "medium", "low"];
pub const KINDS: [(&str, &str); 6] = [
    ("goal", "Goal and what success looks like"),
    ("decisions", "Decisions"),
    ("facts", "Facts and constraints"),
    ("failed", "Tried and failed: do not retry"),
    ("tests", "To test"),
    ("blockers", "Blockers"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub at: Option<u64>,
    pub model: String,
    pub sure: Option<String>,
    pub text: String,
    pub retired: Option<String>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn iso(secs: u64) -> String {
    let (y, m, d) = crate::usage::civil((secs / 86_400) as i64);
    let t = secs % 86_400;
    format!("{y}-{m:02}-{d:02}T{:02}:{:02}Z", t / 3600, t / 60 % 60)
}

fn age(secs: u64) -> String {
    match secs {
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86_400),
    }
}

pub fn root(folder: &Path) -> PathBuf {
    folder.join(".nova").join("context")
}

pub fn project(folder: &Path) -> PathBuf {
    root(folder).join(PROJECT)
}

fn shared(dir: &Path) -> Option<PathBuf> {
    let all = dir.parent().filter(|p| p.ends_with("context"))?.join(PROJECT);
    all.is_dir().then_some(all)
}

pub fn file(dir: &Path, kind: &str) -> PathBuf {
    let home = shared(dir).filter(|_| SHARED.contains(&kind));
    home.as_deref().unwrap_or(dir).join(format!("{kind}.md"))
}

fn gather(dir: &Path) {
    let Some(all) = shared(dir).filter(|all| all != dir) else { return };
    for kind in SHARED {
        let own = dir.join(format!("{kind}.md"));
        let kept = Some(own.with_extension("md.moved")).filter(|k| !k.exists()).unwrap_or_else(|| own.with_extension(format!("{}.moved", now())));
        if !own.is_file() || fs::rename(&own, &kept).is_err() {
            continue;
        }
        let known = entries(&all, kind);
        let moved = fs::read_to_string(&kept).map_err(|e| e.to_string()).and_then(|text| {
            let new: Vec<&str> = text.lines().filter(|l| parse(l).is_some_and(|e| !known.iter().any(|k| k.text.eq_ignore_ascii_case(&e.text)))).collect();
            if new.is_empty() { Ok(()) } else { append(&all, kind, &new.join("\n")) }
        });
        if moved.is_err() {
            _ = fs::rename(&kept, &own);
        }
    }
}

pub fn line(e: &Entry) -> String {
    let head = match e.at {
        Some(at) => format!("{} {}{}: ", iso(at), e.model, e.sure.as_ref().map_or(String::new(), |s| format!(" {s}"))),
        None => String::new(),
    };
    match &e.retired {
        Some(why) => format!("- ~~{head}{}~~ retired {why}", e.text),
        None => format!("- {head}{}", e.text),
    }
}

pub fn parse(line: &str) -> Option<Entry> {
    let body = line.strip_prefix("- ")?.trim();
    let (body, retired) = match body.strip_prefix("~~").and_then(|r| r.split_once("~~")) {
        Some((inner, after)) => (inner, Some(after.trim().strip_prefix("retired").unwrap_or(after).trim().to_string())),
        None => (body, None),
    };
    let stamped = body.split_once(": ").and_then(|(head, text)| {
        let mut w = head.split(' ');
        let at = crate::agents::parse::instant(w.next()?)?;
        let (model, sure) = (w.next()?.to_string(), w.next().map(String::from));
        w.next().is_none().then(|| Entry { at: Some(at), model, sure, text: text.trim().into(), retired: retired.clone() })
    });
    let e = stamped.unwrap_or_else(|| Entry { at: None, model: HUMAN.into(), sure: None, text: body.trim().into(), retired });
    (!e.text.is_empty()).then_some(e)
}

pub fn entries(dir: &Path, kind: &str) -> Vec<Entry> {
    fs::read_to_string(file(dir, kind)).unwrap_or_default().lines().filter_map(parse).collect()
}

fn show(kind: &str, n: usize, e: &Entry, now: u64) -> String {
    let mut tag: Vec<String> = std::iter::once(e.model.clone()).chain(e.sure.clone()).chain(e.at.map(|t| age(now.saturating_sub(t)))).collect();
    if e.model != HUMAN && e.at.is_some_and(|t| now.saturating_sub(t) > OLD) {
        tag.push("old: confirm".into());
    }
    match &e.retired {
        Some(why) => format!("{kind}#{n} [RETIRED {why}; was {}] {}", tag.join(" "), e.text),
        None => format!("{kind}#{n} [{}] {}", tag.join(" "), e.text),
    }
}

fn known(kind: &str) -> Result<&'static str, String> {
    KINDS.iter().map(|k| k.0).find(|k| *k == kind.trim()).ok_or_else(|| format!("{kind} is not a kind: use {}", KINDS.map(|k| k.0).join(", ")))
}

fn squash(text: &str) -> String {
    text.replace("~~", "").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn model_name(model: &str) -> Result<String, String> {
    match squash(model).replace([' ', ':'], "-").to_lowercase() {
        m if m.is_empty() => Err("Give your model id, like claude-opus-5-5".into()),
        m if m == HUMAN => Err("human is kept for the user's own entries".into()),
        m => Ok(m),
    }
}

pub fn search(dir: &Path, query: &str, kind: Option<&str>, now: u64) -> Result<String, String> {
    let kind = kind.map(known).transpose()?;
    let words: Vec<String> = query.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 1).map(String::from).collect();
    let mut hits = Vec::new();
    for k in KINDS.iter().map(|k| k.0).filter(|k| kind.is_none_or(|x| x == *k)) {
        for (i, e) in entries(dir, k).into_iter().enumerate() {
            let hay = format!("{k} {}", e.text).to_lowercase();
            let score = words.iter().filter(|w| hay.contains(w.as_str())).count();
            if words.is_empty() || score > 0 {
                hits.push((score, k, i + 1, e));
            }
        }
    }
    hits.sort_by_key(|(score, _, _, e)| (e.retired.is_some(), e.model != HUMAN, Reverse(*score), Reverse(e.at.unwrap_or(0))));
    if hits.is_empty() {
        return Ok("No entries match. Kinds: goal, decisions, facts, failed, tests, blockers".into());
    }
    let more = hits.len().saturating_sub(MOST);
    let mut out: Vec<String> = hits.iter().take(MOST).map(|(_, k, n, e)| show(k, *n, e, now)).collect();
    if more > 0 {
        out.push(format!("{more} more: narrow the query"));
    }
    Ok(out.join("\n"))
}

fn read(dir: &Path, kind: &str, now: u64) -> Result<String, String> {
    let kind = known(kind)?;
    let list: Vec<String> = entries(dir, kind).iter().enumerate().map(|(i, e)| show(kind, i + 1, e, now)).collect();
    Ok(if list.is_empty() { format!("No {kind} entries yet") } else { list.join("\n") })
}

fn append(dir: &Path, kind: &str, line: &str) -> Result<(), String> {
    let path = file(dir, kind);
    let old = fs::read_to_string(&path).unwrap_or_default();
    let head = match old.as_str() {
        o if o.trim().is_empty() => format!("# {}\n\n", KINDS.iter().find(|k| k.0 == kind).map_or(kind, |k| k.1)),
        o if !o.ends_with('\n') => "\n".into(),
        _ => String::new(),
    };
    fs::create_dir_all(dir).and_then(|()| fs::OpenOptions::new().create(true).append(true).open(&path)?.write_all(format!("{head}{line}\n").as_bytes())).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

fn trim(text: &str) -> (String, bool) {
    let text = squash(text);
    match text.chars().count() > CAP {
        true => (format!("{}…", text.chars().take(CAP - 1).collect::<String>().trim_end()), true),
        false => (text, false),
    }
}

pub fn add(dir: &Path, kind: &str, text: &str, sure: &str, model: &str, now: u64) -> Result<String, String> {
    let kind = known(kind)?;
    let sure = SURE.iter().find(|s| **s == sure.trim()).ok_or("confidence must be high, medium or low")?;
    let model = model_name(model)?;
    let (text, long) = trim(text);
    if text.is_empty() {
        return Err("The entry is empty".into());
    }
    let list = entries(dir, kind);
    if let Some(i) = list.iter().position(|e| e.retired.is_none() && e.text.eq_ignore_ascii_case(&text)) {
        return Err(format!("Already recorded as {kind}#{}", i + 1));
    }
    append(dir, kind, &line(&Entry { at: Some(now), model, sure: Some(sure.to_string()), text, retired: None }))?;
    Ok(format!("Added {kind}#{}{}", list.len() + 1, if long { format!(", trimmed to {CAP} characters: write shorter") } else { String::new() }))
}

pub fn retire(dir: &Path, kind: &str, n: usize, reason: &str, model: &str, now: u64) -> Result<String, String> {
    let kind = known(kind)?;
    let (model, reason) = (model_name(model)?, squash(reason));
    if reason.is_empty() {
        return Err("Say why the entry is wrong".into());
    }
    let path = file(dir, kind);
    let text = fs::read_to_string(&path).map_err(|_| format!("There are no {kind} entries"))?;
    let (mut seen, mut done) = (0, Err(format!("There is no {kind}#{n}")));
    let lines: Vec<String> = text.lines().map(|l| match parse(l) {
        Some(mut e) => {
            seen += 1;
            if seen != n {
                return l.to_string();
            }
            if e.retired.is_some() {
                done = Err(format!("{kind}#{n} is already retired"));
                return l.to_string();
            }
            e.retired = Some(format!("{} {model}: {reason}", iso(now)));
            done = Ok(format!("Retired {kind}#{n}"));
            line(&e)
        }
        None => l.to_string(),
    }).collect();
    let said = done?;
    fs::write(&path, lines.join("\n") + "\n").map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(said)
}

fn renew(dir: &Path, model: &str, now: u64) -> usize {
    let past = |e: &Entry| e.retired.is_none() && e.model != HUMAN && e.at.is_some_and(|t| t + SAME_GOAL < now);
    let old: Vec<usize> = entries(dir, "goal").iter().enumerate().filter(|(_, e)| past(e)).map(|(i, _)| i + 1).collect();
    old.into_iter().filter(|n| retire(dir, "goal", *n, REPLACED, model, now).is_ok()).count()
}

pub fn by_human(old: &str, new: &str) -> String {
    human_edit(old, new, now())
}

fn human_edit(old: &str, new: &str, now: u64) -> String {
    let lines: Vec<String> = new.lines().map(|l| match parse(l).filter(|_| !old.lines().any(|o| o == l)) {
        Some(e) => line(&Entry { at: Some(now), model: HUMAN.into(), sure: None, ..e }),
        None => l.to_string(),
    }).collect();
    lines.join("\n") + if new.ends_with('\n') { "\n" } else { "" }
}

fn news(dir: &Path, seen: &mut Seen, args: &Value, now: u64) -> String {
    let s = |k: &str| args[k].as_str().unwrap_or_default();
    if s("event") == "PreCompact" {
        seen.remove(s("agent"));
        return "{}".into();
    }
    let first = !seen.contains_key(s("agent"));
    let seen = seen.entry(s("agent").into()).or_default();
    let asked = s("event") == "UserPromptSubmit";
    let (own, reason) = ([trim(s("text")).0, trim(s("correction")).0], squash(s("reason")));
    let mut fresh = Vec::new();
    for (k, kind) in NEWS_ORDER.into_iter().enumerate() {
        let mut rank = 0;
        let mut all: Vec<(usize, Entry)> = entries(dir, kind).into_iter().enumerate().rev().collect();
        all.sort_by_key(|(_, e)| Reverse(e.at));
        for (i, e) in &all {
            let key = |e: &Entry| format!("{kind} {}", line(e));
            match seen.get(&key(e)) {
                Some(true) => continue,
                Some(false) if !asked => continue,
                _ => {}
            }
            let wanted = match &e.retired {
                Some(why) => seen.get(&key(&Entry { retired: None, ..e.clone() })) == Some(&true) && !why.ends_with(REPLACED) && (reason.is_empty() || !why.ends_with(&reason)),
                None => !own.contains(&e.text),
            };
            if !wanted {
                seen.insert(key(e), true);
                continue;
            }
            rank += 1;
            fresh.push((if e.model == HUMAN { 0 } else { rank }, k, rank, key(e), show(kind, i + 1, e, now)));
        }
    }
    if fresh.is_empty() {
        return "{}".into();
    }
    fresh.sort_by_key(|f| (f.0, f.1, f.2));
    let mut room = NEWS_CHARS;
    let fits = fresh.iter().take_while(|f| room.checked_sub(f.4.chars().count() + 1).inspect(|left| room = *left).is_some()).count();
    for (i, f) in fresh.iter().enumerate() {
        seen.insert(f.3.clone(), i < fits);
    }
    let left: Vec<String> = NEWS_ORDER.iter().enumerate().map(|(k, kind)| (fresh[fits..].iter().filter(|f| f.1 == k).count(), kind)).filter(|(n, _)| *n > 0).map(|(n, kind)| format!("{n} {kind}")).collect();
    let more = if left.is_empty() { String::new() } else { format!("\nNot shown yet: {}. Use context_search", left.join(", ")) };
    fresh.truncate(fits);
    fresh.sort_by_key(|f| (f.1, f.2));
    let head = if first { "Shared memory so far, newest first in each kind:" } else { "New in the shared memory, or not shown to you before:" };
    let lines: Vec<&str> = fresh.iter().map(|f| f.4.as_str()).collect();
    json!({"hookSpecificOutput": {"hookEventName": s("event"), "additionalContext": format!("{head}\n{}{more}", lines.join("\n"))}}).to_string()
}

pub fn hooks(args: &mut Vec<String>) {
    let hook = |event: &str| {
        let input = json!({"event": event, "agent": "${agent_id}", "text": "${tool_input.text}", "correction": "${tool_input.correction}", "reason": "${tool_input.reason}"});
        json!([{"hooks": [{"type": "mcp_tool", "server": crate::calls::NAME, "tool": NEWS, "input": input, "timeout": 5}]}])
    };
    let hooks: serde_json::Map<String, Value> = ["UserPromptSubmit", "SubagentStart", "PostToolUse", "PreCompact"].into_iter().map(|e| (e.into(), hook(e))).collect();
    let at = args.iter().position(|a| a == "--settings").map(|i| i + 1).filter(|i| *i < args.len());
    let mut settings = at.and_then(|i| serde_json::from_str::<Value>(&args[i]).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
    settings["hooks"] = hooks.into();
    match at {
        Some(i) => args[i] = settings.to_string(),
        None => args.extend(["--settings".into(), settings.to_string()]),
    }
}

pub fn tidy(dir: &Path) -> Option<String> {
    let live = KINDS.iter().flat_map(|k| entries(dir, k.0)).filter(|e| e.retired.is_none()).count();
    (live > 0).then(|| {
        format!(
            "Now tidy the shared memory ({live} live entries): retire goals that are reached, what this chat's work made wrong or outdated and what only it needed, but never the user's entries. \
If no other chat is still working, also save what a future session would need where the user's instructions keep long-term notes; if they name no such place, skip that."
        )
    })
}

pub fn call(dir: &Path, tool: &str, args: &Value, now: u64) -> Result<String, String> {
    let s = |k: &str| args[k].as_str().unwrap_or_default();
    gather(dir);
    match tool {
        "context_search" => search(dir, s("query"), Some(s("kind")).filter(|k| !k.trim().is_empty()), now),
        "context_read" => read(dir, s("kind"), now),
        NEWS => Ok(news(dir, &mut SEEN.lock().unwrap_or_else(|e| e.into_inner()), args, now)),
        "context_add" => {
            let said = add(dir, s("kind"), s("text"), s("confidence"), s("model"), now)?;
            let old = if s("kind").trim() == "goal" && !helper() { renew(dir, &model_name(s("model"))?, now) } else { 0 };
            Ok(if old > 0 { format!("{said}; retired {old} earlier: {REPLACED}") } else { said })
        }
        "context_retire" => {
            let n = args["entry"].as_u64().or_else(|| s("entry").rsplit('#').next()?.trim().parse().ok()).ok_or("Give the entry number, the n in kind#n")?;
            let mut said = retire(dir, s("kind"), n as usize, s("reason"), s("model"), now)?;
            if !squash(s("correction")).is_empty() {
                let sure = Some(s("confidence")).filter(|c| SURE.contains(c)).unwrap_or("medium");
                said = format!("{said}; {}", add(dir, s("kind"), s("correction"), sure, s("model"), now)?);
            }
            Ok(said)
        }
        t => Err(format!("{t} is not a Nova tool")),
    }
}

fn helper() -> bool {
    std::env::var_os(HELPER).is_some()
}

pub fn guide(dir: &Path, pushed: bool) -> String {
    let goal = if helper() { "The goal belongs to the chat that started you: do not add one." } else { "If no goal fits this task, add one with what success means; it retires older goals." };
    let start = if pushed {
        format!("- Nova shows you these entries at the start, and new ones from other agents after your tool calls: do not read them again. {goal}")
    } else {
        format!("- Your first tool call is context_read goal. {goal}")
    };
    let hand = if pushed { "it sees these entries and can add its own" } else { "give it this folder, tell it to search first and record findings" };
    let all = if shared(dir).is_some() { "\n- Every chat in this project shares facts, failed and blockers." } else { "" };
    let others = dir.parent().map_or(String::new(), |p| p.display().to_string());
    format!(
        "Shared memory for this task, its subagents and later chats: {} (goal, decisions, facts, failed, tests, blockers .md). Use context_search, context_read, context_add, context_retire.\n\
{start}\n\
- Search before trying an approach; never retry a failed entry without new evidence.\n\
- Record decisions, facts, constraints, failures with why, tests and blockers as they happen. Terse.{all}\n\
- Confirm entries marked old before acting. Weigh by model and confidence; human entries win.\n\
- Retire wrong entries with a reason; never delete.\n\
- Before starting a subagent, record what you know; {hand}.\n\
- Other tasks: {others}.",
        dir.display()
    )
}

pub fn tools() -> Value {
    let text = |what: &str| json!({"type": "string", "description": what});
    let kinds = json!({"type": "string", "enum": KINDS.map(|k| k.0), "description": "goal, decisions, facts (and constraints), failed (tried and failed), tests (to test) or blockers"});
    let sure = json!({"type": "string", "enum": SURE, "description": "How sure you are"});
    let model = text("Your model id, like claude-opus-5-5");
    json!([
        {
            "name": "context_search",
            "description": "Search this task's shared memory. Returns matching entries, the user's and the best matches first, then newest, each with model, confidence and age. Empty query lists all.",
            "inputSchema": {"type": "object", "properties": {"query": text("Words to find"), "kind": kinds}, "required": ["query"]}
        },
        {
            "name": "context_read",
            "description": "Read every entry of one kind, oldest first.",
            "inputSchema": {"type": "object", "properties": {"kind": kinds}, "required": ["kind"]}
        },
        {
            "name": "context_add",
            "description": format!("Record one entry as soon as you learn or decide it. One terse line, no filler: Nova trims entries to {CAP} characters and stamps the time. A new goal retires the agents' older goals, so subagents add none."),
            "inputSchema": {"type": "object", "properties": {"kind": kinds, "text": text("The entry"), "confidence": sure, "model": model}, "required": ["kind", "text", "confidence", "model"]}
        },
        {
            "name": "context_retire",
            "description": "Strike a wrong or outdated entry. It stays visible with your reason; correction adds the right entry in its place.",
            "inputSchema": {"type": "object", "properties": {
                "kind": kinds,
                "entry": {"type": "integer", "minimum": 1, "description": "The n in kind#n"},
                "reason": text("Why it is wrong"),
                "model": model,
                "correction": text("The corrected entry, if any"),
                "confidence": sure
            }, "required": ["kind", "entry", "reason", "model"]}
        }
    ])
}

pub fn pick(on: bool, known: Option<PathBuf>, folder: &Path, from: Option<&str>) -> Option<PathBuf> {
    if !on {
        return None;
    }
    let id = crate::agents::driver::uuid();
    known.or_else(|| from.and_then(|f| find(folder, f))).or_else(|| Some(root(folder).join(format!("{}-{}", &iso(now())[..10], &id[..6]))))
}

pub fn find(folder: &Path, id: &str) -> Option<PathBuf> {
    let dirs = fs::read_dir(root(folder)).ok()?;
    dirs.flatten().map(|d| d.path()).find(|d| fs::read_to_string(d.join(MEMBERS)).is_ok_and(|t| t.lines().any(|l| l == id)))
}

pub fn join(dir: &Path, id: &str, projects: &[crate::config::Project]) -> std::io::Result<()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if !dir.exists() {
        fs::create_dir_all(dir)?;
        if let Some(folder) = dir.ancestors().nth(3) {
            exclude(folder);
        }
    }
    if let Some(p) = projects.iter().find(|p| dir.parent() == Some(&root(&p.folder))) {
        fs::create_dir_all(project(&p.folder))?;
        gather(dir);
    }
    let path = dir.join(MEMBERS);
    if !fs::read_to_string(&path).unwrap_or_default().lines().any(|l| l == id) {
        fs::OpenOptions::new().create(true).append(true).open(&path)?.write_all(format!("{id}\n").as_bytes())?;
    }
    Ok(())
}

fn git_dir(folder: &Path) -> Option<PathBuf> {
    let dot = folder.ancestors().map(|a| a.join(".git")).find(|g| g.exists())?;
    if dot.is_dir() {
        return Some(dot);
    }
    let own = PathBuf::from(fs::read_to_string(&dot).ok()?.trim().strip_prefix("gitdir:")?.trim());
    let own = if own.is_relative() { dot.parent()?.join(own) } else { own };
    Some(match fs::read_to_string(own.join("commondir")) {
        Ok(common) => own.join(common.trim()),
        Err(_) => own,
    })
}

fn exclude(folder: &Path) {
    let Some(path) = git_dir(folder).map(|g| g.join("info").join("exclude")) else { return };
    let text = fs::read_to_string(&path).unwrap_or_default();
    if text.lines().any(|l| l.trim() == ".nova/") {
        return;
    }
    let gap = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    _ = path.parent().map(fs::create_dir_all);
    _ = fs::OpenOptions::new().create(true).append(true).open(&path).and_then(|mut f| f.write_all(format!("{gap}.nova/\n").as_bytes()));
}

pub fn demo(folder: &Path) -> Option<PathBuf> {
    let dir = root(folder).join("rate-limiter");
    if dir.exists() {
        return Some(dir);
    }
    let t = now();
    let seed: [(&str, &str, u64, &str, &str); 7] = [
        ("goal", "claude-opus-5-5", 5400, "high", "Rate-limit the API per key with a token bucket. Done when tests/limits.rs passes and a refused request gets 429 with Retry-After."),
        ("decisions", "claude-opus-5-5", 4800, "high", "Bucket per API key in memory; no Redis."),
        ("facts", "claude-haiku-5-5", 4200, "medium", "Middleware order: auth runs before limits, so the key is known."),
        ("facts", "claude-haiku-5-5", 200_000, "low", "Clients read Retry-After in seconds, not a date."),
        ("failed", "claude-sonnet-5-5", 3000, "high", "A global Mutex around the buckets: p99 rose from 4 ms to 31 ms under load."),
        ("tests", "claude-opus-5-5", 1800, "medium", "Burst of 100 requests from one key: the 61st gets 429."),
        ("blockers", "claude-sonnet-5-5", 600, "medium", "Benchmark needs the staging key, which is not in env.txt."),
    ];
    for (kind, model, ago, sure, text) in seed {
        add(&dir, kind, text, sure, model, t - ago).ok()?;
    }
    retire(&dir, "facts", 2, "the spec allows either; both are parsed", "claude-opus-5-5", t - 100).ok()?;
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-context-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn entries_keep_their_stamp_through_a_write_and_a_read() {
        let e = Entry { at: Some(1_797_033_600 + 18_120), model: "claude-opus-5-5".into(), sure: Some("high".into()), text: "Use SQLite: Redis is not installed".into(), retired: None };
        assert_eq!(line(&e), "- 2026-12-12T05:02Z claude-opus-5-5 high: Use SQLite: Redis is not installed");
        assert_eq!(parse(&line(&e)), Some(e.clone()));
        let struck = Entry { retired: Some("2026-12-12T06:00Z claude-haiku-5-5: it is installed".into()), ..e };
        assert_eq!(parse(&line(&struck)), Some(struck));
        let typed = parse("- Ship it on Friday: QA signed off").unwrap();
        assert_eq!((typed.at, typed.model.as_str(), typed.text.as_str()), (None, HUMAN, "Ship it on Friday: QA signed off"), "a line without a stamp is the user's");
        assert_eq!(line(&typed), "- Ship it on Friday: QA signed off");
        assert!(parse("# Decisions").is_none() && parse("- ").is_none());
    }

    #[test]
    fn search_ranks_the_users_entries_then_matches_then_newest_and_trims_long_ones() {
        let dir = temp("search");
        let now = 2_000_000_000;
        add(&dir, "facts", "the cache is cold on start", "high", "claude-haiku-5-5", now - 100).unwrap();
        add(&dir, "facts", "the cache key holds the user id", "medium", "Claude Opus 5.5", now - 50).unwrap();
        add(&dir, "decisions", "cache in memory", "high", "claude-opus-5-5", now - 200_000).unwrap();
        fs::write(file(&dir, "goal"), "# Goal\n\n- Make the cache key safe\n").unwrap();
        let found = search(&dir, "cache key", None, now).unwrap();
        let order: Vec<&str> = found.lines().map(|l| l.split(' ').next().unwrap()).collect();
        assert_eq!(order, ["goal#1", "facts#2", "facts#1", "decisions#1"], "the user's first, then two words before one, then newest");
        assert!(found.contains("facts#2 [claude-opus-5.5 medium ") && found.contains("old: confirm"), "{found}");
        assert!(search(&dir, "", Some("facts"), now).unwrap().lines().count() == 2 && search(&dir, "x", Some("notes"), now).is_err());
        let said = add(&dir, "tests", &"word ".repeat(100), "low", "m", now).unwrap();
        assert!(said.contains("trimmed") && entries(&dir, "tests")[0].text.chars().count() == CAP);
        assert!(add(&dir, "facts", "The cache is cold  on start", "high", "m", now).unwrap_err().contains("facts#1"), "no duplicates");
        assert!(add(&dir, "facts", "x", "sure", "m", now).is_err() && add(&dir, "facts", "x", "high", "Human", now).is_err() && add(&dir, "facts", " ", "high", "m", now).is_err());
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_retired_entry_stays_visible_with_its_reason_and_a_correction() {
        let dir = temp("retire");
        let now = 2_000_000_000;
        add(&dir, "facts", "Redis is installed", "low", "claude-haiku-5-5", now).unwrap();
        let args = json!({"kind": "facts", "entry": 1, "reason": "redis-cli is missing", "model": "claude-opus-5-5", "correction": "Redis is not installed", "confidence": "high"});
        assert_eq!(call(&dir, "context_retire", &args, now).unwrap(), "Retired facts#1; Added facts#2");
        let all = entries(&dir, "facts");
        assert_eq!(all.len(), 2);
        assert!(all[0].retired.as_deref().is_some_and(|r| r.ends_with("claude-opus-5-5: redis-cli is missing")) && all[0].text == "Redis is installed");
        let found = search(&dir, "redis", None, now).unwrap();
        assert!(found.starts_with("facts#2 [claude-opus-5-5 high") && found.contains("facts#1 [RETIRED"), "{found}");
        assert!(retire(&dir, "facts", 1, "again", "m", now).unwrap_err().contains("already"));
        assert!(retire(&dir, "facts", 9, "why", "m", now).is_err());
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_agent_hears_every_entry_once_and_never_its_own() {
        let dir = temp("news");
        let mut seen = Seen::new();
        let now = 2_000_000_000;
        let mut hear = |agent: &str, event: &str, more: Value| {
            let mut args = json!({"event": event, "agent": agent});
            args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            let said: Value = serde_json::from_str(&news(&dir, &mut seen, &args, now)).unwrap();
            let out = &said["hookSpecificOutput"];
            assert!(out.is_null() || out["hookEventName"] == event);
            out["additionalContext"].as_str().unwrap_or_default().to_string()
        };
        assert_eq!(hear("", "UserPromptSubmit", json!({})), "", "an empty memory says nothing");
        add(&dir, "goal", "Ship it", "high", "m", now).unwrap();
        assert_eq!(hear("", "PostToolUse", json!({"text": " Ship  it "})), "", "an agent's own entry is not news to it");
        add(&dir, "facts", "Port 80 is taken", "high", "m", now).unwrap();
        add(&dir, "decisions", "Use port 81", "high", "m", now).unwrap();
        let start = hear("sub", "SubagentStart", json!({}));
        assert_eq!(start.lines().map(|l| l.split(' ').next().unwrap()).collect::<Vec<_>>(), ["Shared", "facts#1", "goal#1", "decisions#1"], "{start}");
        assert!(hear("", "PostToolUse", json!({})).starts_with("New in the shared memory") && hear("", "PostToolUse", json!({})).is_empty());
        retire(&dir, "facts", 1, "it is free", "m", now).unwrap();
        assert!(hear("sub", "PostToolUse", json!({"reason": "it is free"})).is_empty());
        assert!(hear("", "PostToolUse", json!({})).contains("facts#1 [RETIRED"));
        assert!(!hear("late", "SubagentStart", json!({})).contains("RETIRED"), "a new agent is spared what was retired before it came");
        assert!(hear("", "PreCompact", json!({})).is_empty() && hear("", "PostToolUse", json!({})).contains("goal#1"), "a compacted chat hears it all again");
        for n in 0..60 {
            add(&dir, "facts", &format!("{n} {}", "word ".repeat(60)), "low", "m", now).unwrap();
        }
        let long = hear("", "PostToolUse", json!({}));
        assert!(long.chars().count() < NEWS_CHARS + 120 && long.contains("facts#61") && long.ends_with(" facts. Use context_search"), "{long}");
        assert!(hear("", "PostToolUse", json!({})).is_empty(), "what did not fit waits for the user's next message");
        let next = hear("", "UserPromptSubmit", json!({}));
        assert!(next.starts_with("New in the shared memory") && !next.contains("facts#61 "), "{next}");
        let heard = long.lines().chain(next.lines()).filter(|l| l.starts_with("facts#")).collect::<std::collections::HashSet<_>>();
        assert_eq!(heard.len(), long.lines().chain(next.lines()).filter(|l| l.starts_with("facts#")).count(), "nothing is told twice");
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_full_memory_still_shows_every_kind_and_the_users_entries() {
        let dir = temp("full");
        let now = 2_000_000_000;
        fs::create_dir_all(&dir).unwrap();
        fs::write(file(&dir, "decisions"), "# Decisions\n\n- Never push to main\n").unwrap();
        for n in 0..40 {
            for kind in ["goal", "decisions", "facts"] {
                add(&dir, kind, &format!("{kind} {n} {}", "word ".repeat(50)), "high", "m", now + n).unwrap();
            }
        }
        for kind in ["failed", "blockers", "tests"] {
            add(&dir, kind, "Defender blocks debug builds", "high", "m", now).unwrap();
        }
        let said = news(&dir, &mut Seen::new(), &json!({"event": "SubagentStart", "agent": "a"}), now);
        let said = serde_json::from_str::<Value>(&said).unwrap()["hookSpecificOutput"]["additionalContext"].as_str().unwrap().to_string();
        for want in ["blockers#1", "failed#1", "tests#1", "facts#40", "goal#40", "decisions#41", "decisions#1 [human] Never push to main"] {
            assert!(said.contains(want), "{want} is missing: {said}");
        }
        add(&dir, "facts", "moved here from an older chat", "high", "m", now - 90_000).unwrap();
        let later: Value = serde_json::from_str(&news(&dir, &mut Seen::new(), &json!({"event": "SubagentStart", "agent": "b"}), now)).unwrap();
        assert!(!later["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains("facts#41"), "newest by time, not by place in the file");
        assert!(said.lines().nth(1).unwrap().starts_with("blockers#1") && said.contains("Not shown yet: "));
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn chats_of_a_project_share_facts_failures_and_blockers_but_not_goals() {
        let folder = temp("shared");
        let projects = [crate::config::Project { folder: folder.clone(), ..Default::default() }];
        let (a, b, lead) = (root(&folder).join("task-a"), root(&folder).join("task-b"), project(&folder));
        add(&a, "facts", "Port 80 is taken", "high", "m", 1).unwrap();
        add(&a, "facts", "Known to all", "high", "m", 1).unwrap();
        retire(&a, "facts", 1, "it is free", "m", 2).unwrap();
        fs::write(a.join("failed.md"), "a note of mine\n- Redis\n").unwrap();
        add(&lead, "facts", "known to all", "high", "m", 1).unwrap();
        fs::remove_dir_all(&lead).unwrap();
        assert!(entries(&b, "facts").is_empty(), "nothing is shared outside a project");
        join(&a, "chat-1", &[]).unwrap();
        assert!(!lead.exists());
        add(&lead, "facts", "known to all", "high", "m", 1).unwrap();
        join(&a, "chat-1", &projects).unwrap();
        join(&b, "chat-2", &projects).unwrap();
        assert_eq!(entries(&b, "facts").iter().map(|e| (e.text.as_str(), e.retired.is_some())).collect::<Vec<_>>(), [("known to all", false), ("Port 80 is taken", true)], "moved once, as they were");
        assert_eq!((entries(&b, "failed")[0].text.as_str(), entries(&b, "failed")[0].model.as_str()), ("Redis", HUMAN));
        assert!(fs::read_to_string(a.join("failed.md.moved")).unwrap().contains("a note of mine") && !a.join("failed.md").exists(), "the old file is kept");
        fs::write(a.join("failed.md"), "- Postgres\n").unwrap();
        join(&a, "chat-1", &projects).unwrap();
        assert!(entries(&b, "failed").len() == 2 && fs::read_to_string(a.join("failed.md.moved")).unwrap().contains("a note of mine"), "a later move keeps the first copy");
        let say = |dir: &Path, kind: &str, text: &str| call(dir, "context_add", &json!({"kind": kind, "text": text, "confidence": "high", "model": "m"}), 3).unwrap();
        say(&b, "blockers", "No staging key");
        say(&b, "goal", "Ship b");
        assert_eq!((entries(&a, "blockers").len(), entries(&lead, "blockers").len()), (1, 1));
        assert!(entries(&a, "goal").is_empty() && entries(&lead, "goal").is_empty() && entries(&b, "goal").len() == 1);
        assert!(guide(&a, true).contains("Every chat in this project shares") && !guide(&temp("alone"), true).contains("Every chat"));
        _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_new_goal_retires_the_agents_older_ones_and_never_the_users() {
        let dir = temp("goals");
        let now = 2_000_000_000;
        fs::create_dir_all(&dir).unwrap();
        fs::write(file(&dir, "goal"), "# Goal\n\n- Keep it small\n- 2026-12-12T05:02Z human: Ship by Friday\n").unwrap();
        add(&dir, "goal", "Build 1", "high", "m", now - 90_000).unwrap();
        add(&dir, "goal", "Build 2, part one", "high", "m", now - 60).unwrap();
        let said = call(&dir, "context_add", &json!({"kind": "goal", "text": "Build 2, part two", "confidence": "high", "model": "m"}), now).unwrap();
        assert_eq!(said, format!("Added goal#5; retired 1 earlier: {REPLACED}"));
        let left: Vec<String> = entries(&dir, "goal").into_iter().filter(|e| e.retired.is_none()).map(|e| e.text).collect();
        assert_eq!(left, ["Keep it small", "Ship by Friday", "Build 2, part one", "Build 2, part two"]);
        assert!(fs::read_to_string(file(&dir, "goal")).unwrap().contains("Build 1~~ retired"), "marked, not deleted");
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hooks_join_the_settings_a_launch_already_has() {
        let mut args = vec!["--settings".to_string(), r#"{"fastMode":true}"#.to_string(), "--chrome".into()];
        hooks(&mut args);
        let v: Value = serde_json::from_str(&args[1]).unwrap();
        assert!(args.len() == 3 && v["fastMode"] == true && v["hooks"]["PostToolUse"][0]["hooks"][0]["tool"] == NEWS);
        let mut bare = vec!["--chrome".to_string()];
        hooks(&mut bare);
        assert!(bare.len() == 3 && bare[1] == "--settings");
    }

    #[test]
    fn tidying_is_asked_only_while_entries_are_live() {
        let dir = temp("tidy");
        assert_eq!(tidy(&dir), None);
        add(&dir, "facts", "Port 80 is taken", "high", "m", 1).unwrap();
        assert!(tidy(&dir).unwrap().contains("1 live"));
        retire(&dir, "facts", 1, "no", "m", 2).unwrap();
        assert_eq!(tidy(&dir), None);
        _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_users_edits_are_stamped_as_theirs_and_untouched_lines_stay() {
        let old = "# Decisions\n\n- 2026-12-12T05:02Z claude-opus-5-5 high: Use Redis\n- 2026-12-12T05:03Z claude-opus-5-5 low: Port 8080\n";
        let new = "# Decisions\n\n- 2026-12-12T05:02Z claude-opus-5-5 high: Use SQLite\n- 2026-12-12T05:03Z claude-opus-5-5 low: Port 8080\n- Keep the API stable\n";
        let out = human_edit(old, new, 1_797_033_600);
        assert_eq!(out, "# Decisions\n\n- 2026-12-12T00:00Z human: Use SQLite\n- 2026-12-12T05:03Z claude-opus-5-5 low: Port 8080\n- 2026-12-12T00:00Z human: Keep the API stable\n");
    }

    #[test]
    fn the_first_context_folder_in_a_repo_adds_one_exclude_line_and_finds_its_chats() {
        let repo = temp("repo");
        fs::create_dir_all(repo.join(".git").join("info")).unwrap();
        fs::write(repo.join(".git").join("info").join("exclude"), "# git ls-files\n*.log").unwrap();
        let a = pick(true, None, &repo, None).unwrap();
        assert!(a.starts_with(root(&repo)) && !a.exists(), "picking writes nothing");
        join(&a, "chat-1", &[]).unwrap();
        join(&a, "chat-1", &[]).unwrap();
        let b = pick(true, None, &repo, None).unwrap();
        join(&b, "chat-2", &[]).unwrap();
        assert_eq!(fs::read_to_string(repo.join(".git").join("info").join("exclude")).unwrap(), "# git ls-files\n*.log\n.nova/\n");
        assert_eq!(fs::read_to_string(a.join(MEMBERS)).unwrap(), "chat-1\n");
        assert_eq!(pick(true, None, &repo, Some("chat-2")), Some(b.clone()), "a resumed chat finds its task again");
        assert_eq!(pick(true, Some(a.clone()), &repo, Some("chat-2")), Some(a));
        let tree = temp("worktree");
        fs::create_dir_all(repo.join(".git").join("worktrees").join("w")).unwrap();
        fs::write(repo.join(".git").join("worktrees").join("w").join("commondir"), "../..\n").unwrap();
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join(".git"), format!("gitdir: {}\n", repo.join(".git").join("worktrees").join("w").display())).unwrap();
        fs::write(repo.join(".git").join("info").join("exclude"), "").unwrap();
        join(&pick(true, None, &tree, None).unwrap(), "chat-3", &[]).unwrap();
        assert_eq!(fs::read_to_string(repo.join(".git").join("info").join("exclude")).unwrap(), ".nova/\n", "a worktree writes the main repo's exclude");
        _ = (fs::remove_dir_all(&repo), fs::remove_dir_all(&tree));
    }

    #[test]
    fn shared_memory_is_off_by_default_and_off_writes_nothing() {
        let folder = temp("off");
        fs::create_dir_all(folder.join(".git")).unwrap();
        assert!(!crate::config::Config::default().shared_memory);
        assert_eq!(pick(false, Some(folder.join("x")), &folder, Some("chat")), None);
        assert!(!folder.join(".nova").exists() && !folder.join(".git").join("info").exists());
        _ = fs::remove_dir_all(&folder);
    }
}
