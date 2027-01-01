use super::*;

pub(super) fn shrink(a: f32, b: f32, over: f32) -> f32 {
    let (hi, lo) = (a.max(b), a.min(b));
    if hi - over >= lo { hi - over } else { (hi + lo - over) * 0.5 }
}

pub(super) fn needing(store: &Store) -> Vec<(String, String)> {
    store
        .agents
        .iter()
        .filter(|a| a.parent.is_none())
        .filter_map(|a| {
            let why = match (a.status, &a.pending_permission) {
                (Status::NeedsPermission, Some(p)) => match p.tool.as_str() {
                    "ExitPlanMode" => "a plan to approve".to_string(),
                    "AskUserQuestion" | "Elicitation" => "a question".to_string(),
                    tool => format!("permission for {tool}"),
                },
                (Status::NeedsPermission, None) => "permission".to_string(),
                _ => return None,
            };
            let title = if a.title.is_empty() { crate::config::folder_shown(&a.home).unwrap_or_default() } else { privacy::agent(a).into_owned() };
            Some((a.id.clone(), format!("{title}: {why}")))
        })
        .collect()
}

pub(super) fn update_offer() -> Option<(String, bool)> {
    match crate::update::state() {
        crate::update::State::Found { version, .. } | crate::update::State::Ready(version) => Some((version, false)),
        crate::update::State::Downloading(version) => Some((version, true)),
        _ => None,
    }
}

pub(super) fn pins_row(pin: &str, row: &str) -> bool {
    pin == row || GROUPS.iter().any(|g| g.id == row && g.tabs.iter().any(|t| t.0 == pin))
}

pub(super) fn counts_tasks(id: &str) -> bool {
    id == "tasks" || id == GROUPS[MANAGE].id
}

impl Shell {
    pub(super) fn bar_menu(&self) -> Option<&Menu> {
        self.pick.as_ref().map(|p| &p.2).into_iter().chain(&self.speed).chain(&self.roles_menu).chain(&self.more).chain(self.sky.open_menu()).find(|m| !m.closing)
    }

    pub(super) fn keep_for_menu(&mut self, ui: &mut Ui) -> Option<(Vec<Key>, Option<(Vec2, bool, f32)>)> {
        if self.leaving() || self.palette.as_ref().is_some_and(|m| !m.closing) {
            return None;
        }
        let menu = self.bar_menu()?;
        let (sideways, pins) = (self.speed.is_some() || self.roles_menu.is_some(), !menu.pins.is_empty());
        let own = |k: &Key| match k {
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => sideways,
            Key::Text(t) => pins && t.eq_ignore_ascii_case("p"),
            k => matches!(k, Key::Named(NamedKey::Enter | NamedKey::Escape | NamedKey::ArrowUp | NamedKey::ArrowDown)),
        };
        let (keys, rest) = std::mem::take(&mut ui.input.keys).into_iter().partition(own);
        ui.input.keys = rest;
        let over = ui.input.cursor.filter(|c| menu.rect.contains(*c)).map(|c| {
            ui.input.cursor = None;
            (c, std::mem::take(&mut ui.input.pressed), std::mem::take(&mut ui.input.scroll))
        });
        Some((keys, over))
    }

    pub(super) fn more_items(&self, tasks: usize) -> Vec<(String, &'static str)> {
        let running = if tasks > 0 { format!(" · {} running", inspect::plural(tasks, "task")) } else { String::new() };
        let group = |g: usize, about: &str| (format!("{} {}\t{about}", GROUPS[g].icon, GROUPS[g].name), GROUPS[g].id);
        let check = match &update_offer() {
            Some((v, false)) if crate::update::ready() => format!("{EXPORT} Install Nova v{v}\tCloses Nova to install the update, then opens it again"),
            Some((v, false)) => format!("{EXPORT} Install Nova v{v}\tDownloads the update, then closes Nova to install it"),
            Some((v, true)) => format!("{EXPORT} Downloading Nova v{v}…\tNova closes to install the update when the download ends"),
            None if crate::update::busy() => format!("{REFRESH} Checking for updates…\tLooking on GitHub for a newer Nova"),
            None => format!("{REFRESH} Check for updates\tLooks on GitHub for a newer Nova; you have v{}", env!("CARGO_PKG_VERSION")),
        };
        vec![
            (format!("{} Session list\tEvery chat Nova knows: search, group, star and archive them · {}", super::super::sessions::TOGGLE, self.config.key("sessions")), "sessions"),
            group(LIBRARY, "Skills, plugins and connectors, the documents and pages your agents made, permission rules and Claude Code settings"),
            group(MANAGE, &format!("Background tasks, scheduled prompts, usage history, how busy the computer is, installation and your devices · {}{running}", crate::setup::lock(&self.setup).hint())),
            group(CODING, "Projects, the pull requests and issues your agents worked on, worktrees, workflows, memory, long-term notes, cloud sessions and older sessions to import"),
            (format!("{VIEW} Dashboard\tUsage, agents that need you, background tasks, scheduled prompts and more at a glance"), "dashboard"),
            (super::super::RULE.to_string(), ""),
            (format!("{} Release notes\tWhat changed in each version of Nova and of Claude Code", help::NOTES), "notes"),
            (check, "update"),
            (format!("{FEEDBACK} Send feedback\tOpens a new Nova issue on GitHub in your browser, with your Nova, OS and CLI versions filled in"), "feedback"),
            (format!("{MAX_WARNING} Report a bug\tShows your versions, settings and Nova's log with private details taken out, then opens a new issue on GitHub"), "report"),
            (format!("{} About Nova\tThe version you have, the licence, and links to the source, releases and privacy page", help::ABOUT), "about"),
        ]
    }

