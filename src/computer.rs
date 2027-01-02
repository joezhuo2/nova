use crate::util::lock;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const PREFIX: &str = "computer_";
pub const ACTIONS: [&str; 7] = ["screenshot", "click", "move", "drag", "scroll", "type", "key"];
pub const WATCH: Duration = Duration::from_secs(120);
#[cfg_attr(not(windows), allow(dead_code))]
const LONG: u32 = 1568;
static BUSY: Mutex<()> = Mutex::new(());
const SETTLE: Duration = Duration::from_millis(300);
const TWICE: u64 = 600;
const HALT: u64 = 3000;
const STOPPED: &str = "The user pressed Esc twice to stop computer use: stop here and ask what they want";

static ARMED: AtomicU64 = AtomicU64::new(0);
static QUIET: AtomicU64 = AtomicU64::new(0);
static HALTED: AtomicU64 = AtomicU64::new(0);
static WATCHING: AtomicBool = AtomicBool::new(false);

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub fn tools() -> Value {
    let n = |what: &str| json!({"type": "number", "description": what});
    let (x, y) = (n("Pixels from the left of the latest screenshot"), n("Pixels from the top of the latest screenshot"));
    json!([
        {
            "name": "computer_screenshot",
            "description": "Take a screenshot of the user's main screen. Every other computer_ tool acts on the user's real desktop and returns a new screenshot, so call this only to look first or to wait for something to load. The user stops you by pressing Esc twice.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "computer_click",
            "description": "Click a point on the user's screen.",
            "inputSchema": {"type": "object", "properties": {"x": x, "y": y, "button": {"type": "string", "enum": ["left", "right", "middle"], "description": "Defaults to left"}, "count": {"type": "integer", "minimum": 1, "maximum": 3, "description": "2 for a double click; defaults to 1"}}, "required": ["x", "y"]}
        },
        {
            "name": "computer_move",
            "description": "Move the pointer to a point on the user's screen without clicking, to hover.",
            "inputSchema": {"type": "object", "properties": {"x": x, "y": y}, "required": ["x", "y"]}
        },
        {
            "name": "computer_drag",
            "description": "Press the left button at one point of the user's screen, drag to another and let go.",
            "inputSchema": {"type": "object", "properties": {"x": x, "y": y, "to_x": n("Where to let go, pixels from the left"), "to_y": n("Where to let go, pixels from the top")}, "required": ["x", "y", "to_x", "to_y"]}
        },
        {
            "name": "computer_scroll",
            "description": "Turn the mouse wheel over a point on the user's screen.",
            "inputSchema": {"type": "object", "properties": {"x": x, "y": y, "down": {"type": "integer", "description": "Wheel notches down; negative scrolls up"}, "right": {"type": "integer", "description": "Wheel notches right; negative scrolls left"}}, "required": ["x", "y"]}
        },
        {
            "name": "computer_type",
            "description": "Type text into the window in front on the user's screen. Click the field first.",
            "inputSchema": {"type": "object", "properties": {"text": {"type": "string", "description": "The text; a line break presses Enter"}}, "required": ["text"]}
        },
        {
            "name": "computer_key",
            "description": "Press a key or a combination in the window in front on the user's screen.",
            "inputSchema": {"type": "object", "properties": {"keys": {"type": "string", "description": "Such as enter, ctrl+s, alt+tab, win+r, ctrl+shift+esc, f5, pagedown"}}, "required": ["keys"]}
        }
    ])
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn fit(w: u32, h: u32) -> (u32, u32) {
    within(w, h, LONG)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn within(w: u32, h: u32, limit: u32) -> (u32, u32) {
    let long = w.max(h).max(1);
    if long <= limit { (w, h) } else { ((w * limit / long).max(1), (h * limit / long).max(1)) }
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Press,
    Field,
    Text,
    Page,
    Other,
}

#[cfg(windows)]
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub name: String,
    pub role: Role,
    pub secret: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn keys(spec: &str) -> Result<Vec<u16>, String> {
    let code = |name: &str| -> Option<u16> {
        let lower = name.trim().to_ascii_lowercase();
        Some(match lower.as_str() {
            "ctrl" | "control" => 0x11,
            "alt" => 0x12,
            "shift" => 0x10,
            "win" | "windows" | "super" | "cmd" | "meta" => 0x5B,
            "enter" | "return" => 0x0D,
            "tab" => 0x09,
            "esc" | "escape" => 0x1B,
            "space" => 0x20,
            "backspace" => 0x08,
            "delete" | "del" => 0x2E,
            "insert" => 0x2D,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" | "pgup" => 0x21,
            "pagedown" | "pgdn" => 0x22,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            "printscreen" => 0x2C,
            "plus" => 0xBB,
            "minus" | "-" => 0xBD,
            "comma" | "," => 0xBC,
            "period" | "." => 0xBE,
            "slash" | "/" => 0xBF,
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k.as_bytes()[0].to_ascii_uppercase() as u16,
            k => k.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=24).contains(n)).map(|n| 0x6F + n)?,
        })
    };
    let codes = spec.split('+').map(|k| code(k).ok_or_else(|| format!("{} is not a key: write a combination like ctrl+s, alt+tab, enter or f5", k.trim()))).collect::<Result<Vec<_>, _>>()?;
    if codes.len() > 5 { Err("A combination holds at most 5 keys".into()) } else { Ok(codes) }
}

