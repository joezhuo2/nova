use std::cell::RefCell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_NAMECHANGE, EnumWindows, GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetMessageW, GetWindowLongW,
    GetWindowThreadProcessId, InternalGetWindowText, IsWindow, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_THICKFRAME, WS_VISIBLE,
};

const BROWSERS: [(&str, &str); 9] = [
    ("chrome.exe", "Google Chrome"), ("msedge.exe", "Microsoft Edge"), ("brave.exe", "Brave"), ("vivaldi.exe", "Vivaldi"), ("opera.exe", "Opera"), ("arc.exe", "Arc"), ("chromium.exe", "Chromium"),
    ("thorium.exe", "Thorium"), ("comet.exe", "Comet"),
];
pub fn is_browser(exe: &str) -> bool {
    BROWSERS.iter().any(|b| b.0.eq_ignore_ascii_case(exe))
}

const BLIND: &str = "Windows did not let Nova look for screen sharing";

struct Seen {
    class: String,
    title: String,
    exe: String,
    style: u32,
    ex: u32,
}

type Held = (isize, bool, String);

thread_local! {
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(Vec::new()) };
    static UNNAMED: RefCell<Vec<(isize, HWINEVENTHOOK)>> = const { RefCell::new(Vec::new()) };
    static TELL: RefCell<Option<Box<dyn Fn(Option<String>)>>> = const { RefCell::new(None) };
}

fn sharer(w: &Seen) -> Option<(bool, String)> {
    let (exe, title) = (w.exe.to_lowercase(), w.title.to_lowercase());
    if matches!(exe.as_str(), "obs64.exe" | "obs32.exe") {
        return (w.class.starts_with("Qt") && w.class.contains("QWindowIcon")).then(|| (true, "OBS is open".into()));
    }
    if w.style & WS_VISIBLE == 0 {
        return None;
    }
    let sharing = |who: &str| Some((false, format!("{who} is sharing your screen")));
    if let Some((_, name)) = BROWSERS.iter().find(|b| b.0 == exe) {
        let bar = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        return sharing(name).filter(|_| w.class == "Chrome_WidgetWin_1" && w.ex & bar == bar && w.style & WS_THICKFRAME == 0 && !title.is_empty());
    }
    match exe.as_str() {
        "firefox.exe" if title.contains("sharing indicator") => sharing("Firefox"),
        "cpthost.exe" => sharing("Zoom"),
        "zoom.exe" if w.class == "ZPFloatToolbarClass" => sharing("Zoom"),
        "ms-teams.exe" if title.contains("sharing control bar") => sharing("Microsoft Teams"),
        _ => None,
    }
}

fn seen(hwnd: HWND) -> Seen {
    let text = |read: &dyn Fn(*mut u16, i32) -> i32| {
        let mut b = [0u16; 256];
        let n = read(b.as_mut_ptr(), b.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&b[..n])
    };
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        let mut path = [0u16; 1024];
        let mut n = path.len() as u32;
        if process.is_null() || QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut n) == 0 {
            n = 0;
        }
        if !process.is_null() {
            CloseHandle(process);
        }
        let path = String::from_utf16_lossy(&path[..n as usize]);
        Seen {
            class: text(&|b, n| GetClassNameW(hwnd, b, n)),
            title: text(&|b, n| InternalGetWindowText(hwnd, b, n)),
            exe: path.rsplit('\\').next().unwrap_or_default().into(),
            style: GetWindowLongW(hwnd, GWL_STYLE) as u32,
            ex: GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
        }
    }
}

fn nameless(w: &Seen) -> bool {
    w.title.is_empty() && sharer(w).is_none() && ["sharing indicator", "sharing control bar"].iter().any(|t| sharer(&Seen { title: (*t).into(), class: w.class.clone(), exe: w.exe.clone(), ..*w }).is_some())
}

