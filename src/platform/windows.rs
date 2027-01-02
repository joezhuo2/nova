use super::{HANDED, NOTIFY, PILOT_HOTKEY, QUICK_HOTKEY, QUIET, SHOW_HOTKEY, SINK, TrayEvent, send};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VkKeyScanW};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectCpuRateControlInformation,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CreateMutexW, GetCurrentProcess};
use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW, ShellExecuteW,
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION,
    NIN_SELECT, NINF_KEY, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, DefSubclassProc, SetWindowSubclass, Shell_NotifyIconW,
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsIconic, IsWindowVisible, SW_RESTORE, ShowWindowAsync};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY, FindWindowExW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COPYDATA};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, IMAGE_ICON, LR_SHARED, LoadImageW, FindWindowW, GetForegroundWindow, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO,
    FlashWindowEx, GetCursorPos, GetSystemMetrics, HICON, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_CONTEXTMENU, WM_HOTKEY, WM_LBUTTONUP, WM_NULL, WNDCLASSW, WS_OVERLAPPED,
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

const CALLBACK: u32 = WM_APP + 1;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
const SHOW: i32 = 1;
const QUIT: i32 = 2;
const ALERTS: i32 = 3;
const HUSH: i32 = 4;
const LOGIN: i32 = 5;
const UPDATE: i32 = 6;
static SHOW_KEY: Mutex<String> = Mutex::new(String::new());
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const TRAY_CLASS: &str = "NovaTray";

static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

/// Moves a file or folder to the Recycle Bin.
pub fn recycle(path: &std::path::Path) -> bool {
    let from: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).chain([0, 0]).collect();
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    (op.wFunc, op.pFrom, op.fFlags) = (FO_DELETE, from.as_ptr(), (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16);
    unsafe { SHFileOperationW(&mut op) == 0 }
}

pub fn has_bin(path: &std::path::Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW};
    const FIXED: u32 = 3;
    let mut root = [0u16; 1024];
    let from = wide(&path.to_string_lossy());
    unsafe { GetVolumePathNameW(from.as_ptr(), root.as_mut_ptr(), root.len() as u32) != 0 && GetDriveTypeW(root.as_ptr()) == FIXED }
}

/// Opens a web page in the default browser, or an image file in the system viewer. `explorer URL` opens the Documents folder instead when the address has a query.
pub fn browse(url: &str) {
    let image = |p: &std::path::Path| p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp", "bmp"].contains(&e.to_ascii_lowercase().as_str()));
    if url.starts_with("https://") || url.starts_with("http://") || image(std::path::Path::new(url)) {
        let url = url.to_string();
        // opening waits for the browser, which takes seconds when it has to start
        std::thread::spawn(move || shell_open(&url, None));
    }
}

pub const OPEN: &str = "--shell-open";

pub fn open_here(mut args: impl Iterator<Item = String>) -> i32 {
    let file = args.next().unwrap_or_default();
    i32::from(!shell_execute(&file, args.next().as_deref()))
}

fn shell_open(file: &str, args: Option<&str>) -> bool {
    use std::os::windows::process::CommandExt;
    let apart = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(OPEN).arg(file).args(args).creation_flags(CREATE_BREAKAWAY_FROM_JOB).status());
    apart.map_or_else(|_| shell_execute(file, args), |s| s.success())
}

fn shell_execute(file: &str, args: Option<&str>) -> bool {
    let args = args.map(wide);
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(file).as_ptr(), args.as_ref().map_or(null(), |a| a.as_ptr()), null(), 1) as isize > 32 }
}

pub fn browse_chrome(url: &str) {
    let url = url.to_string();
    std::thread::spawn(move || shell_open("chrome.exe", Some(&url)) || shell_open(&url, None));
}

pub fn browser_running() -> bool {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (mut more, mut found) = (Process32FirstW(snap, &mut p) != 0, false);
        while more && !found {
            let len = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            found = super::sharing::is_browser(&String::from_utf16_lossy(&p.szExeFile[..len]));
            more = Process32NextW(snap, &mut p) != 0;
        }
        windows_sys::Win32::Foundation::CloseHandle(snap);
        found
    }
}

