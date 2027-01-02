use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod sharing;
#[cfg(windows)]
mod windows;
#[cfg(unix)]
pub use self::unix::*;
#[cfg(windows)]
pub use self::sharing::watch_sharing;
#[cfg(windows)]
pub use self::windows::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayEvent {
    Show,
    #[cfg_attr(unix, allow(dead_code))]
    Toggle,
    Quick,
    Notifications,
    Quit,
    ReduceMotion,
    FrameRate,
    AlertSound,
    Handed,
    Escaped,
    #[cfg(windows)]
    Pilot,
    #[cfg(windows)]
    Piloted,
    Update,
    AutoUpdate,
    #[cfg_attr(unix, allow(dead_code))]
    InstallUpdates,
    HoverTips,
    EmptyHint,
    CursorTrail,
    BendSpace,
    BendStrands,
    OpenOnSend,
    #[cfg_attr(unix, allow(dead_code))]
    LinksInPreview,
    BlinkingStars,
    Layout,
    Theme,
    Zoom,
    StarDensity,
    Privacy,
    StatusChannel,
    UsageNumbers,
    UsageLetters,
    UsageAlerts,
    VimKeys,
    ToolsInMessages,
    ExpandSteps,
    CostEstimate,
    KeepAwake,
    #[cfg_attr(unix, allow(dead_code))]
    QuietFullscreen,
    QuietHours,
    AlertPermission,
    AlertQuestion,
    AlertPlan,
    AlertFinished,
    AlertFailed,
    AlertLimit,
    AlertUpdates,
    #[cfg_attr(unix, allow(dead_code))]
    AlertRunning,
    AlertSubagents,
    AlertScripted,
    #[cfg_attr(unix, allow(dead_code))]
    Login,
    Checked { manual: bool, ok: bool },
    Downloaded { ok: bool, manual: bool },
}

#[cfg(any(windows, test))]
fn browser_window<'a>(windows: impl Iterator<Item = (&'a str, &'a str)> + Clone, title: &str) -> Option<usize> {
    let of = |app: &str| windows.clone().position(|w| w.0 == app);
    let on_page = windows.clone().position(|w| ["chrome", "msedge"].contains(&w.0) && !title.is_empty() && w.1.starts_with(title));
    on_page.or_else(|| of("chrome")).or_else(|| of("msedge"))
}

pub const SHOW_HOTKEY: i32 = 1;
pub const QUICK_HOTKEY: i32 = 2;
#[cfg(windows)]
pub const PILOT_HOTKEY: i32 = 3;

pub static REDUCED: AtomicBool = AtomicBool::new(false);
pub static AUTO_UPDATE: AtomicBool = AtomicBool::new(true);
pub static TIPS: AtomicBool = AtomicBool::new(true);
pub static NOTIFY: AtomicBool = AtomicBool::new(true);
static QUIET: Mutex<String> = Mutex::new(String::new());

type Sink = Box<dyn Fn(TrayEvent) + Send + Sync>;
static SINK: OnceLock<Sink> = OnceLock::new();
static HANDED: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn send(e: TrayEvent) {
    if let Some(sink) = SINK.get() {
        sink(e);
    }
}

pub fn set_quiet(hours: &str) {
    if let Ok(mut q) = QUIET.lock() {
        *q = hours.into();
    }
}

pub fn handed() -> Vec<String> {
    HANDED.lock().map(|mut h| std::mem::take(&mut *h)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_window_on_the_page_comes_first_then_chrome_then_edge() {
        let pick = |list: &[(&str, &str)], title: &str| super::browser_window(list.iter().copied(), title);
        let open = [("code", "Shop"), ("msedge", "Mail - Microsoft Edge"), ("chrome", "News - Google Chrome"), ("chrome", "Shop - Google Chrome")];
        assert_eq!(pick(&open, "Shop"), Some(3));
        assert_eq!(pick(&open, "Gone"), Some(2));
        assert_eq!(pick(&open, ""), Some(2));
        assert_eq!(pick(&open[..2], "Shop"), Some(1));
        assert_eq!(pick(&open[..1], "Shop"), None);
    }
}
