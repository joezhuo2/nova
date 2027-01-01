use super::{HANDED, SINK, TrayEvent, send};
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use winit::window::Window;

const SHOW_ME: &str = "nova:show";
static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

fn opener() -> &'static str {
    if cfg!(target_os = "macos") { "open" } else { "xdg-open" }
}

// its own process group, so quitting Nova does not end the app it opened
fn detach(cmd: &mut Command) -> io::Result<()> {
    let mut child = cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn quiet(cmd: &mut Command) -> bool {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

pub fn has_bin(_: &Path) -> bool {
    true
}

pub fn recycle(path: &Path) -> bool {
    if cfg!(target_os = "macos") {
        let Ok(full) = std::path::absolute(path) else { return false };
        let script = ["on run argv", "set f to (POSIX file (item 1 of argv)) as alias", "tell application \"Finder\" to delete f", "end run"];
        return quiet(Command::new("osascript").args(script.iter().flat_map(|l| ["-e", l])).arg(full));
    }
    quiet(Command::new("gio").args(["trash", "--"]).arg(path))
}

pub fn browse(url: &str) {
    let image = |p: &Path| p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp", "bmp"].contains(&e.to_ascii_lowercase().as_str()));
    if url.starts_with("https://") || url.starts_with("http://") || image(Path::new(url)) {
        _ = detach(Command::new(opener()).arg(url));
    }
}

pub fn browse_chrome(url: &str) {
    let script = match cfg!(target_os = "macos") {
        true => "open -a 'Google Chrome' \"$0\" || open \"$0\"",
        false => "command -v google-chrome >/dev/null && exec google-chrome \"$0\"; exec xdg-open \"$0\"",
    };
    _ = detach(Command::new("sh").args(["-c", script, url]));
}

// a chat opens Chrome here only once its browser tool says that none is connected
pub fn browser_running() -> bool {
    true
}

pub fn raise_chrome(_: &str) -> bool {
    cfg!(target_os = "macos") && quiet(Command::new("open").args(["-a", "Google Chrome"]))
}

pub fn open(path: impl AsRef<std::ffi::OsStr>) -> io::Result<()> {
    detach(Command::new(opener()).arg(path))
}

pub fn reveal(path: &Path) -> io::Result<()> {
    match cfg!(target_os = "macos") {
        true => detach(Command::new("open").arg("-R").arg(path)),
        false => open(path.parent().unwrap_or(path)),
    }
}

pub fn console(line: &str, powershell: bool, env: &[(String, String)]) -> io::Result<()> {
    let set: String = env.iter().map(|(k, v)| format!("{k}='{}' ", v.replace('\'', "'\\''"))).collect();
    let line = &format!("{set}{line}");
    if powershell {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "its installer runs on Windows only, so install it from its website"));
    }
    if cfg!(target_os = "macos") {
        let script = ["on run argv", "tell application \"Terminal\"", "activate", "do script (item 1 of argv)", "end tell", "end run"];
        return detach(Command::new("osascript").args(script.iter().flat_map(|l| ["-e", l])).arg(line));
    }
    let kept = format!("{line}; exec \"${{SHELL:-/bin/sh}}\"");
    for (term, run) in [("x-terminal-emulator", "-e"), ("gnome-terminal", "--"), ("konsole", "-e"), ("xterm", "-e")] {
        match detach(Command::new(term).args([run, "sh", "-c", &kept])) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            done => return done,
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "no terminal app was found"))
}

pub fn hwnd(window: &Window) -> &Window {
    window
}

pub fn limited(_: &std::process::Child) {}

pub fn limit_cpu(_: u32) {}

// Nova leads its own process group; on a normal exit the group, its children included, gets SIGTERM
pub fn end_children_with_nova() {
    extern "C" fn end() {
        unsafe {
            if libc::getpgrp() == libc::getpid() {
                libc::signal(libc::SIGTERM, libc::SIG_IGN);
                libc::kill(0, libc::SIGTERM);
            }
        }
    }
    unsafe {
        libc::setpgid(0, 0);
        libc::atexit(end);
    }
}

// a helper holds the lock while it runs; it watches Nova's pid, so a crash does not leave the lock behind
pub fn keep_awake(on: bool) {
    static HELPER: Mutex<Option<std::process::Child>> = Mutex::new(None);
    let mut helper = HELPER.lock().unwrap();
    if let Some(mut c) = helper.take() {
        unsafe { libc::kill(-(c.id() as i32), libc::SIGTERM) };
        _ = c.wait();
    }
    if on {
        let me = std::process::id().to_string();
        let mut cmd = Command::new(if cfg!(target_os = "macos") { "caffeinate" } else { "systemd-inhibit" });
        if cfg!(target_os = "macos") {
            cmd.args(["-i", "-w", &me]);
        } else {
            cmd.args(["--what=sleep:idle", "--who=Nova", "--why=Agents are working", "tail", "-f", "/dev/null", "--pid", &me]);
        }
        *helper = cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
    }
}

