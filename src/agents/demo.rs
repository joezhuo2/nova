use super::{AgentEvent as E, Mail, Message, Permission, Run, RunAgent, Source, Status, Step, Store, Todo, Usage, Window};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq)]
enum State {
    Working,
    Waiting,
    Asking,
    Done,
    Error,
}

const REPLY: &str = r#"Rate limiting is in place. Each key gets a **token bucket** that refills once a second.

- `limits.rs` holds the bucket and its tests
- the middleware answers `429` with a `Retry-After` header

```rust
pub fn allow(&mut self, now: Instant) -> bool {
    self.refill(now);
    let ok = self.tokens >= 1.0;
    self.tokens -= if ok { 1.0 } else { 0.0 };
    ok
}
```

| Plan | Requests per minute |
|---|---|
| Free | 60 |
| Pro | 600 |"#;

const WHERE: &str = r"The bucket is in src/limits.rs:79 and the middleware asks it at `src\middleware.rs:12:5` before each request. The bucket tests are in [tests/limits.rs](tests/limits.rs#L1). An empty bucket answers 429 until the bucket refills.";

type Row =(&'static str, &'static str, &'static str, &'static str, u64, &'static str, &'static str, State);

const AGENTS: [Row; 10] = [
    ("orbit-api", "claude-fable-5-2", "high", "Add rate limiting to the API", 412_000, "Add per-key rate limiting to the public API.", REPLY, State::Working),
    ("orbit-api", "claude-sonnet-5-5", "medium", "Fix the flaky checkout test", 96_000, "The checkout test fails about one run in five. Find out why.", "The test raced the payment mock. It now waits for the mock to be ready.", State::Waiting),
    ("orbit-api", "claude-opus-5-5", "high", "Review the auth middleware", 268_000, "Review the auth middleware for missing checks.", "I want to run the test suite before I report.", State::Asking),
    ("lumen-web", "claude-opus-5-5", "high", "Move the settings page to design tokens", 540_000, "Replace the hard-coded colours on the settings page with tokens.", "Replacing the colours in `settings.css` with the theme tokens now.", State::Working),
    ("lumen-web", "claude-haiku-5-5", "low", "Write the release notes", 38_000, "Write release notes for 2.4 from the merged pull requests.", "The notes are in `CHANGELOG.md` under **2.4.0**.", State::Done),
    ("lumen-web", "claude-sonnet-5-5", "medium", "Add keyboard shortcuts to the editor", 131_000, "Add shortcuts for bold, italic and link.", "Shortcuts are registered. Writing the tests for them now.", State::Working),
    ("tide-cli", "claude-fable-5-2", "high", "Profile the cold start", 655_000, "Find out why the first command takes two seconds.", "Most of the time goes to loading every plugin up front. Measuring a lazy load.", State::Working),
    ("tide-cli", "claude-sonnet-5-5", "medium", "Refactor the config loader", 74_000, "Split the config loader into parse and validate steps.", "The build failed: `validate` is missing a case for nested tables.", State::Error),
    ("field-notes", "claude-haiku-5-5", "low", "Check the reading list links", 22_000, "Open each link in the reading list and note the dead ones.", "Opening the first link in Chrome.", State::Asking),
    ("orbit-api", "claude-opus-5-5", "high", "Coordinator: orbit-api", 64_000, "Ship rate limiting this week: the limiter, the flaky test and an auth review.", "Three threads are on it. The limiter is being built, the flaky test is fixed and ready for your review, and the auth review needs you to allow a test run.", State::Waiting),
];

const TOOLS: [(&str, &str); 6] = [
    ("Read", "src/limits.rs"),
    ("Grep", "retry_after"),
    ("Edit", "src/middleware.rs"),
    ("Bash", "cargo test limits"),
    ("Read", "tests/limits.rs"),
    ("Edit", "src/limits.rs"),
];

const FILES: [(&str, u32, u32); 4] = [("src/limits.rs", 118, 0), ("src/middleware.rs", 34, 9), ("tests/limits.rs", 76, 0), ("src/config.rs", 12, 3)];

const SOURCE: &str = r#"use std::time::Instant;

/// A token bucket for one API key: it holds up to `capacity` tokens and refills `rate` of them each second.
pub struct Bucket {
    capacity: f64,
    rate: f64,
    tokens: f64,
    last: Instant,
}

