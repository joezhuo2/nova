// Ported from thinking-orbs 0.3.2 (https://github.com/Jakubantalik/Libraries.dev, packages/thinking-orbs).
//
// MIT License
//
// Copyright (c) 2026 Jakub Antalik
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

use super::anim::Beat;
use super::{Font, Rect, Ui};

pub const ORB: &str = "\u{E000}";
const BASE: f32 = 32.0;
pub(super) const SPEED: f64 = 2.7776;
pub(super) const LOOP: f64 = std::f64::consts::TAU * 10.0;
const GHOSTS: usize = 15;
const SEGS: usize = 27;
const LANES: usize = 9;
const R_BASE: f32 = 1.1 * 0.9766;
const R_DEPTH: f32 = 1.7 * 0.9766;
const R_MIN: f32 = 0.3;
const TILT: f32 = 0.3;
const RIBBON_TILT: f32 = 0.55;

pub(super) struct Dot {
    x: f32,
    y: f32,
    z: f32,
    r: f32,
    white: f32,
    a: f32,
}

fn frame(t: f32) -> Vec<Dot> {
    let (c, radius, rs) = (BASE / 2.0, BASE / 2.0 * 0.78, (BASE / 300.0).powf(0.6));
    let (st, ct) = TILT.sin_cos();
    let pt = |x: f32, y: f32, z: f32| (c + x, c - (y * ct - z * st), y * st + z * ct);
    let mut dots = Vec::with_capacity(GHOSTS + SEGS * LANES);
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    for i in 0..GHOSTS {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / GHOSTS as f32;
        let (ring, a) = ((1.0 - y * y).sqrt(), i as f32 * golden);
        let (x, y, z) = pt(ring * a.cos() * radius, y * radius, ring * a.sin() * radius);
        dots.push(Dot { x, y, z, r: 0.8 * rs, white: 0.78, a: 0.1 + 0.22 * (z / radius + 1.0) / 2.0 });
    }
    let (s, cos) = RIBBON_TILT.sin_cos();
    let (u, v, n) = ([1.0, 0.0, 0.0], [0.0, cos, s], [0.0, -s, cos]);
    let mid = (LANES - 1) as f32 / 2.0;
    for w in 0..LANES {
        let edge = (w as f32 - mid).abs() / mid.max(1.0);
        for k in 0..SEGS {
            let a = k as f32 / SEGS as f32 * std::f32::consts::TAU;
            let wob = 0.16 * (a * 3.0 - t * 1.7 + w as f32 * 0.22).sin() + 0.07 * (a * 5.0 + t * 1.1).sin();
            let off = (w as f32 - mid) * 0.075 + wob;
            let p: [f32; 3] = std::array::from_fn(|i| u[i] * a.cos() + v[i] * a.sin() + n[i] * off);
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            let (x, y, z) = pt(p[0] / l * radius, p[1] / l * radius, p[2] / l * radius);
            let depth = (z / radius + 1.0) / 2.0;
            let r = (R_BASE + R_DEPTH * depth) * (1.0 - 0.25 * edge) * rs;
            dots.push(Dot { x, y, z, r, white: 0.52 - 0.44 * depth + 0.18 * edge, a: 0.4 + 0.6 * depth });
        }
    }
    dots.retain(|d| d.a >= 0.02);
    dots.sort_by(|a, b| a.z.total_cmp(&b.z));
    dots
}

impl Ui {
    /// The thinking-orbs "composing" ribbon, `size` wide and centred in `at`.
    pub fn orb(&mut self, at: Rect, size: f32) {
        self.orb_at(at, size, true);
    }

    /// The orb where a row's icon goes, at the row's left edge; returns the room it takes.
    pub fn row_orb(&mut self, row: Rect, clip: Option<Rect>) -> f32 {
        let orb = self.px(16.0);
        let at = Rect::new(row.x.round(), (row.y + (row.h - orb) * 0.5).round(), orb.round(), orb.round());
        if clip.is_none_or(|c| at.within(&c)) {
            self.orb(at, orb);
        }
        orb + self.px(6.0)
    }

    /// A line that is still loading: the orb, then `text` cut to the row.
    pub fn loading(&mut self, text: &str, row: Rect, size: f32, tone: [u8; 4], clip: Option<Rect>) {
        let lead = self.row_orb(row, clip);
        let rest = Rect { x: row.x + lead, w: (row.w - lead).max(0.0), ..row };
        let fitted = self.fit(text, size, Font::Text, rest.w);
        self.text_in(&fitted, rest, size, tone, Font::Text, clip);
    }

    /// A loading note that ends at `right` with the orb to its left; returns where the orb starts.
    pub fn loading_before(&mut self, text: &str, right: f32, row: Rect, size: f32, tone: [u8; 4], clip: Option<Rect>) -> f32 {
        let w = self.measure(text, size, Font::Text);
        self.text_in(text, Rect { x: right - w, w, ..row }, size, tone, Font::Text, clip);
        let x = right - w - self.px(22.0);
        self.row_orb(Rect { x, ..row }, clip);
        x
    }

    pub fn orb_at(&mut self, at: Rect, size: f32, moving: bool) {
        if self.reduced || !moving {
            return self.ribbon(at, size, 0.6);
        }
        self.pulse(Beat::Orb(at, size));
    }

    pub(super) fn ribbon(&mut self, at: Rect, size: f32, t: f32) {
        let k = size / BASE;
        let (cx, cy) = (at.x + at.w * 0.5, at.y + at.h * 0.5);
        if self.ribbon.0 != t {
            self.ribbon = (t, frame(t));
        }
        let dots = std::mem::take(&mut self.ribbon.1);
        for d in &dots {
            let r = d.r.max(R_MIN) * k;
            let g = 1.0 - d.white.clamp(0.0, 1.0);
            let x = cx + (d.x - BASE / 2.0) * k;
            let y = cy + (d.y - BASE / 2.0) * k;
            self.fill(Rect::new(x - r, y - r, r * 2.0, r * 2.0), r * 2.0, [g, g, g, d.a]);
        }
        self.ribbon.1 = dots;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ribbon_stays_inside_its_box_and_moves() {
        let (a, b) = (frame(0.0), frame(1.0));
        assert_eq!(a.len(), GHOSTS + SEGS * LANES);
        assert!(a.iter().all(|d| (0.0..=BASE).contains(&d.x) && (0.0..=BASE).contains(&d.y)));
        assert!(a.iter().zip(&b).any(|(p, q)| (p.x - q.x).abs() > 0.1));
    }
}
