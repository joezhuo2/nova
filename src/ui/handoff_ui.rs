use super::*;
use crate::agents::acp::provider;
use crate::agents::handoff::{self, Dest};

const LIMIT_ROW: [&str; 2] = ["Continue on another provider when one runs out", "When a chat stops on a usage limit or the spend cap, Nova starts a new chat on the first provider below that is on, signed in and has usage left, with the chat's last messages"];

pub(super) struct Fix {
    pub(super) label: String,
    pub(super) key: String,
    pub(super) tip: String,
    pub(super) to: Option<Dest>,
}

pub(super) fn fix_spots(ui: &mut Ui, fixes: &[Fix], room: f32) -> (Rect, Vec<Rect>, f32) {
    let (size, h, gap, row, head) = (ui.px(13.0), ui.px(ROW_LIST), ui.px(S8), ui.px(48.0), ui.px(ROW_HEAD));
    let widths: Vec<f32> = fixes.iter().map(|f| (ui.measure(&f.label, size, Font::Text) + ui.px(S24)).ceil().min(room)).collect();
    let left = room - widths.iter().map(|w| w + gap).sum::<f32>();
    let edge = ((row - h) * 0.5).round();
    let beside = left >= ui.px(120.0);
    let (mut x, mut y) = if beside { (left + gap, edge) } else { (0.0, head) };
    let mut spots = Vec::new();
    for w in widths {
        if x > 0.0 && x + w > room + 1.0 {
            (x, y) = (0.0, y + h + gap);
        }
        spots.push(Rect::new(x, y, w, h));
        x += w + gap;
    }
    (Rect::new(0.0, 0.0, if beside { left } else { room }, if beside { row } else { head }), spots, y + h + edge)
}

impl Shell {
    pub(super) fn ranking(&self) -> Vec<String> {
        let accounts: Vec<String> = self.accounts.1.iter().map(|a| a.name.clone()).collect();
        handoff::ranked(&self.config.provider_order, &self.config.providers, &accounts)
    }

    pub(super) fn limit_words(&self) -> String {
        LIMIT_ROW.join("\t")
    }

    fn usable(&self, store: &Store, key: &str, now: u64) -> bool {
        let out = |w: &Window| w.used >= 1.0 && w.resets_at > now;
        match handoff::account(key) {
            Some(a) => a != self.config.account.as_deref().unwrap_or(crate::accounts::DEFAULT) || !(store.signed_out || store.usage.is_some_and(|u| out(&u.five_hour) || out(&u.seven_day))),
            None => self.config.providers.iter().any(|p| p == key) && self.signed_in(key) && !store.limits.get(key).is_some_and(|l| l.iter().any(|w| out(&w.1))),
        }
    }

    pub fn own_key(&self, a: &Agent) -> String {
        self.handoffs.key_of(&a.id).cloned().unwrap_or_else(|| handoff::key(&a.model, self.config.account.as_deref()))
    }

    pub fn continue_on(&mut self, store: &Store, a: &Agent, now: u64) -> Vec<(String, Dest)> {
        self.refresh_accounts();
        let (ranked, tried) = (self.ranking(), self.handoffs.tried(&a.id, Some(&self.own_key(a))));
        let ids: Vec<&str> = models().iter().filter(|m| locked(m.1).is_none()).map(|m| m.1).collect();
        handoff::next(&ranked, &tried, |k| self.usable(store, k, now)).map(|k| (k.clone(), handoff::dest(k, &a.model, &ids, &self.config.model))).collect()
    }

    pub(super) fn fixes(&mut self, ui: &Ui, store: &Store, a: &Agent, now: u64) -> Vec<Fix> {
        let mut all = Vec::new();
        if a.limited_until.is_some_and(|u| u > now) {
            self.refresh_providers(ui);
            for (key, to) in self.continue_on(store, a, now).into_iter().take(2) {
                let name = handoff::label(&key);
                let tip = format!("Starts a new chat on {name} in this folder with this chat's last messages");
                all.push(Fix { label: format!("Continue on {name}"), key: format!("limit-continue:{key}"), tip, to: Some(to) });
            }
        }
        if a.messages.iter().any(|m| m.user && !m.thinking) {
            all.push(Fix { label: "Retry last message".into(), key: "error-retry".into(), tip: "Sends your last message again".into(), to: None });
        }
        all.push(Fix { label: "Show log".into(), key: "error-log".into(), tip: "Opens Nova's error log at this chat's error, or shows its transcript when the log has none".into(), to: None });
        all
    }