pub fn stopped() {
    HALTED.store(now() + HALT, Ordering::Relaxed);
}

pub fn halted() -> bool {
    now() < HALTED.load(Ordering::Relaxed)
}

#[cfg(windows)]
pub fn act(tool: &str, args: &Value) -> Result<(), String> {
    let _one = lock(&BUSY);
    if halted() {
        return Err("Stopped".into());
    }
    arm();
    os::act(tool, args)
}

#[cfg(windows)]
pub fn frame(limit: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let _one = lock(&BUSY);
    arm();
    os::jpeg(limit)
}

#[cfg(windows)]
pub use os::{control, size};

pub fn run(tool: &str, args: &Value) -> Result<String, String> {
    let _one = lock(&BUSY);
    let halted = || if halted() { Err(STOPPED.to_string()) } else { Ok(()) };
    halted()?;
    arm();
    os::act(tool, args)?;
    if tool != "computer_screenshot" {
        std::thread::sleep(SETTLE);
    }
    halted()?;
    os::shot()
}

pub fn app(tool: &str, args: &Value) -> Option<String> {
    os::app(tool, args)
}

pub fn arm() {
    ARMED.store(now() + WATCH.as_millis() as u64, Ordering::Relaxed);
    if !WATCHING.swap(true, Ordering::SeqCst) {
        std::thread::spawn(watch);
    }
}

fn watch() {
    let (mut down, mut last) = (false, None::<u64>);
    loop {
        while now() < ARMED.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(15));
            let (is, t) = (os::escape(), now());
            if is && !down && t >= QUIET.load(Ordering::Relaxed) {
                if last.take().is_some_and(|l| t - l < TWICE) {
                    stopped();
                    crate::platform::send(crate::platform::TrayEvent::Escaped);
                } else {
                    last = Some(t);
                }
            }
            down = is;
        }
        WATCHING.store(false, Ordering::SeqCst);
        if now() >= ARMED.load(Ordering::Relaxed) || WATCHING.swap(true, Ordering::SeqCst) {
            return;
        }
    }
}

#[cfg(not(windows))]
mod os {
    use serde_json::Value;

    pub fn act(_: &str, _: &Value) -> Result<(), String> {
        Err("Computer use works on Windows only for now".into())
    }

    pub fn shot() -> Result<String, String> {
        Err("Computer use works on Windows only for now".into())
    }

    pub fn app(_: &str, _: &Value) -> Option<String> {
        None
    }

    pub fn escape() -> bool {
        false
    }
}

