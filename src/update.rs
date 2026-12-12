use crate::platform::{self, TrayEvent};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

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
    }
}

pub fn busy() -> bool {
    matches!(state(), State::Checking | State::Downloading(_))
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
pub fn curl(args: &[&str]) -> Option<Vec<u8>> {
    let exe = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("curl.exe");
    let out = Command::new(exe).args(["-fsSL", "--max-time", "600"]).args(args).creation_flags(NO_WINDOW).output().ok()?;
    out.status.success().then_some(out.stdout)
}

#[cfg(unix)]
pub fn curl(args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("curl").args(["-fsSL", "--max-time", "600"]).args(args).output().ok()?;
    out.status.success().then_some(out.stdout)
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

pub fn download() {
    let State::Found { version, url } = state() else { return };
    // no installer to run here: the release page has the archive to unpack
    if cfg!(unix) {
        return platform::browse(&url);
    }
    set(State::Downloading(version.clone()));
    std::thread::spawn(move || {
        let ok = curl(&["-o", &installer().to_string_lossy(), &url]).is_some();
        if !ok {
            crate::crash::log(&format!("Update download failed: could not save {url} to {}", installer().display()));
        }
        set(State::Found { version, url });
        platform::send(TrayEvent::Downloaded(ok));
    });
}

#[cfg(windows)]
pub fn run_installer() -> std::io::Result<()> {
    Command::new(installer()).args(["/VERYSILENT", "/SUPPRESSMSGBOXES"]).creation_flags(BREAKAWAY_FROM_JOB).spawn().map(drop)
}

#[cfg(unix)]
pub fn run_installer() -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "updates install from the release page here"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
