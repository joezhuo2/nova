use super::bar::{PIN, PINNED};
use super::{Font, Rect, Ui, GLOW};
use glam::Vec2;

pub const EASE: [f32; 4] = [0.2, 0.8, 0.2, 1.0];
pub const FAST: f32 = 0.12;
pub const BASE: f32 = 0.2;
pub const SLOW: f32 = 0.32;
const ACCENT: [f32; 4] = [GLOW[0] as f32 / 255.0, GLOW[1] as f32 / 255.0, GLOW[2] as f32 / 255.0, 1.0];
const LINE: [f32; 4] = [1.0, 1.0, 1.0, 0.2];
const MARK: [u8; 4] = [10, 11, 14, 255];
const CHECK: &str = "\u{E73E}";
const MOTES: usize = 60;
const MOTE_LIFE: f32 = 1.0;

// the crystal-design animated number: 600 ms, ease-out cubic
const COUNT: f32 = 0.6;

fn count_ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

pub(super) struct Count {
    from: f64,
    to: f64,
    t: f32,
    pub(super) used: bool,
}

pub struct Mote {
    pos: Vec2,
    vel: Vec2,
    age: f32,
    size: f32,
    phase: f32,
}

/// A pill edge easing to a new place, starting again from where it is when the place changes.
#[derive(Clone, Copy, Default)]
pub struct Glide {
    from: f32,
    to: f32,
    t: f32,
}

impl Glide {
    pub fn new(at: f32) -> Self {
        Glide { from: at, to: at, t: 1.0 }
    }

    pub fn toward(&mut self, to: f32, dt: f32) -> f32 {
        if to != self.to {
            *self = Glide { from: self.get(), to, t: 0.0 };
        }
        self.t = (self.t + dt / BASE).min(1.0);
        self.get()
    }

    pub fn get(&self) -> f32 {
        self.from + (self.to - self.from) * bezier(EASE, self.t)
    }

    /// The way still to go, for content that slides along with the pill.
    pub fn left(&self) -> f32 {
        self.to - self.get()
    }
}

/// CSS cubic-bezier(x1, y1, x2, y2) at progress `t`.
pub fn bezier([x1, y1, x2, y2]: [f32; 4], t: f32) -> f32 {
    let curve = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    let mut s = t;
    for _ in 0..8 {
        let slope = 3.0 * x1 * (1.0 - s).powi(2) + 6.0 * (x2 - x1) * s * (1.0 - s) + 3.0 * (1.0 - x2) * s * s;
        if slope.abs() < 1e-5 {
            break;
        }
        s = (s - (curve(x1, x2, s) - t) / slope).clamp(0.0, 1.0);
    }
    curve(y1, y2, s)
}

impl Ui {
    pub fn count(&mut self, key: &str, to: f64) -> f64 {
        let step = if self.reduced { 1.0 } else { self.dt / COUNT };
        if !self.counts.contains_key(key) {
            self.counts.insert(key.to_string(), Count { from: to, to, t: 1.0, used: true });
        }
        let Some(c) = self.counts.get_mut(key) else { return to };
        let at = c.from + (c.to - c.from) * count_ease(c.t) as f64;
        if c.to != to {
            *c = Count { from: at, to, t: 0.0, used: true };
        }
        (c.t, c.used) = ((c.t + step).min(1.0), true);
        if c.t >= 1.0 { c.to } else { c.from + (c.to - c.from) * count_ease(c.t) as f64 }
    }

    pub fn counting(&self) -> bool {
        self.counts.values().any(|c| c.t < 1.0)
    }

    /// How open the fold `key` is, easing out over SLOW either way and reversing from where it is.
    pub fn collapse(&mut self, key: &str, open: bool) -> f32 {
        let step = if self.reduced { 1.0 } else { self.dt / SLOW };
        let t = self.tweens.entry(key.to_string()).or_insert((open as u8 as f32, true));
        t.1 = true;
        let left = if open { 1.0 - t.0 } else { t.0 };
        if left > 0.0 {
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..20 {
                let mid = (lo + hi) * 0.5;
                if bezier(EASE, mid) < 1.0 - left { lo = mid } else { hi = mid }
            }
            let gone = if hi + step >= 1.0 { 1.0 } else { bezier(EASE, hi + step) };
            t.0 = if open { gone } else { 1.0 - gone };
        }
        t.0
    }

