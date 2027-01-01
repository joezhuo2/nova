use crate::*;

impl State {
    pub(crate) fn resolve(&mut self, id: &str, on: bool) {
        if let Some(t) = self.shell.config.thread(id) {
            t.resolved = on;
            self.shell.config.save();
        }
        if on {
            self.reports.retain(|r| r.chat != id);
            self.owed.remove(id);
            self.drivers.retain(|d| d.id != id);
            if let Some(a) = self.store.get(id) {
                self.shell.joint.remember(id, &a.folder);
            }
            self.left_loop(id, "the user resolved the {who}");
            self.shell.team.held.remove(id);
            if self.shell.team.finish(id) {
                self.shell.team.save();
            }
        }
    }

    pub(crate) fn left_loop(&mut self, id: &str, why: &str) {
        self.shell.team.forms.remove(id);
        if self.shell.team.live(id).is_some() && self.shell.team.end(id, why, false) {
            self.shell.team.save();
        }
    }

    fn files_results(&self, id: &str) -> bool {
        self.calls.as_ref().is_some_and(|s| s.has(id)) && !self.store.get(id).is_some_and(|a| make::is(&a.model))
    }

    pub(crate) fn limited(&self, id: &str) -> bool {
        self.store.get(id).is_some_and(|a| goal::Limit::of(a.limited_until, a.status == Status::Error, false, util::now()).is_some())
    }

    pub(crate) fn runs(&self, id: &str) -> team::Runs {
        let helps = |t: &agents::Task| t.kind.contains("agent") || t.kind.contains("workflow");
        let tasks = self.store.get(id).map_or(&[][..], |a| &a.tasks);
        match tasks.iter().any(helps) || self.store.agents.iter().any(|x| x.id != id && x.busy() && root_of(&self.store, &x.id) == id) {
            true => team::Runs::Agent,
            false if tasks.is_empty() => team::Runs::Nothing,
            false => team::Runs::Command,
        }
    }

    pub(crate) fn thread_ended(&mut self, chat: &str) -> bool {
        let Some(a) = self.store.get(chat) else { return false };
        let (failed, looped, files) = (a.status == Status::Error, self.shell.team.working(chat).is_some(), self.files_results(chat));
        let why = match () {
            _ if self.shell.config.paused(chat) => Some("the user paused the project"),
            _ if self.limited(chat) => Some("the {who} hit a usage limit"),
            _ if failed => Some("the {who} stopped with an error"),
            _ if !self.demo && !self.drivers.iter().any(|d| d.id == chat) => Some("the {who}'s process ended"),
            _ => None,
        };
        if let Some(why) = why {
            self.shell.team.held.remove(chat);
            if looped && self.shell.team.halt(chat, why) {
                self.shell.team.save();
            }
            return false;
        }
        if self.shell.has_queued(chat) {
            self.shell.team.held.remove(chat);
            self.left_loop(chat, "the user wrote to the {who}");
            return false;
        }
        let runs = if looped || files { self.runs(chat) } else { team::Runs::Nothing };
        match self.shell.team.step(chat, runs, Instant::now()) {
            team::Step::Wait => {
                self.owed.insert(chat.into());
                return true;
            }
            team::Step::Ask => {
                if let Some(id) = files.then(|| self.send_own(chat, &team::ask(), false)).flatten() {
                    self.shell.team.forms.insert(id.clone(), team::Form::Asked);
                    self.owed.insert(id);
                    return true;
                }
                self.shell.team.forms.insert(chat.into(), team::Form::Missing);
            }
            team::Step::Go => {}
        }
        if looped {
            self.look_at(chat);
        }
        looped
    }

    fn look_at(&mut self, chat: &str) {
        let Some(l) = self.shell.team.live(chat).cloned() else { return };
        let Some(folder) = self.store.get(&l.builder).or_else(|| self.store.get(chat)).map(agents::Agent::here) else { return };
        let (tx, proxy, id) = (self.team.0.clone(), self.proxy.clone(), chat.to_string());
        if !self.shell.team.looking.insert(id.clone()) {
            return;
        }
        std::thread::spawn(move || {
            let last = team::look(&folder, &l.base);
            let first = if l.first == l.base { last.clone() } else { team::look(&folder, &l.first) };
            _ = tx.send(team::News::Ended(id, first, last));
            _ = proxy.send_event(UserEvent::Lines);
        });
    }