    pub(super) fn limit_row(&mut self, ui: &mut Ui, k: usize, ranks: &[String], label: Rect, r: Rect, view: Rect, hit: bool, picked: bool) {
        let (size, small, row) = (ui.px(14.0), ui.px(12.0), r.h);
        let shown = r.intersect(&view);
        if ui.hovered(shown) {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let Some(key) = k.checked_sub(1).and_then(|k| ranks.get(k)) else {
            let on = self.config.switch_on_limit;
            ui.text_in(LIMIT_ROW[0], label, size, TEXT, Font::Text, Some(view));
            let (tw, th) = (ui.px(30.0), ui.px(16.0));
            let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
            if track.within(&view) {
                ui.switch("switch:limit", track, on, super::super::KEY);
            }
            ui.hint(shown, LIMIT_ROW[1]);
            let node = ui.access.len();
            ui.describe("limit-switch", Role::CheckBox, LIMIT_ROW[0], shown);
            ui.access[node].value = Some(if on { "on" } else { "off" }.into());
            if picked {
                self.config.switch_on_limit = !on;
                self.config.save();
            }
            return;
        };
        let name = handoff::label(key);
        ui.text_in(&format!("{k}. {name}"), Rect { x: label.x + ui.px(12.0), w: label.w - ui.px(12.0), ..label }, size, TEXT, Font::Text, Some(view));
        let (side, far, mut over) = (ui.px(24.0), ui.input.mods.shift_key(), None);
        for (n, up) in [(2.0, true), (1.0, false)] {
            let zone = Rect::new(label.x + label.w - side * n, r.y + ((row - side) * 0.5).round(), side, side);
            let lit = ui.hovered(zone.intersect(&view));
            if zone.within(&view) {
                ui.button(zone);
            }
            let icon = match (up, far && lit) {
                (true, false) => CHEVRON_UP,
                (false, false) => CHEVRON_DOWN,
                (true, true) => TO_TOP,
                (false, true) => TO_BOTTOM,
            };
            let w = ui.measure(icon, small, Font::Icon);
            ui.text_in(icon, Rect { x: zone.x + ((side - w) * 0.5).round(), y: r.y, h: row, ..zone }, small, if lit { TEXT } else { DIM }, Font::Icon, Some(view));
            let what = match (up, far) {
                (true, false) => "Move up (hold Shift to move it to the top)",
                (false, false) => "Move down (hold Shift to move it to the bottom)",
                (true, true) => "Move to the top",
                (false, true) => "Move to the bottom",
            };
            ui.describe(format!("rank-{}:{key}", if up { "up" } else { "down" }), Role::Button, format!("{name}: {what}"), zone.intersect(&view));
            if lit {
                over = Some((up, what));
            }
        }
        ui.hint(shown, over.map_or("Nova tries these in order when a chat runs out of usage, and offers them on a chat that stopped on a limit", |o| o.1));
        ui.describe(format!("rank:{key}"), Role::Label, format!("{k}. {name}"), shown);
        if let Some((up, _)) = over.filter(|_| hit) {
            let mut order = ranks.to_vec();
            let item = order.remove(k - 1);
            let to = match (up, far) {
                (true, true) => 0,
                (true, false) => (k - 1).saturating_sub(1),
                (false, true) => order.len(),
                (false, false) => k.min(order.len()),
            };
            order.insert(to, item);
            order.extend(self.config.provider_order.iter().filter(|o| !ranks.contains(o)).cloned());
            self.config.provider_order = order;
            self.config.save();
        }
    }

    pub(super) fn open_handoff(&mut self, a: &Agent, anchor: Rect) {
        match (&self.handoff, a.busy()) {
            (Some(_), _) => {}
            (_, true) => (self.notice_ok, self.notice) = (false, Some("Wait for this turn to end before a handoff".into())),
            _ => self.handoff_menu = Some((a.id.clone(), anchor, Menu { right: true, ..Menu::default() }, String::new())),
        }
    }

    pub(super) fn handoff_keys(&self, ui: &mut Ui) -> Vec<Key> {
        if !self.handoff_menu.as_ref().is_some_and(|m| !m.2.closing) {
            return Vec::new();
        }
        let (menu, rest) = std::mem::take(&mut ui.input.keys).into_iter().partition(|k| matches!(k, Key::Named(NamedKey::Enter | NamedKey::Escape | NamedKey::ArrowUp | NamedKey::ArrowDown)));
        ui.input.keys = rest;
        menu
    }

    pub(super) fn hand_to(&mut self, id: &str, to: Option<Dest>) -> Option<Action> {
        if self.handoff.is_some() {
            return None;
        }
        self.handoff = Some(id.to_string());
        Some(Action::Handoff(id.to_string(), to))
    }

    fn signed_in(&self, id: &str) -> bool {
        let (k, signed) = (PROVIDERS.iter().position(|p| p.id == id), *self.signed.1.lock().unwrap());
        self.repos.demo.is_some() || !signed.contains(&true) || k.is_some_and(|k| signed[k])
    }

    pub fn can_answer(&self, store: &Store, a: &Agent, now: u64) -> bool {
        let signed = match provider(&a.model) {
            None => !store.signed_out || crate::local::is(&a.model),
            Some((p, _)) => self.signed_in(p.id),
        };
        signed && !a.limited_until.is_some_and(|u| u > now)
    }

    fn handoff_rows(&self, store: &Store, a: &Agent) -> (Vec<String>, Vec<String>, Vec<usize>, String) {
        let own = if a.model.is_empty() { &self.config.model } else { &a.model };
        let own = own.trim_end_matches("[1m]").to_string();
        let name = |id: &str| if crate::local::is(id) { super::local_rows::HEAD } else { provider(id).map_or("Claude", |p| p.0.name) };
        let shown = |id: &str| name(id) == name(&own) || crate::local::is(id) || provider(id).map_or(!store.signed_out, |p| self.signed_in(p.0.id));
        let mut list: Vec<(String, String)> = models().iter().filter(|m| shown(m.1)).map(|m| (m.0.to_string(), m.1.to_string())).collect();
        if !list.iter().any(|m| m.1 == own) {
            list.insert(0, (model_label(&own), own.clone()));
        }
        let mut groups: Vec<&str> = Vec::new();
        for m in &list {
            if !groups.contains(&name(&m.1)) {
                groups.push(name(&m.1));
            }
        }
        let (mut items, mut ids, mut dim) = (Vec::new(), Vec::new(), Vec::new());
        for g in groups {
            items.push(format!("{}{g}", super::super::HEAD));
            ids.push(String::new());
            for (label, id) in list.iter().filter(|m| name(&m.1) == g) {
                let why = locked(id);
                if why.is_some() {
                    dim.push(items.len());
                }
                let mark = if *id == own { format!(" {CHECK}") } else { String::new() };
                items.push(format!("{label}{mark}{}", why.map_or(String::new(), |w| format!("\t{w}"))));
                ids.push(id.clone());
            }
        }
        (items, ids, dim, own)
    }

    pub(super) fn handoff_menu(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let (id, anchor, mut menu, mut sel) = self.handoff_menu.take()?;
        let a = v.store.get(&id)?;
        self.refresh_providers(ui);
        let (items, ids, dim, own) = self.handoff_rows(v.store, a);
        if sel.is_empty() {
            let ruled = crate::workflows::routed(&self.config, crate::workflows::Act::Handoff, "").map(|r| r.model.clone());
            sel = ruled.filter(|m| ids.contains(m)).unwrap_or_else(|| own.clone());
        }
        menu.locked = dim;
        menu.sel = ids.iter().position(|m| *m == sel).unwrap_or(menu.sel);
        let size = ui.px(13.0);
        let widest = items.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
        let width = widest.clamp(ui.px(120.0), ui.px(320.0)) + ui.px(S32);
        let picked = ui.menu(&mut menu, anchor, false, width, &items);
        if let Some(m) = ids.get(menu.sel).filter(|m| !m.is_empty()) {
            sel.clone_from(m);
        }
        let mut action = None;
        match picked {
            Some(i) => {
                menu.closing = true;
                let to = (ids[i] != own).then(|| Dest { model: ids[i].clone(), account: None });
                action = self.hand_to(&id, to);
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if !menu.done() {
            self.handoff_menu = Some((id, anchor, menu, sel));
        }
        action
    }
}