#[cfg(windows)]
pub mod os {
    use super::{Control, QUIET, Role, TWICE, fit, keys, now, within};
    use image::ImageEncoder;
    use serde_json::Value;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT};
    use windows_sys::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HALFTONE, ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
        MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowTextW, GetWindowThreadProcessId, SM_CXSCREEN, SM_CYSCREEN, SetCursorPos, WindowFromPoint};

    const OWN: &str = "Nova's own window is off limits to computer use: act on another window, or ask the user to move Nova aside";

    fn screen() -> (i32, i32) {
        unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1), GetSystemMetrics(SM_CYSCREEN).max(1)) }
    }

    fn point(args: &Value, kx: &str, ky: &str) -> Result<POINT, String> {
        let ((w, h), (sw, sh)) = (screen(), fit(screen().0 as u32, screen().1 as u32));
        let at = |k: &str, real: i32, shot: u32| args[k].as_f64().map(|v| ((v * real as f64 / shot as f64) as i32).clamp(0, real - 1)).ok_or_else(|| format!("{k} must be a number of pixels in the latest screenshot"));
        Ok(POINT { x: at(kx, w, sw)?, y: at(ky, h, sh)? })
    }

    fn target(tool: &str, args: &Value) -> Option<HWND> {
        let hwnd = match tool {
            "computer_screenshot" => return None,
            "computer_type" | "computer_key" => unsafe { GetForegroundWindow() },
            _ => unsafe { GetAncestor(WindowFromPoint(point(args, "x", "y").ok()?), GA_ROOT) },
        };
        (!hwnd.is_null()).then_some(hwnd)
    }

    fn pid(hwnd: HWND) -> u32 {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        pid
    }

    pub fn name(hwnd: HWND) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid(hwnd));
            if process.is_null() {
                return None;
            }
            let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(process);
            ok
        };
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        (ok != 0).then(|| std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_lowercase())).flatten()
    }

    pub fn app(tool: &str, args: &Value) -> Option<String> {
        target(tool, args).and_then(name)
    }

    pub fn escape() -> bool {
        unsafe { GetAsyncKeyState(0x1B) < 0 }
    }

    fn send(inputs: &[INPUT]) -> Result<(), String> {
        let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
        if sent as usize == inputs.len() { Ok(()) } else { Err("Windows refused the input: the window in front may be running as administrator".into()) }
    }

    fn mouse(flags: u32, data: i32) -> INPUT {
        INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
    }

    fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
    }

    fn go(p: POINT) -> Result<(), String> {
        if unsafe { SetCursorPos(p.x, p.y) } != 0 { Ok(()) } else { Err("Windows refused to move the pointer".into()) }
    }

    pub fn act(tool: &str, args: &Value) -> Result<(), String> {
        if target(tool, args).is_some_and(|h| pid(h) == std::process::id()) {
            return Err(OWN.into());
        }
        match tool {
            "computer_screenshot" => Ok(()),
            "computer_move" => go(point(args, "x", "y")?),
            "computer_click" => {
                let (down, up) = match args["button"].as_str().unwrap_or("left") {
                    "left" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
                    "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
                    "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
                    b => return Err(format!("{b} is not a button: use left, right or middle")),
                };
                go(point(args, "x", "y")?)?;
                let presses: Vec<INPUT> = (0..args["count"].as_u64().unwrap_or(1).clamp(1, 3)).flat_map(|_| [mouse(down, 0), mouse(up, 0)]).collect();
                send(&presses)
            }
            "computer_drag" => {
                let (from, to) = (point(args, "x", "y")?, point(args, "to_x", "to_y")?);
                if unsafe { pid(GetAncestor(WindowFromPoint(to), GA_ROOT)) } == std::process::id() {
                    return Err(OWN.into());
                }
                go(from)?;
                send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)])?;
                for i in 1..=8 {
                    std::thread::sleep(Duration::from_millis(20));
                    _ = go(POINT { x: from.x + (to.x - from.x) * i / 8, y: from.y + (to.y - from.y) * i / 8 });
                }
                std::thread::sleep(Duration::from_millis(60));
                send(&[mouse(MOUSEEVENTF_LEFTUP, 0)])
            }
            "computer_scroll" => {
                let notches = |k: &str| args[k].as_i64().unwrap_or(0).clamp(-50, 50) as i32 * 120;
                let (down, right) = (notches("down"), notches("right"));
                if down == 0 && right == 0 {
                    return Err("Give down or right a number of wheel notches".into());
                }
                go(point(args, "x", "y")?)?;
                let turns: Vec<INPUT> = [(MOUSEEVENTF_WHEEL, -down), (MOUSEEVENTF_HWHEEL, right)].into_iter().filter(|t| t.1 != 0).map(|(f, d)| mouse(f, d)).collect();
                send(&turns)
            }
            "computer_type" => {
                let text = args["text"].as_str().filter(|t| !t.is_empty()).ok_or("text must not be empty")?;
                let taps: Vec<INPUT> = text
                    .encode_utf16()
                    .filter(|u| *u != 13)
                    .flat_map(|u| match u {
                        10 => [key(0x0D, 0, 0), key(0x0D, 0, KEYEVENTF_KEYUP)],
                        9 => [key(0x09, 0, 0), key(0x09, 0, KEYEVENTF_KEYUP)],
                        u => [key(0, u, KEYEVENTF_UNICODE), key(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)],
                    })
                    .collect();
                taps.chunks(64).try_for_each(send)
            }
            "computer_key" => {
                let codes = keys(args["keys"].as_str().unwrap_or_default())?;
                if codes.contains(&0x1B) {
                    QUIET.store(now() + TWICE, Ordering::Relaxed);
                }
                let wide = |vk: u16| if (0x21..=0x2E).contains(&vk) || vk == 0x5B { KEYEVENTF_EXTENDEDKEY } else { 0 };
                let presses: Vec<INPUT> = codes.iter().map(|&vk| key(vk, 0, wide(vk))).chain(codes.iter().rev().map(|&vk| key(vk, 0, wide(vk) | KEYEVENTF_KEYUP))).collect();
                send(&presses)
            }
            t => Err(format!("{t} is not a Nova tool")),
        }
    }

    pub fn size() -> (u32, u32) {
        fit(screen().0 as u32, screen().1 as u32)
    }

    pub fn jpeg(limit: u32) -> Result<(Vec<u8>, u32, u32), String> {
        let (w, h) = within(screen().0 as u32, screen().1 as u32, limit);
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).write_image(&pixels(w, h)?, w, h, image::ExtendedColorType::Rgb8).map_err(|e| format!("Could not read the screen: {e}"))?;
        Ok((out, w, h))
    }

    #[allow(non_upper_case_globals)]
    pub fn control(tool: &str, args: &Value) -> Option<Control> {
        use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
        use windows::Win32::UI::Accessibility::*;
        use windows::core::Interface;
        let role = |e: &IUIAutomationElement| match unsafe { e.CurrentControlType() }.unwrap_or_default() {
            UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId | UIA_MenuItemControlTypeId | UIA_CheckBoxControlTypeId => Role::Press,
            UIA_EditControlTypeId | UIA_ComboBoxControlTypeId => Role::Field,
            UIA_HyperlinkControlTypeId | UIA_ListItemControlTypeId | UIA_TextControlTypeId | UIA_TabItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId => Role::Text,
            UIA_DocumentControlTypeId => Role::Page,
            _ => Role::Other,
        };
        let name = |e: &IUIAutomationElement| unsafe { e.CurrentName() }.map(|n| n.to_string()).unwrap_or_default();
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let eye: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL).ok()?;
            _ = (eye.SetConnectionTimeout(1500), eye.SetTransactionTimeout(1500));
            let eye: IUIAutomation = eye.cast().ok()?;
            let at = match tool {
                "computer_type" | "computer_key" => eye.GetFocusedElement().ok()?,
                _ => {
                    let p = if tool == "computer_drag" { point(args, "to_x", "to_y") } else { point(args, "x", "y") }.ok()?;
                    eye.ElementFromPoint(windows::Win32::Foundation::POINT { x: p.x, y: p.y }).ok()?
                }
            };
            let mut found = Control { name: name(&at), role: role(&at), secret: at.CurrentIsPassword().is_ok_and(|p| p.as_bool()) };
            let (walker, mut up) = (eye.ControlViewWalker().ok()?, at);
            for _ in 0..4 {
                if matches!(found.role, Role::Press | Role::Field | Role::Page) {
                    break;
                }
                let Ok(over) = walker.GetParentElement(&up) else { break };
                let (named, kind) = (name(&over), role(&over));
                if kind == Role::Press || (kind == Role::Text && found.role == Role::Other) {
                    found = Control { name: if named.is_empty() { found.name } else { named }, role: kind, ..found };
                }
                up = over;
            }
            Some(found)
        }
    }

    fn pixels(w: u32, h: u32) -> Result<Vec<u8>, String> {
        let (sw, sh) = screen();
        let mut px = vec![0u8; (w * h * 4) as usize];
        let rows = unsafe {
            let screen = GetDC(null_mut());
            let mem = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, w as i32, h as i32);
            let old = SelectObject(mem, bitmap);
            SetStretchBltMode(mem, HALFTONE);
            let drawn = StretchBlt(mem, 0, 0, w as i32, h as i32, screen, 0, 0, sw, sh, SRCCOPY | CAPTUREBLT);
            SelectObject(mem, old);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let rows = if drawn != 0 { GetDIBits(screen, bitmap, 0, h, px.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) } else { 0 };
            DeleteObject(bitmap);
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            rows
        };
        if rows == 0 {
            return Err("Windows did not let Nova read the screen".into());
        }
        Ok(px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect())
    }

    pub fn shot() -> Result<String, String> {
        static N: AtomicU32 = AtomicU32::new(0);
        let (sw, sh) = screen();
        let (w, h) = fit(sw as u32, sh as u32);
        let rgb = pixels(w, h)?;
        let path = std::env::temp_dir().join(format!("nova-screen-{}-{}.png", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let file = std::fs::File::create(&path).map_err(|e| format!("Could not save the screenshot: {e}"))?;
        image::codecs::png::PngEncoder::new_with_quality(std::io::BufWriter::new(file), image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Adaptive)
            .write_image(&rgb, w, h, image::ExtendedColorType::Rgb8)
            .map_err(|e| format!("Could not save the screenshot: {e}"))?;
        let mut at = POINT { x: 0, y: 0 };
        let front = unsafe {
            GetCursorPos(&mut at);
            GetForegroundWindow()
        };
        let mut title = [0u16; 200];
        let n = unsafe { GetWindowTextW(front, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
        let front = format!("{} ({})", String::from_utf16_lossy(&title[..n]), name(front).unwrap_or_default());
        Ok(format!("{}\nScreen {w}x{h}; x and y are pixels in this image. Pointer at ({}, {}). In front: {front}", path.display(), at.x * w as i32 / sw, at.y * h as i32 / sh))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screenshot_keeps_its_shape_and_never_grows() {
        assert_eq!(fit(1920, 1080), (1568, 882));
        assert_eq!(fit(1280, 720), (1280, 720), "a small screen is sent as it is");
        assert_eq!(fit(1440, 2560), (882, 1568), "a tall screen is fitted by its height");
        assert_eq!(within(2560, 1440, 1280), (1280, 720), "a smaller frame keeps the shape too");
    }

    #[test]
    fn key_names_become_codes_in_the_order_written() {
        assert_eq!(keys("ctrl+shift+s"), Ok(vec![0x11, 0x10, 0x53]));
        assert_eq!(keys("Enter"), Ok(vec![0x0D]));
        assert_eq!((keys("f5"), keys("alt + F12"), keys("win+r")), (Ok(vec![0x74]), Ok(vec![0x12, 0x7B]), Ok(vec![0x5B, 0x52])));
        assert!(keys("ctrl+").is_err() && keys("f25").is_err() && keys("hello").is_err() && keys("").is_err());
        assert!(keys("a+b+c+d+e+f").is_err(), "no more keys than a hand can hold");
    }

    #[test]
    fn every_action_has_a_tool_and_the_user_is_told_how_to_stop() {
        let list = tools();
        let names: Vec<String> = list.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ACTIONS.map(|a| format!("{PREFIX}{a}")));
        assert!(list[0]["description"].as_str().unwrap().contains("Esc twice"));
    }
}