impl Bucket {
    pub fn new(capacity: f64, rate: f64) -> Self {
        Bucket { capacity, rate, tokens: capacity, last: Instant::now() }
    }

    fn refill(&mut self, now: Instant) {
        let secs = now.duration_since(self.last).as_secs_f64();
        self.tokens = (self.tokens + secs * self.rate).min(self.capacity);
        self.last = now;
    }

    // one request takes one token; with none left the caller answers 429
    pub fn allow(&mut self, now: Instant) -> bool {
        self.refill(now);
        let ok = self.tokens >= 1.0;
        self.tokens -= if ok { 1.0 } else { 0.0 };
        ok
    }

    pub fn retry_after(&self) -> u64 {
        ((1.0 - self.tokens) / self.rate).ceil().max(0.0) as u64
    }
}
"#;
const NOTEBOOK: &str = r###"{"nbformat": 4, "nbformat_minor": 5, "metadata": {"language_info": {"name": "python"}}, "cells": [
  {"cell_type": "markdown", "id": "intro", "metadata": {}, "source": ["## Request log\n", "Counts the 429 answers per key over the last day."]},
  {"cell_type": "code", "id": "load", "execution_count": 1, "metadata": {}, "source": ["import pandas as pd\n", "log = pd.read_csv(\"requests.csv\")\n", "print(len(log), \"requests\")"], "outputs": [{"output_type": "stream", "name": "stdout", "text": ["48210 requests\n"]}]},
  {"cell_type": "code", "id": "count", "execution_count": 2, "metadata": {}, "source": "limited = log[log.status == 429]\nlimited.groupby(\"key\").size().nlargest(3)", "outputs": [{"output_type": "execute_result", "execution_count": 2, "metadata": {}, "data": {"text/plain": ["key\n", "k_93  412\n", "k_17  250\n", "k_02   98"]}}]},
  {"cell_type": "code", "id": "plot", "execution_count": 3, "metadata": {}, "source": "limited.resample(\"1h\", on=\"at\").size().plot()", "outputs": [{"output_type": "display_data", "metadata": {}, "data": {"image/png": "iVBORw0KGgo=", "text/plain": ["<Figure size 640x480>"]}}]},
  {"cell_type": "code", "id": "retry", "execution_count": 4, "metadata": {}, "source": "log.retry_after.mean()", "outputs": [{"output_type": "error", "ename": "AttributeError", "evalue": "'DataFrame' object has no attribute 'retry_after'", "traceback": ["\u001b[0;31mAttributeError\u001b[0m: 'DataFrame' object has no attribute 'retry_after'"]}]}
]}"###;
const PNG: &[u8] =b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x10\0\0\0\x10\x08\x06\0\0\0";

pub fn folder(folder: &std::path::Path) -> Option<std::path::PathBuf> {
    Some(demo_dir()?.join(folder.file_name()?))
}

pub fn fixture(folder: &std::path::Path, rel: &std::path::Path) -> Option<std::path::PathBuf> {
    let path = self::folder(folder).filter(|_| rel.is_relative())?.join(rel);
    if !path.exists() {
        std::fs::create_dir_all(path.parent()?).ok()?;
        let body = match rel.extension().and_then(|e| e.to_str()) {
            Some("png") => PNG,
            Some("ipynb") => NOTEBOOK.as_bytes(),
            _ => SOURCE.as_bytes(),
        };
        std::fs::write(&path, body).ok()?;
    }
    Some(path)
}

const SUBAGENTS: [(usize, &str, &str, &str, Status); 6] = [
    (0, "Survey the existing middleware", "claude-haiku-5-5", "Explore", Status::Done),
    (0, "Write the bucket tests", "claude-sonnet-5-5", "general-purpose", Status::Working),
    (6, "Time each plugin load", "claude-haiku-5-5", "general-purpose", Status::Working),
    (0, "Check the Retry-After format", "claude-haiku-5-5", "general-purpose", Status::Error),
    (0, "Read the 429 guidance", "claude-haiku-5-5", "Explore", Status::Done),
    (0, "Benchmark the bucket", "claude-sonnet-5-5", "general-purpose", Status::Working),
];