    pub(super) fn tab_items(&self, tasks: usize) -> Vec<(String, &'static str)> {
        let about = |id: &str| match id {
            "artifacts" => "Documents and claude.ai pages your agents made, newest first".to_string(),
            "skills" => "Your own skills, the project's and the ones plugins bring: create, find, share and remove them".into(),
            "plugins" => "Plugins, marketplaces and hooks: install, update and remove them".into(),
            "connectors" => "MCP servers and claude.ai connectors: add them, sign in and choose their tools".into(),
            "rules" => "Allow, ask and deny rules that every provider's requests are checked against before they reach you".into(),
            "claude" => "Permissions, environment variables and subagents in Claude Code's settings.json".into(),
            "history" => "Tokens by day and by project, and Claude Code's insights report".into(),
            "system" => "Processor, memory, disk and GPU use, and which chats and projects use them".into(),
            "setup" => format!("Setup: install, update and sign in to the Claude CLI · {}", crate::setup::lock(&self.setup).hint()),
            "import" => "Import previous sessions: pick older ones of every provider you have on to bring back into Nova, to read or continue them".into(),
            "devices" => "Your other computers, phones and simulators: which are on, and what is in them".into(),
            "memory" => "The CLAUDE.md files and auto memory Claude reads at the start of every chat".into(),
            "vault" => "Your long-term notes: search and read them, and decide what agents propose to keep".into(),
            "lessons" => "What Nova learned from your corrections and from what went wrong: accept, edit or remove it".into(),
            "tasks" => format!("The shells and agents your chats left running, with their output · {} · {}", if tasks > 0 { format!("{tasks} running") } else { "None running".into() }, self.config.key("tasks")),
            "schedules" => format!("Prompts that run on a timer, in one chat or a new one each time; add one with /schedule · {}", if self.config.schedules.is_empty() { "None scheduled".into() } else { format!("{} scheduled", self.config.schedules.len()) }),
            "cloud" => format!("Send a prompt to a new session on claude.ai/code that runs in Anthropic's cloud; teleport it here later · {}", self.config.key("cloud")),
            "projects" => "Folders with their own instructions, pinned files, memory, coordinator and threads".into(),
            "source" => "Pull requests and issues your agents made, commented on, viewed or merged on GitHub".into(),
            "worktrees" => "The extra git worktrees of your projects, with their branch, changes and chat: open or remove them".into(),
            _ => format!("Rules that pick the provider and model for review, design, security and other work · {}", workflows_card::count(&self.config)),
        };
        GROUPS.iter().flat_map(|g| g.tabs).map(|&(id, icon, name)| (format!("{icon} {name}\t{}", about(id)), id)).collect()
    }

    pub(super) fn more_run(&mut self, ui: &mut Ui, id: &str, target: Option<&Agent>) -> Option<Action> {
        if let Some(g) = GROUPS.iter().position(|g| g.id == id) {
            if let Some(p) = self.panels.last_mut().filter(|p| self.open && p.group().is_some_and(|at| at.0 == g)) {
                (p.closing, self.open) = (true, false);
                return None;
            }
            return self.more_run(ui, GROUPS[g].tabs[self.group_at[g]].0, target);
        }
        let folder = target.map(|a| a.folder.clone()).or(self.config.folder.clone());
        match (id, self.panels.last_mut().filter(|p| p.claude && self.open)) {
            ("claude", Some(p)) => (p.closing, self.open) = (true, false),
            ("claude", None) => self.open_claude(ui, folder, false),
            ("sessions", _) => {
                self.sessions.toggle(ui);
                self.focus.take_if(|_| self.sessions.open);
                self.sessions_top |= self.sessions.open;
            }
            ("rules", _) => self.toggle_rules(ui, folder),
            ("connectors", _) => self.toggle_connectors(ui, folder),
            ("artifacts", _) => self.toggle_artifacts(ui),
            ("skills", _) => self.toggle_skills(ui, folder, false),
            ("plugins", _) => self.toggle_skills(ui, folder, true),
            ("memory", _) => self.toggle_memory(ui, folder, target.is_some()),
            ("setup", _) => self.toggle_setup(ui),
            ("tasks", _) => self.toggle_tasks(ui),
            ("schedules", _) => self.toggle_schedules(ui),
            ("cloud", _) => self.cloud_prompt(ui),
            ("projects", _) => self.toggle_projects(ui),
            ("workflows", _) => self.toggle_workflows(ui),
            ("source", _) => self.toggle_source(ui),
            ("worktrees", _) => self.toggle_worktrees(ui),
            ("vault", _) => self.toggle_vault(ui),
            ("lessons", _) => self.toggle_lessons(ui),
            ("import", _) => self.importing.2 = true,
            ("devices", _) => self.toggle_devices(ui),
            ("history", _) => self.toggle_history(ui),
            ("system", _) => self.toggle_system(ui),
            ("notes", _) => self.toggle_notes(ui),
            ("dashboard", _) => self.toggle_dashboard(ui),
            ("update", _) => return Some(Action::Tray(TrayEvent::Update)),
            ("feedback", _) => self.feedback(ui, ""),
            ("report", _) => self.report(ui, ""),
            ("issue", _) => self.open_issue(ui, "", folder),
            ("about", _) => self.toggle_about(ui),
            _ => {}
        }
        None
    }

