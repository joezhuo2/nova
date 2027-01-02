use crate::platform::{self, wide};
use crate::util::lock;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CLEARTYPE_QUALITY, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_NOPREFIX, DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW,
    FillRect, GetDC, GetDeviceCaps, LOGPIXELSX, ReleaseDC, SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SPI_GETWORKAREA, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, SystemParametersInfoW, WDA_EXCLUDEFROMCAPTURE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const WIDE: f32 = 480.0;
const SIZE: f32 = 15.0;
const PAD: f32 = 16.0;
const DOT: f32 = 20.0;
const RISE: f32 = 32.0;
const LINES: i32 = 4;
const FADE: f32 = 0.16;
const FULL: f32 = 245.0;
const BACK: u32 = rgb(28, 28, 30);
const TEXT: u32 = rgb(240, 240, 242);

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | g << 8 | b << 16
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mood {
    Listening,
    Working,
    Asking,
    Done,
    Failed,
}

impl Mood {
    fn color(self) -> u32 {
        match self {
            Mood::Listening => rgb(110, 168, 254),
            Mood::Working => rgb(160, 160, 168),
            Mood::Asking => rgb(245, 184, 76),
            Mood::Done => rgb(98, 200, 130),
            Mood::Failed => rgb(240, 110, 104),
        }
    }

    fn stays(self) -> Option<Duration> {
        match self {
            Mood::Done => Some(Duration::from_secs(4)),
            Mood::Failed => Some(Duration::from_secs(7)),
            _ => None,
        }
    }
}

struct Shown {
    text: String,
    mood: Mood,
    until: Option<Instant>,
    turn: u64,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

pub fn say(text: &str, mood: Mood) {
    let mut shown = lock(&SHOWN);
    let (fresh, turn) = (shown.is_none(), shown.as_ref().map_or(0, |s| s.turn + 1));
    *shown = Some(Shown { text: text.split_whitespace().collect::<Vec<_>>().join(" "), mood, until: mood.stays().map(|d| Instant::now() + d), turn });
    if fresh && !cfg!(test) {
        std::thread::spawn(|| unsafe { float() });
    }
}

pub fn hide() {
    if let Some(s) = &mut *lock(&SHOWN) {
        s.until = Some(Instant::now());
    }
}

pub fn demo(arg: &str) {
    let (mood, text) = arg.split_once(' ').unwrap_or((arg, ""));
    match mood {
        "listening" => say(text, Mood::Listening),
        "working" => say(text, Mood::Working),
        "asking" => say(text, Mood::Asking),
        "done" => say(text, Mood::Done),
        "failed" => say(text, Mood::Failed),
        _ => hide(),
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

unsafe fn float() {
    unsafe {
        let (class, instance) = (wide("NovaPill"), GetModuleHandleW(null()));
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let style = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        let hwnd = CreateWindowExW(style, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), instance, null());
        platform::round_corners(hwnd);
        if !crate::config::DEMO.load(Ordering::Relaxed) {
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
        let still = platform::REDUCED.load(Ordering::Relaxed);
        let (mut drawn, mut alpha, mut last) = (None, 0.0f32, Instant::now());
        loop {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            let (new, leaving) = {
                let mut shown = lock(&SHOWN);
                let leaving = shown.as_ref().is_none_or(|s| s.until.is_some_and(|u| Instant::now() >= u));
                if leaving && (still || alpha <= 0.0) {
                    *shown = None;
                    break;
                }
                (shown.as_ref().filter(|s| drawn != Some(s.turn)).map(|s| (s.turn, s.text.clone(), s.mood)), leaving)
            };
            if let Some((turn, text, mood)) = new {
                draw(hwnd, &text, mood);
                if drawn.replace(turn).is_none() {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
            let step = if still { 1.0 } else { last.elapsed().as_secs_f32() / FADE };
            last = Instant::now();
            let to = (alpha + if leaving { -step } else { step }).clamp(0.0, 1.0);
            let moving = to != alpha;
            if moving {
                alpha = to;
                SetLayeredWindowAttributes(hwnd, 0, (alpha * FULL) as u8, LWA_ALPHA);
            }
            std::thread::sleep(Duration::from_millis(if moving { 16 } else { 50 }));
        }
        DestroyWindow(hwnd);
    }
}

unsafe fn draw(hwnd: HWND, text: &str, mood: Mood) {
    unsafe {
        let dc = GetDC(null_mut());
        let scale = GetDeviceCaps(dc, LOGPIXELSX as i32).max(96) as f32 / 96.0;
        let px = |v: f32| (v * scale).round() as i32;
        let mem = CreateCompatibleDC(dc);
        let face = wide("Segoe UI");
        let font = CreateFontW(-px(SIZE), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, face.as_ptr());
        let before = SelectObject(mem, font);
        let words: Vec<u16> = text.encode_utf16().collect();
        let flags: DRAW_TEXT_FORMAT = DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL | DT_END_ELLIPSIS;
        let mut area: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &raw mut area as _, 0);
        let most = px(WIDE).min(area.right - area.left - px(PAD * 4.0 + DOT));
        let mut size = RECT { left: 0, top: 0, right: most, bottom: 0 };
        let mut one = RECT { left: 0, top: 0, right: most, bottom: 0 };
        let sample: Vec<u16> = "Ag".encode_utf16().collect();
        DrawTextW(mem, sample.as_ptr(), 2, &mut one, DT_CALCRECT);
        DrawTextW(mem, words.as_ptr(), words.len() as i32, &mut size, flags | DT_CALCRECT);
        let (tw, th) = (size.right.min(most), size.bottom.clamp(one.bottom, one.bottom * LINES));
        let (w, h) = (tw + px(PAD * 2.0 + DOT), th + px(PAD * 1.5));
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bitmap);
        let brush = CreateSolidBrush(BACK);
        FillRect(mem, &RECT { left: 0, top: 0, right: w, bottom: h }, brush);
        SetBkMode(mem, TRANSPARENT as i32);
        let top = (h - th) / 2;
        let dot: Vec<u16> = "●".encode_utf16().collect();
        SetTextColor(mem, mood.color());
        DrawTextW(mem, dot.as_ptr(), 1, &mut RECT { left: px(PAD), top, right: px(PAD + DOT), bottom: top + one.bottom }, DT_NOPREFIX);
        SetTextColor(mem, TEXT);
        DrawTextW(mem, words.as_ptr(), words.len() as i32, &mut RECT { left: px(PAD + DOT), top, right: px(PAD + DOT) + tw, bottom: top + th }, flags);
        SetWindowPos(hwnd, HWND_TOPMOST, (area.left + area.right - w) / 2, area.bottom - h - px(RISE), w, h, SWP_NOACTIVATE);
        let own = GetDC(hwnd);
        BitBlt(own, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        ReleaseDC(hwnd, own);
        SelectObject(mem, old);
        SelectObject(mem, before);
        DeleteObject(bitmap);
        DeleteObject(brush);
        DeleteObject(font);
        DeleteDC(mem);
        ReleaseDC(null_mut(), dc);
    }
}