pub fn raise_chrome(title: &str) -> bool {
    unsafe extern "system" fn each(hwnd: HWND, list: LPARAM) -> i32 {
        let mut buf = [0u16; 512];
        unsafe {
            let n = if IsWindowVisible(hwnd) != 0 { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) } else { 0 };
            if let Some(app) = crate::computer::os::name(hwnd).filter(|_| n > 0) {
                (*(list as *mut Vec<(HWND, String, String)>)).push((hwnd, app, String::from_utf16_lossy(&buf[..n as usize])));
            }
        }
        1
    }
    let mut found: Vec<(HWND, String, String)> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
    let Some(i) = super::browser_window(found.iter().map(|w| (w.1.as_str(), w.2.as_str())), title) else { return false };
    unsafe {
        if IsIconic(found[i].0) != 0 {
            ShowWindowAsync(found[i].0, SW_RESTORE);
        }
        SetForegroundWindow(found[i].0) != 0
    }
}

pub fn open(path: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    std::process::Command::new("explorer").arg(path).spawn().map(drop)
}

pub fn reveal(path: &std::path::Path) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new("explorer");
    // explorer reads /select only when the quoted path follows the comma with no space
    std::os::windows::process::CommandExt::raw_arg(&mut cmd, format!("/select,\"{}\"", path.display()));
    cmd.spawn().map(drop)
}

pub fn console(line: &str, powershell: bool, env: &[(String, String)]) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new("cmd");
    match powershell {
        true => cmd.args(["/C", "start", "", "powershell", "-NoExit", "-Command", line]),
        false => cmd.args(["/C", "start", "", "cmd", "/K", line]),
    };
    cmd.envs(env.iter().cloned()).spawn().map(drop)
}

pub fn wide(s: &str) -> Vec<u16> {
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

fn agents_job() -> HANDLE {
    static JOB: OnceLock<usize> = OnceLock::new();
    *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(null(), null());
        if !job.is_null() {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as _, size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32);
        }
        job as usize
    }) as HANDLE
}

pub fn limited(child: &std::process::Child) -> bool {
    unsafe { AssignProcessToJobObject(agents_job(), std::os::windows::io::AsRawHandle::as_raw_handle(child) as HANDLE) != 0 }
}

pub fn limit_cpu(percent: u32) -> bool {
    let mut info = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
    if (1..100).contains(&percent) {
        info.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
        info.Anonymous.CpuRate = percent * 100;
    }
    unsafe { SetInformationJobObject(agents_job(), JobObjectCpuRateControlInformation, &info as *const _ as _, size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32) != 0 }
}

/// Every child Nova starts joins Nova's job, so closing or killing Nova also ends them.
pub fn end_children_with_nova() {
    unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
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

pub fn low_priority(idle: bool) {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_IDLE};
    unsafe { SetThreadPriority(GetCurrentThread(), if idle { THREAD_PRIORITY_IDLE } else { THREAD_PRIORITY_BELOW_NORMAL }) };
}

pub fn trim_heap() {
    unsafe extern "system" {
        fn GetProcessHeap() -> *mut std::ffi::c_void;
        fn HeapCompact(heap: *mut std::ffi::c_void, flags: u32) -> usize;
        fn HeapSetInformation(heap: *mut std::ffi::c_void, class: i32, info: *const u32, len: usize) -> i32;
    }
    const OPTIMIZE_RESOURCES: i32 = 3;
    let info = [1u32, 0];
    unsafe {
        HeapSetInformation(std::ptr::null_mut(), OPTIMIZE_RESOURCES, info.as_ptr(), size_of_val(&info));
        HeapCompact(GetProcessHeap(), 0);
    }
}

