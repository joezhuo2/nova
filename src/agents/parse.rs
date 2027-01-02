use crate::util::text;
use super::diff::{self, Hunk};
use super::{AgentEvent, By, Credits, Mail, Message, Permission, Run, RunAgent, Source, Status, Step, Todo, Usage, Window};
use serde_json::{Value, json};

pub const COMPACTING: &str = "Compacting the conversation…";

fn marker(text: String) -> AgentEvent {
    AgentEvent::Text(Message { text, marker: true, ..Default::default() })
}

pub(super) fn main_arg(input: &Value) -> String {
    if let Some(path) = input["file_path"].as_str().or(input["notebook_path"].as_str()) {
        return path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
    }
    let arg = ["command", "pattern", "description", "query", "url", "skill", "prompt"].iter().find_map(|k| input[*k].as_str());
    arg.and_then(|a| a.lines().next()).unwrap_or_default().chars().take(80).collect()
}

pub(super) const WHOLE: usize = 8_000;
const IN_DIFF: [&str; 5] = ["old_string", "new_string", "content", "edits", "new_source"];

pub(super) fn whole_call(input: &Value) -> String {
    let main = ["file_path", "notebook_path", "command", "pattern", "description", "query", "url", "skill", "prompt"].into_iter().find(|k| input[*k].is_string());
    let said = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    let rest = input.as_object().into_iter().flatten().filter(|(k, v)| Some(k.as_str()) != main && !IN_DIFF.contains(&k.as_str()) && !v.is_null() && *v != "");
    let lines: Vec<String> = main.map(|k| said(&input[k]).trim_end().to_string()).into_iter().chain(rest.map(|(k, v)| format!("{k}: {}", said(v)))).collect();
    let all = lines.join("\n");
    let short = match all.char_indices().nth(WHOLE) {
        Some((at, _)) => format!("{}…", &all[..at]),
        None => all,
    };
    if short == main_arg(input) { String::new() } else { short }
}

fn patch(result: &Value) -> Vec<Hunk> {
    if let (Some(old), Some(new)) = (result["oldText"].as_str(), result["newText"].as_str()) {
        return diff::hunks(old, new);
    }
    let hunks = result["structuredPatch"].as_array().map(Vec::as_slice).unwrap_or_default();
    if hunks.is_empty() {
        return result["content"].as_str().map_or(Vec::new(), |c| diff::hunks("", c));
    }
    let start = |h: &Value, k: &str| h[k].as_u64().unwrap_or(1) as u32;
    let lines = |h: &Value| h["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(Into::into)).collect();
    hunks.iter().map(|h| Hunk { old_start: start(h, "oldStart"), new_start: start(h, "newStart"), lines: lines(h) }).collect()
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let start = text.find(&open)? + open.len();
    Some(text[start..start + text[start..].find(&close)?].trim())
}

fn explain(error: &str) -> Option<&'static str> {
    Some(match error {
        "authentication_failed" => "**Signed out of Claude.** Sign in with the person button on the bar, then send your message again.",
        "oauth_org_not_allowed" => "**This sign-in is not allowed by the organization.** Run `claude /login` with another account.",
        "account_on_hold" => "**The account is on hold.** Check claude.ai for the reason.",
        "billing_error" => "**There is a billing problem on the account.** Check the billing settings on claude.ai.",
        "cloud_credential_error" => "**Could not load cloud credentials.** Sign in to AWS or Google Cloud again on this machine.",
        "local_server" => "**The local model server did not answer this turn.** Its own message is in this chat; a key it asks for is set in Settings, under Providers.",
        "model_not_found" => "**This model is not available to the account.** Pick another model from the bar.",
        _ => return None,
    })
}

pub fn refusal(line: &Value) -> Option<String> {
    let said: Vec<&str> = line["errors"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    (line["type"] == "result" && line["num_turns"] == 0 && !said.is_empty()).then(|| said.join(" "))
}

fn blocked(content: &str) -> Option<String> {
    let (hook, reason) = content.split_once(" hook error: ")?;
    let (event, tool) = hook.split_once(':').filter(|(e, _)| !e.contains(' '))?;
    let reason = reason.strip_prefix('[').and_then(|r| r.split_once("]: ")).map_or(reason, |r| r.1).trim();
    Some(format!("**{event} hook blocked** `{tool}`: {reason}"))
}

pub(super) fn browser_away(tool: &str, said: &str) -> Option<&'static str> {
    let away = said.starts_with("Browser extension is not connected") || said.starts_with("No browsers are connected") || (tool == "list_connected_browsers" && said.trim() == "[]");
    away.then_some(match said.contains("third-party provider") {
        true => "**Claude in Chrome does not work in this chat:** it needs a claude.ai sign-in, and this chat runs through another provider.",
        false => "**Chrome is not connected.** Open Chrome in the profile that has the Claude extension, and sign in to the extension with the same claude.ai account and organization as Claude Code. **Connect Chrome** in this chat's ⋯ menu opens the extension's page. Then send your message again.",
    })
}

pub(super) fn typed(content: &Value) -> Option<&str> {
    match content {
        Value::String(s) => Some(s),
        Value::Array(b) if b.iter().any(|b| b["type"] == "image" || b["type"] == "document") => b.iter().find(|b| b["type"] == "text")?["text"].as_str(),
        _ => None,
    }
}

pub(super) fn from_afar(line: &Value) -> Option<Message> {
    let queued = line["type"] == "attachment" && line["attachment"]["type"] == "queued_command";
    let (origin, content, id) = match queued {
        true => (&line["attachment"]["origin"], &line["attachment"]["prompt"], &line["attachment"]["source_uuid"]),
        false => (&line["origin"], &line["message"]["content"], &line["uuid"]),
    };
    if origin["kind"] != "human" || line["isMeta"] == true || !(queued || line["type"] == "user") {
        return None;
    }
    let text = content.as_str().or_else(|| content.as_array()?.iter().find_map(|b| b["text"].as_str())).map(tidy).filter(|t| !t.is_empty())?;
    Some(Message { user: true, text, id: id.as_str().map(Into::into), at: line["timestamp"].as_str().and_then(instant).unwrap_or(0), ..Default::default() })
}

fn handed(text: &str) -> Option<String> {
    let (_, body) = text.trim_start().strip_prefix('<')?.split_once('>')?;
    let body = body.split("</agent-message>").next()?.split("</cross-session-message>").next()?;
    let body = body.split_once("The report follows:\n").map_or(body, |b| b.1);
    Some(body.lines().map(|l| l.strip_prefix("  ").unwrap_or(l)).collect::<Vec<_>>().join("\n").trim().to_string()).filter(|s| !s.is_empty())
}

pub(super) fn tidy(text: &str) -> String {
    let text = crate::roles::typed(text);
    if let Some(shown) = super::relay::shown(text) {
        return shown;
    }
    if let Some(said) = text.strip_prefix("Another Claude session sent a message:").and_then(handed) {
        return said;
    }
    if text.contains("<task-notification>") {
        return format!("Background task: {}", tag(text, "summary").or(tag(text, "status")).unwrap_or("finished"));
    }
    if let Some(name) = tag(text, "command-name") {
        return format!("{name} {}", tag(text, "command-args").unwrap_or_default()).trim().to_string();
    }
    if let Some(out) = tag(text, "local-command-stdout") {
        return out.to_string();
    }
    let mut text = text.to_string();
    while let (Some(a), Some(b)) = (text.find("<system-reminder>"), text.find("</system-reminder>")) {
        if b < a {
            break;
        }
        text.replace_range(a..b + "</system-reminder>".len(), "");
    }
    text.trim().to_string()
}

fn state(s: &str) -> String {
    match s {
        "done" | "completed" | "success" => "done",
        "error" | "failed" | "killed" | "stopped" | "cancelled" | "skipped" => "failed",
        "queued" | "pending" | "waiting" => "waiting",
        _ => "running",
    }
    .into()
}

fn progress(list: &Value) -> (Vec<String>, Vec<RunAgent>) {
    let items = list.as_array().map(Vec::as_slice).unwrap_or_default();
    let phases = items.iter().filter(|i| i["type"] == "workflow_phase").map(|i| text(&i["title"])).collect();
    let agent = |i: &Value| RunAgent {
        id: i["agentId"].as_str().map_or_else(|| format!("#{}", i["index"]), String::from),
        label: text(&i["label"]),
        phase: text(&i["phaseTitle"]),
        state: state(i["state"].as_str().unwrap_or_default()),
        model: text(&i["model"]),
    };
    (phases, items.iter().filter(|i| i["type"] == "workflow_agent").map(agent).collect())
}

fn quoted(after_key: &str) -> Option<&str> {
    let s = after_key.trim_start().strip_prefix(':')?.trim_start();
    let q = s.chars().next().filter(|c| matches!(c, '\'' | '"' | '`'))?;
    s[1..].split(q).next()
}

// a Workflow script opens with `export const meta = {...}`, a plain literal naming the run and its phases
fn meta(script: &str) -> (String, Vec<String>) {
    let Some(start) = script.find("meta").and_then(|at| script[at..].find('{').map(|b| at + b)) else { return Default::default() };
    let mut depth = 0;
    let end = script[start..].char_indices().find_map(|(i, c)| {
        depth += (c == '{') as i32 - (c == '}') as i32;
        (depth == 0).then_some(start + i)
    });
    let m = &script[start..end.unwrap_or(script.len())];
    let name = m.match_indices("name").find_map(|(i, _)| quoted(&m[i + 4..])).unwrap_or_default().to_string();
    let phases = m.find("phases").map_or(Vec::new(), |i| {
        let list = &m[i..i + m[i..].find(']').unwrap_or(m.len() - i)];
        list.match_indices("title").filter_map(|(k, _)| quoted(&list[k + 5..])).map(String::from).collect()
    });
    (name, phases)
}

