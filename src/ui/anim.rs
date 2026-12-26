use super::bar::{PIN, PINNED};
use super::{DIM, FAINT, Font, MOTE, OFF_EDGE, ON, ON_MARK, Rect, TEXT, Ui, veil, blend};
use glam::Vec2;

pub const EASE: [f32; 4] = [0.2, 0.8, 0.2, 1.0];
pub const FAST: f32 = 0.12;
pub const BASE: f32 = 0.2;
pub const SLOW: f32 = 0.32;
const CHECK: &str = "\u{E73E}";
const MOTES: usize = 60;
const MOTE_LIFE: f32 = 1.0;

// the crystal-design animated number: 600 ms, ease-out cubic
const COUNT: f32 = 0.6;

fn count_ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

const RAPID: f32 = 0.25;
const TICK: f64 = 90.0;

pub(super) struct Count {
    from: f64,
    to: f64,
    t: f32,
    secs: f32,
    whole: bool,
    changed: f32,
    pub(super) used: bool,
}

impl Count {
    fn new(at: f64) -> Self {
        Count { from: at, to: at, t: 1.0, secs: COUNT, whole: at.fract() == 0.0, changed: f32::NEG_INFINITY, used: true }
    }

    fn at(&self) -> f64 {
        if self.t >= 1.0 { self.to } else { self.from + (self.to - self.from) * count_ease(self.t) as f64 }
    }

    fn aim(&mut self, to: f64, now: f32) {
        let secs = if now - self.changed < RAPID { self.secs * (1.0 - self.t) } else { COUNT };
        let whole = to.fract() == 0.0 && self.to.fract() == 0.0;
        *self = Count { from: self.at(), to, t: if secs > 0.0 { 0.0 } else { 1.0 }, secs, whole, changed: now, used: true };
    }
}

const SHIMMER: f64 = 2.0;
const BREATH: f64 = 3.4;
const SHIMMER_CUTS: usize = 24;
const SWAP: f32 = 0.15;
const SWAP_GAP: f32 = 0.05;
const SWAP_FAR: f32 = 8.0;
const EASE_BOTH: [f32; 4] = [0.42, 0.0, 0.58, 1.0];

#[derive(Clone, Copy)]
pub(super) enum Beat {
    Orb(Rect, f32),
    Dot(Vec2, f32, [f32; 4], f32),
}

pub(super) struct Pulse {
    pub at: std::ops::Range<usize>,
    alpha: f32,
    beat: Beat,
}

impl Pulse {
    pub fn bits(&self) -> [u32; 9] {
        match self.beat {
            Beat::Orb(r, size) => [0.0, self.alpha, r.x, r.y, r.w, r.h, size, 0.0, 0.0],
            Beat::Dot(p, size, [r, g, b, a], filled) => [1.0 + filled, self.alpha, p.x, p.y, size, r, g, b, a],
        }.map(f32::to_bits)
    }
}

pub(super) struct Swap {
    state: String,
    text: String,
    old: String,
    since: f32,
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

    /// Eases to `to` when `eased` or already on its way there, else goes there at once.
    pub fn follow(&mut self, to: f32, eased: bool, dt: f32) -> f32 {
        if !eased && to != self.to {
            *self = Glide::new(to);
        }
        self.toward(to, dt)
    }
}

const HOLD: f32 = 0.1;

/// The left and right edge of a navbar's pill, as tab positions: the leading edge goes first and the other lets go of its tab a moment later.
#[derive(Clone, Copy, Default)]
pub struct Rubber {
    from: [f32; 2],
    to: f32,
    t: f32,
}

impl Rubber {
    pub fn new(at: f32) -> Self {
        Rubber { from: [at; 2], to: at, t: HOLD + SLOW }
    }

    pub fn toward(&mut self, to: f32, dt: f32) -> [f32; 2] {
        if to != self.to {
            *self = Rubber { from: self.get(), to, t: 0.0 };
        }
        self.t = (self.t + dt).min(HOLD + SLOW);
        self.get()
    }

