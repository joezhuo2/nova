use super::icons::{CHEVRON_DOWN, CHEVRON_UP, CLOCK, COMMENT, COPY, EDIT, REPAIR};
use super::bar::{effort_label, model_label, remaining};
use super::markdown;
use super::anim::{bezier, EASE, FAST};
use super::quote;
use super::{Keyed, ACTION_FILL, ADD_BG, ADD_ON, ADDED, AMBER, BUBBLE, DEL_BG, DEL_ON, DIM, FAINT, FLOAT, Font, HAIR, HOVER, KEY, LINE, MINE, NOTE, RED, REMOVED, Rect, Scroll, TEXT, Ui, veil, ROUND, ROUND_CARD, ROUND_TIP, ROW_LIST, S12, S16, S24, S32, S4, S8};
use crate::agents::diff::Hunk;
use crate::agents::{Agent, By, Permission, Status, Step, Touched};
use glam::Vec2;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;

pub const TABS: [&str; 6] = ["Messages", "Tool calls", "Files", "Diff", "Terminal", "Preview"];
pub const TEAM_TAB: usize = TABS.len();
pub const CONTEXT_TAB: usize = TABS.len();

pub fn tabs(a: &Agent, context: bool) -> Vec<&'static str> {
    let team = match (a.runs.is_empty(), a.mail.is_empty()) {
        (true, true) => None,
        (false, true) => Some("Workflow"),
        _ => Some("Team"),
    };
    TABS.iter().copied().chain(context.then_some("Context")).chain(team).collect()
}
const FOLDER_GLYPH: &str = "\u{E8B7}";
const CHEVRON: &str = "\u{E76C}";
const RUN_SHOWN: usize = 3;
pub const READING: f32 = 760.0;
const EMPTY: [&str; 3] = ["No messages yet", "No tool calls yet", "No files changed"];

pub struct Tip<'a> {
    pub id: &'a str,
    pub pos: Vec2,
    pub depth: f32,
    pub fade: f32,
    pub title: &'a str,
    pub mode: &'a str,
    pub status: Status,
    pub selected: bool,
    pub sub: bool,
    pub hover: bool,
    pub folder: &'a Path,
}

fn rank(t: &Tip) -> u8 {
    match (t.selected, t.status) {
        (true, _) => 0,
        (_, Status::NeedsPermission) => 1,
        (_, Status::Error) => 2,
        (_, Status::Waiting) => 3,
        _ if t.sub => 6,
        (_, Status::Working) => 4,
        _ => 5,
    }
}

pub fn status_color(status: Status) -> [u8; 4] {
    match status {
        Status::NeedsPermission | Status::Error | Status::Working => TEXT,
        _ => DIM,
    }
}

const TODOS: usize = 8;
const REWIND: &str = "\u{E7A7}";
const COPIED_SECS: f32 = 1.5;
pub(super) const PEEK_LINES: f32 = 8.0;
const SPARE_LINES: f32 = 3.0;
const PENDING: &str = "\u{EA3A}";

pub fn status_icon(status: Status) -> &'static str {
    match status {
        Status::Working => "\u{E895}",
        Status::Waiting => "\u{E8BD}",
        Status::NeedsPermission => "\u{E72E}",
        Status::Done => "\u{E73E}",
        Status::Error => "\u{E783}",
    }
}

pub fn status_word(status: Status) -> String {
    let word = status.label();
    format!("{}{}", word[..1].to_uppercase(), &word[1..])
}

pub fn short(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    if line.chars().count() <= max {
        return line.into();
    }
    line.chars().take(max - 1).chain(['…']).collect()
}

pub(crate) fn count(n: u64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    let (mut v, mut unit) = (n as f64 / 1e3, 0);
    while v >= 999.95 && unit < 3 {
        (v, unit) = (v / 1e3, unit + 1);
    }
    format!("{v:.1}{}", ["k", "M", "B", "T"][unit])
}

pub(crate) fn compact(n: u64) -> String {
    let (mut v, mut unit) = (n as f64, 0);
    loop {
        let shown = if unit > 0 && v < 9.95 { (v * 10.0).round() / 10.0 } else { v.round() };
        if shown < 1000.0 || unit == 4 {
            return format!("{shown}{}", ["", "K", "M", "B", "T"][unit]);
        }
        (v, unit) = (v / 1e3, unit + 1);
    }
}

pub fn duration(ms: u64) -> String {
    match ms / 1000 {
        s @ 0..=59 => format!("{s}s"),
        s @ 60..=3599 => format!("{}m{:02}s", s / 60, s % 60),
        s @ 3600..=86_399 => format!("{}h{:02}m", s / 3600, s % 3600 / 60),
        s => format!("{}d{:02}h", s / 86_400, s % 86_400 / 3600),
    }
}

