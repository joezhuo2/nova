use crate::term::Term;
use serde_json::Value;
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
    Cli,
}

impl Job {
    fn line(self) -> &'static str {
        match self {
            Job::Install => INSTALL,
            Job::SignIn => "claude auth login",
            Job::Update => "claude update",
            Job::SignOut => "claude auth logout",
            Job::Cli => "",
        }
    }

    pub fn doing(self) -> &'static str {
        match self {
            Job::Install => "Installing Claude Code…",
            Job::SignIn => "Waiting for you to sign in in your browser…",
            Job::Update => "Updating Claude Code…",
            Job::SignOut => "Signing out of Claude…",
            Job::Cli => "Updating the provider's CLI…",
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
    pub newest: Option<String>,
    pub job: Option<Job>,
    pub lines: Vec<String>,
    pub url: Option<String>,
    pub failed: Option<(Job, String)>,
    pub code: Option<String>,
    pub signed: bool,
}

pub type Hub = Arc<Mutex<Setup>>;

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

// The installer puts claude in ~/.local/bin and adds that to the user PATH, which this process read before it ran.
fn on_path() {
    if crate::agents::acp::find("claude").is_some() {
        return;
    }
    let Some(bin) = std::env::home_dir().map(|h| h.join(".local").join("bin")).filter(|b| b.join(CLAUDE).is_file()) else { return };
    let paths: Vec<PathBuf> = std::iter::once(bin).chain(std::env::var_os("PATH").iter().flat_map(std::env::split_paths)).collect();
    if let Ok(joined) = std::env::join_paths(paths) {
        // shortcut: safe on Windows, which locks its environment block; on Unix a thread reading the environment meanwhile races it, move PATH into Command::env if that bites
        unsafe { std::env::set_var("PATH", joined) };
    }
}

pub fn detect(hub: &Hub, env: &[(String, String)]) {
    on_path();
    let have = crate::agents::slash::cli(&["--version".into()], None, env).ok().and_then(|o| version(&o));
    let status = have.as_ref().and_then(|_| crate::agents::slash::auth_status(env));
    let (signed_in, account) = status.as_ref().map(account).unwrap_or_default();
    let plan = status.as_ref().filter(|s| s["loggedIn"] == true).and_then(|s| s["subscriptionType"].as_str()).filter(|p| p.len() <= 40 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).map(str::to_lowercase);
    let newest = crate::update::curl(&["--max-time", "15", NEWEST]).and_then(|b| version(&String::from_utf8_lossy(&b)));
    let codex_plan = std::env::home_dir().and_then(|h| crate::agents::acp::codex_plan(&h));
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
    run(hub, job, job.line().into(), env, move |hub| detect(hub, &kept));
}

pub fn run(hub: &Hub, job: Job, line: String, env: Vec<(String, String)>, after: impl FnOnce(&Hub) + Send + 'static) {
    {
        let mut s = lock(hub);
        if s.job.is_some() {
            return;
        }
        (s.job, s.failed, s.lines, s.url, s.code) = (Some(job), None, Vec::new(), None, None);
    }
    let hub = hub.clone();
    std::thread::spawn(move || {
        watch(&hub, job, &line, &env);
        lock(&hub).checking |= job != Job::Cli;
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
}
