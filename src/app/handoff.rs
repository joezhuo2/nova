use crate::*;

impl State {
    pub(crate) fn carry(&mut self, id: &str, text: &str, to: Option<agents::handoff::Dest>, skip: &str) -> Option<String> {
        self.whole(id);
        let a = self.store.get(id).filter(|_| !text.is_empty())?;
        let said: Vec<(bool, &str)> = a.messages.iter().filter(|m| !m.thinking && m.text != skip && !m.text.starts_with(agents::handoff::MOVED)).map(|m| (m.user, m.text.as_str())).collect();
        let name = agents::acp::provider(&a.model).map_or("Claude", |p| p.0.name);
        let why = match a.limited_until.filter(|u| *u > context::now()) {
            Some(until) => format!("stopped because {}", agents::handoff::stopped(&self.shell.own_key(&self.store, a), until)),
            None => format!("{name} could not resume"),
        };
        let (prompt, title) = (agents::handoff::carried(&a.title, name, &why, &said, text), agents::handoff::titled(&a.title));
        let config = self.handoff_config(a, to);
        self.rejoin(id, self.store.called.contains_key(id));
        let new = self.launch_as(config, &prompt, true);
        self.joining = None;
        let new = new?;
        self.relink(id, &new);
        self.move_goal(id, &new);
        if let Some(m) = self.starts.get_mut(&new).and_then(|s| s.sent.last_mut()) {
            m.text = if text == agents::handoff::CARRY_ON { String::new() } else { text.into() };
        }
        self.store.apply(&new, AgentEvent::Title(title));
        self.scene.sync(&self.store);
        self.shell.follow(&mut self.ui, id, &new);
        Some(new)
    }

    pub(crate) fn handoff(&mut self, id: &str, to: Option<agents::handoff::Dest>) {
        if self.demo || self.shell.config.paused(id) {
            self.shell.handoff = None;
            let said = if self.demo { "The demo hands off nothing" } else { "This project is paused: resume it on its Projects card first" };
            return (self.shell.notice_ok, self.shell.notice) = (self.demo, Some(said.into()));
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if !self.store.get(id).is_some_and(|a| self.shell.can_answer(&self.store, a, now)) {
            self.shell.handoff = None;
            if let Some(new) = self.carry(id, agents::handoff::CARRY_ON, to.clone(), "") {
                self.took_over(id, &new);
                self.shell.open_aimed(&mut self.ui, new);
            }
            return;
        }
        self.shell.handoffs.to = to;
        if self.drivers.iter().any(|d| d.id == id) {
            _ = self.send_own(id, agents::handoff::PROMPT, false);
        }
        if !self.store.get(id).is_some_and(|a| a.busy()) {
            self.shell.handoff = None;
        }
    }

    pub(crate) fn await_reset(&mut self, id: &str) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.resets.retain(|r| r.0 != id);
        let until = self.store.get(id).filter(|a| a.parent.is_none()).and_then(|a| a.limited_until).filter(|u| *u > now && *u != u64::MAX);
        self.resets.extend(until.map(|u| (id.to_string(), u)));
    }