    fn lead(&self) -> usize {
        (self.to * 2.0 > self.from[0] + self.from[1]) as usize
    }

    pub fn get(&self) -> [f32; 2] {
        if self.t >= HOLD + SLOW {
            return [self.to; 2];
        }
        let ease = |t: f32| bezier(EASE, t.clamp(0.0, 1.0));
        [0, 1].map(|k| {
            let (from, way) = (self.from[k], self.to - self.from[k]);
            if k == self.lead() {
                return from + way * ease(self.t / BASE);
            }
            let early = way * (1.0 - way.abs().max(1.0).sqrt().recip());
            let held = from + early * ease(self.t.min(HOLD) / BASE);
            held + (self.to - held) * ease((self.t - HOLD) / SLOW)
        })
    }

    /// The way the leading edge still has to go, for content that slides along with the pill.
    pub fn left(&self) -> f32 {
        self.to - self.get()[self.lead()]
    }
}

/// How much of tab `i` a pill reaching from `l` to `r` covers.
pub fn covered([l, r]: [f32; 2], i: usize) -> f32 {
    (1.0 - (l - i as f32).max(i as f32 - r).max(0.0)).clamp(0.0, 1.0)
}

/// The pill between tab positions `l` and `r` over the tabs' own `spans`.
pub fn stretched(spans: &[Rect], [l, r]: [f32; 2]) -> Rect {
    let last = spans.len() - 1;
    let edge = |pos: f32, side: f32| {
        let i = (pos as usize).min(last);
        let (a, b) = (spans[i], spans[(i + 1).min(last)]);
        a.x + a.w * side + (b.x + b.w * side - a.x - a.w * side) * (pos - i as f32)
    };
    let x = edge(l, 0.0);
    Rect { x, w: edge(r, 1.0) - x, ..spans[0] }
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

pub(super) fn held(from: &str, now: String, end: &str) -> (String, String) {
    let long = |t: &str| t.chars().count();
    if long(from) == long(end) {
        return (if long(&now) > long(end) { end.to_string() } else { now }, end.to_string());
    }
    let room = [from, end, &now].into_iter().max_by_key(|t| long(t)).unwrap_or_default().to_string();
    (now, room)
}

fn folded(t: &mut (f32, bool), open: bool, step: f32) -> f32 {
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

impl Ui {
    pub fn count(&mut self, key: &str, to: f64) -> f64 {
        self.counter(key, to).at()
    }

    fn counter(&mut self, key: &str, to: f64) -> &Count {
        if !self.counts.contains_key(key) {
            self.counts.insert(key.to_string(), Count::new(to));
        }
        let c = self.counts.get_mut(key).expect("just put in");
        if c.to != to {
            c.aim(to, self.time);
        }
        (c.t, c.used) = (if self.reduced || c.t >= 1.0 { 1.0 } else { (c.t + self.dt / c.secs).min(1.0) }, true);
        c
    }

    pub fn count_n(&mut self, key: &str, to: usize) -> usize {
        self.count(key, to as f64).round() as usize
    }

    pub fn counted<const N: usize>(&mut self, key: &str, to: [f64; N], say: impl Fn([f64; N]) -> String) -> String {
        self.counted_in(key, to, say).0
    }

    pub fn counted_in<const N: usize>(&mut self, key: &str, to: [f64; N], say: impl Fn([f64; N]) -> String) -> (String, String) {
        let (mut shown, mut from, mut moving) = (to, to, false);
        for i in 0..N {
            let c = self.counter(&format!("{key}#{i}"), to[i]);
            if c.t < 1.0 {
                let step = |v: f64| if c.whole { v.round() } else { v };
                (shown[i], from[i], moving) = (step(c.at()), step(c.from), true);
            }
        }
        let text = say(shown);
        if !moving {
            return (text.clone(), text);
        }
        let end = say(to);
        let (text, room) = held(&say(from), text, &end);
        self.settles(&text, &end);
        (text, room)
    }

    pub fn tally(&mut self, key: &str, n: usize, word: &str) -> String {
        self.counted(key, [n as f64], |[n]| super::inspect::plural(n as usize, word))
    }

    pub fn counted_text(&mut self, key: &str, text: &str) -> String {
        let mut parts: Vec<(&str, bool)> = Vec::new();
        let mut from = 0;
        for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
            let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
            let number = c.is_ascii_digit() || c == '.' && digit(text[..i].chars().next_back()) && digit(text[i + 1..].chars().next()) && !text[from..i].contains('.');
            if i > from && (i == text.len() || number != digit(text[from..].chars().next())) {
                parts.push((&text[from..i], digit(text[from..].chars().next())));
                from = i;
            }
        }
        let shape: String = parts.iter().map(|p| if p.1 { "0" } else { p.0 }).collect();
        let shown: String = parts.iter().enumerate().map(|(i, &(part, number))| match part.parse::<f64>() {
            Ok(n) if number => format!("{:.*}", part.split_once('.').map_or(0, |d| d.1.len()), self.count(&format!("{key}:{shape}:{i}"), n)),
            _ => part.to_string(),
        }).collect();
        self.settles(&shown, text);
        shown
    }

    pub fn settles(&mut self, shown: &str, end: &str) {
        if shown != end {
            self.settling.push((shown.to_string(), end.to_string()));
        }
    }

    pub(super) fn settled(&self, text: &str) -> Option<String> {
        let mut out = None;
        for (shown, end) in &self.settling {
            let now: &str = out.as_deref().unwrap_or(text);
            let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            let at = now.match_indices(shown.as_str()).map(|m| m.0).find(|&i| {
                !(word(now[..i].chars().next_back()) && word(shown.chars().next())) && !(word(now[i + shown.len()..].chars().next()) && word(shown.chars().next_back()))
            });
            if let Some(i) = at {
                out = Some([&now[..i], end, &now[i + shown.len()..]].concat());
            }
        }
        out
    }

    pub fn count_from(&self, key: &str, to: f64) -> f64 {
        self.counts.get(key).filter(|c| c.t < 1.0).map_or(to, |c| c.from)
    }

    pub fn count_until(&mut self, key: &str, at: u64, now: u64) -> u64 {
        if let Some(c) = self.counts.get_mut(key) {
            let near = c.t >= 1.0 && (c.to - at as f64).abs() < TICK;
            if near || c.to < now as f64 {
                *c = Count::new(if near { at } else { now.min(at) } as f64);
            }
        }
        self.count(key, at as f64).round() as u64
    }

    pub fn forget_counts(&mut self) {
        self.counts.clear();
    }

    pub fn counting(&self) -> bool {
        self.counts.values().any(|c| c.t < 1.0)
    }

    /// How open the fold `key` is, easing out over SLOW either way and reversing from where it is.
    pub fn collapse(&mut self, key: &str, open: bool) -> f32 {
        let step = if self.reduced { 1.0 } else { self.dt / SLOW };
        if !self.tweens.contains_key(key) {
            self.tweens.insert(key.to_string(), (open as u8 as f32, true));
        }
        self.tweens.get_mut(key).map_or(0.0, |t| folded(t, open, step))
    }

    pub fn fold(&mut self, key: u64, open: bool) -> f32 {
        let step = if self.reduced { 1.0 } else { self.dt / SLOW };
        folded(self.folds.entry(key).or_insert((open as u8 as f32, true)), open, step)
    }

    pub fn moving(&self, key: &str) -> bool {
        self.tweens.contains_key(key)
    }

    pub(super) fn pulse(&mut self, beat: Beat) {
        let from = self.quads.len();
        self.beat(beat);
        self.swift |= matches!(beat, Beat::Dot(..));
        self.pulses.push(Pulse { at: from..self.quads.len(), alpha: self.alpha, beat });
    }

    fn beat(&mut self, beat: Beat) {
        match beat {
            Beat::Orb(at, size) => self.ribbon(at, size, (self.clock * super::orb::SPEED % super::orb::LOOP) as f32),
            Beat::Dot(mid, size, [r, g, b, a], filled) => {
                let swell = ((self.clock / BREATH).fract() as f32 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                let size = size * (1.0 + swell * 0.18);
                let halo = size * (1.5 + swell * 0.5);
                self.fill(Rect::new(mid.x - halo * 0.5, mid.y - halo * 0.5, halo, halo), halo * 0.5, [r, g, b, 0.16 * (1.0 - swell * 0.5)]);
                let rect = Rect::new((mid.x - size * 0.5).round(), (mid.y - size * 0.5).round(), size.round(), size.round());
                if filled < 0.999 {
                    self.outline(rect, size * 0.5, [r, g, b, a * (1.0 - filled)]);
                }
                if filled > 0.001 {
                    self.fill(rect, size * 0.5, [r, g, b, a * filled]);
                }
            }
        }
    }

    pub fn pulsing(&self) -> Option<bool> {
        (self.swift || !self.pulses.is_empty()).then_some(self.swift)
    }

    pub fn replay(&mut self) -> std::ops::Range<usize> {
        let (pulses, alpha, mut quads) = (std::mem::take(&mut self.pulses), self.alpha, std::mem::take(&mut self.quads));
        for p in &pulses {
            self.alpha = p.alpha;
            self.beat(p.beat);
            self.lighten_quads();
            quads.iter_mut().skip(p.at.start).take(p.at.len()).zip(self.quads.drain(..)).for_each(|(to, q)| *to = q);
        }
        let changed = pulses.first().map_or(0, |p| p.at.start)..pulses.last().map_or(0, |p| p.at.end);
        (self.pulses, self.alpha, self.quads) = (pulses, alpha, quads);
        changed
    }

    pub(super) fn sweep(&self, line: &super::TextItem) -> impl Iterator<Item = (Rect, [u8; 4])> + use<> {
        let (w, clip, [r, g, b, a], left) = (line.sweep, line.clip, line.color, line.pos.x.round());
        let (centre, half) = (w * (3.0 * (self.clock / SHIMMER).fract() as f32 - 1.0), w * 0.4);
        let step = (half * 2.0 / SHIMMER_CUTS as f32).ceil().max(1.0);
        let from = (centre - half).max(0.0).floor();
        (0..).map(move |i| from + i as f32 * step).take_while(move |x| *x < w.min(centre + half)).filter_map(move |x| {
            let lit = 1.0 - ((x + step * 0.5 - centre).abs() / half).min(1.0);
            let cut = Rect::new(left + x, clip.y, step, clip.h).intersect(&clip);
            (cut.w > 0.0).then_some((cut, [r, g, b, (a as f32 * lit) as u8]))
        })
    }

    /// One line of what an agent is doing: a light sweeps over it while `moving`, and when `state`
    /// changes the old line leaves upward as the new one comes from below. Returns whether it was cut.
    pub fn thinking(&mut self, key: &str, state: &str, text: &str, row: Rect, size: f32, moving: bool, clip: Option<Rect>) -> bool {
        let (now, shown) = (self.time, self.fit(text, size, Font::Text, row.w));
        let swap = self.swaps.entry(key.to_string()).or_insert_with(|| Swap { state: state.into(), text: shown.clone(), old: String::new(), since: f32::NEG_INFINITY, used: true });
        if swap.state != state {
            (swap.state, swap.old, swap.since) = (state.into(), std::mem::take(&mut swap.text), now);
        }
        swap.text.clone_from(&shown);
        swap.used = true;
        let age = if self.reduced { SWAP + SWAP_GAP } else { now - swap.since };
        let old = if age < SWAP { swap.old.clone() } else { String::new() };
        let (alpha, far) = (self.alpha, self.px(SWAP_FAR));
        if !old.is_empty() {
            let e = bezier(EASE_BOTH, age / SWAP);
            self.alpha = alpha * (1.0 - e);
            self.text_in(&old, Rect { y: row.y - far * e, ..row }, size, DIM, Font::Text, clip);
        }
        let e = bezier(EASE_BOTH, ((age - SWAP_GAP) / SWAP).clamp(0.0, 1.0));
        let row = Rect { y: row.y + far * (1.0 - e), ..row };
        self.alpha = alpha * e;
        self.text_in(&shown, row, size, if moving { FAINT } else { DIM }, Font::Text, clip);
        self.breathing |= age < SWAP + SWAP_GAP;
        if moving && !self.reduced && !self.contrast && alpha > 0.0 {
            self.swift = true;
            let (from, w) = (self.texts.len(), self.measure(&shown, size, Font::Text));
            self.text_in(&shown, row, size, TEXT, Font::Text, clip);
            self.texts[from..].iter_mut().for_each(|t| t.sweep = w);
        }
        self.alpha = alpha;
        shown != text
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
        let tone = blend(DIM, TEXT, t);
        self.morph(key, (PIN, [0; 4]), (PINNED, TEXT), pinned, at, size);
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

    /// A box whose white fill grows out from the middle and whose tick wipes in after it.
    pub fn checkbox(&mut self, key: &str, rect: Rect, on: bool, round: bool) {
        let t = self.transition(key, on, SLOW) * SLOW;
        let fill = bezier(EASE, (t / BASE).min(1.0));
        let tick = bezier(EASE, ((t - FAST) / BASE).clamp(0.0, 1.0));
        let squeeze = self.squeeze(key, rect);
        let r = grow(rect, squeeze);
        let radius = if round { r.w } else { self.px(6.0) * squeeze };
        let edge = if on || self.hovered(rect) { ON } else { OFF_EDGE };
        self.quads.push(super::Quad { rect: [r.x, r.y, r.w, r.h], color: [0.0; 4], border: edge, params: [radius, self.px(1.5), 0.0, self.alpha], extra: [0.0; 4] });
        if fill > 0.001 {
            let f = grow(r, fill);
            self.fill(f, if round { f.w } else { radius * fill }, ON);
        }
        if tick > 0.0 {
            let size = r.h * 0.7;
            let w = self.measure(CHECK, size, Font::Icon);
            let x = (r.x + (r.w - w) * 0.5).round();
            self.text_in(CHECK, Rect { x, ..r }, size, ON_MARK, Font::Icon, Some(Rect { x, w: w * tick, ..r }));
        }
    }

    /// A pill switch whose knob slides across as the track turns white.
    pub fn switch(&mut self, key: &str, track: Rect, on: bool, off: [f32; 4]) {
        let p = self.transition(key, on, BASE);
        let slide = bezier(EASE, p);
        let mix = |a: f32, b: f32| a + (b - a) * bezier(EASE, p);
        let color = std::array::from_fn(|i| mix(off[i], ON[i]));
        self.fill(track, track.h, color);
        let pressed = self.input.down && self.hovered(track);
        let knob = track.h - self.px(4.0);
        let wide = knob + self.px(4.0) * self.transition(&format!("{key}:press"), pressed, FAST);
        let travel = track.w - wide - self.px(4.0);
        let k = Rect::new(track.x + self.px(2.0) + travel * slide, track.y + self.px(2.0), wide, knob);
        if self.lit() {
            let g = mix(0.08, 1.0);
            self.fill(k, knob, [g, g, g, 1.0]);
            self.raw();
        } else {
            let g = mix(1.0, 0.01);
            self.fill(k, knob, [g, g, g, mix(0.6, 1.0)]);
        }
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
            self.fill(Rect::new(pos.x - m.size, pos.y - m.size, d, d), d, veil(MOTE, a * 0.9));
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
    fn a_replay_moves_the_pulses_just_as_a_new_frame_would() {
        let draw = |light: f32, clock: f64| {
            let mut ui = Ui::new();
            ui.light = light;
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.clock = clock;
            let spot = Rect::new(20.0, 20.0, 40.0, 40.0);
            ui.fill(spot, 4.0, [0.2, 0.3, 0.4, 0.5]);
            ui.orb(spot, 24.0);
            ui.fill(spot, 4.0, [0.5, 0.3, 0.4, 0.5]);
            ui.alpha = 0.5;
            ui.pulse(Beat::Dot(Vec2::new(200.0, 50.0), 9.0, [0.1, 0.5, 0.9, 1.0], 0.4));
            ui.alpha = 1.0;
            ui.thinking("a", "work", "Working on it", Rect::new(10.0, 100.0, 300.0, 20.0), 13.0, true, None);
            ui.fill(spot, 4.0, [0.9, 0.3, 0.4, 0.5]);
            ui.lighten();
            ui
        };
        for light in [0.0, 1.0] {
            let (mut old, new) = (draw(light, 1.0), draw(light, 3.2));
            let quads = |ui: &Ui| bytemuck::cast_slice::<_, u8>(&ui.quads).to_vec();
            let swept = |ui: &Ui| ui.texts.iter().filter(|t| t.sweep > 0.0).flat_map(|t| ui.sweep(t)).map(|(r, c)| (r.x, r.w, c)).collect::<Vec<_>>();
            assert_eq!(old.signature(), new.signature(), "the clock alone does not make a new look");
            assert!(quads(&old) != quads(&new) && swept(&old) != swept(&new) && !swept(&new).is_empty());
            old.clock = 3.2;
            let changed = old.replay();
            assert!(changed.start == 1 && changed.end == old.quads.len() - 1, "only the pulses are sent again: {changed:?}");
            assert_eq!((quads(&old), swept(&old)), (quads(&new), swept(&new)));
            assert_eq!(old.pulsing(), Some(true));
        }
    }

    #[test]
    fn a_glide_settles_without_overshoot_and_restarts_from_where_it_is() {
        let mut g = Glide::new(0.0);
        let path: Vec<f32> = (0..40).map(|_| g.toward(2.0, 0.016)).collect();
        assert!(path.windows(2).all(|w| w[0] <= w[1] && w[1] <= 2.0) && g.get() == 2.0);
        g.toward(0.0, 0.1);
        let mid = g.get();
        g.toward(3.0, 0.0);
        assert_eq!(g.get(), mid, "a new target starts from where the pill is");
    }

    #[test]
    fn a_followed_glide_eases_for_the_pointer_and_jumps_for_keys() {
        let mut g = Glide::new(0.0);
        let first = g.follow(30.0, true, 0.016);
        assert!(first > 0.0 && first < 30.0);
        assert!(g.follow(30.0, false, 0.016) < 30.0, "a pointer that rests does not cut the glide short");
        assert_eq!(g.follow(60.0, false, 0.016), 60.0);
    }

    #[test]
    fn a_rubber_pill_reaches_ahead_then_lets_go_without_overshoot() {
        let mut p = Rubber::new(0.0);
        let path: Vec<[f32; 2]> = (0..40).map(|_| p.toward(1.0, 0.016)).collect();
        assert!(path[4][0] == 0.0 && path[4][1] > 0.7, "the left edge holds while the right one goes: {:?}", path[4]);
        assert!(path.windows(2).all(|w| w[0][0] <= w[1][0] && w[0][1] <= w[1][1]) && path.iter().all(|e| e[0] <= e[1] && e[1] <= 1.0));
        assert!(p.get() == [1.0; 2] && p.left() == 0.0);
        p.toward(0.0, 0.0);
        assert_eq!(p.left(), -1.0, "content starts the whole way off in the frame the tab changes");
        let back = p.toward(0.0, 0.05);
        assert!(back[0] < 0.6 && back[1] == 1.0, "going left the left edge leads: {back:?}");
        assert_eq!(p.toward(0.0, 1.0), [0.0; 2], "reduced motion goes there at once");
    }

    #[test]
    fn a_stretched_pill_covers_both_tabs_and_lights_their_names() {
        let spans = [Rect::new(0.0, 0.0, 40.0, 20.0), Rect::new(42.0, 0.0, 60.0, 20.0), Rect::new(104.0, 0.0, 30.0, 20.0)];
        let at = |e| { let r = stretched(&spans, e); (r.x, r.w) };
        assert_eq!((at([0.0, 1.0]), at([2.0, 2.0])), ((0.0, 102.0), (104.0, 30.0)));
        assert_eq!([covered([0.0, 1.0], 0), covered([0.0, 1.0], 1), covered([0.0, 1.0], 2), covered([0.5, 0.5], 1)], [1.0, 1.0, 0.0, 0.5]);
    }

    fn frame(ui: &mut Ui, dt: f32) {
        ui.end();
        ui.begin(Vec2::splat(400.0), 1.0, dt);
    }

    #[test]
    fn a_count_starts_still_eases_over_its_time_and_ends_exact() {
        let mut ui = Ui::new();
        frame(&mut ui, 0.05);
        let say = |[n]: [f64; 1]| super::super::inspect::count(n as u64);
        assert_eq!((ui.counted("a", [980.0], say).as_str(), ui.counting()), ("980", false), "the first draw shows the number at once");
        let mut seen = Vec::new();
        while { frame(&mut ui, 0.05); seen.push(ui.counted("a", [1200.0], say)); ui.counting() } {
            assert!(seen.len() < 20);
        }
        assert!((12..=13).contains(&seen.len()) && seen.iter().any(|t| t == "1.1k") && seen.last().unwrap() == "1.2k", "{seen:?}");
        frame(&mut ui, 0.05);
        assert_eq!((ui.count("b", 0.3), ui.counted("a", [1200.0], say).as_str(), ui.counting()), (0.3, "1.2k", false), "nothing asks for frames once it is there");
        assert_eq!(ui.counted("c", [980.0], say), "980", "another place starts at its own number");
        frame(&mut ui, 0.05);
        frame(&mut ui, 0.05);
        assert_eq!((ui.counts.len(), ui.count("a", 5.0)), (0, 5.0), "a number no longer drawn is forgotten");
    }

    #[test]
    fn a_count_turns_from_where_it_is_and_jumps_with_reduced_motion() {
        let mut ui = Ui::new();
        let at = |ui: &mut Ui, to: f64| { frame(ui, 0.1); ui.count("a", to) };
        at(&mut ui, 0.0);
        let up = (0..4).map(|_| at(&mut ui, 100.0)).last().unwrap();
        let back = at(&mut ui, 0.0);
        assert!(up > 90.0 && back < up && back > up * 0.5, "{up} {back}");
        ui.reduced = true;
        assert_eq!((at(&mut ui, 40.0), ui.counting()), (40.0, false));
    }

    #[test]
    fn a_number_that_never_rests_stops_counting_after_one_count() {
        let mut ui = Ui::new();
        frame(&mut ui, 0.1);
        ui.count("a", 0.0);
        let moving: Vec<bool> = (1..20).map(|n| { frame(&mut ui, 0.1); ui.count("a", n as f64); ui.counting() }).collect();
        assert!(moving[0] && !moving[8..].contains(&true), "{moving:?}");
        assert_eq!(ui.count("a", 19.0), 19.0);
    }

    #[test]
    fn a_moving_count_reads_out_its_end_and_keeps_the_wider_room() {
        let mut ui = Ui::new();
        for n in [9usize, 9, 12] {
            frame(&mut ui, 0.1);
            let (text, room) = ui.counted_in("a", [n as f64], |[n]| super::super::inspect::plural(n as usize, "file"));
            assert!(n == 9 || (text != "12 files" && room.len() == "12 files".len()), "{text} {room}");
            ui.describe("a", accesskit::Role::Label, format!("Changed, {text}, 109 files"), Rect::default());
        }
        ui.end();
        assert_eq!(ui.access[0].label, "Changed, 12 files, 109 files");
    }

    #[test]
    fn a_count_that_keeps_its_length_keeps_its_width() {
        use super::super::Font;
        let widths = |from: f64, to: f64, say: &dyn Fn(f64) -> String| {
            let mut ui = Ui::new();
            frame(&mut ui, 0.05);
            ui.counted("a", [from], |[n]| say(n));
            let mut seen = Vec::new();
            while { frame(&mut ui, 0.05); let room = ui.counted_in("a", [to], |[n]| say(n)).1; seen.push(ui.measure(&room, 12.0, Font::Text)); ui.counting() } {}
            (ui.measure(&say(from), 12.0, Font::Text), ui.measure(&say(to), 12.0, Font::Text), seen)
        };
        let signed = |n: f64| format!("+{n:.0}");
        let cost = |n: f64| crate::cost::words(n);
        let tokens = |n: f64| super::super::inspect::compact(n.round() as u64);
        for (from, to, say) in [(111.0, 888.0, &signed as &dyn Fn(f64) -> String), (1.11, 8.88, &cost), (8000.0, 9000.0, &tokens)] {
            let (before, after, seen) = widths(from, to, say);
            assert!(before == after && seen.iter().all(|w| *w == after), "{}: {before} {after} {seen:?}", say(to));
        }
        let (before, after, seen) = widths(9.0, 111.0, &signed);
        assert!(before < after && seen.iter().all(|w| *w == after), "{before} {after} {seen:?}");
    }

    #[test]
    fn a_written_figure_counts_only_while_its_units_stay() {
        let mut ui = Ui::new();
        for text in ["3.9 GHz · 61 °C", "3.9 GHz · 61 °C"] {
            frame(&mut ui, 0.1);
            assert_eq!(ui.counted_text("cpu", text), text);
        }
        frame(&mut ui, 0.1);
        let mid = ui.counted_text("cpu", "2.1 GHz · 81 °C");
        assert!(mid.ends_with(" °C") && mid.contains(" GHz · ") && mid != "2.1 GHz · 81 °C", "{mid}");
        frame(&mut ui, 0.1);
        assert_eq!(ui.counted_text("cpu", "800 MHz · 81 °C"), "800 MHz · 81 °C");
    }

    #[test]
    fn a_countdown_counts_when_its_end_moves_and_not_as_it_ticks() {
        let mut ui = Ui::new();
        frame(&mut ui, 0.1);
        assert_eq!(ui.count_until("r", 5000, 1000), 5000);
        frame(&mut ui, 0.1);
        assert_eq!((ui.count_until("r", 5001, 1001), ui.counting()), (5001, false), "a second of jitter is no change");
        frame(&mut ui, 0.1);
        let mid = ui.count_until("r", 23000, 5002);
        assert!(mid > 5002 && mid < 23000 && ui.counting(), "a passed end counts up from now: {mid}");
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
    fn a_thinking_line_swaps_when_its_state_changes_and_shimmers_only_while_moving() {
        let mut ui = Ui::new();
        let mut draw = |time: f32, state: &str, text: &str, moving: bool| {
            ui.begin(glam::Vec2::new(800.0, 600.0), 1.0, 0.016);
            (ui.time, ui.clock) = (time, time as f64);
            ui.thinking("a", state, text, Rect::new(10.0, 10.0, 300.0, 20.0), 13.0, moving, None);
            let n = ui.texts.len() + ui.text_areas(true).2.len();
            ui.end();
            n
        };
        assert_eq!(draw(1.0, "Thinking", "Thinking 1s", false), 1);
        assert_eq!(draw(2.0, "Thinking", "Thinking 2s", false), 1, "the clock alone does not swap the line");
        assert_eq!(draw(3.0, "Writing", "Writing 3s", false), 2, "the old line leaves as the new one comes");
        assert_eq!(draw(3.5, "Writing", "Writing 3s", false), 1);
        assert!(draw(5.0, "Writing", "Writing 5s", true) > 5, "the light is drawn over the line");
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
