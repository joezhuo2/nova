use super::bar::{effort_label, model_label};
use super::{AMBER, DIM, Font, LINE, RED, Rect, Scroll, TEXT, Ui};
use crate::agents::{Agent, Permission, Status};
use glam::Vec2;
use std::borrow::Cow;
use std::path::Path;

pub const TABS: [&str; 3] = ["Messages", "Tool calls", "Files"];
const EMPTY: [&str; 3] = ["No messages yet", "No tool calls yet", "No files changed"];
const YOU: [u8; 4] = [255, 196, 150, 255];
const ALLOW: [f32; 4] = [0.2, 0.75, 0.4, 0.28];
const ALLOW_ICON: &str = "\u{E73E}";
const DENY_ICON: &str = "\u{E711}";
const BUBBLE: [f32; 4] = [0.11, 0.11, 0.12, 0.5];
pub const GLOW: [u8; 3] = [255, 176, 96];
const DENY: [f32; 4] = [1.0, 0.3, 0.25, 0.24];
const FOLDER: [u8; 4] = [236, 238, 244, 130];

pub struct Tip {
    pub pos: Vec2,
    pub depth: f32,
    pub title: String,
    pub status: Status,
}

pub fn status_color(status: Status) -> [u8; 4] {
    match status {
        Status::NeedsPermission => AMBER,
        Status::Error => RED,
        Status::Working => TEXT,
        _ => DIM,
    }
}

pub fn short(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    if line.chars().count() <= max {
        return line.into();
    }
    line.chars().take(max - 1).chain(['…']).collect()
}

