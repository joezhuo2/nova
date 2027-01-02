use crate::*;

fn recycle_session(roots: &[PathBuf], id: &str) -> Result<(), &'static str> {
    match roots.iter().find_map(|r| agents::export::find_in(r, id)) {
        None => Err("That session has no transcript to delete"),
        Some(path) if !platform::recycle(&path) => Err("Could not move the transcript to the Recycle Bin"),
        Some(path) => {
            let extras = path.with_extension("");
            if extras.is_dir() {
                platform::recycle(&extras);
            }
            Ok(())
        }
    }
}

impl State {
    fn back_up(&mut self) {
        config::finish_saves();
        self.shell.config.save();
        config::finish_saves();
        let day = {
            let (y, m, d) = usage::civil(util::now() as i64 / 86_400);
            format!("{y}-{m:02}-{d:02}")
        };
        let name = format!("nova-settings-{day}.toml");
        let Some(to) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).set_file_name(&name).add_filter("Nova settings", &["toml"]).save_file()) else { return };
        (self.ui.input.down, self.dragging) = (false, false);
        (self.shell.notice_ok, self.shell.notice) = match backup::save(&to) {
            Ok(()) => (true, Some(format!("Settings saved to {}", privacy::place(&to)))),
            Err(e) => (false, Some(format!("Could not save the backup: {e}"))),
        };
    }

    fn restore_backup(&mut self) {
        let Some(from) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).add_filter("Nova settings", &["toml"]).pick_file()) else { return };
        (self.ui.input.down, self.dragging) = (false, false);
        self.shell.config.save();
        config::finish_saves();
        (self.shell.notice_ok, self.shell.notice) = match backup::restore(&from) {
            Ok(()) => (true, Some("Settings restored. Quit Nova and open it again to use them; settings you change before that are not kept".into())),
            Err(e) => (false, Some(format!("Nothing was restored: {e}"))),
        };
    }

    pub(crate) fn change(&mut self, id: &str, what: Pick, value: &str) {
        let of = |m: &str| agents::acp::provider(m).map(|p| p.0.id.to_string()).or(local::split(m).map(|l| l.0.to_string()));
        if what == Pick::Model && self.store.get(id).is_some_and(|a| of(&a.model) != of(value)) {
            return (self.shell.notice_ok, self.shell.notice) = (false, Some("A chat keeps its provider: start a new chat to use that model".into()));
        }
        let before = self.store.get(id).map(|a| a.model.clone()).unwrap_or_default();
        let Some(driver) = self.drivers.iter_mut().find(|d| d.id == id) else { return };
        if what == Pick::Model && local::is(value) {
            if value != before {
                local::chose(id, value);
                self.store.apply(id, AgentEvent::Model(value.into()));
                self.store.agents.iter_mut().filter(|a| a.id == id).for_each(|a| a.context_window = 0);
                if !self.restarts.iter().any(|r| r == id) {
                    self.restarts.push(id.into());
                }
                self.restart_idle();
                self.scene.sync(&self.store);
            }
            return;
        }
        let (sent, event) = match what {
            Pick::Model => {
                let sent = driver.set_model(value);
                // ACP chats never answer it; the CLI answers, with an error when the plan cannot use that model
                if let Some(request) = sent.as_ref().ok().filter(|_| of(value).is_none()) {
                    self.asked.insert((id.into(), request.clone()), (id.into(), "set_model".into(), before));
                }
                (sent.map(drop), AgentEvent::Model(value.into()))
            }
            Pick::Effort => (driver.set_effort(value), AgentEvent::Effort(value.into())),
            Pick::Mode => (driver.set_mode(value), AgentEvent::Mode(value.into())),
            Pick::Folder => return,
        };
        match sent {
            Ok(()) => {
                self.store.apply(id, event);
                self.scene.sync(&self.store);
            }
            Err(e) => self.shell.notice = Some(format!("Could not change the agent: {e}")),
        }
    }

    pub(crate) fn act(&mut self, action: Option<Action>) {
        let _step = stall::step("an action");
        let action = match action {
            Some(a) => match self.asleep(&a) {
                Some(distro) => return self.wake_for(distro, a),
                None => self.when_read(a),
            },
            None => None,
        };
        match action {
            Some(Action::Launch(prompt)) => self.launch(&prompt),
            Some(Action::Ping(from, picks, text)) => self.ping(from.as_deref(), picks, &text),
            Some(Action::Second(id)) => self.second(&id),
            Some(Action::Backup) => self.back_up(),
            Some(Action::Restore) => self.restore_backup(),
            Some(Action::Task(folder, prompt, act)) => self.task(folder, &prompt, act),
            Some(Action::Send(id, text)) => {
                let run = schedule::behind(&self.shell.config.schedules, &id, &text).cloned();
                if schedule::sent(&mut self.shell.config.schedules, &id, &text) {
                    self.shell.config.save();
                }
                if let Some(g) = self.shell.goals.get_mut(&id).filter(|_| run.is_none() && goal::command(&text).is_none()) {
                    g.answered();
                }
                if run.is_none() && self.learns() {
                    let first = self.store.get(&id).is_none_or(|a| !a.messages.iter().any(|m| !m.user));
                    lessons::asked(&self.shell.lessons, &id, &text, first);
                }
                self.send(&id, &text);
                if let Some(run) = run {
                    self.ran_by(&id, run);
                }
            }
            Some(Action::Work(id, text, act)) => self.work(&id, &text, act),
            Some(Action::Answer(id, allow, input)) => self.answer(&id, allow, input),
            Some(Action::Change(id, what, value)) => self.change(&id, what, &value),
            Some(Action::Tray(e)) => _ = self.tray_event(e),
            Some(Action::Leave(update)) => {
                self.leave_ok = true;
                platform::send(if update { TrayEvent::Update } else { TrayEvent::Quit });
            }
            Some(Action::Respond(id, response)) => self.respond(&id, response),
            Some(Action::Stop(id)) => {
                if let Some(a) = self.store.get(&id).filter(|a| a.busy()) {
                    let last = a.steps.back().map_or("its reply".into(), |s| format!("{} {}", s.tool, s.arg));
                    self.noticed(&id, "stopped", &format!("The user stopped the agent during: {last}"));
                }
                self.stop(&id);
            }
            Some(Action::Rewind(id, at, restore, resend)) => {
                let old = self.store.get(&id).and_then(|a| a.messages.iter().chain(&a.past).find(|m| m.id.as_deref() == Some(at.as_str()))).map(|m| m.text.chars().take(300).collect::<String>());
                if let Some((old, new)) = old.zip(resend.as_ref()) {
                    self.noticed(&id, "rewind", &format!("The user went back to before this message{}: {old}\nand sent this instead: {new}", if restore { " and restored the files" } else { "" }));
                    self.learn(&id);
                }
                self.rewind(&id, &at, restore, resend, None);
            }
            Some(Action::Undone(id, turns, paths, back)) => {
                if !back && !paths.is_empty() {
                    let names: Vec<_> = paths.iter().take(8).map(|p| p.to_string_lossy()).collect();
                    self.noticed(&id, "undone", &format!("The user undid the agent's changes to {}", names.join(", ")));
                }
                self.store.undo_turn(&id, &turns, &paths, back);
            }
            Some(Action::Export(id, title)) => {
                let (tx, home, roots, proxy) = (self.exported.0.clone(), std::env::home_dir().unwrap_or_default(), self.shell.roots.clone(), self.proxy.clone());
                std::thread::spawn(move || {
                    _ = tx.send(agents::export::save(&home, &roots, &id, &title));
                    _ = proxy.send_event(UserEvent::Lines);
                });
            }
            Some(Action::Clip(id, title)) => {
                let (tx, home, roots, proxy) = (self.lines.0.clone(), std::env::home_dir().unwrap_or_default(), self.shell.roots.clone(), self.proxy.clone());
                if self.filming {
                    (self.shell.notice_ok, self.shell.notice) = (false, Some("A replay is being made already: wait until it is saved".into()));
                    return;
                }
                self.filming = true;
                (self.shell.notice_ok, self.shell.notice) = (true, Some("Making the replay: it is saved to Downloads in a minute or less".into()));
                std::thread::spawn(move || {
                    let said = match std::panic::catch_unwind(|| clip::save(&home, &roots, &id, &title)).unwrap_or_else(|_| Err("the graphics driver did not draw it".into())) {
                        Ok(path) => serde_json::json!({"type": "nova_clip", "saved": path}),
                        Err(e) => serde_json::json!({"type": "nova_clip", "error": e}),
                    };
                    _ = tx.send((String::new(), Some(said)));
                    _ = proxy.send_event(UserEvent::Lines);
                });
            }
            Some(Action::Remote(id)) => self.remote(&id),
            Some(Action::Chrome(id)) => self.browser(&id),
            Some(Action::Teleport(id)) => self.teleport(&id),
            Some(Action::Handoff(id, to)) => self.handoff(&id, to),
            Some(Action::Provider(id)) => self.provider(id),
            Some(Action::SignIn(id, login)) => self.sign_in(id, login),
            Some(Action::UseLogin(id, name)) => self.use_login(id, name),
            Some(Action::Slash(agent, name, args)) => self.slash(agent, &name, &args),
            Some(Action::ContextUse(id)) => self.ask_context(id),
            Some(Action::TaskOutput(agent, task)) => self.ask_task(agent, "task_output", task),
            Some(Action::StopTask(agent, task)) => self.ask_task(agent, "stop_task", task),
            Some(Action::RemoveWorktree(id, root, folder)) => {
                if self.drivers.iter().any(|d| d.id == root_of(&self.store, &id)) {
                    (self.shell.notice_ok, self.shell.notice) = (false, Some("Could not remove the worktree: stop the agent first".into()));
                } else if !self.removing.contains(&folder) {
                    self.removing.push(folder.clone());
                    (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("Removing the worktree {}…", privacy::place(&folder))));
                    let (tx, proxy) = (self.removed.0.clone(), self.proxy.clone());
                    std::thread::spawn(move || {
                        let done = agents::git::remove_worktree(&root, &folder);
                        _ = tx.send((folder, done));
                        _ = proxy.send_event(UserEvent::Lines);
                    });
                }
            }
            Some(Action::Rename(id, name)) => self.rename(&id, &name),
            Some(Action::Import(old)) => {
                agents::import::load(&mut self.store, &old);
                self.open_chat(old.id, Instant::now(), None);
            }
            Some(Action::ImportSome(olds)) => {
                for old in olds {
                    match old.provider {
                        "claude" => self.watchers.iter_mut().for_each(|w| w.want_at(&mut self.store, &old.id, &old.path)),
                        _ => {
                            agents::import::load(&mut self.store, &old);
                            self.store.touch(&old.id);
                        }
                    }
                }
            }
            Some(Action::Delete(ids)) => self.delete(ids),
            Some(Action::Hidden) => self.hide_archived(),
            Some(Action::ChooseFolder) => self.choose_folder(),
            Some(Action::AddDir) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    let c = &mut self.shell.config;
                    if !c.add_dirs.contains(&dir) {
                        c.add_dirs.push(dir);
                        c.save();
                    }
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::AddRemoteFolder) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    let c = &mut self.shell.config;
                    if !c.remote_folders.contains(&dir) {
                        c.remote_folders.push(dir);
                        c.save();
                    }
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::AddProject) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    self.shell.add_project(dir);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::ProjectFolder(folder)) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    self.shell.add_project_folder(&folder, dir);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::NotesFolder(project)) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    self.shell.choose_notes(project.as_deref(), dir);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::NotesNever) => {
                let from = self.shell.config.notes_places().into_iter().next().map(|p| p.root).unwrap_or_default();
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).set_directory(from).pick_folder()) {
                    self.shell.never_notes(dir);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::Coordinate(folder)) => self.coordinate(&folder),
            Some(Action::Lead(folder, prompt)) => self.lead(&folder, &prompt),
            Some(Action::Promote(id)) => self.promote(&id),
            Some(Action::Pause(folder)) => self.pause(&folder),
            Some(Action::Resolve(id, on)) => {
                self.resolve(&id, on);
                self.deliver();
            }
            Some(Action::ProjectParent) => {
                if let Some(dir) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
                    (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("New projects are made in {}", privacy::place(&dir))));
                    self.shell.config.projects_parent = Some(dir);
                    self.shell.config.save();
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::PinFile(folder)) => {
                if let Some(file) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).set_directory(&folder).pick_file()) {
                    self.shell.pin_file(&folder, file);
                }
                (self.ui.input.down, self.dragging) = (false, false);
            }
            Some(Action::Minimize) => self.window.set_minimized(true),
            Some(Action::Maximize) => self.window.set_maximized(!self.window.is_maximized()),
            Some(Action::Close) => self.hide(),
            Some(Action::Dirs(id, dirs)) => self.set_dirs(&id, dirs),
            Some(Action::Open(id)) => self.open_chat(id, Instant::now(), None),
            Some(Action::Interrupted(resume)) => {
                self.shell.resume_offer = None;
                let chats = std::mem::take(&mut self.interrupted);
                crash::record(if resume { &chats } else { &self.running });
                if resume {
                    self.resuming = Some((chats, Instant::now(), [0; 2]));
                    self.resume_interrupted();
                }
            }
            Some(Action::Older(id, n)) => self.store.older(&id, n),
            Some(Action::Trim(id)) => self.store.trim(&id),
            Some(Action::Unmode(id)) => self.unmode(&id),
            Some(Action::Goal(id, what)) => self.goal(&id, what),
            None => {}
        }
    }

    pub(crate) fn delete(&mut self, ids: Vec<String>) {
        let jobs: Vec<(String, Result<bool, &'static str>, Option<Option<agents::chats::Chat>>)> = ids
            .into_iter()
            .map(|id| {
                let busy = self.store.get(&id).is_some_and(|a| a.busy());
                let how = if self.store.get(&id).is_some_and(|a| a.cloud.is_some()) { Ok(true) } else if busy { Err("Stop the session before deleting it") } else { Ok(false) };
                if how == Ok(false) {
                    self.drivers.retain(|d| d.id != id);
                    self.persisting.remove(&id);
                }
                let far = self.store.get(&id).filter(|a| !self.demo && a.cloud.is_none() && agents::acp::provider(&a.model).is_some()).map(|a| agents::chats::live(a).or_else(|| agents::chats::get(&a.id)));
                let far = if self.shell.unborn.contains_key(&id) { Some(None) } else { far };
                (id, how, far)
            })
            .collect();
        let going: Vec<String> = jobs.iter().filter(|j| j.1.is_ok()).map(|j| j.0.clone()).collect();
        self.drop_resumes(&going);
        self.later.retain(|l| !going.contains(&l.0));
        self.promoting.retain(|id| !going.contains(id));
        let (tx, proxy, roots) = (self.lines.0.clone(), self.proxy.clone(), self.shell.roots.clone());
        std::thread::spawn(move || {
            let done: Vec<serde_json::Value> = jobs
                .into_iter()
                .map(|(id, how, far)| {
                    let removed = match how {
                        Ok(true) => Ok(()),
                        Ok(false) if far.is_some() => far.flatten().map_or(Ok(()), |c| agents::chats::forget(&c)),
                        Ok(false) => recycle_session(&roots, &id),
                        Err(e) => Err(e),
                    };
                    serde_json::json!({"id": id, "cloud": how == Ok(true), "error": removed.err()})
                })
                .collect();
            let _ = tx.send((String::new(), Some(serde_json::json!({"type": "nova_deleted", "done": done}))));
            let _ = proxy.send_event(UserEvent::Lines);
        });
    }

    pub(crate) fn hide_archived(&mut self) {
        scene::live::set_hidden(self.shell.hidden_sessions());
        self.scene.sync(&self.store);
    }

    pub(crate) fn ask_context(&mut self, id: String) {
        let Some(a) = self.store.get(&id) else { return };
        let other = agents::acp::provider(&a.model).map(|p| p.0.name);
        let known = match self.drivers.iter_mut().find(|d| d.id == id) {
            _ if self.shell.repos.demo.is_some() => agents::slash::context_use(&agents::demo::context_use(a)),
            _ if other.is_some() => Err(format!("{} reports only the total.", other.unwrap_or_default())),
            _ if a.parent.is_some() => Err("Subagents report only the total.".into()),
            None => Err("This chat is not running, so only the total is known. Send a message to resume it.".into()),
            Some(d) => match d.ask(serde_json::json!({"subtype": "get_context_usage"})) {
                Ok(request) => {
                    self.asked.insert((id.clone(), request), (id, "context_use".into(), String::new()));
                    return;
                }
                Err(e) => Err(format!("Could not ask the agent: {e}")),
            },
        };
        self.shell.context_use.insert(id, known);
    }

    fn ask_task(&mut self, agent: String, name: &str, task: String) {
        let root = root_of(&self.store, &agent).to_string();
        let request = serde_json::json!({"subtype": if name == "stop_task" { "stop_task" } else { "get_task_output" }, "task_id": task});
        if let Some(Ok(id)) = self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.ask(request)) {
            self.asked.insert((root, id), (agent, name.into(), task));
        }
    }

    pub(crate) fn slash(&mut self, agent: Option<String>, name: &str, args: &str) {
        let a = agent.as_deref().and_then(|id| self.store.get(id));
        let folder = a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone()).unwrap_or_else(|| config::scratch_dir().unwrap_or_default());
        let notice = |s: &mut Shell, ok: bool, text: String| (s.notice_ok, s.notice) = (ok, Some(text));
        match name {
            "config" => self.shell.toggle_settings(&mut self.ui),
            "schedule" if args.is_empty() => self.shell.toggle_schedules(&mut self.ui),
            "schedule" => match schedule::parse(schedule::target(args).1).filter(|(_, prompt)| !prompt.is_empty()) {
                Some((when, prompt)) => {
                    let here = schedule::target(args).0;
                    let root = agent.as_deref().map(|id| root_of(&self.store, id).to_string()).filter(|_| here != Some(false));
                    if here == Some(true) && root.is_none() {
                        return notice(&mut self.shell, false, "Open the chat to continue first, then use /schedule here".into());
                    }
                    if let Some((id, why)) = root.as_ref().and_then(|id| Some((id, self.stuck(id)?))) {
                        self.shell.set_draft(&mut self.ui, id.clone(), &format!("/schedule {args}"));
                        return notice(&mut self.shell, false, format!("{why}. Use /schedule new to start a new chat each time"));
                    }
                    let title = root.as_ref().and_then(|id| self.store.get(id)).map(ui::bar::source_card::title).unwrap_or_default();
                    let now = util::now();
                    let (next, folder) = (when.after(now, now, platform::utc_offset()), a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone()));
                    if matches!(&when, schedule::When::On(e) if e.github()) && folder.is_none() {
                        return notice(&mut self.shell, false, "Pick a folder with a GitHub repository first, then use /schedule on".into());
                    }
                    let off = matches!(when, schedule::When::On(schedule::Event::Signal(_))) && !self.shell.config.status_channel;
                    let said = format!("Scheduled {} in {}: {}{}", when.shown(), if root.is_some() { "this chat" } else { "a new chat each time" }, ui::inspect::short(prompt, 48), if off { ". Turn on Settings > Behaviour > Let other local apps show and answer chats, so an app can send the signal" } else { "" });
                    let c = &mut self.shell.config;
                    c.schedules.push(schedule::Schedule { when, prompt: prompt.into(), folder, model: c.model.clone(), effort: c.effort.clone(), mode: c.mode.clone(), next, chat: root.clone(), title, failed: None, waiting: None, queued: false, stall: None, news: String::new() });
                    c.save();
                    notice(&mut self.shell, !off, said);
                }
                None => notice(&mut self.shell, false, "Use /schedule every 30m PROMPT, daily 09:00 PROMPT, or on ci-failed, on comment, on issue, on chat-done or on signal:NAME and a prompt, with here or new first to pick the chat".into()),
            },
            "cloud" => self.cloud(folder, args),
            "clear" => {
                self.shell.config.set_folder(Some(a.map_or(folder, |a| config::carried_to(&a.folder, &a.home))));
                self.shell.config.save();
                self.shell.open_prompt(&mut self.ui, "");
            }
            "add-dir" if a.is_some() => {
                let id = root_of(&self.store, agent.as_deref().unwrap_or_default()).to_string();
                let Some((folder, model)) = self.store.get(&id).map(|a| (a.folder.clone(), a.model.clone())) else { return };
                if agents::acp::provider(&model).is_some() {
                    return notice(&mut self.shell, false, "Only Claude chats take extra folders".into());
                }
                if remote::split(&folder).is_some() {
                    return self.find_dir(Some(id), folder, args);
                }
                let picked = match args {
                    "" => stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).set_directory(&folder).pick_folder()).ok_or_else(String::new),
                    _ => agents::dirs::resolve(args, &folder, &std::env::home_dir().unwrap_or_default()),
                };
                (self.ui.input.down, self.dragging) = (false, false);
                match picked {
                    Ok(dir) => self.add_dir(Some(&id), dir),
                    Err(e) if e.is_empty() => {}
                    Err(e) => notice(&mut self.shell, false, e),
                }
            }
            "add-dir" if remote::split(&folder).is_some() => self.find_dir(None, folder, args),
            "add-dir" if args.is_empty() => self.act(Some(Action::AddDir)),
            "add-dir" => {
                let dir = PathBuf::from(args.trim_matches('"'));
                if !dir.is_dir() {
                    return notice(&mut self.shell, false, format!("{} is not a folder", privacy::place(&dir)));
                }
                self.add_dir(None, dir);
            }
            "goal" => {
                let Some(id) = agent.map(|id| root_of(&self.store, &id).to_string()) else { return notice(&mut self.shell, false, goal::HOW.into()) };
                match args.trim() {
                    goal::CLEAR if self.shell.goals.contains_key(&id) => self.goal(&id, goal::Do::Clear),
                    goal::CLEAR => notice(&mut self.shell, false, "This chat has no goal".into()),
                    "" => notice(&mut self.shell, false, goal::HOW.into()),
                    text => self.set_goal(&id, text),
                }
            }
            "rename" => match agent {
                Some(id) => self.rename(&id, args),
                None => notice(&mut self.shell, false, "Open a chat to rename it".into()),
            },
            "memory" => self.shell.open_memory(&mut self.ui, a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone()), a.is_some(), true),
            "plugin" => self.shell.toggle_skills(&mut self.ui, a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone()), true),
            "agents" | "output-style" => {
                let folder = a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone());
                self.shell.open_claude(&mut self.ui, folder, false);
            }
            "mcp" if args.starts_with("login") => {
                let server = args["login".len()..].trim();
                if !agents::settings::mcp_name(server) {
                    return notice(&mut self.shell, false, "Name the server: /mcp login NAME".into());
                }
                self.shell.mcp_login(server, Some(folder));
            }
            "export" => match a {
                Some(a) => self.act(Some(Action::Export(a.id.clone(), a.title.clone()))),
                None => notice(&mut self.shell, false, "Open a chat to export it".into()),
            },
            "login" => {
                self.shell.open_setup(&mut self.ui);
                self.shell.setup_job(setup::Job::SignIn);
            }
            "stats" => self.shell.open_history(&mut self.ui),
            "insights" => {
                self.shell.open_history(&mut self.ui);
                self.shell.insights(Some(folder));
            }
            "doctor" => {
                let folder = a.map(|a| a.folder.clone()).or_else(|| self.shell.config.folder.clone());
                self.shell.open_doctor(&mut self.ui, folder);
            }
            "logout" => self.shell.sign_out(&mut self.ui),
            "release-notes" => self.shell.open_notes(&mut self.ui),
            "feedback" => self.shell.feedback(&mut self.ui, args),
            "bug" => self.shell.report(&mut self.ui, args),
            "issue" => {
                let folder = a.map(|a| a.folder.clone());
                self.shell.open_issue(&mut self.ui, args, folder);
            }
            "vim" => {
                _ = self.tray_event(TrayEvent::VimKeys);
                let on = self.shell.config.vim;
                notice(&mut self.shell, true, format!("Vim keys are {} in the message box", if on { "on" } else { "off" }));
            }
            _ => {
                let Some(request) = agents::slash::request(name, args) else {
                    return if name == "btw" {
                        notice(&mut self.shell, false, "Type the question after /btw".into())
                    };
                };
                let Some(id) = agent.filter(|id| self.store.get(id).is_some()) else {
                    return notice(&mut self.shell, false, format!("Open a chat with a running agent to use /{name}"));
                };
                let root = root_of(&self.store, &id).to_string();
                if let Some(text) = self.store.get(&id).filter(|_| name == "cost").and_then(|a| local::split(&a.model)).map(|(s, m)| format!("**Cost**\n\nNothing on your Claude account: {m} runs on {s}.")) {
                    return self.store.apply(&id, AgentEvent::Text(Message { user: false, text, ..Default::default() }));
                }
                match self.drivers.iter_mut().find(|d| d.id == root).map(|d| d.ask(request)) {
                    Some(Ok(request_id)) => {
                        self.asked.insert((root, request_id), (id, name.into(), args.into()));
                    }
                    Some(Err(e)) => notice(&mut self.shell, false, format!("Could not ask the agent: {e}")),
                    None => notice(&mut self.shell, false, format!("/{name} needs a running Nova agent; send a message to resume this one first")),
                }
            }
        }
    }

    pub(crate) fn rename(&mut self, id: &str, name: &str) {
        let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
        if !name.is_empty() && self.store.get(id).is_some_and(|a| agents::acp::provider(&a.model).is_some()) {
            self.renamed(id, name, Ok(()));
            if let Some(c) = self.store.get(id).filter(|a| !self.demo && a.parent.is_none()).and_then(agents::chats::live) {
                agents::chats::keep(c);
            }
            return;
        }
        let live = self.drivers.iter_mut().find(|d| d.id == id && !name.is_empty()).map(|d| d.ask(serde_json::json!({"subtype": "rename_session", "title": name})).map(|_| ()));
        let done = match live {
            _ if name.is_empty() => Err("Type the new name after /rename".to_string()),
            Some(asked) => asked.map_err(|e| format!("Could not rename: {e}")),
            None => {
                let (tx, roots, id, name, proxy) = (self.renamed.0.clone(), self.shell.roots.clone(), id.to_string(), name, self.proxy.clone());
                std::thread::spawn(move || {
                    let done = roots.iter().find_map(|r| agents::export::find_in(r, &id)).ok_or("That session has no transcript to rename".to_string()).and_then(|path| agents::export::retitle(&path, &id, &name).map_err(|e| format!("Could not rename: {e}")));
                    _ = tx.send((id, name, done));
                    _ = proxy.send_event(UserEvent::Lines);
                });
                return;
            }
        };
        self.renamed(id, name, done);
    }

    pub(crate) fn renamed(&mut self, id: &str, name: String, done: Result<(), String>) {
        if done.is_ok() {
            self.store.apply(id, AgentEvent::Title(name.clone()));
            self.store.apply(id, AgentEvent::Named);
            if let Some(t) = self.shell.config.thread(id) {
                t.title = name.clone();
                self.shell.config.save();
            }
        }
        (self.shell.notice_ok, self.shell.notice) = (done.is_ok(), Some(done.map_or_else(|e| e, |()| format!("Renamed to {name}"))));
    }

    fn choose_folder(&mut self) {
        if let Some(folder) = stall::aside(|| rfd::FileDialog::new().set_parent(&*self.window).pick_folder()) {
            self.shell.config.set_folder(Some(folder));
            self.shell.config.save();
        }
        (self.ui.input.down, self.dragging) = (false, false);
    }
}