pub fn private_file(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::{Foundation::GENERIC_WRITE, Security::*, Storage::FileSystem::{FILE_ALL_ACCESS, WRITE_DAC}, System::Threading::OpenProcessToken};
    let f = std::fs::OpenOptions::new().write(true).create_new(true).access_mode(GENERIC_WRITE | WRITE_DAC).share_mode(0).open(path)?;
    let ok = |done: i32| if done == 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) };
    let (mut token, mut user, mut acl, mut size) = (null_mut(), [0u64; 16], [0u64; 16], 0);
    let (bytes, list) = (size_of_val(&user) as u32, acl.as_mut_ptr().cast::<ACL>());
    unsafe {
        let mut rules: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let rules = (&raw mut rules).cast();
        ok(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token))?;
        let me = ok(GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), bytes, &mut size));
        CloseHandle(token);
        me?;
        ok(InitializeAcl(list, bytes, ACL_REVISION))?;
        ok(AddAccessAllowedAce(list, ACL_REVISION, FILE_ALL_ACCESS, (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid))?;
        ok(InitializeSecurityDescriptor(rules, 1))?;
        ok(SetSecurityDescriptorDacl(rules, 1, list, 0))?;
        ok(SetSecurityDescriptorControl(rules, SE_DACL_PROTECTED, SE_DACL_PROTECTED))?;
        ok(SetKernelObjectSecurity(f.as_raw_handle(), DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, rules))?;
    }
    Ok(f)
}

pub fn end_socket(s: &std::net::TcpStream) {
    use std::os::windows::io::AsRawSocket;
    _ = s.shutdown(std::net::Shutdown::Both);
    unsafe { windows_sys::Win32::System::IO::CancelIoEx(s.as_raw_socket() as _, std::ptr::null()) };
}

pub fn trim_working_set() {
    unsafe extern "system" {
        fn SetProcessWorkingSetSize(process: *mut std::ffi::c_void, min: usize, max: usize) -> i32;
    }
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

pub fn reduced_motion() -> bool {
    let mut animations: i32 = 1;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut animations as *mut _ as _, 0) };
    animations == 0
}

pub fn high_contrast() -> bool {
    let mut hc: HIGHCONTRASTW = unsafe { std::mem::zeroed() };
    hc.cbSize = size_of::<HIGHCONTRASTW>() as u32;
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, &mut hc as *mut _ as _, 0) };
    hc.dwFlags & HCF_HIGHCONTRASTON != 0
}

pub fn text_scale() -> f32 {
    let (mut percent, mut size) = (100u32, size_of::<u32>() as u32);
    let (key, value) = (wide("Software\\Microsoft\\Accessibility"), wide("TextScaleFactor"));
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut percent as *mut _ as _, &mut size) };
    percent.clamp(100, 225) as f32 / 100.0
}

/// Shows a message on a thread of its own, since the window's thread may be ending, and waits for it to be read.
pub fn tell(text: &str) {
    let (text, title) = (wide(text), wide("Nova"));
    _ = std::thread::spawn(move || unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND) }).join();
}

/// Local time minus UTC, in seconds.
pub fn utc_offset() -> i64 {
    const DAYLIGHT: u32 = 2;
    let mut zone = TIME_ZONE_INFORMATION::default();
    let extra = match unsafe { GetTimeZoneInformation(&mut zone) } {
        DAYLIGHT => zone.DaylightBias,
        _ => zone.StandardBias,
    };
    -i64::from(zone.Bias + extra) * 60
}

pub fn wsl_installed() -> bool {
    let (key, value) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Lxss"), wide("DefaultDistribution"));
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}

pub fn launches_at_login() -> bool {
    let (key, value) = (wide(RUN_KEY), wide("Nova"));
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}

pub fn toggle_launch_at_login() {
    let (key, value) = (wide(RUN_KEY), wide("Nova"));
    unsafe {
        if launches_at_login() {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr());
        } else if let Ok(exe) = std::env::current_exe() {
            set_login_command(&format!("\"{}\" --hidden", exe.display()));
        }
    }
}

