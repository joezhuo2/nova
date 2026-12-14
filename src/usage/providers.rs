use super::sqlite;
use super::{Kind, Reply, Tokens, Transcript, fnv, list};
use serde_json::Value;
use std::collections::HashMap;
use std::io::BufRead;
use std::path::{Path, PathBuf};

pub const QUIET: [&str; 2] = ["kiro", "antigravity"];

fn at(v: &Value) -> u64 {
    v.as_str().and_then(crate::agents::parse::instant).unwrap_or(0)
}

fn n(v: &Value, k: &str) -> u64 {
    v[k].as_u64().unwrap_or(0)
}

fn json(path: &Path) -> Value {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn lines(read: impl BufRead, mut each: impl FnMut(&str)) {
    let mut buf = Vec::new();
    let mut read = read;
    while read.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
        each(std::str::from_utf8(&buf).unwrap_or_default());
        buf.clear();
    }
}

pub fn found(home: &Path) -> Vec<(PathBuf, Kind)> {
    let dirs = |p: PathBuf| list(&p).into_iter().filter(|e| e.1).map(|e| e.0).collect::<Vec<_>>();
    let mut out = Vec::new();
    for d in dirs(home.join(".gemini").join("tmp")) {
        out.extend(list(&d.join("chats")).into_iter().filter(|(p, dir)| !dir && super::jsonl(p)).map(|(p, _)| (p, Kind::Gemini)));
    }
    out.extend(dirs(home.join(".copilot").join("session-state")).into_iter().map(|d| (d.join("events.jsonl"), Kind::Copilot)));
    for d in dirs(home.join(".grok").join("sessions")).into_iter().flat_map(dirs) {
        let usage = d.join("usage.json");
        out.push((if usage.is_file() { usage } else { d.join("summary.json") }, Kind::Grok));
    }
    out.extend(dirs(home.join(".kiro").join("sessions")).into_iter().flat_map(dirs).map(|d| (d.join("messages.jsonl"), Kind::Kiro)));
    out.push((home.join(".local").join("share").join("opencode").join("opencode.db"), Kind::Opencode));
    out.push((home.join(".gemini").join("antigravity-cli").join("conversation_summaries.db"), Kind::Antigravity));
    out
}

pub fn read(path: &Path, kind: Kind) -> Vec<Transcript> {
    let key = path.display().to_string();
    let file = || std::fs::File::open(path).ok().map(std::io::BufReader::new);
    match kind {
        Kind::Gemini => {
            let root = path.parent().and_then(Path::parent).map(|d| std::fs::read_to_string(d.join(".project_root")).unwrap_or_default());
            file().map(|r| gemini(r, &key, root.unwrap_or_default().trim().to_string())).into_iter().collect()
        }
        Kind::Copilot => file().map(|r| copilot(r, &key)).into_iter().collect(),
        Kind::Grok => path.parent().map(|d| grok(&json(&d.join("summary.json")), &json(&d.join("usage.json")), &key)).into_iter().collect(),
        Kind::Kiro => {
            let info = path.parent().map_or(Value::Null, |d| json(&d.join("session.json")));
            file().map(|r| kiro(r, &key, &info)).into_iter().collect()
        }
        Kind::Opencode => sqlite::open(path).map_or_else(Vec::new, |db| opencode(&db)),
        Kind::Antigravity => sqlite::open(path).map_or_else(Vec::new, |db| antigravity(&db)),
        Kind::Chats => chats(&std::fs::read_to_string(path).unwrap_or_default()),
        Kind::Claude(_) | Kind::Codex => Vec::new(),
    }
}

fn transcript(provider: &str, project: &str) -> Transcript {
    Transcript { provider: provider.into(), session: true, project: clean(project), ..Transcript::default() }
}

pub fn gemini(read: impl BufRead, key: &str, project: String) -> Transcript {
    let mut t = transcript("gemini", &project);
    let (mut model, mut prompts, mut replies) = (String::from("gemini:"), HashMap::new(), HashMap::<String, Reply>::new());
    lines(read, |line| {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        t.session &= v["kind"] != "subagent";
        let Some(id) = v["id"].as_str() else { return };
        match v["type"].as_str() {
            Some("user") => _ = prompts.insert(id.to_string(), at(&v["timestamp"])),
            Some("gemini") => {
                model = v["model"].as_str().map_or(model.clone(), |m| format!("gemini:{m}"));
                let k = &v["tokens"];
                let tokens = Tokens { input: (n(k, "input") + n(k, "tool")).saturating_sub(n(k, "cached")), output: n(k, "output") + n(k, "thoughts"), write: 0, read: n(k, "cached") };
                replies.insert(id.to_string(), Reply { id: fnv(&format!("{key}#{id}")), at: at(&v["timestamp"]), model: model.clone(), tokens });
            }
            _ => {}
        }
    });
    t.prompts = prompts.into_values().collect();
    t.replies = replies.into_values().collect();
    t.prompts.sort_unstable();
    t.replies.sort_by_key(|r| (r.at, r.id));
    t
}

