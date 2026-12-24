use crate::agents::{acp, settings as cs, slash};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

const REPORT_LINES: usize = 80;
const LINE_CHARS: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Pass,
    Warn,
    Fail,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub name: String,
    pub mark: Mark,
    pub said: String,
    pub fix: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doctor {
    pub running: bool,
    pub checks: Vec<Check>,
    pub report: Option<Result<Vec<String>, String>>,
}

pub type Hub = Arc<Mutex<Doctor>>;

pub fn lock(hub: &Hub) -> MutexGuard<'_, Doctor> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Found {
    pub cli: Option<String>,
    pub newest: Option<String>,
    pub auth: Option<Value>,
    pub settings: Vec<(&'static str, PathBuf, Result<bool, String>)>,
    pub mcp: Option<Result<Vec<cs::Server>, String>>,
    pub git: bool,
    pub gh: bool,
    pub config: Result<bool, String>,
}

fn check(name: &str, mark: Mark, said: impl Into<String>, fix: impl Into<String>) -> Check {
    Check { name: name.into(), mark, said: said.into(), fix: fix.into() }
}

fn word(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty() && s.len() <= 40 && !s.chars().any(char::is_control))
}

pub fn checks(f: &Found) -> Vec<Check> {
    use Mark::*;
    const SETUP: &str = "Open Manage > Installation in the bar's ☰ menu";
    let mut out = vec![match &f.cli {
        Some(v) => check("Claude CLI", Pass, format!("Version {v}"), ""),
        None => check("Claude CLI", Fail, "Not found", format!("{SETUP} to install it")),
    }];
    out.push(match (&f.cli, &f.newest) {
        (None, _) => check("Updates", Warn, "Nothing to update until it is installed", ""),
        (Some(have), Some(n)) if crate::update::numbers(n) > crate::update::numbers(have) => check("Updates", Warn, format!("Version {n} is out"), format!("{SETUP} to update")),
        (Some(_), Some(_)) => check("Updates", Pass, "Up to date", ""),
        (Some(_), None) => check("Updates", Warn, "Could not look up the newest version", "Check your connection, then run again"),
    });
    out.push(match &f.auth {
        _ if f.cli.is_none() => check("Sign-in", Fail, "Needs the CLI", format!("{SETUP} to install it")),
        Some(a) if a["loggedIn"] == true => {
            let how = word(&a["authMethod"]).unwrap_or("an unknown method");
            check("Sign-in", Pass, word(&a["subscriptionType"]).map_or(format!("Signed in with {how}"), |plan| format!("Signed in with {how} ({plan})")), "")
        }
        Some(_) => check("Sign-in", Fail, "Signed out", "Type /login to sign in"),
        None => check("Sign-in", Warn, "claude auth status did not answer", "Run again, and reinstall the CLI from Manage > Installation if it keeps failing"),
    });
    for (level, path, parsed) in &f.settings {
        let name = format!("{level} settings");
        out.push(match parsed {
            Ok(true) => check(&name, Pass, "Valid", ""),
            Ok(false) => check(&name, Pass, "None yet", ""),
            Err(e) => check(&name, Fail, e.as_str(), format!("Fix the JSON in {}", path.display())),
        });
    }
    out.push(match &f.mcp {
        None => check("MCP servers", Warn, "Needs the CLI", ""),
        Some(Err(e)) => check("MCP servers", Warn, format!("Could not list them: {e}"), "Run again"),
        Some(Ok(list)) if list.is_empty() => check("MCP servers", Pass, "None added", ""),
        Some(Ok(list)) => {
            let bad: Vec<String> = list.iter().filter(|s| s.state != "connected" && s.state != "off").map(|s| format!("{} {}", s.name, s.state)).collect();
            let on = list.iter().filter(|s| s.state == "connected").count();
            if bad.is_empty() { check("MCP servers", Pass, format!("{on} connected"), "") } else { check("MCP servers", Warn, bad.join(", "), "Open Connectors in the bar's ⋯ menu to sign in to or fix them") }
        }
    });
    out.push(if f.git { check("Git", Pass, "Found", "") } else { check("Git", Warn, "Not found", if cfg!(windows) { "Install Git for Windows so agents can show diffs, branches and worktrees" } else { "Install Git so agents can show diffs, branches and worktrees" }) });
    out.push(if f.gh { check("GitHub CLI", Pass, "Found", "") } else { check("GitHub CLI", Warn, "Not found", "Install gh so agents can open pull requests and read CI") });
    out.push(match &f.config {
        Ok(true) => check("Nova settings", Pass, "Readable", ""),
        Ok(false) => check("Nova settings", Pass, "Not saved yet, so the defaults apply", ""),
        Err(e) if cfg!(windows) => check("Nova settings", Fail, e.as_str(), "Fix or delete config.toml in %APPDATA%\\nova; Nova uses its defaults meanwhile"),
        Err(e) => check("Nova settings", Fail, e.as_str(), format!("Fix or delete config.toml in {}; Nova uses its defaults meanwhile", crate::config::dir().unwrap_or_default().display())),
    });
    out
}

