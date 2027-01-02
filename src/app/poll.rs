use crate::*;

pub(crate) const USAGE_EVERY: Duration = Duration::from_secs(60);
const START_REPLY: Duration = Duration::from_secs(10);
// how long one pass over agent output may hold the window; the rest goes on after its events
const PUMP_FOR: Duration = Duration::from_millis(12);
const ROOTS_EVERY: Duration = Duration::from_secs(10);
const MODELS_EVERY: Duration = Duration::from_secs(6 * 3600);

impl State {
    pub(crate) fn apply_settings(&mut self) {
        let _step = stall::step("settings");
        use std::sync::atomic::Ordering::Relaxed;
        let c = &self.shell.config;
        let reduced = c.reduced_motion.unwrap_or_else(platform::reduced_motion);
        platform::REDUCED.store(reduced, Relaxed);
        platform::AUTO_UPDATE.store(c.auto_update, Relaxed);
        platform::TIPS.store(c.hover_tips, Relaxed);
        agents::set_fade_minutes(c.fade_minutes);
        ui::editor::set_editor(&c.file_editor);
        scene::live::set_max_strands(c.max_strands);
        platform::limit_cpu(c.cpu_limit);
        scene::live::set_model_colors(&c.strand_colors);
        local::set_servers(&c.servers);
        ui::bar::set_models(c.picks());
        platform::NOTIFY.store(c.notifications, Relaxed);
        platform::set_quiet(&c.quiet_hours);
        remote::set_hosts(&c.remotes);
        (self.ui.reduced, self.scene.reduced) = (reduced, reduced);
        (self.text_scale, self.ui.contrast) = (platform::text_scale(), platform::high_contrast());
        self.hide_archived();
        self.places.clear();
    }

