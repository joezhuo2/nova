use super::*;
use crate::agents::acp::provider;
use crate::agents::handoff::{self, Dest};

const LIMIT_ROW: [&str; 2] = ["Continue on another provider when one runs out", "When a chat stops on a usage limit or the spend cap, Nova starts a new chat on the first provider below that is on, signed in and has usage left, with the chat's last messages. It never moves from a subscription to an API key, Bedrock or Vertex"];
const LOGIN_ROW: [&str; 2] = ["Continue on another login when one runs out", "When a chat stops on a usage limit, Nova carries on in a new chat on the next login of the same provider that has usage left. It never moves from a subscription to an API key, Bedrock or Vertex"];
const LOGIN: &str = "login:";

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
        let logins: Vec<String> = self.accounts.1.iter().map(|a| a.key()).collect();
        handoff::ranked(&self.config.provider_order, &self.config.providers, &logins)
    }

    pub(super) fn login_words(&self) -> String {
        LOGIN_ROW.join("\t")
    }

    pub fn saved_logins(&self) -> std::collections::HashMap<String, String> {
        self.sessions.logins()
    }

    pub fn keep_login(&mut self, store: &mut Store, id: &str, key: &str) {
        if store.logins.insert(id.into(), key.into()).as_deref() != Some(key) {
            self.sessions.keep_login(id, key);
        }
    }

    pub fn look_at_logins(&self, done: impl FnOnce() + Send + 'static) {
        let states = self.login_states.clone();
        std::thread::spawn(move || {
            let found = crate::accounts::states();
            *states.lock().unwrap() = found;
            done();
        });
    }

    pub fn settle_logins(&mut self) -> Option<String> {
        let gone = self.config.settle_logins(|n| !crate::accounts::gone(n));
        if gone.is_empty() {
            return None;
        }
        self.config.save();
        self.check_cli();
        let said = |(p, name): &(String, String)| format!("The login {name} is gone, so new {} chats use {}", login_rows::provider_name(p), crate::accounts::main_name(p));
        let said = gone.iter().map(said).collect::<Vec<_>>().join(". ");
        (self.notice_ok, self.notice, self.accounts.0) = (false, Some(said.clone()), true);
        Some(said)
    }

    pub(super) fn login_state(&self, key: &str) -> Option<crate::accounts::State> {
        self.login_states.lock().unwrap().get(key).cloned()
    }

    pub fn learn_login(&mut self, key: &str, ids: &[String], whole: bool) {
        let named = ids.iter().filter(|id| provider(id).is_some_and(|p| !p.1.is_empty())).cloned();
        if whole {
            self.login_models.insert(key.into(), named.collect());
        } else if let Some(known) = self.login_models.get_mut(key).filter(|k| !k.is_empty()) {
            known.extend(named);
        }
    }

    pub fn knows_login(&self, key: &str) -> bool {
        self.login_models.contains_key(key)
    }

    pub fn known_models(&self, provider: &str) -> Vec<String> {
        self.login_models.iter().filter(|l| handoff::split(l.0).0 == provider).flat_map(|l| l.1.iter().cloned()).collect()
    }

    pub(super) fn locked_for(&self, target: Option<&Agent>, model: &str) -> Option<String> {
        let own = target.map(|a| self.saved_logins().remove(&a.id).unwrap_or_else(|| handoff::key(&a.model, None)));
        self.locked_on(own.as_deref(), model)
    }

    pub(super) fn locked_on(&self, key: Option<&str>, model: &str) -> Option<String> {
        let Some((p, _)) = provider(model).filter(|_| !crate::make::is(model)) else { return locked(model) };
        let usual = self.default_key(p.id);
        let key = key.filter(|k| handoff::split(k).0 == p.id).unwrap_or(&usual);
        let plan = if key == usual {
            locked(model)
        } else {
            let lacks = |plan: &String| p.id == "codex" && !crate::config::plan_allows(Some(plan), model);
            self.login_state(key).and_then(|s| s.plan).filter(lacks).map(|plan| format!("Not on your ChatGPT {} plan", crate::config::plan_name(&plan)))
        };
        plan.or_else(|| self.login_models.get(key).filter(|l| !l.is_empty() && !l.contains(model)).map(|_| "Not on this login".into()))
    }

    pub fn has_spare(&self, own: &str) -> bool {
        self.ranking().iter().any(|k| k != own && handoff::split(k).0 == handoff::split(own).0)
    }

    pub(super) fn default_key(&self, provider: &str) -> String {
        handoff::join(provider, self.config.login_of(provider))
    }

    pub(super) fn limit_words(&self) -> String {
        LIMIT_ROW.join("\t")
    }

    fn usable(&self, store: &Store, a: &Agent, key: &str, now: u64) -> bool {
        let out = |w: &Window| w.used >= 1.0 && w.resets_at > now;
        let (p, name) = handoff::split(key);
        let claude = p == handoff::CLAUDE;
        let signed = match name {
            _ if claude && key == self.default_key(p) => !store.signed_out,
            None => claude || self.login_state(key).map_or_else(|| self.signed_in(p), |s| s.signed),
            Some(_) => self.login_state(key).is_none_or(|s| s.signed),
        };
        let full = match claude {
            true => store.usage_of(key).is_some_and(|u| out(&u.five_hour) || out(&u.seven_day)),
            false => store.limits.get(key).is_some_and(|l| l.iter().any(|w| out(&w.1))),
        };
        let other = handoff::split(&self.own_key(store, a)).0 != p;
        let stopped = || store.agents.iter().any(|x| x.id != a.id && (other || x.model == a.model) && x.limited_until.is_some_and(|u| u > now && u != u64::MAX) && self.own_key(store, x) == key);
        (claude || self.config.providers.iter().any(|x| x == p)) && signed && !full && !stopped()
    }

    pub fn own_key(&self, store: &Store, a: &Agent) -> String {
        let known = store.logins.get(&a.id).filter(|_| !crate::local::is(&a.model));
        known.cloned().unwrap_or_else(|| handoff::key(&a.model, self.config.account.as_deref().filter(|_| crate::local::claude(&a.model))))
    }

    pub fn continue_on(&mut self, store: &Store, a: &Agent, now: u64) -> Vec<(String, Dest)> {
        self.refresh_accounts();
        let own = self.own_key(store, a);
        let (ranked, tried) = (self.ranking(), self.handoffs.tried(&a.id, Some((&own, a.limited_until.unwrap_or(u64::MAX))), now));
        let ids = |k: &str| models().iter().filter(|m| self.locked_on(Some(k), m.1).is_none()).map(|m| m.1).collect::<Vec<_>>();
        handoff::next(&ranked, &tried, |k| self.usable(store, a, k, now)).map(|k| (k.clone(), handoff::dest(k, &a.model, &ids(k), &self.config.model))).collect()
    }

    pub fn moves_to(&mut self, store: &Store, a: &Agent, now: u64) -> Option<(String, Dest)> {
        let own = self.own_key(store, a);
        let mut all = self.continue_on(store, a, now);
        let pays = |k: &str| self.login_state(k).map_or(self.repos.demo.is_some().then(|| k.contains('/')), |s| s.pays);
        let signed = |k: &str| self.repos.demo.is_some() || self.login_state(k).is_some_and(|s| s.signed);
        all.retain(|(k, _)| signed(k) && handoff::by_itself(&own, k, pays));
        let same = all.iter().position(|(k, _)| self.config.switch_login && handoff::split(k).0 == handoff::split(&own).0);
        let at = same.or((self.config.switch_on_limit && !all.is_empty()).then_some(0))?;
        Some(all.swap_remove(at))
    }

    pub(super) fn fixes(&mut self, ui: &Ui, store: &Store, a: &Agent, now: u64) -> Vec<Fix> {
        let mut all = Vec::new();
        if a.limited_until.is_some_and(|u| u > now) {
            self.refresh_providers(ui);
            for (key, to) in self.continue_on(store, a, now).into_iter().take(2) {
                let name = handoff::login_label(&key);
                let name = if self.has_spare(&key) { name } else { handoff::label(&key) };
                let tip = format!("Starts a new chat on {name} in this folder with this chat's last messages");
                all.push(Fix { label: format!("Continue on {name}"), key: format!("limit-continue:{key}"), tip, to: Some(to) });
            }
        }
        if a.unsent.as_ref().is_none_or(|u| !u.is_empty()) && a.messages.iter().any(|m| m.user && !m.thinking) {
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
        let Some(key) = k.checked_sub(2).and_then(|k| ranks.get(k)) else {
            let (words, id, on) = match k {
                0 => (LOGIN_ROW, "login", &mut self.config.switch_login),
                _ => (LIMIT_ROW, "limit", &mut self.config.switch_on_limit),
            };
            ui.text_in(words[0], label, size, TEXT, Font::Text, Some(view));
            let (tw, th) = (ui.px(30.0), ui.px(16.0));
            let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
            if track.within(&view) {
                ui.switch(&format!("switch:{id}"), track, *on, super::super::KEY);
            }
            ui.hint(shown, words[1]);
            let node = ui.access.len();
            ui.describe(format!("{id}-switch"), Role::CheckBox, words[0], shown);
            ui.access[node].value = Some(if *on { "on" } else { "off" }.into());
            if picked {
                *on = !*on;
                self.config.save();
            }
            return;
        };
        let k = k - 1;
        let name = if self.has_spare(key) { handoff::login_label(key) } else { handoff::label(key) };
        let line = ui.fit(&format!("{k}. {name}"), size, Font::Text, label.w - ui.px(S12 + S8 + 48.0));
        ui.text_in(&line, Rect { x: label.x + ui.px(12.0), w: label.w - ui.px(12.0), ..label }, size, TEXT, Font::Text, Some(view));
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
        if !self.handoff_menu.as_ref().is_some_and(|m| !m.2.closing) && self.quote_menu.as_ref().is_none_or(|m| m.2.closing) {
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
            Some((p, _)) => match self.own_key(store, a) {
                k if k.contains('/') => self.login_state(&k).is_none_or(|s| s.signed),
                _ => self.signed_in(p.id),
            },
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
        let mine = self.own_key(store, a);
        let logins: Vec<String> = self.ranking().into_iter().filter(|k| *k != mine && handoff::split(k).0 == handoff::split(&mine).0).collect();
        let mut groups: Vec<&str> = Vec::new();
        for m in &list {
            if !groups.contains(&name(&m.1)) {
                groups.push(name(&m.1));
            }
        }
        let (mut items, mut ids, mut dim) = (Vec::new(), Vec::new(), Vec::new());
        if !logins.is_empty() {
            items.push(format!("{}Same model, another login", super::super::HEAD));
            ids.push(String::new());
            items.extend(logins.iter().map(|k| handoff::login_label(k)));
            ids.extend(logins.iter().map(|k| format!("{LOGIN}{k}")));
        }
        for g in groups {
            items.push(format!("{}{g}", super::super::HEAD));
            ids.push(String::new());
            for (label, id) in list.iter().filter(|m| name(&m.1) == g) {
                let why = self.locked_on(Some(&mine), id);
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
                let to = match ids[i].strip_prefix(LOGIN) {
                    Some(key) => Some(handoff::dest(key, &own, &[], &self.config.model)),
                    None => (ids[i] != own).then(|| Dest { model: ids[i].clone(), account: None }),
                };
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