pub fn config(path: Option<&Path>) -> Result<bool, String> {
    let path = path.ok_or(crate::config::DIR_UNSET)?;
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str::<toml::Table>(&text).map(|_| true).map_err(|e| format!("config.toml does not parse: {}", e.message())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("Could not read config.toml: {e}")),
    }
}

pub fn report(out: &str) -> Vec<String> {
    let clean = |l: &str| l.chars().filter(|c| !c.is_control()).take(LINE_CHARS).collect::<String>().trim_end().to_string();
    let mut lines: Vec<String> = out.lines().map(clean).collect();
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.truncate(REPORT_LINES);
    lines
}

fn gather(setup: &crate::setup::Hub, env: &[(String, String)], folder: Option<&Path>) -> Found {
    crate::setup::detect(setup, env);
    let (cli, newest) = {
        let s = crate::setup::lock(setup);
        (s.version.clone(), s.newest.clone())
    };
    let user = env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v)).or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from));
    let settings = (0..cs::LEVELS.len()).filter_map(|l| Some((cs::LEVELS[l], cs::path(l, folder, user.as_deref())?))).map(|(name, path)| {
        let parsed = cs::load(&path).map(|_| path.is_file());
        (name, path, parsed)
    });
    let mcp = cli.as_ref().map(|_| slash::cli(&["mcp".into(), "list".into()], folder, env).map(|out| cs::mcp_list(&out, folder, user.as_deref())));
    let auth = cli.as_ref().and_then(|_| slash::auth_status(env));
    Found { cli, newest, auth, settings: settings.collect(), mcp, git: acp::find("git").is_some(), gh: acp::find("gh").is_some(), config: config(crate::config::config_path().as_deref()) }
}

pub fn run(hub: &Hub, setup: &crate::setup::Hub, env: Vec<(String, String)>, folder: Option<PathBuf>) {
    {
        let mut d = lock(hub);
        if d.running {
            return;
        }
        (d.running, d.checks, d.report) = (true, Vec::new(), None);
    }
    let (hub, setup) = (hub.clone(), setup.clone());
    std::thread::spawn(move || {
        let found = gather(&setup, &env, folder.as_deref());
        lock(&hub).checks = checks(&found);
        // claude doctor prints plain text and exits when it has no terminal, so no console is needed
        let report = found.cli.as_ref().map(|_| slash::cli(&["doctor".into()], folder.as_deref(), &env).map(|out| report(&out)));
        let mut d = lock(&hub);
        (d.report, d.running) = (report.or(Some(Err("It needs the Claude CLI".into()))), false);
    });
}