fn await_name(hwnd: HWND, gone: bool) {
    let waits = !gone && unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd && nameless(&seen(hwnd));
    UNNAMED.with_borrow_mut(|list| {
        list.retain(|(h, hook)| {
            let keep = if *h == hwnd as isize { waits } else { unsafe { IsWindow(*h as HWND) != 0 } };
            if !keep {
                unsafe { UnhookWinEvent(*hook) };
            }
            keep
        });
        if waits && !list.iter().any(|l| l.0 == hwnd as isize) {
            let mut pid = 0;
            let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
            let hook = unsafe { SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, null_mut(), Some(event), pid, thread, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
            if !hook.is_null() {
                list.push((hwnd as isize, hook));
            }
        }
    });
}

fn hold(hwnd: HWND, held: &mut Vec<Held>) {
    if let Some((stays, who)) = Some(hwnd as isize).filter(|h| !held.iter().any(|x| x.0 == *h)).and_then(|_| sharer(&seen(hwnd))) {
        held.push((hwnd as isize, stays, who));
    }
}

fn now(held: &[Held]) -> Option<String> {
    held.iter().find(|h| !h.1).or(held.first()).map(|h| h.2.clone())
}

fn open_windows() -> Vec<Held> {
    unsafe extern "system" fn each(hwnd: HWND, into: LPARAM) -> i32 {
        hold(hwnd, unsafe { &mut *(into as *mut Vec<Held>) });
        1
    }
    let mut held: Vec<Held> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut held as *mut Vec<Held> as LPARAM) };
    held
}

unsafe extern "system" fn event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != 0 || child != 0 || hwnd.is_null() {
        return;
    }
    let gone = matches!(event, EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE);
    let (was, is) = HELD.with_borrow_mut(|held| {
        let was = now(held);
        held.retain(|h| unsafe { IsWindow(h.0 as HWND) != 0 } && !(h.0 == hwnd as isize && (event == EVENT_OBJECT_DESTROY || gone && !h.1)));
        if !gone && unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd {
            hold(hwnd, held);
        }
        (was, now(held))
    });
    await_name(hwnd, gone);
    if was != is {
        TELL.with_borrow(|tell| tell.iter().for_each(|t| t(is.clone())));
    }
}

pub fn watch_sharing(tell: impl Fn(Option<String>) + Send + 'static) -> Option<String> {
    let first = now(&open_windows());
    let was = first.clone();
    std::thread::spawn(move || {
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE, null_mut(), Some(event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
        if hook.is_null() {
            return tell(Some(BLIND.into()));
        }
        let held = open_windows();
        let is = now(&held);
        if is != was {
            tell(is);
        }
        HELD.set(held);
        TELL.set(Some(Box::new(tell)));
        let mut m: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut m, null_mut(), 0, 0) } > 0 {
            unsafe { DispatchMessageW(&m) };
        }
    });
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_sharing_bar_or_a_recorder_counts() {
        let of = |exe: &str, class: &str, title: &str, style: u32, ex: u32| sharer(&Seen { class: class.into(), title: title.into(), exe: exe.into(), style, ex }).map(|s| s.1);
        let chrome = "Chrome_WidgetWin_1";
        assert_eq!(of("chrome.exe", chrome, "meet.google.com is sharing your screen.", 0x1608_0000, 0x20_0088).as_deref(), Some("Google Chrome is sharing your screen"));
        assert_eq!(of("msedge.exe", chrome, "discord.com teilt ein Fenster.", 0x1608_0000, 0x20_0088).as_deref(), Some("Microsoft Edge is sharing your screen"));
        assert_eq!(of("chrome.exe", chrome, "Inbox - Google Chrome", 0x16CF_0000, 0x20_0100), None, "a normal window");
        assert_eq!(of("chrome.exe", chrome, "Picture in picture", 0x160C_0000, 0x20_0088), None, "a floating video has a sizing frame");
        assert_eq!(of("chrome.exe", chrome, "", 0x1608_0000, 0x20_0088), None, "a menu or tooltip");
        let unnamed = |style: u32, title: &str| nameless(&Seen { class: chrome.into(), title: title.into(), exe: "chrome.exe".into(), style, ex: 0x20_0088 });
        assert!(unnamed(0x1608_0000, "") && !unnamed(0x16CF_0000, "") && !unnamed(0x1608_0000, "x is sharing"), "a bar may get its title late");
        assert_eq!(of("chrome.exe", chrome, "x is sharing a window.", 0x0608_0000, 0x20_0088), None, "not shown yet");
        assert_eq!(of("obs64.exe", "Qt6111QWindowIcon", "", 0x86CF_0000, 0x100).as_deref(), Some("OBS is open"), "also while it hides in the tray");
        assert_eq!(of("obs64.exe", "Qt6111ClipboardView", "", 0x04C0_0000, 0x100), None);
        assert_eq!(of("notepad.exe", "Notepad", "x is sharing your screen.", 0x16CF_0000, 0x88), None);
    }
}