    pub(crate) fn continue_reset(&mut self) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let Some(k) = self.resets.iter().position(|r| agents::handoff::reset(r.1, now) && !self.shell.config.paused(&r.0)) else { return };
        let (id, until) = self.resets.remove(k);
        let waits = self.store.get(&id).is_some_and(|a| a.limited_until == Some(until) && !a.busy() && a.pending_permission.is_none());
        if (self.shell.config.continue_on_reset || self.persisting.contains_key(&id)) && waits && (self.demo || self.drivers.iter().any(|d| d.id == id)) {
            _ = self.send_own(&id, agents::handoff::RESET, true);
            _ = self.notify(toast::note(toast::Kind::Limit, "Usage limit reset", "A chat that stopped on its usage limit is carrying on"));
        }
    }

    fn took_over(&mut self, from: &str, new: &str) {
        self.resets.retain(|r| r.0 != from);
        self.limit_seen(from);
        let now = context::now();
        let Some(a) = self.store.get(from) else { return };
        let own = self.shell.own_key(&self.store, a);
        let tried = self.shell.handoffs.tried(from, a.limited_until.filter(|u| *u > now).map(|u| (own.as_str(), u)), now);
        self.shell.handoffs.started(new, tried);
    }

    pub(crate) fn limit_seen(&mut self, id: &str) -> bool {
        self.store.get(id).and_then(|a| a.limited_until).is_some_and(|until| self.shell.handoffs.first(id, until))
    }

    pub(crate) fn on_limit(&mut self, id: &str) {
        let limited = self.store.get(id).is_some_and(|a| a.parent.is_none() && a.limited_until.is_some_and(|u| u > context::now()));
        if self.demo {
            self.move_on(id);
        } else if limited && (self.shell.config.switch_login || self.shell.config.switch_on_limit) {
            let (tx, proxy, id) = (self.lines.0.clone(), self.proxy.clone(), id.to_string());
            self.shell.look_at_logins(move || {
                let _ = tx.send((id, Some(serde_json::json!({"type": "nova_logins"}))));
                let _ = proxy.send_event(UserEvent::Lines);
            });
        }
    }

    pub(crate) fn move_on(&mut self, id: &str) {
        let now = context::now();
        let Some(a) = self.store.get(id).filter(|a| a.parent.is_none() && !a.busy() && a.pending_permission.is_none()).cloned() else { return };
        let Some(until) = a.limited_until.filter(|u| *u > now) else { return };
        let (logins, providers) = (self.shell.config.switch_login, self.shell.config.switch_on_limit);
        if !(logins || providers) || !self.limit_seen(id) {
            return;
        }
        let own = self.shell.own_key(&self.store, &a);
        let why = agents::handoff::stopped(&own, until);
        let said = match self.shell.moves_to(&self.store, &a, now) {
            None if !providers && !self.shell.has_spare(&own) => return,
            None => format!("{why} and no other {} has usage left, so this chat waits for the limit to reset", if providers { "provider".into() } else { format!("{} login", ui::bar::provider_name(accounts::split(&own).0)) }),
            Some((key, _)) if self.demo => format!("{why}: outside the demo this chat would continue on {}", agents::handoff::login_label(&key)),
            Some((key, to)) => {
                let Some(new) = self.carry(id, agents::handoff::CARRY_ON, Some(to), "") else { return };
                self.took_over(id, &new);
                let on = agents::handoff::login_label(&key);
                for chat in [id, new.as_str()] {
                    self.store.apply(chat, AgentEvent::Text(Message { user: false, text: format!("{}{on}:** {why}.", agents::handoff::MOVED), ..Default::default() }));
                }
                format!("{why}, so this chat carries on in a new chat on {on}")
            }
        };
        (self.shell.notice_ok, self.shell.notice) = (false, Some(said.clone()));
        _ = self.notify(toast::note(toast::Kind::Limit, "Usage limit reached", &said));
    }

    pub(crate) fn handoff_config(&self, a: &agents::Agent, to: Option<agents::handoff::Dest>) -> Config {
        let mut c = self.config_of(&a.id);
        let given = |s: &str, or: &str| if s.is_empty() { or.to_string() } else { s.to_string() };
        let model = to.as_ref().map_or_else(|| given(&a.model, &c.model), |d| d.model.clone());
        if let Some(name) = to.and_then(|d| d.account) {
            c.use_login(agents::acp::provider(&model).map_or(accounts::CLAUDE, |p| p.0.id), Some(&name));
        }
        Config { folder: Some(config::carried_to(&a.folder, &a.home)), worktree: false, model, effort: a.effort.clone().unwrap_or_else(|| c.effort.clone()), mode: given(&a.mode, &c.mode), chrome: a.chrome.unwrap_or(c.chrome), role: self.shell.role_of(&a.id).into(), ..c }
    }

    pub(crate) fn finish_handoff(&mut self, id: &str, line: &Value) {
        self.shell.handoff = None;
        let to = self.shell.handoffs.to.take();
        let Some(a) = self.store.get(id) else { return };
        let (title, c) = (a.title.clone(), a.clone());
        let said = c.messages.iter().rev().take_while(|m| !m.user).find(|m| !m.thinking).map(|m| m.text.as_str());
        match agents::handoff::continuation(&title, line, said) {
            Ok(text) => {
                let config = self.handoff_config(&c, to.clone());
                let called = self.store.called.contains_key(id);
                let tools = self.rejoin(id, called) || !called;
                let new = self.launch_as(config, &text, tools);
                self.joining = None;
                let Some(new) = new else { return };
                if let Some(s) = self.starts.get_mut(&new) {
                    s.sent.clear();
                }
                self.relink(id, &new);
                self.move_goal(id, &new);
                self.took_over(id, &new);
                self.store.apply(&new, AgentEvent::Title(agents::handoff::titled(&title)));
                self.scene.sync(&self.store);
                self.shell.open_aimed(&mut self.ui, new);
            }
            Err(e) => (self.shell.notice_ok, self.shell.notice) = (false, Some(e)),
        }
    }
}