pub fn demo() -> Doctor {
    let found = Found {
        cli: Some("2.1.337".into()),
        newest: Some("2.1.340".into()),
        auth: Some(serde_json::json!({"loggedIn": true, "authMethod": "claude.ai", "subscriptionType": "max"})),
        settings: vec![("User", PathBuf::from("settings.json"), Ok(true)), ("Project", PathBuf::from(".claude\\settings.json"), Err("settings.json is not valid JSON: trailing comma at line 4 column 3".into()))],
        mcp: Some(Ok(crate::agents::demo::servers())),
        git: true,
        gh: false,
        config: Ok(true),
    };
    let out = "Claude Code doctor\n\nRunning: native (2.1.337)\nPlatform: win32-x64\nSearch: OK (bundled)\nAuto-updates: enabled\n\nAPI connectivity\n- API (api.anthropic.com): answered HTTP 200 in 371 ms\n\nNo installation issues found.";
    Doctor { running: false, checks: checks(&found), report: Some(Ok(report(out))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy() -> Found {
        Found {
            cli: Some("2.1.340".into()),
            newest: Some("2.1.340".into()),
            auth: Some(serde_json::json!({"loggedIn": true, "authMethod": "claude.ai", "subscriptionType": "max"})),
            settings: vec![("User", PathBuf::from("u.json"), Ok(true)), ("Project", PathBuf::from("p.json"), Ok(false))],
            mcp: Some(Ok(Vec::new())),
            git: true,
            gh: true,
            config: Ok(true),
        }
    }

    fn marks(f: &Found) -> Vec<(String, Mark, String)> {
        checks(f).into_iter().map(|c| (c.name, c.mark, c.said)).collect()
    }

    #[test]
    fn a_healthy_install_passes_every_check_and_a_broken_one_says_what_to_fix() {
        let all = checks(&healthy());
        assert!(all.iter().all(|c| c.mark == Mark::Pass && c.fix.is_empty()), "{all:?}");
        assert_eq!(all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Claude CLI", "Updates", "Sign-in", "User settings", "Project settings", "MCP servers", "Git", "GitHub CLI", "Nova settings"]);
        assert_eq!(all[2].said, "Signed in with claude.ai (max)");
        let broken = Found {
            newest: Some("2.2.0".into()),
            auth: Some(serde_json::json!({"loggedIn": false})),
            settings: vec![("Local", PathBuf::from("l.json"), Err("settings.local.json is not valid JSON".into()))],
            mcp: Some(Ok(vec![cs::Server { name: "linear".into(), state: "needs sign-in".into(), ..Default::default() }, cs::Server { name: "docs".into(), state: "connected".into(), ..Default::default() }])),
            git: false,
            config: Err("config.toml does not parse: invalid table".into()),
            ..healthy()
        };
        let got = checks(&broken);
        let mark = |name: &str| got.iter().find(|c| c.name == name).map(|c| (c.mark, c.said.as_str(), !c.fix.is_empty())).unwrap();
        assert_eq!(mark("Updates"), (Mark::Warn, "Version 2.2.0 is out", true));
        assert_eq!(mark("Sign-in"), (Mark::Fail, "Signed out", true));
        assert_eq!(mark("Local settings"), (Mark::Fail, "settings.local.json is not valid JSON", true));
        assert_eq!(mark("MCP servers"), (Mark::Warn, "linear needs sign-in", true), "a connected server is not a problem");
        assert_eq!(mark("Git"), (Mark::Warn, "Not found", true));
        assert_eq!(mark("Nova settings").0, Mark::Fail);
    }

    #[test]
    fn without_the_cli_the_checks_that_need_it_say_so() {
        let f = Found { cli: None, auth: None, mcp: None, ..healthy() };
        let got = marks(&f);
        assert_eq!(got[0], ("Claude CLI".into(), Mark::Fail, "Not found".into()));
        assert_eq!(got[2], ("Sign-in".into(), Mark::Fail, "Needs the CLI".into()));
        assert!(got.iter().any(|c| c.0 == "MCP servers" && c.1 == Mark::Warn));
        let f = Found { newest: None, auth: None, mcp: Some(Err("timed out".into())), ..healthy() };
        let got = marks(&f);
        assert_eq!(got[1].2, "Could not look up the newest version");
        assert_eq!(got[2].1, Mark::Warn, "no answer from auth status is not the same as signed out");
        assert!(got.iter().any(|c| c.2 == "Could not list them: timed out"));
        let odd = Found { auth: Some(serde_json::json!({"loggedIn": true, "authMethod": "x\u{1b}[2J", "subscriptionType": 5})), ..healthy() };
        assert_eq!(checks(&odd)[2].said, "Signed in with an unknown method", "odd values from the CLI are not shown");
    }

    #[test]
    fn nova_settings_and_the_doctor_report_are_read_safely() {
        let dir = std::env::temp_dir().join(format!("nova-doctor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        assert_eq!(config(Some(&file)), Ok(false), "no file yet means the defaults");
        std::fs::write(&file, "model = \"claude-haiku-5-5\"\n").unwrap();
        assert_eq!(config(Some(&file)), Ok(true));
        std::fs::write(&file, "model = \"C:\\Users\\x\"\n").unwrap();
        assert!(config(Some(&file)).is_err_and(|e| e.starts_with("config.toml does not parse")), "a backslash path is the usual mistake");
        assert!(config(None).is_err());
        _ = std::fs::remove_dir_all(&dir);
        let long = format!("Claude Code doctor\r\n\n\n\nPath: \u{1b}[31m{}\n", "x".repeat(1000));
        let lines = report(&long);
        assert_eq!(lines[..2], ["Claude Code doctor", ""], "runs of blank lines fold into one");
        assert!(lines[2].len() <= LINE_CHARS && !lines[2].contains('\u{1b}'));
        assert_eq!(report(&"line\n".repeat(500)).len(), REPORT_LINES);
    }
}