fn usage(u: &Value) -> Tokens {
    let (read, write) = (n(u, "cacheReadTokens"), n(u, "cacheWriteTokens"));
    Tokens { input: n(u, "inputTokens").saturating_sub(read + write), output: n(u, "outputTokens"), write, read }
}

pub fn copilot(read: impl BufRead, key: &str) -> Transcript {
    let mut t = transcript("copilot", "");
    let mut shutdown = None;
    lines(read, |line| {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        let (d, when) = (&v["data"], at(&v["timestamp"]));
        match v["type"].as_str() {
            Some("session.start") => t.project = clean(d["context"]["cwd"].as_str().unwrap_or_default()),
            Some("user.message") => t.prompts.push(when),
            Some("session.usage_record") => {
                let u = &d["usage"];
                let id = fnv(&format!("{key}#{}", t.replies.len()));
                t.replies.push(Reply { id, at: when, model: format!("copilot:{}", u["model"].as_str().unwrap_or_default()), tokens: usage(u) });
            }
            Some("session.shutdown") => shutdown = Some((d["modelMetrics"].clone(), when)),
            _ => {}
        }
    });
    if let Some((Value::Object(m), when)) = shutdown.filter(|_| t.replies.is_empty()) {
        for (i, (model, x)) in m.iter().enumerate() {
            t.replies.push(Reply { id: fnv(&format!("{key}#end{i}")), at: when, model: format!("copilot:{model}"), tokens: usage(&x["usage"]) });
        }
    }
    t
}

pub fn grok(summary: &Value, usage: &Value, key: &str) -> Transcript {
    let mut t = transcript("grok", summary["info"]["cwd"].as_str().unwrap_or_default());
    for (i, turn) in usage["turns"].as_array().into_iter().flatten().enumerate() {
        let tokens = |u: &Value| {
            let read = n(u, "cachedReadTokens");
            Tokens { input: n(u, "inputTokens").saturating_sub(read), output: n(u, "outputTokens"), write: n(u, "cacheCreationTokens"), read }
        };
        let by: Vec<(String, Tokens)> = match turn["modelUsage"].as_object().filter(|m| !m.is_empty()) {
            Some(m) => m.iter().map(|(k, u)| (k.clone(), tokens(u))).collect(),
            None => vec![(turn["primaryModelId"].as_str().unwrap_or_default().to_string(), tokens(turn))],
        };
        for (j, (model, tokens)) in by.into_iter().enumerate() {
            t.replies.push(Reply { id: fnv(&format!("{key}#{i}.{j}")), at: at(&turn["endedAt"]), model: format!("grok:{model}"), tokens });
        }
    }
    let said = summary["num_chat_messages"].as_u64().or(summary["num_messages"].as_u64()).unwrap_or(0) as usize;
    t.prompts = vec![at(&summary["created_at"]); said.saturating_sub(t.replies.len())];
    t
}

