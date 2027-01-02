use crate::*;

impl State {
    /// Starts every schedule that is due as a new agent with the settings it was made with; `fire` false only moves them on.
    pub(crate) fn run_schedules(&mut self, fire: bool) {
        let _step = stall::step("schedules");
        let now = util::now();
        if self.shell.config.schedules.iter().any(|s| matches!(s.when, schedule::When::Daily(_))) {
            schedule::align(&mut self.shell.config.schedules, platform::utc_offset());
        }
        if fire && self.schedules {
            self.look_for_events(now);
        }
        if self.shell.config.schedules.iter().any(|s| s.next <= now) {
            self.budgets();
            let due = schedule::due(&mut self.shell.config.schedules, now, platform::utc_offset());
            for i in due.into_iter().filter(|_| fire && self.schedules) {
                if !self.schedule_paused(&self.shell.config.schedules[i]) {
                    self.shell.config.schedules[i].waiting.get_or_insert(now);
                }
            }
            self.shell.config.save();
        }
        for i in 0..self.shell.config.schedules.len() {
            if self.shell.config.schedules[i].waiting.is_some() {
                self.run_schedule(i, now);
            }
        }
    }

    fn look_for_events(&mut self, now: u64) {
        for seen in self.events.look(&self.shell.config.schedules) {
            match seen {
                events::Seen::New(event, folder, text) => _ = self.happened(&event, folder.as_deref(), None, &text, now),
                events::Seen::Blind(event, folder, why) => {
                    let why = why.map(|w| format!("{}{}", events::BLIND, ui::inspect::short(&w, 120)));
                    let mut changed = false;
                    for s in self.shell.config.schedules.iter_mut().filter(|s| s.when == schedule::When::On(event.clone()) && s.folder.as_ref() == Some(&folder)) {
                        let blind = s.failed.as_ref().is_some_and(|f| f.starts_with(events::BLIND));
                        if why.is_some() != blind && (why.is_none() || s.failed.is_none()) {
                            (s.failed, changed) = (why.clone(), true);
                        }
                    }
                    if changed {
                        self.shell.config.save();
                    }
                }
            }
        }
    }

    pub(crate) fn happened(&mut self, event: &schedule::Event, folder: Option<&std::path::Path>, from: Option<&str>, text: &str, now: u64) -> usize {
        let mut list = std::mem::take(&mut self.shell.config.schedules);
        let mut events = std::mem::take(&mut self.events);
        let hit = events.fire(&mut list, event, folder, from, text, now, &|s| self.schedule_paused(s));
        (self.events, self.shell.config.schedules) = (events, list);
        if hit > 0 {
            self.shell.config.save();
        }
        hit
    }

    pub(crate) fn chats_done(&mut self, fired: &[(String, Alert)]) {
        for (id, kind) in fired.iter().filter(|f| matches!(f.1, Alert::Finished | Alert::Failed)) {
            let Some(a) = self.store.get(id).filter(|a| a.parent.is_none()) else { continue };
            if self.events.own.remove(id) || !self.schedules || !self.shell.config.schedules.iter().any(|s| s.when == schedule::When::On(schedule::Event::ChatDone)) {
                continue;
            }
            let last = a.messages.iter().rev().find(|m| !m.user && !m.thinking && !m.text.trim().is_empty()).map(|m| pr::clean(&m.text, 1_500)).unwrap_or_default();
            let text = format!("The chat \"{}\" {}. Its last message:\n{last}", pr::clean(&ui::bar::source_card::title(a), 120), if *kind == Alert::Failed { "failed" } else { "finished" });
            let (id, home) = (id.clone(), a.home.clone());
            self.happened(&schedule::Event::ChatDone, Some(&home), Some(&id), &text, util::now());
        }
    }

    fn schedule_paused(&self, s: &schedule::Schedule) -> bool {
        let c = &self.shell.config;
        let inside = |f: &PathBuf| c.projects.iter().any(|p| p.paused && (p.folder == *f || p.folders.contains(f)));
        s.folder.as_ref().is_some_and(inside) || s.bound().is_some_and(|id| c.paused(id))
    }

