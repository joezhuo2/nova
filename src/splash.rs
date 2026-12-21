/*
 * The composing orb is ported from thinking-orbs 0.3.2 (https://github.com/Jakubantalik/Libraries.dev, packages/thinking-orbs).
 *
 * MIT License
 *
 * Copyright (c) 2026 Jakub Antalik
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

use std::f32::consts::{PI, TAU};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACK_BRUSH, CreateSolidBrush, DIB_RGB_COLORS, GetDC, GetStockObject, ReleaseDC, SRCCOPY, StretchDIBits};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOW, ShowWindow, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_POPUP,
};

const SIZE: f32 = 64.0;
const SPEED: f32 = 2.34;
const SHOWN: f32 = 80.0;
const GHOSTS: usize = 38;
const LANES: usize = 12;
const SEGS: usize = 44;
const PAPER: [u8; 3] = [240, 238, 230];
const INK: [u8; 3] = [43, 42, 39];

struct Dot {
    x: f32,
    y: f32,
    z: f32,
    r: f32,
    shade: f32,
    alpha: f32,
}

fn composing(t: f32) -> Vec<Dot> {
    let radius = SIZE / 2.0 * 0.78;
    let rs = (SIZE / 300.0).powf(0.6);
    let (st, ct) = 0.3f32.sin_cos();
    let project = |p: [f32; 3]| [SIZE / 2.0 + p[0], SIZE / 2.0 - (p[1] * ct - p[2] * st), p[1] * st + p[2] * ct];
    let mut dots = Vec::with_capacity(GHOSTS + LANES * SEGS);
    let golden = PI * (3.0 - 5f32.sqrt());
    for i in 0..GHOSTS {
        let up = 1.0 - 2.0 * (i as f32 + 0.5) / GHOSTS as f32;
        let (flat, a) = ((1.0 - up * up).sqrt() * radius, i as f32 * golden);
        let [x, y, z] = project([flat * a.cos(), up * radius, flat * a.sin()]);
        let depth = (z / radius + 1.0) / 2.0;
        dots.push(Dot { x, y, z, r: (0.8 * rs).max(0.3), shade: 0.22, alpha: 0.1 + 0.22 * depth });
    }
    let (sa, ca) = 0.55f32.sin_cos();
    let mid = (LANES - 1) as f32 / 2.0;
    for lane in 0..LANES {
        let (offset, edge) = ((lane as f32 - mid) * 0.075, (lane as f32 - mid).abs() / mid);
        for k in 0..SEGS {
            let a = k as f32 / SEGS as f32 * TAU;
            let off = offset + 0.16 * (a * 3.0 - t * 1.7 + lane as f32 * 0.22).sin() + 0.07 * (a * 5.0 + t * 1.1).sin();
            let p = [a.cos(), a.sin() * ca - off * sa, a.sin() * sa + off * ca];
            let scale = radius / (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            let [x, y, z] = project(p.map(|c| c * scale));
            let depth = (z / radius + 1.0) / 2.0;
            let r = ((0.935 + 1.445 * depth) * (1.0 - 0.25 * edge) * rs).max(0.3);
            dots.push(Dot { x, y, z, r, shade: (0.48 + 0.44 * depth - 0.18 * edge).clamp(0.0, 1.0), alpha: 0.4 + 0.6 * depth });
        }
    }
    dots.sort_by(|a, b| a.z.total_cmp(&b.z));
    dots
}

fn paint(dots: &[Dot], n: usize, light: bool) -> Vec<u32> {
    let k = n as f32 / SIZE;
    let mut grey = vec![0f32; n * n];
    for d in dots {
        let (cx, cy, r) = (d.x * k, d.y * k, d.r * k);
        let span = |c: f32| ((c - r - 1.0).max(0.0) as usize)..((c + r + 2.0) as usize).min(n);
        for y in span(cy) {
            for x in span(cx) {
                let dist = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                let px = &mut grey[y * n + x];
                *px += (d.shade - *px) * (r + 0.5 - dist).clamp(0.0, 1.0) * d.alpha;
            }
        }
    }
    let (from, to) = if light { (PAPER, INK) } else { ([0; 3], [255; 3]) };
    let mix = |g: f32| (0..3).fold(0, |c, i| c << 8 | (from[i] as f32 + (to[i] as f32 - from[i] as f32) * g) as u32);
    grey.iter().map(|g| mix(g.clamp(0.0, 1.0))).collect()
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

pub struct Splash {
    done: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Splash {
    pub fn show([x, y, w, h]: [i32; 4], scale: f32, still: bool, light: bool) -> Splash {
        let done = Arc::new(AtomicBool::new(false));
        let stop = done.clone();
        let thread = std::thread::spawn(move || unsafe {
            let class = crate::platform::wide("NovaSplash");
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(), hbrBackground: if light { CreateSolidBrush(u32::from_le_bytes([PAPER[0], PAPER[1], PAPER[2], 0])) } else { GetStockObject(BLACK_BRUSH) as _ }, ..std::mem::zeroed() };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), class.as_ptr(), WS_POPUP, x, y, w, h, null_mut(), null_mut(), instance, null());
            crate::platform::round_corners(hwnd);
            ShowWindow(hwnd, SW_SHOW);
            let n = (SHOWN * scale).max(16.0) as i32;
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let start = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                let t = if still { 0.0 } else { start.elapsed().as_secs_f32() * SPEED };
                let pixels = paint(&composing(t), n as usize, light);
                let dc = GetDC(hwnd);
                StretchDIBits(dc, (w - n) / 2, (h - n) / 2, n, n, 0, 0, n, n, pixels.as_ptr() as _, &info, DIB_RGB_COLORS, SRCCOPY);
                ReleaseDC(hwnd, dc);
                std::thread::sleep(Duration::from_millis(16));
            }
            DestroyWindow(hwnd);
        });
        Splash { done, thread: Some(thread) }
    }
}

impl Drop for Splash {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orb_dots_stay_in_their_box_and_paint_far_to_near() {
        let dots = composing(3.0);
        assert_eq!(dots.len(), GHOSTS + LANES * SEGS);
        assert!(dots.iter().all(|d| d.x > 0.0 && d.x < SIZE && d.y > 0.0 && d.y < SIZE));
        assert!(dots.windows(2).all(|w| w[0].z <= w[1].z));
        let pixels = paint(&dots, 160, false);
        assert_eq!(pixels.len(), 160 * 160);
        assert!(pixels.iter().any(|p| p & 0xff > 0xc0), "near dots are close to white");
        assert_eq!(pixels[0], 0, "the corner stays black");
        let light = paint(&dots, 160, true);
        assert_eq!(light[0], 0xF0EEE6, "and is paper in light");
        assert!(light.iter().any(|p| p & 0xff < 0x50), "near dots are close to ink");
    }
}