fn set_login_command(command: &str) {
    let (key, value, command) = (wide(RUN_KEY), wide("Nova"), wide(command));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, command.as_ptr() as _, (command.len() * 2) as u32) };
}

/// Launch at login set up by an older Nova opened the window; it now starts in the tray.
pub fn login_starts_hidden() {
    let (key, value) = (wide(RUN_KEY), wide("Nova"));
    let (mut text, mut bytes) = ([0u16; 600], 1200u32);
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), text.as_mut_ptr() as _, &mut bytes) == 0 };
    let command = String::from_utf16_lossy(&text[..(bytes as usize / 2).min(600)]);
    let command = command.trim_end_matches('\0');
    if found && !command.is_empty() && !command.contains("--hidden") {
        set_login_command(&format!("{command} --hidden"));
    }
}

pub fn covered(hwnd: HWND) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgnIndirect, DeleteObject, GetMonitorInfoW, GetWindowRgnBox, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, NULLREGION, RGN_AND, RGN_DIFF};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_HWNDPREV, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, IsZoomed, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TRANSPARENT};
    let cloaked = |w| {
        let mut on = 0u32;
        unsafe { DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, (&raw mut on).cast(), 4) == 0 && on != 0 }
    };
    let bounds = |w| {
        let mut r = RECT::default();
        (unsafe { DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut r).cast(), size_of::<RECT>() as u32) } == 0).then_some(r)
    };
    if cloaked(hwnd) {
        return true;
    }
    let Some(own) = bounds(hwnd) else { return false };
    unsafe {
        let mut seen = vec![CreateRectRgnIndirect(&own)];
        let mut cut = |r: &RECT, how| {
            seen.push(CreateRectRgnIndirect(r));
            CombineRgn(seen[0], seen[0], seen[seen.len() - 1], how) == NULLREGION
        };
        let mut gone = false;
        if IsZoomed(hwnd) != 0 {
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
            if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m) != 0 {
                gone = cut(&m.rcMonitor, RGN_AND);
            }
        }
        let mut above = GetWindow(hwnd, GW_HWNDPREV);
        while !gone && !above.is_null() {
            let see_through = GetWindowLongPtrW(above, GWL_EXSTYLE) as u32 & (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP) != 0;
            if !see_through && IsWindowVisible(above) != 0 && IsIconic(above) == 0 && !cloaked(above) && GetWindowRgnBox(above, &mut RECT::default()) == 0 {
                gone = bounds(above).is_some_and(|r| cut(&r, RGN_DIFF));
            }
            above = GetWindow(above, GW_HWNDPREV);
        }
        seen.into_iter().for_each(|r| _ = DeleteObject(r));
        gone
    }
}

pub fn cursor_in(hwnd: HWND) -> Option<glam::Vec2> {
    let mut p = POINT { x: 0, y: 0 };
    let ok = unsafe { GetCursorPos(&mut p) != 0 && ScreenToClient(hwnd, &mut p) != 0 };
    ok.then(|| glam::Vec2::new(p.x as f32, p.y as f32))
}

