use super::bar::{CHEVRON_DOWN, CHEVRON_UP, CLOUD, CONFIRM_SECS, CROSS, PIN, PINNED, edge_at, model_label, shortcut};
use super::inspect::{duration, mark, plural, status_word};
use super::{DIM, Font, HOVER, KEY, LINE, RED, Rect, Scroll, TEXT, Ui};
use crate::agents::search::{self, Found, Hit};
use crate::agents::{Agent, Status, Store, relay};
use accesskit::Role;
use glam::Vec2;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use serde_json::{Value, json};
use std::time::SystemTime;
use winit::keyboard::NamedKey;

const SORTS: [&str; 4] = ["Recent", "Status", "Name", "Folder"];
pub const TOGGLE: &str = "\u{E90C}";
const SEARCH: &str = "\u{E721}";
const TOP: &str = "\u{E70E}";
const RENAME: &str = "\u{E70F}";
const DELETE: &str = "\u{E74D}";
const MESSAGE: &str = "\u{E724}";
// past this many subagents under one session the older ones fold into a "+N more" row
const SUBS: usize = 4;
const CHAT_SIZES: usize = 100;

pub struct Sessions {
    pub open: bool,
    pub pinned: bool,
    pub rect: Option<Rect>,
    input: usize,
    pub searching: bool,
    sort: usize,
    sel: usize,
    scroll: Scroll,
    offset: Vec2,
    grab: Option<Vec2>,
    handle: Rect,
    size: Vec2,
    resize: Option<(Vec2, Vec2, Vec2, Vec2)>,
    folded: bool,
    pub pull: Vec2,
    name: usize,
    renaming: Option<String>,
    removing: Option<(String, f32, bool)>,
    /// A session and its new name, or no name when it is to be deleted.
    pub did: Option<(String, Option<String>)>,
    unfolded: Vec<String>,
    messaging: Option<String>,
    pub relay: Option<(String, String)>,
    asked: String,
    kept: Vec<Hit>,
    found: Option<Arc<Mutex<Found>>>,
    pub find: Option<(String, String)>,
    cards: Value,
}