    pub(super) fn bar_keys(&mut self, ui: &mut Ui, stops: Vec<(String, Rect)>, target: Option<&Agent>) -> Option<String> {
        self.bar_stops = stops.iter().map(|s| s.0.clone()).collect();
        let last = stops.len() - 1;
        let f = self.focus.filter(|_| self.bar_menu().is_none())?;
        if ui.key(NamedKey::Escape) || ui.key(NamedKey::F6) {
            self.focus = None;
            return None;
        }
        let back = ui.input.mods.shift_key();
        let tab = ui.key(NamedKey::Tab);
        let mut f = f.min(last);
        if ui.key(NamedKey::ArrowLeft) || (tab && back) {
            f = f.saturating_sub(1);
        }
        if ui.key(NamedKey::ArrowRight) || (tab && !back) {
            f = (f + 1).min(last);
        }
        self.focus = Some(f);
        ui.focus(stops[f].1, ui.px(ROUND));
        let space = ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        if !(ui.key(NamedKey::Enter) || space) {
            return None;
        }
        let Some(&pick) = stops[f].0.strip_prefix("bar:").and_then(|k| PICKS.get(k.parse::<usize>().ok()?)) else { return Some(stops[f].0.clone()) };
        if !(target.is_some() && pick == Pick::Folder) {
            let index = match pick {
                Pick::Folder => 0,
                what => what.choices().iter().position(|m| m.1 == self.setting(what, target)).unwrap_or(0),
            };
            if pick == Pick::Model {
                crate::local::refresh();
            }
            self.pick = Some((pick, stops[f].1, Menu { sel: pick.row(index), ..Menu::default() }));
        }
        None
    }

    pub(super) fn next_needing(&mut self, ui: &mut Ui, needs: &[(String, String)]) {
        let open = self.panels.last().filter(|p| self.open && !p.closing).and_then(|p| p.aim.clone());
        let at = open.and_then(|id| needs.iter().position(|n| n.0 == id)).map_or(0, |i| (i + 1) % needs.len());
        if let Some(n) = needs.get(at) {
            self.open_aimed(ui, n.0.clone());
        }
    }

