use super::settings;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

type Vars = [(String, String)];

const NORMAL: u64 = 1_000_000;
const LATE: u8 = 80;
const WINDOW: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";
const PERCENT: &str = "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE";
const STOPS: [&str; 2] = ["DISABLE_AUTO_COMPACT", "DISABLE_COMPACT"];
const GROK: &str = "GROK_AUTO_COMPACT_THRESHOLD_PERCENT";
const ANTIGRAVITY: &str = "AGY_CLI_AUTO_COMPACT_OVERRIDE";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    pub at: u64,
    pub from: String,
}

impl Own {
    pub fn early(&self) -> bool {
        self.at > 0 && self.at < NORMAL
    }

    pub fn said(&self) -> String {
        if self.at > 0 { format!("{}: {}", self.from, crate::ui::inspect::compact(self.at)) } else { self.from.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Early {
    pub pct: u8,
    pub forced: bool,
}

fn native(model: &str) -> bool {
    let digits: Vec<u32> = model.split(['-', '.', '[']).filter_map(|p| p.parse().ok()).filter(|&n| n < 100).collect();
    let Some(&major) = digits.first() else { return true };
    let least = if model.contains("haiku") { (5, 5) } else if model.contains("opus") { (4, 7) } else { (5, 0) };
    (major, digits.get(1).copied().unwrap_or(0)) >= least
}

fn tokens(text: &str) -> Option<u64> {
    let text = text.trim().to_lowercase();
    let (n, unit) = match text.strip_suffix('k') {
        Some(n) => (n, 1e3),
        None => text.strip_suffix('m').map_or((text.as_str(), 1.0), |n| (n, 1e6)),
    };
    n.parse::<f64>().ok().filter(|n| *n > 0.0).map(|n| (n * unit) as u64)
}

pub fn own(model: &str, folder: Option<&Path>, user: &Path, env: &Vars) -> Own {
    let read = |(level, said): (usize, &'static str)| Some((settings::load(&settings::path(level, folder, Some(user))?).ok()?, said));
    let files: Vec<(Value, &str)> = [(2, "this folder's local Claude Code settings"), (1, "this folder's Claude Code settings"), (0, "Claude Code")].into_iter().filter_map(read).collect();
    let var = |name: &str| {
        let set = files.iter().find_map(|(v, _)| v["env"][name].as_str().map(String::from));
        set.or_else(|| env.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.clone())).filter(|v| !v.is_empty())
    };
    let stopped = STOPS.iter().any(|name| var(name).is_some_and(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes" | "on")));
    if stopped || files.iter().find_map(|(v, _)| v["autoCompactEnabled"].as_bool()) == Some(false) {
        return Own { at: 0, from: "Auto-compact is off in Claude Code".into() };
    }
    let id = model.trim_end_matches("[1m]");
    let set = files.iter().find_map(|(v, said)| [&v["modelSettings"][id]["autoCompactWindow"], &v["autoCompactWindow"]].into_iter().find(|w| !w.is_null()).map(|w| (w.as_u64(), *said)));
    let (at, from) = match (var(WINDOW).and_then(|v| tokens(&v)), set) {
        (Some(n), _) => (n.max(100_000), format!("Set by {WINDOW}")),
        (None, Some((Some(n), said))) => (n, format!("Set in {said}")),
        _ => (if native(id) { 400_000 } else { 0 }, "Claude Code's default".to_string()),
    };
    match var(PERCENT).and_then(|v| v.trim().parse::<f64>().ok()).filter(|p| (1.0..=100.0).contains(p)) {
        Some(p) => {
            let of = match from.starts_with("Set") {
                true => at,
                false if native(id) => NORMAL,
                false => 200_000,
            };
            Own { at: (of as f64 * p / 100.0) as u64, from: format!("Set by {PERCENT}") }
        }
        None => Own { at, from },
    }
}

pub fn of(model: &str, folder: Option<&Path>, env: &Vars) -> Own {
    let mut vars: Vec<(String, String)> = Vec::new();
    if !cfg!(test) {
        vars.extend([WINDOW, PERCENT, STOPS[0], STOPS[1]].iter().filter_map(|k| Some((k.to_string(), std::env::var(k).ok()?))));
    }
    vars.extend(env.iter().cloned());
    let far = folder.is_some_and(|f| crate::remote::split(f).is_some());
    let user = env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v)).or_else(|| settings::root(None).filter(|_| !cfg!(test)));
    let nowhere = PathBuf::new();
    match user.filter(|_| !far) {
        Some(user) => own(model, folder, &user, &vars),
        None => own(model, None, &nowhere.join("nova-no-settings"), &vars),
    }
}

pub fn unset(env: &Vars) -> Vec<(String, String)> {
    let set = |k: &str| env.iter().any(|(n, _)| n == k) || std::env::var_os(k).is_some();
    [WINDOW, PERCENT].into_iter().filter(|k| set(k)).map(|k| (k.to_string(), String::new())).collect()
}

pub fn asked(args: &[String]) -> Option<bool> {
    let at = args.iter().position(|a| a == "--autocompact")?;
    args.get(at + 1).map(|v| tokens(v).is_some_and(|n| n < NORMAL))
}

pub fn early(args: &[String], folder: &Path, env: &Vars) -> Option<Early> {
    match asked(args) {
        Some(on) => on.then_some(Early { pct: (crate::config::COMPACT_AT * 100 / NORMAL) as u8, forced: true }),
        None => Some(of("", Some(folder), env)).filter(Own::early).map(|o| Early { pct: (o.at * 100 / NORMAL).max(1) as u8, forced: false }).filter(|e| e.pct < LATE),
    }
}

fn says(file: PathBuf, keys: &[&str]) -> bool {
    let table = std::fs::read_to_string(file).ok().and_then(|t| t.parse::<toml::Table>().ok()).unwrap_or_default();
    keys.iter().any(|k| table.contains_key(*k) || table.get("session").is_some_and(|s| s.get(*k).is_some()))
}

fn shared_defaults(id: &str) -> PathBuf {
    let (windows, mac, linux) = if id == "gemini" { ("gemini-cli", "GeminiCli", "gemini-cli") } else { ("qwen-code", "QwenCode", "qwen-code") };
    let dir = if cfg!(windows) { PathBuf::from("C:/ProgramData").join(windows) } else if cfg!(target_os = "macos") { PathBuf::from("/Library/Application Support").join(mac) } else { PathBuf::from("/etc").join(linux) };
    dir.join("system-defaults.json")
}

pub fn env_for(id: &str, early: Option<Early>, home: &Path, nova: &Path, var: &dyn Fn(&str) -> Option<String>) -> (Vec<(String, String)>, u8) {
    let Some(Early { pct, forced }) = early else { return (Vec::new(), 0) };
    let place = |name: &str, dir: &str| var(name).map_or_else(|| home.join(dir), PathBuf::from).join("config.toml");
    let given = |name: &str, value: String| if forced || var(name).is_none() { vec![(name.to_string(), value)] } else { Vec::new() };
    let defaults = |name: &str, body: Value| {
        let file = nova.join(format!("{id}-defaults.json"));
        let free = var(name).is_none() && !shared_defaults(id).exists();
        match free && std::fs::create_dir_all(nova).and_then(|()| std::fs::write(&file, body.to_string())).is_ok() {
            true => vec![(name.to_string(), file.display().to_string())],
            false => Vec::new(),
        }
    };
    match id {
        "codex" if forced || !says(place("CODEX_HOME", ".codex"), &["model_auto_compact_token_limit", "model_post_turn_compact_threshold_percent"]) => (Vec::new(), pct),
        "grok" if forced || !says(place("GROK_HOME", ".grok"), &["auto_compact_threshold_percent"]) => (given(GROK, pct.to_string()), 0),
        "antigravity" => (given(ANTIGRAVITY, format!("{pct}%")), 0),
        "gemini" => (defaults("GEMINI_CLI_SYSTEM_DEFAULTS_PATH", json!({"model": {"compressionThreshold": f64::from(pct) / 100.0}})), 0),
        "qwen" => (defaults("QWEN_CODE_SYSTEM_DEFAULTS_PATH", json!({"context": {"autoCompactThreshold": f64::from(pct) / 100.0}})), 0),
        "opencode" | "copilot" | "kiro" => (Vec::new(), pct),
        _ => (Vec::new(), 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("nova-compact-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&root);
        let (user, folder) = (root.join("user"), root.join("work"));
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(folder.join(".claude")).unwrap();
        (user, folder)
    }

    fn vars(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn claude_codes_own_compaction_is_read_from_its_settings() {
        let (user, folder) = fixture("own");
        let read = |model: &str, env: &[(&str, &str)]| {
            let o = own(model, Some(&folder), &user, &vars(env));
            (o.at, o.from)
        };
        let opus = "claude-opus-5-5";
        assert_eq!(read(opus, &[]), (400_000, "Claude Code's default".into()));
        assert_eq!(read("claude-sonnet-5-5[1m]", &[]).0, 400_000);
        assert_eq!((read("claude-opus-4-6", &[]).0, read("claude-haiku-4-5-20251001", &[]).0, read("claude-opus-4-7", &[]).0), (0, 0, 400_000), "older models have no early window");
        let write = |file: PathBuf, text: &str| std::fs::write(file, text).unwrap();
        write(user.join("settings.json"), r#"{"autoCompactWindow":500000,"modelSettings":{"claude-opus-5-5":{"autoCompactWindow":300000}}}"#);
        assert_eq!(read(opus, &[]), (300_000, "Set in Claude Code".into()), "a model's own size beats the general one");
        assert_eq!(read("claude-fable-5-2", &[]).0, 500_000);
        write(folder.join(".claude").join("settings.json"), r#"{"autoCompactWindow":1000000}"#);
        assert_eq!(read(opus, &[]), (1_000_000, "Set in this folder's Claude Code settings".into()));
        assert!(!own(opus, Some(&folder), &user, &[]).early(), "the whole window is the normal limit");
        write(folder.join(".claude").join("settings.local.json"), r#"{"modelSettings":{"claude-opus-5-5":{"autoCompactWindow":"auto"}}}"#);
        assert_eq!(read(opus, &[]), (400_000, "Claude Code's default".into()));
        assert_eq!(read(opus, &[(WINDOW, "200k")]), (200_000, format!("Set by {WINDOW}")), "the variable beats every file");
        assert_eq!(read(opus, &[(WINDOW, "")]).0, 400_000);
        assert_eq!(read(opus, &[(PERCENT, "25")]).0, 250_000);
        assert_eq!(read(opus, &[("DISABLE_AUTO_COMPACT", "1")]).0, 0);
        write(user.join("settings.json"), r#"{"autoCompactEnabled":false}"#);
        assert_eq!(read(opus, &[]), (0, "Auto-compact is off in Claude Code".into()));
        write(user.join("settings.json"), "not json");
        assert_eq!(read(opus, &[]).0, 400_000);
        _ = std::fs::remove_dir_all(user.parent().unwrap());
    }

    #[test]
    fn a_chat_follows_novas_switch_or_else_claude_code() {
        let (user, folder) = fixture("early");
        let env = vars(&[("CLAUDE_CONFIG_DIR", &user.display().to_string())]);
        let args = |v: &str| vec!["--autocompact".to_string(), v.to_string()];
        assert_eq!(early(&args("400k"), &folder, &env), Some(Early { pct: 40, forced: true }));
        assert_eq!(early(&args("1M"), &folder, &env), None);
        assert_eq!(early(&[], &folder, &env), Some(Early { pct: 40, forced: false }));
        std::fs::write(user.join("settings.json"), r#"{"autoCompactWindow":600000}"#).unwrap();
        assert_eq!(early(&[], &folder, &env), Some(Early { pct: 60, forced: false }));
        std::fs::write(user.join("settings.json"), r#"{"autoCompactWindow":900000}"#).unwrap();
        assert_eq!(early(&[], &folder, &env), None, "so late is where the other CLIs compact by themselves");
        _ = std::fs::remove_dir_all(user.parent().unwrap());
    }

    #[test]
    fn each_provider_is_told_in_its_own_way() {
        let (home, nova) = fixture("providers");
        let on = |forced| Some(Early { pct: 40, forced });
        let none = |_: &str| None;
        let told = |id: &str, e: Option<Early>| env_for(id, e, &home, &nova, &none);
        for p in &crate::agents::acp::PROVIDERS {
            assert_eq!(told(p.id, None), (Vec::new(), 0), "{} is left alone while the switch is off", p.id);
        }
        assert_eq!(["codex", "opencode", "copilot", "kiro"].map(|id| told(id, on(false))), [(); 4].map(|()| (Vec::new(), 40)));
        assert_eq!(told("grok", on(false)).0, vars(&[(GROK, "40")]));
        assert_eq!(told("antigravity", on(false)).0, vars(&[(ANTIGRAVITY, "40%")]));
        let mine = |k: &str| (k == ANTIGRAVITY || k == GROK).then(|| "70".to_string());
        assert_eq!(env_for("antigravity", on(false), &home, &nova, &mine).0, [], "a value of your own stays while Nova only mirrors Claude Code");
        assert_eq!(env_for("grok", on(true), &home, &nova, &mine).0, vars(&[(GROK, "40")]));
        for (id, key, body) in [("gemini", "GEMINI_CLI_SYSTEM_DEFAULTS_PATH", r#"{"model":{"compressionThreshold":0.4}}"#), ("qwen", "QWEN_CODE_SYSTEM_DEFAULTS_PATH", r#"{"context":{"autoCompactThreshold":0.4}}"#)] {
            if shared_defaults(id).exists() {
                continue;
            }
            let env = told(id, on(true)).0;
            assert_eq!(env[0].0, key);
            assert_eq!(std::fs::read_to_string(&env[0].1).unwrap(), body, "a file of Nova's own, never the CLI's");
            assert!(Path::new(&env[0].1).starts_with(&nova));
        }
        for (dir, text) in [(".codex", "model_auto_compact_token_limit = 90000"), (".grok", "[session]\nauto_compact_threshold_percent = 60")] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
            std::fs::write(home.join(dir).join("config.toml"), text).unwrap();
        }
        assert_eq!((told("codex", on(false)), told("grok", on(false))), ((Vec::new(), 0), (Vec::new(), 0)));
        assert_eq!((told("codex", on(true)).1, told("grok", on(true)).0.len()), (40, 1));
        _ = std::fs::remove_dir_all(home.parent().unwrap());
    }
}