    /// Progress of `key` toward `on`, moving at 1/`secs` per second and reversing from where it is.
    pub fn transition(&mut self, key: &str, on: bool, secs: f32) -> f32 {
        let step = if self.reduced { 1.0 } else { self.dt / secs.max(1e-3) };
        if !self.tweens.contains_key(key) {
            self.tweens.insert(key.to_string(), (on as u8 as f32, true));
        }
        let Some(t) = self.tweens.get_mut(key) else { return 0.0 };
        t.0 = (t.0 + if on { step } else { -step }).clamp(0.0, 1.0);
        t.1 = true;
        t.0
    }

    /// `old` wipes away left to right as `new` draws in behind it, as in the crystal-design draw effect.
    pub fn morph(&mut self, key: &str, old: (&str, [u8; 4]), new: (&str, [u8; 4]), show_new: bool, at: Rect, size: f32) {
        let e = bezier(EASE, self.transition(key, show_new, SLOW));
        let w = self.measure(old.0, size, Font::Icon).max(self.measure(new.0, size, Font::Icon));
        let x = (at.x + (at.w - w) * 0.5).round();
        let split = x + w * e;
        if e < 1.0 {
            let w0 = self.measure(old.0, size, Font::Icon);
            self.text_in(old.0, Rect { x: x + (w - w0) * 0.5, ..at }, size, old.1, Font::Icon, Some(Rect { x: split, w: at.x + at.w - split, ..at }));
        }
        if e > 0.0 {
            let w1 = self.measure(new.0, size, Font::Icon);
            self.text_in(new.0, Rect { x: x + (w - w1) * 0.5, ..at }, size, new.1, Font::Icon, Some(Rect { w: split - at.x, ..at }));
        }
    }

    pub fn pin(&mut self, key: &str, pinned: bool, at: Rect, size: f32) {
        let t = self.transition(&format!("{key}:tone"), pinned, FAST);
        let tone = std::array::from_fn(|i| (super::DIM[i] as f32 + (super::YOU[i] as f32 - super::DIM[i] as f32) * t).round() as u8);
        self.morph(key, (PIN, [0; 4]), (PINNED, super::YOU), pinned, at, size);
        let w = self.measure(PIN, size, Font::Icon);
        self.text_in(PIN, Rect { x: (at.x + (at.w - w) * 0.5).round(), ..at }, size, tone, Font::Icon, None);
    }

    pub fn squeeze(&mut self, key: &str, rect: Rect) -> f32 {
        let pressed = self.input.down && self.hovered(rect);
        1.0 - 0.15 * self.transition(&format!("{key}:press"), pressed, FAST)
    }

    pub fn press_icon(&mut self, key: &str, rect: Rect, icon: &str, size: f32, color: [u8; 4]) {
        let size = size * self.squeeze(key, rect);
        let w = self.measure(icon, size, Font::Icon);
        self.text_in(icon, Rect { x: rect.x + (rect.w - w) * 0.5, ..rect }, size, color, Font::Icon, None);
    }

