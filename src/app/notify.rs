use crate::*;

impl State {
    pub(crate) fn alert(&mut self) {
        let _step = stall::step("alerts");
        let (mut fired, mut answered) = (Vec::new(), Vec::new());
        for a in &self.store.agents {
            let was = match self.seen.get_mut(&a.id) {
                Some(seen) => Some(std::mem::replace(seen, a.status)),
                None => self.seen.insert(a.id.clone(), a.status),
            };
            let next = a.pending_permission.as_ref().is_some_and(|p| self.asked_for.insert(a.id.clone(), p.request_id.clone()).is_some_and(|old| old != p.request_id));
            let was = if next { Some(Status::Working) } else { was };
            if let Some(kind) = was.and_then(|w| alert_for(w, a.status, a.parent.is_none())) {
                fired.push((a.id.clone(), kind));
            }
            if was == Some(Status::NeedsPermission) && a.status != Status::NeedsPermission {
                answered.push(root_of(&self.store, &a.id));
            }
        }
        if self.seen.len() != self.store.agents.len() {
            let ids: HashSet<&str> = self.store.agents.iter().map(|a| a.id.as_str()).collect();
            self.seen.retain(|id, _| ids.contains(id.as_str()));
            self.asked_for.retain(|id, _| ids.contains(id.as_str()));
        }
        for chat in answered {
            if self.toasted.remove(&(chat.to_string(), "permission")).is_none() {
                continue;
            }
            toast::remove("permission", chat);
            self.held.retain(|t| t.tag != "permission" || t.group != chat);
        }
        if let Some(chat) = self.shell.showing().filter(|_| self.focused && !self.hidden).map(|id| root_of(&self.store, id)) {
            if self.toasted.extract_if(|at, _| at.0 == chat).count() > 0 {
                toast::clear(chat);
                self.held.retain(|t| t.group != chat);
            }
        }
        goals_fired(&self.shell.goals, &mut fired);
        self.joint_turns(&fired);
        self.seconded(&fired);
        fired.iter().filter(|f| matches!(f.1, Alert::Finished | Alert::Failed)).for_each(|f| self.learn(&f.0));
        let told = self.report(&fired);
        let news: HashMap<String, (toast::Kind, [String; 2])> = fired.iter().filter_map(|(id, _)| self.shell.goals.get_mut(id)?.news().map(|(kind, what, why)| (id.clone(), (kind, [what.into(), toast::clean(why, 2, 180)])))).collect();
        let (c, now) = (&self.shell.config, SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()));
        let (mut flash, mut ready) = (false, Vec::new());
        for (id, kind) in fired.into_iter().filter(|f| !told.contains(&f.0)) {
            let chat = root_of(&self.store, &id);
            let root = self.store.get(chat).filter(|_| !(self.focused && !self.hidden));
            let Some((a, root)) = self.store.get(&id).zip(root) else { continue };
            let sent = Told::new(news.get(&id).map_or_else(|| toast::kind(kind, a), |n| n.0), a, root, self.store.called.contains_key(chat));
            if !sent.wanted(c) {
                continue;
            }
            let mut toast = toast::for_agent(&self.store, a, kind, chat, self.drivers.iter().any(|d| d.id == chat), now);
            if let Some((kind, lines)) = news.get(&id) {
                toast.kind = *kind;
                toast.lines.truncate(1);
                toast.lines.extend(lines.iter().filter(|l| !l.is_empty()).cloned());
            }
            self.toasted.insert((chat.to_string(), toast.tag), sent);
            ready.push(toast);
        }
        for t in ready {
            flash |= self.notify(t);
        }
        if flash {
            platform::flash(platform::hwnd(&self.window));
        }
        let awake = !self.demo && self.shell.config.keep_awake && self.store.agents.iter().any(|a| a.status == Status::Working);
        if awake != self.awake {
            self.awake = awake;
            platform::keep_awake(awake);
        }
        self.release();
        self.deliver();
    }

    pub(crate) fn quiet(&self) -> bool {
        let c = &self.shell.config;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + platform::utc_offset();
        let minute = (now.rem_euclid(86_400) / 60) as u32;
        toast::hours(&c.quiet_hours).is_some_and(|h| toast::within(h, minute)) || (c.quiet_fullscreen && platform::fullscreen())
    }

    // shows the notification now, or holds it for the digest while quiet; true when it was shown
    pub(crate) fn usage_alerts(&mut self) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let alerts = self.usage_seen.alerts(&self.store, now);
        if alerts.is_empty() || !self.shell.config.usage_alerts || self.demo {
            return;
        }
        if usage_in_app(self.focused && !self.hidden, &self.shell.config) {
            let said: Vec<String> = alerts.iter().map(|t| t.lines.join(": ")).collect();
            (self.shell.notice_ok, self.shell.notice) = (false, Some(said.join("; ")));
            return;
        }
        for t in alerts {
            self.notify(t);
        }
    }

    pub(crate) fn notify(&mut self, t: toast::Toast) -> bool {
        if !self.shell.config.tells(t.kind) {
            return false;
        }
        if self.quiet() {
            self.held.retain(|h| h.tag != t.tag || h.group != t.group);
            self.held.push(t);
            return false;
        }
        self.toast(&t);
        true
    }

    pub(crate) fn release(&mut self) {
        if self.held.is_empty() || self.quiet_at.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.quiet_at = Instant::now();
        if !self.quiet() {
            let mut held = std::mem::take(&mut self.held);
            held.retain(|t| self.shell.config.tells(t.kind));
            if held.is_empty() {
                return;
            }
            self.toast(&toast::digest(held));
            platform::flash(platform::hwnd(&self.window));
        }
    }

    pub(crate) fn toast(&mut self, t: &toast::Toast) {
        self.shell.guard(&self.store);
        let silent = !self.shell.config.alert_sound;
        if self.demo || self.scripted {
            eprintln!("toast\t{}", toast::xml(t, silent));
        }
        toast::show(t, silent);
    }

    pub(crate) fn toasted(&mut self, uri: &str, primary: bool) {
        use toast::{Act, Verdict};
        match toast::parse(uri) {
            Some(Act::Show) if primary => self.show(),
            Some(Act::Install) if update::ready() || matches!(update::state(), update::State::Found { .. }) => _ = self.tray_event(TrayEvent::Update),
            Some(Act::Open(chat)) if primary => {
                self.show();
                self.open_chat(chat, Instant::now(), None);
            }
            Some(Act::Answer { chat, request, allow }) => {
                let running = self.demo || self.drivers.iter().any(|d| d.id == chat);
                match toast::verdict(&self.store, running, &chat, &request) {
                    Verdict::Answer(id) if self.demo => self.store.apply(&id, AgentEvent::Permission(None)),
                    Verdict::Answer(id) => self.answer(&id, allow, None),
                    Verdict::Gone if primary => (self.shell.notice_ok, self.shell.notice) = (true, Some("That permission was already answered".into())),
                    Verdict::Ended if primary => {
                        self.show();
                        self.open_chat(chat, Instant::now(), Some("Nova was closed, so the agent that asked for this permission has stopped. Send a message to carry on"));
                    }
                    _ => {}
                }
                self.scene.sync(&self.store);
            }
            _ => {}
        }
        self.window.request_redraw();
    }

    pub(crate) fn bring_in(&mut self, chat: &str) -> bool {
        self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, chat, false));
        if let Some(c) = agents::chats::get(chat).filter(|_| !self.demo && self.store.get(chat).is_none()) {
            agents::chats::put(&mut self.store, &c, agents::chats::events(&c));
        }
        self.store.get(chat).is_some()
    }

    // a chat Nova was started for shows up once the watcher has read its transcript
    pub(crate) fn open_chat(&mut self, chat: String, since: Instant, note: Option<&'static str>) {
        if self.bring_in(&chat) {
            // the note would be lost when the rest of the chat comes in
            if note.is_some() && since.elapsed() < OPEN_WAIT && !self.ready(&chat) {
                self.toast_open = Some((chat, since, note));
                return;
            }
            if let Some(note) = note {
                self.store.apply(&chat, AgentEvent::Text(Message { user: false, text: format!("**{note}.**"), thinking: false, id: None, ..Default::default() }));
            }
            self.selected = Some(chat.clone());
            self.open_strand(chat);
        } else if since.elapsed() < OPEN_WAIT {
            self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &chat));
            self.toast_open = Some((chat, since, note));
        } else {
            (self.shell.notice_ok, self.shell.notice) = (false, Some("That chat is no longer in Nova's list".into()));
        }
    }
}