pub fn ago(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3599 => format!("{}m", secs / 60),
        3600..=86_399 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

pub fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

// past this many labels each keeps only the dark edge nearest its text: the two soft rings are 16 more drawings of it
const LEAN_LABELS: usize = 48;
const HALO: [(f32, f32); 3] = [(4.5, 16.0), (3.0, 30.0), (1.5, 90.0)];

pub(super) fn halo(ui: &mut Ui, text: &str, at: Vec2, size: f32, alpha: f32, font: Font, lean: bool) {
    for (reach, a) in &HALO[if lean { 2 } else { 0 }..] {
        let (d, shade) = (ui.px(*reach), [super::HALO[0], super::HALO[1], super::HALO[2], (a * alpha) as u8]);
        for k in (0..8).step_by(if lean { 2 } else { 1 }) {
            let turn = k as f32 * std::f32::consts::FRAC_PI_4;
            ui.text(text, at + Vec2::new(turn.cos(), turn.sin()) * d, size, shade, font, None);
        }
    }
}

pub(super) struct Taken(f32, Vec<Vec<Rect>>);

impl Taken {
    pub(super) fn around(ui: &Ui, row: f32) -> Taken {
        let mut taken = Taken(row, vec![Vec::new(); (ui.size.y / row).max(0.0) as usize + 1]);
        taken.add(Rect::new(0.0, 0.0, ui.size.x, ui.px(super::CAPTION)));
        ui.hits.iter().for_each(|h| taken.add(*h));
        taken
    }

    fn rows(&self, r: &Rect) -> std::ops::Range<usize> {
        let row = |y: f32| (y / self.0).clamp(0.0, self.1.len() as f32 - 1.0) as usize;
        row(r.y)..row(r.y + r.h) + 1
    }

    pub(super) fn add(&mut self, r: Rect) {
        let rows = self.rows(&r);
        self.1[rows].iter_mut().for_each(|row| row.push(r));
    }

    pub(super) fn hits(&self, r: &Rect) -> bool {
        self.1[self.rows(r)].iter().flatten().any(|o| o.overlaps(r))
    }
}

pub fn labels(ui: &mut Ui, tips: Vec<Tip>, folders: Vec<(Vec2, String)>) -> Vec<(Rect, String)> {
    let mut order: Vec<(u8, f32, usize)> = tips.iter().enumerate().map(|(i, t)| (rank(t), t.depth, i)).collect();
    order.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    let first = !ui.moving("labels");
    ui.transition("labels", true, 0.0);
    let mut dropped: HashMap<&std::ffi::OsStr, usize> = HashMap::new();
    let lean = tips.len() > LEAN_LABELS;
    let (size, gap) = (ui.px(12.0), ui.px(6.0));
    let orb = (size * 1.4).round();
    let row = (size * LINE).round().max(1.0);
    let mut placed = Taken::around(ui, row);
    let (mut strands, mut key) = (Vec::new(), String::new());
    for t in order.iter().map(|o| &tips[o.2]) {
        let r = ui.px(9.0);
        let ring = Rect::new(t.pos.x - r, t.pos.y - r, r * 2.0, r * 2.0);
        if t.selected && !ui.hits.iter().any(|h| h.overlaps(&ring)) {
            ui.ring(ring, r);
        }
        let (x, y, h) = (t.pos.x + ui.px(10.0), t.pos.y - size * 0.6, row);
        if placed.hits(&Rect::new(x, y, gap, h)) {
            *dropped.entry(t.folder.as_os_str()).or_default() += 1;
            continue;
        }
        let named = crate::privacy::chat(t.id, t.title);
            let title = if named.len() <= 32 && !named.contains('\n') { std::borrow::Cow::Borrowed(&*named) } else { short(&named, 32).into() };
        let (status, working) = (status_icon(t.status), t.status == Status::Working);
        let tone = status_color(t.status);
        let tw = ui.measure(&title, size, Font::Title);
        let tw = if t.mode.is_empty() { tw } else { tw + gap + ui.measure(t.mode, size, Font::Icon) };
        let w = tw + gap + if working { orb } else { ui.measure(status, size, Font::Icon) };
        let rect = Rect::new(x, y, w, h);
        if placed.hits(&rect) {
            *dropped.entry(t.folder.as_os_str()).or_default() += 1;
            continue;
        }
        key.clear();
        key.extend(["label:", t.id]);
        if !first && !ui.moving(&key) {
            ui.transition(&key, false, 0.0);
        }
        let k = (0.3 + 0.7 * t.fade.clamp(0.0, 1.0)) * ui.transition(&key, true, super::anim::BASE);
        let faded = |c: [u8; 4]| [c[0], c[1], c[2], (c[3] as f32 * k) as u8];
        halo(ui, &title, Vec2::new(rect.x, rect.y), size, k, Font::Title, lean);
        ui.text(&title, Vec2::new(rect.x, rect.y), size, faded(if ui.hovered(rect) { TEXT } else { DIM }), Font::Title, None);
        if !t.mode.is_empty() {
            let at = Vec2::new(rect.x + tw - ui.measure(t.mode, size, Font::Icon), rect.y);
            if !lean {
                halo(ui, t.mode, at, size, k, Font::Icon, lean);
            }
            ui.text_in(t.mode, Rect { x: at.x, ..rect }, size, faded(DIM), Font::Icon, None);
        }
        if working {
            let alpha = std::mem::replace(&mut ui.alpha, k);
            ui.orb(Rect::new(rect.x + tw + gap, rect.y + ((rect.h - orb) * 0.5).round(), orb, orb), orb);
            ui.alpha = alpha;
        } else {
            if !lean {
                halo(ui, status, Vec2::new(rect.x + tw + gap, rect.y), size, k, Font::Icon, lean);
            }
            ui.text_in(status, Rect { x: rect.x + tw + gap, ..rect }, size, faded(tone), Font::Icon, None);
        }
        if t.selected || t.hover || ui.hovered(rect) {
            let (word, at) = (t.status.label(), Vec2::new(rect.x + rect.w + gap, rect.y));
            halo(ui, word, at, size, k, Font::Text, lean);
            ui.text(word, at, size, faded(tone), Font::Text, None);
        }
        placed.add(rect);
        strands.push((rect, t.id.to_string()));
    }
    let small = ui.px(10.5);
    let mut hidden: HashMap<String, usize> = HashMap::new();
    for (folder, n) in dropped {
        *hidden.entry(crate::config::folder_shown(std::path::Path::new(folder)).unwrap_or("no folder".into())).or_default() += n;
    }
    for (pos, name) in folders {
        let middle = Rect::new(pos.x - 1.0, pos.y - small * 0.6, 2.0, (small * LINE).round());
        if middle.y > ui.size.y || middle.y + middle.h < 0.0 || placed.hits(&middle) {
            continue;
        }
        let more = hidden.get(&name).map(|n| format!("+{}", ui.count_n(&format!("folder-more:{name}"), *n)));
        let w = ui.measure(&name, small, Font::Tag);
        let chip = more.as_ref().map_or(0.0, |m| gap + ui.measure(m, small, Font::Tag));
        let rect = Rect::new((pos.x - w * 0.5).round(), pos.y - small * 0.6, w + chip, (small * LINE).round());
        if !placed.hits(&rect) {
            halo(ui, &name, Vec2::new(rect.x, rect.y), small, 0.5, Font::Tag, lean);
            ui.text(&name, Vec2::new(rect.x, rect.y), small, FAINT, Font::Tag, None);
            if let Some(m) = more {
                let at = Vec2::new(rect.x + w + gap, rect.y);
                halo(ui, &m, at, small, 0.5, Font::Tag, lean);
                ui.text(&m, at, small, DIM, Font::Tag, None);
            }
        }
    }
    strands
}

fn pressable(ui: &mut Ui, rect: Rect, color: [f32; 4], press: Option<f32>) -> bool {
    let bump = press.map_or(0.0, |t| 1.0 - (2.0 * t - 1.0).powi(2));
    if let Some(t) = press {
        let grow = ui.px(7.0) * t;
        let halo = Rect::new(rect.x - grow, rect.y - grow, rect.w + grow * 2.0, rect.h + grow * 2.0);
        ui.fill(halo, ui.px(7.0) + grow, veil(color, color[3] * (1.0 - t)));
    }
    let shrink = rect.h * 0.06 * bump;
    let body = Rect::new(rect.x + shrink, rect.y + shrink, rect.w - shrink * 2.0, rect.h - shrink * 2.0);
    let alpha = (color[3] * if press.is_some() { 1.7 + bump } else if ui.hovered(rect) { 1.7 } else { 1.0 }).min(1.0);
    ui.fill(body, ui.px(ROUND), veil(color, alpha));
    press.is_none() && ui.clicked(rect)
}

pub fn icon_button(ui: &mut Ui, right: f32, row: Rect, icon: &str, press: Option<f32>) -> (Rect, bool) {
    let (size, w, h) = (ui.px(13.0), ui.px(36.0), ui.px(28.0));
    let rect = Rect::new((right - w).round(), row.y + ((row.h - h) * 0.5).round(), w, h);
    let clicked = pressable(ui, rect, KEY, press);
    let iw = ui.measure(icon, size, Font::Icon);
    ui.text_in(icon, Rect { x: (rect.x + (w - iw) * 0.5).round(), ..rect }, size, TEXT, Font::Icon, None);
    (rect, clicked)
}

pub fn ask_height(ui: &Ui, p: &Permission) -> f32 {
    let mut h = ui.px(S12) * 2.0 + (ui.px(13.0) * LINE).round() + ui.px(S12) + ui.px(ROW_LIST);
    if target(&p.input).is_some() {
        h += ui.px(S8) + ui.px(ROW_LIST);
    }
    if standing(p).is_some() {
        h += ui.px(S8) + (ui.px(12.0) * LINE).round();
    }
    h
}

/// `pressed` is the answer being animated and its progress; no new click is taken until it ends.
/// `keys` are the Allow and Deny hotkeys.
pub fn permission(ui: &mut Ui, p: &Permission, area: Rect, pressed: Option<(bool, f32)>, keys: [&str; 2], always: &mut bool) -> Option<bool> {
    let (size, small, pad, gap) = (ui.px(13.0), ui.px(12.0), ui.px(S12), ui.px(S8));
    ui.fill(area, ui.px(ROUND_TIP), KEY);
    let inner = Rect::new(area.x + pad, area.y + pad, area.w - pad * 2.0, (size * LINE).round());
    let lock = ui.measure(status_icon(Status::NeedsPermission), size, Font::Icon) + gap;
    ui.text_in(status_icon(Status::NeedsPermission), inner, size, AMBER, Font::Icon, None);
    let mut parts = vec![(p.site().unwrap_or(&p.tool).to_string(), AMBER)];
    if !p.description.trim().is_empty() {
        parts.extend([("·".to_string(), DIM), (short(&p.description, 60), TEXT)]);
    }
    let line = Rect { x: inner.x + lock, w: inner.w - lock, ..inner };
    segments(ui, &parts, Vec2::new(line.x, line.y), size, line);
    let mut y = inner.y + inner.h;
    let run = target(&p.input);
    if let Some(run) = &run {
        let well = Rect { y: y + gap, h: ui.px(ROW_LIST), ..inner };
        ui.fill(well, ui.px(ROUND), BUBBLE);
        let text = Rect { x: well.x + gap, w: well.w - gap * 2.0, ..well };
        let shown = middle(run, (text.w / ui.measure("M", small, Font::Mono).max(1.0)) as usize);
        ui.text_in(&shown, text, small, TEXT, Font::Mono, Some(text));
        if shown != *run {
            ui.hint(well, run);
        }
        y = well.y + well.h;
    }
    let rule = standing(p);
    if let Some(what) = &rule {
        let at = Rect { y: y + gap, h: (small * LINE).round(), ..inner };
        let shown = ui.fit(what, small, Font::Text, at.w);
        ui.text_in(&shown, at, small, DIM, Font::Text, Some(at));
    }

    let press = |allow: bool, kept: bool| pressed.filter(|p| p.0 == allow && (!allow || *always == kept)).map(|p| p.1);
    let mut names = vec![("deny", "Deny", keys[1], press(false, false))];
    if rule.is_some() {
        names.push(("always", "Always allow", "", press(true, true)));
    }
    names.push(("allow", "Allow", keys[0], press(true, false)));
    let keyed = |ui: &mut Ui, key: &str| if key.is_empty() { 0.0 } else { ui.measure(key, small, Font::Text).ceil() + gap };
    let mut widths: Vec<[f32; 2]> = names.iter().map(|n| [ui.measure(n.1, size, Font::Text).ceil() + pad * 2.0, keyed(ui, n.2)]).collect();
    let gaps = gap * (names.len() - 1) as f32;
    if widths.iter().map(|w| w[0] + w[1]).sum::<f32>() + gaps > inner.w {
        widths.iter_mut().for_each(|w| w[1] = 0.0);
    }
    let over = widths.iter().map(|w| w[0]).sum::<f32>() + gaps - inner.w;
    if rule.is_some() && over > 0.0 {
        names[1].1 = "Always";
        widths[1][0] = ui.measure("Always", size, Font::Text).ceil() + pad * 2.0;
    }
    let mut right = inner.x + inner.w;
    let mut answer = None;
    for (&(key, label, hotkey, press), [w, extra]) in names.iter().zip(widths).rev() {
        let r = Rect::new((right - w - extra).round(), area.y + area.h - pad - ui.px(ROW_LIST), w + extra, ui.px(ROW_LIST));
        let clicked = pressable(ui, r, if key == "allow" { ACTION_FILL } else { KEY }, press);
        if key == "allow" && press.is_none() && ui.hovered(r) {
            ui.fill(r, ui.px(ROUND), KEY);
        }
        ui.text_in(label, Rect { x: r.x + pad, ..r }, size, TEXT, Font::Text, None);
        if extra > 0.0 {
            ui.text_in(hotkey, Rect { x: r.x + w - pad + gap, ..r }, small, DIM, Font::Text, None);
        }
        let (tip, said) = match key {
            "allow" => (format!("Allow once ({hotkey})"), format!("Allow {} once, {hotkey}", parts[0].0)),
            "deny" => (format!("Deny ({hotkey})"), format!("Deny {}, {hotkey}", parts[0].0)),
            _ => (rule.clone().unwrap_or_default(), rule.clone().unwrap_or_default()),
        };
        ui.hint(r, &tip);
        ui.describe(key, accesskit::Role::Button, said, r);
        if clicked && pressed.is_none() {
            answer = Some(key);
        }
        right = r.x - gap;
    }
    let said = run.as_ref().map_or(join(&parts), |r| format!("{}, {r}", join(&parts)));
    ui.describe("ask", accesskit::Role::Label, said, inner);
    let answer = answer?;
    *always = answer == "always";
    Some(answer != "deny")
}

fn standing(p: &Permission) -> Option<String> {
    let first = p.standing()?.into_iter().next()?;
    let place = match first["destination"].as_str() {
        Some("session") => "for this session",
        Some("localSettings") => "in this folder",
        Some("projectSettings") => "for this project",
        _ => "everywhere",
    };
    let list = |key: &str, name: &dyn Fn(&serde_json::Value) -> String| first[key].as_array().into_iter().flatten().map(name).collect::<Vec<_>>().join(", ");
    let rule = |r: &serde_json::Value| match (r["toolName"].as_str().unwrap_or_default(), r["ruleContent"].as_str()) {
        (crate::agents::SITE_RULE, Some(site)) => site.to_string(),
        (crate::rules::PAGE, Some(site)) => format!("reading {site}"),
        (tool, Some(content)) => format!("{tool}({content})"),
        (tool, None) => tool.to_string(),
    };
    Some(match first["type"].as_str() {
        Some("addRules") => format!("Always allow {} {place}", list("rules", &rule)),
        Some("setMode") if first["mode"] == "acceptEdits" => format!("Allow, and stop asking about edits {place}"),
        Some("addDirectories") => format!("Allow, and open {} {place}", list("directories", &|d| d.as_str().unwrap_or_default().to_string())),
        _ => format!("Allow, and do not ask again {place}"),
    })
}

/// What a permission would run or touch: the command, path, URL or pattern, on one line.
pub fn target(input: &serde_json::Value) -> Option<String> {
    let raw = ["command", "file_path", "notebook_path", "url", "path", "pattern", "query"].iter().find_map(|k| input[*k].as_str())?;
    Some(raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ↵ ")).filter(|t| !t.is_empty())
}

/// `text` cut to `max` characters by dropping its middle, so both ends stay readable.
pub fn middle(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n <= max {
        return text.into();
    }
    let keep = max.saturating_sub(1);
    text.chars().take(keep / 2).chain(['…']).chain(text.chars().skip(n - (keep - keep / 2))).collect()
}

pub fn level(pct: f32, [some, high, full]: [f32; 3], base: [u8; 4]) -> [u8; 4] {
    [(full, RED), (high, AMBER), (some, TEXT)].into_iter().find(|t| pct > t.0).map_or(base, |t| t.1)
}

pub fn context_color(pct: f32, base: [u8; 4]) -> [u8; 4] {
    level(pct, [40.0, 60.0, 80.0], base)
}

pub fn linear([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let [r, g, b] = crate::scene::srgb(u32::from_be_bytes([0, r, g, b])).to_array().map(|c| (c * 255.0).round() as u8);
    [r, g, b, a]
}

type Part = (String, [u8; 4]);

const METER: &str = "\u{F8FF}";
const FILE: &str = "\u{E8A5}";

fn icon(part: &str) -> (&str, &str) {
    part.chars().next().filter(|c| ('\u{E000}'..='\u{F8FF}').contains(c)).map_or(("", part), |c| part.split_at(c.len_utf8()))
}

fn join(parts: &[Part]) -> String {
    parts.iter().map(|p| icon(&p.0).1).collect::<Vec<_>>().join(" ")
}

fn segments(ui: &mut Ui, parts: &[Part], pos: Vec2, size: f32, clip: Rect) {
    spaced(ui, parts, parts, pos, size, clip, 1.0, None);
}

fn spaced(ui: &mut Ui, parts: &[Part], rooms: &[Part], pos: Vec2, size: f32, clip: Rect, gap: f32, eased: Option<&str>) {
    let space = ui.measure("a a", size, Font::Text) - ui.measure("aa", size, Font::Text);
    let mut x = pos.x;
    for (i, ((part, color), (wide, _))) in parts.iter().zip(rooms).enumerate() {
        x += if x > pos.x && !part.starts_with('−') { space * (gap - 1.0) } else { 0.0 };
        let room = clip.x + clip.w - x;
        if room <= 0.0 {
            break;
        }
        let (glyph, part) = icon(part);
        if !glyph.is_empty() && room < ui.measure(CLOCK, size * 0.92, Font::Icon) + space + ui.px(S8) {
            break;
        }
        if glyph == METER {
            x += ui.measure(CLOCK, size * 0.92, Font::Icon) + space;
        } else if !glyph.is_empty() {
            x += ui.text(glyph, Vec2::new(x, pos.y + ui.px(1.0)), size * 0.92, *color, Font::Icon, Some(clip)) + space;
        }
        let shown = ui.fit(part, size, Font::Text, (clip.x + clip.w - x).max(0.0));
        let drawn = ui.text(&shown, Vec2::new(x, pos.y), size, *color, Font::Text, Some(clip));
        let room = if part == icon(wide).1 { drawn } else { ui.measure(icon(wide).1, size, Font::Text).max(drawn) };
        let eased = eased.filter(|_| glyph != CLOCK);
        x += eased.map_or(room, |key| (ui.count(&format!("{key}:{i}/{}", parts.len()), room as f64) as f32).max(drawn)) + space;
        if shown != part {
            break;
        }
    }
}

fn spaced_width(ui: &mut Ui, parts: &[Part], size: f32, gap: f32) -> f32 {
    let space = ui.measure("a a", size, Font::Text) - ui.measure("aa", size, Font::Text);
    let wide = parts.iter().skip(1).filter(|p| !p.0.starts_with('−')).count() as f32;
    let icons = parts.iter().filter(|p| !icon(&p.0).0.is_empty()).count() as f32;
    ui.measure(&join(parts), size, Font::Text) + wide * space * (gap - 1.0) + icons * (ui.measure(CLOCK, size * 0.92, Font::Icon) + space)
}

const STAT_GAP: f32 = 3.0;

pub const SHARED: &str = "\u{F003}";

fn shared_mark(ui: &mut Ui, at: Rect, clip: Rect) {
    ui.text_in(SHARED, at, ui.px(12.0), DIM, Font::Icon, Some(clip));
}

const TOOL_ROWS: usize = 12;

fn stat_nums(a: &Agent, t: &Touched) -> [f64; 6] {
    let (added, removed) = t.files.values().fold((0, 0), |(x, y), f| (x + f.added, y + f.removed));
    [a.context_pct() as f64, a.tokens as f64, a.steps_total as f64, added as f64, removed as f64, t.files.len() as f64]
}

fn stat_parts(a: &Agent, [pct, tokens, steps, added, removed, files]: [f64; 6], full: bool, calls: bool, now: u64, ci: Option<crate::agents::git::Ci>) -> Vec<Part> {
    let mut parts = vec![(format!("{METER}{pct:.0}%"), context_color(pct as f32, DIM)), (compact(tokens.round() as u64), DIM)];
    if let Some(m) = a.messages.back() {
        parts.push((format!("{CLOCK}{} ago", ago(now.saturating_sub(m.at))), DIM));
    }
    if calls {
        parts.push((format!("{REPAIR}{steps:.0}"), DIM));
    }
    parts.extend(ci.map(|c| ci_label(c, a.pending_permission.is_some())));
    if full {
        parts.extend(Some(model_label(&a.model)).filter(|m| !m.is_empty()).map(|m| (m, DIM)));
        parts.extend(a.effort.iter().map(|e| (effort_label(e), DIM)));
    }
    parts.extend([(format!("+{added:.0}"), DIM), (format!("−{removed:.0}"), DIM), (format!("{FILE}{files:.0}"), DIM)]);
    parts
}

fn time_table(a: &Agent, now: u64, left: Option<(u64, u64)>) -> String {
    let turn = a.messages.iter().rev().find(|m| m.user && m.at > 0).filter(|_| a.busy()).map_or(0, |m| now.saturating_sub(m.at));
    let spent = a.duration_ms + turn * 1000;
    let mut rows: Vec<String> = left.into_iter().flat_map(|(secs, at)| [format!("Time left\t~{}", remaining(secs)), format!("Updated\t{} ago", ago(now.saturating_sub(at)))]).collect();
    rows.extend((spent >= 1000).then(|| format!("Time spent\t{}", duration(spent))));
    rows.join("\n")
}

fn tool_table(a: &Agent) -> String {
    let mut each: Vec<(&String, u32)> = a.tools.iter().filter(|t| *t.1 > 0).map(|(k, n)| (k, *n)).collect();
    each.sort_by_key(|t| std::cmp::Reverse(t.1));
    let name = |t: &str| t.strip_prefix("mcp__").and_then(|t| t.split_once("__")).map_or(t.to_string(), |(server, tool)| format!("{tool} ({server})"));
    let mut rows: Vec<String> = each.iter().take(TOOL_ROWS).map(|(t, n)| format!("{}\t{n}", name(t))).collect();
    let rest: u32 = each.iter().skip(TOOL_ROWS).map(|t| t.1).sum();
    rows.extend((rest > 0).then(|| format!("Other tools\t{rest}")));
    rows.join("\n")
}

pub fn ci_label(ci: crate::agents::git::Ci, asking: bool) -> Part {
    use crate::agents::git::Ci;
    let (text, tone) = match ci {
        Ci::Passing => ("passing CI", DIM),
        Ci::Failing => ("failing CI", TEXT),
        Ci::Pending => ("CI running", DIM),
    };
    (text.into(), if asking { DIM } else { tone })
}

const COST_TIP: &str = "An estimate at API prices for this chat and its subagents, not what a subscription is charged";

pub fn stats(ui: &mut Ui, a: &Agent, t: &Touched, row: Rect, now: u64, ci: Option<crate::agents::git::Ci>, open: [bool; 2], left: Option<(u64, u64)>, cost: Option<f64>) -> (f32, [Rect; 2]) {
    let size = ui.px(12.0);
    let trouble = match (&a.retry, a.limited_until) {
        (_, Some(u64::MAX)) => Some(("Reached the spend cap".to_string(), RED)),
        (_, Some(until)) if until > now => Some((format!("Rate limited, resets in {}", remaining(ui.count_until(&format!("limited:{}", a.id), until, now).saturating_sub(now))), RED)),
        (Some((attempt, max, at, error)), _) if a.busy() && *at > now => {
            let why = if error == "overloaded" { "Overloaded" } else { "API error" };
            Some((format!("{why}, retry {attempt} of {max} in {}s", at.saturating_sub(now)), AMBER))
        }
        _ => None,
    };
    let goal = stat_nums(a, t);
    let (mut nums, mut from) = (goal, goal);
    for i in 0..goal.len() {
        let key = format!("stat:{}:{i}", a.id);
        nums[i] = ui.count(&key, goal[i]);
        from[i] = ui.count_from(&key, goal[i]);
    }
    let put = |nums: [f64; 6], full: bool, calls: bool| {
        let mut parts = stat_parts(a, nums, full, calls, now, ci);
        parts.splice(0..0, trouble.clone());
        parts.splice(0..0, crate::remote::name(&a.folder).map(|n| (format!("on {}", crate::privacy::server(&n)), TEXT)));
        parts
    };
    let (mut full, mut calls) = (true, true);
    for narrower in [(false, true), (false, false)] {
        if spaced_width(ui, &put(goal, full, calls), size, STAT_GAP) > row.w {
            (full, calls) = narrower;
        }
    }
    let times = time_table(a, now, left);
    let end = put(goal, full, calls);
    let (mut parts, mut rooms) = (put(nums, full, calls), put(from, full, calls));
    for ((room, now), end) in rooms.iter_mut().zip(&mut parts).zip(&end) {
        (now.0, room.0) = super::anim::held(&room.0, std::mem::take(&mut now.0), &end.0);
    }
    let at = parts.iter().position(|p| p.0.starts_with(METER)).unwrap_or(0);
    let space = ui.measure("a a", size, Font::Text) - ui.measure("aa", size, Font::Text);
    let x = row.x + if at > 0 { spaced_width(ui, &rooms[..at], size, STAT_GAP) + space * STAT_GAP } else { 0.0 };
    let ring = Rect { x, w: spaced_width(ui, &rooms[at..=at], size, STAT_GAP), ..row }.intersect(&row);
    let lit = ui.transition(&format!("context-ring:{}", a.id), open[0] || ui.hovered(ring), FAST);
    let bright = |[r, g, b, a]: [u8; 4], lit: f32| {
        let [r, g, b, a] = [r, g, b, a].map(f32::from);
        [r + (255.0 - r) * lit * 0.5, g + (255.0 - g) * lit * 0.5, b + (255.0 - b) * lit * 0.5, a + (255.0 - a) * lit].map(|c| c.round() as u8)
    };
    let tone = bright(parts[at].1, lit);
    parts[at].1 = tone;
    let first = parts.len() - 3;
    let left = row.x + spaced_width(ui, &rooms[..first], size, STAT_GAP) + space * STAT_GAP;
    let changes = Rect { x: left, w: spaced_width(ui, &rooms[first..], size, STAT_GAP), ..row }.intersect(&row);
    let lit = ui.transition(&format!("changed-files:{}", a.id), !t.files.is_empty() && (open[1] || ui.hovered(changes)), FAST);
    parts[first..].iter_mut().for_each(|p| p.1 = bright(p.1, lit));
    let wide = ui.measure(CLOCK, size * 0.92, Font::Icon);
    if ring.w > wide {
        ui.arc(Vec2::new(x + wide * 0.5, row.y + row.h * 0.5), wide * 0.5, ui.px(2.0), nums[0] as f32 / 100.0, linear(tone), super::RING_TRACK, None);
    }
    ui.describe("stats", accesskit::Role::Label, join(&end), row);
    let place = |ui: &mut Ui, i: usize| Rect { x: row.x + spaced_width(ui, &rooms[..i], size, STAT_GAP) + space * STAT_GAP, w: spaced_width(ui, &rooms[i..=i], size, STAT_GAP), ..row };
    if let Some(i) = parts.iter().position(|p| p.0.starts_with(REPAIR)).filter(|_| a.steps_total > 0) {
        let (at, table) = (place(ui, i), tool_table(a));
        ui.hint(at, &table);
        ui.describe("tool-counts", accesskit::Role::Label, format!("Tool calls: {}", table.replace('\t', " ").replace('\n', ", ")), at);
    }
    if let Some(cost) = cost {
        let (at, tip) = (place(ui, at + 1), format!("{}. {COST_TIP}", crate::cost::words(cost)));
        ui.hint(at, &tip);
        ui.describe("cost", accesskit::Role::Label, tip, at);
    }
    if let Some(i) = parts.iter().position(|p| p.0.starts_with(CLOCK)).filter(|_| !times.is_empty()) {
        let at = place(ui, i);
        ui.hint(at, &times);
        ui.describe("times", accesskit::Role::Label, times.replace('\t', " ").replace('\n', ", "), at);
    }
    spaced(ui, &parts, &rooms, Vec2::new(row.x, row.y + ((row.h - (size * LINE).round()) * 0.5).round()), size, row, STAT_GAP, Some(&format!("stat-room:{}", a.id)));
    (spaced_width(ui, &end, size, STAT_GAP), [ring, changes])
}

fn state_parts(a: &Agent, tone: [u8; 4], pct: f32, tokens: u64) -> Vec<Part> {
    let mut known = Vec::new();
    if a.context_pct() > 0.0 {
        known.push((format!("{pct:.0}% context"), context_color(pct, tone)));
    }
    if a.tokens > 0 {
        known.push((format!("{} tokens", count(tokens)), tone));
    }
    if a.duration_ms >= 1000 {
        known.push((duration(a.duration_ms), tone));
    }
    let mut parts = vec![(a.status.label().to_string(), tone)];
    for part in known {
        parts.extend([("·".to_string(), tone), part]);
    }
    parts
}

pub fn card(ui: &mut Ui, a: &Agent, t: &Touched, subagents: usize, anchor: Vec2, pressed: Option<(bool, f32)>, keys: [&str; 2], always: &mut bool) -> (Rect, Option<bool>) {
    let (title, size, small, pad, margin) = (ui.px(15.0), ui.px(13.0), ui.px(12.0), ui.px(20.0), ui.px(12.0));
    let folder = crate::config::folder_shown(&a.home).unwrap_or("none".into());
    let effort = a.effort.as_deref().map_or(String::new(), |e| format!(" · {}", effort_label(e)));
    let (tone, pct) = (status_color(a.status), ui.count(&format!("card:{}:ctx", a.id), a.context_pct() as f64) as f32);
    let tokens = ui.count(&format!("card:{}:tokens", a.id), a.tokens as f64).round() as u64;
    let state = state_parts(a, tone, pct, tokens);
    let state_end = join(&state_parts(a, tone, a.context_pct(), a.tokens));
    let mut rows = vec![
        (short(&crate::privacy::agent(a), 60), TEXT),
        (format!("{}{effort} · {folder}", model_label(&a.model)), DIM),
        (join(&state), tone),
    ];
    let (added, removed) = t.files.values().fold((0, 0), |(x, y), f| (x + f.added, y + f.removed));
    let mut work = Vec::new();
    if !t.files.is_empty() {
        let mut roll = |what: &str, n: u32| ui.count_n(&format!("card:{}:{what}", a.id), n as usize);
        let (files, added, removed) = (roll("files", t.files.len() as u32), roll("added", added), roll("removed", removed));
        work.extend([(plural(files, "file"), DIM), (format!("+{added}"), DIM), (format!("−{removed}"), DIM)]);
    }
    if subagents > 0 {
        work.push((format!("{}{}", if work.is_empty() { "" } else { "· " }, ui.tally(&format!("card:{}:subagents", a.id), subagents, "subagent")), DIM));
    }
    let mut split = vec![(2, state)];
    if !work.is_empty() {
        rows.push((join(&work), DIM));
        split.push((rows.len() - 1, work));
    }
    let body = rows.len();
    rows.extend(a.messages.iter().rev().find(|m| !m.thinking && m.by == By::User).map(|m| if m.user { (short(m.text.trim(), 64), TEXT) } else { (short(markdown::plain(&m.text).trim(), 64), DIM) }));

    let first_todo = rows.len();
    let shown = a.todos.len().min(TODOS);
    rows.extend(a.todos[..shown].iter().map(|t| match t.status.as_str() {
        "in_progress" if !t.active.is_empty() => (short(&t.active, 60), TEXT),
        "completed" => (short(&t.text, 60), DIM),
        _ => (short(&t.text, 60), if t.status == "in_progress" { TEXT } else { DIM }),
    }));
    if a.todos.len() > shown {
        rows.push((ui.counted(&format!("card:{}:todos", a.id), [(a.todos.len() - shown) as f64], |[n]| format!("+{n} more")), DIM));
    }
    let (tick, lead, gap) = (ui.px(20.0), ui.px(3.0), ui.px(6.0));
    let size_at = |i: usize| if i == 0 { title } else if i < body { small } else { size };
    let font = |i: usize| if i == 0 { Font::Title } else { Font::Text };
    let height = |i: usize| (size_at(i) * LINE).round() + lead + if i == body { gap } else { 0.0 };
    let widest = rows.iter().enumerate().map(|(i, (t, _))| ui.measure(t, size_at(i), font(i)) + if i >= first_todo { tick } else { 0.0 }).fold(0.0, f32::max).max(ui.measure(&state_end, small, Font::Text));
    let ask = a.pending_permission.as_ref().map_or(0.0, |p| ask_height(ui, p) + ui.px(S8));
    let w = widest.clamp(ui.px(if ask > 0.0 { 320.0 } else { 220.0 }), ui.px(400.0)) + pad * 2.0;
    let h = (0..rows.len()).map(height).sum::<f32>() + pad * 2.0 + ask;
    let rect = Rect::new(anchor.x.min(ui.size.x - w - margin).max(margin), anchor.y.min(ui.size.y - ui.px(58.0) - h - margin).max(ui.px(32.0) + margin), w, h);
    if std::mem::take(&mut ui.cover).iter().any(|r| r.overlaps(&rect)) {
        ui.popup(rect, ui.px(ROUND_CARD), ui.alpha);
        ui.occlude(rect);
    } else {
        ui.panel(rect, ui.px(ROUND_CARD), ui.alpha);
    }
    let inner = Rect::new(rect.x + pad, rect.y, w - pad * 2.0, h);
    let mut top = rect.y + pad;
    for (i, (text, color)) in rows.iter().enumerate() {
        let s = size_at(i);
        let y = top + height(i) - (s * LINE).round() - (lead * 0.5).round();
        top += height(i);
        if let Some((_, parts)) = split.iter().find(|s| s.0 == i) {
            segments(ui, parts, Vec2::new(inner.x, y), s, inner);
        } else if let Some(t) = i.checked_sub(first_todo).and_then(|k| a.todos[..shown].get(k)) {
            let (icon, tone) = match t.status.as_str() {
                "completed" => (status_icon(Status::Done), TEXT),
                "in_progress" => (status_icon(Status::Working), TEXT),
                _ => (PENDING, DIM),
            };
            if t.status == "in_progress" && a.status == Status::Working {
                let w = ui.measure(icon, ui.px(11.0), Font::Icon);
                let s = (w * 1.15).round();
                ui.orb(Rect::new(inner.x - ((s - w) * 0.5).round(), y + ((size * LINE).round() - s) * 0.5, s, s), s);
            } else {
                ui.text(icon, Vec2::new(inner.x, y + ui.px(1.0)), ui.px(11.0), tone, Font::Icon, Some(inner));
            }
            let at = Vec2::new(inner.x + tick, y);
            ui.text(text, at, size, *color, Font::Text, Some(inner));
        } else {
            ui.selectable(text, Vec2::new(inner.x, y), s, *color, font(i), 0.0, Some(inner));
        }
        let spoken = if i == 2 { state_end.clone() } else { text.clone() };
        ui.describe(format!("card:{i}"), accesskit::Role::Label, spoken, Rect::new(inner.x, y, inner.w, (s * LINE).round()));
    }
    let asked = Rect::new(inner.x, rect.y + h - pad - ask + ui.px(S8), inner.w, ask - ui.px(S8));
    (rect, a.pending_permission.as_ref().and_then(|p| permission(ui, p, asked, pressed, keys, always)))
}

type Side<'a> = Option<(char, &'a str, u32)>;

enum Row<'a> {
    Space,
    File(String, &'a str),
    Head(usize, &'a Hunk),
    Fold { file: usize, start: u32, count: u32, open: bool },
    Line(usize, Side<'a>, Side<'a>),
    Note(String),
    Slot,
}

pub enum DiffPick {
    Hunk(usize, bool),
    Line(String, u32, char),
    Reach(u32, char),
    /// The run of unmodified lines that starts at this new-side line.
    Unfold(String, u32),
    Refold(String, u32),
}

#[derive(Default)]
pub struct Slots {
    pub rows: Vec<(Option<(u32, bool)>, f32)>,
    pub range: Option<(u32, u32, bool)>,
    pub out: std::cell::RefCell<Vec<(usize, Rect)>>,
}

pub struct Diffs<'a> {
    pub files: &'a [(&'a str, &'a [Hunk])],
    pub folder: &'a Path,
    /// Per hunk, while a pending edit is reviewed.
    pub accepted: Option<&'a [bool]>,
    pub split: bool,
    pub notes: &'a [Note],
    pub commenting: Option<(&'a str, u32, char)>,
    pub unfolded: &'a HashSet<(String, u32)>,
    /// New-side lines of the files whose folds have been opened.
    pub texts: &'a HashMap<String, Vec<String>>,
    /// Per file entry, whether its folds can open.
    pub foldable: &'a [bool],
    pub whose: &'a dyn Fn(&str) -> Option<String>,
    pub empty: &'a str,
    pub slots: Option<&'a Slots>,
}

/// Rows for `count` unmodified new-side lines from `start`, as a fold or, once opened, as context lines.
fn unmodified<'a>(rows: &mut Vec<Row<'a>>, folds: &mut Vec<f32>, (k, file, split): (usize, usize, bool), start: u32, count: u32, shift: i64, (lines, open, e): (Option<&'a [String]>, bool, f32)) {
    if count == 0 {
        return;
    }
    folds.resize(rows.len(), 1.0);
    rows.push(Row::Fold { file, start, count, open });
    folds.push(1.0);
    let Some(lines) = lines.filter(|_| e > 0.0) else { return };
    for n in start..start + count {
        let Some(text) = lines.get(n as usize - 1) else { break };
        let o = (n as i64 + shift).max(0) as u32;
        rows.push(Row::Line(k, Some((' ', text, if split { o } else { n })), split.then_some((' ', text.as_str(), n))));
        folds.push(e);
    }
}

#[derive(Debug, PartialEq)]
pub struct Note {
    pub path: String,
    pub line: u32,
    pub sign: char,
    pub text: String,
}

pub type Notes = HashMap<String, Vec<Note>>;

fn notes_file() -> Option<std::path::PathBuf> {
    crate::config::own_file("comments.json")
}

pub fn parse_notes(text: &str) -> Notes {
    let Ok(serde_json::Value::Object(all)) = serde_json::from_str(text) else { return Notes::new() };
    let note = |n: &serde_json::Value| Some(Note { path: n["path"].as_str()?.into(), line: n["line"].as_u64()?.try_into().ok()?, sign: n["sign"].as_str()?.chars().next()?, text: n["text"].as_str()?.into() });
    all.iter().map(|(id, list)| (id.clone(), list.as_array().map_or(Vec::new(), |l| l.iter().filter_map(note).collect()))).filter(|n| !n.1.is_empty()).collect()
}

pub fn notes_json(notes: &Notes) -> String {
    let list = |l: &Vec<Note>| l.iter().map(|n| serde_json::json!({"path": n.path, "line": n.line, "sign": n.sign.to_string(), "text": n.text})).collect::<Vec<_>>();
    serde_json::Value::Object(notes.iter().filter(|n| !n.1.is_empty()).map(|(id, l)| (id.clone(), list(l).into())).collect()).to_string()
}

pub fn load_notes() -> Notes {
    notes_file().and_then(|f| crate::config::read_kept(&f, |t| serde_json::from_str::<serde_json::Value>(t).is_ok_and(|v| v.is_object()))).map_or_else(Notes::new, |t| parse_notes(&t))
}

pub fn save_notes(notes: &Notes) {
    if let Some(f) = notes_file() {
        crate::config::save_whole(&f, &notes_json(notes));
    }
}

fn pair<'a>(rows: &mut Vec<Row<'a>>, k: usize, dels: &mut Vec<Side<'a>>, adds: &mut Vec<Side<'a>>, split: bool) {
    if split {
        let n = dels.len().max(adds.len());
        rows.extend((0..n).map(|i| Row::Line(k, dels.get(i).copied().flatten(), adds.get(i).copied().flatten())));
    } else {
        rows.extend(dels.iter().chain(adds.iter()).map(|s| Row::Line(k, *s, None)));
    }
    dels.clear();
    adds.clear();
}

fn wrapped<'a>(k: usize, left: Side<'a>, right: Side<'a>, fits: usize) -> Vec<Row<'a>> {
    let cut = |side: Side<'a>| -> Vec<Side<'a>> {
        let Some((sign, mut rest, no)) = side else { return Vec::new() };
        let mut parts = Vec::new();
        loop {
            let at = rest.char_indices().nth(fits).map_or(rest.len(), |c| c.0);
            parts.push(Some((sign, &rest[..at], if parts.is_empty() { no } else { 0 })));
            rest = &rest[at..];
            if rest.is_empty() {
                return parts;
            }
        }
    };
    let (l, r) = (cut(left), cut(right));
    (0..l.len().max(r.len())).map(|i| Row::Line(k, l.get(i).copied().flatten(), r.get(i).copied().flatten())).collect()
}

thread_local! {
    static NOTEBOOK_DIFFS: std::cell::RefCell<HashMap<u64, Option<Vec<Hunk>>>> = Default::default();
}

fn notebook_hunks(path: &str, hunks: &[Hunk], whole: Option<&[String]>) -> Option<Vec<Hunk>> {
    if !path.ends_with(".ipynb") {
        return None;
    }
    let mut h = super::hasher();
    (path, whole.map(<[String]>::len)).hash(&mut h);
    hunks.iter().for_each(|k| (k.old_start, k.new_start, &k.lines).hash(&mut h));
    NOTEBOOK_DIFFS.with_borrow_mut(|cache| {
        if cache.len() > 16 {
            cache.clear();
        }
        cache.entry(h.finish()).or_insert_with(|| crate::agents::diff::sides(hunks, whole).and_then(|(old, new)| crate::agents::notebook::diff(&old, &new))).clone()
    })
}

pub fn diffs(ui: &mut Ui, d: &Diffs, scroll: &mut Scroll, card: Rect, shift: f32) -> Option<DiffPick> {
    let (folder, accepted, split, notes) = (d.folder, d.accepted, d.split, d.notes);
    let size = ui.px(12.0);
    let lh = (size * LINE).round() + ui.px(2.0);
    let view = Rect { x: card.x, w: card.w, ..ui.well(card) };
    let split = split && view.w >= ui.measure("M", size, Font::Mono) * 100.0;
    if d.files.is_empty() {
        match d.empty.ends_with('…') {
            true => ui.loading(d.empty, Rect::new(view.x + shift, view.y, view.w - shift, (ui.px(13.0) * LINE).round()), ui.px(13.0), DIM, Some(view)),
            false => _ = ui.text(d.empty, Vec2::new(view.x + shift, view.y), ui.px(13.0), DIM, Font::Text, Some(view)),
        }
        return None;
    }
    let whole = |f: usize, path: &str| d.texts.get(path).filter(|t| !t.is_empty() && d.foldable.get(f).copied().unwrap_or(false)).map(Vec::as_slice);
    let cells: Vec<Option<Vec<Hunk>>> = d.files.iter().enumerate().map(|(f, (path, hunks))| (accepted.is_none() && d.slots.is_none()).then(|| notebook_hunks(path, hunks, whole(f, path))).flatten()).collect();
    let files: Vec<(&str, &[Hunk])> = d.files.iter().zip(&cells).map(|(f, c)| (f.0, c.as_deref().unwrap_or(f.1))).collect();
    let mut rows = Vec::new();
    let mut folds = Vec::new();
    let mut owner = Vec::new();
    let mut k = 0;
    for (f, (path, hunks)) in files.iter().enumerate() {
        if f == 0 || files[f - 1].0 != *path {
            if f > 0 && accepted.is_none() {
                rows.push(Row::Space);
            }
            if d.slots.is_none() {
                rows.push(Row::File(Path::new(path).strip_prefix(folder).map_or(path.to_string(), |p| p.display().to_string()), path));
            }
        }
        let text = whole(f, path).filter(|_| cells[f].is_none());
        let open = |ui: &mut Ui, start: u32| {
            let on = text.is_some() && d.unfolded.contains(&(path.to_string(), start));
            (text, on, ui.collapse(&format!("fold:diff:{path}:{start}"), on))
        };
        let mut end = (0u32, 0u32);
        for h in hunks.iter() {
            if accepted.is_some() {
                rows.push(Row::Head(k, h));
            } else {
                let start = end.1 + 1;
                unmodified(&mut rows, &mut folds, (k, f, split), start, h.new_start.saturating_sub(start), h.old_start as i64 - h.new_start as i64, open(ui, start));
            }
            let (mut o, mut n, mut dels, mut adds) = (h.old_start, h.new_start, Vec::new(), Vec::new());
            for l in &h.lines {
                let (sign, text) = l.split_at(l.chars().next().map_or(0, char::len_utf8));
                match sign {
                    "-" => {
                        dels.push(Some(('-', text, o)));
                        o += 1;
                    }
                    "+" => {
                        adds.push(Some(('+', text, n)));
                        n += 1;
                    }
                    _ => {
                        pair(&mut rows, k, &mut dels, &mut adds, split);
                        rows.push(Row::Line(k, Some((' ', text, if split { o } else { n })), split.then_some((' ', text, n))));
                        (o, n) = (o + 1, n + 1);
                    }
                };
            }
            pair(&mut rows, k, &mut dels, &mut adds, split);
            end = (o.saturating_sub(1).max(h.old_start), n.saturating_sub(1).max(h.new_start));
            k += 1;
        }
        if let Some(lines) = text.filter(|_| accepted.is_none()) {
            let start = end.1 + 1;
            unmodified(&mut rows, &mut folds, (k.saturating_sub(1), f, split), start, (lines.len() as u32 + 1).saturating_sub(start), end.0 as i64 - end.1 as i64, open(ui, start));
        }
        owner.resize(rows.len(), f);
    }
    folds.resize(rows.len(), 1.0);
    let (x, number, gap) = (view.x + shift, ui.measure("00000", size, Font::Mono), ui.px(8.0));
    let cw = ui.measure("M", size, Font::Mono).max(1.0);
    let half = if split { ((view.w - gap) * 0.5).floor() } else { view.w };
    let fits = ((half - number - gap * 2.5) / cw).floor().max(1.0) as usize;
    let mut placed = Vec::with_capacity(rows.len());
    let mut whose = Vec::with_capacity(rows.len());
    let mut part = Vec::with_capacity(rows.len());
    let mut beds: Vec<(usize, usize, usize)> = Vec::new();
    let mut spots: HashMap<(u32, bool), Vec<(usize, usize)>> = HashMap::new();
    for (k, (at, h)) in d.slots.iter().flat_map(|s| s.rows.iter().enumerate()) {
        let n = (h / lh).ceil().max(1.0) as usize;
        match at {
            Some(at) => spots.entry(*at).or_default().push((k, n)),
            None => {
                beds.push((k, placed.len(), n));
                placed.extend((0..n).map(|_| Row::Slot));
            }
        }
    }
    whose.resize(placed.len(), 0);
    part.resize(placed.len(), 1.0);
    for ((row, f), e) in rows.into_iter().zip(owner).zip(folds) {
        let below: Vec<(usize, usize)> = match &row {
            Row::Line(_, l, r) if !spots.is_empty() => {
                let sides = [l, r].into_iter().enumerate().filter_map(|(j, s)| s.as_ref().filter(|s| !(split && j == 0 && s.0 == ' ')));
                sides.filter_map(|s| spots.remove(&(s.2, s.0 == '-'))).flatten().collect()
            }
            _ => Vec::new(),
        };
        let lines = match row {
            Row::Line(k, l, r) if d.slots.is_some() || files[f].0.ends_with(".ipynb") => wrapped(k, l, r, fits),
            row => vec![row],
        };
        for row in lines {
            let path = files[f].0;
            let said: Vec<String> = match &row {
                Row::Line(_, l, r) => [l, r].into_iter().flatten().flat_map(|&(sign, _, no)| notes.iter().filter(move |n| n.path == path && n.line == no && n.sign == sign)).map(|n| n.text.clone()).collect(),
                _ => Vec::new(),
            };
            placed.push(row);
            whose.push(f);
            part.push(e);
            for text in said {
                placed.push(Row::Note(text));
                whose.push(f);
                part.push(e);
            }
        }
        for (k, n) in below {
            beds.push((k, placed.len(), n));
            placed.extend((0..n).map(|_| Row::Slot));
            whose.resize(placed.len(), f);
            part.resize(placed.len(), e);
        }
    }
    let rows = placed;
    let (tops, tall) = super::bar::fold_tops(&part, lh);
    let top = ui.scroll_top(scroll, view, tall);
    let solid = ui.alpha;
    let text_x = |j: usize| x + j as f32 * (half + gap) + number + gap * 2.5;
    let side_text = |row: &Row, j: usize| match row {
        Row::Line(_, l, r) => [*l, *r][j].map(|s| s.1.replace('\t', "    ")),
        _ => None,
    };
    let mut picked = None;
    let mut sel = None;
    for j in 0..1 + split as usize {
        let area = Rect { x: x + j as f32 * (half + gap), w: half, ..view }.intersect(&view);
        let off = d.slots.is_some() && ui.input.pressed && ui.input.cursor.is_some_and(|c| c.x < text_x(j) || matches!(rows.get(((c.y - top) / lh).max(0.0) as usize), Some(Row::Slot)));
        let (range, _) = ui.grid_select(&format!("diff:{j}"), if off { Rect::default() } else { area }, Vec2::new(text_x(j), top), Vec2::new(cw, lh));
        sel = sel.or(range.map(|r| (j, r)));
    }
    if let Some((j, (from, to))) = sel.filter(|_| ui.copy_key()) {
        let lines: Vec<String> = (from.0..=to.0.min(rows.len().saturating_sub(1)))
            .filter_map(|i| {
                let text: Vec<char> = side_text(&rows[i], j)?.chars().collect();
                let (start, end) = (if i == from.0 { from.1 } else { 0 }, if i == to.0 { to.1 } else { text.len() });
                Some(text[start.min(text.len())..end.min(text.len())].iter().collect())
            })
            .collect();
        Ui::copy(lines.join("\n"));
    }
    for (i, row) in rows.iter().enumerate() {
        let r = Rect::new(x, top + tops[i].0, view.w, lh);
        let view = if part[i] < 1.0 { view.intersect(&Rect { h: tops[i].1, ..r }) } else { view };
        ui.alpha = solid * part[i];
        if view.h < 1.0 || r.y + lh <= view.y || r.y >= view.y + view.h {
            continue;
        }
        match row {
            Row::Space | Row::Slot => {}
            Row::File(path, key) => {
                let (w, shown) = (ui.text_in(path, r, ui.px(13.0), TEXT, Font::Mono, Some(view)), r.intersect(&view));
                let whose = (d.whose)(key);
                if let Some(by) = &whose {
                    shared_mark(ui, Rect { x: r.x + w + gap, ..r }, view);
                    ui.hint(shown, by);
                }
                ui.describe(format!("diff:{i}"), accesskit::Role::Label, whose.map_or(path.clone(), |by| format!("{path}, {by}")), shown);
            }
            Row::Fold { file, start, count, open } => {
                let clip = r.intersect(&view);
                let live = d.foldable.get(*file).copied().unwrap_or(false);
                let hot = live && ui.hovered(clip);
                ui.fill(clip, ui.px(4.0), HOVER);
                let tone = if hot { TEXT } else { DIM };
                let at = Rect { x: r.x + number + gap, ..r };
                if live {
                    ui.text_in(if *open { CHEVRON_DOWN } else { CHEVRON }, Rect { y: r.y + ui.px(1.0), ..at }, ui.px(10.0), tone, Font::Icon, Some(clip));
                }
                let label = plural(*count as usize, "unmodified line");
                ui.text_in(&label, Rect { x: at.x + if live { ui.px(16.0) } else { 0.0 }, ..r }, size, tone, Font::Text, Some(clip));
                if live {
                    let (hint, verb) = if *open { ("Click to hide these lines", "Hide") } else { ("Click to show these lines", "Show") };
                    ui.hint(clip, hint);
                    ui.describe(format!("fold:{i}"), accesskit::Role::Button, format!("{verb} {label}"), clip);
                    if ui.clicked(clip) {
                        let path = files[*file].0.to_string();
                        picked = Some(if *open { DiffPick::Refold(path, *start) } else { DiffPick::Unfold(path, *start) });
                    }
                }
            }
            Row::Head(k, h) => {
                ui.text_in(&format!("@@ -{} +{} @@", h.old_start, h.new_start), r, size, DIM, Font::Mono, Some(view));
                let Some(on) = accepted.map(|a| a.get(*k).copied().unwrap_or(true)) else { continue };
                let mut right = r.x + r.w;
                for (label, value) in [("Reject", false), ("Accept", true)] {
                    let w = ui.measure(label, size, Font::Text) + ui.px(S16);
                    let b = Rect::new(right - w, r.y + ui.px(1.0), w, lh - ui.px(2.0)).intersect(&view);
                    right -= w + ui.px(4.0);
                    let chosen = on == value;
                    ui.fill(b, ui.px(ROUND), if !chosen { HOVER } else if value { ADD_ON } else { DEL_ON });
                    ui.text_in(label, Rect { x: b.x + ui.px(S8), ..b }, size, if chosen { TEXT } else { DIM }, Font::Text, Some(view));
                    let node = ui.access.len();
                    ui.describe(format!("hunk:{k}:{}", label.to_lowercase()), accesskit::Role::Button, format!("{label} change {}", k + 1), b);
                    ui.access[node].value = chosen.then(|| "selected".into());
                    if ui.clicked(b) && !chosen {
                        picked = Some(DiffPick::Hunk(*k, value));
                    }
                }
            }
            Row::Line(k, left, right) => {
                let dim = accepted.is_some_and(|a| !a.get(*k).copied().unwrap_or(true));
                for (j, side) in [left, right].into_iter().enumerate() {
                    let cell = Rect { x: r.x + j as f32 * (half + gap), w: half, ..r };
                    let Some((sign, text, no)) = side else { continue };
                    let clip = cell.intersect(&view);
                    match sign {
                        '+' => ui.fill(clip, 0.0, ADD_BG),
                        '-' => ui.fill(clip, 0.0, DEL_BG),
                        _ => {}
                    }
                    if accepted.is_none() && ui.hovered(clip) {
                        ui.fill(clip, 0.0, HOVER);
                    }
                    if let Some((_, (from, to))) = sel.filter(|(sj, (f, t))| *sj == j && (f.0..=t.0).contains(&i)) {
                        let n = text.replace('\t', "    ").chars().count();
                        let (c0, c1) = (if i == from.0 { from.1.min(n) } else { 0 }, if i == to.0 { to.1.min(n) } else { n });
                        if c1 > c0 {
                            ui.fill(Rect::new(text_x(j) + c0 as f32 * cw, r.y, (c1 - c0) as f32 * cw, lh).intersect(&clip), 0.0, super::MARKED);
                        }
                    }
                    let num = Rect { w: number + gap * 0.5, ..cell }.intersect(&clip);
                    let at = right.filter(|_| d.slots.is_some() && *sign == ' ').map_or(*no, |r| r.2);
                    let chosen = d.slots.and_then(|s| s.range).is_some_and(|(a, b, left)| *no > 0 && (a..=b).contains(&at) && left == (*sign == '-') && !(split && j == 0 && *sign == ' '));
                    let marked = chosen || d.commenting == Some((files[whose[i]].0, *no, *sign));
                    if marked {
                        ui.fill(clip, 0.0, NOTE);
                    }
                    let hot = accepted.is_none() && *no > 0 && ui.hovered(num);
                    if hot || marked {
                        if hot {
                            ui.fill(num, ui.px(4.0), HOVER);
                        }
                        let iw = ui.measure(COMMENT, size, Font::Icon);
                        ui.text_in(COMMENT, Rect { x: num.x + (num.w - iw) * 0.5, y: cell.y + ui.px(2.0), ..cell }, size, AMBER, Font::Icon, Some(clip));
                    }
                    if hot {
                        ui.hint(num, if d.slots.is_some() { "Comment on this line. Drag to take more lines" } else { "Comment on this line" });
                        ui.describe(format!("comment:{i}:{j}"), accesskit::Role::Button, format!("Comment on line {no}"), num);
                        if ui.clicked(num) {
                            picked = Some(DiffPick::Line(files[whose[i]].0.to_string(), at, *sign));
                        }
                    } else if !marked && *no > 0 {
                        let no = no.to_string();
                        let nx = cell.x + number - ui.measure(&no, size, Font::Mono);
                        ui.text_in(&no, Rect { x: nx, ..cell }, size, DIM, Font::Mono, Some(clip));
                    }
                    if d.slots.is_some() && *no > 0 && ui.input.down && !ui.input.pressed && ui.hovered(clip) {
                        picked = Some(DiffPick::Reach(at, *sign));
                    }
                    let mark = match sign {
                        '+' => ADDED,
                        '-' => REMOVED,
                        _ => DIM,
                    };
                    let tx = cell.x + number + gap;
                    if *no > 0 {
                        ui.text_in(&sign.to_string(), Rect { x: tx, ..cell }, size, mark, Font::Mono, Some(clip));
                    }
                    let mut shown = text.replace('\t', "    ");
                    let fits = ((cell.x + cell.w - tx - gap * 1.5) / cw).floor().max(1.0) as usize;
                    if shown.chars().count() > fits {
                        shown = shown.chars().take(fits - 1).chain(['…']).collect();
                    }
                    let kind = if dim { "" } else { Path::new(files[whose[i]].0).extension().and_then(|x| x.to_str()).unwrap_or_default() };
                    ui.code_in(&shown, kind, Rect { x: tx + gap * 1.5, ..cell }, size, if dim { DIM } else { TEXT }, clip);
                }
            }
            Row::Note(text) => {
                let clip = r.intersect(&view);
                ui.fill(clip, ui.px(4.0), NOTE);
                let at = Rect { x: r.x + number + gap, ..r };
                ui.text_in(COMMENT, at, size, AMBER, Font::Icon, Some(clip));
                ui.text_in(text, Rect { x: at.x + ui.px(S24), ..r }, size, TEXT, Font::Text, Some(clip));
                ui.describe(format!("note:{i}"), accesskit::Role::Comment, text.clone(), clip);
            }
        }
    }
    ui.alpha = solid;
    ui.soften(view, scroll.pos, scroll.content - view.h - scroll.pos);
    if let Some(s) = d.slots {
        let beds = beds.into_iter().map(|(k, i, n)| (k, Rect::new(x + number + gap, top + tops[i].0, view.w - number - gap, n as f32 * lh)));
        s.out.replace(beds.collect());
    }
    picked
}

pub fn file_tree(ui: &mut Ui, id: &str, files: &[(&str, &[Hunk])], whose: &dyn Fn(&str) -> Option<String>, folder: &Path, selected: Option<&str>, scroll: &mut Scroll, card: Rect) -> Option<Option<String>> {
    let (size, pad, lh) = (ui.px(12.5), ui.px(S8), ui.px(ROW_LIST));
    let view = ui.well(card);
    let mut paths: Vec<&str> = files.iter().map(|f| f.0).collect();
    paths.dedup();
    let mut rows: Vec<(Option<&str>, String, f32, bool)> = vec![(None, ui.counted(&format!("tree:{id}"), [paths.len() as f64], |[n]| format!("All files ({n})")), 0.0, false)];
    let mut last = None;
    for path in paths {
        let rel = Path::new(path).strip_prefix(folder).unwrap_or(Path::new(path));
        let dir = rel.parent().map(|d| d.display().to_string()).unwrap_or_default();
        if !dir.is_empty() && last.as_ref() != Some(&dir) {
            rows.push((None, dir.clone(), 0.0, true));
        }
        let indent = if dir.is_empty() { 0.0 } else { ui.px(S24) };
        last = Some(dir);
        rows.push((Some(path), rel.file_name().map_or(path.to_string(), |n| n.to_string_lossy().into_owned()), indent, false));
    }
    let mut y = ui.scroll_top(scroll, view, rows.len() as f32 * lh);
    let mut picked = None;
    for (i, (path, label, indent, dir)) in rows.iter().enumerate() {
        let r = Rect::new(view.x, y, view.w, lh);
        y += lh;
        let shown = r.intersect(&view);
        if shown.h < 1.0 {
            continue;
        }
        let at = Rect { x: r.x + pad + indent, w: r.w - pad * 2.0 - indent, ..r };
        if *dir {
            ui.text_in(FOLDER_GLYPH, at, size, DIM, Font::Icon, Some(shown));
            ui.text_in(label, Rect { x: at.x + ui.px(S24), ..at }, size, DIM, Font::Text, Some(shown));
            continue;
        }
        let chosen = *path == selected;
        if chosen || ui.hovered(shown) {
            ui.fill(shown, ui.px(ROUND), if chosen { super::SELECTED } else { HOVER });
        }
        let by = path.and_then(whose);
        let room = if by.is_some() { ui.px(18.0) } else { 0.0 };
        ui.text_in(label, at, size, if chosen { TEXT } else { DIM }, Font::Text, Some(Rect { w: at.x + at.w - room - shown.x, ..shown }));
        if let Some(by) = &by {
            shared_mark(ui, Rect { x: at.x + at.w - ui.px(13.0), ..at }, shown);
            ui.hint(shown, by);
        }
        let node = ui.access.len();
        ui.describe(format!("tree:{i}"), accesskit::Role::TreeItem, by.map_or(label.clone(), |by| format!("{label}, {by}")), shown);
        ui.access[node].value = chosen.then(|| "selected".into());
        if ui.clicked(shown) && !chosen {
            picked = Some(path.map(String::from));
        }
    }
    ui.soften(view, scroll.pos, scroll.content - view.h - scroll.pos);
    picked
}

fn hash_of(what: impl Hash) -> u64 {
    let mut h = super::hasher();
    what.hash(&mut h);
    h.finish()
}

pub fn counts(stat: crate::agents::FileStat) -> String {
    let part = |sign: char, n: u32| (n > 0).then(|| format!("{sign}{n}"));
    [part('+', stat.added), part('−', stat.removed)].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

fn step_text(s: &Step, whole: bool) -> Cow<'_, str> {
    let said = if whole && !s.whole.is_empty() { &s.whole } else { &s.arg };
    if s.rule.is_empty() { said.as_str().into() } else { format!("{said} · allowed by the Nova rule {}", s.rule).into() }
}

fn step_place(s: &Step) -> u64 {
    hash_of(("step", &s.id, s.at, &s.arg))
}

#[allow(clippy::too_many_arguments)]
fn tool_runs(ui: &mut Ui, folder: &Path, steps: &[(usize, &Step)], id: u64, open: &mut HashSet<u64>, folds: &mut Keyed<f32>, at: Rect, view: Option<Rect>, now: u64) -> f32 {
    let (files, tools): (Vec<_>, Vec<_>) = steps.iter().copied().partition(|s| s.1.change.is_some());
    let mut h = 0.0;
    for (part, id) in [(tools, id), (files, hash_of((id, "files")))].into_iter().filter(|p| !p.0.is_empty()) {
        h += tool_run(ui, folder, &part, id, open, folds, Rect { y: at.y + h, ..at }, view, now);
    }
    h
}

#[allow(clippy::too_many_arguments)]
fn tool_run(ui: &mut Ui, folder: &Path, steps: &[(usize, &Step)], id: u64, open: &mut HashSet<u64>, folds: &mut Keyed<f32>, at: Rect, view: Option<Rect>, now: u64) -> f32 {
    let (size, gap) = (ui.px(13.0), ui.px(6.0));
    let line = (size * LINE).round();
    let row = line + ui.px(4.0);
    let older = steps.len().saturating_sub(RUN_SHOWN);
    let keys: Vec<u64> = steps.iter().map(|(_, s)| hash_of((&s.id, s.at, &s.tool, &s.arg))).collect();
    for k in keys.iter().copied().chain([id]) {
        folds.entry(k).or_insert_with(|| ui.fold(k, open.contains(&k)));
    }
    if view.is_none() && keys.iter().all(|k| folds[k] == 0.0) {
        let head = if older > 0 { row } else { 0.0 };
        return head + older as f32 * row * folds[&id] + (steps.len() - older) as f32 * row;
    }
    let tools = steps.iter().map(|s| ui.measure(&s.1.tool, size, Font::Text)).fold(0.0, f32::max).min(at.w * 0.3);
    let x = at.x + ui.px(S16);
    let text_x = x + tools + ui.px(S12);
    let room = (at.x + at.w - text_x).max(1.0);
    let full = (at.x + at.w - x).max(1.0);
    let cut: Vec<bool> = steps.iter().map(|s| ui.measure(&s.1.tool, size, Font::Text) > tools + 0.5).collect();
    let heights: Vec<f32> = steps
        .iter()
        .zip(&keys)
        .zip(&cut)
        .map(|(((_, s), k), cut)| {
            let grown = folds[k];
            if grown == 0.0 || s.change.is_some() {
                return row;
            }
            ui.place = step_place(s);
            let detail = if s.detail.is_empty() { 0.0 } else { gap + ui.markdown_height(&s.detail, size, room) };
            let (name, said) = (if *cut { ui.wrapped_height(&s.tool, size, full) } else { 0.0 }, step_text(s, true));
            let body = if *cut && said.is_empty() { 0.0 } else { ui.wrapped_height(&said, size, room) };
            row + (name + body - line + detail).max(0.0) * grown
        })
        .collect();
    let head = if older > 0 { row } else { 0.0 };
    let hidden = heights[..older].iter().sum::<f32>() * folds[&id];
    let total = head + hidden + heights[older..].iter().sum::<f32>();
    let Some(view) = view else { return total };
    if older > 0 {
        let shown = open.contains(&id);
        let word = if steps[0].1.change.is_some() { "earlier file change" } else { "earlier tool call" };
        let (label, room) = ui.counted_in(&format!("run-older:{id}"), [older as f64], |[n]| plural(n as usize, word));
        let lw = ui.measure(&room, size, Font::Text);
        let button = ui.reach(Rect::new(x, at.y, lw + ui.px(S24), line)).intersect(&view);
        let tone = if ui.hovered(button) { TEXT } else { DIM };
        ui.text(&label, Vec2::new(x, at.y), size, tone, Font::Text, Some(view));
        let chevron = Rect::new(x + lw + gap, at.y, ui.px(14.0), line);
        if chevron.within(&view) {
            ui.morph(&format!("run-mark:{id}"), (CHEVRON_DOWN, tone), (CHEVRON_UP, tone), shown, chevron, ui.px(10.0));
        }
        if button.h > 0.0 {
            ui.describe(format!("run:{}", steps[0].0), accesskit::Role::Button, format!("{} {label}", if shown { "Hide" } else { "Show" }), button);
            if ui.clicked(button) && !open.remove(&id) {
                open.insert(id);
            }
        }
    }
    let above = Rect::new(view.x, at.y + head, view.w, hidden).intersect(&view);
    let mut y = at.y + head;
    for (n, ((&(i, s), key), h)) in steps.iter().zip(&keys).zip(&heights).enumerate() {
        if n == older {
            y = at.y + head + hidden;
        }
        let clip = if n < older { above } else { view };
        let mine = Rect::new(view.x, y, view.w, h - ui.px(2.0)).intersect(&clip);
        let top = y;
        y += h;
        if mine.h < 0.5 {
            continue;
        }
        if let Some(c) = &s.change {
            let (path, counts) = (Path::new(&c.path).strip_prefix(folder).map_or(c.path.clone(), |p| p.display().to_string()), counts(c.stat));
            let hot = ui.hovered(mine);
            if hot {
                let left = x - ui.px(S4);
                ui.fill(Rect { x: left, w: mine.x + mine.w - left, ..mine }, ui.px(ROUND), HOVER);
            }
            let name = ui.fit(&s.tool, size, Font::Text, tools);
            ui.text(&name, Vec2::new(x, top), size, TEXT, Font::Text, Some(mine));
            let wide = ui.measure(&counts, size, Font::Text) + ui.px(8.0);
            let file = Path::new(&c.path).file_name().map_or(path.clone(), |f| f.to_string_lossy().into_owned());
            let shown = ui.fit(&file, size, Font::Text, (room - wide).max(0.0));
            let w = ui.text(&shown, Vec2::new(text_x, top), size, if hot { TEXT } else { DIM }, Font::Text, Some(mine));
            ui.text(&counts, Vec2::new(text_x + w + ui.px(8.0), top), size, DIM, Font::Text, Some(mine));
            let when = if s.at > 0 { format!("{} ago, ", ago(now.saturating_sub(s.at))) } else { String::new() };
            ui.hint(mine, &format!("{path}\n{when}click to open it at line {}", c.line));
            ui.describe(format!("step:{i}"), accesskit::Role::Button, format!("{} {path} {counts}", s.tool), mine);
            if ui.clicked(mine) {
                ui.goto = Some((c.path.clone(), c.line));
            }
            continue;
        }
        let (text, wide) = (step_text(s, false), open.contains(key));
        let fitted = ui.fit(&text.lines().map(str::trim).collect::<Vec<_>>().join(" "), size, Font::Text, room);
        let can = fitted != *text || !s.whole.is_empty() || !s.detail.is_empty() || cut[n];
        let text = if folds[key] > 0.0 { step_text(s, true) } else { text };
        let hit = if wide { Rect { w: text_x - view.x, h: mine.h.min(row), ..mine } } else { mine };
        if can && ui.hovered(hit) {
            let left = x - ui.px(S4);
            ui.fill(Rect { x: left, w: hit.x + hit.w - left, ..hit }, ui.px(ROUND), HOVER);
        }
        if folds[key] > 0.0 {
            let name = if cut[n] { ui.wrapped(&s.tool, Vec2::new(x, top), size, TEXT, Font::Text, full, Some(mine)).y } else { 0.0 };
            if !cut[n] {
                ui.text(&s.tool, Vec2::new(x, top), size, TEXT, Font::Text, Some(mine));
            }
            let end = name + if cut[n] && text.is_empty() { 0.0 } else { ui.prose(&text, Vec2::new(text_x, top + name), size, DIM, Font::Text, room, Some(mine)).y };
            if !s.detail.is_empty() {
                ui.place = step_place(s);
                ui.markdown(&s.detail, Vec2::new(text_x, top + end + gap), size, TEXT, room, mine);
            }
        } else {
            let name = if cut[n] { ui.fit(&s.tool, size, Font::Text, tools) } else { s.tool.clone() };
            ui.text(&name, Vec2::new(x, top), size, TEXT, Font::Text, Some(mine));
            ui.text(&fitted, Vec2::new(text_x, top), size, DIM, Font::Text, Some(mine));
        }
        let when = (s.at > 0).then(|| format!("{} ago", ago(now.saturating_sub(s.at))));
        let act = can.then(|| if wide { "click to show less" } else { "click to show all of it" }.to_string());
        let tip = when.into_iter().chain(act).collect::<Vec<_>>().join(", ");
        if !tip.is_empty() {
            ui.hint(hit, &tip);
        }
        ui.describe(format!("step:{i}"), if can { accesskit::Role::Button } else { accesskit::Role::ListItem }, format!("{} {text}", s.tool), hit);
        if can && ui.clicked(hit) && !open.remove(key) {
            open.insert(*key);
        }
    }
    ui.fill(Rect::new(at.x + ui.px(4.0), at.y, ui.px(1.0), total - ui.px(4.0)).intersect(&view), 0.0, HAIR);
    total
}

/// A message's text as shown: a prompt without the pinned-file mentions Nova put before it.
pub fn shown_text<'a>(m: &'a crate::agents::Message, pins: &str) -> &'a str {
    if m.user && !pins.is_empty() { m.text.strip_prefix(pins).unwrap_or(&m.text) } else { &m.text }
}