    /// A box whose frost fill grows out from the middle and whose tick wipes in after it.
    pub fn checkbox(&mut self, key: &str, rect: Rect, on: bool, round: bool) {
        let t = self.transition(key, on, SLOW) * SLOW;
        let fill = bezier(EASE, (t / BASE).min(1.0));
        let tick = bezier(EASE, ((t - FAST) / BASE).clamp(0.0, 1.0));
        let squeeze = self.squeeze(key, rect);
        let r = grow(rect, squeeze);
        let radius = if round { r.w } else { self.px(6.0) * squeeze };
        let edge = if on || self.hovered(rect) { ACCENT } else { LINE };
        self.quads.push(super::Quad { rect: [r.x, r.y, r.w, r.h], color: [0.0; 4], border: edge, params: [radius, self.px(1.5), 0.0, self.alpha], extra: [0.0; 4] });
        if fill > 0.001 {
            let f = grow(r, fill);
            self.fill(f, if round { f.w } else { radius * fill }, ACCENT);
        }
        if tick > 0.0 {
            let size = r.h * 0.7;
            let w = self.measure(CHECK, size, Font::Icon);
            let x = (r.x + (r.w - w) * 0.5).round();
            self.text_in(CHECK, Rect { x, ..r }, size, MARK, Font::Icon, Some(Rect { x, w: w * tick, ..r }));
        }
    }

    /// A pill switch whose knob slides across as the track takes on the frost colour.
    pub fn switch(&mut self, key: &str, track: Rect, on: bool, off: [f32; 4]) {
        let p = self.transition(key, on, BASE);
        let slide = bezier(EASE, p);
        let mix = |a: f32, b: f32| a + (b - a) * bezier(EASE, p);
        let color = std::array::from_fn(|i| mix(off[i], [ACCENT[0], ACCENT[1], ACCENT[2], 0.9][i]));
        self.fill(track, track.h, color);
        let pressed = self.input.down && self.hovered(track);
        let knob = track.h - self.px(4.0);
        let wide = knob + self.px(4.0) * self.transition(&format!("{key}:press"), pressed, FAST);
        let travel = track.w - wide - self.px(4.0);
        let k = Rect::new(track.x + self.px(2.0) + travel * slide, track.y + self.px(2.0), wide, knob);
        self.fill(k, knob, [1.0, 1.0, 1.0, mix(0.6, 1.0)]);
    }

    /// A few white motes shed behind the pointer that drift, twinkle and fade, as in crystal-design stardust.
    pub fn stardust(&mut self) {
        if self.reduced {
            self.motes.clear();
            return;
        }
        let dt = self.dt.min(0.1);
        let spawn = ((dt * MOTES as f32 / MOTE_LIFE).round() as usize).max(1);
        if let Some(c) = self.input.cursor.filter(|&c| self.input.moved && self.motes.len() < MOTES && !self.over_ui(c)) {
            for _ in 0..spawn.min(MOTES - self.motes.len()) {
                let mut r = || {
                    self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (self.seed >> 8) as f32 / (1u32 << 24) as f32
                };
                let (jx, jy, vx, vy, s, ph) = (r() - 0.5, r() - 0.5, r() - 0.5, r() - 0.5, r(), r());
                let px = self.scale;
                self.motes.push(Mote { pos: c + Vec2::new(jx, jy) * 8.0 * px, vel: Vec2::new(vx * 34.0, vy * 34.0 + 12.0) * px, age: 0.0, size: 1.4 * (0.3 + s * 0.9) * px, phase: ph * 6.28 });
            }
        }
        self.motes.retain_mut(|m| {
            m.age += dt / MOTE_LIFE;
            m.pos += m.vel * dt;
            m.age < 1.0
        });
        let hits = std::mem::take(&mut self.hits);
        self.motes.retain(|m| !hits.iter().any(|r| r.contains(m.pos)));
        self.hits = hits;
        for i in 0..self.motes.len() {
            let m = &self.motes[i];
            let a = (1.0 - m.age) * (0.65 + 0.35 * (m.phase + m.age * 18.0).sin());
            let (pos, d) = (m.pos, m.size * 2.0);
            self.fill(Rect::new(pos.x - m.size, pos.y - m.size, d, d), d, [1.0, 1.0, 1.0, a * 0.9]);
        }
    }
}