const TEAM: [(&str, &str, &str, Status); 2] = [
    ("tokens", "Map the colours to tokens", "claude-sonnet-5-5", Status::Working),
    ("contrast", "Check contrast in both themes", "claude-haiku-5-5", Status::Done),
];

const MAIL: [(&str, &str, &str, u64); 5] = [
    ("", "tokens", "Map every hard-coded colour in `settings.css` to the nearest theme token, and list the ones with no match.", 540),
    ("tokens", "team-lead", "41 of 44 colours map cleanly. Three greys have no token: #2B2D31, #3A3C42 and #9A9CA3.", 410),
    ("", "contrast", "Once the tokens are in, check the settings page contrast in the light and dark themes.", 380),
    ("contrast", "team-lead", "Both themes pass AA except the disabled button label in dark mode, at 3.9:1.", 200),
    ("", "tokens", "Add the three greys as neutral-750, neutral-700 and neutral-400, then finish the swap.", 90),
];

const RUN: [(&str, &str, &str, &str); 5] = [
    ("time:plugins", "Measure", "done", "claude-haiku-5-5"),
    ("time:config", "Measure", "done", "claude-haiku-5-5"),
    ("time:network", "Measure", "failed", "claude-haiku-5-5"),
    ("lazy:plugins", "Try lazy loads", "running", "claude-sonnet-5-5"),
    ("lazy:themes", "Try lazy loads", "running", "claude-sonnet-5-5"),
];

