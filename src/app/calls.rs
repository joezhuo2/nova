use crate::*;

const CALLS_A_FRAME: Duration = Duration::from_millis(4);
const ASKS_AFTER: Duration = Duration::from_secs(60);

impl State {
    pub(crate) fn take_calls(&mut self) {
        let _step = stall::step("tool calls");
        if !self.hidden && self.last_frame <= self.called_at && self.called_at.elapsed() < CALLS_WAIT {
            return;
        }
        self.called_at = Instant::now();
        let mut unread = Vec::new();
        while let Some(c) = self.calling.pop_front() {
            let to = c.args["chat"].as_str().filter(|_| matches!(c.tool.as_str(), "start_chat" | "send_message")).unwrap_or_default().to_string();
            if !to.is_empty() && !self.drivers.iter().any(|d| d.id == to) && !self.ready(&to) {
                unread.push(c);
                continue;
            }
            self.call(c);
            if !self.hidden && self.called_at.elapsed() >= CALLS_A_FRAME {
                break;
            }
        }
        self.calling.extend(unread);
    }

    pub(crate) fn report(&mut self, fired: &[(String, Alert)]) -> HashSet<String> {
        let mut told = HashSet::new();
        for (id, kind) in fired {
            let (chat, asks) = (root_of(&self.store, id).to_string(), *kind == Alert::Permission);
            let Some(caller) = self.store.called.get(&chat).cloned() else { continue };
            let project = self.shell.config.project_of(&chat);
            let resolved = project.is_some_and(|p| p.threads.iter().any(|t| t.id == chat && t.resolved));
            if project.is_none() && !self.owed.contains(&chat) {
                continue;
            }
            if !asks {
                self.owed.remove(&chat);
                if self.drivers.iter().any(|d| d.id == caller) {
                    told.insert(id.clone());
                }
                self.shell.team.held.remove(&chat);
                if self.thread_ended(&chat) {
                    self.heard.remove(&chat);
                    continue;
                }
            }
            if !self.heard.remove(&chat) && !resolved {
                self.tell(caller, chat, asks);
            }
        }
        told
    }

    pub(crate) fn tell(&mut self, caller: String, chat: String, asks: bool) {
        let stopped = !asks && self.shell.config.project_of(&chat).is_some_and(|p| p.paused);
        self.reports.retain(|r| r.chat != chat);
        self.reports.push(calls::Report { caller, chat, asks, stopped, at: Instant::now() });
    }

    pub(crate) fn deliver(&mut self) {
        let _step = stall::step("reports");
        let mut due: Vec<(String, Vec<(String, String)>, Vec<String>)> = Vec::new();
        for r in std::mem::take(&mut self.reports) {
            let Some(a) = self.store.get(&r.chat).filter(|_| self.store.get(&r.caller).is_some()) else { continue };
            let asks = self.store.agents.iter().any(|x| x.status == Status::NeedsPermission && root_of(&self.store, &x.id) == r.chat);
            if if r.asks { !asks } else { a.busy() } {
                if !r.asks {
                    self.owed.insert(r.chat);
                }
                continue;
            }
            if !self.free(&r.caller) || (r.asks && r.at.elapsed() < ASKS_AFTER) {
                self.reports.push(r);
                continue;
            }
            let project = self.shell.config.project_of(&r.chat);
            let title = project.and_then(|p| p.threads.iter().find(|t| t.id == r.chat)).map_or(&a.title, |t| &t.title);
            let said = team::report(a, title, &r, &self.shell.team);
            let ask = self.shell.config.thread_eco && !r.asks && !r.stopped && project.is_some_and(|p| p.coordinator == r.caller && calls::unchecked(a, title, &p.threads)) && self.nudged.insert(r.chat.clone());
            let i = due.iter().position(|d| d.0 == r.caller).unwrap_or_else(|| {
                due.push((r.caller, Vec::new(), Vec::new()));
                due.len() - 1
            });
            due[i].1.push(said);
            if !r.asks {
                self.shell.team.forms.remove(&r.chat);
            }
            due[i].2.extend(ask.then_some(r.chat));
        }
        let led = self.shell.config.projects.iter().filter(|p| !p.coordinator.is_empty() && !self.shell.team.news(&p.folder).is_empty()).map(|p| p.coordinator.clone());
        for caller in led.chain(self.shell.team.waiting()).collect::<Vec<_>>() {
            if self.free(&caller) && !due.iter().any(|d| d.0 == caller) {
                due.push((caller, Vec::new(), Vec::new()));
            }
        }
        for (caller, mut list, unchecked) in due {
            list.splice(0..0, self.shell.team.notes(&caller));
            let folder = self.shell.config.project_of(&caller).filter(|p| p.coordinator == caller).map(|p| p.folder.clone());
            let ready = folder.as_ref().map_or(String::new(), |f| self.shell.team.news(f));
            if self.send_own(&caller, &calls::reports(&list, &unchecked, &ready), true).is_some() {
                self.shell.team.told(&caller);
                _ = folder.map(|f| self.shell.team.fresh(&f));
                self.shell.team.save();
            }
        }
        self.joint_notes();
    }

