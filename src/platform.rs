use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_BALLOONUSERCLICK, NIN_SELECT, NINF_KEY, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO,
    FlashWindowEx, GetCursorPos, GetSystemMetrics, HICON, IDI_APPLICATION, IMAGE_ICON, LoadIconW, LoadImageW, MF_SEPARATOR, MF_STRING,
    PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_CONTEXTMENU, WM_LBUTTONUP, WM_NULL, WNDCLASSW, WS_OVERLAPPED,
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayEvent {
    Show,
    Quit,
    ToastClicked,
}

const CALLBACK: u32 = WM_APP + 1;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
const SHOW: i32 = 1;
const QUIT: i32 = 2;

type Sink = Box<dyn Fn(TrayEvent) + Send + Sync>;
static SINK: OnceLock<Sink> = OnceLock::new();
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn fill(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(n).chain(std::iter::repeat(0))) {
        *d = c;
    }
}

pub fn hwnd(window: &Window) -> HWND {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as HWND,
        _ => null_mut(),
    }
}

/// Every child Nova starts joins Nova's job, so closing or killing Nova also ends them.
pub fn end_children_with_nova() {
    unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as _, size);
        AssignProcessToJobObject(job, GetCurrentProcess());
    }
}

/// The release build has no console of its own; borrow the terminal's for `--agents` and `--stats`.
pub fn attach_console() {
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

pub fn round_corners(hwnd: HWND) {
    let round = DWMWCP_ROUND;
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &round as *const _ as _, size_of_val(&round) as u32) };
}

pub fn flash(hwnd: HWND) {
    let info = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 0, dwTimeout: 0 };
    unsafe { FlashWindowEx(&info) };
}

fn icon() -> HICON {
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let loaded = LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, w, h, 0);
        if loaded.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { loaded as HICON }
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

fn add(hwnd: HWND) {
    let mut d = data(hwnd);
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    d.uCallbackMessage = CALLBACK;
    d.hIcon = icon();
    fill(&mut d.szTip, "Nova");
    d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &d);
        Shell_NotifyIconW(NIM_SETVERSION, &d);
    }
}

fn send(e: TrayEvent) {
    if let Some(sink) = SINK.get() {
        sink(e);
    }
}

unsafe fn menu(hwnd: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING, SHOW as usize, wide("Show Nova").as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, QUIT as usize, wide("Quit").as_ptr());
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
        match picked {
            SHOW => send(TrayEvent::Show),
            QUIT => send(TrayEvent::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        CALLBACK => match (l & 0xffff) as u32 {
            NIN_SELECT | KEY_SELECT | WM_LBUTTONUP => send(TrayEvent::Show),
            WM_CONTEXTMENU => unsafe { menu(hwnd) },
            NIN_BALLOONUSERCLICK => send(TrayEvent::ToastClicked),
            _ => {}
        },
        m if TASKBAR_CREATED.get() == Some(&m) => add(hwnd),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    0
}

pub struct Tray {
    hwnd: HWND,
}

impl Tray {
    /// The icon's window lives on the winit thread, whose message loop also dispatches it.
    pub fn new(sink: impl Fn(TrayEvent) + Send + Sync + 'static) -> Option<Tray> {
        if SINK.set(Box::new(sink)).is_err() {
            return None;
        }
        let class = wide("NovaTray");
        unsafe {
            TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
            if hwnd.is_null() {
                return None;
            }
            add(hwnd);
            Some(Tray { hwnd })
        }
    }

    pub fn notify(&self, title: &str, text: &str) {
        let mut d = data(self.hwnd);
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_RESPECT_QUIET_TIME;
        fill(&mut d.szInfoTitle, title);
        fill(&mut d.szInfo, text);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &data(self.hwnd));
            DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fill_truncates_and_terminates() {
        let mut buf = [7u16; 5];
        super::fill(&mut buf, "abcdefg");
        assert_eq!(buf, [97, 98, 99, 100, 0]);
        super::fill(&mut buf, "x");
        assert_eq!(buf, [120, 0, 0, 0, 0]);
    }
}
