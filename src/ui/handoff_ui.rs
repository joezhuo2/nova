use super::*;
use crate::agents::acp::provider;
use crate::agents::handoff::Dest;

impl Shell {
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
            None => !store.signed_out,
            Some((p, _)) => self.signed_in(p.id),
        };
        signed && !a.limited_until.is_some_and(|u| u > now)
    }

    fn handoff_rows(&self, store: &Store, a: &Agent) -> (Vec<String>, Vec<String>, Vec<usize>, String) {
        let own = if a.model.is_empty() { &self.config.model } else { &a.model };
        let own = own.trim_end_matches("[1m]").to_string();
        let name = |id: &str| provider(id).map_or("Claude", |p| p.0.name);
        let shown = |id: &str| name(id) == name(&own) || provider(id).map_or(!store.signed_out, |p| self.signed_in(p.0.id));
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
            sel.clone_from(&own);
        }
        menu.locked = dim;
        menu.sel = ids.iter().position(|m| *m == sel).unwrap_or(menu.sel);
        let size = ui.px(13.0);
        let widest = items.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
        let width = widest.clamp(ui.px(120.0), ui.px(320.0)) + ui.px(34.0);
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