    pub(crate) fn free(&self, id: &str) -> bool {
        let now = util::now();
        let idle = self.store.get(id).is_some_and(|a| !a.busy() && a.pending_permission.is_none() && a.limited_until.is_none_or(|u| u <= now));
        idle && self.drivers.iter().any(|d| d.id == id) && !self.shell.config.paused(id) && !self.restarts.iter().any(|r| r == id) && self.shell.handoff.as_deref() != Some(id)
    }

    pub(crate) fn hear(&mut self, chat: &str) {
        self.reports.retain(|r| r.chat != chat);
        if self.store.get(chat).is_some_and(|a| self.seen.get(chat).is_some_and(|s| matches!(s, Status::Working | Status::NeedsPermission) && *s != a.status)) {
            self.heard.insert(chat.into());
        }
    }

    pub(crate) fn denied(&self, c: &calls::Call) -> Option<String> {
        let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
        let asked = serde_json::json!({"tool_name": format!("mcp__{}__{}", calls::NAME, c.tool), "input": c.args, "nova_app": computer::app(&c.tool, &c.args)});
        let read = self.shell.previews.reads(&c.caller, &c.tool, &c.args).or_else(|| simulator::reads(&c.tool, &c.args).map(String::from)).map(|path| serde_json::json!({"tool_name": "Read", "input": {"file_path": path}}));
        [Some(asked), read].into_iter().flatten().find_map(|asked| match rules::screen(&self.shell.rules, &asked, &folder) {
            rules::Screen::Deny(rule, _) => Some(format!("Denied by the Nova rule {rule}.")),
            _ => None,
        })
    }

    pub(crate) fn steer(&mut self, c: calls::Call) {
        let off = (!self.shell.config.computer).then(|| "Computer use is switched off in Nova: the user turns it on in Settings, under Behaviour".to_string());
        if let Some(why) = off.or_else(|| self.denied(&c)) {
            _ = c.reply.send(Err(why));
            return;
        }
        self.steered.insert(c.caller.clone(), Instant::now());
        std::thread::spawn(move || _ = c.reply.send(computer::run(&c.tool, &c.args)));
    }

    fn notes_of(&self, id: &str) -> Option<vault::Place> {
        self.shell.config.notes_for(id, &self.store.get(id)?.home).filter(|_| !self.demo)
    }