    pub(crate) fn take_team(&mut self) {
        while let Ok(news) = self.team.1.try_recv() {
            match news {
                team::News::Filed(chat, outcome, said, reply) => {
                    self.shell.team.file(&chat, outcome);
                    self.owed.insert(chat);
                    _ = reply.send(Ok(said));
                }
                team::News::Begun(chat, head) => {
                    if let Some(l) = self.shell.team.working(&chat) {
                        l.begun(&head);
                    }
                }
                team::News::Ended(chat, first, last) => {
                    self.shell.team.looking.remove(&chat);
                    let Some(a) = self.store.get(&chat).filter(|a| !a.busy()) else { continue };
                    let filed = self.shell.team.filed(&chat).cloned();
                    let text = if filed.is_none() { calls::reply(a) } else { String::new() };
                    let end = filed.as_ref().map_or(team::End::Free(&text), team::End::Form);
                    let results = &self.shell.team.results;
                    let built = self.shell.team.live(&chat).and_then(|l| results.get(&l.builder)).cloned();
                    let Some(l) = self.shell.team.working(&chat) else { continue };
                    let caller = l.caller.clone();
                    match l.turn {
                        team::Turn::Checking => l.checked(end, &first, &last, built.as_ref()),
                        _ => l.fixed(end, &last),
                    }
                    let faults = (l.turn == team::Turn::Faults).then(|| (l.builder.clone(), l.faults.join("\n")));
                    if l.state == team::State::Halted && filed.is_none() {
                        self.reports.push(calls::Report { caller, chat, asks: false, stopped: false, at: Instant::now() });
                    } else {
                        self.shell.team.forms.remove(&chat);
                    }
                    if let Some((builder, faults)) = faults {
                        self.noticed(&builder, "checker", &format!("A second agent checked the work and found: {faults}"));
                    }
                }
            }
            self.shell.team.save();
        }
    }