fn teammates(text: &str) -> Vec<Mail> {
    let said = |head: &str, body: &str| {
        let attr = |k: &str| head.split(&format!("{k}=\"")).nth(1).and_then(|v| v.split('"').next()).unwrap_or_default().to_string();
        let body = body.trim();
        let said = match serde_json::from_str::<Value>(body) {
            Ok(v) if v["type"].is_string() => v["type"].as_str().unwrap_or_default().replace('_', " "),
            _ if body.is_empty() => attr("summary"),
            _ => body.to_string(),
        };
        Mail { from: attr("teammate_id"), to: String::new(), text: said, at: 0 }
    };
    let blocks = text.split("<teammate-message").skip(1);
    blocks.filter_map(|b| b.split_once('>')).map(|(head, rest)| said(head, rest.split("</teammate-message>").next().unwrap_or_default())).collect()
}

pub fn journal(run: &str, line: &Value) -> Option<AgentEvent> {
    let state = match line["type"].as_str()? {
        "started" => "running",
        "result" => "done",
        _ => return None,
    };
    let agent = RunAgent { id: text(&line["agentId"]), label: text(&line["label"]), phase: text(&line["phase"]), state: state.into(), model: String::new() };
    Some(AgentEvent::Run(Run { run: run.into(), agents: vec![agent], ..Default::default() }))
}

pub fn run_file(v: &Value) -> AgentEvent {
    let (phases, agents) = progress(&v["workflowProgress"]);
    let phases = if phases.is_empty() { v["phases"].as_array().into_iter().flatten().map(|p| text(&p["title"])).collect() } else { phases };
    AgentEvent::Run(Run { call: String::new(), id: text(&v["taskId"]), run: text(&v["runId"]), name: text(&v["workflowName"]), state: state(v["status"].as_str().unwrap_or("done")), phases, agents })
}

fn window(v: &Value) -> Option<Window> {
    Some(Window { used: v["utilization"].as_f64()?, resets_at: v["resetsAt"].as_u64()? })
}

pub fn instant(iso: &str) -> Option<u64> {
    let (date, time) = iso.split_once('T')?;
    let mut d = date.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let (clock, zone) = time.split_at(time.find(['Z', '+', '-']).unwrap_or(time.len()));
    let mut c = clock.split(':');
    let (h, mi) = (c.next()?.parse::<i64>().ok()?, c.next()?.parse::<i64>().ok()?);
    let s = c.next().map_or(Some(0.0), |s| s.parse::<f64>().ok())? as i64;
    let offset = match zone.strip_prefix('+').map(|z| (1, z)).or(zone.strip_prefix('-').map(|z| (-1, z))) {
        Some((sign, z)) => {
            let digits: String = z.chars().filter(char::is_ascii_digit).collect();
            sign * (digits.get(..2)?.parse::<i64>().ok()? * 3600 + digits.get(2..4).and_then(|m| m.parse::<i64>().ok()).unwrap_or(0) * 60)
        }
        None => 0,
    };
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + s - offset).ok()
}

fn plan_window(v: &Value) -> Option<Window> {
    Some(Window { used: v["utilization"].as_f64()? / 100.0, resets_at: v["resets_at"].as_str().and_then(instant).unwrap_or(0) })
}

/// Plan usage from the answer to a `get_usage` control request: 5h, 7d, the Fable window and extra-usage credits.
fn plan(line: &Value) -> Option<Usage> {
    let r = &line["response"]["response"]["rate_limits"];
    let fable = r["model_scoped"].as_array().and_then(|l| l.iter().find(|m| m["display_name"].as_str().is_some_and(|n| n.contains("Fable")))).and_then(plan_window);
    let x = &r["extra_usage"];
    let credits = x["used_credits"].as_f64().filter(|_| x["is_enabled"] == true).map(|used| Credits {
        used: used / 100.0,
        limit: x["monthly_limit"].as_f64().map(|l| l / 100.0),
        usd: x["currency"].as_str().is_none_or(|c| c == "USD"),
    });
    Some(Usage { five_hour: plan_window(&r["five_hour"])?, seven_day: plan_window(&r["seven_day"])?, fable, credits })
}

pub fn save_usage(u: &Usage) -> Value {
    let w = |w: Window| json!({"utilization": w.used, "resetsAt": w.resets_at});
    let credits = u.credits.map(|c| json!({"used": c.used, "limit": c.limit, "usd": c.usd}));
    json!({"five_hour": w(u.five_hour), "seven_day": w(u.seven_day), "fable": u.fable.map(w), "credits": credits})
}

pub fn load_usage(v: &Value) -> Option<Usage> {
    let c = &v["credits"];
    let credits = c["used"].as_f64().map(|used| Credits { used, limit: c["limit"].as_f64(), usd: c["usd"] != false });
    Some(Usage { five_hour: window(&v["five_hour"])?, seven_day: window(&v["seven_day"])?, fable: window(&v["fable"]), credits })
}

/// Slash commands with their descriptions, from the answer to an `initialize` control request.
pub fn commands(line: &Value) -> Option<Vec<(String, String)>> {
    let list = match line["type"].as_str() {
        Some("control_response") => line["response"]["response"]["commands"].as_array(),
        Some("system") if line["subtype"] == "commands_changed" => line["commands"].as_array(),
        _ => None,
    }?;
    let named = list.iter().filter_map(|c| {
        let name = c["name"].as_str().filter(|n| n.len() <= 120 && !n.contains(char::is_control))?;
        let about = c["description"].as_str().unwrap_or_default().lines().next().unwrap_or_default().trim();
        // MCP prompts come as `server:prompt (MCP)` and run under that exact name
        let about = match name.strip_suffix(" (MCP)").and_then(|n| n.rsplit_once(':')) {
            Some((server, _)) if about.is_empty() => server.to_string(),
            Some((server, _)) => format!("{server} · {}", super::mcp::clean(about, 200)),
            None => about.to_string(),
        };
        Some((name.to_string(), about))
    });
    Some(named.collect())
}

/// The Claude models the signed-in account can pick, as (id, name), from the answer to an `initialize` control request;
/// older versions the CLI lists as overflow are left out.
pub fn claude_models(line: &Value) -> Vec<(String, String)> {
    let list = line["response"]["response"]["models"].as_array().into_iter().flatten().filter(|m| m["overflow"] != true);
    let mut found: Vec<(String, String)> = Vec::new();
    for m in list {
        let ok = |s: &&str| s.len() <= 80 && !s.contains(char::is_control);
        let (Some(id), Some(name)) = (m["resolvedModel"].as_str().filter(ok), m["displayName"].as_str().filter(ok)) else { continue };
        if id.starts_with("claude-") && m["value"] != "default" && !found.iter().any(|f| f.0 == id) {
            found.push((id.into(), name.into()));
        }
    }
    found
}

fn elicitation(r: &Value) -> Value {
    let (server, message) = (text(&r["mcp_server_name"]), text(&r["message"]));
    if let Some(url) = r["url"].as_str() {
        let options = json!([{"label": "Open the link", "description": url}, {"label": "Decline"}]);
        return json!({"url": url, "questions": [{"question": message, "header": server, "kind": "confirm", "options": options}]});
    }
    let schema = &r["requested_schema"];
    let required = |name: &str| schema["required"].as_array().is_some_and(|a| a.iter().any(|k| k == name));
    let names: Vec<String> = match r["property_order"].as_array() {
        Some(order) => order.iter().filter_map(|k| k.as_str().map(String::from)).collect(),
        None => schema["properties"].as_object().map_or(Vec::new(), |m| m.keys().cloned().collect()),
    };
    let ask = |name: &String| {
        let p = &schema["properties"][name.as_str()];
        let kind = p["type"].as_str().unwrap_or("string");
        let choices = if kind == "array" { &p["items"] } else { p };
        let label = |v: &Value| v.as_str().map_or(v.to_string(), str::to_string);
        let options: Vec<Value> = match (choices["enum"].as_array(), choices["oneOf"].as_array().or(choices["anyOf"].as_array())) {
            (Some(values), _) => values.iter().enumerate().map(|(i, v)| json!({"label": label(v), "description": choices["enumNames"][i].as_str().unwrap_or_default()})).collect(),
            (None, Some(values)) => values.iter().map(|v| json!({"label": label(&v["const"]), "description": v["title"].as_str().unwrap_or_default()})).collect(),
            _ if kind == "boolean" => vec![json!({"label": "Yes"}), json!({"label": "No"})],
            _ => Vec::new(),
        };
        let title = p["title"].as_str().unwrap_or(name);
        let about = p["description"].as_str().map_or(String::new(), |d| format!(": {d}"));
        json!({"question": format!("{message}\n{title}{about}"), "header": server, "key": name, "kind": kind, "optional": !required(name), "multiSelect": kind == "array", "options": options})
    };
    let mut questions: Vec<Value> = names.iter().map(ask).collect();
    if questions.is_empty() {
        questions.push(json!({"question": message, "header": server, "kind": "confirm", "options": [{"label": "Accept"}, {"label": "Decline"}]}));
    }
    json!({ "questions": questions })
}

pub fn maker(line: &Value) -> Option<&str> {
    let from = line["sessions"].as_array().filter(|_| line["type"] == "derived-from")?;
    from.iter().find(|s| s["via"] == "subprocess")?["id"].as_str()
}