    fn run_schedule(&mut self, i: usize, now: u64) {
        let s = self.shell.config.schedules[i].clone();
        if s.queued {
            if !s.bound().is_some_and(|c| self.shell.queue_holds(c, &s.text())) {
                self.schedule_ran(i, None);
            }
            return;
        }
        if self.schedule_paused(&s) {
            return self.schedule_ran(i, Some(schedule::PAUSED.into()));
        }
        let Some(chat) = s.bound().map(String::from) else { return self.launch_scheduled(i, s) };
        let live = self.demo || self.drivers.iter().any(|d| d.id == chat);
        if !live && !self.ready(&chat) {
            return;
        }
        let hold = self.restarts.contains(&chat) || self.shell.handoff.as_deref() == Some(chat.as_str());
        let mut step = schedule::step(self.store.get(&chat), live, hold, false, self.stuck(&chat), now);
        if !live && self.store.get(&chat).is_some() && matches!(step, schedule::Step::Send | schedule::Step::Seek(_)) {
            let held = self.watchers.iter_mut().fold(false, |held, w| w.check(&mut self.store, &chat) || held);
            step = schedule::step(self.store.get(&chat), live, hold, held, self.stuck(&chat), now);
        }
        match self.shell.config.schedules[i].patience(step, now) {
            schedule::Step::Wait => {}
            schedule::Step::Seek(_) => {
                if self.store.get(&chat).is_none() && !self.bring_in(&chat) {
                    self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &chat));
                }
            }
            schedule::Step::Queue => {
                self.mark_event(&s, &chat);
                self.shell.queue_once(&chat, &s.text());
                self.shell.config.schedules[i].queued = true;
            }
            schedule::Step::Send => {
                self.shell.config.schedules[i].rest();
                self.shell.config.save();
                self.mark_event(&s, &chat);
                let failed = self.send_scheduled(&chat, s);
                self.schedule_ran(i, failed);
            }
            schedule::Step::Fail(why) => self.schedule_ran(i, Some(why)),
        }
    }

    fn mark_event(&mut self, s: &schedule::Schedule, chat: &str) {
        if matches!(s.when, schedule::When::On(_)) {
            self.events.own.insert(chat.into());
        }
    }

    fn launch_scheduled(&mut self, i: usize, s: schedule::Schedule) {
        if let Some(why) = schedule::lost(s.folder.as_deref()).filter(|_| !self.demo) {
            return self.schedule_ran(i, Some(why));
        }
        self.shell.config.schedules[i].rest();
        self.shell.config.save();
        let c = Config { folder: s.folder.clone(), model: s.model.clone(), effort: s.effort.clone(), mode: s.mode.clone(), ..self.shell.config.clone() };
        let rule = workflows::routed(&c, workflows::Act::Scheduled, &s.prompt).cloned();
        let before = self.shell.notice.take();
        let new = match self.demo {
            true => Some(self.pretend(workflows::apply(c, rule.as_ref()), &s.text())),
            false => self.launch_ruled(c, &s.text(), rule),
        };
        let failed = match new {
            Some(id) => {
                self.mark_event(&s, &id);
                self.shell.notice = self.shell.notice.take().or(before);
                if let Some(start) = self.starts.get_mut(&id) {
                    start.run = Some(s.clone());
                    start.sent.iter_mut().for_each(|m| m.text.clear());
                }
                if s.chat.is_some() {
                    let title = self.store.get(&id).map(ui::bar::source_card::title).unwrap_or_default();
                    self.shell.config.schedules[i].aim(Some((id, title)));
                }
                None
            }
            None => Some(self.shell.notice.take().unwrap_or_else(|| "The chat could not be started".into())),
        };
        self.schedule_ran(i, failed);
    }

    pub(crate) fn schedule_ran(&mut self, i: usize, failed: Option<String>) {
        let s = &mut self.shell.config.schedules[i];
        if let Some(a) = s.bound().and_then(|c| self.store.get(c)) {
            s.title = ui::bar::source_card::title(a);
        }
        let (new, folder) = (failed.clone().filter(|_| s.failed != failed), s.folder.clone());
        s.failed = failed;
        s.rest();
        if s.failed.is_none() {
            s.news.clear();
        }
        self.shell.config.save();
        if let Some(why) = new {
            let why = schedule::said(folder.as_deref(), &why);
            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("A scheduled prompt did not run: {why}. Fix it in Manage > Scheduled prompts")));
            _ = self.notify(toast::note(toast::Kind::Failed, "A scheduled prompt did not run", &why));
        }
    }

    pub(crate) fn ran_by(&mut self, chat: &str, run: schedule::Schedule) {
        let Some(s) = self.starts.iter_mut().find(|(id, s)| *id == chat || s.from.as_deref() == Some(chat)).map(|(_, s)| s) else { return };
        if let Some(m) = s.sent.last_mut().filter(|m| goal::is(&m.text) && goal::command(&run.prompt).is_some()) {
            m.text.clear();
            s.run = Some(run);
        } else if let Some(m) = s.sent.last_mut().filter(|m| agents::relay::leads(&m.text, &run.text())) {
            m.text = m.text[run.text().len()..].trim_start().into();
            s.run = Some(run);
        }
    }

    fn send_scheduled(&mut self, chat: &str, run: schedule::Schedule) -> Option<String> {
        let action = Action::Send(chat.into(), run.text());
        let asleep = self.asleep(&action).is_some();
        let before = self.shell.notice.take();
        self.act(Some(action));
        if asleep || self.store.get(chat).is_some_and(|a| a.busy()) {
            self.shell.notice = self.shell.notice.take().or(before);
            return None;
        }
        Some(self.shell.notice.take().unwrap_or_else(|| "The chat could not be resumed".into()))
    }
}
