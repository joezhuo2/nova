use super::*;

impl Shell {
    pub(super) fn answer(&self, v: &View, id: String, allow: bool, always: bool) -> Option<Action> {
        let p = v.store.get(&id).and_then(|a| a.pending_permission.as_ref());
        let asked = self.panels.iter().find(|p| p.other.is_some() && p.aim.as_deref() == Some(id.as_str())).map_or(&self.asked, |p| &p.asked);
        match (p, allow) {
            (Some(p), true) if p.tool == "ExitPlanMode" => return Some(Action::Respond(id, ask::approve(p, "default"))),
            (Some(p), false) if p.tool == "ExitPlanMode" => return Some(Action::Respond(id, ask::deny("Keep planning."))),
            (Some(p), true) if p.tool == "AskUserQuestion" => return ask::answers(p, asked).map(|r| Action::Respond(id, r)),
            (Some(p), true) if p.tool == "Elicitation" => return elicit(p, asked).ok().map(|r| Action::Respond(id, r)),
            (Some(p), false) if p.tool == "Elicitation" => return Some(Action::Respond(id, ask::declined())),
            _ => {}
        }
        if let (Some(r), Some(a)) = (self.review.as_ref().filter(|r| p.is_some_and(|p| p.request_id == r.request)), v.store.get(&id)) {
            let said: Vec<&str> = r.accepted.iter().map(|&on| if on && allow { "accept" } else { "reject" }).collect();
            crate::usage::outcomes::record(&a.model, "hunk", &said);
        }
        Some(match (self.edited(p, id, allow), p.and_then(|p| Some((p, p.standing()?))).filter(|_| always)) {
            (Action::Answer(id, true, input), Some((p, rules))) => {
                Action::Respond(id, serde_json::json!({"behavior": "allow", "updatedInput": input.unwrap_or_else(|| p.input.clone()), "updatedPermissions": rules}))
            }
            (answer, _) => answer,
        })
    }

    pub(super) fn edited(&self, p: Option<&Permission>, id: String, allow: bool) -> Action {
        let partial = self.review.as_ref().filter(|r| p.is_some_and(|p| p.request_id == r.request) && r.accepted.contains(&false));
        let (Some(r), Some(p), true) = (partial, p, allow) else { return Action::Answer(id, allow, None) };
        if !r.accepted.contains(&true) {
            return Action::Answer(id, false, None);
        }
        let mut input = p.input.clone();
        input[if p.tool == "Edit" { "new_string" } else { "content" }] = diff::apply(&r.old, &r.new, &r.accepted).into();
        Action::Answer(id, true, Some(input))
    }

