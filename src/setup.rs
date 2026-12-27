use crate::term::Term;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(windows)]
const INSTALL: &str = "powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command \"$ProgressPreference='SilentlyContinue'; irm https://claude.ai/install.ps1 | iex\"";
#[cfg(unix)]
const INSTALL: &str = "curl -fsSL https://claude.ai/install.sh | bash";
const CLAUDE: &str = if cfg!(windows) { "claude.exe" } else { "claude" };
const NEWEST: &str = "https://downloads.claude.ai/claude-code-releases/latest";
const KEEP: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    Install,
    SignIn,
    Update,
    SignOut,
}

impl Job {
    fn line(self) -> &'static str {
        match self {
            Job::Install => INSTALL,
            Job::SignIn => "claude auth login",
            Job::Update => "claude update",
            Job::SignOut => "claude auth logout",
        }
    }

    pub fn doing(self) -> &'static str {
        match self {
            Job::Install => "Installing Claude Code…",
            Job::SignIn => "Waiting for you to sign in in your browser…",
            Job::Update => "Updating Claude Code…",
            Job::SignOut => "Signing out of Claude…",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup {
    pub checked: bool,
    pub checking: bool,
    pub version: Option<String>,
    pub signed_in: bool,
    pub account: Option<String>,
    /// `subscriptionType` from `claude auth status`: pro, max, team…; None for API keys and the like.
    pub plan: Option<String>,
    pub codex_plan: Option<String>,
    pub codex: Option<String>,
    pub newest: Option<String>,
    pub job: Option<Job>,
    pub lines: Vec<String>,
    pub url: Option<String>,
    pub failed: Option<(Job, String)>,
    pub code: Option<String>,
    pub signed: bool,
    pub updated: Option<String>,
}

pub type Hub = Arc<Mutex<Setup>>;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Waiting,
    Running,
    Done(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cli {
    pub phase: Phase,
    pub lines: Vec<String>,
}

pub type Clis = Arc<Mutex<HashMap<&'static str, Cli>>>;

static NPM: Mutex<()> = Mutex::new(());

pub fn clis(clis: &Clis) -> MutexGuard<'_, HashMap<&'static str, Cli>> {
    clis.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn busy(clis: &Clis, id: &str) -> bool {
    self::clis(clis).get(id).is_some_and(|c| matches!(c.phase, Phase::Waiting | Phase::Running))
}

pub fn lock(hub: &Hub) -> MutexGuard<'_, Setup> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

impl Setup {
    pub fn step(&self) -> usize {
        match (&self.version, self.signed_in) {
            (None, _) => 0,
            (_, false) => 1,
            _ => 2,
        }
    }

    pub fn update(&self) -> Option<&str> {
        let (Some(have), Some(newest)) = (&self.version, &self.newest) else { return None };
        (crate::update::numbers(newest) > crate::update::numbers(have)).then_some(newest)
    }

    pub fn hint(&self) -> String {
        match (&self.version, self.signed_in) {
            _ if !self.checked => "Checking the Claude CLI…".into(),
            (None, _) => "Claude CLI not found".into(),
            (Some(v), false) => format!("Claude CLI {v} · signed out"),
            (Some(v), true) if self.update().is_some() => format!("Claude CLI {v} · update available"),
            (Some(v), true) => format!("Claude CLI {v}"),
        }
    }
}

pub fn version(out: &str) -> Option<String> {
    let word = out.split_whitespace().next()?;
    let ok = word.starts_with(|c: char| c.is_ascii_digit()) && word.len() <= 40 && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
    ok.then(|| word.to_string())
}

fn account(status: &Value) -> (bool, Option<String>) {
    let who = status["email"].as_str().filter(|e| e.len() <= 200 && !e.chars().any(char::is_control)).map(str::to_string);
    (status["loggedIn"] == true, who)
}

pub fn link(screen: &str) -> Option<String> {
    let at = screen.find("https://")?;
    Some(screen[at..].split(|c: char| c.is_whitespace() || c == '"').next()?.to_string())
}

fn why(lines: &[String], code: Option<u32>) -> String {
    let said = lines.iter().rev().find(|l| !l.trim_start().starts_with('+') && !l.starts_with("At line"));
    match (said, code) {
        (_, None) => "It did not finish within 15 minutes".into(),
        (Some(l), _) => l.clone(),
        (None, Some(c)) => format!("It stopped with exit code {c}"),
    }
}

const PACKAGE: &str = "node_modules/@anthropic-ai/claude-code/bin";

fn claude_folder(path: &[PathBuf], home: Option<PathBuf>) -> Option<PathBuf> {
    let has = |d: &PathBuf| d.join(CLAUDE).is_file();
    let npm = |d: &PathBuf| d.ends_with(PACKAGE);
    if path.iter().any(|d| has(d) && !npm(d)) {
        return None;
    }
    let own = home.map(|h| h.join(".local").join("bin")).filter(has);
    let shim = path.iter().filter(|d| cfg!(windows) && d.join("claude.cmd").is_file()).map(|d| d.join(PACKAGE)).find(has);
    own.or(shim).filter(|b| !path.contains(b))
}

// The installer puts claude in ~/.local/bin and adds that to the user PATH, which this process read before it ran.
// npm puts only a claude.cmd on the PATH, which a program cannot start by the name claude; the real one is in its package.
fn on_path() {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(bin) = claude_folder(&std::env::split_paths(&path).collect::<Vec<_>>(), std::env::home_dir()) else { return };
    let paths: Vec<PathBuf> = std::iter::once(bin).chain(std::env::split_paths(&path)).collect();
    if let Ok(joined) = std::env::join_paths(paths) {
        // shortcut: safe on Windows, which locks its environment block; on Unix a thread reading the environment meanwhile races it, move PATH into Command::env if that bites
        unsafe { std::env::set_var("PATH", joined) };
    }
}

pub fn detect(hub: &Hub, env: &[(String, String)]) {
    let codex = lock(hub).codex.clone();
    on_path();
    let have = crate::agents::slash::cli(&["--version".into()], None, env).ok().and_then(|o| version(&o));
    let status = have.as_ref().and_then(|_| crate::agents::slash::auth_status(env));
    let (signed_in, account) = status.as_ref().map(account).unwrap_or_default();
    let plan = status.as_ref().filter(|s| s["loggedIn"] == true).and_then(|s| s["subscriptionType"].as_str()).filter(|p| p.len() <= 40 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).map(str::to_lowercase);
    let newest = crate::update::curl(&["--max-time", "15", NEWEST]).and_then(|b| version(&String::from_utf8_lossy(&b)));
    let codex = codex.and_then(|n| crate::accounts::base("codex", &n)).or_else(|| crate::accounts::main_base("codex", &std::env::home_dir()?));
    let codex_plan = codex.and_then(|b| crate::agents::acp::codex_plan(&b));
    let mut s = lock(hub);
    s.codex_plan = codex_plan;
    (s.version, s.signed_in, s.account, s.plan, s.newest, s.checked, s.checking) = (have, signed_in, account, plan, newest.or(s.newest.take()), true, false);
}

pub fn check(hub: &Hub, env: Vec<(String, String)>) {
    if std::mem::replace(&mut lock(hub).checking, true) {
        return;
    }
    let hub = hub.clone();
    std::thread::spawn(move || detect(&hub, &env));
}

pub fn start(hub: &Hub, job: Job, env: Vec<(String, String)>) {
    let kept = env.clone();
    let before = lock(hub).version.clone();
    run(hub, job, job.line().into(), env, move |hub| {
        detect(hub, &kept);
        if job == Job::Update {
            judge(hub, before.as_deref());
        }
    });
}

fn judge(hub: &Hub, before: Option<&str>) {
    let mut s = lock(hub);
    if s.failed.is_some() {
        return;
    }
    match verdict(Some(0), &s.lines, before, s.newest.as_deref(), s.version.as_deref()) {
        Phase::Failed(e) => s.failed = Some((Job::Update, e)),
        Phase::Done(said) => s.updated = Some(said),
        _ => {}
    }
}

fn verdict(code: Option<u32>, lines: &[String], before: Option<&str>, newer: Option<&str>, now: Option<&str>) -> Phase {
    if code != Some(0) {
        return Phase::Failed(why(lines, code));
    }
    let said = lines.iter().rev().find(|l| !l.trim_start().starts_with('+')).map_or(String::new(), |l| format!(" (it said: {l})"));
    match now {
        None => Phase::Failed(format!("Could not read its version afterwards{said}")),
        Some(n) if Some(n) != before => Phase::Done(format!("Updated to {n}")),
        Some(n) if newer.is_some_and(|w| crate::update::numbers(w) > crate::update::numbers(n)) => Phase::Failed(format!("Still {n} after the update; close its running chats and try again{said}")),
        Some(n) => Phase::Done(format!("Already on {n}")),
    }
}

pub fn note(list: &Clis, id: &'static str, said: String) {
    clis(list).insert(id, Cli { phase: Phase::Done(said), lines: Vec::new() });
}

fn put(list: &Clis, id: &'static str, phase: Phase, lines: Option<Vec<String>>) {
    let mut m = clis(list);
    let c = m.entry(id).or_insert(Cli { phase: Phase::Running, lines: Vec::new() });
    c.phase = phase;
    c.lines = lines.unwrap_or(std::mem::take(&mut c.lines));
}

pub fn update_cli(list: &Clis, id: &'static str, line: String, env: Vec<(String, String)>, queued: bool, before: Option<String>, newer: Option<String>, look: impl FnOnce() -> Option<String> + Send + 'static) -> bool {
    if busy(list, id) {
        return false;
    }
    put(list, id, Phase::Running, Some(Vec::new()));
    let list = list.clone();
    std::thread::spawn(move || {
        let ran = {
            let _gate = queued.then(|| {
                NPM.try_lock().unwrap_or_else(|e| match e {
                    std::sync::TryLockError::Poisoned(p) => p.into_inner(),
                    std::sync::TryLockError::WouldBlock => {
                        put(&list, id, Phase::Waiting, None);
                        NPM.lock().unwrap_or_else(|e| e.into_inner())
                    }
                })
            });
            put(&list, id, Phase::Running, None);
            exec(&line, &env, |lines| put(&list, id, Phase::Running, Some(lines)))
        };
        match ran {
            Err(e) => put(&list, id, Phase::Failed(e), None),
            Ok((code, lines)) => put(&list, id, verdict(code, &lines, before.as_deref(), newer.as_deref(), look().as_deref()), Some(lines)),
        }
    });
    true
}

fn exec(line: &str, env: &[(String, String)], mut seen: impl FnMut(Vec<String>)) -> Result<(Option<u32>, Vec<String>), String> {
    let t = Term::run(Path::new(""), 1000, 40, line, env).map_err(|e| format!("Could not start it: {e}"))?;
    let begun = Instant::now();
    while t.alive() && begun.elapsed() < Duration::from_secs(900) {
        seen(tail(&t.text()));
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_millis(150));
    Ok((t.exit_code(), tail(&t.text())))
}

pub fn run(hub: &Hub, job: Job, line: String, env: Vec<(String, String)>, after: impl FnOnce(&Hub) + Send + 'static) {
    {
        let mut s = lock(hub);
        if s.job.is_some() {
            return;
        }
        (s.job, s.failed, s.lines, s.url, s.code, s.updated) = (Some(job), None, Vec::new(), None, None, None);
    }
    let hub = hub.clone();
    std::thread::spawn(move || {
        watch(&hub, job, &line, &env);
        lock(&hub).checking = true;
        after(&hub);
    });
}

fn tail(screen: &str) -> Vec<String> {
    let lines: Vec<String> = screen.lines().map(|l| l.trim_end().to_string()).filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(KEEP)..].to_vec()
}

pub fn watch(hub: &Hub, job: Job, line: &str, env: &[(String, String)]) -> bool {
    let mut t = match Term::run(Path::new(""), 1000, 40, line, env) {
        Ok(t) => t,
        Err(e) => {
            let mut s = lock(hub);
            (s.job, s.failed) = (None, Some((job, format!("Could not start it: {e}"))));
            return false;
        }
    };
    let begun = Instant::now();
    while t.alive() && begun.elapsed() < Duration::from_secs(900) {
        let screen = t.text();
        let mut s = lock(hub);
        s.lines = tail(&screen);
        if s.url.is_none() {
            s.url = link(&screen);
            // the CLI opens the browser itself unless its local listener could not start
            if let Some(url) = s.url.as_ref().filter(|_| job == Job::SignIn && screen.contains("Sign in at:")) {
                crate::platform::browse(url);
            }
        }
        if let Some(code) = s.code.take() {
            t.write(format!("{code}\r").as_bytes());
        }
        drop(s);
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_millis(150));
    let code = t.exit_code();
    let mut s = lock(hub);
    s.lines = tail(&t.text());
    let ok = code == Some(0);
    (s.job, s.failed, s.url, s.code) = (None, (!ok).then(|| (job, why(&s.lines, code))), None, None);
    s.signed |= ok && job == Job::SignIn;
    ok
}

pub fn paste(hub: &Hub, code: &str) -> bool {
    let code: String = code.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    let mut s = lock(hub);
    let ok = s.job == Some(Job::SignIn) && !code.is_empty() && code.len() <= 512;
    if ok {
        s.code = Some(code);
    }
    ok
}

pub fn demo(name: &str) -> Option<Setup> {
    let base = Setup { checked: true, newest: Some("2.1.340".into()), ..Setup::default() };
    let installed = Setup { version: Some("2.1.337".into()), ..base.clone() };
    Some(match name {
        "missing" => base,
        "installing" => Setup { job: Some(Job::Install), lines: ["Setting up Claude Code...", "Checking installation status...", "Installing Claude Code native build latest..."].map(String::from).to_vec(), ..base },
        "failed" => Setup {
            lines: ["iex : Failed to get latest version: The remote name could not be resolved: 'downloads.claude.ai'", "At line:1 char:1", "+ irm https://claude.ai/install.ps1 | iex"].map(String::from).to_vec(),
            failed: Some((Job::Install, "iex : Failed to get latest version: The remote name could not be resolved: 'downloads.claude.ai'".into())),
            ..base
        },
        "signed-out" => installed,
        "signing-in" => Setup { job: Some(Job::SignIn), url: Some("https://claude.com/cai/oauth/authorize?code=true".into()), ..installed },
        "done" => Setup { version: Some("2.1.330".into()), signed_in: true, account: Some("you@example.com".into()), ..installed },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_the_cli_and_compared_by_number() {
        assert_eq!(version("2.1.337 (Claude Code)\n").as_deref(), Some("2.1.337"));
        assert_eq!(version("2.1.340\n").as_deref(), Some("2.1.340"));
        assert_eq!(version("<html>error</html>"), None, "a page that is not a version is ignored");
        assert_eq!(version(""), None);
        let s = |have: &str, newest: &str| Setup { version: Some(have.into()), newest: Some(newest.into()), ..Setup::default() };
        assert_eq!(s("2.1.99", "2.1.340").update(), Some("2.1.340"), "340 is newer than 99");
        assert_eq!(s("2.1.340", "2.1.340").update(), None);
        assert_eq!(s("2.2.0", "2.1.340").update(), None);
        assert_eq!(Setup { newest: Some("2.1.340".into()), ..Setup::default() }.update(), None, "nothing to update while it is missing");
    }

    #[test]
    fn the_steps_go_from_missing_to_done_and_a_failure_says_why() {
        let mut s = demo("missing").unwrap();
        assert_eq!((s.step(), s.hint().as_str()), (0, "Claude CLI not found"));
        s.version = Some("2.1.337".into());
        assert_eq!(s.step(), 1);
        let (signed, who) = account(&serde_json::json!({"loggedIn": true, "email": "a@b.c"}));
        (s.signed_in, s.account) = (signed, who);
        assert_eq!((s.step(), s.account.as_deref()), (2, Some("a@b.c")));
        assert_eq!(s.hint(), "Claude CLI 2.1.337 · update available");
        assert_eq!(account(&serde_json::json!({"loggedIn": false})), (false, None));
        assert!(!Setup::default().checked && Setup::default().hint().starts_with("Checking"));
        let failed = demo("failed").unwrap();
        assert_eq!(why(&failed.lines, Some(1)), failed.failed.unwrap().1, "PowerShell's position lines are skipped");
        assert_eq!(why(&[], Some(5)), "It stopped with exit code 5");
        assert_eq!(why(&["x".into()], None), "It did not finish within 15 minutes");
        let screen = "Opening browser to sign in…\nIf the browser didn't open, visit:\nhttps://claude.com/cai/oauth/authorize?code=true&state=abc\nPaste code here if prompted >";
        assert_eq!(link(screen).as_deref(), Some("https://claude.com/cai/oauth/authorize?code=true&state=abc"));
        assert_eq!(link("Installing…"), None);
    }

    #[test]
    fn a_job_streams_its_output_takes_a_pasted_code_and_fails_with_its_last_line() {
        let hub: Hub = Arc::default();
        lock(&hub).job = Some(Job::SignIn);
        assert!(!paste(&hub, "  \u{1b}\r "), "nothing but control characters is not a code");
        assert!(paste(&hub, "abc#123\u{1b}"));
        assert_eq!(lock(&hub).code.as_deref(), Some("abc#123"));
        let asks = if cfg!(windows) { "cmd.exe /v:on /c \"echo one& set /p c=Paste code here ^> & echo got !c!\"" } else { "echo one; printf 'Paste code here > '; read c; echo got $c" };
        assert!(watch(&hub, Job::SignIn, asks, &[]));
        let s = lock(&hub).clone();
        assert!(s.lines.iter().any(|l| l == "one") && s.lines.iter().any(|l| l.contains("got abc#123")), "{:?}", s.lines);
        assert!(s.job.is_none() && s.failed.is_none() && s.signed && s.code.is_none());
        lock(&hub).job = Some(Job::Install);
        let fails = if cfg!(windows) { "cmd.exe /c \"echo working& echo Installation failed (exit code 3)& exit 3\"" } else { "echo working; echo 'Installation failed (exit code 3)'; exit 3" };
        assert!(!watch(&hub, Job::Install, fails, &[]));
        let s = lock(&hub).clone();
        assert_eq!(s.failed, Some((Job::Install, "Installation failed (exit code 3)".into())));
        assert!(!paste(&hub, "late"), "no code once the sign-in ended");
        assert!(!watch(&hub, Job::Update, "no-such-program-nova-test.exe", &[]));
        assert!(lock(&hub).failed.as_ref().is_some_and(|f| f.0 == Job::Update && (cfg!(unix) || f.1.starts_with("Could not start it"))), "on Unix sh starts and says the program is missing");
    }

    #[test]
    fn signing_out_runs_the_cli_logout_hidden_and_reports_its_output() {
        assert_eq!(Job::SignOut.line(), "claude auth logout");
        let hub: Hub = Arc::default();
        lock(&hub).job = Some(Job::SignOut);
        let out = if cfg!(windows) { "cmd.exe /c \"echo Successfully logged out from your Anthropic account.\"" } else { "echo Successfully logged out from your Anthropic account." };
        assert!(watch(&hub, Job::SignOut, out, &[]), "a stand-in for claude, so no real account signs out");
        let s = lock(&hub).clone();
        assert!(s.job.is_none() && s.failed.is_none() && !s.signed && s.lines.iter().any(|l| l.contains("logged out")), "{s:?}");
        assert!(!watch(&hub, Job::SignOut, if cfg!(windows) { "cmd.exe /c \"echo Not logged in& exit 1\"" } else { "echo Not logged in; exit 1" }, &[]));
        assert_eq!(lock(&hub).failed, Some((Job::SignOut, "Not logged in".into())));
    }

    #[test]
    fn an_update_that_changes_nothing_fails_with_the_reason_and_one_that_works_says_so() {
        let said = vec!["Checking for updates".to_string(), "Already installed".to_string()];
        let v = |code, before, newer, now| verdict(code, &said, before, newer, now);
        assert_eq!(v(Some(0), Some("1.0.0"), Some("1.2.0"), Some("1.2.0")), Phase::Done("Updated to 1.2.0".into()));
        assert_eq!(v(Some(0), Some("1.0.0"), Some("1.2.0"), Some("1.0.0")), Phase::Failed("Still 1.0.0 after the update; close its running chats and try again (it said: Already installed)".into()));
        assert_eq!(v(Some(0), Some("1.2.0"), None, Some("1.2.0")), Phase::Done("Already on 1.2.0".into()), "nothing newer was known");
        assert!(matches!(v(Some(0), Some("1.0.0"), None, None), Phase::Failed(e) if e.starts_with("Could not read its version")));
        assert_eq!(v(Some(1), Some("1.0.0"), None, Some("1.0.0")), Phase::Failed("Already installed".into()));
        let hub: Hub = Arc::default();
        *lock(&hub) = Setup { version: Some("2.1.337".into()), newest: Some("2.1.340".into()), lines: said.clone(), ..Setup::default() };
        judge(&hub, Some("2.1.337"));
        assert!(lock(&hub).failed.as_ref().is_some_and(|f| f.0 == Job::Update && f.1.starts_with("Still 2.1.337")));
        lock(&hub).failed = None;
        judge(&hub, Some("2.1.330"));
        assert_eq!(lock(&hub).updated.as_deref(), Some("Updated to 2.1.337"));
    }

    #[test]
    fn provider_updates_run_together_but_npm_installs_queue_and_one_cli_never_runs_twice() {
        let wait = |n: u32| if cfg!(windows) { format!("cmd.exe /c \"%SystemRoot%\\System32\\ping.exe -n {} 127.0.0.1 >nul & echo done\"", n + 1) } else { format!("sleep {n}; echo done") };
        let list: Clis = Arc::default();
        let go = |id, queued, line: String| update_cli(&list, id, line, Vec::new(), queued, Some("1.0.0".into()), Some("1.1.0".into()), || Some("1.1.0".into()));
        assert!(go("a", true, wait(3)) && go("b", true, wait(1)) && go("c", false, wait(1)));
        assert!(!go("c", false, wait(1)), "never two updates of the same CLI");
        let phase = |id: &str| clis(&list).get(id).map(|c| c.phase.clone());
        let mut seen = (false, false);
        for _ in 0..60 {
            let (a, b, c) = (phase("a"), phase("b"), phase("c"));
            let (up, queued) = (Some(Phase::Running), Some(Phase::Waiting));
            seen = (seen.0 || (a == queued && b == up) || (b == queued && a == up), seen.1 || (c == up && (a == up || b == up)));
            if seen == (true, true) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(seen.0, "the second npm install waits for the first");
        assert!(seen.1, "a CLI with its own updater runs beside it");
        for _ in 0..200 {
            if ["a", "b", "c"].iter().all(|id| matches!(phase(id), Some(Phase::Done(_)))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(["a", "b", "c"].map(|id| phase(id)), [(); 3].map(|_| Some(Phase::Done("Updated to 1.1.0".into()))));
        assert!(clis(&list).get("a").unwrap().lines.iter().any(|l| l == "done"));
        assert!(go("a", true, "no-such-program-nova-test.exe".into()) && !busy(&list, "zzz"));
    }
}