pub fn kiro(read: impl BufRead, key: &str, info: &Value) -> Transcript {
    let mut t = transcript("kiro", info["workspacePaths"][0].as_str().or(info["cwd"].as_str()).unwrap_or_default());
    let model = format!("kiro:{}", info["modelId"].as_str().unwrap_or_default());
    lines(read, |line| {
        if !line.contains("\"user\"") && !line.contains("\"assistant\"") {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        match v["payload"]["type"].as_str() {
            Some("user") => t.prompts.push(at(&v["timestamp"])),
            Some("assistant") => {
                let id = fnv(&format!("{key}#{}", t.replies.len()));
                t.replies.push(Reply { id, at: at(&v["timestamp"]), model: model.clone(), tokens: Tokens::default() });
            }
            _ => {}
        }
    });
    t
}

pub fn opencode(db: &sqlite::Db) -> Vec<Transcript> {
    let mut by: HashMap<String, Transcript> = HashMap::new();
    if let Some(s) = db.table("session") {
        for r in &s.rows {
            let mut t = transcript("opencode", s.get(r, "directory").text());
            t.session = s.get(r, "parent_id").text().is_empty();
            by.insert(s.get(r, "id").text().to_string(), t);
        }
    }
    let Some(m) = db.table("message") else { return Vec::new() };
    for r in &m.rows {
        let Ok(v) = serde_json::from_str::<Value>(m.get(r, "data").text()) else { continue };
        let when = m.get(r, "time_created").int().unwrap_or(0).max(0) as u64 / 1000;
        let t = by.entry(m.get(r, "session_id").text().to_string()).or_insert_with(|| transcript("opencode", ""));
        if t.project.is_empty() {
            t.project = clean(v["path"]["cwd"].as_str().unwrap_or_default());
        }
        match v["role"].as_str() {
            Some("user") => t.prompts.push(when),
            Some("assistant") => {
                let k = &v["tokens"];
                let tokens = Tokens { input: n(k, "input"), output: n(k, "output") + n(k, "reasoning"), write: n(&k["cache"], "write"), read: n(&k["cache"], "read") };
                let model = format!("opencode:{}/{}", v["providerID"].as_str().unwrap_or_default(), v["modelID"].as_str().unwrap_or_default());
                t.replies.push(Reply { id: fnv(m.get(r, "id").text()), at: when, model, tokens });
            }
            _ => {}
        }
    }
    let mut out: Vec<Transcript> = by.into_values().collect();
    out.sort_by_key(|t| t.prompts.iter().chain(t.replies.iter().map(|r| &r.at)).min().copied());
    out
}

fn folder(uri: &str) -> String {
    let path = uri.strip_prefix("file://").unwrap_or(uri);
    let path = if path.get(2..3) == Some(":") { &path[1..] } else { path };
    let mut bytes = Vec::new();
    let mut it = path.bytes();
    while let Some(b) = it.next() {
        let hex = (b == b'%').then(|| it.clone().take(2).collect::<Vec<u8>>()).and_then(|h| u8::from_str_radix(std::str::from_utf8(&h).ok()?, 16).ok());
        match hex {
            Some(x) => {
                bytes.push(x);
                it.nth(1);
            }
            None => bytes.push(b),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn antigravity(db: &sqlite::Db) -> Vec<Transcript> {
    let Some(s) = db.table("conversation_summaries") else { return Vec::new() };
    let mut out = Vec::new();
    for r in &s.rows {
        let uris: Value = serde_json::from_str(s.get(r, "workspace_uris").text()).unwrap_or_default();
        let mut t = transcript("antigravity", &folder(uris[0].as_str().unwrap_or_default()));
        t.session = s.get(r, "parent_conversation_id").text().is_empty();
        let when = crate::agents::parse::instant(&s.get(r, "last_modified_time").text().replacen(' ', "T", 1)).unwrap_or(0);
        t.prompts = vec![when; s.get(r, "step_count").int().unwrap_or(0).clamp(0, 100_000) as usize];
        out.push(t);
    }
    out
}

pub fn chats(text: &str) -> Vec<Transcript> {
    let all: Value = serde_json::from_str(text).unwrap_or_default();
    let mut out = Vec::new();
    for c in all.as_array().into_iter().flatten() {
        let model = c["model"].as_str().unwrap_or_default();
        let Some((p, _)) = crate::agents::acp::provider(model) else { continue };
        let mut t = transcript(p.id, c["folder"].as_str().unwrap_or_default());
        let when = c["when"].as_u64().unwrap_or(0);
        for (i, m) in c["said"].as_array().into_iter().flatten().enumerate() {
            let at = m[2].as_u64().filter(|&a| a > 0).unwrap_or(when);
            match m[0].as_bool() {
                Some(true) => t.prompts.push(at),
                Some(false) => t.replies.push(Reply { id: fnv(&format!("nova:{}#{i}", c["id"].as_str().unwrap_or_default())), at, model: model.into(), tokens: Tokens::default() }),
                None => {}
            }
        }
        if t.prompts.is_empty() && t.replies.is_empty() {
            t.prompts.push(when);
        }
        out.push(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::sqlite::Cell;
    use super::*;

    fn day(t: &str) -> u64 {
        crate::agents::parse::instant(t).unwrap()
    }

    #[test]
    fn gemini_keeps_the_last_copy_of_a_message_and_splits_cached_and_thought_tokens() {
        let text = concat!(
            r#"{"sessionId":"s","projectHash":"h","startTime":"2026-12-08T03:00:00Z","kind":"main"}"#, "\n",
            r#"{"id":"u1","timestamp":"2026-12-08T03:00:01Z","type":"user","content":[{"text":"hi"}]}"#, "\n",
            r#"{"id":"g1","timestamp":"2026-12-08T03:00:05Z","type":"gemini","content":"","tokens":{"input":100,"output":5,"cached":0,"thoughts":1,"tool":0,"total":106},"model":"gemini-3.8-flash"}"#, "\n",
            r#"{"id":"g1","timestamp":"2026-12-08T03:00:06Z","type":"gemini","content":"ok","tokens":{"input":1000,"output":20,"cached":600,"thoughts":7,"tool":3,"total":1030},"model":"gemini-3.8-flash"}"#, "\n",
            r#"{"$set":{"lastUpdated":"2026-12-08T03:00:06Z"}}"#, "\n",
            r#"{"id":"g2","timestamp":"2026-12-08T03:01:00Z","type":"gemini","content":[],"tokens":{"input":50,"output":0,"cached":0,"thoughts":0,"tool":0,"total":50}}"#, "\n",
        );
        let t = gemini(text.as_bytes(), "k", r"C:\work\nova".into());
        assert_eq!((t.provider.as_str(), t.project.as_str(), t.prompts.len(), t.replies.len()), ("gemini", r"C:\work\nova", 1, 2));
        assert_eq!(t.replies[0].tokens, Tokens { input: 403, output: 27, write: 0, read: 600 });
        assert_eq!(t.replies[1].model, "gemini:gemini-3.8-flash", "a reply without a model keeps the last one");
    }

    #[test]
    fn copilot_counts_each_request_or_else_the_shutdown_totals() {
        let start = r#"{"type":"session.start","data":{"context":{"cwd":"C:\\work"}},"timestamp":"2026-12-08T03:00:00Z"}"#;
        let user = r#"{"type":"user.message","data":{"content":"x"},"timestamp":"2026-12-08T03:00:01Z"}"#;
        let record = r#"{"type":"session.usage_record","data":{"usage":{"model":"gpt-5.6-luna","inputTokens":18642,"outputTokens":48,"cacheReadTokens":0,"cacheWriteTokens":18639}},"timestamp":"2026-12-08T03:00:04Z"}"#;
        let end = r#"{"type":"session.shutdown","data":{"modelMetrics":{"gpt-5.6-luna":{"usage":{"inputTokens":77404,"outputTokens":217,"cacheReadTokens":57910,"cacheWriteTokens":19482}}}},"timestamp":"2026-12-08T03:09:00Z"}"#;
        let t = copilot([start, user, record, end].join("\n").as_bytes(), "k");
        assert_eq!((t.project.as_str(), t.prompts.len(), t.replies.len()), (r"C:\work", 1, 1));
        assert_eq!((t.replies[0].model.as_str(), t.replies[0].tokens), ("copilot:gpt-5.6-luna", Tokens { input: 3, output: 48, write: 18639, read: 0 }));
        let t = copilot([start, user, end].join("\n").as_bytes(), "k");
        assert_eq!((t.replies.len(), t.replies[0].tokens.counted(), t.replies[0].at), (1, 12 + 217 + 19482, day("2026-12-08T03:09:00Z")));
    }

    #[test]
    fn grok_reads_tokens_per_turn_and_messages_from_the_summary() {
        let summary: Value = serde_json::from_str(r#"{"info":{"cwd":"C:\\work"},"created_at":"2026-12-09T02:45:32.0082116Z","num_chat_messages":7}"#).unwrap();
        let usage: Value = serde_json::from_str(r#"{"turns":[{"endedAt":"2026-12-09T02:45:52.214703500+00:00","primaryModelId":"grok-4.7","modelUsage":{"grok-4.7":{"inputTokens":28350,"outputTokens":213,"cachedReadTokens":1664,"cacheCreationTokens":0}}}]}"#).unwrap();
        let t = grok(&summary, &usage, "k");
        assert_eq!((t.replies.len(), t.prompts.len(), t.replies[0].model.as_str()), (1, 6, "grok:grok-4.7"));
        assert_eq!((t.replies[0].tokens, t.replies[0].at), (Tokens { input: 26686, output: 213, write: 0, read: 1664 }, day("2026-12-09T02:45:52Z")));
        let t = grok(&summary, &Value::Null, "k");
        assert_eq!((t.replies.len(), t.prompts.len()), (0, 7), "no usage file still counts the session's messages");
    }

    #[test]
    fn kiro_counts_prompts_and_replies_without_tokens() {
        let info: Value = serde_json::from_str(r#"{"workspacePaths":["C:\\work"],"modelId":"claude-opus-5.5"}"#).unwrap();
        let text = [
            r#"{"id":"1","timestamp":"2026-12-08T03:00:00Z","payload":{"type":"user","content":"x"}}"#,
            r#"{"id":"2","timestamp":"2026-12-08T03:00:01Z","payload":{"type":"assistant","content":"y"}}"#,
            r#"{"id":"3","timestamp":"2026-12-08T03:00:02Z","payload":{"type":"tool_call","toolName":"user"}}"#,
            r#"{"id":"4","timestamp":"2026-12-08T03:00:03Z","payload":{"type":"usage_summary","promptTurnSummaries":[{"unit":"credit","usage":4.9}]}}"#,
        ]
        .join("\n");
        let t = kiro(text.as_bytes(), "k", &info);
        assert_eq!((t.project.as_str(), t.prompts.len(), t.replies.len(), t.replies[0].model.as_str(), t.replies[0].tokens.counted()), (r"C:\work", 1, 1, "kiro:claude-opus-5.5", 0));
    }

    #[test]
    fn opencode_and_antigravity_are_read_from_their_sqlite_files() {
        let dir = std::env::temp_dir().join(format!("nova-usage-sqlite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = |s: &str| Cell::Text(s.into());
        let db = dir.join("opencode.db");
        let user = r#"{"role":"user","time":{"created":1795473499812}}"#;
        let reply = r#"{"role":"assistant","path":{"cwd":"C:\\work"},"tokens":{"total":20893,"input":18964,"output":78,"reasoning":59,"cache":{"write":0,"read":1792}},"modelID":"deepseek-v4.1-flash-free","providerID":"opencode"}"#;
        let rows = vec![vec![t("m1"), t("s1"), Cell::Int(1_795_473_499_812), t(user)], vec![t("m2"), t("s1"), Cell::Int(1_795_473_500_000), t(reply)], vec![t("m3"), t("s2"), Cell::Int(1_795_473_600_000), t(reply)]];
        sqlite::tests::write(&db, "message", "`id` text PRIMARY KEY, `session_id` text NOT NULL, `time_created` integer NOT NULL, `data` text NOT NULL", &rows, None);
        let all = opencode(&sqlite::open(&db).unwrap());
        assert_eq!(all.iter().map(|t| (t.project.as_str(), t.prompts.len(), t.replies.len())).collect::<Vec<_>>(), [(r"C:\work", 1, 1), (r"C:\work", 0, 1)]);
        assert_eq!((all[0].replies[0].model.as_str(), all[0].replies[0].tokens, all[0].prompts[0]), ("opencode:opencode/deepseek-v4.1-flash-free", Tokens { input: 18964, output: 137, write: 0, read: 1792 }, 1_795_473_499));
        let db = dir.join("conversation_summaries.db");
        let rows = vec![
            vec![t("c1"), Cell::Int(4), t("2026-12-09 02:38:22.9500809+00:00"), t(r#"["file:///c:/Users/Joe/My%20Code"]"#), t("")],
            vec![t("c2"), Cell::Int(0), t("0001-01-01 00:00:00+00:00"), t("[]"), t("c1")],
        ];
        sqlite::tests::write(&db, "conversation_summaries", "`conversation_id` text,`step_count` integer NOT NULL DEFAULT 0,`last_modified_time` datetime NOT NULL,`workspace_uris` text NOT NULL,`parent_conversation_id` text NOT NULL DEFAULT \"\"", &rows, None);
        let all = antigravity(&sqlite::open(&db).unwrap());
        assert_eq!(all.iter().map(|t| (t.project.as_str(), t.session, t.prompts.len())).collect::<Vec<_>>(), [("c:/Users/Joe/My Code", true, 4), ("", false, 0)]);
        assert_eq!(all[0].prompts[0], day("2026-12-09T02:38:22Z"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn chats_nova_kept_count_only_for_acp_providers() {
        let text = r#"[{"id":"n1","sid":"s","folder":"C:\\work","model":"qwen:qwen3-coder","when":500,"said":[[true,"hi",100],[false,"yo",0]]},{"id":"n2","sid":"s","folder":"C:\\x","model":"claude-opus-5-5","when":9}]"#;
        let all = chats(text);
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].provider.as_str(), all[0].prompts.clone(), all[0].replies.iter().map(|r| r.at).collect::<Vec<_>>()), ("qwen", vec![100], vec![500]));
    }
}
