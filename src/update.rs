use crate::platform::{self, TrayEvent};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

pub const IDLE: Duration = Duration::from_secs(300);
const LATEST: &str = "https://api.github.com/repos/joezhuo2/nova/releases/latest";
#[cfg(windows)]
const DOWNLOADS: &str = "https://github.com/joezhuo2/nova/releases/download/";
#[cfg(unix)]
const PAGES: &str = "https://github.com/joezhuo2/nova/releases/tag/";
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Current,
    Checking,
    Found { version: String, url: String },
    Downloading(String),
    Ready(String),
}

static STATE: Mutex<State> = Mutex::new(State::Current);

pub fn state() -> State {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set(s: State) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

#[cfg(windows)]
pub fn label() -> String {
    match state() {
        State::Current => format!("Up to date (v{})", env!("CARGO_PKG_VERSION")),
        State::Checking => "Checking for updates…".into(),
        State::Found { version, .. } => format!("Update found (v{version})"),
        State::Downloading(version) => format!("Downloading v{version}…"),
        State::Ready(version) => format!("Install v{version} now"),
    }
}

pub fn busy() -> bool {
    matches!(state(), State::Checking | State::Downloading(_))
}

pub fn ready() -> bool {
    matches!(state(), State::Ready(_))
}

pub fn install_when_idle(auto: bool, ready: bool, working: bool, idle: Duration) -> bool {
    auto && ready && !working && idle >= IDLE
}

pub fn numbers(version: &str) -> Vec<u32> {
    version.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

fn newer(release: &str, current: &str) -> Option<State> {
    let v: serde_json::Value = serde_json::from_str(release).ok()?;
    let version = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    #[cfg(windows)]
    let url = {
        let installer = |u: &&str| u.starts_with(DOWNLOADS) && u.ends_with("-setup.exe");
        v["assets"].as_array()?.iter().filter_map(|a| a["browser_download_url"].as_str()).find(installer)?.to_string()
    };
    #[cfg(unix)]
    let url = v["html_url"].as_str().filter(|u| u.starts_with(PAGES))?.to_string();
    (numbers(&version) > numbers(current)).then_some(State::Found { version, url })
}

#[cfg(windows)]
fn curl_command() -> Option<Command> {
    let exe = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("curl.exe");
    let mut c = Command::new(exe);
    c.creation_flags(NO_WINDOW);
    Some(c)
}

#[cfg(unix)]
fn curl_command() -> Option<Command> {
    Some(Command::new("curl"))
}

pub fn curl(args: &[&str]) -> Option<Vec<u8>> {
    let out = curl_command()?.args(["-fsSL", "--max-time", "600"]).args(args).output().ok()?;
    out.status.success().then_some(out.stdout)
}

pub fn fetching(url: &str, to: &std::path::Path, most: u64) -> Option<std::process::Child> {
    let null = std::process::Stdio::null;
    curl_command()?.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-time", "3600", "--max-filesize", &most.to_string(), "-o"]).arg(to).arg(url).stdin(null()).stdout(null()).stderr(null()).spawn().ok()
}

fn installer() -> PathBuf {
    std::env::temp_dir().join("nova-setup.exe")
}

pub fn check(manual: bool) {
    if busy() {
        return;
    }
    set(State::Checking);
    std::thread::spawn(move || {
        let release = curl(&["-H", "Accept: application/vnd.github+json", "-H", "User-Agent: nova", LATEST]);
        let found = release.as_ref().and_then(|r| newer(&String::from_utf8_lossy(r), env!("CARGO_PKG_VERSION")));
        if release.is_none() {
            crate::crash::log(&format!("Update check failed: could not read {LATEST}"));
        }
        set(found.unwrap_or(State::Current));
        platform::send(TrayEvent::Checked { manual, ok: release.is_some() });
    });
}

pub fn installer_failed() {
    set(State::Current);
}

pub fn download(manual: bool) {
    let State::Found { version, url } = state() else { return };
    // no installer to run here: the release page has the archive to unpack
    if cfg!(unix) {
        return platform::browse(&url);
    }
    set(State::Downloading(version.clone()));
    std::thread::spawn(move || {
        let ok = curl(&["--max-time", "7200", "--speed-limit", "1000", "--speed-time", "60", "-o", &installer().to_string_lossy(), &url]).is_some();
        if !ok {
            crate::crash::log(&format!("Update download failed: could not save {url} to {}", installer().display()));
        }
        set(if ok { State::Ready(version) } else { State::Found { version, url } });
        platform::send(TrayEvent::Downloaded { ok, manual });
    });
}

pub fn installer_args(relaunch: bool, hidden: bool, chat: Option<&str>) -> Vec<String> {
    let mut args = vec!["/VERYSILENT".to_string(), "/SUPPRESSMSGBOXES".into()];
    match (relaunch, hidden, chat.filter(|c| crate::toast::parse(&crate::toast::uri(&crate::toast::Act::Open((*c).into()))).is_some())) {
        (false, ..) => args.push("/NOLAUNCH".into()),
        (true, true, _) => args.push("/HIDDEN".into()),
        (true, false, Some(chat)) => args.push(format!("/OPEN={chat}")),
        (true, false, None) => {}
    }
    args
}

#[cfg(windows)]
pub fn run_installer(args: &[String]) -> std::io::Result<()> {
    Command::new(installer()).args(args).creation_flags(BREAKAWAY_FROM_JOB).spawn().map(drop)
}

#[cfg(unix)]
pub fn run_installer(_: &[String]) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "updates install from the release page here"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_installs_only_once_downloaded_and_nothing_would_be_interrupted() {
        let idle = IDLE + Duration::from_secs(1);
        assert!(install_when_idle(true, true, false, idle));
        assert!(install_when_idle(true, true, false, IDLE), "exactly the idle time is enough");
        assert!(!install_when_idle(false, true, false, idle), "off only notifies");
        assert!(!install_when_idle(true, false, false, idle), "nothing downloaded yet");
        assert!(!install_when_idle(true, true, true, idle), "a chat is working");
        assert!(!install_when_idle(true, true, false, IDLE - Duration::from_secs(1)), "the user is still at the keyboard");
    }

    #[test]
    fn the_installer_is_told_how_to_reopen_nova() {
        let args = |relaunch, hidden, chat| installer_args(relaunch, hidden, chat)[2..].to_vec();
        assert_eq!(installer_args(true, false, None), ["/VERYSILENT", "/SUPPRESSMSGBOXES"]);
        assert_eq!(args(false, false, Some("c1")), ["/NOLAUNCH"], "quitting Nova keeps it closed");
        assert_eq!(args(true, true, Some("c1")), ["/HIDDEN"], "a Nova in the tray comes back to the tray");
        assert_eq!(args(true, false, Some("6f3c-a_9")), ["/OPEN=6f3c-a_9"]);
        assert!(args(true, false, Some("x\" /DIR=C:\\")).is_empty(), "only a real chat id reaches the command line");
    }

    #[test]
    #[cfg(unix)]
    fn a_newer_release_points_at_its_page() {
        let release = |tag: &str, page: &str| format!(r#"{{"tag_name":"{tag}","html_url":"{page}","assets":[]}}"#);
        let page = format!("{PAGES}v0.10.0");
        assert_eq!(newer(&release("v0.10.0", &page), "0.9.3"), Some(State::Found { version: "0.10.0".into(), url: page.clone() }));
        assert_eq!(newer(&release("v0.10.0", &page), "0.10.0"), None);
        assert_eq!(newer(&release("v9.0.0", "https://example.com/nova"), "0.1.0"), None, "pages from elsewhere are ignored");
    }

    #[test]
    #[cfg(windows)]
    fn only_a_newer_release_with_our_installer_counts() {
        let release = |tag: &str, url: &str| format!(r#"{{"tag_name":"{tag}","assets":[{{"browser_download_url":"{url}"}}]}}"#);
        let setup = format!("{DOWNLOADS}v0.10.0/nova-0.10.0-windows-x64-setup.exe");
        let found = newer(&release("v0.10.0", &setup), "0.9.3");
        assert_eq!(found, Some(State::Found { version: "0.10.0".into(), url: setup.clone() }));
        assert_eq!(newer(&release("v0.10.0", &setup), "0.10.0"), None);
        assert_eq!(newer(&release("v0.10.0", &setup), "1.0.0"), None);
        assert_eq!(newer(&release("v9.0.0", "https://example.com/nova-setup.exe"), "0.1.0"), None, "installers from elsewhere are ignored");
        assert_eq!(newer("not json", "0.1.0"), None);
    }
}
