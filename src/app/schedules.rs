use crate::*;

impl State {
    /// Starts every schedule that is due as a new agent with the settings it was made with; `fire` false only moves them on.
    pub(crate) fn run_schedules(&mut self, fire: bool) {
        let _step = stall::step("schedules");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if self.shell.config.schedules.iter().any(|s| matches!(s.when, schedule::When::Daily(_))) {
            schedule::align(&mut self.shell.config.schedules, platform::utc_offset());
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

    fn schedule_paused(&self, s: &schedule::Schedule) -> bool {
        let c = &self.shell.config;
        let inside = |f: &PathBuf| c.projects.iter().any(|p| p.paused && (p.folder == *f || p.folders.contains(f)));
        s.folder.as_ref().is_some_and(inside) || s.bound().is_some_and(|id| c.paused(id))
    }

    fn run_schedule(&mut self, i: usize, now: u64) {
        let s = self.shell.config.schedules[i].clone();
        if s.queued {
            if !s.bound().is_some_and(|c| self.shell.queue_holds(c, &s.prompt)) {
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
                self.shell.queue_once(&chat, &s.prompt);
                self.shell.config.schedules[i].queued = true;
            }
            schedule::Step::Send => {
                self.shell.config.schedules[i].rest();
                self.shell.config.save();
                let failed = self.send_scheduled(&chat, s);
                self.schedule_ran(i, failed);
            }
            schedule::Step::Fail(why) => self.schedule_ran(i, Some(why)),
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
            true => Some(self.pretend(workflows::apply(c, rule.as_ref()), &s.prompt)),
            false => self.launch_ruled(c, &s.prompt, rule),
        };
        let failed = match new {
            Some(id) => {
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
        } else if let Some(m) = s.sent.last_mut().filter(|m| agents::relay::leads(&m.text, &run.prompt)) {
            m.text = m.text[run.prompt.len()..].trim_start().into();
            s.run = Some(run);
        }
    }

    fn send_scheduled(&mut self, chat: &str, run: schedule::Schedule) -> Option<String> {
        let action = Action::Send(chat.into(), run.prompt.clone());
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
