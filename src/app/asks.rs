use crate::*;

impl State {
    pub(crate) fn answer(&mut self, id: &str, allow: bool, input: Option<Value>) {
        let Some(permission) = self.store.get(id).and_then(|a| a.pending_permission.clone()) else { return };
        self.respond(id, agents::driver::verdict(&permission, allow, input));
    }

    pub(crate) fn respond(&mut self, id: &str, response: Value) {
        let Some(permission) = self.store.get(id).and_then(|a| a.pending_permission.clone()) else { return };
        if permission.request_id.is_empty() {
            self.early.push((id.into(), permission.tool_use, response));
            self.store.apply(id, AgentEvent::Permission(None));
            self.scene.sync(&self.store);
            return;
        }
        if response["behavior"] == "deny" && permission.tool != "AskUserQuestion" {
            let input = &permission.input;
            let what = ["command", "file_path", "url", "plan"].iter().find_map(|k| input[*k].as_str()).unwrap_or(&permission.description);
            let why = response["message"].as_str().filter(|m| !m.starts_with("Denied in Nova")).map_or(String::new(), |m| format!("\nThe user said: {m}"));
            self.noticed(id, "denied", &format!("The user denied {}: {}{why}", permission.tool, what.chars().take(300).collect::<String>()));
        }
        let root = root_of(&self.store, id);
        if response["behavior"] == "allow" {
            self.shell.joint.approve(id, &permission.tool, response.get("updatedInput").unwrap_or(&permission.input));
        }
        let folder = self.store.get(id).map(|a| a.folder.clone()).unwrap_or_default();
        if rules::keep(&mut self.shell.rules, &response, &folder) {
            rules::save(&self.shell.rules);
        }
        if permission.request_id.starts_with(preview::ASK) {
            self.close_ask(id);
            self.shell.previews.decided(&permission.request_id, response["behavior"] == "allow", &self.shell.rules, &folder);
            return self.ask_sites();
        }
        let mode = response["updatedPermissions"][0]["mode"].as_str().map(str::to_string);
        match self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.respond(&permission.request_id, response)) {
            Some(Ok(())) => {
                if let Some(mode) = mode {
                    self.store.apply(id, AgentEvent::Mode(mode));
                }
                self.close_ask(id);
            }
            Some(Err(e)) => self.shell.notice = Some(format!("Could not answer: {e}")),
            None if self.demo => {
                self.store.apply(id, AgentEvent::Permission(None));
                self.scene.sync(&self.store);
            }
            None => {}
        }
    }

    pub(crate) fn share(&mut self) {
        let _step = stall::step("sharing");
        let on = self.shell.config.status_channel && self.may_share;
        if on != self.channel.is_some() {
            self.channel = None;
        }
        if on && self.channel.is_none() {
            let proxy = Mutex::new(self.proxy.clone());
            let dir = config::dir().ok_or_else(|| std::io::Error::other("there is no settings folder"));
            match dir.and_then(|d| channel::Channel::start(&d, move || _ = proxy.lock().map(|p| p.send_event(UserEvent::Lines)))) {
                Ok(c) => self.channel = Some(c),
                Err(e) => {
                    self.shell.config.status_channel = false;
                    self.shell.config.save();
                    (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Other apps cannot connect: {e}")));
                }
            }
        }
        for act in self.channel.as_ref().map_or(Vec::new(), channel::Channel::asked) {
            act.answer(self.shared(&act));
        }
        if let Some(c) = &mut self.channel {
            c.publish(&self.store);
        }
    }

    pub(crate) fn shared(&mut self, act: &channel::Act) -> channel::Said {
        if let Some((signal, text)) = act.signal() {
            let text = format!("A program on this computer sent the signal {signal}{}{}", if text.is_empty() { "" } else { ":\n" }, pr::clean(text, 4_000));
            let event = schedule::Event::Signal(signal.into());
            return if self.schedules && self.happened(&event, None, None, &text, util::now()) > 0 { Ok(()) } else { Err(channel::NO_SIGNAL) };
        }
        let a = channel::asker(&self.store, act)?;
        if act.opens() {
            self.show();
            self.open_chat(act.chat.clone(), Instant::now(), None);
            return Ok(());
        }
        let (id, response) = (a.id.clone(), channel::response(a, act)?);
        self.shell.pressed.take_if(|p| p.0 == id);
        self.respond(&id, response);
        self.window.request_redraw();
        if channel::asker(&self.store, act).is_ok() { Err(channel::FAILED) } else { Ok(()) }
    }

    pub(crate) fn close_ask(&mut self, id: &str) {
        self.store.apply(id, AgentEvent::Permission(None));
        if self.store.get(id).is_none_or(|a| a.pending_permission.is_none()) && self.idle_asks.remove(id) {
            self.store.apply(id, AgentEvent::Status(Status::Waiting));
        }
        self.scene.sync(&self.store);
    }

    pub(crate) fn ask_pages(&mut self) {
        let store = &self.store;
        let free = |root: &str| store.agents.iter().all(|a| a.pending_permission.is_none() || root_of(store, &a.id) != root);
        for (root, request, ask) in self.shell.apps.asks(free) {
            match self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.ask(request)) {
                Some(Ok(id)) => self.shell.apps.sent(root, id, ask),
                Some(Err(e)) => self.shell.apps.take(&root, ask, Err(e.to_string())),
                None => self.shell.apps.take(&root, ask, Err("the chat is not running, send it a message first".into())),
            }
        }
    }

    pub(crate) fn page_asks(&mut self, id: &str, line: &mut Value) -> bool {
        let page = line["request"]["tool_use_id"].as_str().is_some_and(apps::asked_by_page);
        let waiting = self.store.get(id).and_then(|a| a.pending_permission.as_ref()).map(|p| apps::asked_by_page(&p.tool_use));
        match (page, waiting) {
            (true, Some(_)) => {
                let request = line["request_id"].as_str().unwrap_or_default();
                let no = serde_json::json!({"behavior": "deny", "message": "Another question is open in Nova. Try again after it is answered."});
                if let Some(d) = self.drivers.iter_mut().find(|d| d.id == id) {
                    _ = d.respond(request, no);
                }
                return true;
            }
            (true, None) => line["request"]["description"] = "asked by the page in this chat, not by Claude".into(),
            (false, Some(true)) => self.answer(id, false, None),
            _ => {}
        }
        false
    }

    pub(crate) fn ask_sites(&mut self) {
        let store = &self.store;
        let cards = self.shell.previews.cards(|id| store.get(id).map(|a| a.pending_permission.as_ref().map(|p| p.request_id.clone())));
        for (chat, card) in cards {
            let Some(card) = card else {
                self.close_ask(&chat);
                continue;
            };
            match self.store.get(&chat).is_some_and(Agent::busy) {
                true => self.idle_asks.remove(&chat),
                false => self.idle_asks.insert(chat.clone()),
            };
            self.store.apply(&chat, AgentEvent::Permission(Some(card)));
            self.scene.sync(&self.store);
        }
    }

    pub(crate) fn ruled(&mut self, id: &str, line: &Value, screen: rules::Screen) {
        let (r, own) = (&line["request"], line["parent_tool_use_id"].as_str().unwrap_or(id));
        let (request, response) = ruling(line, &screen);
        if let Some(Err(e)) = self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.respond(&request, response)) {
            self.shell.notice = Some(format!("Could not answer: {e}"));
        }
        let tool_use = r["tool_use_id"].as_str().unwrap_or_default().to_string();
        match screen {
            rules::Screen::Deny(rule, what) => self.store.apply(own, AgentEvent::Text(Message { text: format!("Denied by the Nova rule {rule}: {what}"), marker: true, ..Default::default() })),
            rules::Screen::Allow(rule) => self.store.apply(own, AgentEvent::Ruled { tool_use, rule }),
            _ => {}
        }
    }
}