    /// The card header's ⋯ menu: git, fix CI, terminal, Claude Code settings, remote control, Claude in Chrome and export, each with its hotkey where it has one.
    pub(super) fn card_menu(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let (id, anchor, mut menu) = self.card_menu.take()?;
        let a = v.store.get(&id)?;
        let mut items = self.card_items(v, a, v.store.orchestrated(&a.id).is_some() && self.config.shared_memory);
        if !menu.free {
            items.retain(|i| !NOT_IN_CARD_MENU.contains(&i.1));
            items.dedup_by(|a, b| a.1.is_empty() && b.1.is_empty());
        }
        let labels: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
        let mut action = None;
        match ui.menu(&mut menu, anchor, false, ui.px(160.0), &labels) {
            Some(i) => {
                menu.closing = true;
                action = self.card_run(ui, a, anchor, &items, i);
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if !menu.done() {
            self.card_menu = Some((id, anchor, menu));
        }
        action
    }

    pub(super) fn card_items(&mut self, v: &View, a: &Agent, context: bool) -> Vec<(String, &'static str)> {
        let id = a.id.clone();
        let place = crate::config::folder_shown(&a.home).unwrap_or("this folder".into());
        let mut items: Vec<(String, &str)> = Vec::new();
        let names = inspect::tabs(a, context);
        let shown = self.panels.iter().any(|p| p.aim.as_deref() == Some(id.as_str()));
        for (i, name) in names.iter().enumerate().filter(|(i, _)| shown && *i > 0 && !(*i == 1 && self.config.tools_in_messages)) {
            let key = TAB_KEYS.get(i).filter(|_| i < inspect::TABS.len() + context as usize);
            let (icon, about) = match (i, key) {
                (1, _) => (REPAIR, "Every tool call of this chat"),
                (2, _) => (FOLDER_ICON, "The files this chat changed, to read and edit"),
                (3, _) => (EDIT, "What changed: this session's edits, branches or a commit"),
                (TERMINAL_TAB, _) => (TERMINAL, "A shell in the chat's folder"),
                (PREVIEW_TAB, _) => (GLOBE, "A live page beside the messages"),
                (_, Some(_)) => (memory_card::NOTES, "The task's shared memory files"),
                _ => (CHATS, "The agents this chat works with"),
            };
            let said = key.map_or(String::new(), |k| format!(" · {}", self.config.key(k)));
            items.push((format!("{icon} {name}\t{about}{said}"), key.unwrap_or(&"team")));
        }
        let mut git: Vec<(String, &str)> = Vec::new();
        if let Some(r) = self.repos.get(&a.folder) {
            let changes = match r.changed {
                0 => "no changes".to_string(),
                n => inspect::plural(n, "changed file"),
            };
            git.push((format!("{BRANCH} Git\t{}, {changes}: commit, push, switch branch or open a pull request", privacy::branch(&r.branch)), "git"));
            if let Some(pr) = r.pr.as_ref().filter(|p| p.open && p.ci == Some(Ci::Failing)) {
                git.push((format!("{REPAIR} Fix CI\tHave the agent read and fix the failing checks on PR #{}", pr.number), "ci"));
            }
        }
        if ((v.live)(&id) || self.repos.demo.is_some()) && crate::agents::acp::provider(&a.model).is_none() {
            let repo = self.repos.get(&a.folder);
            if repo.is_some() {
                let chat = self.pilot.chat(&id, &self.config).clone();
                let method = crate::pr::METHODS.iter().find(|m| m.1 == self.config.merge_method).map_or("Squash", |m| m.0);
                let tips = [format!("Send a fix prompt when the pull request's checks fail, up to {} times", crate::pr::TRIES), format!("{method} the pull request once checks pass and reviews allow it"), "Send new review comments to the chat as they arrive".into()];
                for (k, ((name, key), icon)) in PR_SWITCHES.into_iter().zip([REPAIR, BOLT, COMMENTS]).enumerate() {
                    let state = match ([chat.fix, chat.merge, chat.comments][k], k == 0 && chat.fix && chat.stopped) {
                        (_, true) => format!("stopped after {} tries", crate::pr::TRIES),
                        (on, _) => if on { "on" } else { "off" }.into(),
                    };
                    git.push((format!("{icon} {name}: {state}\t{} · {}", tips[k], self.config.key(key)), key));
                }
            }
            if let Some(pr) = repo.and_then(|r| r.pr.filter(|p| p.open)) {
                git.push((format!("{HANDOFF} Open pull request\tRead PR #{}, comment on lines and review it here", pr.number), "pull"));
                git.push((format!("{CHATS} Address review comments\tPull new review comments on PR #{} into the chat · {}", pr.number, self.config.key("comments")), "comments"));
            }
            git.push((format!("{VIEW} Review\tSend /review so the agent reviews the changes · {}", self.config.key("review")), "review"));
            git.push((format!("{SHIELD} Security review\tSend /security-review to check the pending changes for security issues · {}", self.config.key("security")), "security"));
        }
        let mut chat: Vec<(String, &str)> = Vec::new();
        if let Some(url) = &a.cloud {
            if crate::agents::cloud::ours(url) {
                chat.push((format!("{CLOUD} Teleport\tBring this cloud session into a new chat in {place} · {}", self.config.key("teleport")), "teleport"));
            }
            if let Some(link) = crate::agents::cloud::url(url) {
                chat.push((format!("{GLOBE} Open {}\t{link}", crate::agents::cloud::place(url)), "open"));
            }
        }
        if a.parent.is_none() && a.cloud.is_none() && ((v.live)(&id) || self.repos.demo.is_some()) {
            chat.push((format!("{HANDOFF} Handoff\tSummarise this chat and carry on in a fresh chat in {place} with that summary, on this model or another provider's · {}", self.config.key("handoff")), "handoff"));
        }
        if a.parent.is_none() && a.cloud.is_none() && a.edits > 0 && !a.busy() {
            chat.push((format!("{VIEW} Second opinion\tAnother model reads the changes this chat made and says what it would question; set which one in Settings > Behaviour"), "second"));
        }
        if (v.live)(&id) && crate::local::claude(&a.model) {
            match &a.remote {
                Some(url) => {
                    chat.push((format!("{PLUG} Copy remote link\tCopies {url}"), "link"));
                    chat.push((format!("{PHONE} Stop remote control\tThe chat stays here; the phone and claude.ai/code let go · {}", self.config.key("remote")), "remote"));
                }
                None => chat.push((format!("{PHONE} Remote control\tContinue this chat from your phone or claude.ai/code · {}", self.config.key("remote")), "remote")),
            }
        }
        if ((v.live)(&id) || self.repos.demo.is_some()) && crate::agents::acp::provider(&a.model).is_none() {
            let (on, key) = (a.chrome.unwrap_or(self.config.chrome), self.config.key("chrome"));
            let (state, turn) = match (on, a.chrome_away) {
                (true, true) => ("on, not connected", "Turn it off"),
                (true, false) => ("on", "Turn it off"),
                _ => ("off", "Turn it on"),
            };
            if on && a.chrome_away {
                chat.push((format!("{PLUG} Connect Chrome\tOpens claude.ai/chrome in Chrome. The extension must be on in that profile and signed in to the same claude.ai account as Claude Code"), "connect"));
            }
            chat.push((format!("{GLOBE} Claude in Chrome: {state}\tLets Claude use your Chrome browser. {turn}; the chat's session restarts · {key}"), "chrome"));
        }
        if self.can_lead(v.store, a) {
            let about = crate::agents::acp::provider(&a.model).map_or("Splits what you ask into threads and keeps you updated. This chat keeps its messages; its session restarts".into(), |p| projects::not_claude(p.0.name));
            chat.push((format!("{} Make coordinator\t{about}", projects::PROJECTS), "coordinator"));
        }
        chat.push((format!("{CODE} Claude Code settings\tPermissions, hooks, plugins and environment variables in settings.json for {place}"), "claude"));
        if self.transcripts.get(&id).is_some_and(|t| t.0) {
            if crate::agents::acp::provider(&a.model).is_none() && a.cloud.is_none() {
                chat.push((format!("{EXPORT} Save a replay\tDraws this session in Orbit as a 15 second video, with the waiting cut out, and saves it in Downloads"), "clip"));
            }
            chat.push((format!("{EXPORT} Export transcript\tSaves the whole chat as Markdown in Downloads · {}", self.config.key("export")), "export"));
        }
        if a.parent.is_none() && crate::agents::acp::provider(&a.model).is_none() {
            chat.push((format!("{NEW_FOLDER} Add a folder\tLet this chat read and edit another folder too · /add-dir"), "add-dir"));
            chat.extend(a.dirs.iter().map(|d| (format!("{REMOVE} Remove {}\tAn extra folder of this chat: {}", crate::config::folder_shown(d).unwrap_or_default(), privacy::place(d)), "dir")));
        }
        for part in [git, chat].into_iter().filter(|p| !p.is_empty()) {
            if !items.is_empty() {
                items.push((super::super::RULE.to_string(), ""));
            }
            items.extend(part);
        }
        items
    }

    pub(super) fn card_run(&mut self, ui: &mut Ui, a: &Agent, anchor: Rect, items: &[(String, &'static str)], i: usize) -> Option<Action> {
        let id = a.id.clone();
        let mut action = None;
        match items[i].1 {
            "git" => {
                self.git_menu = Some((id.clone(), anchor, Menu { right: true, ..Menu::default() }));
                ui.input.pressed = false;
            }
            "ci" => action = Some(Action::Work(id.clone(), FIX_CI.into(), crate::workflows::Act::FixCi)),
            "teleport" => action = Some(Action::Teleport(id.clone())),
            "second" => action = Some(Action::Second(id.clone())),
            "clip" => action = Some(Action::Clip(id.clone(), a.title.clone())),
            "handoff" => {
                self.open_handoff(a, anchor);
                ui.input.pressed = false;
            }
            "open" => ui.link = a.cloud.as_deref().and_then(crate::agents::cloud::url).map(String::from),
            "preview" => {
                let own = self.panels.iter_mut().rev().find(|p| p.aim.as_deref() == Some(id.as_str()));
                own.into_iter().for_each(|p| p.flip_preview(&mut self.previews));
            }
            view if view == "team" || TAB_KEYS.contains(&view) => {
                let tab = TAB_KEYS.iter().position(|k| *k == view).unwrap_or(inspect::TEAM_TAB + items.iter().any(|x| x.1 == "context") as usize);
                self.panels.iter_mut().rev().filter(|p| p.aim.as_deref() == Some(id.as_str())).take(1).for_each(|p| p.show(tab));
            }
            "claude" => self.claude_for = Some(a.folder.clone()),
            "remote" => action = Some(Action::Remote(id.clone())),
            "chrome" => action = Some(Action::Chrome(id.clone())),
            "connect" if self.repos.demo.is_some() => (self.notice_ok, self.notice) = (true, Some("The demo opens nothing".into())),
            "connect" => crate::platform::browse_chrome(crate::agents::chrome::PAGE),
            "coordinator" => match crate::agents::acp::provider(&a.model) {
                Some(p) => (self.notice_ok, self.notice) = (false, Some(projects::not_claude(p.0.name))),
                None => action = Some(Action::Promote(id.clone())),
            },
            "add-dir" => action = Some(Action::Slash(Some(id.clone()), "add-dir".into(), String::new())),
            "dir" => {
                let gone = i - items.iter().position(|x| x.1 == "dir").unwrap_or(i);
                action = Some(Action::Dirs(id.clone(), a.dirs.iter().enumerate().filter(|d| d.0 != gone).map(|d| d.1.clone()).collect()));
            }
            "link" => {
                Ui::copy(a.remote.clone().unwrap_or_default());
                (self.notice_ok, self.notice) = (true, Some("Copied the remote control link".into()));
            }
            "pull" => {
                let pr = self.repos.get(&a.folder).and_then(|r| r.pr);
                self.went = pr.and_then(|p| crate::pulls::links(&p.url).pop()).map(|t| dashboard::Go::Pull(t.repo, t.number, a.home.clone()));
            }
            w @ ("auto_fix" | "auto_merge" | "auto_comments" | "comments" | "review" | "security") => action = self.pr_do(a, w),
            _ => action = Some(Action::Export(id.clone(), a.title.clone())),
        }
        action
    }

    pub(super) fn pr_do(&mut self, a: &Agent, what: &str) -> Option<Action> {
        let notice = |s: &mut Shell, ok: bool, text: String| (s.notice_ok, s.notice) = (ok, Some(text));
        if let Some(k) = PR_SWITCHES.iter().position(|s| s.1 == what) {
            let on = self.pilot.chat(&a.id, &self.config).flip(k);
            notice(self, true, format!("{} {} for this chat", PR_SWITCHES[k].0, if on { "on" } else { "off" }));
            return None;
        }
        if self.pilot.demo {
            notice(self, true, "The demo sends nothing".into());
            return None;
        }
        match what {
            "comments" => match self.repos.get(&a.folder).and_then(|r| r.pr.clone().filter(|p| p.open && p.head == r.branch)) {
                Some(pr) => {
                    self.pilot.pull(&a.id, &a.folder, pr.number);
                    notice(self, true, format!("Reading the review comments on PR #{}", pr.number));
                }
                None => notice(self, false, "This chat's branch has no open pull request".into()),
            },
            "review" => return Some(Action::Work(a.id.clone(), "/review".into(), crate::workflows::Act::Review)),
            _ => return Some(Action::Work(a.id.clone(), "/security-review".into(), crate::workflows::Act::Security)),
        }
        None
    }

    pub(super) fn git_menu(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let (id, anchor, mut menu) = self.git_menu.take()?;
        let (a, r) = (v.store.get(&id)?, self.repos.get(&v.store.get(&id)?.folder)?);
        let mut items: Vec<(String, Option<Action>)> = Vec::new();
        let send = |text: String| Some(Action::Send(id.clone(), text));
        if r.changed > 0 {
            items.push((format!("Commit changes\tCommit the {} with a message the agent writes", inspect::plural(r.changed, "changed file")), send(COMMIT.into())));
        }
        if r.branch == r.main_branch {
            items.push((format!("New branch\tMove this work off {} to a branch the agent names", privacy::branch(&r.branch)), send(NEW_BRANCH.into())));
        }
        match r.pr.as_ref().filter(|p| p.open) {
            None if r.branch != r.main_branch => items.push((format!("Create PR\tPush {} and open a pull request", privacy::branch(&r.branch)), send(CREATE_PR.into()))),
            None => {}
            Some(pr) => {
                if pr.ci == Some(Ci::Failing) {
                    items.push(("Fix failing CI\tHave the agent read the failing checks and push a fix".into(), Some(Action::Work(id.clone(), FIX_CI.into(), crate::workflows::Act::FixCi))));
                }
                items.push((format!("Open PR #{}\tRead it, comment on lines and review it here", pr.number), None));
                let merge = format!("Merge pull request #{0} with `gh pr merge {0} --squash --delete-branch`, then switch to {1} and pull.", pr.number, r.main_branch);
                items.push((format!("Merge PR #{}\tSquash-merge it and delete {}", pr.number, privacy::branch(&r.branch)), send(merge)));
            }
        }
        if let Some(root) = &r.main_root {
            items.push(("Remove worktree\tDelete this worktree folder; git refuses while it has changes".into(), Some(Action::RemoveWorktree(id.clone(), root.clone(), a.folder.clone()))));
        }
        if items.is_empty() {
            items.push((format!("{} is up to date", privacy::branch(&r.branch)), None));
        }
        let labels: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
        let size = ui.px(13.0);
        let widest = labels.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
        let mut action = None;
        match ui.menu(&mut menu, anchor, true, widest.max(ui.px(120.0)) + ui.px(S32), &labels) {
            Some(i) => {
                menu.closing = true;
                let (label, act) = items.swap_remove(i);
                if act.is_some() {
                    self.repos.refresh(&a.folder);
                } else if let Some(pr) = r.pr.as_ref().filter(|_| label.starts_with("Open PR")) {
                    self.went = crate::pulls::links(&pr.url).pop().map(|t| dashboard::Go::Pull(t.repo, t.number, a.home.clone()));
                }
                action = act;
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if !menu.done() {
            self.git_menu = Some((id, anchor, menu));
        }
        action
    }

    pub(super) fn quote_menu(&mut self, ui: &mut Ui) {
        let Some((id, anchor, mut menu, quote, copy)) = self.quote_menu.take() else { return };
        let items = [format!("Reply\t{}", self.config.key("quote")), "Copy".to_string()];
        match ui.menu(&mut menu, anchor, false, ui.px(160.0), &items) {
            Some(i) => {
                menu.closing = true;
                if let Some(p) = self.panels.iter_mut().find(|p| i == 0 && p.aim.as_ref() == Some(&id)) {
                    p.quotes.push(quote.clone());
                    ui.quoting.tapped = Some(menu.rect);
                    (p.finding, self.compose, ui.selection) = (false, true, None);
                } else if i == 1 {
                    Ui::copy(copy.clone());
                }
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if !menu.done() {
            self.quote_menu = Some((id, anchor, menu, quote, copy));
        }
    }

    pub(super) fn rewind_menu(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let (id, at, anchor, mut menu, resend, mut plan) = self.rewind_menu.take()?;
        if let Some((_, _, rx)) = self.planning.as_ref().filter(|p| p.0 == id && p.1 == at) {
            match rx.try_recv() {
                Ok(got) => (plan, self.planning) = (got, None),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.planning = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut items = match resend {
            None => vec!["Fork from here\tA new chat with the history before this message; files stay as they are".to_string(), "Fork and restore files\tAlso put files back as they were before this message".to_string()],
            Some(_) => vec!["Resend\tYour edit, from before that message; files stay as they are".to_string(), "Resend and restore files\tAlso put files back as they were before that message".to_string()],
        };
        let redo = resend.is_none().then(|| format!("{id}:{at}")).filter(|k| self.turned.iter().any(|t| t.0 == *k));
        let plan = plan.filter(|_| redo.is_none());
        if redo.is_some() {
            items.push("Redo this turn's file changes\tPut its files back as the turn left them".into());
        }
        let asked = format!("undo-turn:{id}:{at}");
        let confirm = plan.is_some() && self.removing.as_ref().is_some_and(|r| r.0 == asked);
        let folder = v.store.get(&id).map_or(PathBuf::new(), |a| a.folder.clone());
        if let Some(p) = &plan {
            let counts = [(&[Fate::Back][..], "put back"), (&[Fate::Recycle], if p.far() { "to the trash there" } else { "to the Recycle Bin" }), (&[Fate::Changed, Fate::Binary, Fate::Lost], "left as they are")];
            let counts: Vec<String> = counts.iter().map(|(f, said)| (p.items.iter().filter(|i| f.contains(&i.fate)).count(), said)).filter(|c| c.0 > 0).map(|(n, said)| format!("{n} {said}")).collect();
            items.push(match confirm {
                false => "Undo this turn's file changes\tPut back only this turn's files; the chat stays as it is".into(),
                true => format!("Click again to undo them\t{}", counts.join(", ")),
            });
            if confirm {
                items.extend(p.items.iter().map(|i| {
                    let shown = i.path.strip_prefix(&folder).unwrap_or(&i.path).display().to_string();
                    format!("{shown}{}\t{}", if i.fate == Fate::Changed { format!(" {MAX_WARNING}") } else { String::new() }, i.fate.said(p.far()))
                }));
            }
        }
        let widest = items.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), ui.px(13.0), Font::Text)).fold(0.0, f32::max);
        let mut action = None;
        match ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items) {
            Some(2) if redo.is_some() => {
                menu.closing = true;
                action = redo.as_deref().and_then(|k| self.redo_turn(k));
            }
            Some(2) if plan.is_some() && !confirm => self.removing = Some((asked.clone(), ui.time)),
            Some(2) if confirm => {
                menu.closing = true;
                action = plan.as_ref().and_then(|p| self.undo_turn(&id, folder, p));
            }
            Some(i) if i >= 2 => {}
            Some(i) => {
                menu.closing = true;
                action = Some(Action::Rewind(id.clone(), at.clone(), i == 1, resend.clone()));
                if let Some(p) = self.panels.iter_mut().find(|p| resend.is_some() && p.aim.as_ref() == Some(&id)) {
                    if let Some((_, draft, _)) = p.editing.take() {
                        p.put(ui, draft);
                    }
                }
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if menu.closing && self.removing.as_ref().is_some_and(|r| r.0 == asked) {
            self.removing = None;
        }
        if !menu.done() {
            self.rewind_menu = Some((id, at, anchor, menu, resend, plan));
        }
        action
    }

    pub(super) fn refs(&mut self, folder: &Path) -> Option<Arc<Option<Refs>>> {
        let dir = folder.to_path_buf();
        self.git_refs.get(&dir.clone(), REFS_EVERY, move || Arc::new(git::refs(&dir)))
    }

    /// The Diff tab's chips: what it compares, then the base and head branches or the commit.
    pub(super) fn diff_chips(&mut self, ui: &mut Ui, p: &Panel, a: &Agent, row: Rect) {
        let small = ui.px(12.0);
        let refs = self.refs(&a.folder);
        let subject = |rev: &str| refs.as_deref().and_then(Option::as_ref).and_then(|r| r.commits.iter().find(|c| c.0 == rev)).map_or(String::new(), |c| inspect::short(&c.1, 48));
        let mut chips: Vec<(Chip, String, &str)> = match &p.diff_source {
            DiffSource::Session => vec![(Chip::Source, "Session edits".into(), "What the diff shows")],
            DiffSource::Branches { base, head } => vec![
                (Chip::Source, "Branches".into(), "What the diff shows"),
                (Chip::Base, base.clone(), "Before: the base branch"),
                (Chip::Head, head.clone().unwrap_or("Working tree".into()), "After: the working tree or another branch"),
            ],
            DiffSource::Commit(rev) => vec![(Chip::Source, "Commit".into(), "What the diff shows"), (Chip::Commit, format!("{rev} {}", subject(rev)).trim_end().to_string(), "The commit shown")],
        };
        let mode = if self.config.diff_split { "Side by side" } else { "Unified" };
        chips.insert(1, (Chip::Mode, mode.into(), "How the diff is laid out"));
        let mut x = row.x;
        for (i, (chip, label, tip)) in chips.iter().enumerate() {
            if *chip == Chip::Head {
                let w = ui.text_in("→", Rect { x, ..row }, small, DIM, Font::Text, Some(row));
                x += w + ui.px(S8);
            }
            let w = ui.measure(label, small, Font::Text) + ui.px(32.0);
            let r = Rect::new(x, row.y, w, row.h).intersect(&row);
            x += w + ui.px(S8);
            if r.w < 1.0 {
                continue;
            }
            ui.fill(r, ui.px(ROUND), super::super::KEY);
            let open = self.diff_menu.as_ref().is_some_and(|m| m.aim == a.id && m.chip == *chip && !m.menu.closing);
            ui.button(r);
            if ui.clicked(ui.reach(r)) {
                match &mut self.diff_menu {
                    Some(m) if open => m.menu.closing = true,
                    _ => {
                        self.git_refs.forget(&a.folder);
                        let sel = if *chip == Chip::Mode { self.config.diff_split as usize } else { 0 };
                        self.diff_menu = Some(DiffMenu { aim: a.id.clone(), chip: *chip, anchor: r, menu: Menu { sel, tips: true, ..Menu::default() } });
                    }
                }
            }
            ui.text_in(label, Rect { x: r.x + ui.px(S8), w: r.w - ui.px(S8 * 3.0 + 10.0), ..r }, small, TEXT, Font::Text, Some(r));
            ui.text_in(CHEVRON_DOWN, Rect { x: r.x + r.w - ui.px(19.0), y: r.y + ui.px(1.0), ..r }, ui.px(10.0), DIM, Font::Icon, Some(r));
            if !open {
                ui.hint(r, tip);
            }
            let node = ui.access.len();
            ui.describe(format!("diff-chip:{i}"), Role::ComboBox, *tip, ui.reach(r));
            ui.access[node].value = Some(label.clone());
        }
    }

    pub(super) fn diff_menu(&mut self, ui: &mut Ui, v: &View) {
        let Some(mut m) = self.diff_menu.take() else { return };
        if m.chip == Chip::Mode {
            let items = ["Unified\tOld and new lines in one column".to_string(), "Side by side\tOld on the left, new on the right".into()];
            match ui.menu(&mut m.menu, m.anchor, false, ui.px(160.0), &items) {
                Some(i) => {
                    m.menu.closing = true;
                    self.config.diff_split = i == 1;
                    self.config.save();
                }
                None if !m.menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &m.menu, m.anchor)) => m.menu.closing = true,
                None => {}
            }
            if !m.menu.done() {
                self.diff_menu = Some(m);
            }
            return;
        }
        let Some(a) = v.store.get(&m.aim) else { return };
        let Some(current) = self.panels.iter().rev().find(|p| p.aim.as_deref() == Some(m.aim.as_str())).map(|p| p.diff_source.clone()) else { return };
        let refs = self.refs(&a.folder);
        let (base, head) = match &current {
            DiffSource::Branches { base, head } => (base.clone(), head.clone()),
            _ => (String::new(), None),
        };
        let mut items: Vec<(String, Option<DiffSource>)> = match (m.chip, refs.as_deref()) {
            (Chip::Source | Chip::Mode, r) => {
                let r = r.and_then(Option::as_ref);
                let base = r.map_or("main".into(), |r| r.main.clone());
                let rev = r.and_then(|r| r.commits.first()).map_or("HEAD".into(), |c| c.0.clone());
                vec![
                    ("Session edits\tThe edits this agent made in this session".into(), Some(DiffSource::Session)),
                    ("Branches\tA base branch against the working tree or another branch".into(), Some(DiffSource::Branches { base, head: None })),
                    ("Commit\tThe changes of one commit".into(), Some(DiffSource::Commit(rev))),
                ]
            }
            (_, None) => vec![(format!("{}Loading…", super::super::orb::ORB), None)],
            (_, Some(None)) => vec![("Not a git repository".into(), None)],
            (Chip::Base, Some(Some(r))) => r.branches.iter().map(|b| (privacy::branch(b).into_owned(), Some(DiffSource::Branches { base: b.clone(), head: head.clone() }))).collect(),
            (Chip::Head, Some(Some(r))) => std::iter::once(("Working tree\tCommitted and uncommitted changes".into(), Some(DiffSource::Branches { base: base.clone(), head: None })))
                .chain(r.branches.iter().map(|b| (privacy::branch(b).into_owned(), Some(DiffSource::Branches { base: base.clone(), head: Some(b.clone()) }))))
                .collect(),
            (Chip::Commit, Some(Some(r))) => r.commits.iter().map(|c| (format!("{}  {}", c.0, inspect::short(&c.1, 60)), Some(DiffSource::Commit(c.0.clone())))).collect(),
        };
        if items.is_empty() {
            items.push(("No branches".into(), None));
        }
        let labels: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
        let size = ui.px(13.0);
        let widest = labels.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
        match ui.menu(&mut m.menu, m.anchor, false, widest.max(ui.px(160.0)) + ui.px(S32), &labels) {
            Some(i) => {
                m.menu.closing = true;
                if let (Some(source), Some(p)) = (items.swap_remove(i).1, self.panels.iter_mut().rev().find(|p| p.aim.as_deref() == Some(m.aim.as_str()))) {
                    if p.diff_source != source {
                        (p.diff_source, p.diff_file, p.scroll, p.file_t, p.finding) = (source, None, Scroll::default(), 0.0, false);
                        p.unfolded.clear();
                        p.texts.clear();
                    }
                }
            }
            None if !m.menu.closing && (ui.key(NamedKey::Escape) || (ui.input.pressed && !ui.input.cursor.is_some_and(|c| ui.over_ui(c)))) => m.menu.closing = true,
            None => {}
        }
        if !m.menu.done() {
            self.diff_menu = Some(m);
        }
    }
}