pub fn fullscreen() -> bool {
    false
}

pub fn input_tick() -> u32 {
    0
}

pub fn attach_console() {}

pub fn low_priority(_idle: bool) {
    #[cfg(target_os = "linux")]
    unsafe {
        libc::nice(if _idle { 19 } else { 5 });
    }
}

pub fn trim_heap() {}

pub fn private_file(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    std::os::unix::fs::OpenOptionsExt::mode(std::fs::OpenOptions::new().write(true).create_new(true), 0o600).open(path)
}

pub fn end_socket(s: &std::net::TcpStream) {
    _ = s.shutdown(std::net::Shutdown::Both);
}

pub fn trim_working_set() {}

pub fn reduced_motion() -> bool {
    false
}

pub fn high_contrast() -> bool {
    false
}

pub fn text_scale() -> f32 {
    1.0
}

pub fn tell(text: &str) {
    eprintln!("{text}");
}

pub fn utc_offset() -> i64 {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() { 0 } else { tm.tm_gmtoff.into() }
    }
}

pub fn launches_at_login() -> bool {
    false
}

pub fn toggle_launch_at_login() {}

pub fn login_starts_hidden() {}

pub fn covered(_: &Window) -> bool {
    false
}

pub fn cursor_in(_: &Window) -> Option<glam::Vec2> {
    None
}

fn socket() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("nova.sock"))
}

// a second launch finds the first one's socket; the first Nova binds it and listens once its event loop runs
pub fn nova_is_running(show: bool) -> bool {
    let Some(path) = socket() else { return false };
    if let Ok(mut running) = UnixStream::connect(&path) {
        if show {
            _ = running.write_all(SHOW_ME.as_bytes());
        }
        return true;
    }
    _ = std::fs::remove_file(&path);
    _ = path.parent().map(std::fs::create_dir_all);
    if let (Ok(l), Ok(mut kept)) = (UnixListener::bind(&path), LISTENER.lock()) {
        *kept = Some(l);
    }
    false
}

pub fn hand_over(text: &str) -> bool {
    for _ in 0..40 {
        if let Some(mut running) = socket().and_then(|p| UnixStream::connect(p).ok()) {
            return running.write_all(text.as_bytes()).is_ok();
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    false
}

fn received(text: String) {
    match text.as_str() {
        "" => {}
        SHOW_ME => send(TrayEvent::Show),
        _ => {
            if let Ok(mut h) = HANDED.lock() {
                h.push(text);
            }
            send(TrayEvent::Handed);
        }
    }
}

pub fn round_corners(_: &Window) {}

pub fn ignore_new_taskbars(_: &Window) {}

pub fn frame_color(_: &Window, _: bool) {}

pub fn foreground() -> usize {
    0
}

pub fn focus(_: usize) {}

pub fn cursor() -> Option<(i32, i32)> {
    None
}

pub fn flash(window: &Window) {
    window.request_user_attention(Some(winit::window::UserAttentionType::Informational));
}

pub enum Tray {}

impl Tray {
    // no tray: only the sink and the hand-over listener, so None keeps closing and starting hidden from losing the window
    pub fn new(sink: impl Fn(TrayEvent) + Send + Sync + 'static) -> Option<Tray> {
        let listener = LISTENER.lock().ok().and_then(|mut l| l.take());
        if let (Ok(()), Some(listener)) = (SINK.set(Box::new(sink)), listener) {
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut text = String::new();
                    if stream.take(2048).read_to_string(&mut text).is_ok() {
                        received(text);
                    }
                }
            });
        }
        None
    }

    pub fn set_hotkey(&self, _: i32, _: &str) -> bool {
        match *self {}
    }
}

pub fn os_version() -> String {
    if cfg!(target_os = "macos") {
        let out = Command::new("sw_vers").arg("-productVersion").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        return format!("macOS {out}").trim_end().to_string();
    }
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|n| n.trim_matches('"').to_string()).unwrap_or_else(|| "Linux".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_hand_over_reaches_the_running_nova_and_a_show_request_shows_it() {
        super::received("nova-toast:open/abc".into());
        super::received(String::new());
        assert_eq!(crate::platform::handed(), ["nova-toast:open/abc"]);
        assert!(crate::platform::handed().is_empty(), "each hand-over is taken once");
        assert!(super::utc_offset().abs() <= 14 * 3600);
    }
}
