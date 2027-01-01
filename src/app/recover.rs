use crate::*;

const WOKEN: Duration = Duration::from_secs(10);
const RESUMES_A_FRAME: Duration = Duration::from_millis(8);

impl State {
    pub(crate) fn lost_login(&self, id: &str) -> Option<(String, String)> {
        let (provider, name) = accounts::split(self.store.logins.get(id)?);
        name.filter(|n| !accounts::exists(n)).map(|n| (provider.to_string(), n.to_string()))
    }

    pub(crate) fn unresumable(&self, id: &str) -> Option<agents::chats::Chat> {
        self.store.get(id).filter(|a| agents::acp::provider(&a.model).is_some()).and_then(|_| agents::chats::get(id)).filter(|c| !c.resumable || agents::acp::session(id).is_none())
    }

    pub(crate) fn stuck(&self, id: &str) -> Option<String> {
        let a = self.store.get(id)?;
        if self.demo || self.drivers.iter().any(|d| d.id == id) {
            return None;
        }
        if self.unresumable(id).is_some() {
            return Some(format!("{} cannot resume the chat", agents::acp::provider(&a.model).map_or("Claude", |p| p.0.name)));
        }
        if let Some((_, name)) = self.lost_login(id) {
            return Some(format!("The chat's login {name} was removed"));
        }
        if a.cloud.is_some() {
            return Some("The chat is a cloud session".into());
        }
        a.folder.to_str().is_some_and(|f| f.starts_with('/')).then(|| "The chat ran on another machine".into())
    }

    pub(crate) fn note_running(&mut self) {
        let _step = stall::step("running chats");
        if !self.tracked {
            return;
        }
        let store = &self.store;
        let running: Vec<crash::Chat> = self.drivers.iter().filter_map(|d| store.get(&d.id)).filter(|a| a.parent.is_none() && a.busy()).filter_map(|a| Some(crash::Chat {
            id: a.id.clone(),
            session: if agents::acp::provider(&a.model).is_some() { agents::acp::session(&a.id)? } else { a.id.clone() },
            model: a.model.clone(),
            effort: a.effort.clone(),
            mode: a.mode.clone(),
            folder: a.folder.clone(),
            title: a.title.clone(),
        })).collect();
        if running != self.running {
            self.running = running;
            self.record_running();
        }
    }

    fn record_running(&self) {
        let offered = self.interrupted.iter().chain(self.resuming.iter().flat_map(|r| &r.0)).filter(|c| !self.running.iter().any(|r| r.id == c.id));
        crash::record(&self.running.iter().chain(offered).cloned().collect::<Vec<_>>());
    }

    pub(crate) fn drop_resumes(&mut self, ids: &[String]) {
        let count = |s: &Self| s.interrupted.len() + s.resuming.as_ref().map_or(0, |r| r.0.len());
        let before = count(self);
        crash::without(&mut self.interrupted, ids);
        if let Some(r) = &mut self.resuming {
            crash::without(&mut r.0, ids);
        }
        if count(self) == before {
            return;
        }
        if self.shell.resume_offer.is_some() {
            self.shell.resume_offer = crash::offer(self.interrupted.len());
        }
        if self.tracked {
            self.record_running();
        }
    }

    pub(crate) fn take_restored(&mut self) {
        let _step = stall::step("other chats");
        while let Some(got) = self.restoring.as_ref().map(|rx| rx.try_recv()) {
            match got {
                Ok((c, events)) if self.store.get(&c.id).is_none() => agents::chats::put(&mut self.store, &c, events),
                Ok(_) => {}
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.restoring = None,
            }
        }
    }

    pub(crate) fn resume_interrupted(&mut self) {
        let _step = stall::step("Resume");
        let Some((chats, since, [mut resumed, mut failed])) = self.resuming.take() else { return };
        let (mut left, begun) = (Vec::new(), Instant::now());
        for c in chats {
            if begun.elapsed() >= RESUMES_A_FRAME {
                left.push(c);
                continue;
            }
            let claude = agents::acp::provider(&c.model).is_none();
            if !claude && self.restoring.is_some() {
                left.push(c);
                continue;
            }
            if claude && self.store.get(&c.id).is_none() && (since.elapsed() < OPEN_WAIT || self.watchers.iter().any(|w| w.reading(&c.id))) {
                self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &c.id));
                left.push(c);
                continue;
            }
            if make::is(&c.model) || self.drivers.iter().any(|d| d.id == c.id) {
                continue;
            }
            if !self.ready(&c.id) {
                left.push(c);
                continue;
            }
            if self.store.get(&c.id).is_none() {
                self.store.apply(&c.id, AgentEvent::Init { source: Source::External, folder: c.folder.clone(), model: c.model.clone(), mode: c.mode.clone() });
                if let Some(e) = c.effort.clone() {
                    self.store.apply(&c.id, AgentEvent::Effort(e));
                }
                self.store.apply(&c.id, AgentEvent::Title(c.title.clone()));
            }
            if !claude {
                agents::acp::remember(&c.id, &c.session);
            }
            if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == c.id && a.ended.is_none()) {
                (a.status, a.ended) = (Status::Done, Some(SystemTime::now()));
            }
            match self.send_own(&c.id, agents::handoff::CLOSED, true) {
                Some(_) => resumed += 1,
                None => failed += 1,
            }
        }
        if !left.is_empty() {
            self.resuming = Some((left, since, [resumed, failed]));
        } else if resumed > 0 {
            let not = if failed > 0 { format!(", {failed} could not start again") } else { String::new() };
            (self.shell.notice_ok, self.shell.notice) = (failed == 0, Some(format!("Resumed {resumed} chat{}{not}", if resumed == 1 { "" } else { "s" })));
        }
    }

    pub(crate) fn asleep(&self, action: &Action) -> Option<String> {
        if self.demo || !cfg!(windows) {
            return None;
        }
        let folder = match action {
            Action::Launch(_) | Action::Ping(None, ..) => self.shell.config.folder.clone(),
            Action::Ping(Some(id), ..) => self.store.get(id).map(|a| a.folder.clone()),
            Action::Send(id, _) | Action::Work(id, ..) if !self.drivers.iter().any(|d| d.id == *id) => self.store.get(id).map(|a| a.folder.clone()),
            Action::Lead(folder, _) => Some(folder.clone()),
            _ => None,
        }?;
        remote::distro_of(&folder).filter(|d| self.woken.get(d).is_none_or(|t| t.elapsed() > WOKEN))
    }

    pub(crate) fn wake_for(&mut self, distro: String, action: Action) {
        if !self.waking.iter().any(|w| w.0 == distro) {
            let (tx, proxy, name) = (self.lines.0.clone(), self.proxy.clone(), distro.clone());
            std::thread::spawn(move || {
                let say = |kind: &str| {
                    let _ = tx.send((String::new(), Some(serde_json::json!({"type": kind, "distro": name}))));
                    let _ = proxy.send_event(UserEvent::Lines);
                };
                remote::wake(&name, || say("nova_waking"));
                say("nova_woke");
            });
        }
        self.waking.push((distro, action));
    }
}