    pub(crate) fn advance_team(&mut self) {
        let _step = stall::step("builder and checker");
        let held: Vec<String> = self.shell.team.held.keys().cloned().collect();
        for id in held {
            if self.store.get(&id).is_none_or(|a| a.busy()) {
                self.shell.team.held.remove(&id);
                continue;
            }
            self.owed.remove(&id);
            if !self.thread_ended(&id) {
                if let Some(caller) = self.store.called.get(&id).cloned() {
                    self.tell(caller, id, false);
                    self.deliver();
                }
            }
        }
        for l in self.shell.team.due() {
            let id = l.at_work().to_string();
            if [&id, &l.builder].into_iter().any(|c| !self.drivers.iter().any(|d| d.id == *c) && !self.ready(c)) {
                continue;
            }
            let Some(a) = self.store.get(&id) else {
                self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &id));
                if self.store.get(&id).is_none() && !self.watchers.iter().any(|w| w.reading(&id)) && self.shell.team.halt(&id, "the {who} is gone from Nova") {
                    self.shell.team.save();
                    self.deliver();
                }
                continue;
            };
            let waits = a.busy() || a.pending_permission.is_some() || self.shell.has_queued(&id) || self.restarts.contains(&id) || self.shell.handoff.as_deref() == Some(id.as_str());
            if waits {
                continue;
            }
            let fixes = l.turn == team::Turn::Faults;
            let to = match (self.limited(&id), fixes) {
                (true, _) => None,
                (_, true) if team::long(a) => self.fresh_builder(&l),
                (_, true) => self.send_own(&id, &l.fix_prompt(), false),
                _ => self.send_own(&id, &l.check_prompt(), false),
            };
            match to {
                Some(to) => {
                    self.shell.team.sent(if fixes { &to } else { &l.builder });
                    self.shell.team.forms.insert(to.clone(), team::Form::Wanted);
                    self.owed.insert(to);
                }
                None => {
                    let why = if self.limited(&id) { "the {who} hit a usage limit" } else { "Nova could not send to the {who}" };
                    self.shell.team.halt(&id, why);
                    self.deliver();
                }
            }
            self.shell.team.save();
        }
    }

    fn fresh_builder(&mut self, l: &team::Loop) -> Option<String> {
        self.whole(&l.builder);
        let a = self.store.get(&l.builder)?.clone();
        let prompt = l.fresh_prompt(&team::job(&a), self.shell.team.results.get(&l.builder));
        let config = Config { folder: Some(a.here()), ..self.handoff_config(&a, None) };
        self.rejoin(&a.id, true);
        let new = self.quoting(|s| s.launch_as(config, &prompt, true));
        self.joining = None;
        let new = new?;
        self.relink(&a.id, &new);
        self.move_goal(&a.id, &new);
        self.store.apply(&new, AgentEvent::Title(a.title.clone()));
        let text = "**A fresh chat fixes the faults.** This conversation got long, so its thread carries on there. Everything here stays.".to_string();
        self.store.apply(&a.id, AgentEvent::Text(Message { text, ..Default::default() }));
        self.drivers.retain(|d| d.id != a.id);
        self.scene.sync(&self.store);
        self.shell.follow(&mut self.ui, &a.id, &new);
        Some(new)
    }

    pub(crate) fn thread_result(&mut self, c: calls::Call) {
        let read = match self.store.called.contains_key(&c.caller) {
            true => team::Outcome::read(&c.args, util::now()),
            false => Err("No chat waits for a result of this one: say it in your reply".into()),
        };
        let (outcome, a) = match (read, self.store.get(&c.caller)) {
            (Ok(o), Some(a)) => (o, a),
            (read, _) => {
                _ = c.reply.send(Err(read.err().unwrap_or_else(|| "Your chat is gone from Nova".into())));
                return;
            }
        };
        let title = self.shell.config.project_of(&a.id).and_then(|p| p.threads.iter().find(|t| t.id == a.id)).map_or(&a.title, |t| &t.title).clone();
        let (folder, model, dir) = (a.here(), a.model.clone(), self.store.task(&a.id).cloned());
        let (tx, proxy) = (self.team.0.clone(), self.proxy.clone());
        std::thread::spawn(move || match outcome.verify(&folder) {
            Ok(o) => {
                if let Some(dir) = dir {
                    team::record(&dir, &title, &o, &model, util::now());
                }
                _ = tx.send(team::News::Filed(c.caller, o, "Saved. End your turn with a short reply".into(), c.reply));
                _ = proxy.send_event(UserEvent::Lines);
            }
            Err(e) => _ = c.reply.send(Err(e)),
        });
    }

    pub(crate) fn task_list(&mut self, caller: &str, args: &Value) -> Result<String, String> {
        let p = self.shell.config.projects.iter().find(|p| p.coordinator == caller).ok_or("Only a project's coordinator has a task list")?;
        let said = team::edit(self.shell.team.list(&p.folder), args, &p.threads)?;
        self.shell.team.save();
        Ok(said)
    }

    fn lead_config(&mut self, i: usize) -> Option<Config> {
        let mut c = self.shell.config.clone();
        c.use_project(i);
        c.worktree = false;
        c.as_lead();
        let Some((p, _)) = agents::acp::provider(&c.model) else { return Some(c) };
        (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{}: pick a Claude model on the project's Settings tab", ui::bar::projects::not_claude(p.name))));
        None
    }

    pub(crate) fn coordinate(&mut self, folder: &std::path::Path) {
        let Some(i) = self.shell.config.projects.iter().position(|p| p.folder == folder) else { return };
        if self.lead_config(i).is_some() {
            self.shell.open_lead(&mut self.ui, folder, "");
        }
    }

    pub(crate) fn crown(&mut self, folder: &std::path::Path, id: &str) {
        let Some(i) = self.shell.config.projects.iter().position(|p| p.folder == folder) else { return };
        let old = self.shell.config.projects[i].coordinator.clone();
        if !old.is_empty() {
            self.relink(&old, id);
        }
        if let Some(s) = self.starts.get_mut(id) {
            s.lead = Some(folder.into());
        }
        self.shell.config.lead(i, id);
        self.shell.config.save();
    }

    pub(crate) fn lead(&mut self, folder: &std::path::Path, prompt: &str) {
        let Some(i) = self.shell.config.projects.iter().position(|p| p.folder == folder) else { return self.shell.open_prompt(&mut self.ui, prompt) };
        if self.demo {
            self.shell.open_lead(&mut self.ui, folder, prompt);
            return (self.shell.notice_ok, self.shell.notice) = (true, Some("The demo starts no coordinator".into()));
        }
        let Some(mut c) = self.lead_config(i) else { return self.shell.unsown() };
        c.role = std::mem::take(&mut self.shell.next_role);
        let role = c.role.clone();
        let name = self.shell.config.projects[i].name.clone();
        self.joining = Some(Join { task: Some(context::project(folder)), called: false, role: Some(name.clone()) });
        let id = self.launch_as(c, prompt, true);
        self.joining = None;
        let Some(id) = id else {
            let said = self.shell.notice.take();
            self.shell.next_role = role;
            self.shell.open_lead(&mut self.ui, folder, prompt);
            self.shell.notice = said;
            return;
        };
        self.store.apply(&id, AgentEvent::Title(format!("Coordinator: {name}").chars().take(60).collect()));
        self.crown(folder, &id);
        self.scene.sync(&self.store);
        self.shell.open_aimed(&mut self.ui, id);
    }

    pub(crate) fn promote(&mut self, id: &str) {
        if self.demo {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some("The demo starts no coordinator".into()));
        }
        if self.store.get(id).is_none_or(|a| !self.shell.can_lead(&self.store, a)) {
            return;
        }
        self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, id, false));
        if !self.watchers.iter().any(|w| w.reading(id)) {
            return self.lead_with(id);
        }
        if !self.promoting.iter().any(|p| p == id) {
            self.promoting.push(id.into());
        }
        (self.shell.notice_ok, self.shell.notice) = (true, Some("Reading this long chat, then it becomes the coordinator".into()));
    }

    pub(crate) fn lead_with(&mut self, id: &str) {
        let Some(a) = self.store.get(id).filter(|a| self.shell.can_lead(&self.store, a)).cloned() else { return };
        if !a.folder.is_dir() {
            return (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{} was not found, so this chat cannot run there", privacy::place(&a.folder))));
        }
        let running = self.drivers.iter().any(|d| d.id == id);
        if !running && a.busy() {
            return (self.shell.notice_ok, self.shell.notice) = (false, Some("This chat is working in another app: make it a coordinator once its turn ends".into()));
        }
        let home = config::home_of(&a.folder);
        let at = |c: &Config| c.project_at(&a.folder).or_else(|| c.project_at(&home));
        let made = at(&self.shell.config).is_none();
        if made {
            self.shell.add_project(home.clone());
        }
        let Some(i) = at(&self.shell.config) else { return };
        let (name, old) = (self.shell.config.projects[i].name.clone(), self.shell.config.projects[i].coordinator.clone());
        let was = (!old.is_empty()).then(|| self.store.get(&old).map_or("the old coordinator".to_string(), |o| format!("\"{}\"", ui::inspect::short(&privacy::agent(o), 40))));
        if !old.is_empty() {
            self.relink(&old, id);
        }
        self.shell.config.lead(i, id);
        for t in self.store.agents.iter().filter(|t| self.store.called.get(&t.id).is_some_and(|by| by == id)) {
            if self.shell.config.project_of(&t.id).is_none() {
                self.shell.config.projects[i].add_thread(&t.id, &t.title);
            }
        }
        self.shell.config.save();
        if !a.named {
            self.store.apply(id, AgentEvent::Title(format!("Coordinator: {name}").chars().take(60).collect()));
        }
        let wait = running && (a.busy() || !a.tasks.is_empty());
        if !running {
            self.resume(id, "");
        } else if !self.restarts.iter().any(|r| r == id) {
            self.restarts.push(id.into());
        }
        self.restart_idle();
        self.scene.sync(&self.store);
        (self.shell.notice_ok, self.shell.notice) = (true, Some(ui::bar::projects::promoted(&privacy::project(&name), was.as_deref(), made, wait)));
    }

    pub(crate) fn pause(&mut self, folder: &std::path::Path) {
        let Some(p) = self.shell.config.projects.iter_mut().find(|p| p.folder == folder) else { return };
        p.paused ^= true;
        let (on, name) = (p.paused, p.name.clone());
        let ids: Vec<String> = std::iter::once(p.coordinator.clone()).chain(p.threads.iter().map(|t| t.id.clone())).collect();
        self.shell.config.save();
        if on && ids.iter().filter(|id| self.shell.team.halt(id, "the user paused the project")).count() > 0 {
            self.shell.team.save();
        }
        let busy: Vec<&String> = ids.iter().filter(|id| on && self.store.get(id).is_some_and(|a| a.busy())).collect();
        busy.into_iter().for_each(|id| self.stop(id));
        let said = if on { format!("Paused {name}: its coordinator and threads stopped, and its schedules wait") } else { format!("Resumed {name}: its coordinator hears which threads stopped") };
        (self.shell.notice_ok, self.shell.notice) = (true, Some(said));
    }
}