    pub(super) fn bar_menus(&mut self, ui: &mut Ui, target: Option<&Agent>, tasks: usize) -> Option<Action> {
        let mut action = None;
        let (speed, role, at, rolled) = self.bar_at;
        if let Some((kind, anchor, mut menu)) = self.pick.take() {
            let name = |p: &PathBuf| crate::config::folder_shown(p).unwrap_or_else(|| privacy::place(p));
            let hosts = self.config.remotes.iter().map(|h| format!("On {}…\t{}", privacy::server(&h.name), h.remote.shown()));
            let items: Vec<String> = match kind {
                Pick::Folder => {
                    let here = self.config.folder.as_ref();
                    let mark = |text: String, now: bool| if now { format!("{text} {CHECK}") } else { text };
                    let recent = self.config.recent.iter().map(|p| mark(name(p), Some(p) == here));
                    ["Choose folder…".to_string(), mark("No folder".to_string(), here.is_none())].into_iter().chain(recent).chain(hosts).collect()
                }
                other => {
                    let now = self.setting(other, target);
                    let now = now.trim_end_matches("[1m]");
                    let whys: Vec<Option<String>> = other.choices().iter().map(|c| self.locked_for(target, c.1).filter(|_| other == Pick::Model)).collect();
                    menu.locked = whys.iter().enumerate().filter(|w| w.1.is_some()).map(|(i, _)| other.row(i)).collect();
                    let mut rows: Vec<String> = other.choices().iter().zip(whys).map(|(c, why)| format!("{}{}{}{}", c.0, if c.1 == "max" { format!(" {MAX_WARNING}") } else { String::new() }, if c.1 == now { format!(" {CHECK}") } else { String::new() }, why.map_or(String::new(), |why| format!("\t{why}")))).collect();
                    if let Some(m) = other.makers() {
                        rows.insert(m, format!("{}{}", super::super::HEAD, crate::make::HEAD));
                    }
                    rows
                }
            };
            let size = ui.px(13.0);
            let widest = items.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
            let width = widest.clamp(ui.px(120.0), ui.px(320.0)) + ui.px(S32);
            let picked = ui.menu(&mut menu, anchor, true, width, &items);
            if items.get(menu.sel).is_some_and(|i| i.contains(MAX_WARNING)) && ui.hovered(menu.rect) {
                ui.hint(menu.rect, MAX_TIP);
            }
            if let Some(path) = menu.sel.checked_sub(2).and_then(|i| self.config.recent.get(i)).filter(|_| kind == Pick::Folder && ui.hovered(menu.rect)) {
                ui.hint(menu.rect, &privacy::place(path));
            }
            if let Some(i) = picked {
                match kind {
                    Pick::Folder if i == 0 => action = Some(Action::ChooseFolder),
                    Pick::Folder if i >= 2 + self.config.recent.len() => self.pick_remote(ui, i - 2 - self.config.recent.len()),
                    Pick::Folder => {
                        let folder = if i == 1 { None } else { self.config.recent.get(i - 2).cloned() };
                        self.config.set_folder(folder);
                        self.config.save();
                    }
                    other => action = self.choose(other, other.choices()[other.at(i)].1, target).or(action),
                }
                menu.closing = true;
            } else if !menu.closing && ui.key(NamedKey::Escape) {
                menu.closing = true;
            }
            if !menu.done() {
                self.pick = Some((kind, anchor, menu));
            }
        }
        if let Some(mut menu) = self.speed.take() {
            let worn = target.and_then(|a| {
                let chat = a.parent.as_ref().unwrap_or(&a.id);
                Some((chat.clone(), WORK_MODES.iter().position(|w| self.moded.get(chat).is_some_and(|m| m == w.1))?))
            });
            let on = |i: usize| Some(self.config.mode_on() == Some(i) || worn.as_ref().is_some_and(|w| w.1 == i));
            let items = [
                (MODE_ICONS[0], "Fast mode", "New Claude chats answer sooner on models that have a fast mode, at its higher price.", on(0)),
                (MODE_ICONS[1], "Persistent mode", "New Codex chats keep working on one task for up to 24 hours, on models that offer it: GPT-6.3 Astra with Codex 0.177.3 or newer.", on(1)),
                (MODE_ICONS[2], "Eco mode", "New chats use fewer tokens through smaller reads, fewer steps and shorter replies. Keeps your effort setting.", on(2)),
                (MODE_ICONS[3], "Feather mode", "New chats save the most tokens by also running at low effort. Good for clear tasks; plans, audits and hard problems can miss more.", on(3)),
                (MODE_ICONS[4], "Ultracode", ULTRA_TIP, on(4)),
            ];
            match icon_menu(ui, &mut menu, speed, &items) {
                Some(i) if worn.as_ref().is_some_and(|w| w.1 == i) => {
                    action = worn.map(|w| Action::Unmode(w.0));
                    if self.config.mode_on() == Some(i) {
                        self.config.set_mode("");
                        self.config.save();
                    }
                }
                Some(picked) => {
                    self.config.pick_mode(picked);
                    self.config.save();
                    if self.config.ultracode {
                        (self.notice_ok, self.notice, menu.closing) = (true, Some(ULTRA_WARN.into()), true);
                    }
                }
                None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, speed)) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                self.speed = Some(menu);
            }
        }
        action = self.role_menu(ui, role).or(action);
        if let Some(mut menu) = self.more.take() {
            let more = self.more_items(ui.count_n("menu:tasks", tasks));
            menu.badge = more.iter().position(|m| m.1 == GROUPS[MANAGE].id).filter(|_| tasks > 0).map(|k| (k, rolled));
            menu.pins = more.iter().filter(|_| !self.in_vault()).map(|m| (!m.1.is_empty()).then(|| self.config.bar_pins.iter().any(|p| pins_row(p, m.1)))).collect();
            let (items, ids): (Vec<String>, Vec<&str>) = more.into_iter().unzip();
            let picked = ui.menu(&mut menu, at, true, ui.px(160.0), &items);
            if let Some(i) = menu.pin {
                let had = self.config.bar_pins.len();
                self.config.bar_pins.retain(|p| !pins_row(p, ids[i]));
                if self.config.bar_pins.len() == had {
                    self.config.bar_pins.push(ids[i].into());
                }
                self.config.save();
            }
            match picked {
                Some(picked) => {
                    menu.closing = true;
                    action = self.more_run(ui, ids[picked], target).or(action);
                }
                None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, at)) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                self.more = Some(menu);
            }
        }
        action
    }

    pub(in crate::ui) fn gear_button(&self, ui: &mut Ui, at: Rect) -> bool {
        let clicked = ui.round_button(at, at.h * 0.5);
        ui.press_icon("bar:settings", at, GEAR, ui.px(13.0), if self.shows("settings") { TEXT } else { DIM });
        let tip = format!("Settings ({})", self.config.key("settings"));
        ui.hint(at, &tip);
        ui.describe("settings", Role::Button, tip, at);
        clicked
    }

    pub(in crate::ui) fn more_button(&self, ui: &mut Ui, at: Rect, tasks: usize, rolled: usize) -> bool {
        let clicked = ui.round_button(at, at.h * 0.5);
        let open = self.more.as_ref().is_some_and(|m| !m.closing);
        ui.press_icon("bar:more", at, MENU, ui.px(13.0), if tasks > 0 || open { TEXT } else { DIM });
        if tasks > 0 {
            task_badge(ui, rolled, MENU, at);
        }
        let tip = match tasks {
            0 => "More: session list, library, setup, manage, code, dashboard, usage history, system, release notes, updates, feedback, bug reports and about".to_string(),
            n => format!("More ({} running)", inspect::plural(n, "background task")),
        };
        if !open {
            ui.hint(at, &tip);
        }
        ui.describe("more", Role::Button, tip, at);
        clicked
    }

    pub(in crate::ui) fn more_flip(&mut self) {
        match &mut self.more {
            Some(m) => m.closing = !m.closing,
            None => self.more = Some(Menu { right: true, tips: true, rows: 14, ..Menu::default() }),
        }
    }

    pub(super) fn bar(&mut self, ui: &mut Ui, (usage, limits, names): (Option<Usage>, &BTreeMap<String, Limits>, &BTreeMap<String, String>), now: u64, (target, ran, mute): (Option<&Agent>, Option<(String, String)>, bool), signed_out: bool, tasks: usize, needs: &[(String, String)]) -> Option<Action> {
        let away = bezier(EASE, self.sky.t);
        if away >= 0.5 {
            return self.vault_bar(ui, away, target, tasks);
        }
        let (size, h, pad, gap) = (ui.px(13.0), ui.px(ROW_HEAD), ui.px(S8), ui.px(S4));
        let (mut sets, mut ends) = rolled_sets(ui, "ring", &self.config.providers, (usage, limits, names), now);
        for i in 0..sets.len() {
            let id = sets[i].0;
            let key = format!("{id}:{}", names.get(id).map_or("", String::as_str));
            if let Some(said) = self.pace.of(&key, usage.filter(|_| id == "claude"), limits.get(id), now) {
                [&mut sets[i], &mut ends[i]].into_iter().for_each(|s| s.3 = format!("{}\n{said}", s.3));
            }
        }
        for (shown, end) in sets.iter().zip(&ends).flat_map(|(a, b)| a.3.lines().zip(b.3.lines())) {
            ui.settles(&spoken(shown), &spoken(end));
        }
        let cycle = self.config.usage_rings == "cycle" && sets.len() > 1;
        let shown = sets.iter().position(|s| s.0 == self.config.rings_shown).unwrap_or(0);
        let drawn = if cycle { &sets[shown..=shown] } else { &sets[..] };
        let next = cycle.then(|| next_ring(&sets, shown));
        if !drawn.iter().any(|s| s.0 == self.usage_at) {
            self.usage_at = drawn[0].0;
        }
        let folder = target.map(|a| Some(a.home.clone())).unwrap_or(self.config.folder.clone());
        let folder = folder.as_deref().and_then(crate::config::folder_shown);
        let current = |what: Pick| {
            let id = self.setting(what, target);
            let shown = match what {
                _ if id.is_empty() => "–".to_string(),
                Pick::Model => model_label(&id),
                _ => label(what.choices(), &id),
            };
            let base = id.trim_end_matches("[1m]");
            (what, shown, what.choices().iter().position(|c| c.1 == base).unwrap_or(0))
        };
        let whose = if target.is_some() { "of this agent" } else { "for new agents" };
        let locked = if target.is_some() { DIM } else { TEXT };
        let segments = [(Pick::Folder, folder.unwrap_or("none".into()), 0), current(Pick::Model), current(Pick::Effort), current(Pick::Mode)];
        let icon = ui.measure(FOLDER_ICON, size, Font::Icon) + ui.px(S8);
        let gear_w = ui.measure(GEAR, size, Font::Icon) + pad * 2.0;
        let update = update_offer();
        let marks: Vec<f32> = drawn.iter().map(|s| if sets.len() > 1 && s.0 != "claude" && self.config.usage_letters { ui.px(9.0) } else { 0.0 }).collect();
        let extras = (2 + drawn.len() + update.is_some() as usize + signed_out as usize) as f32 * (gear_w + gap) + marks.iter().sum::<f32>();
        let texts: Vec<f32> = segments.iter().map(|s| ui.measure(&s.1, size, Font::Label)).collect();
        let seat = self.console() && self.pane.as_ref().is_some_and(|id| id != FRESH && self.berths.contains_key(id));
        let pane = seat && self.veil < 0.5;
        self.compose &= pane;
        let tail = gear_w + if mute { gap } else { ui.px(38.0) };
        let tail_t = bezier(EASE, ui.transition("bar:compose", pane, BASE));
        let k = bezier(EASE, ui.transition("bar:field", pane && self.compose, BASE));
        let room = ui.size.x - ui.px(36.0) - (texts.iter().sum::<f32>() + icon + pad * 8.0 + gear_w * 2.0 + gap * (segments.len() + 3) as f32) - if pane { tail } else { 0.0 };
        let count = ui.count_n("bar:needs", needs.len()).to_string();
        let pill_w = ui.measure(NEEDS, size, Font::Icon) + ui.measure(&count, size, Font::Label) + ui.px(S8) + pad * 2.0;
        let pill_w = if !needs.is_empty() && extras + pill_w + gap <= room { pill_w } else { 0.0 };
        let extras = extras + if pill_w > 0.0 { pill_w + gap } else { 0.0 };
        let (step, least) = (gear_w + gap, ui.px(56.0));
        let spare = room - extras + texts[..2].iter().map(|w| (w - least).max(0.0)).sum::<f32>();
        let mut pins: Vec<(String, &'static str)> = if self.config.bar_pins.is_empty() && self.bar_slots.is_empty() { Vec::new() } else { self.more_items(tasks).into_iter().chain(self.tab_items(tasks)).collect() };
        let mut drawn_pins = pins.clone();
        pins.retain(|m| self.config.bar_pins.iter().any(|p| p == m.1));
        pins.sort_by_key(|m| self.config.bar_pins.iter().position(|p| p == m.1));
        pins.truncate((spare / step).max(0.0) as usize);
        let dt = ui.motion_dt();
        let fresh = self.bar_w[4].get() == 0.0;
        for (_, id) in &pins {
            if !self.bar_slots.iter().any(|s| s.0 == *id) {
                self.bar_slots.push((id, Glide::new(fresh as u8 as f32)));
            }
        }
        self.bar_slots.retain_mut(|(id, g)| g.toward(pins.iter().any(|p| p.1 == *id) as u8 as f32, dt) > 0.0 || pins.iter().any(|p| p.1 == *id));
        if self.bar_slots.len() == pins.len() {
            self.bar_slots.sort_by_key(|s| pins.iter().position(|p| p.1 == s.0));
        }
        drawn_pins.retain(|m| self.bar_slots.iter().any(|s| s.0 == m.1));
        drawn_pins.sort_by_key(|m| self.bar_slots.iter().position(|s| s.0 == m.1));
        let slots: f32 = self.bar_slots.iter().map(|s| s.1.get() * step).sum();
        let settled = extras;
        let extras = extras + pins.len() as f32 * step;
        let small = ui.px(12.0);
        let numbers: Vec<Option<RingNumber>> = drawn
            .iter()
            .map(|s| {
                let pct = (s.2.iter().map(|w| w.used).fold(0.0, f64::max) * 100.0).round();
                (self.config.usage_numbers && pct > 60.0).then(|| {
                    let text = format!("{pct:.0}%");
                    let w = ui.measure(&text, small, Font::Label) + ui.px(4.0);
                    (text, usage_color(pct / 100.0), w)
                })
            })
            .collect();
        let numbers: Vec<Option<RingNumber>> = if extras + numbers.iter().flatten().map(|n| n.2).sum::<f32>() <= room { numbers } else { vec![None; drawn.len()] };
        let settled = settled + numbers.iter().flatten().map(|n| n.2).sum::<f32>();
        let extras = extras + numbers.iter().flatten().map(|n| n.2).sum::<f32>();
        let over = extras - room;
        let cap = shrink(texts[0], texts[1], over);
        let shown: Vec<String> = segments.iter().enumerate().map(|(i, s)| if i < 2 && over > 0.0 { ui.fit(&s.1, size, Font::Label, cap) } else { s.1.clone() }).collect();
        let widths: Vec<f32> = segments
            .iter()
            .zip(&shown)
            .map(|((pick, _, _), text)| ui.measure(text, size, Font::Label) + pad * 2.0 + if *pick == Pick::Folder { icon } else { 0.0 })
            .collect();
        let glide = |g: &mut Glide, to: f32| {
            if g.get() == 0.0 {
                *g = Glide::new(to);
            }
            g.toward(to, dt).round()
        };
        let widths: Vec<f32> = widths.into_iter().zip(&mut self.bar_w).map(|(w, g)| glide(g, w)).collect();
        let extra = glide(&mut self.bar_w[4], settled) + slots.round();
        let total = widths.iter().sum::<f32>() + gear_w * 2.0 + extra + gap * (segments.len() + 3) as f32 + (tail * tail_t).round();
        self.bar_total = total;
        let bar = Rect::new(((self.span - total) * 0.5).min(ui.size.x - total - ui.px(8.0)).max(ui.px(8.0)).round(), ui.size.y - h - ui.px(S16), total, h);
        ui.floor = bar.y;
        let tall = self.field_h.max(h);
        let goal = self.main.filter(|_| seat || tail_t > 0.0).map(|m| {
            let [x, w] = self.lane.unwrap_or([m.x, m.w]);
            let wide = w.min(ui.px(inspect::READING + (S24 - CARD_GLASS) * 2.0));
            Rect::new((x + (w - wide) * 0.5).round(), bar.y + h - tall, wide, tall)
        });
        let shape = goal.map_or(bar, |to| {
            let r = bar.toward(&to, k);
            Rect::new(r.x.round(), r.y.round(), r.w.round(), r.h.round())
        });
        self.field = goal.map(|to| (shape, to, k));
        let shape = if away > 0.0 { shape.toward(&self.vault_pill(ui), away) } else { shape };
        ui.lens(shape, h * 0.5, 1.0);
        if ui.flat > 0.0 {
            let [r, g, b] = super::super::TILE;
            ui.fill(shape, h * 0.5, [r, g, b, ui.flat]);
            ui.outline(shape, h * 0.5, veil(super::super::PILL_EDGE, ui.flat));
        }
        let mut action = None;
        self.bar_mark = ui.access.len();
        let bar = Rect { x: bar.x - (ui.px(16.0) * k).round(), ..bar };
        ui.alpha *= (1.0 - k) * (1.0 - k) * (1.0 - away * 2.0);
        if k > 0.5 || away > 0.0 {
            ui.input.cursor = None;
        }
        if tail_t > 0.0 {
            let spot = Rect::new(bar.x + bar.w - tail, bar.y + gap, gear_w, h - gap * 2.0);
            let faded = ui.alpha;
            ui.alpha *= tail_t;
            let draft = self.panels.iter().any(|p| p.spot().is_some() && p.spot() == self.pane.as_deref() && !(ui.inputs[p.input].text().is_empty() && p.bare()));
            if ui.round_button(spot, spot.h * 0.5) && pane {
                self.compose = true;
                if let Some(i) = self.panels.iter().position(|p| p.spot().is_some() && p.spot() == self.pane.as_deref()) {
                    let top = self.panels.remove(i);
                    self.panels.push(top);
                    self.open = true;
                }
            }
            ui.press_icon("bar:compose", spot, COMPOSE, size, if draft { TEXT } else { DIM });
            if draft {
                ui.text(DOT, Vec2::new(spot.x + spot.w - ui.px(13.0), spot.y + ui.px(5.0)), ui.px(7.0), super::super::AMBER, Font::Icon, None);
            }
            let tip = if draft { "Message this chat: your draft is kept. Click, or just type" } else { "Message this chat: click, or just start typing" };
            ui.hint(spot, tip);
            ui.describe("compose", Role::Button, tip, spot);
            ui.alpha = faded;
        }
        let list = Rect::new(bar.x + gap, bar.y + gap, gear_w, h - gap * 2.0);
        let round = list.h * 0.5;
        let gear_clicked = self.gear_button(ui, list);
        let rings = Rect { x: list.x + gear_w + gap, w: drawn.len() as f32 * (gear_w + gap) - gap + marks.iter().sum::<f32>() + numbers.iter().flatten().map(|n| n.2).sum::<f32>(), ..list };
        let (mut x, mut spots) = (rings.x, Vec::new());
        for (k, (set, mark)) in drawn.iter().zip(&marks).enumerate() {
            let at = Rect { x, w: gear_w + mark + numbers[k].as_ref().map_or(0.0, |n| n.2), ..rings };
            if ui.hovered(at) && !self.usage_open {
                self.usage_at = set.0;
            }
            if ui.round_button(at, round) {
                self.ring_click(set.0, next, ui.input.mods.shift_key());
            }
            spots.push(at.x);
            let squeeze = ui.squeeze(&format!("bar:ring:{}", set.0), at);
            usage_rings(ui, set, (k == 0, *mark, cycle, squeeze), numbers[k].as_ref(), at);
            x += at.w + gap;
        }
        let mut segs = [Rect::default(); 4];
        for (i, (((kind, text, index), w), fitted)) in segments.into_iter().zip(widths).zip(shown).enumerate() {
            let seg = Rect::new(x, bar.y + gap, w, h - gap * 2.0);
            let mut tx = seg.x + pad;
            let name = ["Folder", "Model", "Effort", "Permission mode"][i];
            segs[i] = seg;
            ui.describe(format!("bar:{i}"), Role::Button, format!("{name} {whose}: {text}"), seg);
            let fixed = target.is_some() && kind == Pick::Folder;
            if !fixed && ui.round_button(seg, round) {
                match &mut self.pick {
                    Some(p) if p.0 == kind => p.2.closing = !p.2.closing,
                    _ => {
                        if kind == Pick::Model {
                            crate::local::refresh();
                        }
                        self.pick = Some((kind, seg, Menu { sel: kind.row(index), ..Menu::default() }));
                    }
                }
            }
            let hotkey = match kind {
                Pick::Folder if fixed => String::new(),
                Pick::Folder => format!(" ({})", self.config.key("folder")),
                Pick::Model => format!(" ({})", self.config.key("model")),
                Pick::Effort => format!(" ({})", self.config.key("effort")),
                Pick::Mode => format!(" ({})", self.config.key("mode")),
            };
            if !self.pick.as_ref().is_some_and(|p| p.0 == kind && !p.2.closing) {
                let full = if fitted == text { String::new() } else { format!(": {text}") };
                ui.hint(seg, &format!("{name} {whose}{hotkey}{full}"));
            }
            if kind == Pick::Folder {
                ui.text_in(FOLDER_ICON, Rect { x: tx, ..seg }, size, DIM, Font::Icon, None);
                tx += icon;
            }
            ui.text_in(&fitted, Rect { x: tx, ..seg }, size, if kind == Pick::Folder { locked } else { TEXT }, Font::Label, Some(Rect { w: seg.w - pad, ..seg }));
            x += w + gap;
        }
        let speed = Rect::new(x, bar.y + gap, gear_w, h - gap * 2.0);
        let speed_clicked = ui.round_button(speed, round);
        let ran = ran.filter(|_| self.speed.is_none());
        let picked = ran.as_ref().map_or_else(|| self.config.mode_on(), |m| WORK_MODES.iter().position(|w| w.1 == m.0));
        let last = WORK_MODES.iter().position(|m| m.1 == self.config.last_mode);
        let (on, lit) = (picked.map(|i| WORK_MODES[i].1), picked.is_some());
        let tone = if lit { super::super::LIT } else if self.speed.is_some() { TEXT } else { DIM };
        ui.press_icon("bar:speed", speed, picked.or(last).map_or(BOLT, |i| MODE_ICONS[i]), size, tone);
        let tip = match (&ran, on) {
            (Some(_), Some(crate::modes::ULTRACODE)) => "This chat is in ultracode. Click to turn it off, or to pick a mode for new agents".to_string(),
            (Some(_), Some(on)) => format!("This chat is in {on} mode. Click to turn it off, or to pick one for new agents"),
            (Some(_), None) => "This chat is in no mode. Click to pick one for new agents".to_string(),
            (None, Some(on)) => format!("New agents start in {on} mode"),
            (None, None) => "Fast, persistent, eco, feather or ultracode mode for new agents: all off".to_string(),
        };
        if self.speed.is_none() {
            ui.hint(speed, &tip);
        }
        ui.describe("speed", Role::Button, tip, speed);
        let role = Rect { x: speed.x + gear_w + gap, ..speed };
        let role_clicked = self.role_button(ui, role, (size, round));
        let mut stops: Vec<(String, Rect)> = [("settings", list), ("usage:rings", rings), ("bar:0", segs[0]), ("bar:1", segs[1]), ("bar:2", segs[2]), ("bar:3", segs[3]), ("speed", speed), ("role", role)].map(|s| (s.0.to_string(), s.1)).into();
        let mut at = Rect { x: role.x + gear_w + gap, ..role };
        let rolled = ui.count_n("bar:tasks", tasks);
        let mut pinned = None;
        let faded = ui.alpha;
        for (text, id) in &drawn_pins {
            let t = self.bar_slots.iter().find(|s| s.0 == *id).map_or(1.0, |s| s.1.get());
            let spot = Rect { w: gear_w * t, ..at };
            at.x += step * t;
            ui.alpha = faded * t * t;
            let (name, about) = text.split_once('\t').unwrap_or((text, ""));
            let (icon, name) = name.split_once(' ').unwrap_or((name, ""));
            let (key, busy) = (format!("pinned:{id}"), counts_tasks(id) && tasks > 0);
            let live = pins.iter().any(|p| p.1 == *id);
            if live && ui.round_button(spot, spot.w.min(spot.h) * 0.5) {
                pinned = Some(*id);
            }
            ui.press_icon(&format!("bar:{key}"), spot, icon, size, if busy || self.shows(id) { TEXT } else { DIM });
            if busy {
                task_badge(ui, rolled, icon, spot);
            }
            if live {
                ui.hint(spot, &format!("{name}\n{about}"));
                ui.describe(key.clone(), Role::Button, format!("{name}, {about}"), spot);
                stops.push((key, spot));
            }
        }
        ui.alpha = faded;
        at.x = at.x.round();
        let pill = Rect { x: at.x + gear_w + gap, w: pill_w, ..at };
        let more_clicked = self.more_button(ui, at, if pins.iter().any(|p| counts_tasks(p.1)) { 0 } else { tasks }, rolled);
        let mut jump = false;
        if pill_w > 0.0 {
            ui.alpha = faded * ((bar.x + bar.w - pill.x) / (pill_w + gap)).clamp(0.0, 1.0);
            jump = ui.round_button(pill, round);
            let icon_w = ui.measure(NEEDS, size, Font::Icon);
            ui.text_in(NEEDS, Rect { x: pill.x + pad, ..pill }, size, TEXT, Font::Icon, None);
            ui.text_in(&count, Rect { x: pill.x + pad + icon_w + ui.px(S8), ..pill }, size, TEXT, Font::Label, None);
            let key = self.config.key("needs");
            let list = needs.iter().take(8).map(|n| n.1.as_str()).collect::<Vec<_>>().join("\n");
            let rest = if needs.len() > 8 { format!("\nand {} more", needs.len() - 8) } else { String::new() };
            ui.hint(pill, &format!("{} need you ({key}, or click, opens the next)\n{list}{rest}", inspect::plural(needs.len(), "agent")));
            ui.alpha = faded;
            ui.describe("needs", Role::Button, format!("Needs you: {}, {key} opens the next", needs.iter().map(|n| n.1.as_str()).collect::<Vec<_>>().join(", ")), pill);
        }
        let over = ui.hovered(rings);
        self.usage_quiet = over && !cycle && (self.usage_quiet || ui.input.pressed);
        let rested = ui.transition("usage:hover", over && !self.usage_quiet, super::super::HINT_DELAY) >= 1.0;
        let showing = self.usage_open || rested;
        let open = ui.transition("usage", showing, if showing { BASE } else { FAST });
        if open > 0.0 {
            let own = drawn.iter().position(|s| s.0 == self.usage_at).unwrap_or(0);
            let (text, pad) = ([drawn[own].3.as_str()].into_iter().chain(cycle.then_some(CYCLE_TIP)).collect::<Vec<_>>().join("\n"), ui.px(12.0));
            let (extent, end) = (ui.columns(&text, None, size, None), ui.columns(&ends.iter().find(|s| s.0 == drawn[own].0).map_or(String::new(), |s| s.3.clone()), None, size, None));
            let (w, full) = (extent.x.max(end.x) + pad * 2.0, extent.y + pad * 2.0);
            let h = (full * bezier(EASE, open)).round();
            let top = rings.y - ui.px(8.0) - full;
            let r = Rect::new(spots[own].min(ui.size.x - w - pad), top + full - h, w, h);
            if h >= 2.0 {
                self.usage_card = Some((r, text.clone(), Vec2::new(r.x + pad, top + pad), open));
            }
            if showing {
                ui.describe("usage-details", Role::Dialog, spoken(&text), r);
            }
            if self.usage_open {
                if ui.key(NamedKey::Escape) || (ui.input.pressed && !ui.input.cursor.is_some_and(|c| r.contains(c) || rings.contains(c))) {
                    self.usage_open = false;
                }
            }
        }
        stops.push(("more".into(), at));
        if pill_w > 0.0 {
            stops.push(("needs".into(), pill));
        }
        let keyed = self.bar_keys(ui, stops, target);
        let keyed = keyed.as_deref();
        if gear_clicked || keyed == Some("settings") {
            self.toggle_settings(ui);
        }
        if let Some(id) = pinned.or_else(|| pins.iter().map(|p| p.1).find(|id| keyed.and_then(|k| k.strip_prefix("pinned:")) == Some(id))) {
            action = self.more_run(ui, id, target).or(action);
        }
        match keyed {
            Some("usage:rings") => {
                let after = drawn.iter().position(|s| s.0 == self.usage_at).filter(|_| self.usage_open).map_or(0, |k| k + 1);
                self.ring_click(drawn.get(after).map_or(self.usage_at, |s| s.0), next, ui.input.mods.shift_key());
            }
            _ => {}
        }
        if speed_clicked || keyed == Some("speed") {
            match &mut self.speed {
                Some(m) => m.closing = !m.closing,
                None => self.speed = Some(Menu { tips: true, ..Menu::default() }),
            }
        }
        if role_clicked || keyed == Some("role") {
            self.role_flip();
        }
        if jump || keyed == Some("needs") {
            self.next_needing(ui, needs);
        }
        if more_clicked || keyed == Some("more") {
            self.more_flip();
        }
        self.bar_at = (speed, role, at, rolled);
        at.x += gear_w + gap;
        if pill_w > 0.0 {
            at.x += pill_w + gap;
        }
        let fits = |at: Rect| at.x + gear_w <= bar.x + bar.w - (tail * tail_t).round();
        if signed_out && fits(at) {
            if ui.round_button(at, round) {
                action = Some(Action::Slash(None, "login".into(), String::new()));
            }
            ui.press_icon("bar:login", at, LOGIN, size, super::super::AMBER);
            let tip = "Signed out of Claude: sign in again";
            ui.hint(at, tip);
            ui.describe("login", Role::Button, tip, at);
            at.x += gear_w + gap;
        }
        let Some((version, downloading)) = update.filter(|_| fits(at)) else { return action };
        let clicked = !downloading && ui.round_button(at, round);
        let squeeze = if downloading { 1.0 } else { ui.squeeze("bar:update", at) };
        ui.morph("update", (EXPORT, TEXT), (inspect::status_icon(crate::agents::Status::Working), DIM), downloading, at, size * squeeze);
        let tip = if downloading { format!("Downloading Nova v{version}…") } else { format!("Install Nova v{version}") };
        ui.hint(at, &tip);
        ui.describe("update", Role::Button, tip, at);
        clicked.then_some(Action::Tray(TrayEvent::Update)).or(action)
    }
}
