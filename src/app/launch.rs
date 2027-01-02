use crate::*;

const WAKERS: [&str; 2] = ["ScheduleWakeup", "CronCreate"];
const BUSY_ELSEWHERE: &str = "This chat is working in another program: send again when its turn ends";

impl State {
    fn args_for(&self, a: &agents::Agent) -> Vec<String> {
        let c = &self.config_of(&a.id);
        Config { model: a.model.clone(), chrome: a.chrome.unwrap_or(c.chrome), add_dirs: c.dirs_for(&a.home), folder: Some(self.design_folder(a)), ..c.clone() }.launch_args(None)
    }

    fn rules_for(&self, a: &agents::Agent) -> String {
        Config { folder: Some(self.design_folder(a)), ..self.config_of(&a.id) }.rules()
    }

    fn design_folder(&self, a: &agents::Agent) -> PathBuf {
        let here = a.here();
        if config::home_of(&here) == a.home { here } else { a.home.clone() }
    }

    pub(crate) fn resume(&mut self, from: &str, text: &str) -> bool {
        let _step = stall::step("starting a chat again");
        self.whole(from);
        let kept: Vec<String> = self.store.get(from).and_then(|a| a.unsent.as_ref()).into_iter().flatten().map(|k| k.1.clone()).collect();
        let text = if kept.iter().any(|k| k == text || agents::relay::shown(k).is_some_and(|k| k == text)) { "" } else { text };
        let all = [&kept[..], &[text.to_string()]].concat().join("\n\n");
        let unborn = self.shell.unborn.contains_key(from);
        if let Some(c) = self.unresumable(from).filter(|_| !unborn) {
            return self.carry_on(&c, all.trim_end());
        }
        let Some(a) = self.store.get(from).filter(|a| a.parent.is_none()) else { return false };
        if a.source == Source::External && a.busy() {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(BUSY_ELSEWHERE.into()));
            return false;
        }
        if let Some((provider, name)) = self.lost_login(from) {
            let to = agents::handoff::Dest { model: a.model.clone(), account: Some(self.shell.config.login_of(&provider).filter(|n| accounts::exists(n)).map_or_else(|| accounts::main_name(&provider), Into::into)) };
            let on = agents::handoff::login_label(&accounts::join(&provider, to.account.as_deref()));
            let carried = self.carry(from, all.trim_end(), Some(to), "").is_some();
            if carried {
                (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("The login {} was removed, so this chat carries on in a new chat on {}", privacy::account(&name), privacy::account(&on))));
            }
            return carried;
        }
        if let Some(cloud) = &a.cloud {
            let said = if !agents::cloud::ours(cloud) { format!("This session runs {}: Nova cannot send it messages", agents::cloud::place(cloud)) } else { format!("This is a cloud session: teleport it ({}) to send it messages here", self.shell.config.key("teleport")) };
            (self.shell.notice_ok, self.shell.notice) = (false, Some(said));
            return false;
        }
        if a.folder.to_str().is_some_and(|f| f.starts_with('/')) {
            let said = format!("This session ran on another machine in {}: add that machine under Settings > Remotes, with a default folder that holds it, then send again", privacy::place(&a.folder));
            (self.shell.notice_ok, self.shell.notice) = (false, Some(said));
            return false;
        }
        if let Some(h) = remote::host(&a.folder) {
            remote::retry(h.remote.target());
        }
        let given = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let fork = a.source == Source::External && a.ended.is_none();
        let (model, effort, mode, home) = (a.model.clone(), a.effort.clone(), given(&a.mode), a.home.clone());
        let (launch, token, lead) = match self.shell.unborn.remove(from) {
            Some(u) => (Launch { model: Some(self.config_of(from).model_for(&model)), effort, mode, ..u.launch }, u.token, u.lead),
            None => {
                let mut launch = Launch { folder: a.here(), model: given(&a.model), effort: a.effort.clone(), mode: given(&a.mode), resume: Some(from.into()), fork, args: self.args_for(a), env: self.config_of(from).agent_env(), modes: self.config_of(from).modes(), standards: self.rules_for(a), login: self.config_of(from).login_key(&a.model) };
                let ultra = launch.modes.ultracode.then(|| launch.model.clone().unwrap_or_default());
                let token = self.call_args(&launch.folder, Some(from), &mut launch.args, ultra.as_deref());
                (launch, token, None)
            }
        };
        let id = if unborn { from.into() } else { launch.id() };
        let Some((id, _)) = self.start_as(id, &launch, "", token.as_ref()) else { return false };
        if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == from) {
            let gone = a.unsent.take().unwrap_or_default();
            a.messages.retain(|m| !gone.iter().any(|g| m.id.as_ref() == Some(&g.0)));
        }
        self.took_calls(&id, Some(from), token);
        self.move_goal(from, &id);
        self.store.fork(from, &id);
        self.watch_over(&id, &launch);
        self.shell.carry_role(from, &id, true);
        self.remote_by_default(from, &id);
        self.carry_dirs(&id);
        let pinned = unborn && lead.is_none() && kept.is_empty() && !make::is(&model);
        if let Some(folder) = lead {
            self.crown(&folder, &id);
        }
        if kept.is_empty() && text.is_empty() {
            return true;
        }
        self.shell.aim_at(from, &id);
        for k in &kept {
            _ = self.send_own(&id, k, true);
        }
        if !text.is_empty() {
            let text = if pinned { self.shell.config.with_pins(&home, text) } else { text.into() };
            self.send(&id, &text);
        }
        self.starting(&id);
        true
    }

    pub(crate) fn starting(&mut self, id: &str) {
        if self.store.get(id).is_some_and(|a| !a.doing.is_empty()) {
            self.store.apply(id, AgentEvent::Doing("Starting Claude".into()));
        }
    }

    fn carry_on(&mut self, c: &agents::chats::Chat, text: &str) -> bool {
        self.carry(&c.id, text, None, &agents::chats::why(c)).is_some()
    }

    // the CLI cannot turn Claude in Chrome on live (mcp_toggle only knows servers it started with, and saves to ~/.claude.json), so the session restarts
    pub(crate) fn browser(&mut self, id: &str) {
        let Some(a) = self.store.get(id) else { return };
        let (on, wait) = (!a.chrome.unwrap_or(self.shell.config.chrome), a.busy() || !a.tasks.is_empty());
        let when = match (self.demo, wait) {
            (true, _) => "the demo restarts nothing",
            (_, true) => "the session restarts with it once this turn and its background tasks end",
            _ => "the session restarted with it and carries on",
        };
        self.store.apply(id, AgentEvent::Chrome(on));
        let text = format!("**Claude in Chrome {}:** {when}", if on { "on" } else { "off" });
        self.store.apply(id, AgentEvent::Text(Message { user: false, text, thinking: false, id: None, ..Default::default() }));
        if !self.demo && !self.restarts.iter().any(|r| r == id) {
            self.restarts.push(id.into());
        }
        self.restart_idle();
    }

    /// Once `claude auth status` or Codex's token names the plan, the model lists lock what it cannot use, and a default set to one of those moves off it.
    pub(crate) fn follow_plan(&mut self) {
        let (plan, codex) = { let s = lock(&self.shell.setup); (s.plan.clone(), s.codex_plan.clone()) };
        if !ui::bar::set_plan(plan, codex) {
            return;
        }
        let c = &mut self.shell.config;
        if ui::bar::locked(&c.model).is_some() {
            if let Some((_, id)) = c.model_choices().into_iter().find(|m| ui::bar::locked(&m.1).is_none()) {
                c.model = id;
                c.save();
            }
        }
    }

    pub(crate) fn restart_idle(&mut self) {
        let store = &self.store;
        let ready: Vec<&String> = self.restarts.iter().filter(|id| store.get(id).is_some_and(|a| !a.busy() && a.tasks.is_empty())).collect();
        self.drivers.retain(|d| !ready.contains(&&d.id));
    }

    fn may_end(&self, id: &str) -> bool {
        let live = |id: &str| self.drivers.iter().any(|d| d.id == id);
        let rests = |a: &Agent| {
            let waits = a.tools.keys().any(|t| WAKERS.contains(&t.as_str()));
            a.status == Status::Waiting && a.tasks.is_empty() && !a.messages.is_empty() && a.unsent.is_none() && !waits
        };
        self.store.get(id).is_some_and(rests)
            && self.free(id)
            && self.remote_chosen.get(id) != Some(&true)
            && !self.starts.contains_key(id)
            && !self.shell.has_queued(id)
            && !self.shell.goals.get(id).is_some_and(goal::Goal::working)
            && !self.shell.team.loops.iter().any(|l| l.state == team::State::On && [&l.caller, &l.builder, &l.checker].into_iter().any(|c| c == id))
            && !self.reports.iter().any(|r| r.caller == id || r.chat == id)
            && !self.owed.contains(id)
            && !self.shell.joint.shared.in_line(id)
            && !self.store.called.iter().any(|(chat, by)| (chat == id && live(by)) || (by == id && self.store.get(chat).is_some_and(|a| owes(a, live(chat), self.owed.contains(chat)))))
            && !self.store.agents.iter().any(|a| a.id != id && a.busy() && root_of(&self.store, &a.id) == id)
            && self.unresumable(id).is_none()
    }

    pub(crate) fn end_idle(&mut self) {
        let after = Duration::from_secs(u64::from(self.shell.config.idle_end) * 60);
        if self.demo || after.is_zero() {
            return self.resting.clear();
        }
        let idle: Vec<String> = self.drivers.iter().map(|d| d.id.clone()).filter(|id| self.may_end(id)).collect();
        let over = rested(&mut self.resting, idle, Instant::now(), after);
        self.drivers.retain(|d| !over.contains(&d.id));
    }

    /// Forks the session from just before user message `at`, with that message back in the prompt; `restore` also puts files back as they were then.
    pub(crate) fn rewind(&mut self, from: &str, at: &str, restore: bool, resend: Option<String>, found: Option<Option<String>>) {
        self.whole(from);
        let Some(a) = self.store.get(from).cloned() else { return };
        if let Some(name) = remote::name(&a.folder).filter(|_| self.demo) {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("The demo starts nothing on {}", privacy::server(&name))));
        }
        let Some(keep) = a.messages.iter().position(|m| m.id.as_deref() == Some(at)) else {
            return if let Some(text) = resend { self.shell.set_draft(&mut self.ui, from.into(), &text) };
        };
        if restore && a.busy() {
            if let Some(text) = resend {
                self.shell.set_draft(&mut self.ui, from.into(), &text);
            }
            return (self.shell.notice_ok, self.shell.notice) = (false, Some("Stop the agent before restoring files".into()));
        }
        let env = self.config_of(from).agent_env();
        let parent = match found {
            Some(parent) => parent,
            None => {
                let (tx, rx) = channel();
                let (folder, from, at, roots, proxy) = (a.folder.clone(), from.to_string(), at.to_string(), self.shell.roots.clone(), self.proxy.clone());
                std::thread::spawn(move || {
                    let found = if remote::split(&folder).is_some() {
                        remote::parent(&folder, &from, &at).map_err(|e| e.to_string())
                    } else {
                        roots.iter().find_map(|r| agents::export::find_in(r, &from)).map(|t| agents::export::parent_of(&t, &at)).ok_or_else(|| "This session has no transcript to rewind".to_string())
                    };
                    _ = tx.send((from, at, restore, resend, found));
                    _ = proxy.send_event(UserEvent::Lines);
                });
                self.looked.push(rx);
                return if let Some(name) = remote::name(&a.folder) { (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("Reading this session on {}…", privacy::server(&name)))) };
            }
        };
        if restore {
            let mut cmd = remote::command(&a.folder, &["claude", "-p", "--resume", from, "--rewind-files", at], &agents::driver::checkpoints(env.clone()));
            let ((tx, rx), folder, proxy) = (channel(), a.folder.clone(), self.proxy.clone());
            self.rewound.push((rx, None));
            std::thread::spawn(move || {
                _ = tx.send(match cmd.output() {
                    Ok(o) if o.status.success() => Ok(()),
                    Ok(o) => {
                        remote::refused(&folder, &String::from_utf8_lossy(&o.stderr));
                        Err(format!("Could not restore files: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("claude failed")))
                    }
                    Err(e) => Err(format!("Could not restore files: {e}")),
                });
                _ = proxy.send_event(UserEvent::Lines);
            });
        }
        let given = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let mut args = self.args_for(&a);
        args.extend(parent.iter().flat_map(|p| ["--resume-session-at".to_string(), p.clone()]));
        let resume = parent.as_ref().map(|_| from.to_string());
        let ultra = self.ultra(from).then_some(a.model.as_str());
        let folder = a.here();
        let token = self.call_args(&folder, Some(from), &mut args, ultra);
        let launch = Launch { folder, model: given(&a.model), effort: a.effort.clone(), mode: given(&a.mode), fork: resume.is_some(), resume, args, env, modes: self.config_of(from).modes(), standards: self.rules_for(&a), login: self.config_of(from).login_key(&a.model) };
        let Some((id, _)) = self.start(&launch, "", token.as_ref()) else {
            if let Some(text) = resend {
                self.shell.set_draft(&mut self.ui, from.into(), &text);
            }
            return;
        };
        self.took_calls(&id, Some(from), token);
        self.store.fork_at(from, &id, keep);
        self.watch_over(&id, &launch);
        self.shell.carry_role(from, &id, false);
        self.remote_by_default(from, &id);
        self.carry_dirs(&id);
        self.scene.sync(&self.store);
        match resend {
            None => self.shell.open_aimed_with(&mut self.ui, id, Some(a.messages[keep].text.as_str()).filter(|t| !goal::ours(t)).unwrap_or_default()),
            Some(text) => {
                self.shell.open_aimed_with(&mut self.ui, id.clone(), "");
                if let Some(last) = self.rewound.last_mut().filter(|_| restore) {
                    last.1 = Some((id, text));
                } else {
                    self.send(&id, &text);
                }
            }
        }
    }

    pub(crate) fn start(&mut self, launch: &Launch, prompt: &str, token: Option<&Token>) -> Option<(String, Option<String>)> {
        self.start_as(launch.id(), launch, prompt, token)
    }

    fn start_as(&mut self, id: String, launch: &Launch, prompt: &str, token: Option<&Token>) -> Option<(String, Option<String>)> {
        if let Some(name) = remote::name(&launch.folder).filter(|_| self.demo) {
            (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("The demo starts nothing on {}", privacy::server(&name))));
            return None;
        }
        if let (Some(s), Some((token, calls, _))) = (&self.calls, token) {
            s.bind(token.clone(), &id, *calls);
        }
        let refresh = (!self.demo && remote::split(&launch.folder).is_none()).then(|| self.shell.nova_refresh(&launch.folder));
        let task = token.and_then(|t| t.2.as_ref()).map(|(dir, _)| (dir.clone(), self.shell.config.projects.clone()));
        let (tx, proxy, own) = (self.lines.0.clone(), self.proxy.clone(), id.clone());
        let on_line = move |id: &str, line| {
            let _ = tx.send((id.to_string(), line));
            let _ = proxy.send_event(UserEvent::Lines);
        };
        let tell = on_line.clone();
        let (folder, far) = (launch.folder.clone(), remote::split(&launch.folder).is_some());
        let before = move || {
            if !far && !folder.is_dir() {
                return;
            }
            if let Some(refresh) = refresh {
                refresh();
            }
            if let Some((dir, projects)) = task {
                if let Err(e) = context::join(&dir, &own, &projects) {
                    tell(&own, Some(serde_json::json!({"type": "nova_unshared", "said": format!("Could not make the shared memory folder {}: {e}", dir.display())})));
                }
            }
        };
        let mut driver = Driver::spawn(id.clone(), launch, before, on_line);
        let uuid = (!prompt.is_empty()).then(|| driver.prompt(prompt, !self.quoted).ok()).flatten();
        self.drivers.push(driver);
        self.starts.insert(id.clone(), Start { launch: launch.clone(), token: token.cloned(), lead: None, from: None, sent: Vec::new(), reply: None, run: None, at: Instant::now() });
        Some((id, uuid))
    }

    pub(crate) fn started(&mut self, id: &str) {
        let Some(mut s) = self.starts.remove(id) else { return };
        if let Some((reply, said)) = s.reply.take() {
            _ = reply.send(Ok(said));
        }
        self.booting.insert(id.into(), s);
    }

    pub(crate) fn start_of(&mut self, id: &str) -> Option<&mut Start> {
        match self.starts.get_mut(id) {
            Some(s) => Some(s),
            None => self.booting.get_mut(id),
        }
    }

    pub(crate) fn start_failed(&mut self, id: &str, line: &Value) {
        let Some(mut s) = self.starts.remove(id) else { return };
        let said = line["said"].as_str().unwrap_or_default();
        let model = s.launch.model.clone().unwrap_or_default();
        let missing = line["missing"] == true && agents::acp::provider(&model).is_none();
        let local = local::is(&model);
        let folder = s.launch.folder.clone();
        let stopped = line["stopped"] == true;
        let why = match (missing, local) {
            _ if stopped => "Stopped before it started".to_string(),
            (true, _) => {
                crash::log(&format!("Could not start claude in {}: {said}", folder.display()));
                "Claude Code is not installed: install it in Manage > Installation".to_string()
            }
            (false, local) => {
                crash::log(&format!("Could not start {} in {}: {said}", if model.is_empty() { "claude" } else { &model }, folder.display()));
                if local { said.to_string() } else { format!("Could not start the agent: {said}") }
            }
        };
        self.drivers.retain(|d| d.id != id);
        self.restarts.retain(|r| r != id);
        self.persisting.remove(id);
        self.shell.apps.ended(id);
        let pursued = goal::unstarted(&mut self.shell.goals, id, unsent_goal(&mut s.sent));
        self.shell.save_goal(id);
        let told = s.reply.map(|(reply, _)| reply.send(Err(why.clone()))).is_some();
        let (mut typed, kept) = self.store.agents.iter_mut().find(|a| a.id == id).map(|a| take_unsent(&mut a.messages, s.sent)).unwrap_or_default();
        let pins = self.shell.config.pins_said(&config::home_of(&folder));
        typed.iter_mut().for_each(|t| *t = t.strip_prefix(pins.as_str()).unwrap_or(t).to_string());
        typed = typed.into_iter().map(|t| agents::relay::typed(&t).unwrap_or(t)).collect();
        typed.extend(self.rewound.iter_mut().find_map(|r| r.1.take_if(|r| r.0 == id)).map(|r| r.1));
        let waiting: Vec<usize> = self.shell.config.schedules.iter().enumerate().filter(|(_, r)| r.queued && r.bound() == Some(id) && self.shell.queue_holds(id, &r.text())).map(|(i, _)| i).collect();
        let prompts: Vec<String> = waiting.iter().map(|i| self.shell.config.schedules[*i].text()).collect();
        let prompts: Vec<&str> = prompts.iter().map(String::as_str).collect();
        let queued = self.shell.queued.remove(id).map(|q| agents::relay::typed_only(&q, &prompts));
        typed.extend(queued.filter(|q| !q.is_empty()));
        let (old, from) = if s.lead.is_some() { (s.from, None) } else { (None, s.from) };
        let begun = s.launch.resume.is_some() && !s.launch.fork;
        let keep = from.is_none() && (begun || pursued.is_some() || !typed.is_empty() || self.shell.has_draft(&self.ui, id) || !(told || s.run.is_some()));
        if keep {
            if s.lead.is_some() {
                match &old {
                    Some(old) => self.relink(id, old),
                    None if self.shell.config.forget(&[id]) => self.shell.config.save(),
                    None => {}
                }
            }
            if !begun {
                self.shell.unborn.insert(id.into(), Unborn { launch: s.launch, token: s.token, lead: s.lead });
            }
            self.shell.role_lost(id);
            let ends = if stopped { vec![AgentEvent::Status(Status::Done), AgentEvent::Exited] } else { vec![AgentEvent::Failed(why.clone()), AgentEvent::Exited, AgentEvent::Status(Status::Error)] };
            ends.into_iter().for_each(|e| self.store.apply(id, e));
        } else {
            self.unstart(id, from.as_deref());
        }
        let back = from.unwrap_or_else(|| id.into());
        self.shell.hand_draft(&mut self.ui, id, &back);
        if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == back) {
            a.unsent = Some(kept.iter().map(|(m, text)| (m.id.clone().unwrap_or_default(), text.clone())).collect());
            a.messages.extend(kept.into_iter().map(|k| k.0));
        }
        if !typed.is_empty() {
            self.shell.set_draft(&mut self.ui, back.clone(), &typed.join("\n\n"));
        }
        if let Some(goal) = pursued {
            self.shell.goal_back(&mut self.ui, &back, &goal);
        }
        if self.shell.handoff.as_deref() == Some(id) {
            self.shell.handoff = None;
            self.shell.handoffs.to = None;
        }
        if missing {
            self.shell.open_setup(&mut self.ui);
        }
        (self.shell.notice_ok, self.shell.notice) = (stopped, Some(why.clone()));
        let run = s.run.and_then(|run| schedule::unsent(&mut self.shell.config.schedules, &run, id));
        for i in waiting.into_iter().chain(run) {
            self.schedule_ran(i, Some(why.clone()));
        }
        if local {
            local::refresh();
        }
        self.scene.sync(&self.store);
    }

    fn unstart(&mut self, id: &str, from: Option<&str>) {
        if let Some(from) = from {
            self.relink(id, from);
            self.move_goal(id, from);
            self.shell.aim_at(id, from);
        }
        if self.shell.goals.remove(id).is_some() {
            self.shell.save_goal(id);
        }
        self.store.agents.retain(|a| a.id != id);
        self.store.called.remove(id);
        self.store.leads.remove(id);
        self.store.tasks.remove(id);
        self.owed.remove(id);
        self.seen.remove(id);
        if self.shell.team.forget(id) {
            self.shell.team.save();
        }
        if self.shell.config.forget(&[id]) {
            self.shell.config.save();
        }
    }

    pub(crate) fn relink(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        if let Some(s) = self.starts.get_mut(to) {
            s.from.get_or_insert_with(|| from.into());
        }
        self.hear(from);
        self.shell.joint.follow(from, to);
        self.store.house(from, to);
        if let Some(caller) = self.store.called.get(from).cloned() {
            self.store.called.insert(to.into(), caller);
        }
        if let Some(mode) = self.shell.moded.get(from).filter(|_| !self.shell.moded.contains_key(to)).cloned() {
            self.shell.keep_mode(to, &mode);
        }
        self.store.called.values_mut().filter(|c| *c == from).for_each(|c| *c = to.into());
        if let Some(lead) = self.store.leads.get(from).cloned() {
            self.store.leads.insert(to.into(), lead);
        }
        self.store.leads.values_mut().filter(|c| *c == from).for_each(|c| *c = to.into());
        self.reports.iter_mut().filter(|r| r.caller == from).for_each(|r| r.caller = to.into());
        if self.owed.remove(from) {
            self.owed.insert(to.into());
        }
        self.shell.relink_undo(from, to);
        if self.shell.team.relink(from, to) {
            self.shell.team.save();
        }
        if self.shell.config.relink(from, to) {
            self.shell.config.save();
        }
    }

    pub(crate) fn launch(&mut self, prompt: &str) {
        let skip = std::mem::take(&mut self.shell.unrouted);
        let rule = workflows::routed(&self.shell.config, workflows::Act::NewChat, prompt).filter(|_| !skip).cloned();
        let mut c = self.shell.config.clone();
        if c.auto_ultracode && c.mode_on().is_none() && rule.is_none() && modes::large(prompt) {
            c.set_mode(modes::ULTRACODE);
            (self.shell.notice_ok, self.shell.notice) = (true, Some(ui::bar::AUTO_ULTRA.into()));
        }
        c.role = std::mem::take(&mut self.shell.next_role);
        let role = c.role.clone();
        let Some(id) = self.launch_ruled(c, prompt, rule) else {
            self.shell.next_role = role;
            if goal::asked(prompt).is_some() {
                self.shell.open_prompt(&mut self.ui, prompt);
            }
            return self.shell.unsown();
        };
        if self.learns() {
            lessons::asked(&self.shell.lessons, &id, prompt, true);
        }
        self.scene.sync(&self.store);
        match self.shell.config.open_on_send {
            true => self.shell.open_aimed_with(&mut self.ui, id, ""),
            false => self.shell.unsown(),
        }
    }

    pub(crate) fn quoting<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let was = std::mem::replace(&mut self.quoted, true);
        let done = run(self);
        self.quoted = was;
        done
    }

    pub(crate) fn task(&mut self, folder: PathBuf, prompt: &str, act: workflows::Act) {
        let rule = workflows::routed(&self.shell.config, act, prompt).cloned();
        let here = remote::split(&folder).is_some() || folder.is_dir();
        let role = std::mem::take(&mut self.shell.next_role);
        let c = Config { folder: here.then_some(folder), role, ..self.shell.config.clone() };
        if let Some(id) = self.quoting(|s| s.launch_ruled(c, prompt, rule)) {
            self.scene.sync(&self.store);
            self.shell.open_aimed_with(&mut self.ui, id, "");
        }
    }

    pub(crate) fn launch_ruled(&mut self, c: Config, prompt: &str, rule: Option<workflows::Rule>) -> Option<String> {
        let id = self.launch_as(workflows::apply(c, rule.as_ref()), prompt, true)?;
        if let Some(r) = &rule {
            self.store.apply(&id, AgentEvent::Text(Message { user: false, text: workflows::note(r), ..Default::default() }));
        }
        Some(id)
    }

    pub(crate) fn work(&mut self, id: &str, text: &str, act: workflows::Act) {
        if act == workflows::Act::FixCi {
            self.noticed(id, "ci", &format!("The pull request's checks failed. {text}"));
        }
        let Some(a) = self.store.get(id).cloned() else { return };
        let Some(r) = workflows::routed(&self.shell.config, act, text).filter(|r| r.model != a.model.trim_end_matches("[1m]") && !self.shell.config.paused(id)).cloned() else { return self.quoting(|s| s.send(id, text)) };
        let c = &self.shell.config;
        let config = Config { folder: Some(config::carried_to(&a.folder, &a.home)), worktree: false, effort: a.effort.clone().unwrap_or_else(|| c.effort.clone()), mode: if a.mode.is_empty() { c.mode.clone() } else { a.mode.clone() }, ..c.clone() };
        let prompt = workflows::prompt_for(&r.model, text);
        let new = match self.demo {
            true => Some(self.pretend(workflows::apply(config, Some(&r)), &prompt)),
            false => self.quoting(|s| s.launch_ruled(config, &prompt, Some(r.clone()))),
        };
        let Some(new) = new else { return };
        let title = format!("{}: {}", workflows::act_name(act), a.title);
        self.store.apply(&new, AgentEvent::Title(title.chars().take(60).collect()));
        let said = format!("**{}** runs in a new chat on {} (workflow rule **{}**): {title}", workflows::act_name(act), ui::bar::model_label(&r.model), r.name);
        self.store.apply(id, AgentEvent::Text(Message { user: false, text: said, ..Default::default() }));
        self.scene.sync(&self.store);
    }

    pub(crate) fn launch_as(&mut self, mut c: Config, prompt: &str, tools: bool) -> Option<String> {
        let pursued = goal::asked(prompt);
        if pursued.is_some() && make::is(&c.model) {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(NO_GOAL.into()));
            return None;
        }
        if pursued.as_deref().and_then(goal::of).is_some_and(goal::long) {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(goal::LONG.into()));
            return None;
        }
        let prompt = pursued.as_deref().unwrap_or(prompt);
        self.settle_logins();
        for (p, name) in c.settle_logins(accounts::exists).into_iter().filter(|l| !accounts::gone(&l.1)) {
            (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("The login {} could not be read, so this chat uses {}", privacy::account(&name), accounts::main_name(&p))));
        }
        let folder = match c.folder.clone().map_or_else(config::scratch_dir, Ok) {
            Ok(folder) => folder,
            Err(e) => {
                self.shell.notice = Some(format!("Could not start claude: {e}"));
                return None;
            }
        };
        if self.overspent(&folder) {
            return None;
        }
        let own = c.worktree && !self.demo && !make::is(&c.model) && agents::acp::provider(&c.model).is_some();
        let folder = own.then(|| joint::tree::plan(&folder, &agents::named(prompt))).flatten().unwrap_or(folder);
        let home = config::home_of(&folder);
        let dirs = c.dirs_for(&home);
        let c = Config { add_dirs: dirs, ..c };
        let (mut args, sent) = (c.launch_args(Some(&folder)), if make::is(&c.model) { prompt.into() } else { c.with_pins(&home, prompt) });
        let token = if tools { self.call_args(&folder, None, &mut args, c.ultracode.then_some(c.model.as_str())) } else { None };
        let effort = c.modes().effort(&c.model, &c.effort);
        let launch = Launch { folder, model: Some(c.model_for(&c.model)), effort: Some(effort.clone()), mode: Some(c.mode.clone()), resume: None, fork: false, args, env: c.agent_env(), modes: c.modes(), standards: c.rules(), login: c.login_key(&c.model) };
        let note = self.shell.role_note((&c.role, ""), &sent).filter(|_| !sent.is_empty() && !make::is(&c.model));
        let lessons = self.lessons_for("", (&home, &c.model), &sent);
        let (id, uuid) = self.start(&launch, &format!("{sent}{}{}", note.as_deref().unwrap_or_default(), lessons.as_ref().map_or("", |l| &l.0)), token.as_ref())?;
        if self.shell.config.bring_back(&home) {
            self.shell.config.save();
        }
        self.shell.keep_role(&id, &c.role, if note.is_some() { &c.role } else { "" });
        self.took_calls(&id, None, token);
        self.store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder: launch.folder.clone(), model: c.model, mode: c.mode });
        self.lessons_told(&id, lessons);
        self.watch_over(&id, &launch);
        self.store.apply(&id, AgentEvent::Effort(effort));
        self.store.apply(&id, AgentEvent::Chrome(c.chrome));
        self.store.apply(&id, AgentEvent::Title(agents::named(goal::of(prompt).unwrap_or(prompt))));
        if let Some(g) = pursued.as_deref().and_then(goal::Goal::begun) {
            self.shell.goals.insert(id.clone(), g);
            self.shell.save_goal(&id);
        }
        self.remote_by_default("", &id);
        if !sent.is_empty() {
            self.said(&id, &sent, uuid);
            self.starting(&id);
        }
        Some(id)
    }

    pub(crate) fn call_args(&mut self, folder: &std::path::Path, from: Option<&str>, args: &mut Vec<String>, ultra: Option<&str>) -> Option<Token> {
        let join = self.joining.take().unwrap_or_default();
        if remote::split(folder).is_some() {
            return None;
        }
        let called = join.called;
        let role = join.role.or_else(|| from.and_then(|f| self.role(f)));
        let calls = (self.shell.config.calls || role.is_some() || ultra.is_some_and(|m| !modes::claude(m))) && !self.demo && !from.is_some_and(|f| self.store.called.contains_key(f)) && !called;
        if self.calls.is_none() {
            let proxy = Mutex::new(self.proxy.clone());
            match calls::Server::start(move || _ = proxy.lock().map(|p| p.send_event(UserEvent::Lines))) {
                Ok(s) => self.calls = Some(s),
                Err(e) => {
                    self.shell.notice = Some(format!("This chat gets no Nova tools: {e}"));
                    return None;
                }
            }
        }
        let own = join.task.or_else(|| from.and_then(|f| self.project_memory(f)));
        let on = self.shell.config.shared_memory || own.is_some() || ultra.is_some();
        let known = own.or_else(|| from.and_then(|f| self.store.task(f).cloned().or_else(|| context::find(folder, f))));
        let home = self.shell.config.project_at(folder).map(|i| self.shell.config.projects[i].folder.clone()).filter(|f| remote::split(f).is_none());
        let task = context::pick(on, known, home.as_deref().unwrap_or(folder), from);
        let s = self.calls.as_mut()?;
        s.thread = called || from.is_some_and(|f| self.store.called.contains_key(f));
        let token = s.token();
        let timed = self.shell.config.estimates;
        let on = |video| !make::usable(&self.shell.config.providers, video).is_empty();
        s.makes = [(make::IMAGE, on(false)), (make::VIDEO, on(true))].iter().filter(|m| m.1).map(|m| m.0).collect::<Vec<_>>().join(" ");
        s.notes = !self.demo && self.shell.config.notes_for(from.unwrap_or_default(), folder).is_some();
        args.extend(s.args(&token, calls, self.shell.config.computer && cfg!(windows) && !self.demo, timed, task.as_deref().map(|t| (t, called)), role.as_deref()));
        if timed {
            calls::tell_time(args);
        }
        if task.is_some() {
            context::hooks(args);
        }
        Some((token, calls, task.map(|t| (t, called))))
    }

    pub(crate) fn rejoin(&mut self, id: &str, called: bool) -> bool {
        let task = self.project_memory(id).or_else(|| self.store.task(id).cloned().filter(|_| self.shell.config.shared_memory || self.ultra(id)));
        let tools = called || task.is_some() || self.shell.config.estimates;
        self.joining = Some(Join { task, called, role: self.role(id).filter(|_| !called) });
        tools
    }

    pub(crate) fn role(&self, id: &str) -> Option<String> {
        self.shell.config.project_of(id).filter(|p| p.coordinator == id).map(|p| p.name.clone())
    }

    pub(crate) fn project_memory(&self, id: &str) -> Option<PathBuf> {
        self.shell.config.project_of(id).filter(|p| remote::split(&p.folder).is_none()).map(|p| context::project(&p.folder))
    }

    pub(crate) fn took_calls(&mut self, id: &str, from: Option<&str>, token: Option<Token>) {
        if let Some(task) = token.and_then(|t| t.2) {
            self.store.tasks.insert(id.into(), task);
        }
        if let Some(from) = from {
            self.relink(from, id);
        }
    }

    pub(crate) fn pretend(&mut self, c: Config, prompt: &str) -> String {
        let id = (self.store.called.len() + 1..).map(|n| format!("demo-call-{n}")).find(|id| self.store.get(id).is_none()).unwrap_or_default();
        self.shell.keep_role(&id, &c.role, &c.role);
        self.store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder: c.folder.unwrap_or_default(), model: c.model, mode: c.mode });
        self.said(&id, prompt, None);
        let text = "The demo starts nothing, so this chat is pretend.".to_string();
        self.store.apply(&id, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
        self.store.apply(&id, AgentEvent::Status(Status::Waiting));
        id
    }

    pub(crate) fn folders(&self) -> Vec<PathBuf> {
        let c = &self.shell.config;
        c.folder.iter().chain(&c.recent).chain(c.projects.iter().flat_map(|p| std::iter::once(&p.folder).chain(&p.folders))).cloned().collect()
    }

    pub(crate) fn probe(&mut self, folder: PathBuf) {
        self.shell.commands.insert(folder.clone(), Vec::new());
        let dir = if folder.as_os_str().is_empty() { std::env::temp_dir() } else { folder.clone() };
        let (tx, proxy) = (self.lines.0.clone(), self.proxy.clone());
        let id = agents::driver::probe(dir, move |id, line| {
            let _ = tx.send((id.to_string(), line));
            let _ = proxy.send_event(UserEvent::Lines);
        });
        for watcher in &mut self.watchers {
            watcher.skip.push(id.clone());
        }
        self.probes.insert(id, folder);
    }
}