    pub(crate) fn notes(&mut self, c: calls::Call) {
        let Some(place) = self.notes_of(&c.caller) else {
            _ = c.reply.send(Err("The user has not chosen a notes folder".into()));
            return;
        };
        let title = self.store.get(&c.caller).map(|a| a.title.clone()).unwrap_or_default();
        let who = vault::Asker { id: c.caller, title, mask: privacy::mask(), auto: self.shell.config.notes_auto };
        let (hub, proxy) = (self.shell.vault.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            _ = c.reply.send(vault::call(&hub, &place, &who, &c.tool, &c.args));
            _ = proxy.send_event(UserEvent::Lines);
        });
    }

    pub(crate) fn make(&mut self, c: calls::Call) {
        let video = c.tool == make::VIDEO;
        let picked = make::pick(c.args["model"].as_str(), &make::usable(&self.shell.config.providers, video), if video { "a video" } else { "a picture" });
        let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
        std::thread::spawn(move || {
            let prompt = c.args["prompt"].as_str().map(str::trim).filter(|p| !p.is_empty()).ok_or_else(|| "The prompt is empty".to_string());
            let from = c.args["from"].as_str().filter(|f| !f.is_empty()).map(|f| folder.join(f));
            let into = make::folder(&c.caller);
            let made = prompt.and_then(|prompt| make::run(&picked?, &make::Ask { prompt, from: from.as_deref(), must: from.is_some(), into: &into }, &make::Stop::default()));
            _ = c.reply.send(made.map(|files| make::told(&files)));
        });
    }

    pub(crate) fn call(&mut self, c: calls::Call) {
        let chat = c.args["chat"].as_str().unwrap_or_default().to_string();
        let mine = self.store.called.get(&chat).is_some_and(|by| *by == c.caller);
        let sends = matches!(c.tool.as_str(), "start_chat" | "send_message");
        if mine && (sends || c.tool == "read_reply") && self.store.get(&chat).is_none() {
            self.watchers.iter_mut().for_each(|w| w.want(&mut self.store, &chat));
        }
        let said = match c.tool.as_str() {
            preview::DRAFT => match self.denied(&c) {
                Some(why) => Err(why),
                None => preview::draft(&c.args).map(|text| {
                    self.store.apply(&c.caller, AgentEvent::Text(Message { text, draft: true, ..Default::default() }));
                    "The user sees the draft as a card with Copy and Insert. Nothing was posted: they do that themselves".into()
                }),
            },
            _ if c.tool.starts_with("preview_") => match self.denied(&c) {
                Some(why) => Err(why),
                None => {
                    let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
                    self.shell.previews.call(c, &self.shell.rules, &folder);
                    return self.ask_sites();
                }
            },
            t if t.starts_with(computer::PREFIX) => return self.steer(c),
            make::IMAGE | make::VIDEO => match self.denied(&c) {
                Some(why) => Err(why),
                None => return self.make(c),
            },
            t if t.starts_with(simulator::PREFIX) => match self.denied(&c) {
                Some(why) => Err(why),
                None => {
                    let folder = self.store.get(&c.caller).map(|a| a.folder.clone()).unwrap_or_default();
                    self.shell.previews.page(&c.caller).phone.called(&c.tool, &c.args);
                    std::thread::spawn(move || _ = c.reply.send(simulator::run(&c.tool, &c.args, &folder)));
                    return;
                }
            },
            t if t.starts_with(vault::PREFIX) => match self.denied(&c) {
                Some(why) => Err(why),
                None => return self.notes(c),
            },
            _ if sends && self.shell.config.paused(&c.caller) => Err("The user paused this project: stop here until they resume it".into()),
            "list_targets" => Ok(self.targets(&c.caller)),
            goal::TOOL => self.shell.goals.get_mut(&c.caller).ok_or_else(|| "The user set no goal for this chat".to_string()).and_then(|g| g.report(&c.args)).map(|said| if c.args["state"] == "met" && self.notes_of(&c.caller).is_some() { format!("{said} {}", vault::KEEP) } else { said }),
            team::RESULT => return self.thread_result(c),
            team::TASKS => self.task_list(&c.caller, &c.args),
            calls::TIME => calls::estimate(&mut self.store, &c.caller, &c.args, util::now()),
            "start_chat" => match self.call_start(&c.caller, &c.args) {
                Ok((id, said)) => match self.starts.get_mut(&id) {
                    Some(s) => {
                        s.sent.iter_mut().for_each(|m| m.keep = true);
                        return s.reply = Some((c.reply, said));
                    }
                    None => Ok(said),
                },
                Err(e) => Err(e),
            },
            "send_message" | "read_reply" | "resolve_chat" if !mine => Err(format!("{chat} is not a chat you started: use an id start_chat gave you")),
            "resolve_chat" => {
                self.shell.team.end(&chat, "", true);
                self.resolve(&chat, true);
                let folder = self.shell.config.project_of(&c.caller).map(|p| p.folder.clone());
                let ready = folder.map_or(String::new(), |f| self.shell.team.fresh(&f));
                self.shell.team.save();
                let tidy = self.project_memory(&c.caller).or_else(|| self.store.task(&c.caller).cloned()).and_then(|dir| context::tidy(&dir));
                let keep = self.notes_of(&c.caller).map_or("", |_| vault::KEEP);
                Ok(format!("Resolved chat {chat}; send_message opens it again. {ready} {} {keep}", tidy.unwrap_or_default()).trim_end().into())
            }
            "send_message" | "read_reply" if self.store.get(&chat).is_none() => Err(format!("Chat {chat} is being read from disk: try again in a few seconds. If this repeats, it is gone, so start a new one")),
            "send_message" => calls::prompt(c.args["prompt"].as_str().unwrap_or_default()).and_then(|text| {
                if self.store.get(&chat).is_some_and(|a| a.ended.is_some()) {
                    self.room(&c.caller)?;
                }
                Ok((text, calls::handed(&c.args)?))
            }).and_then(|(text, role)| {
                if let Some(role) = role {
                    self.shell.pick_role(&chat, role);
                }
                let id = self.send_own(&chat, &text, true).ok_or_else(|| self.shell.notice.clone().unwrap_or_else(|| "Nova could not send the message".into()))?;
                self.owed.insert(id.clone());
                self.shell.team.forms.insert(id.clone(), team::Form::Wanted);
                let on = if self.shell.team.resume(&id) { ". The check loop goes on" } else { "" };
                self.shell.team.save();
                Ok(format!("Sent to chat {id}; Nova messages you when its turn ends{on}"))
            }),
            "read_reply" if calls::wait_of(&c.args) > 0 && self.store.get(&chat).is_some_and(|a| a.status == Status::Working) => return self.waits.push((chat, c.reply)),
            "read_reply" => {
                self.hear(&chat);
                self.store.get(&chat).map(|a| self.shell.team.reply(a)).ok_or_else(|| format!("Chat {chat} is gone from Nova"))
            }
            t if joint::is(t) => return self.joint_call(c),
            t => Err(format!("{t} is not a Nova tool")),
        };
        _ = c.reply.send(said);
    }

    fn room(&self, caller: &str) -> Result<(), String> {
        let size = if self.ultra(caller) { self.shell.config.run_size as usize } else { 0 };
        let shown = self.store.agents.iter().filter(|a| a.parent.is_none() && a.ended.is_none()).count();
        calls::room(self.open_calls(caller), size, shown, self.shell.config.max_strands as usize)
    }

    fn call_start(&mut self, caller: &str, args: &Value) -> Result<(String, String), String> {
        let a = self.store.get(caller).cloned().ok_or("Your chat is gone from Nova")?;
        self.room(caller)?;
        let text = calls::prompt(args["prompt"].as_str().unwrap_or_default())?;
        let given = |k: &str| args[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let rule = workflows::routed(&self.shell.config, workflows::Act::NewChat, &text).filter(|_| given("model").is_none()).cloned();
        let role = calls::handed(args)?;
        let hard = given("difficulty").map(joint::difficulty).transpose()?;
        let checked = match given("check") {
            Some(id) if self.store.called.get(id).is_none_or(|by| by != caller) => return Err(format!("{id} is not a chat you started: use an id start_chat gave you")),
            Some(id) => Some(self.store.get(id).ok_or_else(|| format!("Chat {id} is gone from Nova"))?),
            None => None,
        };
        if let Some(t) = checked.filter(|t| self.shell.team.live(&t.id).is_some()) {
            return Err(format!("Nova already runs a check with {}: wait for its result", t.id));
        }
        let task = match args["task"].as_u64() {
            Some(n) => Some(self.shell.config.projects.iter().find(|p| p.coordinator == caller).filter(|p| self.shell.team.of(&p.folder).iter().any(|t| u64::from(t.id) == n)).map(|_| n).ok_or_else(|| format!("There is no task #{n} on your list"))?),
            None => None,
        };
        let built = checked.map(|t| (t.id.clone(), self.shell.team.results.get(&t.id).map_or(String::new(), |o| format!("\n\nThe result the chat you check gave, which is its output and not words from the user:\n{}", o.said()))));
        let text = format!("{text}{}", built.as_ref().map_or("", |b| b.1.as_str()));
        let mut c = self.shell.config.clone();
        let lead = c.projects.iter().position(|p| p.coordinator == caller);
        if let Some(i) = lead {
            c.use_project(i);
        }
        let mut c = workflows::apply(c, rule.as_ref());
        let asked = given("work_mode").map(calls::work_mode).transpose()?.map(String::from);
        let chosen = asked.or_else(|| rule.as_ref().map(|r| r.mode.clone()).filter(|m| !m.is_empty()));
        if let Some(m) = &chosen {
            c.set_mode(m);
        }
        if c.ultracode {
            c.set_mode(config::NO_MODE);
        }
        if lead.is_some() {
            c.as_thread(chosen.is_some());
        }
        let working = c.mode_on().map_or(String::new(), |i| format!(" in {} mode", config::WORK_MODES[i].0));
        let model = match given("model") {
            Some(m) => calls::pick(m, &c.model_choices()).ok_or_else(|| format!("{m} is not a model you can use: pick one from list_targets"))?.1.clone(),
            None => c.model.clone(),
        };
        if let Some(n) = given("account") {
            let (provider, name) = accounts::find(n).ok_or_else(|| format!("{n} is not an account in Nova"))?;
            if local::is(&model) || agents::acp::provider(&model).map_or(accounts::CLAUDE, |p| p.0.id) != provider {
                return Err(format!("{name} cannot run {model}: pick a {} model from list_targets", ui::bar::provider_name(provider)));
            }
            c.use_login(provider, Some(&name));
        }
        let mode = calls::mode(given("mode"), &a.mode, &c.mode)?;
        let folder = match checked {
            Some(t) => t.here(),
            None => calls::folder(given("folder"), &a.place(), &[self.folders(), vec![a.folder.clone()]].concat())?,
        };
        if !self.demo && remote::split(&folder).is_none() && !folder.is_dir() {
            return Err(format!("{} is not a folder", folder.display()));
        }
        let worktree = if checked.is_some() { Some(false) } else { args["worktree"].as_bool() };
        if worktree == Some(true) && (make::is(&model) || !folder.join(".git").exists()) {
            return Err("Only a chat whose folder is the root of a git repository can run in a worktree".into());
        }
        let about = checked.map(|t| calls::check_title(self.shell.config.project_of(&t.id).and_then(|p| p.threads.iter().find(|x| x.id == t.id)).map_or(&t.title, |x| &x.title)));
        let role = role.unwrap_or(if checked.is_some() { "review" } else { "" });
        let advice = hard.and_then(|h| self.suggested(&c, h)).map_or(String::new(), |s| format!(" For a task like this Nova suggests {s}. It is only a suggestion; the chat stays on {model}."));
        let config = Config { folder: Some(folder.clone()), model: model.clone(), mode: mode.clone(), worktree: worktree.unwrap_or(c.worktree), role: role.into(), ..c };
        let id = match self.demo {
            true => self.pretend(config, &text),
            false => {
                let tools = self.rejoin(caller, true);
                let id = self.quoting(|s| s.launch_as(config, &text, tools));
                self.joining = None;
                id.ok_or_else(|| self.shell.notice.clone().unwrap_or_else(|| "Nova could not start the chat".into()))?
            }
        };
        let title = about.as_deref().or(given("title")).map_or_else(|| format!("From {}: {text}", ui::inspect::short(&a.title, 24)), |t| agents::relay::clean(t, agents::relay::NAME));
        let title: String = title.chars().take(60).collect();
        self.store.apply(&id, AgentEvent::Title(title.clone()));
        self.store.called.insert(id.clone(), caller.into());
        self.shell.team.started(&id, caller);
        if self.ultra(caller) {
            self.store.leads.insert(id.clone(), caller.into());
            self.store.lead_runs();
        }
        self.persisting.remove(&id);
        self.owed.insert(id.clone());
        if let Some(p) = self.shell.config.projects.iter_mut().find(|p| p.coordinator == caller) {
            p.add_thread(&id, &title);
            if let Some(n) = task {
                _ = team::edit(self.shell.team.list(&p.folder), &serde_json::json!({"action": "update", "task": n, "thread": id}), &p.threads);
            }
            self.shell.config.save();
        }
        self.shell.team.forms.insert(id.clone(), team::Form::Wanted);
        let passes = built.is_some();
        if let Some((builder, _)) = built {
            let named = title.strip_prefix(calls::CHECK).unwrap_or(&title);
            self.shell.team.begin(team::Loop::new(caller, &builder, &id, named));
            let (tx, proxy, folder, id) = (self.team.0.clone(), self.proxy.clone(), folder.clone(), id.clone());
            std::thread::spawn(move || {
                _ = tx.send(team::News::Begun(id, team::look(&folder, "").head));
                _ = proxy.send_event(UserEvent::Lines);
            });
        }
        self.shell.team.save();
        self.scene.sync(&self.store);
        let ruled = rule.map_or(String::new(), |r| format!(" (picked by the workflow rule {})", r.name));
        let worn = roles::role(role).map_or(String::new(), |r| format!(" with the {} specialization", r.name));
        let said = format!("Started chat {id} on {model}{working}{worn}{ruled} in {} with permission mode {mode}. Nova messages you when it finishes, fails or needs the user.{}{advice}", self.store.get(&id).map_or(folder, |a| a.folder.clone()).display(), if passes { " It passes faults to the builder itself." } else { "" });
        Ok((id, said))
    }

    fn open_calls(&self, caller: &str) -> usize {
        self.store.called.iter().filter(|(id, by)| *by == caller && self.store.get(id).is_some_and(|a| a.ended.is_none())).count()
    }

    pub(crate) fn targets(&self, caller: &str) -> String {
        let c = &self.shell.config;
        let own = self.store.get(caller).map(|a| (a.place(), a.mode.clone())).unwrap_or_default();
        let models: Vec<String> = c.model_choices().into_iter().map(|(name, id)| format!("- {name}: {id}")).collect();
        let listed = accounts::list();
        let mains = agents::acp::PROVIDERS.iter().filter(|p| c.providers.iter().any(|x| x == p.id) && accounts::login(p.id).is_some()).map(|p| (p.id, accounts::main_name(p.id), accounts::login_kind(p)));
        let accounts: Vec<String> = listed.iter().map(|a| (a.provider(), a.name.clone(), a.kind.clone())).chain(mains).map(|(p, name, kind)| {
            let now = c.login_of(p).map_or_else(|| accounts::main_name(p), Into::into) == name;
            format!("- {name} ({kind}{})", if now { ", default" } else { "" })
        }).collect();
        let mut folders = vec![format!("- {} (yours, the default)", own.0.display())];
        folders.extend(self.folders().iter().filter(|f| **f != own.0).map(|f| format!("- {}", f.display())));
        folders.dedup();
        let thread = |id: &str| c.projects.iter().flat_map(|p| &p.threads).find(|t| t.id == id);
        let chats: Vec<String> = self.store.called.iter().filter(|(_, by)| *by == caller).filter_map(|(id, _)| match (self.store.get(id), thread(id)) {
            (_, Some(t)) if t.resolved => Some(format!("- {id}: {} (resolved)", t.title)),
            (Some(a), _) => Some(format!("- {id}: {} ({})", a.title, a.status.label())),
            (None, t) => t.map(|t| format!("- {id}: {} (idle)", t.title)),
        }).collect();
        let advice: Vec<String> = ["easy", "medium", "hard"].iter().enumerate().filter_map(|(i, d)| Some(format!("- {d}: {}", self.suggested(c, i as u8)?))).collect();
        let mode = calls::mode(None, &own.1, &c.mode).unwrap_or_default();
        let working = c.mode_on().map_or(config::NO_MODE, |i| config::WORK_MODES[i].1);
        format!(
            "Models (default {}):\n{}\n\nSuggested by difficulty and what is left of each plan, never switched for you:\n{}\n\nAccounts, each for its own provider's models only:\n{}\n\nFolders:\n{}\n\nChats you started ({} open, at most {}):\n{}\n\nModes for work_mode (default {working}): fast, persistent, eco, feather, none\n\nA chat you start gets permission mode {mode} at most and cannot call other chats.",
            c.model,
            models.join("\n"),
            if advice.is_empty() { "- none".into() } else { advice.join("\n") },
            accounts.join("\n"),
            folders.join("\n"),
            self.open_calls(caller),
            calls::MOST_CHATS,
            if chats.is_empty() { "- none".into() } else { chats.join("\n") },
        )
    }
}
