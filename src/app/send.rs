use crate::*;

const BUDGET_EVERY: Duration = Duration::from_secs(60);

impl State {
    pub(crate) fn stop(&mut self, id: &str) {
        let root = root_of(&self.store, id).to_string();
        if let Some(w) = self.persisting.get_mut(&root) {
            w.stop();
        }
        self.limit_seen(&root);
        self.halt_goal(&root, "you stopped it");
        self.left_loop(&root, "the user stopped the {who}");
        if self.store.get(&root).is_some_and(Agent::busy) {
            if let Some(s) = self.booting.remove(&root) {
                self.starts.insert(root.clone(), s);
            }
            if self.starts.contains_key(&root) {
                self.drivers.iter_mut().filter(|d| d.id == root).for_each(|d| d.tree = true);
                return self.start_failed(&root, &serde_json::json!({"stopped": true}));
            }
        }
        if let Some(Err(e)) = self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.interrupt()) {
            self.shell.notice = Some(format!("Could not stop: {e}"));
        }
        if self.shell.handoff.as_deref() == Some(root.as_str()) {
            self.shell.handoff = None;
            (self.shell.notice_ok, self.shell.notice) = (false, Some("Handoff stopped, so no new chat was started".into()));
        }
    }

    pub(crate) fn deliver_now(&mut self, id: &str, uuid: &str) {
        let remote = self.store.get(id).is_some_and(|a| a.remote.is_some() && a.status == Status::Working);
        if remote && self.shell.handoff.as_deref() != Some(id) {
            if let Some(d) = self.drivers.iter_mut().find(|d| d.id == id) {
                let _ = d.steer(uuid);
            }
        }
    }

    pub(crate) fn said(&mut self, id: &str, text: &str, uuid: Option<String>) {
        let edits = self.store.get(id).map_or(0, |a| a.edits);
        self.edited.entry(id.into()).or_insert(edits);
        if let Some(t) = self.shell.config.thread(id).filter(|t| t.resolved) {
            t.resolved = false;
            self.shell.config.save();
        }
        if let (Some(s), Some(id)) = (self.start_of(id), uuid.clone()) {
            s.sent.push(Sent { id, text: text.into(), keep: false });
        }
        let by = agents::relay::by(text);
        let text = agents::relay::shown(text).unwrap_or_else(|| text.into());
        let streamed = uuid.is_some() && self.store.get(id).is_some_and(|a| agents::acp::provider(&a.model).is_none());
        if streamed && self.store.get(id).is_some_and(|a| a.status != Status::Working) {
            self.store.apply(id, AgentEvent::Doing("Sending your prompt".into()));
        }
        self.store.apply(id, AgentEvent::Text(Message { user: true, text, thinking: false, id: uuid, unread: streamed, by, ..Default::default() }));
        self.store.apply(id, AgentEvent::Status(Status::Working));
        self.scene.sync(&self.store);
    }

    pub(crate) fn send(&mut self, id: &str, text: &str) {
        if !self.ours {
            self.left_loop(id, "the user wrote to the {who}");
        }
        if !self.pass(id, text) && !goal::is(text) {
            self.shell.set_draft(&mut self.ui, id.into(), text);
        }
    }

    pub(crate) fn pass(&mut self, id: &str, text: &str) -> bool {
        let project = self.shell.config.project_of(id);
        if let Some(p) = project.filter(|p| p.paused) {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{} is paused: resume it on its Projects card to send messages", privacy::project(&p.name))));
            return false;
        }
        if let Some(folder) = self.store.get(id).map(|a| a.folder.clone())
            && self.overspent(&folder)
        {
            return false;
        }
        let project = self.shell.config.project_of(id);
        if let Some(args) = goal::command(text) {
            self.slash(Some(id.into()), "goal", args);
            return true;
        }
        if let Some(w) = self.persisting.get_mut(id) {
            w.asked();
        }
        if let Some(g) = self.shell.goals.get_mut(id).filter(|_| !goal::is(text)) {
            g.asked();
        }
        let first = project.filter(|p| p.coordinator == id && self.store.get(id).is_some_and(|a| a.messages.is_empty()));
        let text = &first.map_or(text.to_string(), |p| self.shell.config.with_pins(&p.folder, text));
        self.deliver_text(id, text)
    }

    pub(crate) fn send_own(&mut self, id: &str, text: &str, keep: bool) -> Option<String> {
        let n = self.drivers.len();
        let was = std::mem::replace(&mut self.ours, true);
        let passed = self.quoting(|s| s.pass(id, text));
        self.ours = was;
        if !passed {
            return None;
        }
        let id = self.drivers.get(n).map_or(id.into(), |d| d.id.clone());
        if let Some(m) = self.start_of(&id).and_then(|s| s.sent.last_mut()).filter(|m| m.text.ends_with(text)) {
            m.keep = keep;
            if !keep {
                m.text.clear();
            }
        }
        Some(id)
    }

    pub(crate) fn deliver_text(&mut self, id: &str, text: &str) -> bool {
        let _step = stall::step("a message");
        let told = if self.unmoded.remove(id) { format!("{}\n\n{text}", modes::ULTRA_OFF) } else { text.to_string() };
        let note = self.shell.role_due(id, text).filter(|_| !self.store.get(id).is_some_and(|a| make::is(&a.model)));
        let lessons = self.store.get(id).and_then(|a| self.lessons_for(id, (&a.home, &a.model), text));
        let told = format!("{told}{}{}", note.as_deref().unwrap_or_default(), lessons.as_ref().map_or("", |l| &l.0));
        let sent = self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.prompt(&told, !self.quoted));
        match sent {
            Some(Ok(uuid)) => {
                if note.is_some() {
                    self.shell.role_told(id);
                }
                self.lessons_told(id, lessons);
                self.said(id, text, Some(uuid));
            }
            Some(Err(e)) => {
                (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not send: {e}")));
                return false;
            }
            None if self.demo => self.said(id, text, None),
            None if self.restarts.iter().any(|r| r == id) => {
                (self.shell.notice_ok, self.shell.notice) = (false, Some("The session is restarting: send again in a moment".into()));
                return false;
            }
            None => return self.resume(id, text),
        }
        true
    }

    pub(crate) fn learns(&self) -> bool {
        self.shell.config.lessons && !self.demo
    }

    pub(crate) fn lessons_for(&self, id: &str, (home, model): (&std::path::Path, &str), text: &str) -> Option<(String, Vec<String>)> {
        if !self.learns() || make::is(model) {
            return None;
        }
        let files: Vec<&str> = self.store.get(id).into_iter().flat_map(|a| a.steps.iter().rev().take(20)).map(|s| s.path.as_str()).filter(|p| !p.is_empty()).collect();
        lessons::note(&self.shell.lessons, id, (home, lessons::model(model)), text, &files)
    }

    pub(crate) fn lessons_told(&self, id: &str, said: Option<(String, Vec<String>)>) {
        if let Some((a, (_, ids))) = self.store.get(id).zip(said) {
            lessons::told(&self.shell.lessons, id, (&a.home, lessons::model(&a.model)), &ids);
        }
    }

    pub(crate) fn noticed(&self, id: &str, kind: &'static str, text: &str) {
        if self.learns() {
            lessons::signal(&self.shell.lessons, root_of(&self.store, id), kind, text);
        }
    }

    pub(crate) fn learn(&self, id: &str) {
        let Some(a) = self.store.get(id).filter(|a| self.learns() && a.parent.is_none()) else { return };
        let closing = a.messages.iter().rev().find(|m| !m.user && !m.thinking && !m.marker).map_or(String::new(), |m| m.text.clone());
        let turn = lessons::Turn { chat: a.id.clone(), title: a.title.clone(), model: lessons::model(&a.model).into(), home: a.home.clone(), closing, mask: privacy::mask() };
        let (hub, proxy) = (self.shell.lessons.clone(), self.proxy.clone());
        let Some(input) = lessons::take(&hub, &turn, util::now()) else { return };
        let env = self.shell.config.agent_env();
        std::thread::spawn(move || {
            lessons::took(&hub, &turn, lessons::ask(&env, &input), util::now());
            _ = proxy.send_event(UserEvent::Lines);
        });
    }

    pub(crate) fn config_of(&self, id: &str) -> Config {
        let mut c = self.shell.config.clone();
        if let Some(mode) = self.shell.moded.get(id) {
            c.set_mode(mode);
        }
        match self.shell.config.project_of(id).map(|p| p.coordinator == id) {
            Some(true) => c.as_lead(),
            Some(false) => c.as_thread(true),
            None => {}
        }
        let model = self.store.get(id).map_or("", |a| a.model.as_str());
        c.stay_on(self.store.logins.get(id).map(String::as_str), model, accounts::exists);
        c
    }

    pub(crate) fn ultra(&self, id: &str) -> bool {
        self.shell.moded.get(id).is_some_and(|m| m == modes::ULTRACODE)
    }

    pub(crate) fn unmode(&mut self, id: &str) {
        let Some((name, mode)) = self.shell.moded.get(id).and_then(|m| config::WORK_MODES.into_iter().find(|w| w.1 == m)) else { return };
        self.shell.keep_mode(id, config::NO_MODE);
        self.persisting.remove(id);
        if mode != modes::ULTRACODE {
            let effort = self.shell.config.effort.clone();
            if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == id && mode == "feather" && a.effort.as_deref() == Some("low")) {
                a.effort = Some(effort);
            }
            let busy = self.store.get(id).is_some_and(|a| a.busy() || !a.tasks.is_empty());
            if self.drivers.iter().any(|d| d.id == id) && !self.restarts.iter().any(|r| r == id) {
                self.restarts.push(id.into());
                self.restart_idle();
            }
            let when = if busy { " once this turn and its background tasks end" } else { "" };
            return (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("{name} mode is off for this chat{when}")));
        }
        let claude = self.store.get(id).is_none_or(|a| modes::claude(&a.model));
        if let Some(d) = self.drivers.iter_mut().find(|d| d.id == id) {
            match claude {
                true => _ = d.set_ultracode(false),
                false => _ = self.unmoded.insert(id.into()),
            }
        }
        (self.shell.notice_ok, self.shell.notice) = (true, Some("Ultracode is off for this chat".into()));
    }

    /// False while the loader thread still reads the chat's long transcript; what needs all of it asks again at the next poll.
    pub(crate) fn ready(&mut self, id: &str) -> bool {
        let root = root_of(&self.store, id).to_string();
        let read = |s: &Self| s.watchers.iter().any(|w| w.reading(&root));
        if self.store.get(&root).is_none_or(|a| !a.lean) || (self.shell.reading.contains(&root) && !read(self)) {
            self.shell.reading.remove(&root);
            return true;
        }
        self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, &root, false));
        if read(self) {
            self.shell.reading.insert(root);
            return false;
        }
        true
    }

    /// Hands back an action whose chat is ready, or keeps it until then: a message waits in the chat's queue, where a restart does not lose it.
    pub(crate) fn when_read(&mut self, action: Action) -> Option<Action> {
        let id = match &action {
            Action::Send(id, _) | Action::Rewind(id, ..) | Action::Handoff(id, _) => id.clone(),
            _ => return Some(action),
        };
        let again = self.shell.reading.contains(&id);
        if self.drivers.iter().any(|d| d.id == id) || self.ready(&id) {
            return Some(action);
        }
        let said = match action {
            Action::Send(_, text) => {
                self.shell.hold(&id, &text, !again);
                "Reading this long chat, then your message is sent"
            }
            _ => {
                if !self.later.iter().any(|l| l.0 == id) {
                    self.later.push((id, action));
                }
                "Reading this long chat first"
            }
        };
        (self.shell.notice_ok, self.shell.notice) = (true, Some(said.into()));
        None
    }

    pub(crate) fn awaits_read(&self) -> bool {
        !self.shell.reading.is_empty() || !self.promoting.is_empty() || self.resuming.is_some()
    }

    pub(crate) fn act_later(&mut self) {
        for id in self.shell.reading.clone() {
            self.ready(&id);
        }
        let (wait, read): (Vec<_>, Vec<_>) = std::mem::take(&mut self.later).into_iter().partition(|l| self.shell.reading.contains(&l.0));
        self.later = wait;
        read.into_iter().for_each(|(_, action)| self.act(Some(action)));
    }

    pub(crate) fn whole(&mut self, id: &str) {
        self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, id, true));
    }

    pub(crate) fn ping(&mut self, from: Option<&str>, picks: Vec<ping::Pick>, text: &str) {
        if let Some(id) = from {
            self.whole(id);
        }
        let (source, many, mut failed) = (from.and_then(|id| self.store.get(id)).cloned(), picks.len() > 1, 0);
        for pick in &picks {
            let (mut c, prompt) = match &source {
                Some(a) => {
                    let name = agents::acp::provider(&a.model).map_or("Claude", |p| p.0.name);
                    let said: Vec<(bool, &str)> = a.messages.iter().filter(|m| !m.thinking && !m.aside()).map(|m| (m.user, m.text.as_str())).collect();
                    let to = agents::handoff::Dest { model: pick.model.clone(), account: None };
                    (self.handoff_config(a, Some(to)), agents::handoff::carried(&a.title, name, ping::WHY, &said, text))
                }
                None => {
                    let c = self.shell.config.clone();
                    (Config { model: pick.model.clone(), worktree: c.worktree || many, ..c }, text.to_string())
                }
            };
            if let Some(e) = &pick.effort {
                c.effort = e.clone();
            }
            let Some(new) = self.launch_as(c, &prompt, true) else {
                failed += 1;
                continue;
            };
            if source.is_some()
                && let Some(m) = self.starts.get_mut(&new).and_then(|s| s.sent.last_mut())
            {
                m.text = text.into();
            }
            self.store.apply(&new, AgentEvent::Title(format!("{}: {}", pick.name, agents::named(text))));
            self.scene.sync(&self.store);
            self.shell.open_beside(&mut self.ui, new);
        }
        if failed == picks.len() {
            match from {
                Some(id) => self.shell.set_draft(&mut self.ui, id.into(), text),
                None => self.shell.open_prompt(&mut self.ui, text),
            }
        }
    }

    fn second_pick(&self, a: &agents::Agent) -> Option<ping::Pick> {
        let (c, choices) = (&self.shell.config, self.shell.config.model_choices());
        if !c.second_model.trim().is_empty() {
            return ping::said(&c.second_model, c, &choices);
        }
        let of = |id: &str| agents::acp::provider(id).map(|p| p.0.id);
        let other = choices.iter().find(|m| of(&m.1) != of(&a.model)).or_else(|| choices.iter().find(|m| m.1 != a.model))?;
        Some(ping::Pick { model: other.1.clone(), name: other.0.clone(), effort: None })
    }

    pub(crate) fn second(&mut self, id: &str) {
        self.whole(id);
        let Some(a) = self.store.get(id).cloned() else { return };
        let Some(pick) = self.second_pick(&a) else {
            (self.shell.notice_ok, self.shell.notice) = (false, Some("There is no other model for a second opinion: set one in Settings > Behaviour".into()));
            return;
        };
        let asked = a.messages.iter().rev().find(|m| m.typed()).map_or("", |m| m.text.as_str());
        let reply = a.messages.iter().rev().find(|m| !m.user && !m.aside()).map_or("", |m| m.text.as_str());
        let mut c = self.handoff_config(&a, Some(agents::handoff::Dest { model: pick.model.clone(), account: None }));
        (c.mode, c.role, c.ultracode) = ("manual".into(), String::new(), false);
        if let Some(e) = pick.effort {
            c.effort = e;
        }
        let prompt = ping::second(asked, reply, &a.files.keys().cloned().collect::<Vec<_>>());
        let Some(new) = self.quoting(|s| s.launch_as(c, &prompt, false)) else { return };
        self.store.apply(&new, AgentEvent::Title(format!("Second opinion: {}", a.title)));
        self.store.called.insert(new.clone(), id.into());
        self.shell.team.started(&new, id);
        self.shell.team.save();
        self.seconds.insert(new, pick.name.clone());
        self.scene.sync(&self.store);
        (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("{} is reading the changes for a second opinion", pick.name)));
    }

    pub(crate) fn seconded(&mut self, fired: &[(String, Alert)]) {
        if fired.iter().any(|f| f.1 == Alert::Finished) {
            self.budgets();
        }
        for (id, kind) in fired.iter().filter(|f| matches!(f.1, Alert::Finished | Alert::Failed)) {
            if let Some(name) = self.seconds.remove(id) {
                let said = self.store.get(id).and_then(|a| a.messages.iter().rev().find(|m| !m.user && !m.aside() && !m.marker)).map(|m| m.text.clone());
                let Some(caller) = self.store.called.get(id).cloned() else { continue };
                let (ok, text) = match said.filter(|_| *kind == Alert::Finished) {
                    Some(t) => (true, format!("**Second opinion from {name}**\n\n{t}")),
                    None => (false, format!("{name} could not give a second opinion: open its chat to see why")),
                };
                let first = text.lines().filter(|l| !l.is_empty()).nth(1).map_or_else(|| text.clone(), |l| format!("{name}: {l}"));
                (self.shell.notice_ok, self.shell.notice) = (ok, Some(ui::inspect::short(&first, 140).to_string()));
                self.store.apply(&caller, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
                continue;
            }
            let edits = self.store.get(id).map_or(0, |a| a.edits);
            let before = self.edited.remove(id).unwrap_or(edits);
            let c = &self.shell.config;
            let plain = self.store.get(id).is_some_and(|a| a.parent.is_none()) && self.drivers.iter().any(|d| d.id == *id);
            let led = self.store.called.contains_key(id) || self.shell.goals.contains_key(id) || c.projects.iter().any(|p| p.coordinator == *id);
            if c.second_opinion && *kind == Alert::Finished && edits > before && plain && !led && !self.demo {
                self.second(id);
            }
        }
    }

    pub(crate) fn budgets(&mut self) {
        let c = &self.shell.config;
        if self.demo || !c.projects.iter().any(|p| budget::limits(p).iter().any(Option::is_some)) {
            self.shell.config.over.clear();
            return;
        }
        let files = lock(&self.shell.history.hub).files.clone();
        let (now, offset) = (util::now(), platform::utc_offset());
        let over = c.projects.iter().filter(|p| budget::limits(p).iter().any(Option::is_some)).filter_map(|p| Some((p.folder.clone(), budget::over(p, budget::spent(&files, &p.folder.display().to_string(), now, offset))?)));
        self.shell.config.over = over.collect();
        if self.budgeted.is_none_or(|t| t.elapsed() > BUDGET_EVERY) {
            self.budgeted = Some(Instant::now());
            self.shell.read_usage();
        }
    }

    pub(crate) fn overspent(&mut self, folder: &std::path::Path) -> bool {
        self.budgets();
        let home = config::home_of(folder);
        let c = &self.shell.config;
        let Some((at, why)) = c.over.iter().find(|o| home.starts_with(&o.0)) else { return false };
        let name = c.projects.iter().find(|p| p.folder == *at).map_or(String::new(), |p| privacy::project(&p.name).to_string());
        (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{name} {why}")));
        true
    }
}