fn grow(r: Rect, k: f32) -> Rect {
    let (w, h) = (r.w * k, r.h * k);
    Rect::new(r.x + (r.w - w) * 0.5, r.y + (r.h - h) * 0.5, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_matches_its_ends_and_eases_out_without_overshoot() {
        assert!(bezier(EASE, 0.0).abs() < 1e-4 && (bezier(EASE, 1.0) - 1.0).abs() < 1e-4);
        assert!(bezier(EASE, 0.3) > 0.6, "ease-out is well along early");
        assert!((1..10).all(|i| bezier(EASE, i as f32 / 10.0) <= 1.0));
    }

    #[test]
    fn stardust_sheds_a_mote_per_moving_frame_and_lets_it_fade() {
        let mut ui = Ui::new();
        (ui.dt, ui.input.cursor, ui.input.moved) = (0.016, Some(Vec2::new(100.0, 100.0)), true);
        ui.stardust();
        assert_eq!((ui.motes.len(), ui.quads.len()), (1, 1));
        ui.hits.push(Rect::new(0.0, 0.0, 50.0, 50.0));
        ui.input.cursor = Some(Vec2::new(10.0, 10.0));
        ui.stardust();
        assert_eq!(ui.motes.len(), 1, "no stardust over a card");
        ui.input.moved = false;
        (0..80).for_each(|_| ui.stardust());
        assert!(ui.motes.is_empty(), "motes live about a second");
        ui.reduced = true;
        ui.input.moved = true;
        ui.stardust();
        assert!(ui.motes.is_empty(), "no stardust with reduced motion");
        (ui.reduced, ui.dt, ui.input.cursor) = (false, 1.0 / 15.0, Some(Vec2::new(100.0, 100.0)));
        ui.stardust();
        assert_eq!(ui.motes.len(), 4, "at 15 fps a frame sheds what four frames at 60 fps would");
    }

    #[test]
    fn a_glide_settles_without_overshoot_and_restarts_from_where_it_is() {
        let mut g = Glide::new(0.0);
        let path: Vec<f32> = (0..40).map(|_| g.toward(2.0, 0.016)).collect();
        assert!(path.windows(2).all(|w| w[0] <= w[1] && w[1] <= 2.0) && g.get() == 2.0 && g.left() == 0.0);
        g.toward(0.0, 0.1);
        assert!(g.left() < 0.0 && g.left() > -2.0, "content still has part of the way back to go");
        let mid = g.get();
        g.toward(3.0, 0.0);
        assert_eq!(g.get(), mid, "a new target starts from where the pill is");
    }

    #[test]
    fn folds_take_their_time_unless_motion_is_reduced() {
        let mut ui = Ui::new();
        ui.dt = 0.1;
        assert_eq!(ui.collapse("f", false), 0.0);
        let early = ui.collapse("f", true);
        assert!(early > 0.3 && early < 1.0);
        (0..3).for_each(|_| _ = ui.collapse("f", true));
        assert_eq!(ui.collapse("f", true), 1.0);
        ui.reduced = true;
        assert_eq!(ui.collapse("f", false), 0.0);
    }

    #[test]
    fn a_fold_eases_out_both_ways_and_reverses_without_a_jump() {
        let mut ui = Ui::new();
        ui.dt = 0.032;
        ui.collapse("f", true);
        let shut: Vec<f32> = (0..12).map(|_| ui.collapse("f", false)).collect();
        assert!(1.0 - shut[0] > 4.0 * (shut[7] - shut[8]), "shutting starts fast and settles slowly: {shut:?}");
        assert_eq!(shut[11], 0.0);
        let (a, b) = (ui.collapse("f", true), ui.collapse("f", true));
        let back = ui.collapse("f", false);
        assert!(back < b && b - back <= a + 1e-3, "turning back moves no faster than a fold starts: {a} {b} {back}");
    }

    #[test]
    fn transitions_reverse_from_where_they_are() {
        let mut ui = Ui::new();
        ui.dt = 0.1;
        assert_eq!(ui.transition("k", false, 1.0), 0.0);
        (0..3).for_each(|_| _ = ui.transition("k", true, 1.0));
        let back = ui.transition("k", false, 1.0);
        assert!((back - 0.2).abs() < 1e-4);
    }
}