type Counts = [(usize, &'static str); 10];

fn stretch_said(counts: Counts) -> String {
    counts.iter().filter(|c| c.0 > 0).map(|c| plural(c.0, c.1)).collect::<Vec<_>>().join(", ")
}

struct Stretch {
    id: u64,
    counts: Counts,
    top: f32,
    body: f32,
    h: f32,
}

struct Tuck<'a> {
    name: &'static str,
    shut: String,
    opens: bool,
    text: &'a str,
    x: f32,
}

fn tuck<'a>(ui: &mut Ui, m: &'a crate::agents::Message, size: f32, wrap: f32) -> Option<Tuck<'a>> {
    let name = match m.by {
        By::User if m.thinking => return Some(Tuck { name: "Thinking", shut: "Thinking…".into(), opens: true, text: &m.text, x: 0.0 }),
        By::User => return None,
        By::Nova => "Nova",
        By::Subagent => "Subagent",
        By::Chat => "Chat",
        By::Task => "Task",
    };
    let text = m.text.strip_prefix("Background task: ").unwrap_or(&m.text).trim();
    let x = ui.px(S16) + ui.measure(name, size, Font::Text) + ui.px(S12);
    let line = text.lines().take(4).map(str::trim).collect::<Vec<_>>().join(" ");
    let shut = ui.fit(&line, size, Font::Text, (wrap - x).max(1.0)).to_string();
    Some(Tuck { name, opens: shut != text, shut, text, x })
}

