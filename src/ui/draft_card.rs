use super::inspect::status_icon;
use super::{ACTION_FILL, AMBER, DIM, Font, HOVER, KEY, LINE, ROUND, Rect, S4, S8, S12, S24, TEXT, Ui};
use crate::agents::Status;
use accesskit::Role;
use glam::Vec2;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use winit::keyboard::NamedKey;

const COPY: &str = "\u{E8C8}";
const COPIED_SECS: f32 = 1.5;
const TOLD_SECS: f32 = 6.0;
const HEAD: f32 = 28.0;
const SIZE: f32 = 13.0;
const WIDEST: f32 = 640.0;

#[derive(Default)]
pub struct Drafts {
    pub live: bool,
    pub insert: Option<String>,
    pub told: Option<(Result<(), String>, f32)>,
    sent: u64,
    input: Option<usize>,
    on: Option<u64>,
    seen: f32,
    copied: Option<(u64, f32)>,
    texts: HashMap<u64, String>,
}

fn id(chat: &str, text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    (chat, text).hash(&mut h);
    h.finish()
}

impl Ui {
    pub(super) fn drafting(&self) -> bool {
        self.drafts.on.is_some() && self.drafts.seen == self.time
    }
}

fn sizes(ui: &mut Ui, text: &str, wrap: f32) -> (f32, f32) {
    let w = wrap.min(ui.px(WIDEST));
    let shown = if text.is_empty() || text.ends_with('\n') { format!("{text} ") } else { text.into() };
    (w, ui.wrapped_height(&shown, ui.px(SIZE), w - ui.px(S24)))
}

pub(super) fn height(ui: &mut Ui, chat: &str, text: &str, wrap: f32) -> f32 {
    let now = ui.drafts.texts.get(&id(chat, text)).cloned();
    sizes(ui, now.as_deref().unwrap_or(text), wrap).1 + ui.px(S8 + HEAD + S4 + S12)
}

pub(super) fn card(ui: &mut Ui, chat: &str, text: &str, at: Vec2, wrap: f32, clip: Rect, key: usize) {
    let id = id(chat, text);
    let mut now = ui.drafts.texts.get(&id).cloned().unwrap_or_else(|| text.into());
    let (size, pad) = (ui.px(SIZE), ui.px(S12));
    let (w, tall) = sizes(ui, &now, wrap);
    let head = Rect::new(at.x + pad, at.y + ui.px(S8), w - pad * 2.0, ui.px(HEAD));
    let body = Rect::new(head.x, head.y + head.h + ui.px(S4), head.w, tall);
    let whole = Rect::new(at.x, at.y, w, body.y + tall + pad - at.y).intersect(&clip);
    ui.fill(whole, ui.px(ROUND), HOVER);

    let shown = body.intersect(&clip);
    let press = ui.input.pressed;
    if !ui.drafts.live || (press && ui.drafts.on == Some(id) && !ui.clicked(shown)) {
        ui.drafts.on = None;
    }
    if ui.drafts.live && ui.clicked(shown) && ui.drafts.on != Some(id) {
        let input = ui.drafts.input.unwrap_or_else(|| ui.new_input());
        ui.set_input(input, &now);
        (ui.drafts.input, ui.drafts.on) = (Some(input), Some(id));
    }
    if ui.drafts.on == Some(id) && shown.h > 0.0 && ui.key(NamedKey::Escape) {
        ui.drafts.on = None;
    }
    match ui.drafts.input.filter(|_| ui.drafts.on == Some(id) && shown.h > 0.0) {
        Some(input) => {
            ui.inputs[input].jump(shown.y - body.y);
            ui.field(input, shown, size, true);
            let typed = ui.inputs[input].text();
            if typed != now {
                now = typed;
                ui.drafts.texts.insert(id, now.clone());
            }
            ui.drafts.seen = ui.time;
        }
        None => {
            ui.selectable(&now, Vec2::new(body.x, body.y), size, TEXT, Font::Text, body.w, Some(shown));
        }
    }
    ui.describe(format!("draft-text:{key}"), Role::MultilineTextInput, format!("Draft, click to edit: {now}"), shown);

    let empty = now.trim().is_empty();
    let mut right = head.x + head.w;
    if cfg!(windows) {
        let label = "Insert";
        let wide = ui.measure(label, size, Font::Text) + pad * 2.0;
        let b = Rect { x: right - wide, w: wide, ..head };
        right = b.x - ui.px(S4);
        let seen = b.intersect(&clip);
        ui.fill(seen, ui.px(ROUND), if empty { KEY } else { ACTION_FILL });
        ui.text_in(label, Rect { x: b.x + pad, ..b }, size, if empty { DIM } else { TEXT }, Font::Text, Some(seen));
        ui.hint(seen, "Put this in the text box you last clicked in the preview. It is not sent");
        ui.describe(format!("draft-insert:{key}"), Role::Button, "Insert the draft in the preview's text box", seen);
        if !empty && ui.clicked(seen) {
            (ui.drafts.insert, ui.drafts.sent, ui.drafts.told) = (Some(now.clone()), id, None);
        }
    }
    let b = Rect { x: right - head.h, w: head.h, ..head };
    let done = ui.drafts.copied.is_some_and(|c| c.0 == id && ui.time - c.1 < COPIED_SECS);
    if b.within(&clip) {
        if ui.hovered(b) {
            ui.fill(b, ui.px(ROUND), HOVER);
        }
        ui.morph(&format!("draft-copy:{id}"), (COPY, TEXT), (status_icon(Status::Done), TEXT), done, b, size);
        ui.hint(b, if done { "Copied" } else { "Copy the draft" });
        ui.describe(format!("draft-copy:{key}"), Role::Button, "Copy the draft", b);
        if !empty && ui.clicked(b) {
            Ui::copy(now.clone());
            ui.drafts.copied = Some((id, ui.time));
        }
    }
    let line = (size * LINE).round();
    let label = Rect { y: head.y + ((head.h - line) * 0.5).round(), h: line, w: (b.x - head.x).max(0.0), ..head };
    let told = ui.drafts.told.as_ref().filter(|t| ui.drafts.sent == id && ui.time - t.1 < TOLD_SECS).map(|t| t.0.clone());
    let (said, tone) = match told {
        Some(Ok(())) => ("Inserted, not sent".into(), TEXT),
        Some(Err(why)) => (why, AMBER),
        None if now == text => ("Draft".into(), DIM),
        None => ("Draft, edited".into(), DIM),
    };
    let fits = ui.fit(&said, size, Font::Text, label.w);
    ui.text_in(&fits, label, size, tone, Font::Text, Some(label.intersect(&clip)));
    if fits != said {
        ui.hint(label.intersect(&clip), &said);
    }
}