/// True when another Nova already runs; `show` brings its window up.
pub fn nova_is_running(show: bool) -> bool {
    // the other one may still be starting, with no tray window yet, or be on its way out
    for _ in 0..60 {
        unsafe {
            let mutex = CreateMutexW(null(), 0, wide("NovaSingleInstance").as_ptr());
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return false;
            }
            let tray = FindWindowW(wide(TRAY_CLASS).as_ptr(), null());
            if !show || (!tray.is_null() && PostMessageW(tray, CALLBACK, 0, WM_LBUTTONUP as LPARAM) != 0) {
                return true;
            }
            CloseHandle(mutex);
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    false
}

const HAND_OVER: usize = 0x4e6f_7661;

fn received(data: &COPYDATASTRUCT) -> Option<String> {
    let bytes = data.cbData as usize;
    if data.dwData != HAND_OVER || bytes % 2 != 0 || bytes > 2048 || data.lpData.is_null() {
        return None;
    }
    String::from_utf16(unsafe { std::slice::from_raw_parts(data.lpData as *const u16, bytes / 2) }).ok()
}

// every running Nova gets it and acts only on what is its own; a Nova still starting gets a few seconds to make its window
pub fn hand_over(text: &str) -> bool {
    let data: Vec<u16> = text.encode_utf16().collect();
    let copy = COPYDATASTRUCT { dwData: HAND_OVER, cbData: (data.len() * 2) as u32, lpData: data.as_ptr() as _ };
    let class = wide(TRAY_CLASS);
    for _ in 0..40 {
        let (mut w, mut taken) = (null_mut(), false);
        unsafe {
            AllowSetForegroundWindow(ASFW_ANY);
            loop {
                w = FindWindowExW(null_mut(), w, class.as_ptr(), null());
                if w.is_null() {
                    break;
                }
                let mut result = 0;
                taken |= SendMessageTimeoutW(w, WM_COPYDATA, 0, &copy as *const _ as LPARAM, SMTO_ABORTIFHUNG, 5000, &mut result) != 0 && result == 1;
            }
        }
        if taken {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    false
}

pub fn frame_color(hwnd: HWND, light: bool) {
    let color = if light { u32::from_le_bytes([201, 197, 184, 0]) } else { DWMWA_COLOR_DEFAULT };
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, &color as *const _ as _, size_of_val(&color) as u32) };
}

pub fn round_corners(hwnd: HWND) {
    let round = DWMWCP_ROUND;
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &round as *const _ as _, size_of_val(&round) as u32) };
}

pub fn foreground() -> usize {
    unsafe { GetForegroundWindow() as usize }
}

pub fn held(chord: &str) -> bool {
    let down = |vk: i32| unsafe { GetAsyncKeyState(vk) } < 0;
    chord.split('+').any(|k| match k {
        "Ctrl" => down(0x11),
        "Alt" => down(0x12),
        "Shift" => down(0x10),
        "Space" => down(0x20),
        k => k.encode_utf16().next().map(|c| unsafe { VkKeyScanW(c) }).is_some_and(|vk| vk != -1 && down((vk & 0xff) as i32)),
    })
}

pub fn focus(window: usize) {
    if window != 0 {
        unsafe { SetForegroundWindow(window as HWND) };
    }
}

pub fn cursor() -> Option<(i32, i32)> {
    let mut p = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
}

// the request belongs to the calling thread, so the same thread has to take it back
pub fn keep_awake(on: bool) {
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
}

// true while a full screen app, game or presentation has the screen
pub fn fullscreen() -> bool {
    let mut state = 0;
    unsafe { SHQueryUserNotificationState(&mut state) == 0 && matches!(state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE) }
}

pub fn flash(hwnd: HWND) {
    let info = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 0, dwTimeout: 0 };
    unsafe { FlashWindowEx(&info) };
}

pub fn input_tick() -> u32 {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut info) };
    info.dwTime
}

fn icon() -> HICON {
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(GetSystemMetrics(SM_CYSMICON)).max(16);
        LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, size, size, LR_SHARED)
    }
}