fn link(ui: &mut Ui, x: f32, y: f32, h: f32, view: Rect) {
    ui.fill(Rect::new(x + ui.px(4.0), y, ui.px(1.0), h).intersect(&view), 0.0, HAIR);
}

fn stretch_id(a: &Agent, start: usize) -> u64 {
    hash_of(("stretch", &a.id, a.past.len() + start))
}

fn unfolded(open: &HashSet<u64>, id: u64, shut: bool) -> bool {
    open.contains(&!id) || !shut && !open.contains(&id)
}

fn fold(open: &mut HashSet<u64>, id: u64, show: bool) {
    open.remove(&if show { id } else { !id });
    open.insert(if show { !id } else { id });
}

fn stretch_head(ui: &mut Ui, s: &Stretch, k: usize, open: &mut HashSet<u64>, at: Rect, view: Rect) {
    if at.y + at.h <= view.y || at.y >= view.y + view.h {
        return;
    }
    let (size, shown) = (ui.px(13.0), unfolded(open, s.id, ui.steps_shut));
    let counts = s.counts.map(|c| c.0 as f64);
    let (label, room) = ui.counted_in(&format!("stretch:{}", s.id), counts, |n| stretch_said(std::array::from_fn(|i| (n[i] as usize, s.counts[i].1))));
    let [label, room] = [label, room].map(|t| ui.fit(&t, size, Font::Text, (at.w - ui.px(S16)).max(1.0)));
    let chevron = Rect { x: at.x + ui.measure(&room, size, Font::Text) + ui.px(4.0), w: ui.px(14.0), ..at };
    let button = ui.reach(Rect { w: chevron.x + chevron.w - at.x, ..at }).intersect(&view);
    let tone = if ui.hovered(button) { TEXT } else { DIM };
    ui.text(&label, Vec2::new(at.x, at.y), size, tone, Font::Text, Some(view));
    if chevron.within(&view) {
        ui.morph(&format!("stretch-mark:{}", s.id), (CHEVRON_DOWN, tone), (CHEVRON_UP, tone), shown, chevron, ui.px(10.0));
    }
    let act = if shown { "Hide" } else { "Show" };
    ui.hint(button, &format!("{act} what happened between the messages"));
    ui.describe(format!("stretch:{k}"), accesskit::Role::Button, format!("{act} {}", stretch_said(s.counts)), button);
    if ui.clicked(button) {
        fold(open, s.id, !shown);
        ui.hold = Some((s.id, s.h));
    }
}

