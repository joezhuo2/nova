use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
#[cfg(unix)]
pub use self::unix::*;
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
    Console,
    Theme,
    Zoom,
    StarDensity,
    UsageNumbers,
    UsageLetters,
    UsageAlerts,
    VimKeys,
    ToolsInMessages,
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

pub const SHOW_HOTKEY: i32 = 1;
pub const QUICK_HOTKEY: i32 = 2;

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