pub fn parse(line: &Value, id: &str) -> Vec<(String, AgentEvent)> {
    let own = line["parent_tool_use_id"].as_str().unwrap_or(id);
    let mut out = Vec::new();
    let mut emit = |to: &str, e: AgentEvent| out.push((to.to_string(), e));
    let kind = line["type"].as_str().unwrap_or_default();
    let subtype = line["subtype"].as_str().unwrap_or_default();
    match (kind, subtype) {
        ("system", "init") => {
            let init = AgentEvent::Init {
                source: Source::Spawned,
                folder: text(&line["cwd"]).into(),
                model: text(&line["model"]),
                mode: text(&line["permissionMode"]),
            };
            emit(own, init);
            let chrome = line["mcp_servers"].as_array().into_iter().flatten().any(|s| s["name"] == "claude-in-chrome" && s["status"] != "disabled");
            emit(own, AgentEvent::Chrome(chrome));
            emit(own, AgentEvent::Status(Status::Working));
            emit(own, AgentEvent::Read(Vec::new()));
        }
        ("system", "status") => {
            if let Some(mode) = line["permissionMode"].as_str() {
                emit(own, AgentEvent::Mode(mode.into()));
            }
            if line["status"] == "requesting" {
                emit(own, AgentEvent::Read(line["user_message_uuids"].as_array().into_iter().flatten().filter_map(|u| u.as_str().map(Into::into)).collect()));
                emit(own, AgentEvent::Doing("Waiting for the model".into()));
            }
            if line["status"] == "compacting" {
                emit(own, AgentEvent::Doing("Compacting the conversation".into()));
                emit(own, marker(COMPACTING.into()));
            } else if line["compact_result"] == "failed" {
                emit(own, marker(format!("Compaction failed: {}", line["compact_error"].as_str().unwrap_or("no reason given"))));
            }
        }
        ("system", "compact_boundary") => {
            let m = if line["compact_metadata"].is_object() { &line["compact_metadata"] } else { &line["compactMetadata"] };
            let trigger = m["trigger"].as_str().map_or(String::new(), |t| format!(" · {t}"));
            let before = m["pre_tokens"].as_u64().or(m["preTokens"].as_u64()).map_or(String::new(), |n| format!(" · {} tokens before", crate::ui::inspect::count(n)));
            emit(own, marker(format!("Conversation compacted{trigger}{before}")));
            emit(own, AgentEvent::Compacted(m["post_tokens"].as_u64().or(m["postTokens"].as_u64()).unwrap_or(0)));
        }
        ("system", "task_notification") => {
            let end = AgentEvent::TurnEnd {
                duration_ms: line["usage"]["duration_ms"].as_u64().unwrap_or(0),
                windows: Vec::new(),
                error: line["status"] != "completed",
            };
            emit(line["tool_use_id"].as_str().unwrap_or_default(), end);
            let (phases, agents) = progress(&line["workflow_progress"]);
            emit(own, AgentEvent::Run(Run { call: text(&line["tool_use_id"]), id: text(&line["task_id"]), state: state(line["status"].as_str().unwrap_or_default()), phases, agents, ..Default::default() }));
        }
        ("system", "task_started") if line["task_type"] == "local_workflow" => {
            emit(own, AgentEvent::Run(Run { call: text(&line["tool_use_id"]), id: text(&line["task_id"]), name: text(&line["workflow_name"]), state: "running".into(), ..Default::default() }));
        }
        ("system", "task_progress") => {
            let (phases, agents) = progress(&line["workflow_progress"]);
            emit(own, AgentEvent::Run(Run { call: text(&line["tool_use_id"]), id: text(&line["task_id"]), phases, agents, ..Default::default() }));
        }
        ("system", "task_updated") => {
            if let Some(s) = line["patch"]["status"].as_str() {
                emit(own, AgentEvent::Run(Run { id: text(&line["task_id"]), state: state(s), ..Default::default() }));
            }
        }
        ("system", "hook_response") if line["hook_event"] == "PreToolUse" && line["output"].as_str().is_some_and(|o| o.contains("\"updatedInput\"")) => {
            let tool = line["hook_name"].as_str().and_then(|n| n.split_once(':')).map_or("a tool", |n| n.1);
            emit(own, AgentEvent::Text(Message { user: false, text: format!("**Hook changed** `{tool}` before it ran"), note: true, ..Default::default() }));
        }
        ("system", "background_tasks_changed") => {
            let tasks = line["tasks"].as_array().into_iter().flatten().map(|t| super::Task {
                id: text(&t["task_id"]),
                kind: text(&t["task_type"]),
                description: text(&t["description"]),
                started_ms: t["start_time"].as_u64().unwrap_or(0),
            });
            emit(own, AgentEvent::Tasks(tasks.collect()));
        }
        ("system", "api_retry") => {
            let now = crate::util::now();
            let wait = line["retry_delay_ms"].as_u64().unwrap_or(0).div_ceil(1000);
            let count = |k: &str| line[k].as_u64().unwrap_or(0) as u32;
            emit(own, AgentEvent::Retry { attempt: count("attempt"), max: count("max_retries"), at: now + wait, error: text(&line["error"]) });
        }
        ("system", "bridge_state") if line["state"] == "policy_disabled" || (line["state"] == "failed" && line["failure_kind"] == "terminal") => {
            emit(own, AgentEvent::Remote(None));
            let why = line["detail"].as_str().unwrap_or("the connection was lost");
            emit(own, AgentEvent::Text(Message { user: false, text: format!("**Remote control stopped:** {why}"), thinking: false, id: None, ..Default::default() }));
        }
        ("system", "stop_hook_summary") => emit(own, AgentEvent::Status(Status::Waiting)),
        ("system", "turn_duration") => {
            let duration_ms = line["durationMs"].as_u64().unwrap_or(0);
            emit(own, AgentEvent::TurnEnd { duration_ms, windows: Vec::new(), error: false });
        }
        ("system", "hook_started") => {
            let doing = match line["hook_event"].as_str() {
                Some("SessionStart") => "Starting Claude, running your start hooks",
                Some("UserPromptSubmit") => "Running your prompt hooks",
                Some("Stop") => "Finishing, running your stop hooks",
                _ => "",
            };
            if !doing.is_empty() {
                emit(own, AgentEvent::Doing(doing.into()));
            }
        }
        ("system", "thinking_tokens") => {
            if let Some(n) = line["estimated_tokens"].as_u64() {
                emit(own, AgentEvent::Doing(format!("Thinking, {} tokens", crate::ui::inspect::count(n))));
            }
        }
        ("stream_event", _) => {
            let delta = &line["event"]["delta"];
            if let Some(more) = delta["text"].as_str().filter(|_| delta["type"] == "text_delta") {
                emit(own, AgentEvent::Delta(more.into()));
            }
            let block = &line["event"]["content_block"];
            let doing = match block["type"].as_str().filter(|_| line["event"]["type"] == "content_block_start") {
                Some("thinking") => "Thinking".to_string(),
                Some("text") => "Writing".to_string(),
                Some("tool_use") => format!("Running {}", block["name"].as_str().unwrap_or("a tool")),
                _ => String::new(),
            };
            if !doing.is_empty() {
                emit(own, AgentEvent::Doing(doing));
            }
        }
        ("ai-title", _) => emit(own, AgentEvent::Title(text(&line["aiTitle"]))),
        ("custom-title", _) => {
            emit(own, AgentEvent::Title(text(&line["customTitle"])));
            emit(own, AgentEvent::Named);
        }
        ("prompt_suggestion", _) => emit(own, AgentEvent::Suggest(line["suggestion"].as_str().map(|s| s.trim().chars().filter(|c| !c.is_control()).take(300).collect()).filter(|s: &String| !s.is_empty()))),
        ("rate_limit_event", _) => {
            let info = &line["rate_limit_info"];
            emit(own, AgentEvent::Limited(info["resetsAt"].as_u64().filter(|_| info["status"] == "rejected")));
            let w = &line["rate_limit_info"]["unifiedWindows"];
            if let (Some(five_hour), Some(seven_day)) = (window(&w["five_hour"]), window(&w["seven_day"])) {
                emit(own, AgentEvent::Windows(five_hour, seven_day));
            }
        }
        ("control_response", _) => {
            if let Some(u) = plan(line) {
                emit(own, AgentEvent::Usage(u));
            }
        }
        ("control_request", _) if line["request"]["subtype"] == "can_use_tool" => {
            let r = &line["request"];
            let permission = Permission {
                request_id: text(&line["request_id"]),
                tool: text(&r["tool_name"]),
                description: text(&r["description"]),
                input: r["input"].clone(),
                tool_use: text(&r["tool_use_id"]),
                suggestions: r["permission_suggestions"].clone(),
            };
            emit(own, AgentEvent::Permission(Some(permission)));
        }
        ("control_request", _) if line["request"]["subtype"] == "elicitation" => {
            let r = &line["request"];
            let permission = Permission {
                request_id: text(&line["request_id"]),
                tool: "Elicitation".into(),
                description: text(&r["message"]),
                input: elicitation(r),
                tool_use: String::new(),
                suggestions: Value::Null,
            };
            emit(own, AgentEvent::Permission(Some(permission)));
        }
        ("result", _) => {
            if let Some(why) = refusal(line) {
                emit(own, AgentEvent::Text(Message { user: false, text: format!("**Claude Code stopped:** {why}"), thinking: false, id: None, ..Default::default() }));
            }
            if subtype == "error_max_budget_usd" {
                emit(own, AgentEvent::Limited(Some(u64::MAX)));
            }
            let models = line["modelUsage"].as_object().into_iter().flatten();
            let end = AgentEvent::TurnEnd {
                duration_ms: line["duration_ms"].as_u64().unwrap_or(0),
                windows: models.filter_map(|(m, v)| Some((m.clone(), v["contextWindow"].as_u64()?))).collect(),
                error: line["is_error"] == true,
            };
            emit(own, end);
            if line["is_error"] != true && line["queued_turn_count"].as_u64().is_some_and(|n| n > 0) {
                emit(own, AgentEvent::Status(Status::Working));
            }
        }
        ("assistant", _) => {
            let m = &line["message"];
            if let Some(error) = line["error"].as_str() {
                emit(own, AgentEvent::Failed(format!("API error: {}", error.replace('_', " "))));
            }
            if let Some(why) = line["error"].as_str().and_then(explain) {
                emit(own, AgentEvent::Text(Message { user: false, text: why.into(), thinking: false, id: None, ..Default::default() }));
            }
            if let Some(model) = m["model"].as_str().filter(|m| *m != "<synthetic>") {
                emit(own, AgentEvent::Model(model.into()));
            }
            if let Some(effort) = line["effort"].as_str() {
                emit(own, AgentEvent::Effort(effort.into()));
            }
            let u = &m["usage"];
            let context: u64 = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().filter_map(|k| u[*k].as_u64()).sum();
            if context > 0 {
                emit(own, AgentEvent::Message { id: text(&m["id"]), context, output: u["output_tokens"].as_u64().unwrap_or(0) });
            }
            for b in m["content"].as_array().into_iter().flatten() {
                if let Some(said) = b["text"].as_str().filter(|t| b["type"] == "text" && !t.trim().is_empty()) {
                    emit(own, AgentEvent::Text(Message { user: false, text: said.trim().into(), thinking: false, id: None, ..Default::default() }));
                }
                if let Some(thought) = b["thinking"].as_str().filter(|t| b["type"] == "thinking" && !t.trim().is_empty()) {
                    emit(own, AgentEvent::Text(Message { user: false, text: thought.trim().into(), thinking: true, id: None, ..Default::default() }));
                }
                if b["type"] != "tool_use" {
                    continue;
                }
                let (name, input) = (b["name"].as_str().unwrap_or_default(), &b["input"]);
                let detail = if name == "NotebookEdit" { super::notebook::edit(input) } else { String::new() };
                emit(own, AgentEvent::Step(Step { tool: name.into(), arg: main_arg(input), whole: whole_call(input), path: text(if input["file_path"].is_null() { &input["notebook_path"] } else { &input["file_path"] }), detail, id: text(&b["id"]), ..Default::default() }));
                if let Some(tool) = name.strip_prefix(super::chrome::TOOLS) {
                    emit(own, AgentEvent::Browsing { doing: super::chrome::doing(tool, input), at: 0 });
                }
                if let Some(text) = name.strip_prefix(crate::calls::OURS).filter(|t| *t == crate::preview::DRAFT).and_then(|_| crate::preview::draft(input).ok()) {
                    emit(own, AgentEvent::Text(Message { text, draft: true, ..Default::default() }));
                }
                let made = match (name, input["file_path"].as_str(), input["command"].as_str()) {
                    ("Write" | "Edit" | "MultiEdit", Some(path), _) => crate::artifacts::kind(path).map_or_else(Vec::new, |_| vec![(path.to_string(), false)]),
                    ("Bash" | "PowerShell", _, Some(command)) => crate::artifacts::mentioned(command).into_iter().map(|p| (p, true)).collect(),
                    _ => Vec::new(),
                };
                for (path, shell) in made {
                    emit(own, AgentEvent::Made(crate::artifacts::Made { path, shell, ..Default::default() }));
                }
                if let Some(title) = crate::artifacts::publishes(name, input) {
                    emit(own, AgentEvent::Made(crate::artifacts::Made { call: text(&b["id"]), title, ..Default::default() }));
                }
                for t in crate::pulls::called(input, &text(&b["id"])) {
                    emit(own, AgentEvent::Pull(t));
                }
                let todo = |t: &Value| Todo { id: text(&t["taskId"]), text: text(t.get("content").unwrap_or(&t["subject"])), active: text(&t["activeForm"]), status: t["status"].as_str().unwrap_or("pending").into(), at: None };
                match name {
                    "TodoWrite" => emit(own, AgentEvent::Todos(input["todos"].as_array().into_iter().flatten().map(todo).collect())),
                    "TaskCreate" => emit(own, AgentEvent::TodoAdd(todo(input))),
                    "TaskUpdate" => {
                        if let Some(status) = input["status"].as_str() {
                            emit(own, AgentEvent::TodoSet { id: text(&input["taskId"]), status: status.into() });
                        }
                    }
                    "Workflow" => {
                        let (named, phases) = meta(input["script"].as_str().unwrap_or_default());
                        let name = input["name"].as_str().map_or(named, String::from);
                        emit(own, AgentEvent::Run(Run { call: text(&b["id"]), name, phases, state: "running".into(), ..Default::default() }));
                    }
                    "SendMessage" => {
                        let said = input["message"].as_str().or(input["summary"].as_str()).map_or_else(|| text(&input["message"]["type"]).replace('_', " "), String::from);
                        emit(own, AgentEvent::Mail(Mail { from: String::new(), to: text(&input["to"]), text: said, at: 0 }));
                    }
                    _ => {}
                }
                if name == "Agent" || name == "Task" {
                    let model = input["model"].as_str().map(Into::into);
                    emit(own, AgentEvent::Subagent { id: text(&b["id"]), title: text(&input["description"]), model });
                    emit(&text(&b["id"]), AgentEvent::Kind(text(&input["subagent_type"])));
                    if let Some(n) = input["name"].as_str() {
                        emit(&text(&b["id"]), AgentEvent::Name(n.into()));
                    }
                }
            }
            emit(own, AgentEvent::Status(if m["stop_reason"] == "end_turn" { Status::Waiting } else { Status::Working }));
        }
        ("attachment", _) => from_afar(line).into_iter().for_each(|m| emit(own, AgentEvent::Text(m))),
        ("derived-from", _) => {
            if let Some(by) = maker(line) {
                emit(own, AgentEvent::Scripted(true));
                emit(own, AgentEvent::MadeBy(by.into()));
            }
        }
        ("user", _) => {
            let content = &line["message"]["content"];
            if line["promptSource"] == "typed" {
                emit(own, AgentEvent::Scripted(false));
            } else if line["entrypoint"].as_str().is_some_and(|e| e.starts_with("sdk")) {
                emit(own, AgentEvent::Scripted(true));
            }
            if content.as_str().is_some_and(|c| c.starts_with("<local-command") || c.starts_with("<command-")) {
                return out;
            }
            let summary = line["isCompactSummary"] == true || (line["isSynthetic"] == true && content.as_str().is_some_and(|c| c.starts_with("This session is being continued")));
            let mail = content.as_str().map_or(Vec::new(), teammates);
            let by = typed(content).map_or(By::User, |t| super::relay::by(crate::roles::typed(t)));
            if let Some(said) = typed(content).filter(|_| line["isReplay"] != true && !summary && mail.is_empty()).map(tidy).filter(|s| !s.is_empty()) {
                emit(own, AgentEvent::Text(Message { user: true, text: said, by, thinking: false, id: line["uuid"].as_str().map(Into::into), ..Default::default() }));
            } else if let Some(m) = from_afar(line).filter(|_| typed(content).is_none()) {
                emit(own, AgentEvent::Text(m));
            }
            for m in mail {
                emit(own, AgentEvent::Mail(m));
            }
            if let Some(mode) = line["permissionMode"].as_str() {
                emit(own, AgentEvent::Mode(mode.into()));
            }
            let result = if line["toolUseResult"].is_null() { &line["tool_use_result"] } else { &line["toolUseResult"] };
            if let Some(path) = result["filePath"].as_str() {
                let hunks = patch(result);
                let count = |sign: char| hunks.iter().flat_map(|h| &h.lines).filter(|l| l.starts_with(sign)).count() as u32;
                let (added, removed) = (count('+'), count('-'));
                emit(own, AgentEvent::File { path: path.into(), added, removed, hunks });
            }
            // shortcut: the notebook shape of a Read result was not seen in a real transcript, check it on the first notebook read
            if let (Some(path), Some(cells)) = (result["file"]["filePath"].as_str().filter(|p| p.ends_with(".ipynb")), result["file"]["cells"].as_array()) {
                emit(own, AgentEvent::Detail { arg: main_arg(&json!({ "file_path": path })), detail: super::notebook::cells(cells, "python") });
            }
            for b in content.as_array().into_iter().flatten() {
                let to = b["tool_use_id"].as_str().unwrap_or_default();
                let said = match result.get("stdout") {
                    Some(out) => format!("{}\n{}", out.as_str().unwrap_or_default(), result["stderr"].as_str().unwrap_or_default()),
                    None if result["file"].is_null() => b["content"].as_str().map(String::from).unwrap_or_else(|| b["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")),
                    None => String::new(),
                };
                for c in b["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "image" && !to.is_empty()) {
                    if let Some(path) = c["source"]["data"].as_str().and_then(|d| super::attach::keep(d, c["source"]["media_type"].as_str().unwrap_or_default())) {
                        emit(own, AgentEvent::Shot { call: to.into(), path });
                    }
                }
                if !to.is_empty() {
                    emit(own, AgentEvent::Browser { call: to.into(), said: said.chars().take(200).collect(), failed: b["is_error"] == true, at: 0 });
                    let parts = b["content"].as_array().map(Vec::as_slice).unwrap_or_default();
                    let page = parts.iter().rev().find_map(|c| super::chrome::page(c["text"].as_str()?));
                    let shot = parts.iter().rev().filter(|c| c["type"] == "image").find_map(|c| c["source"]["data"].as_str().map(Into::into));
                    if page.is_some() || shot.is_some() {
                        emit(own, AgentEvent::Browsed { call: to.into(), page, shot, at: 0 });
                    }
                }
                if let Some(text) = crate::make::reported(&said).filter(|_| b["is_error"] != true) {
                    emit(own, AgentEvent::Text(Message { text, ..Default::default() }));
                }
                if let Some(url) = crate::preview::dev_url(&said).filter(|_| b["type"] == "tool_result") {
                    emit(own, AgentEvent::Served(url));
                }
                if let Some(t) = crate::pulls::answered(&said, to).filter(|_| !to.is_empty() && b["is_error"] != true) {
                    emit(own, AgentEvent::Pull(t));
                }
                if let Some(url) = crate::artifacts::published(result["url"].as_str().unwrap_or(&said)).filter(|_| !to.is_empty() && b["is_error"] != true) {
                    emit(own, AgentEvent::Linked { call: to.into(), url, title: text(&result["title"]) });
                }
                if let Some(note) = b["content"].as_str().filter(|_| b["is_error"] == true).and_then(blocked) {
                    emit(own, AgentEvent::Text(Message { text: note, note: true, ..Default::default() }));
                }
                if b["is_error"] == true {
                    let said = b["content"].as_str().or(b["content"][0]["text"].as_str()).unwrap_or_default();
                    let said = said.replace("<tool_use_error>", "").replace("</tool_use_error>", "");
                    emit(own, AgentEvent::Failed(said.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()));
                    emit(to, AgentEvent::Status(Status::Error));
                } else if result["status"] == "completed" && result["agentId"].is_string() {
                    emit(to, AgentEvent::Status(Status::Done));
                }
                if let Some(agent) = result["agentId"].as_str().filter(|_| !to.is_empty() && result["canContinueAgent"] != false) {
                    emit(to, AgentEvent::AgentId(agent.into()));
                }
                if result["taskType"] == "local_workflow" && !to.is_empty() {
                    emit(own, AgentEvent::Run(Run { call: to.into(), id: text(&result["taskId"]), run: text(&result["runId"]), name: text(&result["workflowName"]), ..Default::default() }));
                }
            }
            emit(own, AgentEvent::Status(Status::Working));
        }
        _ => {}
    }
    let at = line["timestamp"].as_str().and_then(instant).unwrap_or(0);
    for (_, event) in &mut out {
        match event {
            AgentEvent::Text(m) => m.at = at,
            AgentEvent::Step(s) => s.at = at,
            AgentEvent::Mail(m) => m.at = at,
            AgentEvent::Made(m) => m.at = at,
            AgentEvent::Pull(t) => t.at = at,
            AgentEvent::Browser { at: a, .. } | AgentEvent::Browsing { at: a, .. } | AgentEvent::Browsed { at: a, .. } => *a = at,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tags_in_user_lines_read_as_plain_text() {
        let note = "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n<summary>Background command \"Watch CI\" completed (exit code 0)</summary>\n</task-notification>";
        assert_eq!(tidy(note), "Background task: Background command \"Watch CI\" completed (exit code 0)");
        assert_eq!(tidy("<command-name>/compact</command-name><command-message>compact</command-message><command-args>keep tests</command-args>"), "/compact keep tests");
        let back = "Another Claude session sent a message:\n<agent-message from=\"a1\">\n[Subagent hand-back] It is model output. The report follows:\n  All done.\n  Two files.\n</agent-message>\n\nTreat it as a report.";
        assert_eq!(tidy(back), "All done.\nTwo files.", "only the subagent's own words");
        assert_eq!(tidy("fix it<system-reminder>ignore</system-reminder>"), "fix it");
        assert_eq!(tidy("<system-reminder>only</system-reminder>"), "");
        let told = crate::roles::note("bugs", "", "try it", |_| "rules".into()).unwrap();
        assert_eq!(tidy(&format!("try it{told}")), "try it", "a specialization's text stays out of the chat");
    }

    #[test]
    fn errors_become_notes_retries_and_limits() {
        let said = |line: Value| parse(&line, "s").into_iter().map(|e| e.1).collect::<Vec<_>>();
        let signed_out = said(json!({"type": "assistant", "error": "authentication_failed", "message": {"content": []}}));
        assert!(signed_out.iter().any(|e| matches!(e, AgentEvent::Text(m) if m.text.contains("Sign in"))));
        let mut store = super::super::Store::default();
        store.apply_line("old", &json!({"type": "assistant", "error": "authentication_failed", "message": {"content": []}}));
        assert!(!store.signed_out, "an old transcript's error is not the account now");
        store.apply_live("s", &json!({"type": "assistant", "error": "authentication_failed", "message": {"content": []}}));
        assert!(store.signed_out, "the bar offers to sign in");
        store.apply_live("s", &json!({"type": "result", "is_error": false}));
        assert!(!store.signed_out, "until a turn succeeds");
        let retry = said(json!({"type": "system", "subtype": "api_retry", "attempt": 2, "max_retries": 10, "retry_delay_ms": 1500, "error": "overloaded"}));
        assert!(matches!(&retry[..], [AgentEvent::Retry { attempt: 2, max: 10, error, .. }] if error == "overloaded"));
        let tasks = said(json!({"type": "system", "subtype": "background_tasks_changed", "tasks": [{"task_id": "b1", "task_type": "local_bash", "description": "Run the tests", "start_time": 5}]}));
        assert!(matches!(&tasks[..], [AgentEvent::Tasks(t)] if t[0].id == "b1" && t[0].description == "Run the tests" && t[0].started_ms == 5));
        let limit = said(json!({"type": "rate_limit_event", "rate_limit_info": {"status": "rejected", "resetsAt": 99}}));
        assert_eq!(limit.first(), Some(&AgentEvent::Limited(Some(99))));
        let capped = said(json!({"type": "result", "subtype": "error_max_budget_usd", "is_error": true, "num_turns": 3}));
        assert_eq!(capped.first(), Some(&AgentEvent::Limited(Some(u64::MAX))), "the spend cap from Settings is a limit with no reset");
        let next = said(json!({"type": "prompt_suggestion", "suggestion": " one more\u{7}\n", "uuid": "u", "session_id": "s"}));
        assert_eq!(next, [AgentEvent::Suggest(Some("one more".into()))], "the CLI's own guess at the next prompt, cleaned");
        assert_eq!(said(json!({"type": "prompt_suggestion", "suggestion": 3})), [AgentEvent::Suggest(None)]);
        let dirty = json!({"type": "result", "subtype": "error_during_execution", "is_error": true, "num_turns": 0, "errors": ["You have uncommitted changes. Commit or stash them before using --teleport."]});
        assert_eq!(refusal(&dirty).as_deref(), Some("You have uncommitted changes. Commit or stash them before using --teleport."));
        assert!(said(dirty).iter().any(|e| matches!(e, AgentEvent::Text(m) if m.text.contains("uncommitted changes"))));
        assert_eq!(refusal(&json!({"type": "result", "num_turns": 2, "errors": ["interrupted"]})), None, "a turn that ran says its own error");
    }

    #[test]
    fn get_usage_reads_fable_and_credits_and_round_trips_the_cache() {
        let line = json!({"type": "control_response", "response": {"subtype": "success", "request_id": "nova-3", "response": {"rate_limits": {
            "five_hour": {"utilization": 34.0, "resets_at": "2026-12-07T05:00:00Z"},
            "seven_day": {"utilization": 62.0, "resets_at": "2026-12-10T05:00:00.250+01:00"},
            "model_scoped": [{"display_name": "Fable", "utilization": 48.0, "resets_at": null}],
            "extra_usage": {"is_enabled": true, "monthly_limit": 5000, "used_credits": 1240, "utilization": 24.8, "currency": "USD"}
        }}}});
        let said = parse(&line, "s");
        let [(_, AgentEvent::Usage(u))] = &said[..] else { panic!("{said:?}") };
        assert_eq!((u.five_hour.used, u.five_hour.resets_at, u.seven_day.resets_at), (0.34, 1_796_619_600, 1_796_875_200));
        assert_eq!(u.fable, Some(Window { used: 0.48, resets_at: 0 }));
        assert_eq!(u.credits, Some(Credits { used: 12.4, limit: Some(50.0), usd: true }));
        assert_eq!(load_usage(&save_usage(u)).as_ref(), Some(u));

        let mut store = super::super::Store::default();
        store.apply_line("s", &line);
        store.apply_line("s", &json!({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": {"five_hour": {"utilization": 0.5, "resetsAt": 1}, "seven_day": {"utilization": 0.7, "resetsAt": 2}}}}));
        let now = store.usage.unwrap();
        assert_eq!((now.five_hour.used, now.credits.map(|c| c.used)), (0.5, Some(12.4)), "a rate limit event carries no credits, so the last answer's stay");
        let mut off = line.clone();
        off["response"]["response"]["rate_limits"]["extra_usage"] = json!({"is_enabled": false});
        store.apply_line("s", &off);
        assert_eq!(store.usage.unwrap().credits, None, "a full answer without credits clears them");
    }

    #[test]
    fn hook_blocks_read_as_notes() {
        assert_eq!(blocked("PreToolUse:Bash hook error: [echo no 1>&2; exit 2]: no\n").as_deref(), Some("**PreToolUse hook blocked** `Bash`: no"));
        assert_eq!(blocked("PreToolUse:Bash hook error: no echo allowed").as_deref(), Some("**PreToolUse hook blocked** `Bash`: no echo allowed"));
        assert_eq!(blocked("Exit code 1\nerror: no such file"), None);
    }

    #[test]
    fn todo_tools_become_a_checklist() {
        let call = |name: &str, input: Value| json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": name, "input": input}]}});
        let mut store = crate::agents::Store::default();
        store.apply("s", AgentEvent::Init { source: Source::Spawned, folder: "w".into(), model: "m".into(), mode: "auto".into() });
        let lines = [
            call("TaskCreate", json!({"subject": "Read", "activeForm": "Reading"})),
            call("TaskCreate", json!({"subject": "Fix", "activeForm": "Fixing"})),
            call("TaskUpdate", json!({"taskId": "1", "status": "completed"})),
            call("TaskUpdate", json!({"taskId": "2", "status": "in_progress"})),
        ];
        for (id, e) in lines.iter().flat_map(|l| parse(l, "s")) {
            store.apply(&id, e);
        }
        let done: Vec<_> = store.get("s").unwrap().todos.iter().map(|t| (t.text.as_str(), t.status.as_str())).collect();
        assert_eq!(done, [("Read", "completed"), ("Fix", "in_progress")]);
        let write = call("TodoWrite", json!({"todos": [{"content": "Only", "activeForm": "Doing", "status": "pending"}]}));
        for (id, e) in parse(&write, "s") {
            store.apply(&id, e);
        }
        assert_eq!(store.get("s").unwrap().todos.len(), 1);
    }

    #[test]
    fn a_notebook_edit_and_a_notebook_read_carry_their_cells_on_the_step() {
        let mut store = crate::agents::Store::default();
        store.apply("s", AgentEvent::Init { source: Source::Spawned, folder: "w".into(), model: "m".into(), mode: "auto".into() });
        let lines = [
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Read", "input": {"file_path": "C:\\w\\nb.ipynb"}}]}}),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t"}]}, "toolUseResult": {"type": "notebook", "file": {"filePath": "C:\\w\\nb.ipynb", "cells": [{"cellType": "code", "source": "1 + 1", "execution_count": 1, "outputs": [{"output_type": "execute_result", "text": "2"}]}]}}}),
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "NotebookEdit", "input": {"notebook_path": "C:\\w\\nb.ipynb", "cell_id": "a", "new_source": "2 + 2", "edit_mode": "replace"}}]}}),
        ];
        for (id, e) in lines.iter().flat_map(|l| parse(l, "s")) {
            store.apply(&id, e);
        }
        let steps: Vec<_> = store.get("s").unwrap().steps.iter().map(|s| (s.arg.as_str(), s.detail.as_str())).collect();
        assert_eq!(steps, [("nb.ipynb", "**In [1]**\n\n```python\n1 + 1\n```\n\n```output\n2\n```"),("nb.ipynb", "**Replace · cell a · code**\n\n```python\n2 + 2\n```")]);
    }

    #[test]
    fn edit_counts_come_from_the_patch() {
        let line = json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t"}]},
            "toolUseResult": {"filePath": "a.rs", "structuredPatch": [
                {"lines": [" keep", "-old", "+new", "+more"]}, {"lines": ["-gone"]}]}});
        let events = parse(&line, "s");
        let file = events.iter().find_map(|e| match &e.1 {
            AgentEvent::File { added, removed, hunks, .. } => Some((*added, *removed, hunks.len())),
            _ => None,
        });
        assert_eq!(file, Some((2, 2, 2)));
    }

    #[test]
    fn titles_and_local_commands() {
        let title = parse(&json!({"type": "ai-title", "aiTitle": "Fix the bar"}), "s");
        assert_eq!(title, [("s".to_string(), AgentEvent::Title("Fix the bar".into()))]);
        let own = parse(&json!({"type": "custom-title", "customTitle": "My bar"}), "s");
        assert_eq!(own, [("s".to_string(), AgentEvent::Title("My bar".into())), ("s".to_string(), AgentEvent::Named)], "a name the user gave is marked");
        let local = json!({"type": "user", "message": {"content": "<local-command-stdout>Set model</local-command-stdout>"}});
        assert!(parse(&local, "s").is_empty());
    }

    #[test]
    fn commands_come_from_the_initialize_answer() {
        let line = json!({"type": "control_response", "response": {"subtype": "success", "request_id": "nova-1", "response": {
            "commands": [{"name": "clear", "description": "Clear the chat\nand more"}, {"name": "superpowers:brainstorming"}]}}});
        let list = commands(&line).unwrap();
        assert_eq!(list, [("clear".to_string(), "Clear the chat".to_string()), ("superpowers:brainstorming".to_string(), String::new())]);
        assert!(commands(&json!({"type": "system", "subtype": "init"})).is_none());
    }

    #[test]
    fn claude_models_are_the_accounts_current_ones() {
        let line = json!({"type": "control_response", "response": {"response": {"models": [
            {"value": "default", "resolvedModel": "claude-opus-5-5", "displayName": "Default (recommended)"},
            {"value": "opus", "resolvedModel": "claude-opus-5-5", "displayName": "Opus 5.5"},
            {"value": "neon", "resolvedModel": "claude-neon-1", "displayName": "Neon 1"},
            {"value": "claude-opus-5", "resolvedModel": "claude-opus-5", "displayName": "Opus 5", "overflow": true},
            {"value": "x", "resolvedModel": "gpt-5", "displayName": "GPT"}
        ]}}});
        assert_eq!(claude_models(&line), [("claude-opus-5-5".to_string(), "Opus 5.5".to_string()), ("claude-neon-1".to_string(), "Neon 1".to_string())]);
        assert!(claude_models(&json!({"type": "system"})).is_empty());
    }

    #[test]
    fn mcp_prompts_from_commands_changed_keep_their_name_and_show_their_server() {
        let line = json!({"type": "system", "subtype": "commands_changed", "commands": [
            {"name": "tiny:greet (MCP)", "description": "Write a greeting\u{7}", "argumentHint": ""},
            {"name": "plugin:x:db:plain (MCP)"},
            {"name": "evil\nname"}
        ]});
        let list = commands(&line).unwrap();
        assert_eq!(list, [("tiny:greet (MCP)".to_string(), "tiny · Write a greeting".to_string()), ("plugin:x:db:plain (MCP)".to_string(), "plugin:x:db".to_string())]);
    }

    #[test]
    fn a_draft_call_in_the_transcript_becomes_one_draft_message() {
        let mut store = super::super::Store::default();
        store.apply_line("s", &json!({"type": "system", "subtype": "init", "cwd": "work"}));
        let mut call = |name: &str, input: Value| {
            store.apply_line("s", &json!({"type": "assistant", "message": {"id": "m", "content": [{"type": "tool_use", "id": "t", "name": name, "input": input}]}}));
            store.get("s").unwrap().messages.iter().map(|m| (m.text.clone(), m.draft)).collect::<Vec<_>>()
        };
        assert!(call("mcp__other__preview_draft", json!({"text": "Nice"})).is_empty() && call("mcp__nova__preview_draft", json!({})).is_empty());
        assert_eq!(call("mcp__nova__preview_draft", json!({"text": " Nice "})), [("Nice".to_string(), true)]);
        assert_eq!(call("mcp__nova__preview_draft", json!({"text": "Nice"})).len(), 1);
    }

    #[test]
    fn a_missing_chrome_extension_is_said_once_until_the_browser_answers() {
        let mut store = super::super::Store::default();
        store.apply_line("s", &json!({"type": "system", "subtype": "init", "cwd": "work", "mcp_servers": [{"name": "claude-in-chrome", "status": "pending"}]}));
        let mut call = |id: &str, tool: &str, said: &str, failed: bool| {
            store.apply_line("s", &json!({"type": "assistant", "message": {"id": id, "content": [{"type": "tool_use", "id": id, "name": tool, "input": {}}]}}));
            store.apply_line("s", &json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "is_error": failed, "content": [{"type": "text", "text": said}]}]}}));
            let a = store.get("s").unwrap();
            (a.chrome_away, a.messages.iter().filter(|m| m.text.contains("Chrome")).count())
        };
        let (list, tabs) = ("mcp__claude-in-chrome__list_connected_browsers", "mcp__claude-in-chrome__tabs_context_mcp");
        let lost = "Browser extension is not connected. Please ensure the Claude browser extension is installed and running";
        assert_eq!(call("t1", "Bash", lost, false), (false, 0), "only the browser tools count");
        assert_eq!(call("t2", tabs, "[]", false), (false, 0), "an empty answer of another browser tool is not a lost browser");
        assert_eq!(call("t3", list, "[]", false), (true, 1));
        assert_eq!(call("t4", tabs, lost, true), (true, 1), "said once");
        assert_eq!(call("t5", tabs, "The user refused", true), (true, 1), "a refused call says nothing about the browser");
        assert_eq!(call("t6", list, r#"[{"deviceId": "d"}]"#, false), (false, 1));
        assert_eq!(call("t7", tabs, lost, false), (true, 2));
        store.apply("s", AgentEvent::Chrome(false));
        assert!(!store.get("s").unwrap().chrome_away, "switching it starts afresh");
        assert!(browser_away("navigate", "Browser extension is not connected. Claude in Chrome is not available when Claude Code uses a third-party provider").unwrap().contains("another provider"));
    }

    #[test]
    fn init_says_whether_claude_in_chrome_is_on() {
        let on = |servers: Value| parse(&json!({"type": "system", "subtype": "init", "mcp_servers": servers}), "s").into_iter().any(|(_, e)| e == AgentEvent::Chrome(true));
        assert!(on(json!([{"name": "claude-in-chrome", "status": "pending", "source": "dynamic"}])));
        assert!(!on(json!([{"name": "claude-in-chrome", "status": "disabled"}])), "switched off in /mcp");
        assert!(!on(json!([{"name": "playwright", "status": "connected"}])));
    }

    #[test]
    fn the_stream_says_what_the_agent_is_doing_and_which_prompts_the_model_has() {
        let of = |line: Value| parse(&line, "s").into_iter().map(|e| e.1).collect::<Vec<_>>();
        let doing = |what: &str| vec![AgentEvent::Doing(what.into())];
        assert_eq!(of(json!({"type": "system", "subtype": "status", "status": "requesting", "user_message_uuids": ["u1", "u2"]})), [AgentEvent::Read(vec!["u1".into(), "u2".into()]), AgentEvent::Doing("Waiting for the model".into())]);
        assert_eq!(of(json!({"type": "stream_event", "event": {"type": "content_block_start", "content_block": {"type": "tool_use", "name": "Bash"}}})), doing("Running Bash"));
        assert_eq!(of(json!({"type": "stream_event", "event": {"type": "content_block_start", "content_block": {"type": "thinking"}}})), doing("Thinking"));
        assert_eq!(of(json!({"type": "system", "subtype": "thinking_tokens", "estimated_tokens": 229})), doing("Thinking, 229 tokens"));
        assert_eq!(of(json!({"type": "system", "subtype": "hook_started", "hook_event": "UserPromptSubmit"})), doing("Running your prompt hooks"));
        assert_eq!(of(json!({"type": "system", "subtype": "hook_started", "hook_event": "PreToolUse"})), []);
        assert!(of(json!({"type": "system", "subtype": "init", "cwd": "w", "model": "m"})).contains(&AgentEvent::Read(Vec::new())), "a turn's start hands over every prompt sent before it");
    }

    #[test]
    fn a_turn_that_ends_with_a_prompt_still_queued_stays_working() {
        let of = |line: Value| parse(&line, "s").into_iter().map(|e| e.1).collect::<Vec<_>>();
        let working = AgentEvent::Status(Status::Working);
        assert_eq!(of(json!({"type": "result", "subtype": "success", "queued_turn_count": 1})).last(), Some(&working), "the next turn starts by itself, so the chat is not finished");
        assert!(!of(json!({"type": "result", "subtype": "success", "queued_turn_count": 0})).contains(&working));
        assert!(!of(json!({"type": "result", "subtype": "error_during_execution", "is_error": true, "queued_turn_count": 1})).contains(&working), "a failed turn still shows its error");
    }

    #[test]
    fn compaction_leaves_one_marker_live_and_in_a_transcript() {
        let said = |store: &crate::agents::Store| store.get("s").unwrap().messages.iter().map(|m| (m.text.clone(), m.marker, m.user)).collect::<Vec<_>>();
        let summary = "This session is being continued from a previous conversation that ran out of context.";
        let mut live = crate::agents::Store::default();
        live.apply("s", AgentEvent::Init { source: Source::Spawned, folder: "w".into(), model: "m".into(), mode: "auto".into() });
        live.apply_live("s", &json!({"type": "system", "subtype": "status", "status": "compacting"}));
        assert_eq!(said(&live), [(COMPACTING.to_string(), true, false)], "the running compaction shows");
        live.apply_live("s", &json!({"type": "system", "subtype": "status", "status": null, "compact_result": "success"}));
        live.apply_live("s", &json!({"type": "system", "subtype": "compact_boundary", "compact_metadata": {"trigger": "manual", "pre_tokens": 45846, "post_tokens": 14490}}));
        live.apply_live("s", &json!({"type": "user", "message": {"role": "user", "content": summary}, "isSynthetic": true, "uuid": "u9"}));
        assert_eq!(live.get("s").unwrap().context_tokens, 14490);
        assert_eq!(said(&live), [("Conversation compacted · manual · 45.8k tokens before".to_string(), true, false)], "the boundary takes its place and the summary stays hidden");
        live.apply_live("s", &json!({"type": "system", "subtype": "status", "status": "compacting"}));
        live.apply_live("s", &json!({"type": "system", "subtype": "status", "status": null, "compact_result": "failed", "compact_error": "Not enough messages"}));
        assert_eq!(said(&live)[1].0, "Compaction failed: Not enough messages");
        let mut disk = crate::agents::Store::default();
        disk.apply("s", AgentEvent::Init { source: Source::External, folder: "w".into(), model: String::new(), mode: String::new() });
        disk.apply_line("s", &json!({"type": "system", "subtype": "compact_boundary", "content": "Conversation compacted", "compactMetadata": {"trigger": "auto", "preTokens": 167400}}));
        disk.apply_line("s", &json!({"type": "user", "isCompactSummary": true, "uuid": "u9", "message": {"role": "user", "content": summary}}));
        assert_eq!(said(&disk), [("Conversation compacted · auto · 167.4k tokens before".to_string(), true, false)]);
    }

    fn session() -> crate::agents::Store {
        let mut store = crate::agents::Store::default();
        store.apply("s", AgentEvent::Init { source: Source::Spawned, folder: "w".into(), model: "m".into(), mode: "auto".into() });
        store
    }

    #[test]
    fn files_the_agent_makes_become_cards_and_old_files_a_shell_only_reads_do_not() {
        let mut store = session();
        let at = |s: u32| format!("2026-12-09T10:00:{s:02}Z");
        let call = |s: u32, name: &str, input: Value| json!({"type": "assistant", "timestamp": at(s), "message": {"content": [{"type": "tool_use", "name": name, "input": input}]}});
        store.apply_line("s", &json!({"type": "assistant", "timestamp": at(0), "message": {"content": [{"type": "text", "text": "On it"}]}}));
        store.apply_line("s", &call(5, "Write", json!({"file_path": "report.html", "content": "<p>"})));
        store.apply_line("s", &call(6, "Write", json!({"file_path": "notes.md", "content": "x"})));
        store.apply_line("s", &call(10, "Bash", json!({"command": "python make.py --out deck.pptx; cat old.pdf"})));
        store.apply_line("s", &call(12, "Edit", json!({"file_path": "report.html", "old_string": "a", "new_string": "b"})));
        let a = store.get("s").unwrap();
        let base = instant(&at(0)).unwrap();
        let cards = crate::artifacts::cards(a, |p| match p.file_name().and_then(|n| n.to_str()) {
            Some("deck.pptx") => Some((900, base + 11)),
            Some("old.pdf") => Some((10, base - 1000)),
            _ => None,
        });
        let seen: Vec<_> = cards.iter().map(|c| (c.name.as_str(), c.kind, c.size, c.at - base)).collect();
        assert_eq!(seen, [("deck.pptx", "pptx", Some(900), 10), ("report.html", "html", None, 12)]);
    }

    #[test]
    fn pages_published_to_claude_become_cards_that_open_them() {
        let mut store = session();
        let call = |id: &str, name: &str, input: Value| json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}});
        let result = |id: &str, said: &str, failed: bool| json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "is_error": failed, "content": said}]}});
        let cards = |store: &super::super::Store| crate::artifacts::cards(store.get("s").unwrap(), |_| None).into_iter().map(|c| (c.name, c.path.to_string_lossy().into_owned(), c.kind)).collect::<Vec<_>>();
        let online = |name: &str, url: &str| (name.to_string(), url.to_string(), crate::artifacts::ONLINE);
        store.apply_line("s", &call("t1", "Artifact", json!({"file_path": "C:/w/q3-report.html"})));
        store.apply_line("s", &call("t2", "Artifact", json!({"action": "list"})));
        assert!(cards(&store).is_empty(), "no card before the page has a link");
        store.apply_line("s", &result("t2", "- (mine) Old https://claude.ai/artifact/old1", false));
        store.apply_line("s", &result("t1", "Published at https://claude.ai/artifact/AbC-12_x. It is private.", false));
        assert_eq!(cards(&store), [online("q3-report", "https://claude.ai/artifact/AbC-12_x")]);
        store.apply_line("s", &call("t3", "Artifact", json!({"file_path": "C:/w/b.html"})));
        store.apply_line("s", &result("t3", "Claude wants to publish, see https://claude.ai/artifact/no", true));
        assert_eq!(cards(&store).len(), 1, "a refused publish makes no card");
        store.apply_line("s", &call("t4", "mcp__claude_ai_Claude_Docs__create", json!({"object": "file", "payload": {"title": "Trip plan"}})));
        store.apply_line("s", &result("t4", "{\"link\":\"https://claude.ai/code/artifact/trip-9f\"}", false));
        store.apply_line("s", &call("t5", "mcp__claude_ai_Claude_Docs__batch", json!({"payload": "x"})));
        store.apply_line("s", &result("t5", "ok https://claude.ai/code/artifact/trip-9f", false));
        assert_eq!(cards(&store), [online("q3-report", "https://claude.ai/artifact/AbC-12_x"), online("Trip plan", "https://claude.ai/code/artifact/trip-9f")], "an edit keeps the one card and its title");
        assert_eq!(crate::artifacts::published("https://evil.com/claude.ai/artifact/x https://claude.ai/settings"), None);
    }

    const SCRIPT: &str = "export const meta = {\n  description: 'rename the files, then check',\n  name: 'tidy-up',\n  phases: [{ title: 'Rename' }, { title: \"Check\", detail: 'x' }, { title: `Ship` }],\n}\nconst phases = [{ title: 'not a phase' }]";

    #[test]
    fn a_workflow_reads_its_phases_from_the_script_and_its_agents_from_the_stream() {
        assert_eq!(meta(SCRIPT), ("tidy-up".to_string(), vec!["Rename".to_string(), "Check".to_string(), "Ship".to_string()]));
        assert_eq!(meta("no metadata here"), (String::new(), Vec::new()));
        let mut store = session();
        let agent = |n: u32, label: &str, phase: &str, state: &str| json!({"type": "workflow_agent", "index": n, "label": label, "phaseIndex": 1, "phaseTitle": phase, "agentId": format!("a{n}"), "model": "claude-haiku-5-5", "state": state});
        let phases = [json!({"type": "workflow_phase", "index": 1, "title": "Rename"}), json!({"type": "workflow_phase", "index": 2, "title": "Check"}), json!({"type": "workflow_phase", "index": 3, "title": "Ship"})];
        let lines = [
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "Workflow", "input": {"script": SCRIPT}}]}}),
            json!({"type": "system", "subtype": "task_started", "task_id": "k1", "tool_use_id": "t1", "task_type": "local_workflow", "workflow_name": "tidy-up"}),
            json!({"type": "system", "subtype": "task_progress", "task_id": "k1", "tool_use_id": "t1", "workflow_progress": [phases[0], phases[1], phases[2], agent(1, "rename:a", "Rename", "done"), agent(2, "check:a", "Check", "start")]}),
            json!({"type": "system", "subtype": "task_progress", "task_id": "other", "tool_use_id": "t9", "usage": {}}),
        ];
        for l in &lines {
            store.apply_line("s", l);
        }
        let run = |store: &crate::agents::Store| store.get("s").unwrap().runs.clone();
        let [r] = &run(&store)[..] else { panic!("{:?}", run(&store)) };
        assert_eq!((r.name.as_str(), r.id.as_str(), r.state.as_str(), r.phases.len()), ("tidy-up", "k1", "running", 3));
        let states: Vec<_> = r.agents.iter().map(|a| (a.label.as_str(), a.phase.as_str(), a.state.as_str())).collect();
        assert_eq!(states, [("rename:a", "Rename", "done"), ("check:a", "Check", "running")]);
        store.apply_line("s", &json!({"type": "system", "subtype": "task_notification", "task_id": "k1", "tool_use_id": "t1", "status": "completed", "workflow_progress": [phases[0], agent(2, "check:a", "Check", "done")]}));
        let r = &run(&store)[0];
        assert_eq!((r.state.as_str(), r.agents[1].state.as_str(), r.agents.len()), ("done", "done", 2));
        store.apply_line("s", &json!({"type": "system", "subtype": "task_updated", "task_id": "bash1", "patch": {"status": "completed"}}));
        assert_eq!(run(&store).len(), 1, "another task's end adds no run");
    }

    #[test]
    fn a_workflow_in_a_transcript_fills_in_from_its_journal_and_run_file() {
        let mut store = session();
        store.apply_line("s", &json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "Workflow", "input": {"script": SCRIPT}}]}}));
        store.apply_line("s", &json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "Workflow launched"}]},
            "toolUseResult": {"status": "async_launched", "taskId": "k1", "taskType": "local_workflow", "workflowName": "tidy-up", "runId": "wf_1"}}));
        for l in [json!({"type": "launched"}), json!({"type": "started", "agentId": "a1", "label": "rename:a", "phase": "Rename"}), json!({"type": "result", "agentId": "a1", "result": "ok"}), json!({"type": "started", "agentId": "a2", "label": "check:a", "phase": "Check"})] {
            if let Some(e) = journal("wf_1", &l) {
                store.apply("s", e);
            }
        }
        let r = &store.get("s").unwrap().runs[0];
        let states: Vec<_> = r.agents.iter().map(|a| (a.label.as_str(), a.state.as_str())).collect();
        assert_eq!((r.run.as_str(), r.phases.len(), states), ("wf_1", 3, vec![("rename:a", "done"), ("check:a", "running")]));
        let done = json!({"runId": "wf_1", "taskId": "k1", "workflowName": "tidy-up", "status": "completed", "phases": [{"title": "Rename"}, {"title": "Check"}, {"title": "Ship"}],
            "workflowProgress": [{"type": "workflow_agent", "index": 2, "label": "check:a", "phaseTitle": "Check", "agentId": "a2", "model": "claude-haiku-5-5", "state": "error"}]});
        store.apply("s", run_file(&done));
        let r = &store.get("s").unwrap().runs[0];
        assert_eq!((store.get("s").unwrap().runs.len(), r.state.as_str(), r.agents[1].state.as_str(), r.agents[1].model.as_str()), (1, "done", "failed", "claude-haiku-5-5"));
    }

    #[test]
    fn teammates_and_their_messages_come_from_send_message_and_teammate_tags() {
        let mut store = session();
        store.apply_line("s", &json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "Agent", "input": {"description": "Write the parser", "name": "parser", "prompt": "go"}}]}}));
        store.apply_line("s", &json!({"type": "assistant", "timestamp": "2026-12-09T10:00:00Z", "message": {"content": [{"type": "tool_use", "id": "t2", "name": "SendMessage", "input": {"to": "parser", "message": "Start with the header", "summary": "start"}}]}}));
        store.apply_line("s", &json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t3", "name": "SendMessage", "input": {"to": "parser", "message": {"type": "shutdown_request", "reason": "done"}, "summary": "Ask parser to stop"}}]}}));
        let tag = "<teammate-message teammate_id=\"parser\" color=\"blue\" summary=\"header done\">\nThe header parses now.\n</teammate-message>";
        store.apply_line("s", &json!({"type": "user", "timestamp": "2026-12-09T10:01:00Z", "message": {"content": tag}}));
        store.apply_line("t1", &json!({"type": "user", "timestamp": "2026-12-09T10:00:02Z", "message": {"content": "<teammate-message teammate_id=\"team-lead\">Start with the header</teammate-message>"}}));
        let s = store.get("s").unwrap();
        assert_eq!(store.get("t1").unwrap().name, "parser");
        let said: Vec<_> = s.mail.iter().map(|m| (m.from.as_str(), m.to.as_str(), m.text.as_str())).collect();
        assert_eq!(said, [("", "parser", "Start with the header"), ("", "parser", "Ask parser to stop"), ("parser", "", "The header parses now.")], "the receiver's copy is not a second message");
        assert!(s.messages.iter().all(|m| !m.text.contains("teammate-message")), "the tag is not a chat line");
        assert_eq!(s.mail[0].at, instant("2026-12-09T10:00:00Z").unwrap());
    }

    #[test]
    fn steps_show_the_main_argument() {
        let long = format!("cd /work/api; {}\ncargo test", "echo step; ".repeat(20));
        assert_eq!(whole_call(&json!({"command": long, "timeout": 5000})), format!("{long}\ntimeout: 5000"), "every line of a long command, and its other inputs");
        assert_eq!(whole_call(&json!({"command": "cargo test"})), "", "a call that is all shown already is not kept twice");
        assert_eq!(whole_call(&json!({"file_path": "/work/a.rs", "old_string": "a", "new_string": "b"})), "/work/a.rs", "the change itself is in the diff");
        assert_eq!(whole_call(&json!({"x": 1, "deep": {"y": [2]}})), "x: 1\ndeep: {\"y\":[2]}");
        assert_eq!(whole_call(&json!({"command": "é".repeat(9_000)})).chars().count(), WHOLE + 1);
        assert_eq!(main_arg(&json!({"file_path": "C:\\work\\src\\main.rs"})), "main.rs");
        assert_eq!(main_arg(&json!({"command": "cargo test\necho done"})), "cargo test");
        assert_eq!(main_arg(&json!({"other": 1})), "");
    }

    #[test]
    fn a_prompt_sent_with_an_image_reads_back_as_its_text() {
        let said = |content: Value| parse(&json!({"type": "user", "message": {"content": content}}), "s").into_iter().find_map(|(_, e)| if let AgentEvent::Text(m) = e { Some(m.text) } else { None });
        assert_eq!(said(json!([{"type": "text", "text": "see C:\\a.png"}, {"type": "image", "source": {}}])).as_deref(), Some("see C:\\a.png"));
        assert_eq!(said(json!([{"type": "text", "text": "[Request interrupted by user]"}])), None, "text blocks alone stay hidden as before");
    }

    #[test]
    fn a_picture_a_tool_sends_back_is_kept_as_a_file_under_its_call() {
        let mut store = session();
        store.apply_line("s", &json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Looking"}, {"type": "tool_use", "id": "t1", "name": "Read", "input": {"file_path": "a.png"}}]}}));
        let after = store.get("s").unwrap().messages.len();
        let line = json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": [{"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "iVBORw0KGgo="}}, {"type": "image", "source": {"type": "base64", "media_type": "text/html", "data": "PGI+"}}]}]}});
        store.apply_line("s", &line);
        store.apply_line("s", &line);
        let a = store.get("s").unwrap();
        assert_eq!(a.shots.len(), 1, "read twice it is kept once, and only pictures are kept");
        assert_eq!((a.shots[0].0, std::fs::read(&a.shots[0].1).ok().as_deref()), (after, Some(&b"\x89PNG\r\n\x1a\n"[..])));
    }
}