/// Draws a history tab; returns a user message picked to rewind to (or, when the flag is set, to edit) with its button, or on the Files tab a file clicked to open with its row.
pub fn history(ui: &mut Ui, a: &Agent, t: &Touched, tab: usize, tools_in: bool, now: u64, scroll: &mut Scroll, open: &mut HashSet<u64>, copied: &mut Option<(u64, f32)>, card: Rect, shift: f32, mark: Option<(usize, usize, bool)>) -> Option<(String, Rect, bool)> {
    let size = ui.px(13.0);
    let (body, card) = (card, ui.well(card));
    let view = Rect { x: body.x, w: body.w, ..card };
    let narrow = if tab == 0 { ((view.w - ui.px(READING)).max(0.0) * ui.flat).round() } else { 0.0 };
    let view = Rect { x: view.x + (narrow * 0.5).round(), w: (view.w - narrow).min(ui.text_room), ..view };
    let (gap, turn) = (ui.px(S8), ui.px(S24 + S4 - S8));
    let ui_pad = ui.px(S32);
    let shown = |path: &str| Path::new(path).strip_prefix(&a.folder).map_or(path.to_string(), |p| p.display().to_string());
    let key = |text: &str| {
        let mut h = super::hasher();
        text.hash(&mut h);
        h.finish()
    };
    if let Some((i, m)) = mark.filter(|m| m.2).and_then(|m| Some((m.0, a.messages.get(m.0)?))).filter(|m| m.1.aside()) {
        open.insert(key(&m.text));
        fold(open, stretch_id(a, (0..i).rev().find(|&k| !a.messages[k].aside()).map_or(0, |k| k + 1)), true);
    }
    let prompt_id = |i: usize| hash_of(("prompt", &a.id, a.past.len() + i));
    if let Some((i, ..)) = mark.filter(|m| m.2 && tab == 0) {
        open.insert(prompt_id(i));
    }
    let thought = |m: &crate::agents::Message| -> Cow<str> {
        if open.contains(&key(&m.text)) { format!("Thinking\n{}", m.text).into() } else { "Thinking…".into() }
    };
    let pins = ui.pins.clone();
    let sent: Vec<_> = a.messages.iter().map(|m| if tab == 0 && m.typed() { ui.attached(shown_text(m, &pins)) } else { None }).collect();
    let mut rows: Vec<(Cow<str>, [u8; 4])> = match tab {
        0 => a.messages.iter().zip(&sent).map(|(m, s)| if let Some(s) = s { (Cow::from(s.0.as_str()), TEXT) } else if m.thinking { (thought(m), DIM) } else if m.by != By::User { (Cow::from(m.text.as_str()), DIM) } else { (Cow::from(shown_text(m, &pins)), if m.marker { DIM } else { TEXT }) }).collect(),
        1 => a.steps.iter().map(|s| (step_text(s, false), DIM)).collect(),
        _ => t.files.keys().map(|path| (shown(path).into(), DIM)).collect(),
    };
    let said_by = |i: usize| a.messages.get(i).filter(|m| tab == 0 && !m.aside() && !m.marker && !m.draft).map(|m| !m.user);
    let quotes: Vec<Vec<quote::Part>> = rows.iter_mut().enumerate().map(|(i, r)| {
        if said_by(i) != Some(false) {
            return Vec::new();
        }
        let (quotes, rest) = quote::parts(&r.0);
        if !quotes.is_empty() {
            r.0 = rest.to_string().into();
        }
        quotes
    }).collect();
    let quoted = |i: usize| quotes.get(i).filter(|q| !q.is_empty());
    let cards = if tab == 0 || tab == 2 { ui.cards(a) } else { Vec::new() };
    let card_h = super::artifacts::height(ui);
    let attach: Vec<usize> = cards.iter().map(|c| a.messages.iter().rposition(|m| m.at <= c.at).unwrap_or(0)).collect();
    let mut runs: Vec<Vec<(usize, &Step)>> = vec![Vec::new(); if tab == 0 { a.messages.len() + 1 } else { 0 }];
    for (k, s) in a.steps.iter().enumerate().filter(|(_, s)| (tools_in || s.change.is_some()) && (s.after > a.past.len() || a.past.is_empty())) {
        if let Some(run) = s.after.checked_sub(a.past.len()).and_then(|i| runs.get_mut(i)) {
            run.push((k, s));
        }
    }
    let run_id = |i: usize| hash_of(("run", &a.id, a.past.len() + i));
    let run_at = |x: f32, y: f32| Rect::new(x, y, view.w - ui_pad, 0.0);
    let mut run_folds = Keyed::default();
    let mut run_h: Vec<f32> = runs.iter().enumerate().map(|(i, r)| if r.is_empty() { 0.0 } else { tool_runs(ui, &a.folder, r, run_id(i), open, &mut run_folds, run_at(view.x, 0.0), None, now) + gap }).collect();
    let (tile, tile_gap) = (ui.px(96.0), ui.px(8.0));
    let seen: Vec<Vec<std::path::PathBuf>> = if tab == 0 && !a.shots.is_empty() { (0..a.messages.len()).map(|i| a.shots.iter().filter(|s| s.0 == a.past.len() + i + 1).map(|s| s.1.clone()).collect()).collect() } else { Vec::new() };
    let pages = if tab == 0 { super::app_view::of(ui, a) } else { Vec::new() };
    let page_h: Vec<f32> = pages.iter().map(|p| super::app_view::height(ui, &p.1) + gap).collect();
    let paged = |i: usize| pages.iter().zip(&page_h).filter(|(p, _)| p.0 == i).map(|p| p.1).sum::<f32>();
    let shot_h = |i: usize| if seen.get(i).is_some_and(|s| !s.is_empty()) { tile + gap } else { 0.0 };
    let loose = |i: usize| shot_h(i) + paged(i) + if tab == 0 { attach.iter().filter(|&&j| j == i).count() as f32 * (card_h + gap) } else { 0.0 };
    let told = |i: usize| tab == 0 && a.messages.get(i).is_some_and(|m| m.by != By::User);
    let onto = |i: usize| told(i) && (i == 0 || loose(i - 1) == 0.0);
    for (_, h) in run_h.iter_mut().enumerate().filter(|(i, h)| **h > 0.0 && onto(*i)) {
        *h -= gap;
    }
    let before = run_h.first().copied().unwrap_or(0.0);
    let extra = |i: usize| run_h.get(i + 1).copied().unwrap_or(0.0) + loose(i);
    let linked = |i: usize| told(i) && (runs.get(i + 1).is_some_and(|r| !r.is_empty()) || onto(i + 1));
    let space_under = |i: usize| if linked(i) { 0.0 } else { gap };
    let made = if tab == 2 { cards.len() as f32 * (card_h + gap) } else { 0.0 };
    if rows.is_empty() && made + before == 0.0 {
        scroll.content = (size * LINE).round();
        ui.text(EMPTY[tab.min(2)],Vec2::new(view.x + shift, view.y), size, DIM, Font::Text, Some(view));
        return None;
    }
    let counts: Vec<(String, String)> = if tab < 2 { Vec::new() } else { t.files.values().map(|f| (format!("+{}", f.added), format!("−{}", f.removed))).collect() };
    let column = |ui: &mut Ui, pick: fn(&(String, String)) -> &String| counts.iter().map(|c| ui.measure(pick(c), size, Font::Text)).fold(0.0, f32::max);
    let (plus, minus, space) = (column(ui, |c| &c.0), column(ui, |c| &c.1), ui.px(8.0));
    let tools = if tab == 1 { a.steps.iter().map(|s| ui.measure(&s.tool, size, Font::Text)).fold(0.0, f32::max).min(view.w * 0.3) } else { 0.0 };
    let indent = if tab == 1 { tools + space * 2.0 } else if counts.is_empty() { 0.0 } else { plus + minus + space * 2.0 + if t.by.is_empty() { 0.0 } else { ui.px(20.0) } };
    let files: Vec<&str> = if tab == 2 { t.files.keys().copied().collect() } else { Vec::new() };
    let working = tab == 0 && a.status == Status::Working;
    let busy = if tab == 0 { bezier(EASE, ui.transition(&format!("activity:{}", a.id), working, super::anim::BASE)) } else { 0.0 };
    let tail = ((size * LINE).round() + gap) * busy;
    let unread = |i: usize| tab == 0 && a.messages.get(i).is_some_and(|m| m.unread);
    let rewindable = |i: usize| tab == 0 && a.messages.get(i).is_some_and(|m| m.typed() && m.id.is_some() && !m.unread);
    let (wrap, chip_w) = (view.w - indent - if tab == 0 { ui_pad } else { 0.0 }, ui.px(S32));
    let wrap_at = |i: usize| wrap - if rewindable(i) { chip_w * 2.0 } else { 0.0 };
    let across = |i: usize| (((wrap_at(i) + tile_gap) / (tile + tile_gap)) as usize).max(1);
    let row_h = (size * LINE).round();
    let said_h = |ui: &mut Ui, i: usize, text: &str, near: bool, cut: Option<f32>| cut.map_or_else(|| ui.tall(text, size, wrap_at(i), false, near), |c| c + row_h);
    let words = |ui: &mut Ui, i: usize, text: &str, near: bool, cut: Option<f32>| if text.is_empty() && sent.get(i).is_some_and(|s| s.is_some()) { 0.0 } else { said_h(ui, i, text, near, cut) + tile_gap };
    let tiles = |ui: &mut Ui, i: usize, text: &str, near: bool, cut: Option<f32>| sent.get(i).and_then(|s| s.as_ref()).map(|s| words(ui, i, text, near, cut) + s.1.len().div_ceil(across(i)) as f32 * (tile + tile_gap) - tile_gap);
    let mine = |i: usize| tab == 0 && a.messages.get(i).is_some_and(|m| m.typed() && !m.thinking);
    let rich = |i: usize, color: [u8; 4]| tab == 0 && color == TEXT && !mine(i);
    let detail = |i: usize| a.steps.get(i).filter(|s| tab == 1 && !s.detail.is_empty()).map(|s| s.detail.as_str());
    let place = |i: usize| match a.steps.get(i).filter(|_| tab == 1) {
        Some(s) => step_place(s),
        None => hash_of(("message", &a.id, a.past.len() + i)),
    };
    let tucks: Vec<Option<Tuck>> = if tab == 0 { a.messages.iter().map(|m| tuck(ui, m, size, wrap)).collect() } else { Vec::new() };
    let folds: Vec<f32> = if tab == 0 { tucks.iter().zip(&a.messages).map(|(t, m)| if t.as_ref().is_some_and(|t| t.opens) { let k = key(&m.text); ui.fold(hash_of(("thinking", k)), open.contains(&k)) } else { 0.0 }).collect() } else { Vec::new() };
    let mut own = vec![0.0; rows.len()];
    let mut cuts: Vec<Option<f32>> = vec![None; rows.len()];
    let (list, past) = (hash_of(("rows", &a.id, tab)), if tab == 0 { a.past.len() } else { 0 });
    if tab == 0 {
        ui.follow(list, &a.slid);
    }
    let at = scroll.anchor.filter(|k| k.0 == list).and_then(|k| k.1.checked_sub(past)).or(mark.map(|m| m.0)).map_or(rows.len(), |i| i.min(rows.len()));
    let order: [Box<dyn Iterator<Item = usize>>; 2] = [Box::new(at..rows.len()), Box::new((0..at).rev())];
    for order in order {
        let mut room = view.h;
        for i in order {
            let ((text, color), wrap, near) = (&rows[i], wrap_at(i), room > 0.0);
            ui.place = place(i);
            if mine(i) && a.messages.get(i).is_some_and(|m| !m.marker && !m.draft) {
                let (full, peek) = (ui.tall(text, size, wrap, false, near), row_h * PEEK_LINES);
                if full > peek + row_h * SPARE_LINES {
                    let id = prompt_id(i);
                    cuts[i] = Some((peek + (full - peek) * ui.collapse(&format!("prompt:{id}"), open.contains(&id))).round());
                }
            }
            own[i] = space_under(i) + match a.messages.get(i).filter(|m| tab == 0 && (m.thinking || m.by != By::User || m.draft)) {
                Some(_) if told(i) => row_h + ui.px(4.0) + tucks[i].as_ref().filter(|_| folds[i] > 0.0).map_or(0.0, |t| (ui.tall(t.text, size, (wrap - t.x).max(1.0), false, near) - row_h).max(0.0) * folds[i]),
                Some(m) if m.draft => super::draft_card::height(ui, &a.id, &m.text, wrap),
                Some(m) => ui.wrapped_height("Thinking", size, 0.0) + if folds[i] > 0.0 { ui.tall(&m.text, size, wrap, false, near) * folds[i] } else { 0.0 },
                None if rich(i, *color) => ui.tall(text, size, wrap, true, near),
                None => match tiles(ui, i, text, near, cuts[i]) {
                    Some(h) => h,
                    None if text.is_empty() && quoted(i).is_some() => -gap,
                    None => said_h(ui, i, text, near, cuts[i]) + detail(i).map_or(0.0, |d| gap + ui.tall(d, size, wrap, true, near)),
                },
            };
            if let Some(q) = quoted(i) {
                own[i] += quote::sent_height(ui, q, prompt_id(i), size, wrap, open, near);
            }
            if tab > 0 || !a.messages[i].aside() {
                room -= own[i];
            }
        }
    }
    let (mut tops, mut extras, mut at_stretch) = (vec![0.0; rows.len()], vec![0.0; rows.len()], vec![None; rows.len() + 1]);
    let mut stretches: Vec<Stretch> = Vec::new();
    let (mut end, mut start) = (0.0, 0);
    while tab == 0 && start <= rows.len() {
        let next = (start..rows.len()).find(|&i| !a.messages[i].aside()).unwrap_or(rows.len());
        if start > 0 {
            let (sent, follows) = (mine(start - 1), start > 1 && mine(start - 2));
            end += if sent && !follows && end > 0.0 { turn } else { 0.0 };
            tops[start - 1] = end;
            end += own[start - 1] + if sent { ui.px(S4) } else { 0.0 };
        }
        let lead = if start > 0 { extra(start - 1) } else { before };
        let natural = lead + (start..next).map(|i| own[i] + extra(i)).sum::<f32>();
        let steps = || (start..=next).flat_map(|k| &runs[k]);
        let inside = |i: usize| i + 1 >= start && i < next;
        let files = steps().filter(|s| s.1.change.is_some()).count();
        let pictures: usize = seen.iter().enumerate().filter(|s| inside(s.0)).map(|s| s.1.len()).sum();
        let notes = (start..next).filter(|&i| a.messages[i].note).count();
        let from = |by: By| (start..next).filter(|&i| a.messages[i].by == by).count();
        let told = [By::Nova, By::Subagent, By::Chat, By::Task].map(from);
        let counts = [(next - start - notes - told.iter().sum::<usize>(), "thought"), (told[0], "Nova message"), (told[1] + told[2], "agent message"), (told[3], "background task"), (notes, "hook note"), (steps().count() - files, "tool call"), (files, "file change"), (pictures, "picture"), (pages.iter().filter(|p| inside(p.0)).count(), "page"), (attach.iter().filter(|&&i| inside(i)).count(), "document")];
        let (n, id, top) = (counts.iter().map(|c| c.0).sum::<usize>(), stretch_id(a, start), end);
        let shown = if n > 0 { ui.collapse(&format!("stretch:{id}"), n == 1 && !ui.steps_shut || unfolded(open, id, ui.steps_shut)) } else { 1.0 };
        let folds = n > 1 || n == 1 && (ui.steps_shut || shown < 1.0);
        let body = top + if folds { (size * LINE).round() + gap } else { 0.0 };
        let h = natural * shown;
        let mut at = body + lead;
        if start > 0 {
            extras[start - 1] = body;
        }
        for i in start..next {
            (tops[i], extras[i]) = (at, at + own[i]);
            at = extras[i] + extra(i);
        }
        end = body + h;
        if folds {
            at_stretch[start..=next].fill(Some(stretches.len()));
            stretches.push(Stretch { id, counts, top, body, h });
        }
        start = next + 1;
    }
    if tab > 0 {
        for (i, h) in own.iter().enumerate() {
            tops[i] = end;
            end += h;
        }
    }
    let mut rewind = None;
    let total = (end - gap + made).max(0.0) + tail;
    if let Some((s, last)) = ui.hold.and_then(|(id, last)| Some((stretches.iter().find(|s| s.id == id)?, last))) {
        scroll.pos = (scroll.pos + s.h - last).max(0.0);
        scroll.target = (scroll.target + s.h - last).max(0.0);
        ui.hold = (s.h != last).then_some((s.id, s.h));
        scroll.anchor = None;
    }
    let below = |i: usize| total - made - tops[i] - view.h;
    if let Some((_, k, was)) = scroll.anchor.take().filter(|k| k.0 == list && scroll.target > 0.5) {
        if let Some(i) = k.checked_sub(past).filter(|&i| i < tops.len()) {
            let by = below(i) - was;
            (scroll.pos, scroll.target) = ((scroll.pos + by).max(0.0), (scroll.target + by).max(0.0));
        }
    }
    if mark.is_some_and(|m| m.2) {
        ui.find_seek = ui.time;
    }
    // for a moment after a jump the match is followed until it is in view, so it is never pinned against a scroll by hand
    let seek = mark.filter(|_| ui.time - ui.find_seek < 0.6).map(|m| (m.0, tops.get(m.0).copied().unwrap_or(end)));
    let (mut row_y, line) = (None, (size * LINE).round());
    ui.find_at = None;
    let wheel = ui.input.scroll;
    let mut y = ui.scroll(scroll, view, total);
    if wheel != ui.input.scroll {
        ui.hold = None;
    }
    let first = tops.iter().position(|t| y + made + t >= view.y).filter(|&i| y + made + tops[i] < view.y + view.h);
    let first = first.or_else(|| tops.iter().rposition(|t| y + made + t < view.y));
    scroll.anchor = first.map(|i| (list, past + i, below(i)));
    let x = view.x + shift;
    let card_w = (view.w - shift.max(0.0)).min(ui.px(520.0)).max(0.0);
    if made > 0.0 {
        for (k, c) in cards.iter().enumerate() {
            super::artifacts::card(ui, c, Rect::new(x, y, card_w, card_h), view, &format!("made:{k}"));
            y += card_h + gap;
        }
    }
    let base = y;
    let whole = view;
    let begins = |k: usize| at_stretch[k].filter(|&s: &usize| k == 0 || at_stretch[k - 1] != Some(s)).map(|s| &stretches[s]);
    if let Some(s) = begins(0) {
        stretch_head(ui, s, 0, open, Rect::new(x, base + s.top, view.w - ui_pad, line), view);
    }
    let clip = |k: usize| at_stretch.get(k).copied().flatten().map_or(whole, |s: usize| Rect { y: base + stretches[s].body, h: stretches[s].h, ..whole }.intersect(&whole));
    if before > 0.0 && clip(0).h > 0.5 {
        tool_runs(ui, &a.folder, &runs[0], run_id(0), open, &mut run_folds, run_at(x, base + begins(0).map_or(0.0, |s| s.body)), Some(clip(0)), now);
        if onto(0) {
            link(ui, x, base + begins(0).map_or(0.0, |s| s.body) + before - ui.px(4.0), ui.px(4.0), clip(0));
        }
    }
    for (i, (text, color)) in rows.iter().enumerate() {
        let (wrap, h, y) = (wrap_at(i), own[i], y + tops[i]);
        let view = if a.messages.get(i).is_some_and(|m| tab == 0 && m.aside()) { clip(i) } else { whole };
        if y + h > view.y && y < view.y + view.h {
            ui.place = place(i);
            ui.spot = said_by(i).map(|_| quote::Spot { chat: list, msg: past + i, piece: 0, part: 0, cell: false });
            let said = match counts.get(i) {
                Some((added, removed)) => format!("{added} {removed} {text}{}", files.get(i).and_then(|f| t.whose(a, f)).map_or(String::new(), |by| format!(", {by}"))),
                None if unread(i) => format!("You, not read yet: {text}"),
                None if mine(i) => format!("You: {}{text}", quoted(i).map_or(String::new(), |q| q.iter().map(|(quote, t)| format!("{}{t}: ", if *quote { "quoting " } else { "" })).collect())),
                None if tab == 1 => format!("{} {text}", a.steps[i].tool),
                None => text.to_string(),
            };
            let row = match tab {
                2 => Rect::new(view.x - gap, y - ui.px(S4), view.w + gap * 2.0, h).intersect(&card),
                _ => Rect::new(view.x, y, view.w, h - space_under(i)).intersect(&view),
            };
            ui.describe(format!("row:{i}"), if tab == 2 { accesskit::Role::Button } else { accesskit::Role::ListItem }, said, row);
            if let Some(path) = files.get(i) {
                if ui.hovered(row) {
                    ui.fill(row, ui.px(ROUND), HOVER);
                }
                if ui.clicked(row) {
                    rewind = Some((path.to_string(), row, false));
                }
            }
            ui.find_now = mark.filter(|m| m.0 == i).map(|m| m.1);
            ui.find_seen = 0;
            if seek.is_some_and(|s| s.0 == i) {
                row_y = Some(y);
            }
            let at = match tab {
                0 => a.messages.get(i).map(|m| m.at),
                1 => a.steps.get(i).map(|s| s.at),
                _ => None,
            };
            if let Some(at) = at.filter(|&at| at > 0) {
                ui.hint(row, &format!("{} ago{}", ago(now.saturating_sub(at)), if unread(i) { ", not read yet" } else { "" }));
            }
            if let Some(f) = files.get(i).and_then(|f| t.files.get(f)) {
                let part = |ui: &mut Ui, sign: char, n: u32| format!("{sign}{}", ui.count_n(&format!("file:{sign}:{}:{}", a.id, files[i]), n as usize));
                let (added, removed) = (&part(ui, '+', f.added), &part(ui, '−', f.removed));
                ui.text(added, Vec2::new(x, y), size, DIM, Font::Text, Some(view));
                ui.text(removed, Vec2::new(x + plus + space, y), size, DIM, Font::Text, Some(view));
                if let Some(by) = files.get(i).and_then(|f| t.whose(a, f)) {
                    shared_mark(ui, Rect::new(x + indent - ui.px(S24), y, ui.px(14.0), line), view);
                    ui.hint(row, &by);
                }
            }
            if let Some((m, t)) = a.messages.get(i).zip(tucks.get(i).and_then(|t| t.as_ref())).filter(|_| told(i)) {
                let (k, left) = (key(&m.text), x + ui.px(S16));
                let shown = t.opens && open.contains(&k);
                let tall = h - space_under(i);
                let mine = Rect::new(view.x, y, view.w, tall - ui.px(2.0)).intersect(&view);
                let hit = if shown { Rect { w: x + t.x - view.x, h: mine.h.min(line + ui.px(4.0)), ..mine } } else { mine };
                if t.opens && ui.hovered(hit) {
                    let side = left - ui.px(S4);
                    ui.fill(Rect { x: side, w: hit.x + hit.w - side, ..hit }, ui.px(ROUND), HOVER);
                }
                ui.text(t.name, Vec2::new(left, y), size, TEXT, Font::Text, Some(mine));
                if folds[i] > 0.0 {
                    ui.prose(t.text, Vec2::new(x + t.x, y), size, DIM, Font::Text, (wrap - t.x).max(1.0), Some(mine));
                } else {
                    ui.text(&t.shut, Vec2::new(x + t.x, y), size, DIM, Font::Text, Some(mine));
                }
                link(ui, x, y, if linked(i) { h } else { tall - ui.px(4.0) }, view);
                if t.opens {
                    let act = if shown { "click to show less" } else { "click to show all of it" };
                    let when = if m.at > 0 { format!("{} ago, ", ago(now.saturating_sub(m.at))) } else { String::new() };
                    ui.hint(hit, &format!("{when}{act}"));
                    ui.describe(format!("told:{i}"), accesskit::Role::Button, format!("{} {}", t.name, t.shut), hit);
                    if ui.clicked(hit) && !open.remove(&k) {
                        open.insert(k);
                    }
                }
            } else if let Some((m, t)) = a.messages.get(i).zip(tucks.get(i).and_then(|t| t.as_ref())) {
                let k = key(&m.text);
                let shown = open.contains(&k);
                let head = if shown { t.name } else { &t.shut };
                let (line, label) = (ui.wrapped_height(head, size, 0.0), ui.measure(head, size, Font::Text));
                let chevron = Rect::new(x + indent + label + ui.px(4.0), y, ui.px(14.0), line);
                let button = ui.reach(Rect::new(x + indent, y, chevron.x + chevron.w - x - indent, line)).intersect(&card);
                let tone = if ui.hovered(button) { TEXT } else { DIM };
                ui.text(head, Vec2::new(x + indent, y), size, tone, Font::Text, Some(view));
                if chevron.within(&view) {
                    ui.morph(&format!("thinking:{k}"), (CHEVRON_DOWN, tone), (CHEVRON_UP, tone), shown, chevron, ui.px(10.0));
                }
                let body = Rect::new(view.x, y + line, view.w, h - gap - line).intersect(&view);
                if body.h > 0.5 {
                    let at = Vec2::new(x + indent, y + line);
                    if shown {
                        ui.prose(&m.text, at, size, DIM, Font::Text, wrap, Some(body));
                    } else {
                        ui.wrapped(&m.text, at, size, DIM, Font::Text, wrap, Some(body));
                    }
                }
                ui.hint(button, if shown { "Hide the thinking" } else { "Show the thinking" });
                ui.describe(format!("thinking:{i}"), accesskit::Role::Button, if shown { "Hide the thinking" } else { "Show the thinking" }, button);
                if ui.clicked(button) && !open.remove(&k) {
                    open.insert(k);
                }
            } else if let Some(m) = a.messages.get(i).filter(|m| tab == 0 && m.draft) {
                super::draft_card::card(ui, &a.id, &m.text, Vec2::new(x, y), wrap, view, i);
            } else if a.messages.get(i).is_some_and(|m| tab == 0 && m.marker) {
                let (w, space) = (ui.measure(text, size, Font::Text).min(view.w), ui.px(10.0));
                let (left, mid) = (view.x + ((view.w - w) * 0.5).round(), (y + (size * LINE * 0.5).round()).round());
                ui.fill(Rect::new(view.x, mid, (left - space - view.x).max(0.0), ui.px(1.0)).intersect(&view), 0.0, HAIR);
                ui.fill(Rect::new(left + w + space, mid, (view.x + view.w - left - w - space).max(0.0), ui.px(1.0)).intersect(&view), 0.0, HAIR);
                ui.text(text, Vec2::new(left, y), size, DIM, Font::Text, Some(view));
            } else if rich(i, *color) {
                ui.markdown(text, Vec2::new(x + indent, y), size, *color, wrap, view);
            } else {
                let tone = if unread(i) { DIM } else { *color };
                let (top, id) = (y, prompt_id(i));
                let y = y + quoted(i).map_or(0.0, |q| quote::sent_height(ui, q, id, size, wrap, open, true));
                let body = cuts[i].map_or(view, |c| Rect::new(view.x, y, view.w, c).intersect(&view));
                let said = ui.prose(text, Vec2::new(x + indent, y), size, tone, Font::Text, wrap, Some(body));
                let line = said.y;
                if mine(i) {
                    let (side, lift) = (ui.px(8.0), ui.px(4.0));
                    let tiled = sent.get(i).and_then(|s| s.as_ref()).map_or(0.0, |s| s.1.len().min(across(i)) as f32 * (tile + tile_gap) - tile_gap);
                    let tiled = quoted(i).map_or(tiled, |q| tiled.max(quote::sent_width(ui, q, size, wrap)));
                    let room = Rect { x: view.x - side, w: view.w + side * 2.0, ..view };
                    ui.fill(Rect::new(x - side, top - lift, said.x.max(tiled) + side * 2.0, h - gap + lift * 2.0).intersect(&room), ui.px(ROUND), MINE);
                }
                if let Some(q) = quoted(i) {
                    quote::sent(ui, q, id, Vec2::new(x + indent, top), size, wrap, view, open);
                }
                if let Some(c) = cuts[i] {
                    show_more(ui, id, &format!("prompt:{i}"), "message", Vec2::new(x + indent, y + c), size, view, open);
                }
                if let Some(s) = sent.get(i).and_then(|s| s.as_ref()) {
                    let (top, n) = (y + words(ui, i, text, true, cuts[i]), across(i));
                    for k in 0..s.1.len() {
                        let spot = Vec2::new((k % n) as f32, (k / n) as f32) * (tile + tile_gap);
                        ui.tile(&s.1, k, Rect::new(x + indent + spot.x, top + spot.y, tile, tile), view);
                    }
                }
                if let Some(d) = detail(i) {
                    ui.markdown(d, Vec2::new(x + indent, y + line + gap), size, TEXT, wrap, view);
                }
            }
            let spot = format!("{}:{i}", a.id);
            let since = copied.filter(|c| tab == 0 && c.0 == key(&spot)).map(|c| ui.time - c.1).filter(|t| *t < COPIED_SECS);
            if let Some(m) = a.messages.get(i).filter(|m| tab == 0 && !m.thinking && m.by == By::User && !m.live && !m.marker && !m.draft) {
                let chip = Vec2::new(ui.px(28.0), ui.px(24.0));
                let edge = if total > view.h { ui.px(S8) } else { 0.0 };
                let top = (row.y + ui.px(2.0)).min(view.y + view.h - chip.y - edge).max(view.y + edge);
                let copy = Rect::new(view.x + view.w - chip.x, top, chip.x, chip.y);
                let back = Rect { x: copy.x - chip.x - ui.px(4.0), ..copy };
                let edit = Rect { x: back.x - chip.x - ui.px(4.0), ..back };
                let pin = Rect { x: if rewindable(i) { edit.x } else { copy.x } - chip.x - ui.px(4.0), ..copy };
                let fade = ui.transition(&format!("copy:{spot}"), ui.hovered(row) || ui.hovered(copy) || ui.hovered(pin) || (rewindable(i) && (ui.hovered(back) || ui.hovered(edit))) || since.is_some(), super::anim::FAST);
                let shown = fade > 0.0 && view.h >= chip.y;
                if shown {
                    let alpha = ui.alpha;
                    ui.alpha *= fade;
                    ui.fill(copy, ui.px(ROUND), FLOAT);
                    if ui.hovered(copy) {
                        ui.fill(copy, ui.px(ROUND), KEY);
                    }
                    ui.morph(&format!("copy-icon:{spot}"), (COPY, TEXT), (status_icon(Status::Done), TEXT), since.is_some(), copy, ui.px(13.0));
                    ui.alpha = alpha;
                    ui.hint(copy, if since.is_some() { "Copied" } else { "Copy message" });
                    ui.describe(format!("copy:{i}"), accesskit::Role::Button, "Copy message", copy);
                }
                if shown {
                    let held = ui.kept.iter().any(|k| m.text.starts_with(k.as_str()));
                    let alpha = ui.alpha;
                    ui.alpha *= fade;
                    ui.fill(pin, ui.px(ROUND), if ui.hovered(pin) || held { KEY } else { FLOAT });
                    let w = ui.measure(super::icons::PIN, ui.px(13.0), Font::Icon);
                    ui.text_in(super::icons::PIN, Rect { x: (pin.x + (pin.w - w) * 0.5).round(), ..pin }, ui.px(13.0), TEXT, Font::Icon, None);
                    ui.alpha = alpha;
                    let word = if held { "Unpin from the top of the chat" } else { "Pin to the top of the chat" };
                    ui.hint(pin, word);
                    ui.describe(format!("pin-message:{i}"), accesskit::Role::Button, word, pin);
                    if fade > 0.5 && ui.clicked(pin) {
                        ui.keep = Some(m.text.clone());
                    }
                }
                if shown && rewindable(i) {
                    let alpha = ui.alpha;
                    ui.alpha *= fade;
                    ui.fill(back, ui.px(ROUND), if ui.hovered(back) { KEY } else { FLOAT });
                    let w = ui.measure(REWIND, ui.px(13.0), Font::Icon);
                    ui.text_in(REWIND, Rect { x: (back.x + (back.w - w) * 0.5).round(), ..back }, ui.px(13.0), TEXT, Font::Icon, None);
                    ui.alpha = alpha;
                    ui.hint(back, "Rewind: fork the chat from before this message");
                    ui.describe(format!("rewind:{i}"), accesskit::Role::Button, "Rewind to before this message", back);
                    if fade > 0.5 && ui.clicked(back) {
                        rewind = m.id.clone().map(|id| (id, back, false));
                    }
                    let alpha = ui.alpha;
                    ui.alpha *= fade;
                    ui.fill(edit, ui.px(ROUND), if ui.hovered(edit) { KEY } else { FLOAT });
                    let w = ui.measure(EDIT, ui.px(13.0), Font::Icon);
                    ui.text_in(EDIT, Rect { x: (edit.x + (edit.w - w) * 0.5).round(), ..edit }, ui.px(13.0), TEXT, Font::Icon, None);
                    ui.alpha = alpha;
                    ui.hint(edit, "Edit and resend: change this message, then send it from here again");
                    ui.describe(format!("edit:{i}"), accesskit::Role::Button, "Edit and resend this message", edit);
                    if fade > 0.5 && ui.clicked(edit) {
                        rewind = m.id.clone().map(|id| (id, edit, true));
                    }
                }
                if shown && fade > 0.5 && ui.clicked(copy) {
                    if let Some(mut clip) = super::input::clipboard() {
                        let _ = clip.set_text(m.text.clone());
                        *copied = Some((key(&spot), ui.time));
                    }
                }
            }
            if let Some(s) = a.steps.get(i).filter(|_| tab == 1) {
                ui.text(&s.tool, Vec2::new(x, y), size, TEXT, Font::Text, Some(Rect::new(x, y, tools, h).intersect(&view)));
            }
            ui.spot = None;
        }
        if let Some(s) = begins(i + 1) {
            stretch_head(ui, s, i + 1, open, Rect::new(x, base + s.top, whole.w - ui_pad, line), whole);
        }
        let (mut top, more, view) = (base + extras[i], extra(i), if tab == 0 { clip(i + 1) } else { whole });
        if tab == 0 && view.h > 0.5 && top + more > view.y && top < view.y + view.h {
            if let Some(run) = runs.get(i + 1).filter(|r| !r.is_empty()) {
                ui.find_now = None;
                tool_runs(ui, &a.folder, run, run_id(i + 1), open, &mut run_folds, run_at(x, top), Some(view), now);
                top += run_h[i + 1];
                if onto(i + 1) {
                    link(ui, x, top - ui.px(4.0), ui.px(4.0), view);
                }
            }
            if let Some(pics) = seen.get(i).filter(|s| !s.is_empty()) {
                let fit = (((view.w + tile_gap) / (tile + tile_gap)) as usize).clamp(1, 4);
                let whole = if pics.len() > fit { fit - 1 } else { pics.len() };
                for k in 0..whole {
                    ui.tile(pics, k, Rect::new(x + k as f32 * (tile + tile_gap), top, tile, tile), view);
                }
                if pics.len() > whole {
                    let more = Rect::new(x + whole as f32 * (tile + tile_gap), top, tile, tile);
                    let shown = more.intersect(&view);
                    let said = ui.counted(&format!("shots:{}:{}", a.id, past + i), [(pics.len() - whole) as f64], |[n]| format!("+{n} more"));
                    ui.fill(shown, ui.px(ROUND), if ui.hovered(shown) { HOVER } else { KEY });
                    let w = ui.measure(&said, size, Font::Text);
                    ui.text_in(&said, Rect { x: more.x + (more.w - w) * 0.5, ..more }, size, TEXT, Font::Text, Some(shown));
                    ui.hint(shown, "Click to see the rest");
                    ui.describe(format!("shots-more:{i}"), accesskit::Role::Button, format!("{} more pictures, click to see them", pics.len() - whole), shown);
                    if ui.clicked(shown) {
                        ui.viewer = Some(super::media::Viewer::new(pics.iter().map(|p| p.to_string_lossy().into_owned()).collect(), whole));
                    }
                }
                top += tile + gap;
            }
            for ((_, p), h) in pages.iter().zip(&page_h).filter(|(p, _)| p.0 == i) {
                super::app_view::draw(ui, p, Vec2::new(x, top), whole.w - ui_pad, view);
                top += h;
            }
            for (k, c) in cards.iter().enumerate().filter(|(k, _)| attach[*k] == i) {
                super::artifacts::card(ui, c, Rect::new(x, top, card_w, card_h), view, &format!("made:{k}"));
                top += card_h + gap;
            }
        }
    }
    let view = whole;
    let row = Rect::new(x, y + end, (view.w - shift.max(0.0)).max(0.0), (size * LINE).round());
    if busy > 0.0 && row.intersect(&view).h > 0.5 {
        let (said, alpha) = (activity(a), ui.alpha);
        ui.alpha *= busy;
        let lead = ui.row_orb(row, Some(view));
        let state = if a.doing.starts_with("Thinking, ") { "Thinking" } else { &a.doing };
        ui.thinking(&format!("doing:{}", a.id), state, &said, Rect { x: row.x + lead, w: (row.w - lead).max(0.0), ..row }, size, true, Some(view));
        ui.alpha = alpha;
        ui.describe("activity", accesskit::Role::Status, said, row.intersect(&view));
    }
    ui.find_now = None;
    match (seek, row_y.zip(ui.find_at)) {
        (Some((_, top)), Some((row, at))) if at < view.y || at + line > view.y + view.h => scroll.target = (total - view.h - top - (at - row) + view.h * 0.4).max(0.0),
        (Some((_, top)), None) => scroll.target = (total - view.h - top + ui.px(8.0)).max(0.0),
        _ => {}
    }
    ui.soften(view, total - view.h - scroll.pos, scroll.pos);
    if tab == 0 {
        let under = ui.input.cursor.filter(|_| ui.input.secondary).and_then(|p| (0..rows.len()).find(|&i| p.y >= y + tops[i] && p.y < y + tops[i] + own[i]));
        quote::Messages { chat: list, past, rows: &rows, theirs: &said_by, under, size, view }.finish(ui);
    }
    rewind
}

