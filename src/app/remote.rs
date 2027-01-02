use crate::*;

impl State {
    pub(crate) fn remote(&mut self, id: &str) {
        let Some(a) = self.store.get(id) else { return };
        let (on, title) = (a.remote.is_none(), a.title.clone());
        match self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.remote(on, &title)) {
            Some(Ok(request)) => {
                self.remote_chosen.insert(id.into(), on);
                self.asked.insert((id.into(), request), (id.into(), "remote".into(), String::new()));
            }
            Some(Err(e)) => (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not ask the agent: {e}"))),
            None => {}
        }
    }

    pub(crate) fn remote_by_default(&mut self, from: &str, id: &str) {
        if let Some(on) = self.remote_chosen.get(from).copied() {
            self.remote_chosen.insert(id.into(), on);
        }
        let Some(a) = self.store.get(id).filter(|a| !self.demo && local::claude(&a.model)) else { return };
        let title = a.title.clone();
        if !self.remote_chosen.get(id).copied().unwrap_or_else(|| self.shell.config.remote_in(&a.folder)) {
            return;
        }
        if let Some(Ok(request)) = self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.remote(true, &title)) {
            self.asked.insert((id.into(), request), (id.into(), "remote_default".into(), String::new()));
        }
    }

    pub(crate) fn no_remote(&mut self, why: &str) {
        if self.remote_failed.as_deref() != Some(why) {
            (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("New chats start without Remote control: {why}")));
            self.remote_failed = Some(why.into());
        }
    }

    pub(crate) fn cloud(&mut self, folder: PathBuf, args: &str) {
        let (host, prompt) = agents::cloud::aimed(args);
        let said = match prompt {
            "" => (false, "Type the task after /cloud".to_string()),
            _ if remote::split(&folder).is_some() => (false, "Cloud sessions start from a folder on this computer".into()),
            _ if self.demo => {
                let n = self.store.agents.len();
                let url = if host == "claude" { format!("https://claude.ai/code/session_01DEMO{n}") } else { format!("{host}:demo-{n}") };
                self.add_cloud(folder, prompt, &url, "");
                (true, "The demo starts no cloud session: this one is pretend".into())
            }
            _ if host != "claude" => {
                let (tx, proxy, env, prompt) = (self.lines.0.clone(), Mutex::new(self.proxy.clone()), self.shell.config.agent_env(), prompt.to_string());
                let key = calls::random();
                std::thread::spawn(move || {
                    let send = |line: Value| {
                        _ = tx.send((String::new(), Some(line)));
                        _ = util::lock(&proxy).send_event(UserEvent::Lines);
                    };
                    let end = agents::cloud::run(host, &folder, &prompt, &env, |t| send(match t {
                        agents::cloud::Told::Begun(url) => serde_json::json!({"type": "nova_cloud", "key": key, "folder": folder, "prompt": prompt, "url": url, "title": ""}),
                        agents::cloud::Told::Said(text) => serde_json::json!({"type": "nova_cloud_said", "key": key, "text": text}),
                    }));
                    send(serde_json::json!({"type": "nova_cloud_end", "key": key, "error": end.err()}));
                });
                (true, format!("Starting a session {}…", agents::cloud::place(&format!("{host}:"))))
            }
            _ => {
                let (tx, proxy, env, prompt) = (self.lines.0.clone(), self.proxy.clone(), self.shell.config.agent_env(), prompt.to_string());
                std::thread::spawn(move || {
                    let line = match agents::cloud::start(&folder, &prompt, &env) {
                        Ok((url, title)) => serde_json::json!({"type": "nova_cloud", "folder": folder, "prompt": prompt, "url": url, "title": title}),
                        Err(e) => serde_json::json!({"type": "nova_cloud", "error": e}),
                    };
                    let _ = tx.send((String::new(), Some(line)));
                    let _ = proxy.send_event(UserEvent::Lines);
                });
                (true, "Starting a cloud session…".into())
            }
        };
        (self.shell.notice_ok, self.shell.notice) = (said.0, Some(said.1));
    }

    pub(crate) fn add_cloud(&mut self, folder: PathBuf, prompt: &str, url: &str, title: &str) {
        let id = agents::cloud::id(url).unwrap_or(url).to_string();
        let title = if title.is_empty() { agents::named(prompt) } else { title.to_string() };
        let text = match (agents::cloud::ours(url), agents::cloud::url(url)) {
            (true, _) => format!("**Running in the cloud:** [{url}]({url})\n\nTeleport it from ⋯ ({}) to carry on in a chat here.", self.shell.config.key("teleport")),
            (_, Some(link)) => format!("**Running {}:** [{link}]({link})", agents::cloud::place(url)),
            _ => format!("**Running {}.** Its answer appears here when it is done. Nova cannot send it more messages.", agents::cloud::place(url)),
        };
        self.store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder, model: String::new(), mode: String::new() });
        self.store.apply(&id, AgentEvent::Title(title));
        self.store.apply(&id, AgentEvent::Cloud(Some(url.into())));
        self.store.apply(&id, AgentEvent::Text(Message { user: true, text: prompt.into(), ..Default::default() }));
        self.store.apply(&id, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
        self.scene.sync(&self.store);
    }

    pub(crate) fn cloud_said(&mut self, l: &Value) {
        let text = |k: &str| l[k].as_str().unwrap_or_default().to_string();
        let chat = self.clouds.get(&text("key")).cloned();
        let error = l["error"].as_str();
        if l["type"] == "nova_cloud_end" {
            self.clouds.remove(&text("key"));
        }
        let Some(id) = chat else {
            if let Some(e) = error {
                (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("No cloud session: {e}")));
            }
            return;
        };
        match l["type"] == "nova_cloud_end" {
            true => {
                error.into_iter().for_each(|e| self.store.apply(&id, AgentEvent::Failed(e.into())));
                self.store.apply(&id, AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: error.is_some() });
            }
            false => self.store.apply(&id, AgentEvent::Text(Message { user: false, text: text("text"), ..Default::default() })),
        }
        self.scene.sync(&self.store);
    }

    pub(crate) fn teleport(&mut self, from: &str) {
        let Some((folder, url)) = self.store.get(from).and_then(|a| Some((a.folder.clone(), a.cloud.clone()?))) else { return };
        if !agents::cloud::ours(&url) {
            return (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Only Claude's cloud sessions can be teleported: this one stays {}", agents::cloud::place(&url))));
        }
        if self.demo {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some("The demo teleports nothing".into()));
        }
        let c = Config { folder: Some(folder.clone()), ..self.shell.config.clone() };
        let model = Some(c.model_for(&c.model)).filter(|_| local::claude(&c.model));
        let mut args = c.launch_args(None);
        args.extend(["--teleport".to_string(), agents::cloud::id(&url).unwrap_or_default().to_string()]);
        let token = self.call_args(&folder, None, &mut args, c.ultracode.then_some(c.model.as_str()));
        let effort = c.modes().effort(&c.model, &c.effort);
        let launch = Launch { folder, model: model.clone(), effort: Some(effort.clone()), mode: Some(c.mode.clone()), resume: None, fork: false, args, env: c.agent_env(), modes: c.modes(), standards: c.rules(), login: agents::handoff::join(accounts::CLAUDE, c.account.as_deref()) };
        let Some((id, _)) = self.start(&launch, "", token.as_ref()) else { return };
        self.took_calls(&id, None, token);
        self.store.fork(from, &id);
        self.watch_over(&id, &launch);
        let text = format!("**Teleporting** [{url}]({url}) into this chat: its conversation comes along; send a message to carry on.");
        for event in [AgentEvent::Cloud(None), AgentEvent::Model(model.unwrap_or_default()), AgentEvent::Mode(c.mode), AgentEvent::Effort(effort), AgentEvent::Text(Message { user: false, text, ..Default::default() })] {
            self.store.apply(&id, event);
        }
        self.remote_by_default(from, &id);
        self.scene.sync(&self.store);
        self.shell.open_aimed(&mut self.ui, id);
    }
}