    pub(crate) fn poll(&mut self) {
        let _step = stall::step("the poll");
        self.polled = Some(Instant::now());
        for (reply, said) in self.starts.values_mut().filter(|s| s.at.elapsed() >= START_REPLY).filter_map(|s| s.reply.take()) {
            _ = reply.send(Ok(said));
        }
        self.take_restored();
        if !self.demo && self.models_at.elapsed() >= MODELS_EVERY {
            self.models_at = Instant::now();
            for p in agents::acp::PROVIDERS.iter().filter(|p| self.shell.config.providers.iter().any(|x| x == p.id)) {
                self.discover(p, self.shell.config.login_of(p.id).map(String::from));
            }
        }
        if local::fresh() {
            self.servers_answered();
        }
        if self.rooted.is_none_or(|t| t.elapsed() >= ROOTS_EVERY) {
            let first = self.rooted.is_none();
            self.rooted = Some(Instant::now());
            let looking = stall::step("account folders");
            let roots = accounts::config_roots();
            drop(looking);
            if first && !self.demo {
                agents::search::warm(roots.clone());
            }
            if self.watch {
                let skip = self.watchers.first().map(|w| w.skip.clone()).unwrap_or_default();
                self.watchers.retain(|w| roots.contains(&w.home));
                let new: Vec<PathBuf> = roots.iter().filter(|r| !self.watchers.iter().any(|w| &w.home == *r)).cloned().collect();
                for root in new {
                    let mut w = Watcher::background(root);
                    w.skip.clone_from(&skip);
                    self.watchers.push(w);
                }
            }
            self.shell.roots = roots;
            if first {
                self.budgets();
            }
        }
        for watcher in &mut self.watchers {
            watcher.limit = self.shell.config.max_strands as usize;
            watcher.poll(&mut self.store);
        }
        let (wait, read): (Vec<_>, Vec<_>) = std::mem::take(&mut self.promoting).into_iter().partition(|id| self.watchers.iter().any(|w| w.reading(id)));
        self.promoting = wait;
        read.iter().for_each(|id| self.lead_with(id));
        self.act_later();
        self.store.pinned = self.shell.pinned_chats();
        self.store.pinned.extend(self.shell.team.chats());
        for id in &self.store.pinned.clone() {
            self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, id));
        }
        self.store.pinned.extend(self.shell.unborn.keys().cloned());
        if self.watch {
            let limits = self.store.limits.clone();
            self.kiro.poll(&mut self.store, self.shell.config.providers.iter().any(|p| p == "kiro"));
            if self.store.limits != limits {
                self.save_limits();
                self.usage_alerts();
            }
        }
        self.list_remotes();
        if self.demo {
            agents::demo::tick(&mut self.store);
        }
        self.run_schedules(true);
        self.continue_reset();
        self.restart_idle();
        self.end_idle();
        self.follow_plan();
        for a in self.store.agents.iter_mut().filter(|a| a.dirs.is_empty()) {
            if let Some(d) = self.dirs.get(&a.id) {
                a.dirs.clone_from(d);
            }
        }
        self.joint_tend();
        self.pilot();
        self.advance();
        self.refresh_usage();
        self.resume_interrupted();
        self.store.expire(SystemTime::now());
        let store = &self.store;
        self.drivers.retain(|d| store.get(&d.id).is_some());
        self.shell.previews.keep(|id| store.get(id).map(Agent::busy));
        self.shell.apps.keep(|id| store.get(id).is_some());
        self.ui.slots = self.shell.apps.slots();
        if let Some(s) = &self.calls {
            s.keep(|caller| self.drivers.iter().any(|d| d.id == caller));
        }
        if !self.shell.config.calls && self.calls.as_ref().is_some_and(calls::Server::idle) {
            self.calls = None;
        }
        self.note_running();
        self.store.lead_runs();
        let drawn = stall::step("the scene");
        self.scene.sync(&self.store);
        drop(drawn);
        if let Some((chat, since, note)) = self.toast_open.take() {
            self.open_chat(chat, since, note);
        }
        self.alert();
        self.share();
    }

    fn servers_answered(&mut self) {
        if self.shell.config.sync_local() {
            self.shell.config.save();
        }
        ui::bar::set_models(self.shell.config.picks());
        for d in self.drivers.iter_mut().filter(|d| d.window > 0) {
            let Some(a) = self.store.agents.iter_mut().find(|a| a.id == d.id) else { continue };
            let Some(real) = local::told(&a.model).filter(|n| *n != d.window) else { continue };
            (d.window, a.context_window) = (real, real);
            match local::too_small(&a.model) {
                Some(why) => (self.shell.notice_ok, self.shell.notice) = (false, Some(why)),
                None if self.restarts.contains(&a.id) => {}
                None => self.restarts.push(a.id.clone()),
            }
        }
        self.restart_idle();
    }

    // sessions on each remote are listed on a thread now and then; a password remote waits until this run already knows its password
    fn list_remotes(&mut self) {
        let hosts = &self.shell.config.remotes;
        for a in self.store.agents.iter_mut().filter(|a| a.folder.to_str().is_some_and(|f| f.starts_with('/'))) {
            if let Some(f) = remote::adopt(&a.folder, hosts) {
                a.folder = f;
                a.home = remote::adopt(&a.home, hosts).map_or_else(|| config::home_of(&a.folder), |h| config::home_of(&h));
            }
        }
        if self.watch && self.listed.1.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
            self.listed.1 = Some(Instant::now());
            for h in hosts.iter().filter(|h| !h.password || remote::has_password(h.remote.target())).cloned() {
                let tx = self.listed.0.0.clone();
                std::thread::spawn(move || _ = tx.send(remote::sessions(&h)));
            }
        }
        let room = |s: &Store, max: u32| max == 0 || s.agents.len() < max as usize;
        for a in self.listed.0.1.try_iter().flatten().collect::<Vec<_>>() {
            if self.store.get(&a.id).is_none() && room(&self.store, self.shell.config.max_strands) {
                self.store.agents.push(a);
            }
        }
    }

    // only chats Nova runs itself: never another session, never a resume
    fn refresh_usage(&mut self) {
        for d in &mut self.drivers {
            let Some(a) = self.store.get(&d.id).filter(|a| a.parent.is_none() && !local::is(&a.model)) else { continue };
            let source = self.shell.own_key(&self.store, a);
            let stale = self.usage_asked.get(&source).is_none_or(|t| t.elapsed() >= USAGE_EVERY);
            if stale && (a.busy() || self.usage_due.contains(&source)) && d.usage().is_ok() {
                self.usage_due.remove(&source);
                self.usage_asked.insert(source, Instant::now());
            }
        }
    }

    pub(crate) fn pilot(&mut self) {
        let _step = stall::step("pull requests");
        let store = &self.store;
        let live: Vec<(String, PathBuf, bool, String)> = self.drivers.iter().filter_map(|d| store.get(&d.id)).filter(|a| a.parent.is_none() && agents::acp::provider(&a.model).is_none()).map(|a| (a.id.clone(), a.folder.clone(), !a.busy() && a.pending_permission.is_none() && !self.shell.config.paused(&a.id), a.model.clone())).collect();
        let gates = self.gates();
        self.tell_passed();
        let (store, s) = (&self.store, &mut self.shell);
        let waits = |id: &str, head: &str| store.get(id).and_then(|a| gates.iter().map(|g| g.waits(&a.home, head)).collect::<Option<Vec<_>>>()).map(|w| w.concat());
        for d in s.pilot.tick(&live, &mut s.repos, &s.config, &waits) {
            match d {
                pr::Do::Ask(id, n, sha, open) => self.ask_merge(&id, n, &sha, &open),
                pr::Do::Send(id, text, act) if self.drivers.iter().any(|d| d.id == id) => {
                    self.ours = true;
                    self.work(&id, &text, act);
                    self.ours = false;
                }
                pr::Do::Send(..) => {}
                pr::Do::Say(id, text) => self.store.apply(&id, AgentEvent::Text(Message { user: false, text, thinking: false, id: None, ..Default::default() })),
                pr::Do::Notice(ok, text) => (self.shell.notice_ok, self.shell.notice) = (ok, Some(text)),
            }
        }
    }

    pub(crate) fn take_lines(&mut self) {
        (self.lines_in, self.pumped) = (false, Instant::now());
        self.pump();
        self.share();
    }

    pub(crate) fn refresh_cli(&mut self) {
        self.cli_at = Some(Instant::now());
        self.shell.check_cli();
        if !self.demo {
            self.probe(self.shell.config.folder.clone().unwrap_or_default());
        }
    }

    fn save_limits(&self) {
        if let Some(path) = usage_path() {
            config::save_whole(&path.with_file_name("limits.json"), &agents::limits::save_all(&self.store.limits).to_string());
        }
    }

    pub(crate) fn save_usage(&self) {
        let Some(path) = usage_path() else { return };
        let mut all = self.store.usage.as_ref().map_or_else(|| serde_json::json!({}), agents::parse::save_usage);
        all["logins"] = self.store.usages.iter().filter_map(|(k, u)| Some((k.clone(), agents::parse::save_usage(u.as_ref()?)))).collect::<serde_json::Map<_, _>>().into();
        config::save_whole(&path, &all.to_string());
    }

    pub(crate) fn learn_commands(&mut self, folder: PathBuf, list: Vec<(String, String)>) {
        if !list.is_empty() {
            self.shell.latest_commands = list.clone();
            self.shell.commands.insert(folder, list);
        }
    }

    pub(crate) fn pump(&mut self) {
        let _step = stall::step("agent messages");
        self.shell.lessons_fresh();
        self.take_restored();
        self.store.claude_login.clone_from(&self.shell.config.account);
        let (before, limits) = ((self.store.usage, self.store.usages.clone()), self.store.limits.clone());
        let begun = Instant::now();
        while let Ok((id, line)) = {
            if begun.elapsed() >= PUMP_FOR {
                _ = self.proxy.send_event(UserEvent::Lines);
                Err(std::sync::mpsc::TryRecvError::Empty)
            } else {
                self.lines.1.try_recv()
            }
        } {
            if let Some(folder) = self.probes.remove(&id) {
                line.iter().for_each(modes::learn_claude);
                if self.shell.config.add_claude_models(&line.as_ref().map(agents::parse::claude_models).unwrap_or_default()) {
                    self.shell.config.save();
                    ui::bar::set_models(self.shell.config.picks());
                }
                self.learn_commands(folder, line.as_ref().and_then(agents::parse::commands).unwrap_or_default());
                continue;
            }
            if line.as_ref().is_some_and(|l| l["type"] == "nova_logins") {
                self.move_on(&id);
                continue;
            }
            if let Some(models) = line.as_ref().filter(|l| l["type"] == "nova_models").and_then(|l| l["models"].as_array()) {
                let ids: Vec<String> = models.iter().filter_map(|m| m.as_str().map(Into::into)).collect();
                let whole = line.as_ref().is_some_and(|l| l["whole"] == true);
                let asked = line.as_ref().and_then(|l| l["login"].as_str()).or(self.store.logins.get(&id).map(String::as_str)).map(String::from);
                if let Some(key) = &asked {
                    self.shell.learn_login(key, &ids, whole);
                }
                let usual = asked.as_deref().is_some_and(|k| { let (p, name) = accounts::split(k); self.shell.config.login_of(p) == name });
                let dropped = whole && usual && self.shell.config.drop_models(&ids);
                let others = asked.map_or(Vec::new(), |k| self.shell.known_models(accounts::split(&k).0));
                if self.shell.config.add_models(&ids) | self.shell.config.add_models(&others) | dropped {
                    self.shell.config.save();
                    ui::bar::set_models(self.shell.config.picks());
                }
                continue;
            }
            if let Some(distro) = line.as_ref().filter(|l| l["type"] == "nova_waking").and_then(|l| l["distro"].as_str()) {
                (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("Starting WSL ({}): this goes ahead once it is up", privacy::server(distro))));
                continue;
            }
            if let Some(l) = line.as_ref().filter(|l| l["type"] == "nova_clip") {
                self.filming = false;
                (self.shell.notice_ok, self.shell.notice) = match l["saved"].as_str() {
                    Some(path) => (true, Some(format!("Saved the replay to {}", privacy::place(std::path::Path::new(path))))),
                    None => (false, Some(format!("Could not make the replay: {}", l["error"].as_str().unwrap_or_default()))),
                };
                continue;
            }
            if let Some(distro) = line.as_ref().filter(|l| l["type"] == "nova_woke").and_then(|l| l["distro"].as_str()) {
                self.woken.insert(distro.into(), Instant::now());
                let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waking).into_iter().partition(|w| w.0 == distro);
                self.waking = later;
                for (_, action) in due {
                    self.act(Some(action));
                }
                continue;
            }
            if let Some(l) = line.as_ref().filter(|l| l["type"] == "nova_limits") {
                if let (Some(p), Some(windows)) = (l["provider"].as_str(), agents::limits::load(&l["windows"])) {
                    let key = self.store.logins.get(&id).filter(|k| accounts::split(k).0 == p).cloned().unwrap_or_else(|| p.into());
                    self.store.limits.insert(key, windows);
                }
                continue;
            }
            if let Some(done) = line.as_ref().filter(|l| l["type"] == "nova_deleted").and_then(|l| l["done"].as_array()) {
                let gone: Vec<&str> = done.iter().filter(|d| d["error"].is_null()).filter_map(|d| d["id"].as_str()).collect();
                self.store.agents.retain(|a| !gone.iter().any(|id| a.id == *id || a.parent.as_deref() == Some(id)));
                self.shell.unborn.retain(|id, _| !gone.contains(&id.as_str()));
                pulls::forget(&self.shell.code.pulls, &gone);
                if gone.iter().filter(|id| self.shell.team.forget(id)).count() > 0 {
                    self.shell.team.save();
                }
                for id in &gone {
                    self.shell.queued.remove(*id);
                    self.shell.reading.remove(*id);
                    if self.shell.goals.remove(*id).is_some() {
                        self.shell.save_goal(id);
                    }
                }
                let c = &mut self.shell.config;
                let (stars, shelved) = (c.starred.len(), c.archived.len());
                c.starred.retain(|s| !gone.contains(&s.as_str()));
                c.archived.retain(|s| !gone.contains(&s.as_str()));
                if c.forget(&gone) | ((stars, shelved) != (c.starred.len(), c.archived.len())) {
                    c.save();
                }
                self.scene.sync(&self.store);
                let errors: Vec<&str> = done.iter().filter_map(|d| d["error"].as_str()).collect();
                let (ok, said) = ui::deleted_notice(done.len(), &errors, done.iter().all(|d| d["cloud"] == true));
                (self.shell.notice_ok, self.shell.notice) = (ok, Some(said));
                continue;
            }
            if let Some(l) = line.as_ref().filter(|l| l["type"] == "nova_cloud") {
                let text = |k: &str| l[k].as_str().unwrap_or_default().to_string();
                (self.shell.notice_ok, self.shell.notice) = match l["error"].as_str() {
                    Some(e) => (false, Some(format!("No cloud session: {e}"))),
                    None => {
                        self.add_cloud(PathBuf::from(text("folder")), &text("prompt"), &text("url"), &text("title"));
                        if let Some(key) = l["key"].as_str() {
                            let id = text("url");
                            self.store.apply(&id, AgentEvent::Status(Status::Working));
                            self.clouds.insert(key.into(), id);
                        }
                        (true, Some(format!("Cloud session started: find it in the session list ({})", self.shell.config.key("sessions"))))
                    }
                };
                continue;
            }
            if let Some(l) = line.as_ref().filter(|l| l["type"] == "nova_cloud_said" || l["type"] == "nova_cloud_end") {
                self.cloud_said(l);
                continue;
            }
            if line.as_ref().is_some_and(|l| l["type"] == "nova_remote_lost") {
                let mine = self.drivers.iter().any(|d| d.id == id) && !self.restarts.contains(&id);
                if let (true, Some(folder)) = (mine, self.store.get(&id).map(|a| a.folder.clone())) {
                    let said = line.as_ref().and_then(|l| l["said"].as_str()).filter(|s| !s.is_empty()).map_or(String::new(), |s| format!(" ({s})"));
                    let text = format!("**The connection to {} ended{said}.** Send a message to resume this session there.", remote::name(&folder).unwrap_or_default());
                    self.store.apply(&id, AgentEvent::Text(Message { user: false, text, thinking: false, id: None, ..Default::default() }));
                    if said.contains("claude: not found") || said.contains("claude: command not found") {
                        self.shell.check_remote(folder);
                    }
                }
                continue;
            }
            match line.as_ref().and_then(|l| l["type"].as_str()) {
                Some(agents::driver::STARTED) => {
                    self.started(&id);
                    continue;
                }
                Some(agents::driver::FAILED) => {
                    self.start_failed(&id, line.as_ref().unwrap_or(&Value::Null));
                    continue;
                }
                Some("nova_unshared") => {
                    self.shell.notice = line.as_ref().and_then(|l| l["said"].as_str()).map(String::from);
                    continue;
                }
                _ => {}
            }
            if line.as_ref().is_none_or(turn_began) {
                self.booting.remove(&id);
            }
            let Some(mut line) = line else {
                if let Some((reply, _)) = self.starts.remove(&id).and_then(|s| s.reply) {
                    _ = reply.send(Err("The chat was stopped before it started".into()));
                }
                if self.shell.handoff.as_deref() == Some(id.as_str()) {
                    self.shell.handoff = None;
                    (self.shell.notice_ok, self.shell.notice) = (false, Some("The chat ended before its handoff summary, so no new chat was started".into()));
                }
                let was = self.store.get(&id).map(|a| a.status);
                self.store.apply(&id, AgentEvent::Exited);
                if let Some(said) = self.log_failure(&id, was) {
                    let text = format!("**The agent stopped in the middle of its turn.** Send a message to go on. It said:\n\n```\n{}\n```", said.trim());
                    self.store.apply(&id, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
                }
                self.drivers.retain(|d| d.id != id);
                self.shell.apps.ended(&id);
                if let Some(k) = self.restarts.iter().position(|r| *r == id) {
                    self.restarts.swap_remove(k);
                    self.resume(&id, "");
                } else {
                    self.halt_goal(&id, "the agent's process ended");
                }
                continue;
            };
            if let (Some(list), Some(agent)) = (agents::parse::commands(&line), self.store.get(&id)) {
                self.learn_commands(agent.folder.clone(), list);
            }
            if line["type"] == "control_response" {
                let reply = &line["response"];
                self.shell.apps.answered(&id, reply);
                match reply["request_id"].as_str().and_then(|r| self.asked.remove(&(id.clone(), r.to_string()))) {
                    Some((_, name, task)) if name == "task_output" => {
                        if let Some(out) = reply["response"]["output"].as_str() {
                            self.shell.task_output.insert(task, out.to_string());
                        }
                    }
                    Some((agent, name, _)) if name == "context_use" => {
                        let known = agents::slash::context_use(reply);
                        if let Some(u) = known.as_ref().ok().filter(|u| u.max > 0) {
                            self.store.apply(&agent, AgentEvent::ContextMax(u.max));
                        }
                        self.shell.context_use.insert(agent, known);
                    }
                    Some((_, name, _)) if name == "stop_task" => {
                        if reply["subtype"] == "error" {
                            self.shell.notice = Some(format!("Could not stop the task: {}", reply["error"].as_str().unwrap_or("no reason given")));
                        }
                    }
                    Some((agent, name, _)) if name == "remote" => {
                        let url = reply["response"]["session_url"].as_str().map(String::from);
                        (self.shell.notice_ok, self.shell.notice) = match (reply["subtype"] == "error", &url) {
                            (true, _) => (false, Some(format!("Remote control did not start: {}", reply["error"].as_str().unwrap_or("no reason given")))),
                            (_, Some(_)) => (true, Some("Remote control is on: open this chat in the Claude app, or paste the copied link".into())),
                            (_, None) => (true, Some("Remote control is off".into())),
                        };
                        if reply["subtype"] != "error" {
                            url.clone().map(Ui::copy);
                            self.store.apply(&agent, AgentEvent::Remote(url));
                        }
                    }
                    Some((agent, name, _)) if name == "remote_default" => match reply["response"]["session_url"].as_str() {
                        Some(url) if reply["subtype"] != "error" => self.store.apply(&agent, AgentEvent::Remote(Some(url.into()))),
                        _ => self.no_remote(reply["error"].as_str().unwrap_or("no reason given")),
                    },
                    Some((agent, name, before)) if name == "set_model" => {
                        if reply["subtype"] == "error" {
                            let kept = reply["model"].as_str().filter(|m| !m.is_empty()).map_or(before, String::from);
                            if !kept.is_empty() {
                                self.store.apply(&agent, AgentEvent::Model(kept));
                            }
                            let why = reply["error"].as_str().map_or("no reason given", |e| e.strip_prefix("API error: ").unwrap_or(e).trim_start_matches(|c: char| c.is_ascii_digit()).trim_start());
                            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not change the model: {why}")));
                        }
                    }
                    Some((agent, name, before)) if name == "dirs" => {
                        if reply["subtype"] == "error" {
                            self.keep_dirs(&agent, before.lines().map(PathBuf::from).collect());
                            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not change the chat's folders: {}", reply["error"].as_str().unwrap_or("no reason given"))));
                        }
                    }
                    Some((agent, name, args)) => {
                        let text = agents::slash::note(&name, &args, reply);
                        self.store.apply(&agent, AgentEvent::Text(Message { user: false, text, thinking: false, id: None, ..Default::default() }));
                    }
                    None => {}
                }
            }
            if line["type"] == "control_request" && line["request"]["subtype"] == "can_use_tool" {
                if self.page_asks(&id, &mut line) {
                    continue;
                }
                let folder = self.store.get(&id).map(|a| a.folder.clone()).unwrap_or_default();
                let desk = line["request"]["tool_name"].as_str().and_then(|t| t.strip_prefix("mcp__")?.strip_prefix(calls::NAME)?.strip_prefix("__")).filter(|t| t.starts_with(computer::PREFIX));
                if let Some(app) = desk.and_then(|t| computer::app(t, &line["request"]["input"])) {
                    line["request"]["nova_app"] = app.into();
                }
                match rules::screen(&self.shell.rules, &line["request"], &folder) {
                    rules::Screen::Show(offer) => {
                        if let Some(offer) = offer {
                            line["request"]["permission_suggestions"] = offer;
                        }
                    }
                    screen => {
                        self.ruled(&id, &line, screen);
                        continue;
                    }
                }
            }
            if line["type"] == "command_lifecycle" && line["state"] == "queued" {
                self.deliver_now(&id, line["command_uuid"].as_str().unwrap_or_default());
            }
            if line["subtype"] == "bridge_state" && self.shell.config.remote_default && !self.remote_chosen.contains_key(&id) && self.store.get(&id).is_some_and(|a| a.remote.is_none()) {
                if line["state"] == "policy_disabled" || line["failure_kind"] == "terminal" {
                    self.no_remote(line["detail"].as_str().unwrap_or("the connection was refused"));
                }
                continue;
            }
            let turned = line["type"] == "result" || (line["type"] == "system" && line["subtype"] == "init");
            let was = self.store.get(&id).map(|a| a.status);
            let filled = self.store.get(&id).map_or(0, |a| a.context_tokens);
            let asked = self.store.get(&id).and_then(|a| a.pending_permission.clone()).filter(|p| apps::asked_by_page(&p.tool_use));
            let ahead = self.store.get(&id).and_then(|a| turn_ahead(a, &line, a.tasks.len()));
            if let Some((g, ahead)) = self.shell.goals.get_mut(&id).zip(ahead) {
                match ahead {
                    true => g.expect(),
                    false => g.took(),
                }
            }
            if let Some(ahead) = ahead {
                self.shell.team.ahead(&id, ahead);
            }
            let known = self.shell.config.open_chrome && self.store.chrome_away(&id);
            self.store.apply_live(&id, &line);
            if let Some(need) = Some(&line).filter(|_| self.shell.config.open_chrome && !self.demo).and_then(|l| self.store.needs_chrome(&id, l, known)) {
                agents::chrome::open_for(need);
                if need == agents::chrome::Need::Away {
                    (self.shell.notice_ok, self.shell.notice) = (true, Some("Opening Chrome for this chat".into()));
                }
            }
            if self.learns() {
                lessons::hear(&self.shell.lessons, &id, &line);
            }
            let shrunk = self.store.get(&id).is_some_and(|a| agents::acp::provider(&a.model).is_some() && filled > 20_000 && a.context_tokens < filled / 2);
            if shrunk || (line["subtype"] == "compact_boundary" && line["parent_tool_use_id"].is_null()) {
                self.shell.role_lost(&id);
                lessons::compacted(&self.shell.lessons, &id);
                if let Some(dir) = self.store.task(&id).filter(|_| self.pressed.remove(&id)) {
                    context::compacted(dir, &id);
                }
            }
            let near = self.store.get(&id).is_some_and(|a| a.parent.is_none() && a.context_pct() >= context::NEAR && agents::acp::provider(&a.model).is_none());
            if let Some(dir) = self.store.task(&id).filter(|_| near && !self.pressed.contains(&id)) {
                context::filling(dir, &id);
                self.pressed.insert(id.clone());
            }
            if cfg!(windows) && self.store.get(&id).is_some_and(|a| agents::acp::provider(&a.model).is_none()) {
                self.shell.apps.hear(&id, &line);
            }
            let now = self.store.get(&id).and_then(|a| a.pending_permission.as_ref()).map(|p| apps::asked_by_page(&p.tool_use));
            match (asked, now) {
                (None, Some(true)) => {
                    if !was.is_some_and(|s| s == Status::Working) {
                        self.idle_asks.insert(id.clone());
                    }
                    self.shell.previews.refocus();
                }
                (Some(ask), None) if line["type"] == "result" => {
                    self.store.apply(&id, AgentEvent::Permission(Some(ask)));
                    self.idle_asks.insert(id.clone());
                }
                (Some(_), None) if line["type"] == "control_cancel_request" => self.close_ask(&id),
                _ => {}
            }
            if let Some(w) = self.persisting.get_mut(&id) {
                w.hear(&line);
            }
            self.log_failure(&id, was);
            if let Some(why) = agents::parse::refusal(&line) {
                (self.shell.notice_ok, self.shell.notice) = (false, Some(why));
            }
            let ready = |(a, t, _): &(String, String, Value)| self.store.get(a).and_then(|a| a.pending_permission.as_ref()).is_some_and(|p| !p.request_id.is_empty() && p.tool_use == *t);
            if let Some((agent, _, response)) = self.early.iter().position(ready).map(|k| self.early.swap_remove(k)) {
                self.respond(&agent, response);
            }
            if line["type"] == "result" {
                self.early.retain(|e| e.0 != id);
                if self.shell.handoff.as_deref() == Some(id.as_str()) {
                    self.persisting.remove(&id);
                    self.finish_handoff(&id, &line);
                }
                self.await_reset(&id);
                self.on_limit(&id);
                self.persist(&id, &line);
                if let Some(g) = self.shell.goals.get_mut(&id) {
                    g.ready();
                }
            }
            let local = self.store.get(&id).is_some_and(|a| local::is(&a.model));
            let source = self.store.get(&id).and_then(|a| agents::acp::provider(&a.model)).map_or("claude", |p| p.0.id);
            let said = line["type"] == "ai-title" || (line["type"] == "assistant" && line["message"]["content"].as_array().is_some_and(|c| c.iter().any(|b| b["type"] == "text")));
            if (turned || said) && source != "claude" && !self.demo {
                if let Some(c) = self.store.get(&id).filter(|a| a.parent.is_none()).and_then(agents::chats::live) {
                    agents::chats::keep(c);
                }
            }
            if turned && source == "claude" && self.drivers.iter().any(|d| d.id == id) {
                self.ask_context(id.clone());
            }
            if local && line["type"] == "result" {
                local::refresh();
            }
            if turned && !local {
                let login = self.store.get(&id).map_or(source.into(), |a| self.shell.own_key(&self.store, a));
                self.usage_due.insert(login.clone());
                if self.usage_asked.get(&login).is_none_or(|t| t.elapsed() >= USAGE_EVERY) && self.drivers.iter_mut().find(|d| d.id == id).is_some_and(|d| d.usage().is_ok()) {
                    self.usage_asked.insert(login, Instant::now());
                }
            }
        }
        self.calling.extend(self.calls.iter().flat_map(|s| s.calls.try_iter()));
        self.take_calls();
        self.take_team();
        self.advance();
        self.shell.previews.tick();
        self.shell.apps.tick();
        self.ask_pages();
        self.ask_sites();
        let (store, team, mut read) = (&self.store, &self.shell.team, Vec::new());
        self.waits.retain(|(id, reply)| match store.get(id) {
            Some(a) if a.status == Status::Working => true,
            a => {
                if reply.send(a.map(|a| team.reply(a)).ok_or_else(|| format!("Chat {id} is gone from Nova"))).is_ok() {
                    read.push(id.clone());
                }
                false
            }
        });
        read.iter().for_each(|id| self.hear(id));
        while let Some((i, done)) = self.rewound.iter().enumerate().find_map(|(i, r)| Some((i, r.0.try_recv().ok()?))) {
            let (ok, resend) = (done.is_ok(), self.rewound.remove(i).1);
            (self.shell.notice_ok, self.shell.notice) = match done {
                Ok(()) => (true, Some("Files are back as they were at that message".into())),
                Err(e) => (false, Some(e)),
            };
            match resend {
                Some((id, text)) if ok => self.send(&id, &text),
                Some((id, text)) => self.shell.set_draft(&mut self.ui, id, &text),
                None => {}
            }
        }
        while let Ok((id, name, done)) = self.renamed.1.try_recv() {
            self.renamed(&id, name, done);
        }
        while let Ok((id, found)) = self.found_dirs.1.try_recv() {
            match found {
                Ok(dir) => self.add_dir(id.as_deref(), dir),
                Err(e) => (self.shell.notice_ok, self.shell.notice) = (false, Some(e)),
            }
        }
        while let Ok(saved) = self.exported.1.try_recv() {
            (self.shell.notice_ok, self.shell.notice) = (saved.is_ok(), Some(saved.map_or_else(|e| format!("Could not export: {e}"), |path| format!("Saved the transcript to {}", if privacy::on() { path.parent().map_or(String::new(), privacy::place) } else { path.display().to_string() }))));
        }
        while let Ok((folder, done)) = self.removed.1.try_recv() {
            self.removing.retain(|f| *f != folder);
            self.shell.notice_ok = done.is_ok();
            self.shell.notice = Some(match done {
                Ok(()) => format!("Removed the worktree {}", privacy::place(&folder)),
                Err(e) => format!("Could not remove the worktree: {e}"),
            });
        }
        while let Some((i, (from, at, restore, resend, found))) = self.looked.iter().enumerate().find_map(|(i, rx)| Some((i, rx.try_recv().ok()?))) {
            self.looked.remove(i);
            match found {
                Ok(parent) => self.rewind(&from, &at, restore, resend, Some(parent)),
                Err(e) => {
                    (self.shell.notice_ok, self.shell.notice) = (false, Some(e));
                    if let Some(text) = resend {
                        self.shell.set_draft(&mut self.ui, from, &text);
                    }
                }
            }
        }
        if std::mem::take(&mut lock(&self.shell.setup).signed) {
            self.store.signed_out = false;
            (self.shell.notice_ok, self.shell.notice) = (true, Some("Signed in to Claude".into()));
        }
        if (self.store.usage, &self.store.usages) != (before.0, &before.1) && !self.demo {
            self.save_usage();
        }
        modes::CREDITS.store(self.store.usage_of(&agents::handoff::join(accounts::CLAUDE, self.shell.config.account.as_deref())).is_some_and(|u| u.credits.is_some()), std::sync::atomic::Ordering::Relaxed);
        if self.store.limits != limits && !self.demo {
            self.save_limits();
        }
        self.note_running();
        self.usage_alerts();
        self.scene.sync(&self.store);
        self.alert();
        self.advance_team();
        if self.hidden {
            self.trim_at.get_or_insert(Instant::now() + TRIM_SETTLED);
        }
    }

    fn log_failure(&self, id: &str, was: Option<Status>) -> Option<String> {
        let a = self.store.get(id).filter(|a| !self.demo && a.status == Status::Error && was.is_some_and(|w| w != Status::Error))?;
        let stderr = self.drivers.iter().find(|d| d.id == id).map(Driver::stderr).unwrap_or_default();
        crash::chat_failed(id, &a.title, &a.folder, a.error.as_deref(), &stderr);
        stderr.into_iter().rev().find(|l| !l.trim().is_empty()).filter(|_| a.error.is_none())
    }

    pub(crate) fn discover(&self, p: &'static agents::acp::Provider, login: Option<String>) {
        let (tx, proxy) = (self.lines.0.clone(), self.proxy.clone());
        let key = accounts::join(p.id, login.as_deref());
        std::thread::spawn(move || {
            let env = accounts::env(login.as_deref());
            let _ = tx.send((String::new(), Some(serde_json::json!({"type": "nova_models", "models": agents::acp::models(p, env), "whole": true, "login": key}))));
            let _ = proxy.send_event(UserEvent::Lines);
        });
    }

    pub(crate) fn provider(&mut self, id: &str) {
        let Some(p) = agents::acp::PROVIDERS.iter().find(|p| p.id == id) else { return };
        if agents::acp::find(p.cmd).is_none() {
            let started = if p.install.starts_with("http") { platform::open(p.install) } else { platform::console(p.install, p.install.starts_with("irm "), &[]) };
            (self.shell.notice_ok, self.shell.notice) = match started {
                Ok(_) => {
                    setup::note(&self.shell.cli_jobs, p.id, if p.install.starts_with("http") { "Opened its download page in your browser; click Check again once it is installed".into() } else { "Opened its installer in a console window; click Check again once it finishes".into() });
                    (true, Some(format!("Getting {}: turn it on here once it is installed", p.name)))
                }
                Err(e) => (false, Some(format!("Could not start the download: {e}"))),
            };
            return;
        }
        let c = &mut self.shell.config;
        match c.providers.iter().position(|x| x == id) {
            Some(k) => {
                c.providers.remove(k);
                if agents::acp::provider(&c.model).is_some_and(|m| m.0.id == id) {
                    c.model = Config::default().model;
                }
            }
            None => c.providers.push(id.into()),
        }
        c.save();
        let on = c.providers.iter().any(|x| x == id);
        self.apply_settings();
        if on {
            self.discover(p, self.shell.config.login_of(p.id).map(String::from));
        }
    }

    pub(crate) fn use_login(&mut self, id: &str, name: Option<String>) {
        self.shell.use_login(id, name);
        if let Some(p) = agents::acp::PROVIDERS.iter().find(|p| p.id == id && !self.demo && self.shell.config.providers.iter().any(|x| x == p.id)) {
            self.discover(p, self.shell.config.login_of(p.id).map(String::from));
        }
    }

    pub(crate) fn settle_logins(&mut self) {
        let _step = stall::step("logins");
        if let Some(said) = self.shell.settle_logins() {
            _ = self.notify(toast::note(toast::Kind::Asked, "Login not found", &said));
        }
    }

    pub(crate) fn sign_in(&mut self, id: &str, login: Option<String>) {
        if self.demo {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some("The demo opens no sign-in".into()));
        }
        let Some(p) = agents::acp::PROVIDERS.iter().find(|p| p.id == id) else { return };
        let line = std::iter::once(p.cmd).chain(p.login.iter().copied()).collect::<Vec<_>>().join(" ");
        (self.shell.notice_ok, self.shell.notice) = match platform::console(&line, false, &accounts::env(login.as_deref())) {
            Ok(_) => (true, Some(format!("Sign in to {} in the console window that opened", login.as_deref().unwrap_or(p.name)))),
            Err(e) => (false, Some(format!("Could not open the sign-in: {e}"))),
        };
    }
}