// shortcut: uxtheme ordinal 135 (SetPreferredAppMode) is undocumented, switch to an owner-drawn menu if Windows drops it
fn menus_follow_system_theme() {
    unsafe {
        let uxtheme = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if let Some(set) = GetProcAddress(uxtheme, 135 as _) {
            let set: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set);
            set(1);
        }
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

/// Shell calls wait for Explorer, which can be busy for seconds while a taskbar starts, so they never run on the window's thread.
fn add(hwnd: HWND) {
    let hwnd = hwnd as isize;
    std::thread::spawn(move || add_now(hwnd as HWND));
}

fn add_now(hwnd: HWND) {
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

unsafe fn menu(hwnd: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING, SHOW as usize, wide(&format!("Show Nova\t{}", SHOW_KEY.lock().map(|k| k.clone()).unwrap_or_default())).as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        let quiet = QUIET.lock().map(|q| q.clone()).unwrap_or_default();
        for (id, on, label) in [(ALERTS, NOTIFY.load(std::sync::atomic::Ordering::Relaxed), "Notifications".into()), (HUSH, !quiet.is_empty(), format!("Quiet hours\t{quiet}")), (LOGIN, launches_at_login(), "Launch at login".into())] {
            AppendMenuW(m, MF_STRING | if on { MF_CHECKED } else { 0 }, id as usize, wide(&label).as_ptr());
        }
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        let busy = if crate::update::busy() { MF_GRAYED } else { 0 };
        AppendMenuW(m, MF_STRING | busy, UPDATE as usize, wide(&crate::update::label()).as_ptr());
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
            ALERTS => send(TrayEvent::Notifications),
            HUSH => send(TrayEvent::QuietHours),
            LOGIN => send(TrayEvent::Login),
            UPDATE => send(TrayEvent::Update),
            _ => {}
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        CALLBACK => match (l & 0xffff) as u32 {
            NIN_SELECT | KEY_SELECT | WM_LBUTTONUP => send(TrayEvent::Show),
            WM_CONTEXTMENU => unsafe { menu(hwnd) },
            _ => {}
        },
        WM_COPYDATA => {
            let Some(text) = unsafe { (l as *const COPYDATASTRUCT).as_ref() }.and_then(received) else { return 0 };
            if let Ok(mut h) = HANDED.lock() {
                h.push(text);
            }
            send(TrayEvent::Handed);
            return 1;
        }
        WM_HOTKEY if w == QUICK_HOTKEY as usize => send(TrayEvent::Quick),
        WM_HOTKEY if w == PILOT_HOTKEY as usize => send(TrayEvent::Pilot),
        WM_HOTKEY => send(TrayEvent::Toggle),
        m if m == taskbar_created() => add(hwnd),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    0
}

fn taskbar_created() -> u32 {
    *TASKBAR_CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) })
}

unsafe extern "system" fn without_taskbar_news(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == taskbar_created() { 0 } else { unsafe { DefSubclassProc(hwnd, msg, w, l) } }
}

/// winit answers a new taskbar with a call into Explorer on the window's thread, which freezes the window while Explorer is busy.
pub fn ignore_new_taskbars(hwnd: HWND) {
    unsafe { SetWindowSubclass(hwnd, Some(without_taskbar_news), 1, 0) };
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
        let class = wide(TRAY_CLASS);
        unsafe {
            menus_follow_system_theme();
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

    pub fn set_hotkey(&self, id: i32, chord: &str) -> bool {
        let (mods, key) = chord.rsplit_once('+').unwrap_or(("", chord));
        let held = [("Ctrl", MOD_CONTROL), ("Alt", MOD_ALT), ("Shift", MOD_SHIFT)];
        let mods = held.iter().filter(|h| mods.split('+').any(|m| m == h.0)).fold(MOD_NOREPEAT, |all, h| all | h.1);
        let key = if key == "Space" { " " } else { key };
        let vk = key.encode_utf16().next().map_or(-1, |c| unsafe { VkKeyScanW(c) });
        if let (SHOW_HOTKEY, Ok(mut shown)) = (id, SHOW_KEY.lock()) {
            *shown = chord.to_string();
        }
        unsafe {
            UnregisterHotKey(self.hwnd, id);
            vk != -1 && RegisterHotKey(self.hwnd, id, mods, (vk & 0xff) as u32) != 0
        }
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

pub fn os_version() -> String {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    let key = wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let text = |name: &str| {
        let (mut buf, mut bytes, value) = ([0u16; 64], 128u32, wide(name));
        let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr() as _, &mut bytes) } == 0;
        if ok { String::from_utf16_lossy(&buf[..(bytes as usize / 2).min(64)]).chars().filter(char::is_ascii_alphanumeric).collect() } else { String::new() }
    };
    let (mut ubr, mut size, value) = (0u32, 4u32, wide("UBR"));
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut ubr as *mut _ as _, &mut size) };
    let build = text("CurrentBuild");
    // the registry's ProductName still says Windows 10 on Windows 11
    let name = if build.parse::<u32>().unwrap_or(0) >= 22000 { "Windows 11" } else { "Windows 10" };
    format!("{name} {} (build {build}.{ubr})", text("DisplayVersion"))
}

