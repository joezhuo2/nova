use crate::*;

impl State {
    pub(crate) fn move_goal(&mut self, from: &str, to: &str) {
        if goal::follow(&mut self.shell.goals, from, to) {
            self.shell.save_goal(from);
            self.shell.save_goal(to);
        }
    }

    pub(crate) fn watch_over(&mut self, id: &str, launch: &Launch) {
        self.shell.keep_mode(id, launch.modes.id());
        self.shell.keep_login(&mut self.store, id, &launch.login);
        let (provider, login) = accounts::split(&launch.login);
        if let Some(p) = agents::acp::PROVIDERS.iter().find(|p| p.id == provider && login.is_some() && !self.demo && !self.shell.knows_login(&launch.login)) {
            self.shell.learn_login(&launch.login, &[], true);
            self.discover(p, login.map(String::from));
        }
        let model = launch.model.as_deref().unwrap_or_default();
        let cap = match agents::compact::asked(&launch.args) {
            _ if !local::claude(model) => 0,
            Some(on) => if on { config::COMPACT_AT } else { 0 },
            None => agents::compact::of(model, Some(&launch.folder), &launch.env).at,
        };
        self.store.apply(id, AgentEvent::ContextCap(cap));
        if launch.modes.own(launch.model.as_deref().unwrap_or_default()).persistent {
            self.persisting.insert(id.into(), modes::Watch::new());
        }
    }

    pub(crate) fn persist(&mut self, id: &str, result: &Value) {
        if self.shell.goals.get(id).is_some_and(goal::Goal::working) {
            return;
        }
        let Some(a) = self.store.get(id) else { return };
        let held = a.limited_until.is_some_and(|u| u > context::now()) || self.shell.config.paused(id) || self.shell.has_queued(id);
        let Some(w) = self.persisting.get_mut(id) else { return };
        match w.turn_end(result, !a.tasks.is_empty()) {
            modes::Next::Send(text) if !held => _ = self.deliver_text(id, text),
            modes::Next::Stop(why) => self.store.apply(id, AgentEvent::Text(Message { user: false, text: format!("**Persistent mode stopped:** {why}. Send a message to carry on."), ..Default::default() })),
            _ => {}
        }
    }

    pub(crate) fn halt_goal(&mut self, id: &str, why: &str) {
        if let Some(g) = self.shell.goals.get_mut(id).filter(|g| g.working()) {
            g.halt(why);
            self.shell.save_goal(id);
        }
    }

    pub(crate) fn goal(&mut self, id: &str, what: goal::Do) {
        if matches!(what, goal::Do::Pause | goal::Do::Resume) && !self.shell.goals.get_mut(id).is_some_and(goal::Goal::press) {
            return;
        }
        match what {
            goal::Do::Edit => return,
            goal::Do::Pause => return self.halt_goal(id, "you paused it"),
            goal::Do::Clear => _ = self.shell.goals.remove(id),
            goal::Do::Resume => {
                let Some(g) = self.shell.goals.get_mut(id) else { return };
                g.resume();
                self.push_goal(id);
            }
        }
        self.shell.save_goal(id);
    }

    pub(crate) fn set_goal(&mut self, id: &str, text: &str) {
        let live = self.demo || self.drivers.iter().any(|d| d.id == id);
        let why = match self.store.get(id) {
            None => return,
            Some(a) if make::is(&a.model) => Some(NO_GOAL),
            Some(a) if a.cloud.is_some() => Some("This is a cloud session: teleport it first to set a goal here"),
            Some(a) if !live && a.busy() => Some("Another program is running this session: set the goal when it is idle"),
            _ => None,
        };
        if let Some(why) = why.or_else(|| goal::long(text).then_some(goal::LONG)) {
            self.shell.set_draft(&mut self.ui, id.into(), &format!("/goal {text}"));
            return (self.shell.notice_ok, self.shell.notice) = (false, Some(why.into()));
        }
        let g = self.shell.goals.entry(id.into()).or_insert_with(|| goal::Goal::new(text));
        g.edit(text);
        g.typed = true;
        self.push_goal(id);
        self.shell.save_goal(id);
    }

    fn push_goal(&mut self, id: &str) {
        let busy = self.store.get(id).is_some_and(Agent::busy);
        if self.shell.config.paused(id) {
            return self.halt_goal(id, "its project is paused");
        }
        if let Some(g) = self.shell.goals.get_mut(id).filter(|_| !busy) {
            g.push();
            self.advance();
        }
    }

    pub(crate) fn advance(&mut self) {
        let _step = stall::step("goals");
        let due: Vec<String> = self.shell.goals.iter().filter(|(id, g)| g.is_due() && !unread_report(&self.calling, id)).map(|(id, _)| id.clone()).collect();
        for id in due {
            if !self.drivers.iter().any(|d| d.id == id) && !self.ready(&id) {
                continue;
            }
            let Some(a) = self.store.get(&id) else { continue };
            let limit = goal::Limit::of(a.limited_until, a.status == Status::Error, self.resets.iter().any(|r| r.0 == id), context::now());
            let mine = |x: &&Agent| x.id == id || root_of(&self.store, &x.id) == id;
            let helps = |t: &agents::Task| t.kind.contains("agent") || t.kind.contains("workflow");
            let seen = goal::Seen {
                busy: a.busy() || self.restarts.contains(&id) || self.shell.handoff.as_deref() == Some(id.as_str()),
                asks: self.store.agents.iter().filter(mine).any(|x| x.pending_permission.is_some()),
                agents: a.tasks.iter().any(helps),
                shells: !a.tasks.is_empty() || self.store.agents.iter().filter(mine).any(|x| x.id != id && x.busy()),
                queued: self.shell.has_queued(&id),
                held: self.shell.config.paused(&id),
                failed: a.status == Status::Error,
                limited: limit.is_some(),
                resets: limit == Some(goal::Limit::Resets) && (self.shell.config.continue_on_reset || self.persisting.contains_key(&id)),
            };
            let reply = a.messages.iter().rev().take_while(|m| !m.user).find(|m| !m.thinking && !m.note && !m.text.trim().is_empty()).map(|m| m.text.clone()).unwrap_or_default();
            let next = match self.shell.goals.get_mut(&id) {
                Some(g) => g.next(seen, &reply),
                None => continue,
            };
            match next {
                goal::Next::Wait => {}
                goal::Next::Rest => self.shell.save_goal(&id),
                goal::Next::Send(text) => self.send_goal(&id, &text),
            }
        }
    }

    fn send_goal(&mut self, id: &str, text: &str) {
        let at = self.store.get(id).map(|a| a.past.len() + a.messages.len());
        let n = self.drivers.len();
        match self.shell.goals.get_mut(id).is_some_and(|g| std::mem::take(&mut g.typed)) {
            true => _ = self.pass(id, text),
            false => _ = self.send_own(id, text, false),
        }
        let to = match self.shell.goals.contains_key(id) {
            true => id.to_string(),
            false => self.drivers.get(n).map(|d| d.id.clone()).unwrap_or_default(),
        };
        if self.store.get(&to).is_some_and(Agent::busy) {
            if let Some(g) = self.shell.goals.get_mut(&to) {
                g.sent(at);
            }
        } else {
            self.halt_goal(&to, "the agent could not be reached");
        }
        self.shell.save_goal(&to);
    }
}