pub(super) fn show_more(ui: &mut Ui, id: u64, key: &str, noun: &str, at: Vec2, size: f32, view: Rect, open: &mut HashSet<u64>) {
    let (shown, row_h) = (open.contains(&id), (size * LINE).round());
    let head = if shown { "Show less" } else { "Show more" };
    let chevron = Rect::new(at.x + ui.measure(head, size, Font::Text) + ui.px(4.0), at.y, ui.px(14.0), row_h);
    let button = ui.reach(Rect::new(at.x, at.y, chevron.x + chevron.w - at.x, row_h)).intersect(&view);
    let tone = if ui.hovered(button) { TEXT } else { DIM };
    ui.text(head, at, size, tone, Font::Text, Some(view));
    if chevron.within(&view) {
        ui.morph(&format!("{noun}-icon:{id}"), (CHEVRON_DOWN, tone), (CHEVRON_UP, tone), shown, chevron, ui.px(10.0));
    }
    if button.h > 0.0 {
        let said = if shown { format!("Show less of this {noun}") } else { format!("Show the whole {noun}") };
        ui.describe(key, accesskit::Role::Button, said, button);
        if ui.clicked(button) && !open.remove(&id) {
            open.insert(id);
        }
    }
}

pub fn activity(a: &Agent) -> String {
    let doing = if a.doing.is_empty() { "Working" } else { &a.doing };
    format!("{doing} · {}", duration(a.since.elapsed().map_or(0, |d| d.as_millis() as u64)))
}

fn run_status(state: &str) -> Status {
    match state {
        "running" | "" => Status::Working,
        "done" => Status::Done,
        "failed" => Status::Error,
        _ => Status::Waiting,
    }
}

fn phase_state(states: &[&str], run: &str) -> &'static str {
    let has = |s: &str| states.contains(&s);
    if has("failed") {
        "failed"
    } else if has("running") || (has("done") && has("waiting")) {
        "running"
    } else if has("done") || (states.is_empty() && run == "done") {
        "done"
    } else {
        "waiting"
    }
}

pub fn mark(ui: &mut Ui, s: Status, row: Rect, clip: Rect) -> f32 {
    if s == Status::Working {
        return ui.row_orb(row, Some(clip));
    }
    ui.text_in(status_icon(s), row, ui.px(12.0), status_color(s), Font::Icon, Some(clip));
    ui.px(22.0)
}

#[derive(Clone, Copy)]
enum TeamLine {
    Run(usize),
    Phase(usize, usize),
    Agent(usize, usize),
    Head(usize),
    Mate(usize),
}

const TEAM_HEADS: [&str; 2] = ["Teammates", "Messages"];