#[cfg(test)]
mod tests {
    use super::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState, keep_awake};

    #[test]
    fn keeping_awake_asks_windows_not_to_sleep_and_takes_it_back() {
        keep_awake(true);
        assert_eq!(unsafe { SetThreadExecutionState(ES_CONTINUOUS) }, ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        keep_awake(true);
        keep_awake(false);
        assert_eq!(unsafe { SetThreadExecutionState(ES_CONTINUOUS) }, ES_CONTINUOUS);
    }

    #[test]
    fn the_app_icon_has_every_size_the_tray_asks_for() {
        let ico = include_bytes!("../../assets/nova.ico");
        let sizes: Vec<u8> = (0..ico[4] as usize).map(|i| ico[6 + i * 16]).collect();
        assert!([16, 20, 24, 32, 40, 48, 64, 0].iter().all(|s| sizes.contains(s)), "0 is 256 px");
    }

    #[test]
    fn a_new_taskbar_never_reaches_the_window_library() {
        use super::*;
        static SEEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        unsafe extern "system" fn count(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if msg == taskbar_created() || msg == WM_COPYDATA {
                SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        let class = wide("NovaNewTaskbarTest");
        unsafe {
            let wc = WNDCLASSW { lpfnWndProc: Some(count), hInstance: GetModuleHandleW(null()), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), wc.hInstance, null());
            ignore_new_taskbars(hwnd);
            for msg in [taskbar_created(), WM_COPYDATA] {
                windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(hwnd, msg, 0, 0);
            }
            DestroyWindow(hwnd);
        }
        assert_eq!(SEEN.load(std::sync::atomic::Ordering::Relaxed), 1, "only the other message gets through");
    }

    #[test]
    fn a_toast_handed_over_reaches_the_running_window_and_a_stranger_message_does_not() {
        use super::*;
        let class = wide("NovaTrayHandOverTest");
        let hwnd = unsafe {
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), wc.hInstance, null())
        };
        let text: Vec<u16> = "nova-toast:open/abc".encode_utf16().collect();
        let mut copy = COPYDATASTRUCT { dwData: HAND_OVER, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as _ };
        let deliver = |c: &COPYDATASTRUCT| unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(hwnd, WM_COPYDATA, 0, c as *const _ as LPARAM) };
        assert_eq!(deliver(&copy), 1);
        copy.dwData = 7;
        assert_eq!(deliver(&copy), 0, "another program's WM_COPYDATA is refused");
        (copy.dwData, copy.cbData) = (HAND_OVER, 3);
        assert_eq!(deliver(&copy), 0, "half a character is refused");
        assert_eq!(crate::platform::handed(), ["nova-toast:open/abc"]);
        assert!(crate::platform::handed().is_empty(), "each hand-over is taken once");
        unsafe { DestroyWindow(hwnd) };
    }

    #[test]
    fn agents_take_a_cpu_limit_and_lose_it_again() {
        let ping = std::path::Path::new(&std::env::var("SystemRoot").unwrap()).join("System32/ping.exe");
        let mut child = std::process::Command::new(ping).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        assert!(super::limited(&child));
        assert!([20, 0, 0, 100].into_iter().all(super::limit_cpu));
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn fill_truncates_and_terminates() {
        let mut buf = [7u16; 5];
        super::fill(&mut buf, "abcdefg");
        assert_eq!(buf, [97, 98, 99, 100, 0]);
        super::fill(&mut buf, "x");
        assert_eq!(buf, [120, 0, 0, 0, 0]);
    }
}