fn count(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1000..=999_999 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

fn duration(ms: u64) -> String {
    let s = ms / 1000;
    if s < 60 { format!("{s}s") } else { format!("{}m{:02}s", s / 60, s % 60) }
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

pub fn labels(ui: &mut Ui, mut tips: Vec<Tip>, folders: Vec<(Vec2, String)>) {
    tips.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    let (size, gap) = (ui.px(12.0), ui.px(6.0));
    let mut placed: Vec<Rect> = Vec::new();
    for t in tips {
        let title = short(&t.title, 32);
        let status = t.status.label();
        let tw = ui.measure(&title, size, Font::Text);
        let w = tw + gap + ui.measure(status, size, Font::Text);
        let rect = Rect::new(t.pos.x + ui.px(10.0), t.pos.y - size * 0.6, w, (size * LINE).round());
        // shortcut: a label under a nearer label or a panel disappears at once, ease its alpha if the pop is noticed
        if placed.iter().chain(&ui.hits).any(|r| r.overlaps(&rect)) {
            continue;
        }
        ui.text(&title, Vec2::new(rect.x, rect.y), size, [236, 238, 244, 200], Font::Text, None);
        if t.status == Status::Working {
            ui.ripple(&title, Vec2::new(rect.x, rect.y), size, GLOW, Font::Text, 0.0, rect);
        }
        ui.text(status, Vec2::new(rect.x + tw + gap, rect.y), size, status_color(t.status), Font::Text, None);
        placed.push(rect);
    }
    for (pos, name) in folders {
        let w = ui.measure(&name, size, Font::Text);
        let rect = Rect::new((pos.x - w * 0.5).round(), pos.y - size * 0.6, w, (size * LINE).round());
        if !placed.iter().chain(&ui.hits).any(|r| r.overlaps(&rect)) {
            ui.text(&name, Vec2::new(rect.x, rect.y), size, FOLDER, Font::Text, None);
        }
    }
}

fn icon_button(ui: &mut Ui, rect: Rect, icon: &str, color: [f32; 4], press: Option<f32>) -> bool {
    let size = ui.px(13.0);
    let bump = press.map_or(0.0, |t| 1.0 - (2.0 * t - 1.0).powi(2));
    if let Some(t) = press {
        let grow = ui.px(9.0) * t;
        let halo = Rect::new(rect.x - grow, rect.y - grow, rect.w + grow * 2.0, rect.h + grow * 2.0);
        ui.fill(halo, halo.h * 0.5, [color[0], color[1], color[2], color[3] * (1.0 - t)]);
    }
    let shrink = rect.w * 0.09 * bump;
    let body = Rect::new(rect.x + shrink, rect.y + shrink, rect.w - shrink * 2.0, rect.h - shrink * 2.0);
    let alpha = color[3] * if press.is_some() { 1.7 + bump } else if ui.hovered(rect) { 1.7 } else { 1.0 };
    ui.fill(body, body.h * 0.5, [color[0], color[1], color[2], alpha]);
    let w = ui.measure(icon, size, Font::Icon);
    ui.text_in(icon, Rect { x: rect.x + ((rect.w - w) * 0.5).round(), ..rect }, size, TEXT, Font::Icon, None);
    press.is_none() && ui.clicked(rect)
}

/// `pressed` is the answer being animated and its progress; no new click is taken until it ends.
pub fn permission(ui: &mut Ui, p: &Permission, row: Rect, pressed: Option<(bool, f32)>) -> Option<bool> {
    let (side, gap) = (ui.px(30.0), ui.px(8.0));
    let deny = Rect::new(row.x + row.w - side, row.y + ((row.h - side) * 0.5).round(), side, side);
    let allow = Rect { x: deny.x - gap - side, ..deny };
    let ask = format!("Allow {} {}?", p.tool, short(&p.description, 60));
    let clip = Rect { w: allow.x - gap - row.x, ..row };
    ui.text_in(&ask, row, ui.px(13.0), AMBER, Font::Text, Some(clip));
    ui.describe("allow", accesskit::Role::Button, format!("Allow {}", p.tool), allow);
    ui.describe("deny", accesskit::Role::Button, format!("Deny {}", p.tool), deny);
    let press = |allow: bool| pressed.filter(|p| p.0 == allow).map(|p| p.1);
    let allowed = icon_button(ui, allow, ALLOW_ICON, ALLOW, press(true));
    let denied = icon_button(ui, deny, DENY_ICON, DENY, press(false));
    match (pressed, allowed, denied) {
        (None, true, _) => Some(true),
        (None, _, true) => Some(false),
        _ => None,
    }
}

pub fn card(ui: &mut Ui, a: &Agent, subagents: usize, anchor: Vec2, pressed: Option<(bool, f32)>) -> (Rect, Option<bool>) {
    let (size, pad) = (ui.px(13.0), ui.px(12.0));
    let row = (size * LINE).round() + ui.px(3.0);
    let folder = a.folder.file_name().map_or("none".into(), |n| n.to_string_lossy().into_owned());
    let effort = a.effort.as_deref().map_or(String::new(), |e| format!(" · {}", effort_label(e)));
    let state = format!("{} · {:.0}% context · {} tokens · {}", a.status.label(), a.context_pct(), count(a.tokens), duration(a.duration_ms));
    let mut rows = vec![
        (short(&a.title, 60), TEXT),
        (format!("{}{effort} · {folder}", model_label(&a.model)), DIM),
        (state, status_color(a.status)),
    ];
    let (added, removed) = a.files.values().fold((0, 0), |(x, y), f| (x + f.added, y + f.removed));
    let mut work = Vec::new();
    if !a.files.is_empty() {
        work.push(format!("{} +{added} −{removed}", plural(a.files.len(), "file")));
    }
    if subagents > 0 {
        work.push(plural(subagents, "subagent"));
    }
    if !work.is_empty() {
        rows.push((work.join(" · "), DIM));
    }
    let recent = a.steps.len().saturating_sub(5);
    rows.extend(a.steps.iter().skip(recent).map(|s| (format!("{} {}", s.tool, short(&s.arg, 48)), DIM)));

    let font = |i: usize| if i == 0 { Font::Title } else { Font::Text };
    let widest = rows.iter().enumerate().map(|(i, (t, _))| ui.measure(t, size, font(i))).fold(0.0, f32::max);
    let ask = if a.pending_permission.is_some() { ui.px(40.0) } else { 0.0 };
    let w = widest.clamp(ui.px(if ask > 0.0 { 320.0 } else { 220.0 }), ui.px(400.0)) + pad * 2.0;
    let h = rows.len() as f32 * row + pad * 2.0 + ask;
    let rect = Rect::new(anchor.x.min(ui.size.x - w - pad).max(pad), anchor.y.min(ui.size.y - h - pad).max(pad), w, h);
    ui.card(rect, ui.px(9.0), 1.0);
    let inner = Rect::new(rect.x + pad, rect.y, w - pad * 2.0, h);
    for (i, (text, color)) in rows.iter().enumerate() {
        let y = rect.y + pad + i as f32 * row + (row - (size * LINE).round()) * 0.5;
        ui.selectable(text, Vec2::new(inner.x, y), size, *color, font(i), 0.0, Some(inner));
    }
    let asked = Rect::new(inner.x, rect.y + h - pad - ask + ui.px(6.0), inner.w, ask - ui.px(6.0));
    (rect, a.pending_permission.as_ref().and_then(|p| permission(ui, p, asked, pressed)))
}

pub fn history(ui: &mut Ui, a: &Agent, tab: usize, scroll: &mut Scroll, view: Rect) {
    let size = ui.px(13.0);
    let gap = ui.px(if tab == 0 { 10.0 } else { 4.0 });
    let rows: Vec<(Cow<str>, [u8; 4])> = match tab {
        0 => a.messages.iter().map(|m| (Cow::from(m.text.as_str()), if m.user { YOU } else { TEXT })).collect(),
        1 => a.steps.iter().map(|s| (format!("{}  {}", s.tool, s.arg).into(), DIM)).collect(),
        _ => {
            let shown = |path: &str| Path::new(path).strip_prefix(&a.folder).map_or(path.to_string(), |p| p.display().to_string());
            a.files.iter().map(|(path, f)| (format!("+{} −{}  {}", f.added, f.removed, shown(path)).into(), DIM)).collect()
        }
    };
    if rows.is_empty() {
        ui.text(EMPTY[tab.min(2)], Vec2::new(view.x, view.y), size, DIM, Font::Text, Some(view));
        return;
    }
    let pad = if tab == 0 { Vec2::new(ui.px(10.0), ui.px(7.0)) } else { Vec2::ZERO };
    let working = tab == 0 && a.status == Status::Working;
    let current = a.messages.iter().rev().find(|m| m.user).filter(|_| working).map(|m| m.text.as_str());
    let wrap = view.w - pad.x * 2.0;
    let heights: Vec<f32> = rows.iter().map(|(text, _)| ui.wrapped_height(text, size, wrap) + pad.y * 2.0 + gap).collect();
    let mut y = ui.scroll(scroll, view, heights.iter().sum());
    for ((text, color), h) in rows.iter().zip(heights) {
        if y + h > view.y && y < view.y + view.h {
            if tab == 0 {
                ui.fill(Rect::new(view.x, y, view.w, h - gap).intersect(&view), ui.px(8.0), BUBBLE);
            }
            ui.selectable(text, Vec2::new(view.x, y) + pad, size, *color, Font::Text, wrap, Some(view));
            if current == Some(text.as_ref()) {
                ui.ripple(text, Vec2::new(view.x, y) + pad, size, [255, 255, 255], Font::Text, wrap, view);
            }
        }
        y += h;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn numbers_read_short() {
        assert_eq!((count(950).as_str(), count(12_340).as_str(), count(2_500_000).as_str()), ("950", "12.3k", "2.5M"));
        assert_eq!((duration(42_000).as_str(), duration(65_000).as_str()), ("42s", "1m05s"));
        assert_eq!((plural(1, "file").as_str(), plural(3, "file").as_str()), ("1 file", "3 files"));
        assert_eq!(short("first line\nsecond", 40), "first line");
        assert_eq!(short("abcdefgh", 5), "abcd…");
    }

    #[test]
    fn permission_buttons_answer() {
        let p = Permission { request_id: "r".into(), tool: "Write".into(), description: "hello.txt".into(), input: json!({}) };
        let row = Rect::new(100.0, 100.0, 400.0, 40.0);
        let click = |x: f32, pressed| permission(&mut ui_at(Vec2::new(x, 120.0), pressed), &p, row, None);
        assert_eq!(click(485.0, true), Some(false));
        assert_eq!(click(447.0, true), Some(true));
        assert_eq!(click(485.0, false), None);
        assert_eq!(click(150.0, true), None);
        let busy = permission(&mut ui_at(Vec2::new(485.0, 120.0), true), &p, row, Some((true, 0.5)));
        assert_eq!(busy, None, "no second answer while one is animating");
    }

    #[test]
    fn card_stays_inside_the_window_and_asks_only_when_pending() {
        let p = Permission { request_id: "r".into(), tool: "Write".into(), description: "hello.txt".into(), input: json!({}) };
        let store = agent(vec![AgentEvent::Step(Step { tool: "Read".into(), arg: "main.rs".into() })]);
        let mut ui = ui_at(Vec2::new(1270.0, 790.0), true);
        let (rect, answer) = card(&mut ui, store.get("a").unwrap(), 2, Vec2::new(1270.0, 790.0), None);
        assert!(rect.x + rect.w <= 1280.0 && rect.y + rect.h <= 800.0);
        assert_eq!(answer, None);

        let store = agent(vec![AgentEvent::Permission(Some(p))]);
        let (asking, _) = card(&mut ui, store.get("a").unwrap(), 0, Vec2::new(100.0, 100.0), None);
        let deny = Vec2::new(asking.x + asking.w - 30.0, asking.y + asking.h - 28.0);
        let (_, answer) = card(&mut ui_at(deny, true), store.get("a").unwrap(), 0, Vec2::new(100.0, 100.0), None);
        assert_eq!(answer, Some(false));
    }

    #[test]
    fn labels_hide_behind_nearer_ones_and_history_draws_every_tab() {
        let mut ui = ui_at(Vec2::ZERO, false);
        let tip = |depth| Tip { pos: Vec2::new(300.0, 300.0), depth, title: "Fix the bar".into(), status: Status::Waiting };
        let folders = vec![(Vec2::new(320.0, 300.0), "nova".to_string()), (Vec2::new(900.0, 500.0), "halo".to_string())];
        labels(&mut ui, vec![tip(9.0), tip(4.0)], folders);
        assert_eq!(ui.texts.len(), 3, "one title, one status and the folder label that is clear of them");

        let said = |user, text: &str| AgentEvent::Text(Message { user, text: text.into() });
        let store = agent(vec![said(true, "hi"), said(false, "hello"), AgentEvent::File { path: "C:\\work\\src\\a.rs".into(), added: 3, removed: 1 }]);
        let view = Rect::new(0.0, 0.0, 400.0, 200.0);
        for (tab, drawn) in [(0, 2), (1, 1), (2, 1)] {
            let before = ui.texts.len();
            history(&mut ui, store.get("a").unwrap(), tab, &mut Scroll::default(), view);
            assert_eq!(ui.texts.len() - before, drawn, "tab {tab}");
        }
    }
}