pub fn team(ui: &mut Ui, a: &Agent, agents: &[Agent], now: u64, scroll: &mut Scroll, shut: &mut HashSet<u64>, card: Rect, shift: f32) -> Option<String> {
    let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(28.0));
    let view = ui.well(card);
    let key = |i: usize, title: &str| {
        let mut h = super::hasher();
        format!("phase:{i}:{title}").hash(&mut h);
        h.finish()
    };
    let named = |who: &str| if who.is_empty() { "lead".to_string() } else { who.to_string() };
    let mates: Vec<&Agent> = agents.iter().filter(|c| c.parent.as_deref() == Some(a.id.as_str()) && (!c.name.is_empty() || a.mail.iter().any(|m| m.from == c.known_as() || m.to == c.known_as()))).collect();
    let groups: Vec<Vec<(&str, Vec<usize>)>> = a
        .runs
        .iter()
        .map(|r| {
            let mut g: Vec<(&str, Vec<usize>)> = r.phases.iter().map(|p| (p.as_str(), Vec::new())).collect();
            for (j, ag) in r.agents.iter().enumerate() {
                match g.iter_mut().find(|p| p.0 == ag.phase) {
                    Some(p) => p.1.push(j),
                    None => g.push((ag.phase.as_str(), vec![j])),
                }
            }
            g
        })
        .collect();
    let (mut lines, mut folds) = (Vec::new(), Vec::new());
    for (i, g) in groups.iter().enumerate() {
        lines.push(TeamLine::Run(i));
        for (k, (title, members)) in g.iter().enumerate() {
            lines.push(TeamLine::Phase(i, k));
            folds.resize(lines.len(), 1.0);
            let e = ui.collapse(&format!("phase-fold:{}:{i}:{title}", a.id), !shut.contains(&key(i, title)));
            if e > 0.0 {
                lines.extend(members.iter().map(|&j| TeamLine::Agent(i, j)));
                folds.resize(lines.len(), e);
            }
        }
        folds.resize(lines.len(), 1.0);
    }
    if !mates.is_empty() {
        lines.push(TeamLine::Head(0));
        lines.extend((0..mates.len()).map(TeamLine::Mate));
    }
    if !a.mail.is_empty() {
        lines.push(TeamLine::Head(1));
    }
    folds.resize(lines.len(), 1.0);
    let (tops, tall) = super::bar::fold_tops(&folds, row);
    let (inset, gap, who_h) = (ui.px(S8), ui.px(S8), (small * LINE).round());
    let wrap = view.w - inset * 2.0;
    let heights: Vec<f32> = a.mail.iter().map(|m| who_h + ui.wrapped_height(&m.text, size, wrap) + gap).collect();
    let y0 = ui.scroll_top(scroll, view, tall + heights.iter().sum::<f32>() + ui.px(S8));
    let x = view.x + shift;
    let (solid, mut picked) = (ui.alpha, None);
    for (n, &line) in lines.iter().enumerate() {
        let r = Rect::new(x, y0 + tops[n].0, view.w, row);
        let clip = if folds[n] < 1.0 { view.intersect(&Rect { h: tops[n].1, ..r }) } else { view };
        ui.alpha = solid * folds[n];
        let shown = r.intersect(&clip);
        if shown.h < 1.0 {
            continue;
        }
        let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
        let right = |ui: &mut Ui, text: &str, room: Rect| {
            let w = ui.measure(text, small, Font::Text);
            ui.text_in(text, Rect { x: room.x + room.w - w, ..room }, small, DIM, Font::Text, Some(clip));
            if w > 0.0 { w + ui.px(S12) } else { 0.0 }
        };
        match line {
            TeamLine::Run(i) => {
                let run = &a.runs[i];
                let state = if run.state.is_empty() { "running" } else { run.state.as_str() };
                let lead = mark(ui, run_status(state), label, clip);
                let count = ui.tally(&format!("run:{}:{i}", a.id), run.agents.len(), "agent");
                let cw = right(ui, &count, label);
                let name = if run.name.is_empty() { "Workflow" } else { run.name.as_str() };
                let fitted = ui.fit(name, size, Font::Title, (label.w - lead - cw).max(0.0));
                ui.text_in(&fitted, Rect { x: label.x + lead, ..label }, size, TEXT, Font::Title, Some(clip));
                ui.hint(shown, &format!("Workflow {name}: {state}"));
                ui.describe(format!("run:{i}"), accesskit::Role::Heading, format!("Workflow {name}, {state}, {count}"), shown);
            }
            TeamLine::Phase(i, k) => {
                let (title, members) = &groups[i][k];
                let states: Vec<&str> = members.iter().map(|&j| a.runs[i].agents[j].state.as_str()).collect();
                let state = phase_state(&states, &a.runs[i].state);
                let (open, empty) = (!shut.contains(&key(i, title)), members.is_empty());
                let hover = ui.hovered(shown) && !empty;
                if hover {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let fold = ui.px(18.0);
                if !empty {
                    ui.text_in(if open { CHEVRON_DOWN } else { CHEVRON }, Rect { x: label.x + ui.px(4.0), w: fold, ..label }, ui.px(10.0), if hover { TEXT } else { DIM }, Font::Icon, Some(clip));
                }
                let at = Rect { x: label.x + ui.px(4.0) + fold, w: label.w - ui.px(4.0) - fold, ..label };
                let lead = mark(ui, run_status(state), at, clip);
                let done = states.iter().filter(|s| **s == "done").count();
                let count = match (empty, done) {
                    (true, _) => state.to_string(),
                    (false, d) if d > 0 && d < members.len() => ui.counted(&format!("phase:{}:{i}:{title}", a.id), [d as f64, members.len() as f64], |[d, all]| format!("{d} of {all} done")),
                    _ => ui.tally(&format!("phase-size:{}:{i}:{title}", a.id), members.len(), "agent"),
                };
                let cw = right(ui, &count, at);
                let name = if title.is_empty() { "Agents" } else { *title };
                let fitted = ui.fit(name, size, Font::Text, (at.w - lead - cw).max(0.0));
                ui.text_in(&fitted, Rect { x: at.x + lead, ..at }, size, TEXT, Font::Text, Some(clip));
                if empty {
                    ui.hint(shown, &format!("{name}: no agents yet"));
                    ui.describe(format!("phase:{i}:{k}"), accesskit::Role::Label, format!("Phase {name}, {state}, no agents yet"), shown);
                    continue;
                }
                ui.hint(shown, &format!("{name}: {state}. Click to {} its agents", if open { "hide" } else { "show" }));
                let node = ui.access.len();
                ui.describe(format!("phase:{i}:{k}"), accesskit::Role::Button, format!("Phase {name}, {state}, {count}"), shown);
                ui.access[node].value = Some(if open { "expanded" } else { "collapsed" }.into());
                if ui.clicked(shown) && !shut.remove(&key(i, title)) {
                    shut.insert(key(i, title));
                }
            }
            TeamLine::Agent(i, j) => {
                let ag = &a.runs[i].agents[j];
                let at = Rect { x: label.x + ui.px(26.0), w: label.w - ui.px(26.0), ..label };
                let lead = mark(ui, run_status(&ag.state), at, clip);
                let model = if ag.model.is_empty() { String::new() } else { model_label(&ag.model) };
                let mw = right(ui, &model, at);
                let fitted = ui.fit(&ag.label, size, Font::Text, (at.w - lead - mw).max(0.0));
                ui.text_in(&fitted, Rect { x: at.x + lead, ..at }, size, TEXT, Font::Text, Some(clip));
                ui.hint(shown, &format!("{}: {}", ag.label, ag.state));
                ui.describe(format!("run-agent:{i}:{j}"), accesskit::Role::ListItem, format!("{}, {}, {}", ag.label, if model.is_empty() { "model not known" } else { &model }, ag.state), shown);
            }
            TeamLine::Head(h) => {
                ui.text_in(TEAM_HEADS[h], Rect { y: r.y + ui.px(4.0), ..label }, small, DIM, Font::Text, Some(clip));
                ui.describe(format!("team-head:{h}"), accesskit::Role::Heading, TEAM_HEADS[h], shown);
            }
            TeamLine::Mate(c) => {
                let m = mates[c];
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let lead = mark(ui, m.status, label, clip);
                let model = model_label(&m.model);
                let mw = right(ui, &model, label);
                let fitted = ui.fit(&crate::privacy::chat(&m.id, m.known_as()), size, Font::Text, (label.w - lead - mw).max(0.0));
                ui.text_in(&fitted, Rect { x: label.x + lead, ..label }, size, TEXT, Font::Text, Some(clip));
                ui.hint(shown, &format!("{}: {}. Click to open its chat", crate::privacy::chat(&m.id, m.known_as()), m.status.label()));
                ui.describe(format!("mate:{c}"), accesskit::Role::Button, format!("{}, {model}, {}, opens its chat", crate::privacy::chat(&m.id, m.known_as()), m.status.label()), shown);
                if ui.clicked(shown) {
                    picked = Some(m.id.clone());
                }
            }
        }
    }
    ui.alpha = solid;
    let mut y = y0 + tall;
    for (n, (m, h)) in a.mail.iter().zip(heights).enumerate() {
        if y + h > view.y && y < view.y + view.h {
            let r = Rect::new(view.x, y, view.w, h - gap).intersect(&view);
            let (from, to) = (named(&m.from), named(&m.to));
            ui.text(&format!("{from} → {to}"), Vec2::new(x + inset, y), small, DIM, Font::Text, Some(view));
            ui.prose(&m.text, Vec2::new(x + inset, y + who_h), size, TEXT, Font::Text, wrap, Some(view));
            if m.at > 0 {
                ui.hint(r, &format!("{} ago", ago(now.saturating_sub(m.at))));
            }
            ui.describe(format!("mail:{n}"), accesskit::Role::ListItem, format!("{from} to {to}: {}", m.text), r);
        }
        y += h;
    }
    ui.soften(view, scroll.pos, scroll.content - view.h - scroll.pos);
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_comments_round_trip_and_bad_files_load_as_none() {
        let mut notes = Notes::new();
        notes.insert("s1".into(), vec![Note { path: "C:\\a\\b.rs".into(), line: 7, sign: '-', text: "why \"this\"?".into() }]);
        notes.insert("empty".into(), Vec::new());
        let back = parse_notes(&notes_json(&notes));
        assert_eq!(back.len(), 1);
        assert_eq!(back["s1"], notes["s1"]);
        for bad in ["", "{", "[1]", "{\"s\": 3}", "{\"s\": [{\"path\": 1}]}"] {
            assert!(parse_notes(bad).is_empty(), "{bad}");
        }
    }

    const KEYS: [&str; 2] = ["Ctrl+Y", "Ctrl+N"];
    const NOW: u64 = 1_796_700_000;
    use crate::agents::{AgentEvent, Message, Source, Step, Store};
    use serde_json::json;

    fn agent(events: Vec<AgentEvent>) -> Store {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        events.into_iter().for_each(|e| store.apply("a", e));
        store
    }

    fn ui_at(cursor: Vec2, pressed: bool) -> Ui {
        let mut ui = Ui::new();
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed) = (Some(cursor), pressed);
        ui
    }

    #[test]
    fn a_sent_image_shows_as_a_picture_that_opens_in_place_of_its_path() {
        let dir = std::env::temp_dir().join(format!("nova sent image {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shot = dir.join("a 10%25.png");
        image::RgbaImage::from_pixel(80, 40, image::Rgba([200, 100, 50, 255])).save(&shot).unwrap();
        let at = super::super::input::path_text(&shot);
        let store = agent([format!("Fix this {at}"), at.clone(), "Fix this".into()].map(|text| AgentEvent::Text(Message { user: true, text, ..Default::default() })).into());
        let a = store.get("a").unwrap();
        let view = Rect::new(0.0, 0.0, 400.0, 600.0);
        let mut ui = ui_at(Vec2::ZERO, false);
        let mut scroll = Scroll::default();
        for _ in 0..200 {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            history(&mut ui, a, &Touched::of(a), 0, false, NOW, &mut scroll, &mut HashSet::new(), &mut None, view, 0.0, None);
            let done = ui.textured.len() == 2;
            ui.end();
            if done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(ui.textured.len(), 2, "both pictures are drawn");
        let rows: Vec<&str> = ui.access.iter().filter(|n| n.key.starts_with("row:")).map(|n| n.label.as_str()).collect();
        assert_eq!(rows, ["You: Fix this", "You: ", "You: Fix this"], "no path in the words");
        let line = ui.wrapped_height("Fix this", 13.0, 300.0);
        assert_eq!(scroll.content, line * 2.0 + 8.0 + 96.0 * 2.0 + 8.0 * 2.0 + 4.0 * 3.0, "an image alone takes no line of text");
        let spot = ui.access.iter().find(|n| n.key.starts_with("attached:")).unwrap().rect;
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(spot.x + 5.0, spot.y + 5.0)), true);
        history(&mut ui, a, &Touched::of(a), 0, false, NOW, &mut scroll, &mut HashSet::new(), &mut None, view, 0.0, None);
        assert!(ui.link.is_none() && ui.viewer.as_ref().is_some_and(|v| v.items.len() == 1 && Some(v.items[0].as_str()) == shot.to_str()), "a click enlarges it in Nova and opens no other app");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unmodified_lines_fold_until_opened() {
        let hunk = Hunk { old_start: 10, new_start: 10, lines: vec![" a".into(), "-b".into(), "+c".into(), " d".into()] };
        let files = [("C:\\work\\x.rs", std::slice::from_ref(&hunk))];
        let texts: HashMap<String, Vec<String>> = [(files[0].0.to_string(), (1..=20).map(|n| format!("line {n}")).collect())].into();
        let mut unfolded = HashSet::new();
        let card = Rect::new(0.0, 0.0, 600.0, 700.0);
        let draw = |unfolded: &HashSet<(String, u32)>, foldable: bool| {
            let mut ui = ui_at(Vec2::ZERO, false);
            let d = Diffs { files: &files, folder: Path::new("C:\\work"), accepted: None, split: false, notes: &[], commenting: None, unfolded, texts: &texts, whose: &|_| None, foldable: &[foldable], empty: "", slots: None };
            diffs(&mut ui, &d, &mut Scroll::default(), card, 0.0);
            ui.access.iter().filter(|a| a.key.starts_with("fold:")).map(|a| a.label.clone()).collect::<Vec<_>>()
        };
        assert_eq!(draw(&unfolded, true), ["Show 9 unmodified lines", "Show 8 unmodified lines"], "before the hunk, and after it to the end of the file");
        assert!(draw(&unfolded, false).is_empty(), "a fold that cannot open is not a button");
        unfolded.insert((files[0].0.to_string(), 1));
        assert_eq!(draw(&unfolded, true), ["Hide 9 unmodified lines", "Show 8 unmodified lines"], "an opened run can fold again");
        let mut ui = Ui::new();
        let mut tall = |unfolded: &HashSet<(String, u32)>| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.05);
            let d = Diffs { files: &files, folder: Path::new("C:\\work"), accepted: None, split: false, notes: &[], commenting: None, unfolded, texts: &texts, whose: &|_| None, foldable: &[true], empty: "", slots: None };
            let mut scroll = Scroll::default();
            diffs(&mut ui, &d, &mut scroll, card, 0.0);
            scroll.content
        };
        let shut = tall(&HashSet::new());
        let (opening, more) = (tall(&unfolded), tall(&unfolded));
        let open = (0..20).map(|_| tall(&unfolded)).last().unwrap();
        assert!(shut < opening && opening < more && more < open, "the lines fold open over a few frames: {shut} {opening} {more} {open}");
        assert!(tall(&HashSet::new()) > shut, "and fold shut the same way");
    }

    #[test]
    fn numbers_read_short() {
        assert_eq!([950, 12_340, 999_960, 2_500_000, 999_960_000, 1_240_000_000, 999_960_000_000, 3_400_000_000_000].map(count), ["950", "12.3k", "1.0M", "2.5M", "1.0B", "1.2B", "1.0T", "3.4T"]);
        assert_eq!([42_000, 65_000, 3_725_000, 97_200_000].map(duration), ["42s", "1m05s", "1h02m", "1d03h"]);
        assert_eq!((plural(1, "file").as_str(), plural(3, "file").as_str()), ("1 file", "3 files"));
        assert_eq!(short("first line\nsecond", 40), "first line");
        assert_eq!(short("abcdefgh", 5), "abcd…");
        assert_eq!(middle("cargo test --workspace", 11), "cargo…space");
        assert_eq!(middle("ls", 11), "ls");
        assert_eq!(target(&json!({"command": "cd x\n  cargo test", "description": "Run"})).as_deref(), Some("cd x ↵ cargo test"));
        assert_eq!(target(&json!({"file_path": "C:\\w\\a.rs"})).as_deref(), Some("C:\\w\\a.rs"));
        assert_eq!(target(&json!({})), None);
    }

    #[test]
    fn the_tool_count_says_how_often_each_tool_ran() {
        let calls = |tool: &str, n: usize| (0..n).map(|_| AgentEvent::Step(crate::agents::Step { tool: tool.into(), ..Default::default() })).collect::<Vec<_>>();
        let store = agent([calls("Read", 1), calls("Bash", 3), calls("mcp__nova__time_left", 2)].concat());
        let a = store.get("a").unwrap();
        assert_eq!(tool_table(a), "Bash\t3\ntime_left (nova)\t2\nRead\t1");
        let mut ui = ui_at(Vec2::ZERO, false);
        stats(&mut ui, a, &Touched::of(a), Rect::new(0.0, 0.0, 900.0, 20.0), 0, None, [false; 2], None, None);
        assert_eq!(ui.access.iter().find(|n| n.key == "tool-counts").unwrap().label, "Tool calls: Bash 3, time_left (nova) 2, Read 1");
        let many = agent((0..15).flat_map(|i| calls(&format!("T{i:02}"), 1)).collect());
        let table = tool_table(many.get("a").unwrap());
        assert!(table.lines().count() == 13 && table.ends_with("Other tools\t3"), "{table}");
    }

    #[test]
    fn a_retry_shows_only_while_it_counts_down() {
        let store = agent(vec![AgentEvent::Status(Status::Working), AgentEvent::Retry { attempt: 1, max: 10, at: 105, error: "server_error".into() }]);
        let said = |now| {
            let mut ui = ui_at(Vec2::ZERO, false);
            stats(&mut ui, store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), Rect::new(0.0, 0.0, 900.0, 20.0), now, None, [false; 2], None, None);
            ui.access.iter().find(|n| n.key == "stats").unwrap().label.clone()
        };
        assert!(said(100).starts_with("API error, retry 1 of 10 in 5s"));
        assert!(!said(105).contains("retry") && !said(160).contains("retry"), "once the retry is sent the agent is just working");
    }

    #[test]
    fn cost_and_times_show_only_when_you_rest_on_the_tokens_and_the_last_time() {
        let said = |user, at| AgentEvent::Text(Message { user, at, text: "x".into(), ..Default::default() });
        let mut store = agent(vec![said(true, 1000), said(false, 4000), AgentEvent::TurnEnd { duration_ms: 3_000_000, windows: Vec::new(), error: false }]);
        let look = |store: &Store, key: &str, left, cost| {
            let a = store.get("a").unwrap();
            let mut ui = ui_at(Vec2::ZERO, false);
            let draw = |ui: &mut Ui| stats(ui, a, &Touched::of(a), Rect::new(0.0, 0.0, 900.0, 20.0), 5000, None, [false; 2], left, cost).0;
            let wide = draw(&mut ui);
            let label = |ui: &Ui, key: &str| ui.access.iter().find(|n| n.key == key).map(|n| (n.label.clone(), n.rect));
            let line = label(&ui, "stats").unwrap().0;
            let tip = label(&ui, key).and_then(|(_, r)| {
                let mut ui = ui_at(Vec2::new(r.x + r.w * 0.5, 10.0), false);
                draw(&mut ui);
                ui.hint.take().map(|h| h.1)
            });
            (wide, line, tip)
        };
        let (wide, line, tip) = look(&store, "times", None, None);
        assert_eq!(tip.as_deref(), Some("Time spent\t50m00s"));
        assert!(look(&store, "cost", None, None).2.is_none());
        let (with, same, tip) = look(&store, "times", Some((1500, 4820)), Some(0.42));
        assert_eq!((with, &same), (wide, &line), "neither number is in the line");
        assert_eq!(tip.as_deref(), Some("Time left\t~25m\nUpdated\t3m ago\nTime spent\t50m00s"));
        assert!(look(&store, "cost", None, Some(0.42)).2.unwrap().starts_with("~$0.42. An estimate at API prices"));
        for e in [said(true, 4400), AgentEvent::Status(Status::Working)] {
            store.apply("a", e);
        }
        assert_eq!(look(&store, "times", None, None).2.as_deref(), Some("Time spent\t1h00m"), "the turn under way counts too");
    }

    #[test]
    fn permission_buttons_answer() {
        let p = Permission { request_id: "r".into(), tool: "Write".into(), description: "hello.txt".into(), input: json!({}), tool_use: String::new(), suggestions: Default::default() };
        let mut ui = ui_at(Vec2::ZERO, false);
        let row = Rect::new(100.0, 100.0, 400.0, ask_height(&ui, &p));
        let y = row.y + row.h - 20.0;
        permission(&mut ui, &p, row, None, KEYS, &mut false);
        let x_of = |key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect.x + a.rect.w * 0.5).unwrap();
        let (allow, deny) = (x_of("allow"), x_of("deny"));
        assert!(deny < allow && allow < 500.0);
        let click = |x: f32, pressed| permission(&mut ui_at(Vec2::new(x, y), pressed), &p, row, None, KEYS, &mut false);
        assert_eq!(click(deny, true), Some(false));
        assert_eq!(click(allow, true), Some(true));
        assert_eq!(click(deny, false), None);
        assert_eq!(click(150.0, true), None);
        let busy = permission(&mut ui_at(Vec2::new(deny, y), true), &p, row, Some((true, 0.5)), KEYS, &mut false);
        assert_eq!(busy, None, "no second answer while one is animating");
    }

    #[test]
    fn hovering_a_tool_call_says_when_it_ran() {
        let line = json!({"type": "assistant", "timestamp": "2026-12-09T10:00:00Z", "message": {"content": [{"type": "tool_use", "id": "t", "name": "Read", "input": {"file_path": "main.rs"}}]}});
        let mut store = agent(Vec::new());
        store.apply_line("a", &line);
        let a = store.get("a").unwrap();
        let mut ui = ui_at(Vec2::new(20.0, 10.0), false);
        history(&mut ui, a, &Touched::of(a), 1, false, a.steps[0].at + 90, &mut Scroll::default(), &mut HashSet::new(), &mut None, Rect::new(0.0, 0.0, 400.0, 200.0), 0.0, None);
        assert!(a.steps[0].at > 0, "the transcript's time");
        assert_eq!(ui.hint.take().map(|h| h.1).as_deref(), Some("1m ago"));
    }

    #[test]
    fn tool_calls_sit_under_the_message_they_followed_and_older_ones_fold() {
        let step = |n: usize| AgentEvent::Step(Step { tool: "Bash".into(), arg: format!("run {n}"), id: format!("t{n}"), at: NOW - 90, ..Default::default() });
        let said = |user, text: &str| AgentEvent::Text(Message { user, text: text.into(), ..Default::default() });
        let mut events = vec![step(0), said(true, "go")];
        events.extend((1..6).map(step));
        events.extend([said(false, "done"), AgentEvent::Step(Step { tool: "Read".into(), arg: "a very long path ".repeat(20), id: "long".into(), ..Default::default() })]);
        let store = agent(events);
        let a = store.get("a").unwrap();
        let view = Rect::new(0.0, 0.0, 500.0, 700.0);
        let (mut ui, mut open) = (ui_at(Vec2::ZERO, false), HashSet::new());
        let mut draw = |click: Option<&str>, merged: bool| {
            let at = click.map(|key| ui.access.iter().find(|n| n.key == key).map(|n| Vec2::new(n.rect.x + 4.0, n.rect.y + 4.0)).unwrap_or_else(|| panic!("{key} is not on screen")));
            let mut scroll = Scroll::default();
            for press in std::iter::once(at).chain((0..40).map(|_| None)) {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                (ui.input.cursor, ui.input.pressed) = (press, press.is_some());
                history(&mut ui, a, &Touched::of(a), 0, merged, NOW, &mut scroll, &mut open, &mut None, view, 0.0, None);
            }
            let mut rows: Vec<(f32, String)> = ui.access.iter().filter(|n| ["row:", "step:", "run:"].iter().any(|k| n.key.starts_with(k))).map(|n| (n.rect.y, n.label.chars().take(12).collect())).collect();
            rows.sort_by(|a, b| a.0.total_cmp(&b.0));
            (rows.into_iter().map(|r| r.1).collect::<Vec<_>>(), scroll.content)
        };
        assert_eq!(draw(None, false).0, ["You: go", "done"], "off, the calls keep their own tab");
        let (rows, shut) = draw(None, true);
        assert_eq!(rows, ["Bash run 0", "You: go", "Show 2 earli", "Bash run 3", "Bash run 4", "Bash run 5", "done", "Read a very "]);
        let (rows, tall) = draw(Some("run:1"), true);
        assert_eq!(rows[2..6], ["Hide 2 earli", "Bash run 1", "Bash run 2", "Bash run 3"]);
        assert!(tall > shut);
        assert!(draw(Some("step:6"), true).1 > tall, "a cut call opens to all of its text");
        assert_eq!(draw(Some("step:6"), true).1, tall, "and closes again");
    }

    #[test]
    fn the_copy_button_holds_still_over_one_of_two_equal_notes() {
        let note = || AgentEvent::Text(Message { text: "**Hook changed** `Bash` before it ran".into(), note: true, ..Default::default() });
        let store = agent(vec![note(), AgentEvent::Text(Message { text: "between".into(), ..Default::default() }), note()]);
        let a = store.get("a").unwrap();
        let (mut ui, mut scroll) = (ui_at(Vec2::ZERO, false), Scroll::default());
        let mut draw = |cursor| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            ui.input.cursor = cursor;
            history(&mut ui, a, &Touched::of(a), 0, false, NOW, &mut scroll, &mut HashSet::new(), &mut None, Rect::new(0.0, 0.0, 500.0, 400.0), 0.0, None);
            let find = |k: &str| ui.access.iter().find(|n| n.key == k).map(|n| n.rect);
            let ink = |k: &str| find(k).and_then(|r| ui.quads.iter().find(|q| q.color == FLOAT && q.rect == [r.x, r.y, r.w, r.h])).map(|q| q.params[3]);
            (find("row:0"), ink("copy:0"), ink("copy:2"))
        };
        let row = draw(None).0.unwrap();
        let over = Some(Vec2::new(row.x + 20.0, row.y + row.h * 0.5));
        (0..30).for_each(|_| _ = draw(over));
        let (_, own, other) = draw(over);
        assert_eq!((own, other), (Some(1.0), None), "the note under the pointer has its button in full, the other has none");
    }

    #[test]
    fn what_happened_between_two_messages_folds_away_while_the_messages_and_a_compaction_stay() {
        let said = |user, thinking, marker, text: &str| AgentEvent::Text(Message { user, thinking, marker, text: text.into(), ..Default::default() });
        let step = |n: usize| AgentEvent::Step(Step { tool: "Bash".into(), arg: format!("run {n}"), id: format!("t{n}"), ..Default::default() });
        let mut events = vec![said(true, false, false, "go"), said(false, true, false, "hmm"), step(0), AgentEvent::Text(Message { text: "**Hook changed** `Bash` before it ran".into(), note: true, ..Default::default() }), step(1), said(false, true, false, "so"), step(2), said(false, false, true, "Compacted"), step(3), said(false, false, false, "done")];
        events.extend((0..30).map(|n| said(false, false, false, &format!("line {n}"))));
        let store = agent(events);
        let a = store.get("a").unwrap();
        let (mut ui, mut open, mut scroll) = (ui_at(Vec2::ZERO, false), HashSet::new(), Scroll { pos: 9999.0, target: 9999.0, ..Default::default() });
        let view = Rect::new(0.0, 0.0, 500.0, 400.0);
        let mut draw = |click: Option<Vec2>, open: &mut HashSet<u64>, mark| {
            for press in std::iter::once(click).chain((0..60).map(|_| None)) {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                (ui.input.cursor, ui.input.pressed) = (press, press.is_some());
                history(&mut ui, a, &Touched::of(a), 0, true, NOW, &mut scroll, open, &mut None, view, 0.0, mark);
            }
            let mut keys: Vec<(f32, String, String)> = ui.access.iter().map(|n| (n.rect.y, n.key.clone(), n.label.clone())).collect();
            keys.sort_by(|a, b| a.0.total_cmp(&b.0));
            (keys, scroll.pos, scroll.content)
        };
        let has = |keys: &[(f32, String, String)], k: &str| keys.iter().any(|n| n.1 == k);
        let (all, _, tall) = draw(None, &mut open, None);
        let head = all.iter().find(|n| n.1.starts_with("stretch:")).cloned().unwrap();
        assert_eq!((head.1.as_str(), head.2.as_str()), ("stretch:1", "Hide 2 thoughts, 1 hook note, 3 tool calls"));
        assert!(has(&all, "row:1") && has(&all, "step:0") && has(&all, "step:2") && has(&all, "step:3"));
        assert_eq!(all.iter().filter(|n| n.1.starts_with("stretch:")).count(), 1, "a single call needs no line of its own");

        let (shut, _, short) = draw(Some(Vec2::new(20.0, head.0 + 8.0)), &mut open, None);
        assert!(short < tall && !has(&shut, "row:1") && !has(&shut, "row:2") && !has(&shut, "step:0") && !has(&shut, "step:2"), "a hook's note folds with the calls around it");
        assert!(has(&shut, "row:0") && has(&shut, "row:4") && has(&shut, "step:3"), "the messages and the compaction stay");
        let now = shut.iter().find(|n| n.1 == "stretch:1").unwrap();
        assert_eq!((now.0, now.2.as_str()), (head.0, "Show 2 thoughts, 1 hook note, 3 tool calls"), "the line stays under the pointer");

        let (found, ..) = draw(None, &mut open, Some((1, 0, true)));
        assert!(has(&found, "row:1"), "a search match inside opens it again");
    }

    #[test]
    fn a_long_prompt_starts_short_and_opens_on_a_click_or_a_search_match() {
        let said = |user, text: &str| AgentEvent::Text(Message { user, text: text.into(), ..Default::default() });
        let long = (0..40).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        let few = (0..10).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        let store = agent(vec![said(true, &long), said(false, &long), said(true, &few)]);
        let a = store.get("a").unwrap();
        let (mut ui, mut open) = (ui_at(Vec2::ZERO, false), HashSet::new());
        let mut draw = |click: bool, open: &mut HashSet<u64>, mark| {
            let at = click.then(|| ui.access.iter().find(|n| n.key == "prompt:0").map(|n| Vec2::new(n.rect.x + 4.0, n.rect.y + 4.0)).expect("the button is on screen"));
            let mut scroll = Scroll::default();
            for press in std::iter::once(at).chain((0..60).map(|_| None)) {
                ui.begin(Vec2::new(1280.0, 3000.0), 1.0, 0.016);
                (ui.input.cursor, ui.input.pressed) = (press, press.is_some());
                history(&mut ui, a, &Touched::of(a), 0, true, NOW, &mut scroll, open, &mut None, Rect::new(0.0, 0.0, 500.0, 2800.0), 0.0, mark);
            }
            let buttons: Vec<(String, String)> = ui.access.iter().filter(|n| n.key.starts_with("prompt:")).map(|n| (n.key.clone(), n.label.clone())).collect();
            (buttons, scroll.content)
        };
        let (shut, short) = draw(false, &mut open, None);
        assert_eq!(shut, [("prompt:0".to_string(), "Show the whole message".to_string())], "only the long prompt folds, not the reply or a prompt a little over the limit");
        let (_, whole) = draw(true, &mut open, None);
        assert_eq!(whole - short, 32.0 * (13.0 * LINE).round(), "a click shows the other 32 lines");
        assert_eq!(draw(true, &mut open, None).1, short, "and a second one folds it");
        assert_eq!(draw(false, &mut open, Some((0, 0, true))).1, whole, "a search match opens it");
    }

    #[test]
    fn a_reader_scrolled_up_stays_put_while_the_agent_writes_and_one_at_the_end_follows() {
        let said = |text: &str| AgentEvent::Text(Message { text: text.into(), ..Default::default() });
        let mut store = agent((0..40).map(|n| said(&format!("line {n}"))).collect());
        let view = Rect::new(0.0, 0.0, 500.0, 300.0);
        let (mut ui, mut open) = (ui_at(Vec2::ZERO, false), HashSet::new());
        let mut draw = |store: &Store, scroll: &mut Scroll| {
            for _ in 0..60 {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                history(&mut ui, store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), 0, true, NOW, scroll, &mut open, &mut None, view, 0.0, None);
            }
            ui.access.iter().filter(|n| n.key.starts_with("row:") && n.rect.h > 10.0).map(|n| (n.label.clone(), n.rect.y.round())).collect::<Vec<_>>()
        };
        let (mut up, mut end) = (Scroll { pos: 400.0, target: 400.0, ..Default::default() }, Scroll::default());
        let (before, _) = (draw(&store, &mut up), draw(&store, &mut end));
        store.apply("a", AgentEvent::Status(Status::Working));
        for n in 0..5 {
            store.apply("a", AgentEvent::Step(Step { tool: "Bash".into(), arg: format!("run {n}"), id: format!("t{n}"), ..Default::default() }));
            store.apply("a", said(&format!("new {n}\n\nwith more lines")));
            assert_eq!(draw(&store, &mut up), before, "the rows being read do not move");
        }
        assert!(up.pos > 400.0 && end.pos == 0.0);
        assert!(draw(&store, &mut end).iter().any(|r| r.0.starts_with("new 4")), "at the end the newest message shows");
    }

    #[test]
    fn with_expanding_off_everything_between_messages_starts_as_one_row_and_a_row_opened_by_hand_stays_open() {
        let said = |thinking, text: &str| AgentEvent::Text(Message { thinking, text: text.into(), ..Default::default() });
        let step = |n: usize| AgentEvent::Step(Step { tool: "Bash".into(), arg: format!("run {n}"), id: format!("t{n}"), ..Default::default() });
        let mut store = agent(vec![said(false, "first"), said(true, "hmm"), step(0), said(false, "second"), step(1)]);
        let (mut ui, mut open, view) = (ui_at(Vec2::ZERO, false), HashSet::new(), Rect::new(0.0, 0.0, 500.0, 700.0));
        ui.steps_shut = true;
        let mut draw = |store: &Store, shut: bool, click: Option<&str>| {
            let at = click.map(|l| ui.access.iter().find(|n| n.label == l).unwrap_or_else(|| panic!("no {l}")).rect);
            ui.steps_shut = shut;
            for press in std::iter::once(at.map(|r| Vec2::new(r.x + 4.0, r.y + 4.0))).chain((0..60).map(|_| None)) {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                (ui.input.cursor, ui.input.pressed) = (press, press.is_some());
                let a = store.get("a").unwrap();
                history(&mut ui, a, &Touched::of(a), 0, true, NOW, &mut Scroll::default(), &mut open, &mut None, view, 0.0, None);
            }
            let heads: Vec<String> = ui.access.iter().filter(|n| n.key.starts_with("stretch:")).map(|n| n.label.clone()).collect();
            (heads, ui.access.iter().filter(|n| n.key.starts_with("step:")).count())
        };
        let (one, two) = ("Show 1 thought, 1 tool call", "Show 1 tool call");
        assert_eq!(draw(&store, true, None), (vec![one.into(), two.into()], 0), "a single call folds too");
        assert_eq!(draw(&store, true, Some(two)), (vec![one.into(), "Hide 1 tool call".into()], 1));
        store.apply("a", step(2));
        store.apply("a", said(false, "third"));
        store.apply("a", step(3));
        assert_eq!(draw(&store, true, None), (vec![one.into(), "Hide 2 tool calls".into(), two.into()], 2), "the row opened by hand stays open, a new one starts shut");
        assert_eq!(draw(&store, false, None), (vec!["Hide 1 thought, 1 tool call".into(), "Hide 2 tool calls".into()], 4), "the switch reaches an open chat at once");
        draw(&store, false, Some("Hide 2 tool calls"));
        assert_eq!(draw(&store, true, None).0[1], "Show 2 tool calls", "one shut by hand stays shut");
    }

    #[test]
    fn card_stays_inside_the_window_and_asks_only_when_pending() {
        let p = Permission { request_id: "r".into(), tool: "Write".into(), description: "hello.txt".into(), input: json!({}), tool_use: String::new(), suggestions: Default::default() };
        let store = agent(vec![AgentEvent::Step(Step { tool: "Read".into(), arg: "main.rs".into(), ..Default::default() })]);
        let mut ui = ui_at(Vec2::new(1270.0, 790.0), true);
        let (rect, answer) = card(&mut ui, store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), 2, Vec2::new(1270.0, 790.0), None, KEYS, &mut false);
        assert!(rect.x + rect.w <= 1280.0 && rect.y + rect.h <= 800.0);
        assert_eq!(answer, None);

        let store = agent(vec![AgentEvent::Permission(Some(p))]);
        let (asking, _) = card(&mut ui, store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), 0, Vec2::new(100.0, 100.0), None, KEYS, &mut false);
        let deny = ui.access.iter().rev().find(|n| n.key == "deny").map(|n| Vec2::new(n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5)).unwrap();
        assert!(asking.contains(deny));
        let (_, answer) = card(&mut ui_at(deny, true), store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), 0, Vec2::new(100.0, 100.0), None, KEYS, &mut false);
        assert_eq!(answer, Some(false));
    }

    #[test]
    fn closed_tool_calls_are_as_tall_unmeasured_as_drawn() {
        let mut ui = Ui::new();
        let steps: Vec<Step> = (0..7).map(|n| Step { tool: "Bash".into(), arg: format!("run {n} ").repeat(40), id: format!("t{n}"), detail: "why".into(), ..Default::default() }).collect();
        let mut open = HashSet::new();
        for (len, shown) in [(2, false), (7, false), (7, true)] {
            let part: Vec<(usize, &Step)> = steps[..len].iter().enumerate().collect();
            for _ in 0..3 {
                ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.05);
                if shown {
                    open.insert(9);
                }
                let (at, mut folds) = (Rect::new(0.0, 0.0, 600.0, 0.0), Keyed::default());
                let quick = tool_run(&mut ui, Path::new("."), &part, 9, &mut open, &mut folds, at, None, 0);
                let drawn = tool_run(&mut ui, Path::new("."), &part, 9, &mut open, &mut folds, at, Some(Rect::new(0.0, 0.0, 800.0, 600.0)), 0);
                assert!((quick - drawn).abs() < 0.01 && quick > 0.0, "{len} {shown}: {quick} vs {drawn}");
                ui.end();
            }
        }
    }

    #[test]
    fn labels_hide_behind_nearer_ones_and_history_draws_every_tab() {
        let mut ui = ui_at(Vec2::ZERO, false);
        let tip = |depth| Tip { id: "a".into(), pos: Vec2::new(300.0, 300.0), depth, fade: 1.0, title: "Fix the bar".into(), mode: "", status: Status::Waiting, selected: false, sub: false, hover: false, folder: Path::new("C:/work/halo") };
        let folders = vec![(Vec2::new(320.0, 300.0), "nova".to_string()), (Vec2::new(900.0, 500.0), "halo".to_string())];
        assert_eq!(labels(&mut ui, vec![tip(9.0), tip(4.0)], folders).len(), 1, "only the label that shows can be clicked");
        assert_eq!(ui.texts.len(), 4 * 25, "one title, one status and the folder label that is clear of them with the count of the label it lost, each over a 24-copy halo");

        let mut ui = ui_at(Vec2::ZERO, false);
        let mut fast = tip(9.0);
        fast.mode = crate::ui::bar::mode_icon("fast");
        let wide = labels(&mut ui, vec![fast], Vec::new())[0].0.w;
        assert_eq!(ui.texts.len(), 3 * 25, "a chat started in a work mode shows that mode's icon between its title and its status");
        let mut ui = ui_at(Vec2::ZERO, false);
        assert!(labels(&mut ui, vec![tip(9.0)], Vec::new())[0].0.w < wide, "and its label is that much wider");

        let mut ui = ui_at(Vec2::ZERO, false);
        let mut urgent = tip(9.0);
        (urgent.id, urgent.status) = ("urgent", Status::NeedsPermission);
        let mut busy = tip(1.0);
        (busy.id, busy.status) = ("busy", Status::Working);
        let mut child = tip(0.0);
        (child.id, child.status, child.sub) = ("child", Status::Done, true);
        assert_eq!(labels(&mut ui, vec![child, busy, urgent], Vec::new()).iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["urgent"], "the agent that needs you keeps its label over a nearer one");

        let said = |user, text: &str| AgentEvent::Text(Message { user, text: text.into(), thinking: false, id: None, ..Default::default() });
        let thought = AgentEvent::Text(Message { user: false, text: "hmm".into(), thinking: true, id: None, ..Default::default() });
        let store = agent(vec![said(true, "hi"), said(false, "hello"), thought, AgentEvent::File { path: "C:\\work\\src\\a.rs".into(), added: 3, removed: 1, hunks: Vec::new() }]);
        let view = Rect::new(0.0, 0.0, 400.0, 200.0);
        assert_eq!([40.0, 41.0, 61.0, 81.0].map(|pct| context_color(pct, DIM)), [DIM, TEXT, AMBER, RED]);
        let a = store.get("a").unwrap();
        let last = a.messages.back().unwrap().at;
        let parts = |full, calls, later, ci| join(&stat_parts(a, stat_nums(a, &Touched::of(a)), full, calls, last + later, ci));
        assert_eq!(parts(true, true, 15, None), "0% 0 15s ago 0 Opus 5.5 +3 −1 1");
        assert_eq!(parts(false, true, 200, None), "0% 0 3m ago 0 +3 −1 1");
        assert_eq!(parts(false, false, 7300, Some(crate::agents::git::Ci::Passing)), "0% 0 2h ago passing CI +3 −1 1");
        assert_ne!(ci_label(crate::agents::git::Ci::Failing, true).1, ci_label(crate::agents::git::Ci::Failing, false).1);
        assert_ne!(ci_label(crate::agents::git::Ci::Failing, false).1, RED);
        assert_eq!(join(&state_parts(a, DIM, 0.0, 0)), a.status.label(), "values nothing has reported yet are left out");
        assert_eq!([0, 999, 1000, 395_400, 999_600, 3_540_000, 55_200_000, 1_240_000_000].map(compact), ["0", "999", "1K", "395K", "1M", "3.5M", "55M", "1.2B"]);
        let mut counting = ui_at(Vec2::ZERO, false);
        counting.dt = 0.5;
        assert_eq!((counting.count("n", 100.0), counting.counting()), (100.0, false), "a number starts at its value");
        let mid = counting.count("n", 200.0);
        assert!(mid > 150.0 && mid < 200.0 && counting.counting(), "a change counts up, fast first: {mid}");
        assert_eq!((counting.count("n", 200.0), counting.counting()), (200.0, false));
        assert_eq!((ago(59).as_str(), ago(60).as_str(), ago(86_399).as_str(), ago(200_000).as_str()), ("59s", "1m", "23h", "2d"));
        let mut open = HashSet::new();
        for (tab, drawn, filled) in [(0, 9, 3), (1, 2, 1), (2, 3, 1)] {
            let (before, quads) = (ui.texts.len(), ui.quads.len());
            history(&mut ui, store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), tab, false, NOW, &mut Scroll::default(), &mut open, &mut None, view, 0.0, None);
            assert_eq!(ui.texts.len() - before, drawn, "tab {tab}");
            assert_eq!(ui.quads.len() - quads, filled, "one inner card for the whole section, the line beside the file change and the tint behind what you said");
        }
    }

    #[test]
    fn a_subagent_s_message_is_a_row_on_the_same_line_as_the_calls_around_it() {
        let step = |n: usize| AgentEvent::Step(Step { tool: "Bash".into(), arg: format!("run {n}"), id: format!("t{n}"), ..Default::default() });
        let told = |by, text: &str| AgentEvent::Text(Message { user: true, by, text: text.into(), ..Default::default() });
        let store = agent(vec![step(0), told(By::Subagent, "found it\nin two places"), step(1), told(By::Task, "Background task: done"), step(2)]);
        let (a, view) = (store.get("a").unwrap(), Rect::new(0.0, 0.0, 500.0, 700.0));
        let (mut ui, mut open) = (ui_at(Vec2::ZERO, false), HashSet::new());
        let mut draw = |press: Option<Vec2>| {
            for press in std::iter::once(press).chain((0..40).map(|_| None)) {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                (ui.input.cursor, ui.input.pressed) = (press, press.is_some());
                history(&mut ui, a, &Touched::of(a), 0, true, NOW, &mut Scroll::default(), &mut open, &mut None, view, 0.0, None);
            }
            ["step:0", "row:0", "step:1", "row:1", "step:2"].map(|k| ui.access.iter().find(|n| n.key == k).map(|n| n.rect.y).unwrap_or_else(|| panic!("{k} is not on screen")))
        };
        let shut = draw(None);
        let steps: Vec<f32> = shut.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(steps.iter().all(|s| (s - steps[0]).abs() < 0.01), "one even run of rows: {shut:?}");
        let opened = draw(Some(Vec2::new(40.0, shut[1] + 4.0)));
        assert!(opened[2] > shut[2] && opened[1] == shut[1], "a click opens the whole text");
        assert_eq!(draw(Some(Vec2::new(20.0, shut[3] + (opened[3] - shut[3]) + 4.0))), opened, "a short one has nothing to open");
    }

    #[test]
    fn thinking_opens_from_its_label_and_shows_its_text_below() {
        let store = agent(vec![AgentEvent::Text(Message { user: false, text: "plan it".into(), thinking: true, id: None, ..Default::default() })]);
        let (a, view) = (store.get("a").unwrap(), Rect::new(0.0, 0.0, 400.0, 200.0));
        let mut open = HashSet::new();
        let mut ui = ui_at(Vec2::new(300.0, 18.0), true);
        history(&mut ui, a, &Touched::of(a), 0, false, NOW, &mut Scroll::default(), &mut open, &mut None, view, 0.0, None);
        assert!(open.is_empty(), "a click past the label leaves it closed");
        let button = ui.access.iter().find(|n| n.key == "thinking:0").map(|n| n.rect).expect("the label is a button");
        assert!(button.w < 120.0, "the button hugs the label, so its tip sits above the text");
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(button.x + 4.0, button.y + 4.0)), true);
        history(&mut ui, a, &Touched::of(a), 0, false, NOW, &mut Scroll::default(), &mut open, &mut None, view, 0.0, None);
        assert_eq!(open.len(), 1);
    }

    #[test]
    fn a_working_chat_ends_with_a_line_that_says_what_it_is_doing_and_an_unread_prompt_is_dim() {
        let mut store = agent(vec![AgentEvent::Text(Message { user: true, text: "hi".into(), id: Some("u1".into()), unread: true, ..Default::default() })]);
        let view = Rect::new(0.0, 0.0, 400.0, 200.0);
        let draw = |store: &Store| {
            let mut ui = ui_at(Vec2::ZERO, false);
            for _ in 0..40 {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                history(&mut ui, store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), 0, false, NOW, &mut Scroll::default(), &mut HashSet::new(), &mut None, view, 0.0, None);
            }
            ui
        };
        let node = |ui: &Ui, key: &str| ui.access.iter().find(|n| n.key == key).map(|n| (n.label.clone(), n.rect));
        assert_eq!(node(&draw(&store), "activity"), None, "an idle chat has no such line");
        store.apply("a", AgentEvent::Status(Status::Working));
        store.apply("a", AgentEvent::Doing("Sending your prompt".into()));
        let ui = draw(&store);
        let (prompt, line) = (node(&ui, "row:0").unwrap(), node(&ui, "activity").unwrap());
        assert!(line.0.starts_with("Sending your prompt · ") && line.1.y >= prompt.1.y + prompt.1.h, "the line sits under the prompt: {line:?}");
        assert!(prompt.0.starts_with("You, not read yet"));
        let said = |ui: &Ui| ui.texts.iter().min_by(|a, b| a.pos.y.total_cmp(&b.pos.y)).map(|t| t.color);
        assert_eq!(said(&ui), Some(DIM));
        let orb_right = ui.quads[1..].iter().map(|q| q.rect[0] + q.rect[2]).fold(0.0, f32::max);
        let words = ui.texts.iter().max_by(|a, b| a.pos.y.total_cmp(&b.pos.y)).map(|t| t.pos).unwrap();
        assert!(ui.quads.len() > 1 && orb_right <= words.x && words.y > prompt.1.y, "the orb leads the line, not the prompt");
        store.apply("a", AgentEvent::Read(vec!["u1".into()]));
        store.apply("a", AgentEvent::Doing("Thinking".into()));
        let ui = draw(&store);
        assert_eq!(said(&ui), Some(TEXT), "once the model has the prompt it is drawn as usual");
        assert!(node(&ui, "activity").unwrap().0.starts_with("Thinking · "));
        store.apply("a", AgentEvent::Status(Status::Waiting));
        assert_eq!(store.get("a").unwrap().doing, "", "the turn's end clears it");
    }

    #[test]
    fn a_long_tool_name_is_cut_until_its_row_is_opened_and_then_gets_lines_of_its_own() {
        let tool = "mcp__claude-in-chrome__tabs_context_mcp_with_a_long_tail";
        let store = agent(vec![AgentEvent::Text(Message { user: true, text: "go".into(), ..Default::default() }), AgentEvent::Step(Step { tool: tool.into(), arg: "{}".into(), at: NOW, ..Default::default() })]);
        let (a, view) = (store.get("a").unwrap(), Rect::new(0.0, 0.0, 400.0, 300.0));
        let mut ui = ui_at(Vec2::ZERO, false);
        let settle = |ui: &mut Ui, open: &mut HashSet<u64>| {
            let mut scroll = Scroll::default();
            for _ in 0..40 {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                history(ui, a, &Touched::of(a), 0, true, NOW, &mut scroll, open, &mut None, view, 0.0, None);
            }
            scroll.content
        };
        let mut open = HashSet::new();
        let closed = settle(&mut ui, &mut open);
        let row = ui.access.iter().find(|n| n.key == "step:0").map(|n| (n.role, n.rect)).unwrap();
        assert_eq!(row.0, accesskit::Role::Button, "a cut name alone lets the row open");
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(row.1.x + 20.0, row.1.y + 6.0)), true);
        history(&mut ui, a, &Touched::of(a), 0, true, NOW, &mut Scroll::default(), &mut open, &mut None, view, 0.0, None);
        assert_eq!(open.len(), 1);
        ui.input.cursor = None;
        let opened = settle(&mut ui, &mut open);
        let name = ui.wrapped_height(tool, 13.0, 300.0);
        assert!(opened >= closed + name - 1.0, "the opened row grows by the whole name: {closed} to {opened}, name {name}");
    }

    #[test]
    fn hovering_a_sent_message_offers_a_rewind_to_before_it() {
        let store = agent(vec![AgentEvent::Text(Message { user: true, text: "hi".into(), thinking: false, id: Some("u1".into()), ..Default::default() })]);
        let (a, view) = (store.get("a").unwrap(), Rect::new(0.0, 0.0, 400.0, 200.0));
        let mut ui = ui_at(Vec2::new(40.0, 18.0), false);
        let draw = |ui: &mut Ui| history(ui, a, &Touched::of(a), 0, false, NOW, &mut Scroll::default(), &mut HashSet::new(), &mut None, view, 0.0, None);
        for _ in 0..30 {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            draw(&mut ui);
        }
        let back = ui.access.iter().find(|n| n.key == "rewind:0").map(|n| n.rect).expect("the rewind button shows on hover");
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(back.x + back.w * 0.5, back.y + back.h * 0.5)), true);
        assert_eq!(draw(&mut ui).map(|r| r.0).as_deref(), Some("u1"));
    }

    #[test]
    fn resting_on_a_message_says_how_long_ago_it_was_sent() {
        let store = agent(vec![AgentEvent::Text(Message { user: true, text: "hi".into(), at: NOW - 185, ..Default::default() })]);
        let view = Rect::new(0.0, 0.0, 400.0, 200.0);
        let hint = |store: &Store, cursor| {
            let mut ui = ui_at(cursor, false);
            history(&mut ui, store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), 0, false, NOW, &mut Scroll::default(), &mut HashSet::new(), &mut None, view, 0.0, None);
            ui.hint.take().map(|h| h.1)
        };
        assert_eq!(hint(&store, Vec2::new(40.0, 18.0)).as_deref(), Some("3m ago"));
        assert_eq!(hint(&store, Vec2::new(40.0, 150.0)), None, "only over the message");
    }

    #[test]
    fn pictures_a_tool_sent_back_show_under_the_message_as_three_and_a_count_of_the_rest() {
        let pics: Vec<std::path::PathBuf> = (0..5).map(|k| std::env::temp_dir().join(format!("nova-shot-{k}.png"))).collect();
        let said = ["go", "Looking"].into_iter().enumerate().map(|(i, t)| AgentEvent::Text(Message { user: i == 0, text: t.into(), ..Default::default() }));
        let shot = |n: usize| pics[..n].iter().map(|p| AgentEvent::Shot { call: "t".into(), path: p.clone() });
        let view = Rect::new(0.0, 0.0, 600.0, 600.0);
        let draw = |n: usize, press: Option<Vec2>| {
            let store = agent(said.clone().chain(shot(n)).collect());
            let (mut ui, mut scroll) = (ui_at(press.unwrap_or(Vec2::ZERO), press.is_some()), Scroll::default());
            history(&mut ui, store.get("a").unwrap(), &Touched::of(store.get("a").unwrap()), 0, false, NOW, &mut scroll, &mut HashSet::new(), &mut None, view, 0.0, None);
            (ui, scroll.content)
        };
        let keys = |ui: &Ui, with: &str| ui.access.iter().filter(|n| n.key.starts_with(with)).map(|n| n.rect).collect::<Vec<_>>();
        let (none, plain) = draw(0, None);
        assert!(keys(&none, "attached:").is_empty());
        let (four, tall) = draw(4, None);
        assert_eq!((keys(&four, "attached:").len(), keys(&four, "shots-more:").len(), tall), (4, 0, plain + 96.0 + 8.0 + 17.0 + 8.0), "up to four show whole, in one row under the message and the line that hides them");
        let (five, _) = draw(5, None);
        let (tiles, more) = (keys(&five, "attached:"), keys(&five, "shots-more:"));
        assert_eq!((tiles.len(), more.len()), (3, 1));
        assert!(five.access.iter().any(|n| n.label.starts_with("2 more pictures")) && more[0].x > tiles[2].x && more[0].y == tiles[2].y);
        let (ui, _) = draw(5, Some(Vec2::new(more[0].x + 5.0, more[0].y + 5.0)));
        assert!(ui.viewer.as_ref().is_some_and(|v| v.items.len() == 5 && v.at == 3), "the count opens the first hidden one");
        let (ui, _) = draw(5, Some(Vec2::new(tiles[1].x + 5.0, tiles[1].y + 5.0)));
        assert!(ui.viewer.as_ref().is_some_and(|v| v.at == 1) && ui.link.is_none(), "a click enlarges the picture in Nova");
    }
}