const ROOT: &str = if cfg!(windows) { "C:\\dev" } else { "/home/you/dev" };

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn store() -> Store {
    let mut store = Store::default();
    for (i, &(folder, model, effort, title, context, ask, reply, state)) in AGENTS.iter().enumerate() {
        let id = format!("demo-{i}");
        let mut on = |e| store.apply(&id, e);
        let place = if folder == "tide-cli" { remotes()[0].remote.path("/home/dev/tide-cli") } else { std::path::Path::new(ROOT).join(folder) };
        on(E::Init { source: Source::Spawned, folder: place.clone(), model: model.into(), mode: "auto".into() });
        on(E::Effort(effort.into()));
        on(E::Title(title.into()));
        on(E::Text(Message { user: true, text: ask.into(), thinking: false, id: Some(format!("demo-ask-{i}")), ..Default::default() }));
        if i == 1 {
            on(E::Text(Message { text: "Conversation compacted · auto · 167.4k tokens before".into(), marker: true, ..Default::default() }));
        }
        on(E::Message { id: "m".into(), context, output: context / 40 });
        for &(tool, arg) in &TOOLS[..3 + i % 4] {
            on(E::Step(Step { tool: tool.into(), arg: arg.into(), ..Default::default() }));
        }
        for &(path, added, removed) in &FILES[i % 3..i % 3 + 2] {
            let body = |n: u32, word: &str| (0..n).map(|k| format!("    let {word}_{k} = step({k});\n")).collect::<String>();
            let (old, new) = (format!("fn update() {{\n    start();\n{}}}\n", body(removed, "old")), format!("fn update() {{\n    start();\n{}}}\n", body(added, "new")));
            on(E::File { path: path.into(), added, removed, hunks: super::diff::hunks(&old, &new) });
        }
        if i == 0 {
            on(E::File { path: "assets/logo.png".into(), added: 0, removed: 0, hunks: Vec::new() });
            on(E::File { path: "notebooks/requests.ipynb".into(), added: 8, removed: 0, hunks: super::diff::hunks("", NOTEBOOK) });
            let cells = super::notebook::file(NOTEBOOK).unwrap_or_default();
            on(E::Step(Step { tool: "Read".into(), arg: "requests.ipynb".into(), detail: cells, ..Default::default() }));
            let edit = serde_json::json!({"notebook_path": "notebooks/requests.ipynb", "cell_id": "retry", "cell_type": "code", "edit_mode": "replace", "new_source": "limited.groupby(\"key\").at.diff().mean()"});
            on(E::Step(Step { tool: "NotebookEdit".into(), arg: "requests.ipynb".into(), detail: super::notebook::edit(&edit), ..Default::default() }));
            for rel in ["src/limits.rs", "src/middleware.rs", "tests/limits.rs"] {
                fixture(&place, std::path::Path::new(rel));
            }
            on(E::Text(Message { text: WHERE.into(), ..Default::default() }));
        }
        on(E::Text(Message { user: false, text: reply.into(), thinking: false, id: None, ..Default::default() }));
        if i == 0 {
            on(E::Text(Message { text: rich(), ..Default::default() }));
        }
        if state == State::Working {
            on(E::Text(Message { user: false, text: "The next step depends on the test results, so run them before changing more code.".into(), thinking: true, id: None, ..Default::default() }));
            let todo = |text: &str, active: &str, status: &str| Todo { id: String::new(), text: text.into(), active: active.into(), status: status.into(), at: None };
            on(E::Todos(vec![todo("Read the loader", "Reading the loader", "completed"), todo("Split the parser", "Splitting the parser", "in_progress"), todo("Run the tests", "Running the tests", "pending")]));
            let started_ms = (now() - 140 - 60 * i as u64) * 1000;
            on(E::Tasks(vec![super::Task { id: format!("demo-task-{i}"), kind: "local_bash".into(), description: "cargo watch -x test".into(), started_ms }]));
        }
        on(E::TurnEnd { duration_ms: 95_000 + 41_000 * i as u64, windows: Vec::new(), error: state == State::Error });
        match state {
            State::Working => on(E::Status(Status::Working)),
            State::Waiting => on(E::Suggest(Some("Run the tests again and fix what fails".into()))),
            State::Error => {}
            State::Done => on(E::Exited),
            State::Asking if folder == "field-notes" => on(E::Permission(Some(Permission {
                request_id: "demo".into(),
                tool: "mcp__claude-in-chrome__navigate".into(),
                description: "Allow Claude in Chrome to navigate on arxiv.org?".into(),
                input: serde_json::json!({ "url": "https://arxiv.org/abs/1706.03762" }),
                tool_use: String::new(),
                suggestions: serde_json::json!([{"type": "addRules", "rules": [{"toolName": super::SITE_RULE, "ruleContent": "arxiv.org"}], "behavior": "allow", "destination": "session"}]),
            }))),
            State::Asking => on(E::Permission(Some(Permission {
                request_id: "demo".into(),
                tool: "Bash".into(),
                description: "Run the test suite".into(),
                input: serde_json::json!({ "command": "cargo test --workspace" }),
                tool_use: String::new(),
                suggestions: serde_json::json!([{"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "cargo test:*"}], "behavior": "allow", "destination": "localSettings"}]),
            }))),
        }
    }
    for (n, &(parent, title, model, kind, state)) in SUBAGENTS.iter().enumerate() {
        let id = format!("demo-sub-{n}");
        store.apply(&format!("demo-{parent}"), E::Subagent { id: id.clone(), title: title.into(), model: Some(model.into()) });
        store.apply(&id, E::Kind(kind.into()));
        store.apply(&id, E::AgentId(format!("ademo{n}")));
        if state != Status::Working {
            store.apply(&id, E::TurnEnd { duration_ms: 38_000 + 17_000 * n as u64, windows: Vec::new(), error: state == Status::Error });
        }
    }
    for (n, &(name, title, model, state)) in TEAM.iter().enumerate() {
        let id = format!("demo-mate-{n}");
        store.apply("demo-3", E::Subagent { id: id.clone(), title: title.into(), model: Some(model.into()) });
        store.apply(&id, E::Name(name.into()));
        store.apply(&id, E::AgentId(format!("ademo-mate{n}")));
        if state == Status::Done {
            store.apply(&id, E::TurnEnd { duration_ms: 64_000, windows: Vec::new(), error: false });
        }
    }
    for &(from, to, text, ago) in &MAIL {
        let sender = TEAM.iter().position(|t| t.0 == from).map_or("demo-3".to_string(), |n| format!("demo-mate-{n}"));
        store.apply(&sender, E::Mail(Mail { from: String::new(), to: to.into(), text: text.into(), at: now() - ago }));
    }
    if let Some(dir) = demo_dir().and_then(|d| crate::context::demo(&d.join("orbit-api"))) {
        store.tasks.insert("demo-0".into(), (dir, false));
    }
    let agents = RUN.iter().enumerate().map(|(n, &(label, phase, state, model))| RunAgent { id: format!("ademo-run-{n}"), label: label.into(), phase: phase.into(), state: state.into(), model: model.into() });
    let phases = ["Measure", "Try lazy loads", "Report"].map(String::from).to_vec();
    store.apply("demo-6", E::Run(Run { call: "demo-run".into(), name: "cold-start-profile".into(), state: "running".into(), phases, agents: agents.collect(), ..Default::default() }));
    let window = |used, left| Window { used, resets_at: now() + left };
    store.usage = Some(Usage { five_hour: window(0.34, 8_100), seven_day: window(0.62, 281_000), fable: Some(window(0.48, 281_000)), credits: Some(super::Credits { used: 12.4, limit: Some(50.0), usd: true }) });
    store.limits.insert("codex".into(), vec![("7d".into(), window(0.18, 412_000)), ("5h".into(), window(0.81, 5_400))]);
    store.limits.insert("kiro".into(), vec![("Credits".into(), window(0.27, 1_900_000))]);
    store
}

pub fn context_use(a: &super::Agent) -> serde_json::Value {
    let (total, max) = (a.context_tokens, a.window());
    let share = |n: u64| total * n / 100;
    let fixed = [("System prompt", 6), ("System tools", 14), ("MCP tools", 11), ("Memory files", 5), ("Skills", 3)].map(|(name, n)| (name, share(n)));
    let said = total - fixed.iter().map(|f| f.1).sum::<u64>();
    let mut categories: Vec<_> = fixed.into_iter().chain([("Messages", said)]).map(|(name, tokens)| serde_json::json!({"name": name, "tokens": tokens, "kind": "used"})).collect();
    let buffer = (max - total).min(33_000);
    categories.push(serde_json::json!({"name": "MCP tools (deferred)", "tokens": 198_746, "kind": "deferred"}));
    categories.push(serde_json::json!({"name": "Autocompact buffer", "tokens": buffer, "kind": "buffer"}));
    categories.push(serde_json::json!({"name": "Free space", "tokens": max - total - buffer, "kind": "free"}));
    serde_json::json!({"subtype": "success", "response": {"totalTokens": total, "maxTokens": max, "percentage": a.context_pct(), "categories": categories}})
}

pub fn tick(store: &mut Store) {
    let t = now() as usize;
    let (tool, arg) = TOOLS[t % TOOLS.len()];
    let due = |(i, a): (usize, &super::Agent)| (a.status == Status::Working && (t + i * 2) % 3 == 0).then(|| a.id.clone());
    for id in store.agents.iter().enumerate().filter_map(due).collect::<Vec<_>>() {
        store.apply(&id, E::Step(Step { tool: tool.into(), arg: arg.into(), ..Default::default() }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_agents_cover_every_status_and_keep_stepping() {
        let mut store = store();
        assert_eq!(store.agents.len(), AGENTS.len() + SUBAGENTS.len() + TEAM.len());
        let team = store.get("demo-3").unwrap();
        let said: Vec<_> = team.mail.iter().map(|m| (m.from.as_str(), m.to.as_str())).collect();
        assert_eq!(said, [("", "tokens"), ("tokens", ""), ("", "contrast"), ("contrast", ""), ("", "tokens")], "the lead is blank and teammates go by name");
        assert_eq!(store.get("demo-6").unwrap().runs[0].agents.len(), RUN.len());
        for s in [Status::Working, Status::Waiting, Status::NeedsPermission, Status::Done, Status::Error] {
            assert!(store.agents.iter().any(|a| a.status == s), "no agent is {}", s.label());
        }
        assert!(store.agents.iter().all(|a| a.folder.starts_with(ROOT) || crate::remote::split(&a.folder).is_some()));
        let steps = |s: &Store| s.agents.iter().map(|a| a.steps_total).sum::<u32>();
        let before = steps(&store);
        tick(&mut store);
        assert!(steps(&store) > before);
        assert!(super::super::notebook::file(NOTEBOOK).is_some_and(|n| n.contains("*image output*") && n.contains("AttributeError")), "the demo notebook reads as cells");
    }
}

pub fn projects() -> Vec<crate::config::Project> {
    use crate::config::Project;
    let at = |name: &str| std::path::Path::new(ROOT).join(name);
    let thread = |id: &str, title: &str, resolved| crate::config::Thread { id: id.into(), title: title.into(), resolved };
    vec![
        Project { name: "orbit-api".into(), folder: at("orbit-api"), pinned: vec![at("orbit-api").join("docs").join("architecture.md"), at("orbit-api").join("src").join("limits.rs")], model: "claude-opus-5-5".into(), effort: "high".into(), folders: vec![at("orbit-docs")], coordinator: "demo-9".into(), threads: vec![thread("demo-old", "Write the API docs", true), thread("demo-2", "Review the auth middleware", false), thread("demo-1", "Fix the flaky checkout test", false), thread("demo-0", "Add rate limiting to the API", false)], ..Project::default() },
        Project { name: "lumen-web".into(), folder: at("lumen-web"), pinned: vec![at("lumen-web").join("DESIGN.md")], effort: "medium".into(), mode: "acceptEdits".into(), ..Project::default() },
        Project { name: "field-notes".into(), folder: at("field-notes"), ..Project::default() },
    ]
}

pub fn remotes() -> Vec<crate::remote::Host> {
    use crate::remote::{Host, Remote};
    vec![
        Host { name: "devbox".into(), remote: Remote::Ssh { target: "dev@devbox.local".into(), port: None }, folder: "/home/dev".into(), password: true },
        Host { name: "Ubuntu".into(), remote: Remote::Wsl { distro: "Ubuntu-24.04".into() }, folder: "~".into(), password: false },
    ]
}

pub fn repo() -> super::git::Repo {
    let failing = vec![("test (windows-latest)".to_string(), String::new())];
    let pr = super::git::Pr { number: 42, url: "https://github.com/example/demo/pull/42".into(), open: true, ci: Some(super::git::Ci::Failing), head: "feat/rate-limit".into(), sha: "d3m0".into(), mergeable: "MERGEABLE".into(), failing, ..Default::default() };
    super::git::Repo { branch: "feat/rate-limit".into(), main_branch: "main".into(), changed: 3, main_root: None, pr: Some(pr) }
}

pub fn undo_plan(a: &super::Agent, at: &str) -> Option<super::undo::Plan> {
    use super::undo::{Fate, Item};
    let mut edited = [Fate::Changed, Fate::Back].into_iter().cycle();
    let mut fate = |p: &str, f: &super::FileStat| match () {
        _ if p.ends_with(".png") => Fate::Binary,
        _ if f.removed == 0 => Fate::Recycle,
        _ => edited.next().unwrap_or_default(),
    };
    let items: Vec<Item> = a.files.iter().map(|(p, f)| Item { path: p.into(), fate: fate(p, f), ..Item::default() }).collect();
    (!items.is_empty()).then(|| super::undo::Plan { items, turns: vec![at.into()] })
}

pub fn servers() -> Vec<super::settings::Server> {
    let row = |name: &str, target: &str, state: &str, scope: &str| super::settings::Server { name: name.into(), target: target.into(), state: state.into(), scope: scope.into() };
    vec![
        row("claude.ai Gmail", "https://gmailmcp.googleapis.com/mcp/v1", "connected", "claude.ai"),
        row("linear", "https://mcp.linear.app/mcp", "needs sign-in", "user"),
        row("context7", "npx -y @upstash/context7-mcp", "off", "user"),
        row("docs", "npx -y docs-server", "connected", "project"),
        row("billing", "https://billing.example.com/mcp", "failed: HTTP 404", "local"),
    ]
}

fn seed(base: std::path::PathBuf, files: &[(&str, &str)]) -> Option<std::path::PathBuf> {
    let fresh = !base.exists();
    for (rel, text) in files.iter().filter(|_| fresh) {
        let path = base.join(rel);
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, text.replace("{base}", &base.to_string_lossy().replace('\\', "\\\\"))).ok()?;
    }
    Some(base)
}

/// A small chart of one key's tokens over a minute, drawn here so the demo bundles no picture.
fn chart() -> Option<std::path::PathBuf> {
    let path = demo_dir()?.join("orbit-api").join("refill.png");
    if !path.exists() {
        let (w, h) = (240.0, 96.0);
        let level = |x: f32| h - 12.0 - (h - 24.0) * ((x / 60.0).fract() * 1.4).min(1.0);
        let img = image::RgbaImage::from_fn(w as u32, h as u32, |x, y| {
            let (x, y) = (x as f32, y as f32);
            match y - level(x) {
                d if d.abs() < 1.2 => image::Rgba([170, 210, 255, 255]),
                d if d > 0.0 && y < h - 12.0 => image::Rgba([170, 210, 255, 24]),
                _ if (y - (h - 12.0)).abs() < 0.6 => image::Rgba([236, 238, 244, 90]),
                _ => image::Rgba([0, 0, 0, 0]),
            }
        });
        std::fs::create_dir_all(path.parent()?).ok()?;
        img.save(&path).ok()?;
    }
    Some(path)
}

fn rich() -> String {
    let chart = chart().map_or(String::new(), |p| format!("![Tokens left in one key's bucket over a minute](<{}>)\n\n", p.display().to_string().replace('\\', "/")));
    format!("Here is how a request moves through the limiter.\n\n{chart}{DIAGRAMS}")
}

const DIAGRAMS: &str = r#"```mermaid
flowchart LR
  A[Request] --> B{Token left?}
  B -- yes --> C[Handle it]
  B -- no --> D[429 with Retry-After]
```

```mermaid
sequenceDiagram
  participant C as Client
  participant A as API
  participant B as Bucket
  C->>A: GET /orders
  A->>B: allow(now)
  B-->>A: false
  A-->>C: 429, retry in 1 s
```

Each key refills at rate $r$ up to its capacity $c$, so after $\Delta t$ seconds it holds $\min(c,\; t + r\,\Delta t)$ tokens. A refused request waits

$$T_{\text{retry}} = \left\lceil \frac{1 - t}{r} \right\rceil$$
"#;

fn demo_dir() -> Option<std::path::PathBuf> {
    Some(crate::config::dir().filter(|_| !cfg!(test))?.join("demo"))
}

pub fn claude_home() -> Option<std::path::PathBuf> {
    seed(demo_dir()?.join("claude"), &[
        ("skills/code-review/SKILL.md", "---\nname: code-review\ndescription: Reviews the current diff for bugs and missing tests before a commit\n---\n\n# Code review\n\n1. Read `git diff`.\n2. List each bug with its file and line.\n3. See [checklist.md](checklist.md).\n"),
        ("skills/code-review/checklist.md", "# Checklist\n\n- Errors handled\n- Tests added\n"),
        ("skills/release-notes/SKILL.md", "---\nname: release-notes\ndescription: Writes release notes from the git log since the last tag\n---\n\nRead `git log $(git describe --tags --abbrev=0)..HEAD`.\n"),
        ("skills/old-notes/notes.txt", "a folder with no SKILL.md\n"),
        ("plugins/installed_plugins.json", r#"{"version": 2, "plugins": {"superpowers@claude-plugins-official": [{"scope": "user", "installPath": "{base}\\plugins\\cache\\superpowers", "version": "5.0.1"}], "pr-review-toolkit@claude-code-plugins": [{"scope": "user", "installPath": "{base}\\plugins\\cache\\pr-review", "version": "1.2.0"}]}}"#),
        ("plugins/cache/superpowers/skills/brainstorming/SKILL.md", "---\nname: brainstorming\ndescription: Turns a rough idea into a design before any code\n---\n"),
        ("plugins/cache/superpowers/skills/systematic-debugging/SKILL.md", "---\nname: systematic-debugging\ndescription: Finds the root cause of a bug before fixing it\n---\n"),
        ("settings.json", r#"{"enabledPlugins": {"superpowers@claude-plugins-official": true, "pr-review-toolkit@claude-code-plugins": false}, "hooks": {"PostToolUse": [{"matcher": "Edit", "hooks": [{"type": "command", "command": "cargo fmt"}]}], "Stop": [{"hooks": [{"type": "command", "command": "say done"}]}]}}"#),
    ])
}

pub fn share_home() -> Option<std::path::PathBuf> {
    seed(demo_dir()?.join("home"), &[
        (".claude.json", r#"{"mcpServers": {"linear": {"type": "http", "url": "https://mcp.linear.app/mcp", "headers": {"Authorization": "Bearer ${LINEAR_TOKEN}"}}, "context7": {"type": "stdio", "command": "npx", "args": ["-y", "@upstash/context7-mcp"], "env": {"CONTEXT7_API_KEY": "${CONTEXT7_API_KEY}"}}}}"#),
        (".codex/config.toml", "# Codex settings\nmodel = \"gpt-6\"\n"),
        (".gemini/settings.json", "{\n  \"ui\": {\"theme\": \"Default\"}\n}\n"),
        (".gemini/config/skills/release-notes/SKILL.md", "---\nname: release-notes\ndescription: An older copy made by hand\n---\n"),
    ])
}

pub fn project_home(folder: &std::path::Path) -> Option<std::path::PathBuf> {
    seed(demo_dir()?.join(folder.file_name()?), &[
        (".claude/skills/api-conventions/SKILL.md", "---\nname: api-conventions\ndescription: How this repo names routes, errors and status codes\n---\n\nRoutes are kebab-case.\n"),
        (".claude/settings.json", r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "npm run lint"}]}]}}"#),
    ])
}

pub fn public_skills() -> Vec<super::skills::Public> {
    [("anthropics/skills", "pdf", 254_093), ("anthropics/skills", "docx", 241_955), ("vercel-labs/skills", "find-skills", 4_866_609)].map(|(source, name, installs)| super::skills::Public { source: source.into(), name: name.into(), installs }).into()
}

pub fn markets() -> Vec<super::skills::Market> {
    let plugins = |all: &[(&str, &str)]| all.iter().map(|(n, d)| (n.to_string(), d.to_string())).collect();
    vec![
        super::skills::Market { name: "claude-plugins-official".into(), source: "anthropics/claude-plugins-official".into(), plugins: plugins(&[("superpowers", "Core skills: TDD, debugging and planning"), ("frontend-design", "Distinctive, production-grade interfaces"), ("commit-commands", "Commit, push and open a pull request")]) },
        super::skills::Market { name: "claude-code-plugins".into(), source: "anthropics/claude-code".into(), plugins: plugins(&[("pr-review-toolkit", "Review agents for comments, tests and types"), ("hookify", "Turns a conversation into hooks")]) },
    ]
}

pub fn mcp_tools() -> super::mcp::Status {
    let tools = |t: &[&str]| t.iter().map(|s| s.to_string()).collect();
    [("claude_ai_Gmail", "connected", tools(&["search_threads", "read_thread", "create_draft"])), ("docs", "connected", tools(&["search", "fetch_page", "list_spaces", "export_pdf"])), ("billing", "failed", Vec::new())]
        .into_iter()
        .map(|(s, state, t)| (s.to_string(), (state.to_string(), t)))
        .collect()
}

pub fn mcp_rules() -> super::mcp::Rules {
    super::mcp::Rules { user: vec!["mcp__docs__export_pdf".into()], other: vec![(1, "mcp__docs__fetch_page".into())] }
}

pub fn mcp_log() -> Vec<(bool, String)> {
    let lines = [
        (false, "09:14:02  Starting connection with timeout of 30000ms"),
        (false, "09:14:03  Server stderr: docs-server 2.1.0 listening on stdio"),
        (false, "09:14:03  Successfully connected (transport: stdio) in 1180ms"),
        (false, "09:14:03  Connection established with capabilities: {\"hasTools\":true,\"hasPrompts\":true}"),
        (false, "09:21:40  Calling MCP tool: search"),
        (false, "09:21:41  Tool search completed successfully in 812ms"),
        (true, "09:30:12  Tool fetch_page failed: page not found"),
        (false, "09:42:55  Closing MCP server stdin"),
    ];
    lines.iter().map(|(e, l)| (*e, l.to_string())).collect()
}

pub fn commands() -> Vec<(String, String)> {
    let line = serde_json::json!({"type": "system", "subtype": "commands_changed", "commands": [
        {"name": "compact", "description": "Clear the chat but keep a summary in context"},
        {"name": "init", "description": "Write a CLAUDE.md for this folder"},
        {"name": "review", "description": "Review a pull request"},
        {"name": "security-review", "description": "Review the pending changes for security issues"},
        {"name": "docs:summarize (MCP)", "description": "Summarize a page from the docs space"},
        {"name": "docs:release-notes (MCP)", "description": "Draft release notes from merged pages"}
    ]});
    super::parse::commands(&line).unwrap_or_default()
}