#[derive(Clone, Copy)]
pub enum Row<'a> {
    Session(&'a Agent),
    Sub(&'a Agent),
    More(&'a str, usize),
    Label(&'a str, bool),
    Found(&'a Hit),
}

fn matches(a: &Agent, q: &str) -> bool {
    let cloud = if a.cloud.is_some() { "cloud" } else { "" };
    q.is_empty() || [a.title.clone(), folder(a), model_label(&a.model), a.kind.clone(), cloud.into()].iter().any(|s| s.to_lowercase().contains(q))
}

pub fn rows<'a>(store: &'a Store, list: &[&'a Agent], query: &str, unfolded: &[String]) -> Vec<Row<'a>> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for &a in list {
        out.push(Row::Session(a));
        let mut subs: Vec<&Agent> = store.agents.iter().rev().filter(|s| s.parent.as_deref() == Some(a.id.as_str())).collect();
        if !matches(a, &q) {
            subs.retain(|s| matches(s, &q));
        }
        subs.sort_by_key(|s| !s.busy());
        let cap = if subs.len() > SUBS && !unfolded.contains(&a.id) { SUBS - 1 } else { subs.len() };
        out.extend(subs[..cap].iter().map(|&s| Row::Sub(s)));
        if cap < subs.len() {
            out.push(Row::More(&a.id, subs.len() - cap));
        }
    }
    out
}

fn cards_file() -> Option<std::path::PathBuf> {
    crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join("cards.json"))
}

fn load_cards() -> Value {
    cards_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

fn save_cards(cards: &Value) {
    if let Some(f) = cards_file() {
        _ = f.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(f, cards.to_string());
    }
}

fn pair(v: &Value) -> Option<Vec2> {
    let a = v.as_array()?;
    Some(Vec2::new(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32)).filter(|p| p.is_finite())
}

fn folder(a: &Agent) -> String {
    crate::config::folder_name(&a.folder).unwrap_or_default()
}

fn urgency(s: Status) -> u8 {
    match s {
        Status::NeedsPermission => 0,
        Status::Working => 1,
        Status::Waiting => 2,
        Status::Error => 3,
        Status::Done => 4,
    }
}

/// Root sessions that match `query` in their title, folder or model, in the order `sort` names.
pub fn listed<'a>(store: &'a Store, query: &str, sort: usize, now: SystemTime) -> Vec<&'a Agent> {
    let q = query.trim().to_lowercase();
    let mut list: Vec<&Agent> = store
        .agents
        .iter()
        .filter(|a| a.parent.is_none())
        .filter(|a| matches(a, &q) || store.agents.iter().any(|s| s.parent.as_deref() == Some(a.id.as_str()) && matches(s, &q)))
        .collect();
    let recent = |a: &Agent| std::cmp::Reverse((a.ended.unwrap_or(now), a.started));
    match SORTS[sort] {
        "Status" => list.sort_by_key(|a| (urgency(a.status), recent(a))),
        "Name" => list.sort_by_key(|a| a.title.to_lowercase()),
        "Folder" => list.sort_by_key(|a| (folder(a).to_lowercase(), recent(a))),
        _ => list.sort_by_key(|a| recent(a)),
    }
    list.sort_by_key(|a| !matches!(a.status, Status::NeedsPermission | Status::Error));
    list
}

impl Sessions {
    pub fn new(ui: &mut Ui) -> Self {
        Sessions {
            open: false,
            pinned: false,
            rect: None,
            input: ui.new_input(),
            searching: false,
            sort: 0,
            sel: 0,
            scroll: Scroll::default(),
            offset: Vec2::ZERO,
            grab: None,
            handle: Rect::default(),
            size: Vec2::ZERO,
            resize: None,
            folded: false,
            pull: Vec2::ZERO,
            name: ui.new_input(),
            renaming: None,
            removing: None,
            did: None,
            unfolded: Vec::new(),
            messaging: None,
            relay: None,
            asked: String::new(),
            kept: Vec::new(),
            found: None,
            find: None,
            cards: json!({}),
        }
        .restored(load_cards())
    }

    fn restored(mut self, cards: Value) -> Self {
        let v = &cards["sessions"];
        self.offset = pair(&v["offset"]).unwrap_or_default().max(Vec2::ZERO);
        self.size = pair(&v["size"]).unwrap_or_default().max(Vec2::ZERO);
        self.folded = v["folded"].as_bool().unwrap_or_default();
        self.pinned = v["pinned"].as_bool().unwrap_or_default();
        self.open = self.pinned && v["open"].as_bool().unwrap_or_default();
        self.cards = cards;
        self
    }

    fn layout(&self) -> Option<Value> {
        (self.grab.is_none() && self.resize.is_none()).then(|| json!({"offset": [self.offset.x, self.offset.y], "size": [self.size.x, self.size.y], "folded": self.folded, "pinned": self.pinned, "open": self.open && self.pinned}))
    }

    pub fn chat_size(&self, id: &str) -> Vec2 {
        self.cards["chats"].as_array().and_then(|l| l.iter().find(|c| c[0] == id)).and_then(|c| pair(&c[1])).unwrap_or_default()
    }

    pub fn keep_chat_size(&mut self, id: &str, grow: Vec2) {
        let mut list = self.cards["chats"].as_array().cloned().unwrap_or_default();
        list.retain(|c| c[0] != id);
        list.push(json!([id, [grow.x, grow.y]]));
        let over = list.len().saturating_sub(CHAT_SIZES);
        self.cards["chats"] = list.split_off(over).into();
        save_cards(&self.cards);
    }

    pub fn searching(&self) -> bool {
        self.open && (self.searching || self.renaming.is_some() || self.messaging.is_some())
    }

    pub fn toggle(&mut self, ui: &mut Ui) {
        self.open = !self.open;
        self.searching = self.open;
        ui.set_input(self.input, "");
    }

    pub fn dismiss(&mut self) {
        self.open &= self.pinned;
        (self.searching, self.renaming, self.messaging) = (false, None, None);
    }

    pub fn escape(&mut self, ui: &mut Ui) {
        if self.renaming.take().is_some() || self.messaging.take().is_some() {
        } else if ui.inputs[self.input].text().is_empty() {
            (self.open, self.searching) = (false, false);
        } else {
            ui.set_input(self.input, "");
        }
    }

    /// The side list of sessions; returns the session the user opened.
    pub fn build(&mut self, ui: &mut Ui, store: &Store, panels: &[Rect], pin_key: &str, roots: &[PathBuf]) -> Option<String> {
        let (size, small, pad, row) = (ui.px(14.0), ui.px(12.0), ui.px(12.0), ui.px(30.0));
        let asked = ui.inputs[self.input].text().trim().to_lowercase();
        if asked != self.asked {
            let deep = asked.chars().count() >= 2;
            self.kept = if deep { search::in_store(store, &asked) } else { Vec::new() };
            self.found = deep.then(|| search::start(roots.to_vec(), asked.clone()));
            self.asked = asked;
        }
        let e = super::anim::bezier(super::anim::EASE, ui.transition("sessions", self.open, if self.open { super::anim::BASE } else { super::anim::FAST }));
        if let Some(now) = self.layout().filter(|l| *l != self.cards["sessions"]) {
            self.cards["sessions"] = now;
            save_cards(&self.cards);
        }
        let last = self.rect.take();
        self.pull = Vec2::ZERO;
        if e <= 0.0 {
            self.searching = false;
            return None;
        }
        let query = ui.inputs[self.input].text();
        let now = SystemTime::now();
        let list = listed(store, &query, self.sort, now);
        let (mut hits, done) = self.found.as_ref().map_or((Vec::new(), true), |f| {
            let f = f.lock().unwrap_or_else(|e| e.into_inner());
            (self.kept.iter().chain(&f.hits).cloned().collect::<Vec<_>>(), f.done)
        });
        if !hits.is_empty() {
            let mut seen: std::collections::HashSet<String> = list.iter().map(|a| a.id.clone()).collect();
            hits.retain(|h| seen.insert(h.id.clone()));
        }
        let mut items = rows(store, &list, &query, &self.unfolded);
        if self.found.is_some() {
            let label = match (done, hits.is_empty()) {
                (false, _) => "Searching transcripts…",
                (true, false) => "In transcripts",
                (true, true) if list.is_empty() => "No sessions or transcripts match",
                _ => "No other matches in transcripts",
            };
            items.push(Row::Label(label, !done));
            items.extend(hits.iter().map(Row::Found));
        }
        let width = ui.px(300.0).min(ui.size.x * 0.4);
        let fits = pad * 2.0 + row * 2.0 + ui.px(12.0) + items.len().max(1) as f32 * row;
        let cursor = ui.input.cursor;
        if cursor.is_some_and(|c| panels.iter().any(|r| r.contains(c))) || !self.open {
            ui.input.cursor = None;
        }
        let (head_h, least, most) = (pad * 2.0 + row, Vec2::new(ui.px(260.0), pad * 2.0 + row * 3.0 + ui.px(12.0)), Vec2::new(ui.size.x - pad * 2.0, ui.size.y - ui.px(110.0)));
        let near = ui.input.cursor.zip(last).filter(|(c, r)| self.grab.is_none() && r.contains(*c)).map_or(Vec2::ZERO, |(c, r)| edge_at(ui, r, c));
        match (self.resize, ui.input.cursor, last) {
            (Some((dir, from, start, offset)), Some(c), _) if ui.input.down => {
                let pulled = dir * (c - from);
                self.folded &= dir.y == 0.0 || pulled.y < ui.px(4.0);
                let to = (start + pulled).min(most).max(least);
                if dir.x != 0.0 {
                    self.size.x = to.x;
                }
                if dir.y != 0.0 && !self.folded {
                    self.size.y = to.y;
                }
                let moved = Vec2::new(if dir.x < 0.0 { to.x - start.x } else { 0.0 }, if dir.y < 0.0 && !self.folded { to.y - start.y } else { 0.0 });
                self.offset = offset - moved;
            }
            (Some(_), ..) if !ui.input.down => self.resize = None,
            (None, Some(c), Some(r)) if ui.input.pressed && near != Vec2::ZERO => self.resize = Some((near, c, Vec2::new(r.w, r.h), self.offset)),
            _ => {}
        }
        self.pull = self.resize.map_or(near, |r| r.0);
        match (self.grab, ui.input.cursor) {
            (Some(grab), Some(c)) if ui.input.down => self.offset = c - grab,
            (None, Some(c)) if ui.input.pressed && self.resize.is_none() && self.handle.contains(c) => self.grab = Some(c - self.offset),
            (Some(_), _) if !ui.input.down => self.grab = None,
            _ => {}
        }
        let fold = super::anim::bezier(super::anim::EASE, ui.transition("sessions-fold", !self.folded, super::anim::SLOW));
        let w = if self.size.x > 0.0 { self.size.x.min(most.x).max(least.x) } else { width };
        let full = (if self.size.y > 0.0 { self.size.y } else { fits }).min(most.y).max(row * 3.0);
        let h = (head_h + (full - head_h) * fold).round();
        let home = Vec2::new(pad, ui.px(40.0));
        let at = (home + self.offset).min(Vec2::new(ui.size.x - w - pad, ui.size.y - ui.px(88.0) - h)).max(home).round();
        self.offset = at - home;
        let rect = Rect::new(at.x - (1.0 - e) * ui.px(24.0), at.y, w, h);
        self.rect = Some(rect);
        let (alpha, first) = (ui.alpha, ui.access.len());
        ui.alpha *= e;
        ui.panel(rect, ui.px(12.0), e);
        let inner = Rect::new(rect.x + pad, rect.y + pad, rect.w - pad * 2.0, rect.h - pad * 2.0);

        let head = Rect { h: row, ..inner };
        ui.text_in("Sessions", head, size, TEXT, Font::Title, Some(inner));
        let title_w = ui.measure("Sessions", size, Font::Title);
        ui.text_in(&list.len().to_string(), Rect { x: head.x + title_w + ui.px(8.0), ..head }, small, DIM, Font::Text, Some(inner));
        let label = SORTS[self.sort];
        let cw = ui.measure(label, small, Font::Text) + ui.px(16.0);
        let chevron = Rect::new(head.x + head.w - ui.px(26.0), head.y + ui.px(2.0), ui.px(28.0), row - ui.px(4.0));
        if ui.button(chevron) {
            self.folded = !self.folded;
        }
        let fold_verb = if self.folded { "Show" } else { "Hide" };
        ui.morph("fold:sessions", (CHEVRON_DOWN, DIM), (CHEVRON_UP, DIM), !self.folded, chevron, small);
        ui.hint(chevron, &format!("{fold_verb} the list"));
        ui.describe("sessions-fold", Role::Button, format!("{fold_verb} the session list"), chevron);
        let pin = Rect { x: chevron.x - ui.px(30.0), ..chevron };
        if ui.button(pin) | (self.searching && shortcut(ui, pin_key)) {
            self.pinned = !self.pinned;
        }
        ui.morph("pin:sessions", (PIN, DIM), (PINNED, super::YOU), self.pinned, pin, small);
        let verb = if self.pinned { "Unpin" } else { "Pin" };
        ui.hint(pin, &format!("{verb} session list ({pin_key})"));
        let node = ui.access.len();
        ui.describe("sessions-pin", Role::Button, format!("{verb} the session list so a click elsewhere keeps it open, {pin_key}"), pin);
        ui.access[node].value = self.pinned.then(|| "pinned".into());
        let chip = Rect::new(pin.x - ui.px(6.0) - cw, head.y + ui.px(4.0), cw, row - ui.px(8.0));
        ui.fill(chip, ui.px(6.0), KEY);
        ui.button(chip);
        if ui.clicked(ui.reach(chip)) {
            self.sort = (self.sort + 1) % SORTS.len();
        }
        ui.text_in(label, Rect { x: chip.x + ui.px(8.0), ..chip }, small, TEXT, Font::Text, Some(inner));
        ui.hint(ui.reach(chip), "Click to change the order");
        ui.describe("sessions-sort", Role::Button, format!("Sorted by {label}"), ui.reach(chip));
        self.handle = Rect::new(rect.x, rect.y, chip.x - rect.x, head_h);

        let field = Rect::new(inner.x, head.y + row + ui.px(4.0), inner.w, row);
        if self.folded || field.y + row + pad > rect.y + rect.h {
            self.searching &= !self.folded;
            (ui.alpha, ui.input.cursor) = (alpha, cursor);
            return None;
        }
        ui.alpha *= fold;
        ui.fill(field, ui.px(7.0), if self.searching { HOVER } else { KEY });
        let icon_w = ui.measure(SEARCH, small, Font::Icon) + ui.px(8.0);
        ui.text_in(SEARCH, Rect { x: field.x + ui.px(8.0), ..field }, small, DIM, Font::Icon, Some(field));
        let clear = Rect::new(field.x + field.w - row + ui.px(4.0), field.y, row - ui.px(4.0), row);
        let text = Rect::new(field.x + ui.px(8.0) + icon_w, field.y + ((row - (size * LINE).round()) * 0.5).round(), field.w - icon_w - ui.px(8.0) - row, (size * LINE).round());
        if !query.is_empty() {
            if ui.button(clear) {
                ui.set_input(self.input, "");
            }
            let w = ui.measure(CROSS, small, Font::Icon);
            ui.text_in(CROSS, Rect { x: (clear.x + (clear.w - w) * 0.5).round(), ..clear }, small, DIM, Font::Icon, Some(field));
            ui.hint(clear, "Clear the search");
            ui.describe("sessions-clear", Role::Button, "Clear the search", clear);
        }
        if ui.input.pressed {
            self.searching = ui.hovered(field) || (self.searching && ui.hovered(rect));
        }
        let mut opened = None;
        if self.searching {
            if let Some(i) = ui.ring.as_deref().and_then(|k| k.strip_prefix("session:")).and_then(|id| items.iter().position(|r| matches!(r, Row::Session(a) if a.id == id))) {
                self.sel = i;
            }
            if let Some(Row::Session(a)) = items.get(self.sel) {
                if ui.key(NamedKey::F2) {
                    (self.renaming, self.searching, self.removing, ui.ring) = (Some(a.id.clone()), false, None, None);
                    ui.set_input(self.name, &a.title);
                } else if ui.inputs[self.input].at_end() && ui.key(NamedKey::Delete) {
                    let again = self.removing.as_ref().is_some_and(|(id, t, _)| *id == a.id && ui.time - t < CONFIRM_SECS);
                    (self.did, self.removing) = if again { (Some((a.id.clone(), None)), None) } else { (None, Some((a.id.clone(), ui.time, true))) };
                }
            }
            let step = ui.key(NamedKey::ArrowDown) as isize - ui.key(NamedKey::ArrowUp) as isize;
            let next = |i: usize| i.saturating_add_signed(step).min(items.len().saturating_sub(1));
            let to = next(self.sel);
            self.sel = match items.get(to) {
                Some(Row::Label(..)) if next(to) != to => next(to),
                Some(Row::Label(..)) => self.sel,
                _ => to,
            };
            if ui.key(NamedKey::Enter) {
                match items.get(self.sel) {
                    Some(Row::Sub(s)) if ui.input.mods.shift_key() && relay::able(store, s).is_ok() => {
                        (self.messaging, self.searching) = (Some(s.id.clone()), false);
                        ui.set_input(self.name, "");
                    }
                    Some(Row::Session(a) | Row::Sub(a)) => opened = Some(a.id.clone()),
                    Some(Row::More(p, _)) => self.unfolded.push(p.to_string()),
                    Some(Row::Found(h)) => self.find = Some((h.id.clone(), self.asked.clone())),
                    Some(Row::Label(..)) | None => {}
                }
            }
            ui.input_field(self.input, text, size);
        } else {
            ui.input_text(self.input, text);
        }
        if query.is_empty() {
            ui.text_in("Search sessions and transcripts", Rect { x: text.x + ui.caret_room(), ..text }, size, DIM, Font::Text, Some(field));
        }
        let access = ui.access.len();
        ui.describe("sessions-search", Role::SearchInput, "Search sessions and what was said in every transcript", field);
        ui.access[access].value = Some(query.clone());
        if ui.inputs[self.input].text() != query {
            self.sel = 0;
        }
        self.sel = self.sel.min(items.len().saturating_sub(1));
        if matches!(items.get(self.sel), Some(Row::Label(..))) && self.sel + 1 < items.len() {
            self.sel += 1;
        }

        let view = Rect::new(inner.x - ui.px(4.0), field.y + row + ui.px(8.0), inner.w + ui.px(8.0), inner.y + inner.h - field.y - row - ui.px(8.0));
        let side = ui.px(28.0);
        let rows = items.len() as f32 * row;
        let mut y = ui.scroll_top(&mut self.scroll, view, if rows > view.h { rows + side + ui.px(6.0) } else { rows });
        let back = BackToTop::new(ui, &self.scroll, view, "sessions-top");
        let on_back = back.hovered(ui);
        if items.is_empty() {
            ui.text_in(if query.is_empty() { "No sessions yet" } else { "No sessions match" }, Rect { x: view.x + ui.px(8.0), h: row, ..view }, size, DIM, Font::Text, Some(view));
        }
        for (i, entry) in items.iter().enumerate() {
            let r = Rect::new(view.x, y, view.w, row);
            y += row;
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let hot = ui.hovered(shown) && !on_back;
            if (hot || (self.searching && i == self.sel)) && !matches!(entry, Row::Label(..)) {
                ui.fill(shown, ui.px(7.0), HOVER);
            }
            let line = Rect { x: r.x + ui.px(8.0), w: r.w - ui.px(16.0), ..r };
            let picked = ui.clicked(shown) && !on_back && self.pull == Vec2::ZERO;
            let a = match *entry {
                Row::Session(a) => a,
                Row::Sub(s) => {
                    let line = Rect { x: line.x + ui.px(20.0), w: line.w - ui.px(20.0), ..line };
                    mark(ui, s.status, line, view);
                    let titled = relay::clean(&s.title, relay::NAME);
                    let name = if titled.is_empty() { "Subagent" } else { titled.as_str() };
                    let state = status_word(s.status);
                    let state = state.as_str();
                    let took = if s.busy() { now.duration_since(s.started).map_or(0, |d| d.as_millis() as u64) } else { s.duration_ms };
                    let took = if took > 0 { duration(took) } else { String::new() };
                    let (writable, writing, to) = (relay::able(store, s), self.messaging.as_deref() == Some(s.id.as_str()), relay::name(s));
                    let offer = hot && writable.is_ok() && !writing;
                    let send = Rect::new(line.x + line.w - ui.px(22.0), r.y, ui.px(26.0), row).intersect(&view);
                    let pw = if offer { send.w - ui.px(4.0) } else { ui.measure(&took, small, Font::Text).min(line.w * 0.3) };
                    let title = Rect { x: line.x + ui.px(22.0), w: line.w - ui.px(30.0) - pw, ..line };
                    if writing {
                        if self.searching || (ui.input.pressed && !ui.hovered(shown)) {
                            self.messaging = None;
                        } else if ui.key(NamedKey::Enter) && !ui.inputs[self.name].text().trim().is_empty() {
                            (self.relay, self.messaging) = (Some((s.id.clone(), ui.inputs[self.name].text())), None);
                        }
                        let h = (size * LINE).round();
                        let field = Rect { w: line.w - ui.px(22.0), ..title };
                        ui.fill(Rect::new(field.x - ui.px(8.0), r.y + ui.px(3.0), field.w + ui.px(8.0), row - ui.px(6.0)).intersect(&view), ui.px(6.0), KEY);
                        ui.input_field(self.name, Rect::new(field.x, r.y + ((row - h) * 0.5).round(), field.w, h), size);
                        if ui.inputs[self.name].text().is_empty() {
                            let ghost = ui.fit(&format!("Message {to}"), size, Font::Text, field.w);
                            ui.text_in(&ghost, Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(field.intersect(&view)));
                        }
                        let node = ui.access.len();
                        ui.describe("subagent-message", Role::TextInput, format!("Message to {to}, the main agent passes it on. Enter sends it, Esc closes"), shown);
                        ui.access[node].value = Some(ui.inputs[self.name].text());
                        continue;
                    }
                    let fitted = ui.fit(name, size, Font::Text, title.w);
                    ui.text_in(&fitted, title, size, TEXT, Font::Text, Some(title.intersect(&view)));
                    if offer {
                        let tone = if ui.hovered(send) { TEXT } else { DIM };
                        let w = ui.measure(MESSAGE, small, Font::Icon);
                        ui.text_in(MESSAGE, Rect { x: (send.x + (send.w - w) * 0.5).round(), ..send }, small, tone, Font::Icon, Some(view));
                        ui.hint(send, "Message it: the main agent passes it on (Shift+Enter)");
                        ui.describe(format!("message:{}", s.id), Role::Button, format!("Message {to}"), send);
                        if ui.clicked(send) {
                            (self.messaging, self.searching, self.renaming) = (Some(s.id.clone()), false, None);
                            ui.set_input(self.name, "");
                        }
                    } else {
                        let at = Rect { x: line.x + line.w - pw, w: pw, ..line };
                        ui.text_in(&took, at, small, DIM, Font::Text, Some(at.intersect(&view)));
                    }
                    let about = [relay::clean(&s.kind, relay::KIND), model_label(&s.model), took].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                    let write = writable.as_ref().map_or_else(|e| e.clone(), |()| "Shift+Enter or the send button writes to it".into());
                    if !on_back {
                        let tip = [state, about.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                        ui.hint_beside(Rect { x: rect.x, w: rect.w, ..shown }, &format!("{name}\n{tip}\n{write}"));
                    }
                    ui.describe(format!("subagent:{}", s.id), Role::Button, format!("Subagent {name}, {state}, {about}. {write}"), if offer { Rect { w: (send.x - shown.x).max(0.0), ..shown } } else { shown });
                    if picked && !(offer && ui.hovered(send)) {
                        opened = Some(s.id.clone());
                    }
                    continue;
                }
                Row::More(p, n) => {
                    ui.text_in(&format!("+{n} more"), Rect { x: line.x + ui.px(42.0), ..line }, small, DIM, Font::Text, Some(view));
                    ui.describe(format!("subagents-more:{p}"), Role::Button, format!("Show {}", plural(n, "more subagent")), shown);
                    if picked {
                        self.unfolded.push(p.to_string());
                    }
                    continue;
                }
                Row::Label(said, busy) => {
                    let lead = if busy { ui.row_orb(line, Some(view)) } else { 0.0 };
                    ui.text_in(said, Rect { x: line.x + lead, ..line }, small, DIM, Font::Text, Some(view));
                    ui.describe("sessions-transcripts", Role::Label, said, shown);
                    continue;
                }
                Row::Found(h) => {
                    let name = store.get(&h.id).map_or(h.title.as_str(), |a| a.title.as_str());
                    let name = if name.is_empty() { "Untitled session" } else { name };
                    ui.text_in(MESSAGE, line, small, DIM, Font::Icon, Some(view));
                    let pw = ui.measure(name, small, Font::Text).min(line.w * 0.3);
                    let said = Rect { x: line.x + ui.px(22.0), w: line.w - ui.px(34.0) - pw, ..line };
                    let fitted = ui.fit(&h.line, size, Font::Text, said.w);
                    ui.text_in(&fitted, said, size, TEXT, Font::Text, Some(said.intersect(&view)));
                    let at = Rect { x: line.x + line.w - pw, w: pw, ..line };
                    let fitted = ui.fit(name, small, Font::Text, pw);
                    ui.text_in(&fitted, at, small, DIM, Font::Text, Some(at.intersect(&view)));
                    if !on_back {
                        ui.hint_beside(Rect { x: rect.x, w: rect.w, ..shown }, &format!("{name}\n{}\n{}", h.line, h.folder.display()));
                    }
                    ui.describe(format!("transcript:{}", h.id), Role::Button, format!("{name}: {}", h.line), shown);
                    if picked {
                        self.find = Some((h.id.clone(), self.asked.clone()));
                    }
                    continue;
                }
            };
            if a.cloud.is_some() {
                ui.text_in(CLOUD, line, small, TEXT, Font::Icon, Some(view));
            } else {
                mark(ui, a.status, line, view);
            }
            let place = folder(a);
            let name = if a.title.is_empty() { "Untitled session" } else { a.title.as_str() };
            let editing = self.renaming.as_deref() == Some(a.id.as_str());
            let confirm = self.removing.as_ref().is_some_and(|(id, t, _)| *id == a.id && ui.time - t < CONFIRM_SECS);
            let keyed = self.removing.as_ref().is_some_and(|r| r.2);
            let tools = (hot || confirm) && !editing;
            let tool = ui.px(26.0);
            let erase = Rect::new(line.x + line.w - tool + ui.px(4.0), r.y, tool, row).intersect(&view);
            let edit = Rect { x: erase.x - tool, ..erase };
            let pw = if tools { tool * 2.0 - ui.px(12.0) } else if editing { 0.0 } else { ui.measure(&place, small, Font::Text).min(line.w * 0.4) };
            let title = Rect { x: line.x + ui.px(22.0), w: line.w - ui.px(34.0) - pw, ..line };
            if editing {
                if self.searching || (ui.input.pressed && !ui.hovered(shown)) {
                    self.renaming = None;
                } else if ui.key(NamedKey::Enter) {
                    self.did = Some((a.id.clone(), Some(ui.inputs[self.name].text())));
                    self.renaming = None;
                }
                let h = (size * LINE).round();
                ui.input_field(self.name, Rect::new(title.x, r.y + ((row - h) * 0.5).round(), title.w, h), size);
                let node = ui.access.len();
                ui.describe("session-name", Role::TextInput, format!("New name for {name}, Enter saves it, Esc cancels"), shown);
                ui.access[node].value = Some(ui.inputs[self.name].text());
                continue;
            }
            if confirm {
                ui.text_in(if keyed { "Press Delete again" } else { "Click the bin again to delete" }, title, size, RED, Font::Text, Some(title.intersect(&view)));
            } else {
                let fitted = ui.fit(name, size, Font::Text, title.w);
                ui.text_in(&fitted, title, size, TEXT, Font::Text, Some(title.intersect(&view)));
            }
            if !on_back {
                let (model, folder) = (model_label(&a.model), if place.is_empty() { "No folder".into() } else { a.folder.display().to_string() });
                let state = if a.cloud.is_some() { "Cloud session on claude.ai/code".into() } else { status_word(a.status) };
                let about = [state, model, folder].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                ui.hint_beside(Rect { x: rect.x, w: rect.w, ..shown }, &format!("{name}\n{about}"));
            }
            if tools {
                for (at, icon, tip, key) in [(edit, RENAME, "Rename (F2)", "rename"), (erase, DELETE, "Delete: the transcript goes to the Recycle Bin (Delete)", "delete")] {
                    let tone = if confirm && key == "delete" { RED } else if ui.hovered(at) { TEXT } else { DIM };
                    let w = ui.measure(icon, small, Font::Icon);
                    ui.text_in(icon, Rect { x: (at.x + (at.w - w) * 0.5).round(), ..at }, small, tone, Font::Icon, Some(view));
                    ui.hint(at, tip);
                    ui.describe(format!("{key}:{}", a.id), Role::Button, format!("{} {name}", if key == "delete" { "Delete" } else { "Rename" }), at);
                }
                if ui.clicked(edit) {
                    (self.renaming, self.searching, self.removing) = (Some(a.id.clone()), false, None);
                    ui.set_input(self.name, &a.title);
                } else if ui.clicked(erase) && confirm {
                    (self.did, self.removing) = (Some((a.id.clone(), None)), None);
                } else if ui.clicked(erase) {
                    self.removing = Some((a.id.clone(), ui.time, false));
                }
            } else {
                let at = Rect { x: line.x + line.w - pw, w: pw, ..line };
                ui.text_in(&place, at, small, DIM, Font::Text, Some(at.intersect(&view)));
            }
            let on_tool = tools && (ui.hovered(edit) || ui.hovered(erase));
            let state = if a.cloud.is_some() { "Cloud session".into() } else { status_word(a.status) };
            ui.describe(format!("session:{}", a.id), Role::Button, format!("{name}, {state}, {place}. F2 renames, Delete deletes"), if tools { Rect { w: (edit.x - shown.x).max(0.0), ..shown } } else { shown });
            if picked && !on_tool {
                opened = Some(a.id.clone());
            }
        }
        ui.scroll_cue(self.scroll.pos, self.scroll.content, Rect { w: view.w - ui.px(2.0), ..view });
        back.draw(ui, &mut self.scroll);
        ui.alpha = alpha;
        ui.input.cursor = cursor;
        if opened.is_some() || self.find.is_some() {
            self.searching = false;
        }
        if self.searching() {
            ui.scope(first, false);
        }
        opened
    }
}

/// The round button in the bottom right of a scrolled list that takes it back to the top; the list leaves `ui.px(34.0)` free below its end for it.
pub(super) struct BackToTop {
    key: &'static str,
    rect: Rect,
    lifted: f32,
}

impl BackToTop {
    pub(super) fn new(ui: &mut Ui, scroll: &Scroll, view: Rect, key: &'static str) -> Self {
        let side = ui.px(28.0);
        let lifted = ui.transition(key, scroll.pos > 1.0 && view.h > side + ui.px(12.0), super::anim::FAST);
        BackToTop { key, rect: Rect::new(view.x + view.w - side - ui.px(6.0), view.y + view.h - side - ui.px(6.0), side, side), lifted }
    }

    pub(super) fn hovered(&self, ui: &Ui) -> bool {
        self.lifted > 0.0 && ui.hovered(self.rect)
    }

    pub(super) fn draw(self, ui: &mut Ui, scroll: &mut Scroll) {
        if self.lifted <= 0.0 {
            return;
        }
        let (back, on, small) = (self.rect, self.hovered(ui), ui.px(12.0));
        let faded = ui.alpha;
        ui.alpha *= self.lifted;
        ui.occlude(back);
        ui.card(back, back.w * 0.5, 1.0);
        if on {
            ui.fill(back, back.w * 0.5, HOVER);
        }
        let iw = ui.measure(TOP, small, Font::Icon);
        ui.text_in(TOP, Rect { x: back.x + ((back.w - iw) * 0.5).round(), ..back }, small, if on { TEXT } else { DIM }, Font::Icon, Some(back));
        ui.hint(back, "Back to top");
        ui.describe(self.key, Role::Button, "Back to top", back);
        if on && ui.input.pressed {
            scroll.target = 0.0;
        }
        ui.alpha = faded;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentEvent, Source};
    use crate::ui::Key;
    use std::time::Duration;

    #[test]
    fn a_saved_layout_comes_back_and_still_fits_the_window() {
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        (s.offset, s.size, s.folded, s.pinned, s.open) = (Vec2::new(5000.0, 4000.0), Vec2::new(9000.0, 9000.0), false, true, true);
        let saved = json!({"sessions": s.layout().unwrap()});
        let mut back = Sessions::new(&mut ui).restored(saved);
        assert!(back.open && back.pinned && back.size.x == 9000.0);
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
        back.build(&mut ui, &Store::default(), &[], "Ctrl+P", &[]);
        let r = back.rect.unwrap();
        assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1280.0 && r.y + r.h <= 800.0, "{r:?}");
        let bad = Sessions::new(&mut ui).restored(json!({"sessions": {"offset": "x", "size": [1], "pinned": 3}}));
        assert!(bad.offset == Vec2::ZERO && bad.size == Vec2::ZERO && !bad.pinned && !bad.open);
        back.keep_chat_size("a", Vec2::new(40.0, -20.0));
        back.keep_chat_size("a", Vec2::new(80.0, 10.0));
        assert_eq!((back.chat_size("a"), back.chat_size("b")), (Vec2::new(80.0, 10.0), Vec2::ZERO));
        assert_eq!(back.cards["chats"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn the_list_filters_and_sorts_root_sessions() {
        let mut store = Store::default();
        for (id, folder, title) in [("a", "C:\\work\\nova", "Fix the bar"), ("b", "C:\\work\\tickr", "Add alerts"), ("c", "C:\\work\\nova", "Write docs")] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: folder.into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(title.into()));
        }
        store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "helper".into(), model: None });
        store.apply("b", AgentEvent::Status(Status::NeedsPermission));
        store.apply("c", AgentEvent::Status(Status::Done));
        let ids = |q: &str, sort: usize| listed(&store, q, sort, SystemTime::now() + Duration::from_secs(5)).iter().map(|a| a.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("", 2), ["b", "a", "c"], "by name, without the subagent");
        assert_eq!(ids("", 1)[0], "b", "a permission request comes first");
        assert_eq!(ids("NOVA", 0).len(), 2, "search matches the folder, any case");
        assert_eq!(ids("opus", 0).len(), 3, "and the model");
        assert_eq!(ids("", 3), ["b", "a", "c"], "by folder, with the permission request still first");
        assert_eq!(ids("", 0).last(), Some(&"c"), "live sessions come before ended ones");
        assert_eq!(ids("", 0)[0], "b", "a permission request comes first under Recent too");
        store.apply("c", AgentEvent::Status(Status::Error));
        for sort in 0..SORTS.len() {
            let top: Vec<_> = listed(&store, "", sort, SystemTime::now()).into_iter().take(2).map(|a| a.id.as_str()).collect();
            assert!(top.contains(&"b") && top.contains(&"c"), "permission and error rows lead under {}", SORTS[sort]);
        }
    }

    fn family() -> Store {
        let mut store = Store::default();
        for (id, title) in [("a", "Fix the bar"), ("b", "Add alerts")] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(title.into()));
        }
        for (n, status) in [Status::Done, Status::Working, Status::Error, Status::Done, Status::Working, Status::Done].into_iter().enumerate() {
            let id = format!("s{n}");
            store.apply("a", AgentEvent::Subagent { id: id.clone(), title: format!("helper {n}"), model: None });
            store.apply(&id, AgentEvent::Kind(if n == 2 { "Explore" } else { "general-purpose" }.into()));
            if status != Status::Working {
                store.apply(&id, AgentEvent::TurnEnd { duration_ms: 1000, windows: Vec::new(), error: status == Status::Error });
            }
        }
        store
    }

    fn shape(rows: &[Row]) -> Vec<String> {
        rows.iter().map(|r| match r { Row::Session(a) => a.id.clone(), Row::Sub(s) => format!("  {}:{}", s.id, s.status.label()), Row::More(p, n) => format!("  {p}+{n}"), Row::Label(said, _) => said.to_string(), Row::Found(h) => format!("~{}", h.id) }).collect()
    }

    #[test]
    fn subagents_sit_under_their_session_running_first_and_fold_past_a_handful() {
        let store = family();
        let list = |q: &str| listed(&store, q, 2, SystemTime::now());
        assert_eq!(shape(&rows(&store, &list(""), "", &[])), ["b", "a", "  s4:working", "  s1:working", "  s5:done", "  a+3"], "newest first within each state");
        let all = shape(&rows(&store, &list(""), "", &["a".into()]));
        assert_eq!(all[2..].to_vec(), ["  s4:working", "  s1:working", "  s5:done", "  s3:done", "  s2:error", "  s0:done"], "unfolded, every subagent shows");
        assert_eq!(list("").len(), 2, "the header still counts sessions");
    }

    #[test]
    fn a_search_keeps_a_session_with_its_subagents_and_a_matching_subagent_with_its_session() {
        let store = family();
        let found = |q: &str| shape(&rows(&store, &listed(&store, q, 2, SystemTime::now()), q, &[]));
        assert_eq!(found("helper 2"), ["a", "  s2:error"], "a subagent match brings its session and only that subagent");
        assert_eq!(found("explore"), ["a", "  s2:error"], "the agent type is searched too");
        assert_eq!(found("fix the"), ["a", "  s4:working", "  s1:working", "  s5:done", "  a+3"], "a session match keeps its subagents");
        assert_eq!(found("alerts"), ["b"]);
    }

    #[test]
    fn clicking_or_entering_a_subagent_row_opens_that_subagent_and_more_unfolds() {
        let store = family();
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        let mut frame = |s: &mut Sessions, at: Option<&str>, keys: Vec<Key>| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.pressed, ui.input.keys) = (centre.or(Some(Vec2::ZERO)), centre.is_some(), keys);
            let opened = s.build(&mut ui, &store, &[], "Ctrl+P", &[]);
            (opened, ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>())
        };
        let (_, keys) = frame(&mut s, None, Vec::new());
        assert!(keys.contains(&"subagent:s4".to_string()) && !keys.contains(&"subagent:s0".to_string()), "{keys:?}");
        assert_eq!(frame(&mut s, Some("subagent:s4"), Vec::new()).0.as_deref(), Some("s4"));
        frame(&mut s, Some("subagents-more:a"), Vec::new());
        let (_, keys) = frame(&mut s, None, Vec::new());
        assert!(keys.contains(&"subagent:s0".to_string()), "+3 more unfolds the rest");
        s.searching = true;
        let down = || vec![Key::Named(NamedKey::ArrowDown)];
        frame(&mut s, None, down());
        frame(&mut s, None, down());
        assert_eq!(frame(&mut s, None, vec![Key::Named(NamedKey::Enter)]).0.as_deref(), Some("s4"), "Enter on the row under its session opens it too");
    }

    #[test]
    fn a_subagent_row_opens_a_message_box_that_sends_on_enter_and_shift_enter_opens_it_from_the_keyboard() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work\\nova".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Subagent { id: "s0".into(), title: "helper".into(), model: None });
        store.apply("s0", AgentEvent::AgentId("a0".into()));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, at: Option<&str>, pressed: bool, mut keys: Vec<Key>| {
            let shift = keys.first() == Some(&Key::Shortcut("Shift".into()));
            keys.retain(|k| *k != Key::Shortcut("Shift".into()));
            ui.input.mods = if shift { winit::keyboard::ModifiersState::SHIFT } else { winit::keyboard::ModifiersState::empty() };
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed, ui.input.keys) = (centre.or(ui.input.cursor), pressed, keys);
            let opened = s.build(&mut ui, &store, &[], "Ctrl+P", &[]);
            (opened, ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>())
        };
        frame(&mut s, None, false, Vec::new());
        let (_, keys) = frame(&mut s, Some("subagent:s0"), false, Vec::new());
        assert!(keys.contains(&"message:s0".to_string()), "a hovered subagent row offers the send button: {keys:?}");
        assert_eq!(frame(&mut s, Some("message:s0"), true, Vec::new()).0, None, "the button does not open the subagent");
        let (_, keys) = frame(&mut s, None, false, vec![Key::Named(NamedKey::Enter)]);
        assert!(keys.contains(&"subagent-message".to_string()) && s.relay.is_none() && s.searching(), "empty text sends nothing and the box stays");
        frame(&mut s, None, false, vec![Key::Text("use the fast path".into())]);
        frame(&mut s, None, false, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(s.relay.take(), Some(("s0".into(), "use the fast path".into())));
        let (_, keys) = frame(&mut s, None, false, Vec::new());
        assert!(!keys.contains(&"subagent-message".to_string()), "sent, the box closes");
        s.searching = true;
        frame(&mut s, None, false, vec![Key::Named(NamedKey::ArrowDown)]);
        let (opened, _) = frame(&mut s, None, false, vec![Key::Shortcut("Shift".into()), Key::Named(NamedKey::Enter)]);
        let (_, keys) = frame(&mut s, None, false, Vec::new());
        assert!(opened.is_none() && keys.contains(&"subagent-message".to_string()), "Shift+Enter on the row opens its box");
        drop(frame);
        s.escape(&mut ui);
        assert!(!s.searching() && s.open, "Esc closes the box and keeps the list");
    }

    #[test]
    fn a_search_also_lists_sessions_whose_text_matches_and_enter_picks_one_to_find_in() {
        let mut store = family();
        store.apply("b", AgentEvent::Text(crate::agents::Message { user: false, text: "Done.\nThe bucket refills each second".into(), ..Default::default() }));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        let mut frame = |s: &mut Sessions, keys: Vec<Key>| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.keys) = (Some(Vec2::ZERO), keys);
            s.build(&mut ui, &store, &[], "Ctrl+P", &[]);
            ui.access.iter().filter(|a| a.key.starts_with("transcript:")).map(|a| a.label.clone()).collect::<Vec<_>>()
        };
        frame(&mut s, vec![Key::Text("REFILLS".into())]);
        assert_eq!(frame(&mut s, Vec::new()), ["Add alerts: The bucket refills each second"], "the matching line, under the session's title");
        frame(&mut s, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut s, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(s.find, Some(("b".into(), "refills".into())), "the heading is skipped and Enter hands the query on");
    }

    #[test]
    fn row_tooltips_stay_warm_between_sessions_and_a_pinned_list_survives_a_dismissal() {
        let mut store = Store::default();
        for id in ["s0", "s1"] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        }
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, cursor: Vec2, pressed: bool| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed) = (Some(cursor), pressed);
            s.build(&mut ui, &store, &[], "Ctrl+P", &[]);
            let centre = |key: &str| ui.access.iter().find(|a| a.key == key).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5)).unwrap();
            let found = [centre("session:s0"), centre("session:s1"), centre("sessions-pin")];
            let before = ui.quads.len();
            ui.hints();
            (found, ui.quads.len() > before)
        };
        let ([first, second, pin], _) = frame(&mut s, Vec2::ZERO, false);
        assert!(!frame(&mut s, first, false).1, "a row's tooltip waits for the pointer to rest");
        assert!((0..6).map(|_| frame(&mut s, first, false).1).last().unwrap());
        assert!(frame(&mut s, second, false).1, "the next row's tooltip shows at once");
        s.dismiss();
        assert!(!s.open, "a click elsewhere closes the list");
        s.open = true;
        frame(&mut s, pin, true);
        s.dismiss();
        assert!(s.pinned && s.open, "unless it is pinned");
    }

    #[test]
    fn a_hovered_row_renames_its_session_in_place_and_deletes_on_a_second_click() {
        let mut store = Store::default();
        store.apply("s0", AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        store.apply("s0", AgentEvent::Title("Old name".into()));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, at: Option<&str>, pressed: bool, keys: Vec<Key>| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed, ui.input.keys) = (centre.or(ui.input.cursor), pressed, keys);
            let opened = s.build(&mut ui, &store, &[], "Ctrl+P", &[]);
            (opened, ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>())
        };
        frame(&mut s, None, false, Vec::new());
        let (_, keys) = frame(&mut s, Some("session:s0"), false, Vec::new());
        assert!(keys.contains(&"rename:s0".to_string()) && keys.contains(&"delete:s0".to_string()), "a hovered row offers both: {keys:?}");
        assert_eq!(frame(&mut s, Some("rename:s0"), true, Vec::new()).0, None, "the pencil does not open the session");
        let (_, keys) = frame(&mut s, None, false, vec![Key::Shortcut("Ctrl+A".into()), Key::Text("New name".into())]);
        assert!(keys.contains(&"session-name".to_string()) && s.searching(), "the title turns into a field that takes the keys");
        frame(&mut s, None, false, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(s.did.take(), Some(("s0".into(), Some("New name".into()))));
        frame(&mut s, Some("session:s0"), false, Vec::new());
        assert_eq!(frame(&mut s, Some("delete:s0"), true, Vec::new()).0, None);
        assert_eq!(s.did, None, "the first click on the bin only asks");
        frame(&mut s, Some("delete:s0"), true, Vec::new());
        assert_eq!(s.did.take(), Some(("s0".into(), None)));
    }

    #[test]
    fn f2_renames_and_delete_twice_deletes_the_selected_session() {
        let mut store = Store::default();
        store.apply("s0", AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        store.apply("s0", AgentEvent::Title("Old name".into()));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        let mut frame = |s: &mut Sessions, keys: Vec<Key>| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.keys) = (None, keys);
            s.build(&mut ui, &store, &[], "Ctrl+P", &[]);
            ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>()
        };
        frame(&mut s, Vec::new());
        assert!(frame(&mut s, vec![Key::Named(NamedKey::F2)]).contains(&"session-name".to_string()), "F2 turns the title into a field");
        frame(&mut s, vec![Key::Shortcut("Ctrl+A".into()), Key::Text("New name".into())]);
        frame(&mut s, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(s.did.take(), Some(("s0".into(), Some("New name".into()))));
        s.searching = true;
        frame(&mut s, vec![Key::Named(NamedKey::Delete)]);
        assert_eq!(s.did, None, "the first Delete only asks");
        frame(&mut s, vec![Key::Named(NamedKey::Delete)]);
        assert_eq!(s.did.take(), Some(("s0".into(), None)));
        frame(&mut s, vec![Key::Text("ol".into()), Key::Named(NamedKey::ArrowLeft)]);
        frame(&mut s, vec![Key::Named(NamedKey::Delete)]);
        assert_eq!((s.did.take(), ui.inputs[s.input].text()), (None, "o".to_string()), "inside typed text Delete edits the search");
    }

    #[test]
    fn the_card_drags_by_its_header_resizes_from_an_edge_and_folds() {
        let mut store = Store::default();
        for id in ["s0", "s1"] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        }
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, cursor: Vec2, pressed: bool, down: bool| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(cursor), pressed, down);
            let opened = s.build(&mut ui, &store, &[], "Ctrl+P", &[]);
            let fold = ui.access.iter().find(|a| a.key == "sessions-fold").map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5)).unwrap();
            (s.rect.unwrap(), fold, opened, ui.access.iter().any(|a| a.key == "sessions-search"))
        };
        let (home, ..) = frame(&mut s, Vec2::ZERO, false, false);
        let title = Vec2::new(home.x + 40.0, home.y + 24.0);
        frame(&mut s, title, true, true);
        let (moved, ..) = frame(&mut s, title + Vec2::new(200.0, 100.0), false, true);
        assert_eq!((moved.x - home.x, moved.y - home.y, moved.w, moved.h), (200.0, 100.0, home.w, home.h), "a drag on the header moves the card");
        frame(&mut s, title, false, false);
        let edge = Vec2::new(moved.x + moved.w - 2.0, moved.y + moved.h - 2.0);
        let (_, _, opened, _) = frame(&mut s, edge, true, true);
        assert_eq!((opened, s.pull), (None, Vec2::ONE), "a press on the corner takes hold of it and opens no session");
        let (grown, ..) = frame(&mut s, edge + Vec2::new(80.0, 60.0), false, true);
        assert_eq!((grown.x, grown.y, grown.w, grown.h), (moved.x, moved.y, moved.w + 80.0, moved.h + 60.0), "and the card grows with the drag");
        let (_, fold, _, listed) = frame(&mut s, edge, false, false);
        assert!(listed);
        frame(&mut s, fold, true, true);
        let (folded, fold, _, listed) = frame(&mut s, Vec2::ZERO, false, false);
        assert_eq!((folded.h, folded.w, listed), (54.0, grown.w, false), "folded, only the header is left");
        frame(&mut s, fold, true, true);
        let (open, _, _, listed) = frame(&mut s, Vec2::ZERO, false, false);
        assert_eq!((open.h, listed), (grown.h, true), "and it unfolds to the size it had");
    }

    #[test]
    fn a_scrolled_list_offers_a_way_back_to_the_top() {
        let mut store = Store::default();
        for i in 0..40 {
            store.apply(&format!("s{i}"), AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        }
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, cursor: Vec2, pressed: bool, wheel: f32| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.pressed, ui.input.scroll) = (Some(cursor), pressed, wheel);
            let opened = s.build(&mut ui, &store, &[], "Ctrl+P", &[]);
            let back = ui.access.iter().find(|a| a.key == "sessions-top").map(|a| a.rect);
            (opened, back)
        };
        let middle = Vec2::new(150.0, 400.0);
        assert!(frame(&mut s, middle, false, 0.0).1.is_none(), "the list starts at its top");
        for _ in 0..3 {
            frame(&mut s, middle, false, -5.0);
        }
        let (_, back) = frame(&mut s, middle, false, 0.0);
        let back = back.expect("scrolled down, the button shows");
        let (opened, _) = frame(&mut s, Vec2::new(back.x + 4.0, back.y + 4.0), true, 0.0);
        assert_eq!((opened, s.scroll.target), (None, 0.0), "the click goes to the button, not the row under it");
    }
}
