use super::*;

pub(super) const REGISTRY: &str = "https://registry.modelcontextprotocol.io/v0/servers?limit=20&version=latest&search=";
/// Remote servers whose URL and add command were checked against their own docs: name, what it reaches, URL, extra flags, a page to open instead of adding.
pub(super) const KNOWN: [(&str, &str, &str, &[&str], Option<&str>); 8] = [
    ("GitHub", "Needs a personal access token: see GitHub's guide", "https://api.githubcopilot.com/mcp", &[], Some("https://github.com/github/github-mcp-server/blob/main/docs/installation-guides/install-claude.md")),
    ("Slack", "Channels, messages and search", "https://mcp.slack.com/mcp", &["--client-id", "1601185624273.8899143856786", "--callback-port", "3118"], None),
    ("Notion", "Pages and databases", "https://mcp.notion.com/mcp", &[], None),
    ("Linear", "Issues, projects and cycles", "https://mcp.linear.app/mcp", &[], None),
    ("Sentry", "Errors and performance issues", "https://mcp.sentry.dev/mcp", &[], None),
    ("Gmail", "Turned on at claude.ai", "https://gmailmcp.googleapis.com/mcp/v1", &[], Some(CLAUDE_CONNECTORS)),
    ("Google Drive", "Turned on at claude.ai", "https://drivemcp.googleapis.com/mcp/v1", &[], Some(CLAUDE_CONNECTORS)),
    ("Google Calendar", "Turned on at claude.ai", "https://calendarmcp.googleapis.com/mcp/v1", &[], Some(CLAUDE_CONNECTORS)),
];

pub(super) fn known_id(k: usize) -> String {
    KNOWN[k].0.to_lowercase().replace(' ', "-")
}

pub(super) fn has_known(list: &[crate::agents::settings::Server], k: usize) -> bool {
    list.iter().any(|s| s.target.trim_end_matches('/') == KNOWN[k].2 || s.name == known_id(k) || s.name == format!("claude.ai {}", KNOWN[k].0))
}

pub(super) fn known_word(k: usize) -> &'static str {
    match KNOWN[k].4 {
        Some(CLAUDE_CONNECTORS) => "Open claude.ai",
        Some(_) => "Guide",
        None => "Add",
    }
}

pub(super) fn known_tip(k: usize) -> String {
    KNOWN[k].4.map_or("Adds it for every folder; sign in once it is listed under Active".into(), |page| format!("Opens {page}"))
}

pub(super) fn connector_field(ui: &mut Ui, input: usize, (area, r, view): (Rect, Rect, Rect), focused: bool, ghost: &str, (key, what): (&str, &str)) {
    let size = ui.px(13.0);
    let h = (size * LINE).round();
    let field = Rect::new(area.x, r.y + ((r.h - h) * 0.5).round(), area.w, h);
    let text = ui.inputs[input].text();
    if text.is_empty() {
        ui.text_in(ghost, Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(view));
    }
    ui.describe(key, Role::TextInput, what, r.intersect(&view));
    let node = ui.access.len() - 1;
    ui.access[node].value = Some(ui.spoken(input));
    if focused {
        ui.input_field(input, field, size);
    } else {
        ui.input_text(input, field, size);
    }
}

impl Shell {
    pub fn toggle_connectors(&mut self, ui: &mut Ui, folder: Option<PathBuf>) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.connectors && self.open) {
            (p.closing, self.open) = (true, false);
            return;
        }
        self.focus_on(ui, "", Panel { connectors: true, ..Panel::default() });
        if let Some(p) = self.panels.last_mut() {
            p.folder = folder.clone();
        }
        self.load_connectors(folder);
    }

    pub(super) fn load_connectors(&mut self, folder: Option<PathBuf>) {
        let demo = self.repos.demo.is_some();
        {
            let mut c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
            if c.folder != folder || demo {
                (c.folder, c.servers, c.failed) = (folder.clone(), demo.then(|| Ok(crate::agents::demo::servers())), HashMap::new());
                (c.tools, c.rules) = (None, Default::default());
            }
            (c.open, c.logs) = (None, None);
        }
        self.mcp_job(folder, None, |_| Ok(()));
    }

    /// Runs `job` with the agent environment on a thread, then lists the servers again; `task` is the row's name, what it shows meanwhile and the notice once done.
    pub(super) fn mcp_job(&mut self, folder: Option<PathBuf>, task: Option<(String, &'static str, String)>, job: impl FnOnce(&[(String, String)]) -> Result<(), String> + Send + 'static) {
        if self.repos.demo.is_some() {
            if task.is_some() {
                (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
            }
            return;
        }
        let (hub, ran, env) = (self.connectors.clone(), self.ran.clone(), self.config.agent_env());
        if let Some((name, doing, _)) = &task {
            hub.lock().unwrap_or_else(|e| e.into_inner()).busy.insert(name.clone(), doing);
        }
        std::thread::spawn(move || {
            use crate::agents::{settings, slash};
            let done = job(&env);
            let user = env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v));
            let listed = slash::cli(&["mcp".into(), "list".into()], folder.as_deref(), &env).map(|out| settings::mcp_list(&out, folder.as_deref(), user.as_deref()));
            let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((name, _, said)) = task {
                c.busy.remove(&name);
                match &done {
                    Ok(()) => c.failed.remove(&name),
                    Err(e) => c.failed.insert(name, e.clone()),
                };
                ran.lock().unwrap_or_else(|e| e.into_inner()).push(done.map(|()| said));
            }
            if c.folder == folder {
                c.servers = Some(listed);
            }
        });
    }

    /// Signs in to an MCP server with no console window; the browser opens and the row shows the outcome.
    pub fn mcp_login(&mut self, name: &str, folder: Option<PathBuf>) {
        let (server, here) = (name.to_string(), folder.clone());
        (self.notice_ok, self.notice) = (true, Some(format!("Signing in to {name} in your browser…")));
        self.mcp_job(folder, Some((name.into(), "Signing in…", format!("Signed in to {name}"))), move |env| crate::agents::slash::mcp_login(&server, here.as_deref(), env));
    }

    pub(super) fn mcp_toggle(&mut self, name: &str, on: bool, folder: Option<PathBuf>) {
        let (server, here) = (name.to_string(), folder.clone());
        let said = format!("Turned {name} {} in this folder", if on { "on" } else { "off" });
        self.mcp_job(folder, Some((name.into(), if on { "Turning on…" } else { "Turning off…" }, said)), move |env| {
            let ask = serde_json::json!({"subtype": "mcp_toggle", "serverName": server, "enabled": on});
            let reply = crate::agents::driver::fresh(here.as_deref(), env, &crate::agents::driver::uuid(), &[serde_json::json!({"subtype": "initialize"}), ask]).ok_or("claude did not answer")?;
            // turning on reconnects it, and a server that wants a sign-in reports that as an error although it was turned on
            match reply["response"]["error"].as_str().filter(|e| reply["response"]["subtype"] == "error" && !e.starts_with("Server status")) {
                Some(e) => Err(e.to_string()),
                None => Ok(()),
            }
        });
    }

    pub(super) fn mcp_cli(&mut self, name: &str, args: Vec<String>, doing: &'static str, said: String, folder: Option<PathBuf>) {
        let here = folder.clone();
        self.mcp_job(folder, Some((name.into(), doing, said)), move |env| crate::agents::slash::cli(&args, here.as_deref(), env).map(drop));
    }

    pub(super) fn mcp_open(&mut self, name: Option<String>, folder: Option<PathBuf>) {
        use crate::agents::{demo, mcp};
        let (hub, env) = (self.connectors.clone(), self.config.agent_env());
        let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
        c.open = name;
        if c.open.is_none() || c.looking {
            return;
        }
        let user = mcp::config_dir(&env);
        let far = folder.as_deref().is_some_and(|f| crate::remote::split(f).is_some());
        match (self.repos.demo.is_some(), c.tools.is_some()) {
            (true, _) => (c.tools, c.rules) = (Some(Ok(demo::mcp_tools())), demo::mcp_rules()),
            // shortcut: switches write this computer's settings, which a remote claude does not read; go through crate::remote when someone needs it
            (false, _) if far => c.tools = Some(Err("tool switches work for folders on this computer only".into())),
            (false, true) => c.rules = mcp::rules(folder.as_deref(), user.as_deref()),
            (false, false) => {
                c.looking = true;
                let hub = hub.clone();
                std::thread::spawn(move || {
                    let rules = mcp::rules(folder.as_deref(), user.as_deref());
                    let found = mcp::look_up(folder.as_deref(), &env);
                    let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
                    if c.folder == folder {
                        (c.rules, c.tools) = (rules, Some(found));
                    }
                    c.looking = false;
                });
            }
        }
    }

    pub(super) fn tool_switch(&mut self, server: &str, known: &[String], tool: Option<&str>, on: bool, folder: Option<&Path>) {
        use crate::agents::{mcp, settings as cs};
        if self.repos.demo.is_some() {
            return (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
        }
        let user = mcp::config_dir(&self.config.agent_env());
        let Some(path) = cs::path(0, folder, user.as_deref()) else { return };
        let saved = cs::load(&path).and_then(|mut v| {
            mcp::switch(&mut v, server, known, tool, on);
            cs::save(&path, &v).map(|()| cs::entries(&v, 2))
        });
        let what = tool.map_or(format!("every {server} tool"), |t| t.to_string());
        (self.notice_ok, self.notice) = match saved {
            Ok(deny) => {
                self.connectors.lock().unwrap_or_else(|e| e.into_inner()).rules.user = deny;
                (true, Some(format!("Turned {what} {} for new chats; restart a running chat to use it", if on { "on" } else { "off" })))
            }
            Err(e) => (false, Some(e)),
        };
    }

    pub(super) fn mcp_log(&mut self, time: f32, server: &str, folder: Option<PathBuf>) {
        let hub = self.connectors.clone();
        let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
        if c.log_busy || time - c.log_at < 1.0 {
            return;
        }
        c.log_at = time;
        if self.repos.demo.is_some() {
            return c.log = Some(Ok(crate::agents::demo::mcp_log()));
        }
        c.log_busy = true;
        let (hub, server) = (hub.clone(), server.to_string());
        std::thread::spawn(move || {
            let dir = crate::agents::mcp::log_dir(folder.as_deref(), &server).ok_or("No logs on this computer for this folder".to_string());
            let got = dir.and_then(|d| crate::agents::mcp::tail(&d, 64 * 1024, 400));
            let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
            if c.logs.as_deref() == Some(server.as_str()) {
                c.log = Some(got);
            }
            c.log_busy = false;
        });
    }

    pub(super) fn mcp_remove(&mut self, name: &str, scope: &str, folder: Option<PathBuf>) {
        let (hub, server, scope, here, said) = (self.connectors.clone(), name.to_string(), scope.to_string(), folder.clone(), format!("Removed {name}"));
        let note = said.clone();
        self.mcp_job(folder, Some((name.into(), "Removing…", said)), move |env| {
            let user = env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v));
            let kept = crate::agents::settings::mcp_config(&scope, &server, here.as_deref(), user.as_deref());
            crate::agents::slash::cli(&["mcp".into(), "remove".into(), "--scope".into(), scope.clone(), server.clone()], here.as_deref(), env)?;
            hub.lock().unwrap_or_else(|e| e.into_inner()).removed = kept.map(|v| (note, Undo::Connector(server, scope, v, here)));
            Ok(())
        });
    }

    pub(super) fn get_known(&mut self, k: usize, folder: Option<PathBuf>) {
        let (name, _, url, extra, page) = KNOWN[k];
        match page {
            Some(page) if self.repos.demo.is_none() => crate::platform::browse(page),
            Some(_) => {}
            None => {
                let id = known_id(k);
                let mut args: Vec<String> = ["mcp", "add", "--scope", "user", "--transport", "http"].iter().chain(extra).map(|a| a.to_string()).collect();
                args.extend([id.clone(), url.to_string()]);
                self.mcp_cli(&id, args, "Adding…", format!("Added {name}: sign in to it under Active"), folder);
            }
        }
    }

    pub(super) fn registry_search(&mut self, query: &str) {
        let hub = self.connectors.clone();
        if self.repos.demo.is_some() {
            hub.lock().unwrap_or_else(|e| e.into_inner()).found = Some(Err("The demo searches nothing".into()));
            return;
        }
        let q: String = query.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        hub.lock().unwrap_or_else(|e| e.into_inner()).searching = true;
        std::thread::spawn(move || {
            let url = format!("{REGISTRY}{q}");
            let got = crate::update::curl(&["--max-time", "20", "-H", "User-Agent: nova", &url]).ok_or("Could not reach the MCP registry".to_string());
            let found = got.and_then(|b| crate::agents::settings::registry(&String::from_utf8_lossy(&b)));
            let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
            (c.found, c.searching) = (Some(found), false);
        });
    }

    pub(super) fn connectors_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        use crate::agents::settings::{self as cs, LEVELS, SCOPES};
        use crate::agents::mcp::{self, Switch};
        #[derive(Clone, Copy, PartialEq)]
        enum Line {
            Note,
            Server(usize),
            Head(usize),
            Hand,
            Known(usize),
            Search,
            Searched,
            Found(usize),
            Url(usize),
            Tools(usize),
            Tool(usize, usize),
            Logs(usize),
        }
        const HEADS: [&str; 2] = ["Add by hand", "Find a server"];
        const SECTIONS: [&str; 2] = ["Active", "Browse"];
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let view = ui.well(area);
        let demo = self.repos.demo.is_some();
        let (servers, busy, failed, found, searching) = {
            let c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
            (c.servers.clone(), c.busy.clone(), c.failed.clone(), c.found.clone(), c.searching)
        };
        let (open, tools, looking, rules, logs) = {
            let c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
            (c.open.clone(), c.tools.clone(), c.looking, c.rules.clone(), c.logs.clone())
        };
        let list: Vec<cs::Server> = servers.as_ref().and_then(|s| s.as_ref().ok()).cloned().unwrap_or_default();
        let shares = self.share_survey(ui.time);
        if let Some(name) = logs {
            let state = list.iter().find(|s| s.name == name).map_or(String::new(), |s| s.state.clone());
            return self.mcp_logs(ui, p, view, focused, &name, &state);
        }
        let free = focused && p.adding.is_none();
        let step = free.then(|| self.tab_step(ui)).flatten().map(|s| cycle(p.section, s, SECTIONS.len()));
        let pos = p.section_glide.toward(p.section as f32, ui.motion_dt());
        let tips = ["Servers your chats can use, with their tools and logs", "Add a server by hand, from a short list or from the MCP registry"].map(String::from);
        let bar = Rect { h: row, ..view };
        if let Some(i) = pills(ui, &SECTIONS, p.section, pos, Rect { y: bar.y + ui.px(3.0), h: row - ui.px(3.0), ..bar }, "mcp-section", &tips).or(step) {
            (p.section, p.row, p.adding, p.scroll) = (i, None, None, Scroll::default());
        }
        let view = Rect { y: view.y + row, h: (view.h - row).max(0.0), ..view };
        let opened = open.and_then(|o| list.iter().position(|s| s.name == o));
        let folding: Vec<f32> = list.iter().enumerate().map(|(n, s)| ui.collapse(&format!("fold:mcp:{}", s.name), opened == Some(n))).collect();
        let names: Vec<Vec<String>> = list.iter().zip(&folding).map(|(s, e)| if *e > 0.0 { mcp::tools(tools.as_ref().and_then(|t| t.as_ref().ok()), &rules, &s.name) } else { Vec::new() }).collect();
        let note = match &servers {
            None => Some(("Loading…".to_string(), DIM)),
            Some(Err(e)) => Some((format!("Could not list the servers: {e}"), RED)),
            Some(Ok(v)) if v.is_empty() => Some(("No MCP servers yet".to_string(), DIM)),
            _ => None,
        };
        let results: Vec<cs::Found> = found.as_ref().and_then(|f| f.as_ref().ok()).cloned().unwrap_or_default();
        let searched = match &found {
            _ if searching => Some(("Searching the registry…".to_string(), DIM)),
            Some(Err(e)) => Some((e.clone(), RED)),
            Some(Ok(v)) if v.is_empty() => Some(("The registry found nothing".to_string(), DIM)),
            _ => None,
        };
        let levels = if p.folder.is_some() { LEVELS.len() } else { 1 };
        p.tab = p.tab.min(levels - 1);
        let scope = SCOPES[p.tab];
        let mut lines: Vec<Line> = note.iter().filter(|_| p.section == 0).map(|_| Line::Note).collect();
        let mut folds = Vec::new();
        let hold = ui.hovered(view) || p.row.is_some();
        let traits = list.iter().map(|s| {
            let n = self.library.hold(format!("mcp:{}", s.name), library_card::standing(&s.state), hold);
            library_card::Traits { name: s.name.clone(), on: Some(n != library_card::OFF), n, ..Default::default() }
        });
        let traits: Vec<library_card::Traits> = traits.collect();
        for n in library_card::sorted(self.library.by(3, 0), &traits).into_iter().filter(|_| p.section == 0) {
            lines.push(Line::Server(n));
            folds.resize(lines.len(), 1.0);
            if folding[n] > 0.0 {
                lines.push(Line::Tools(n));
                lines.extend((0..names[n].len()).map(|k| Line::Tool(n, k)));
                lines.push(Line::Logs(n));
                folds.resize(lines.len(), folding[n]);
            }
        }
        if p.section == 1 {
            lines.extend([Line::Head(0), Line::Hand, Line::Head(1)]);
            let traits = KNOWN.map(|k| library_card::Traits { name: k.0.into(), ..Default::default() });
            lines.extend(library_card::sorted(self.library.by(3, 1), &traits).into_iter().filter(|&k| !has_known(&list, k)).map(Line::Known));
            lines.push(Line::Search);
            lines.extend(searched.iter().map(|_| Line::Searched));
            lines.extend((0..results.len()).flat_map(|i| [Line::Found(i), Line::Url(i)]));
        }
        let usable = |l: &Line| matches!(l, Line::Server(_) | Line::Hand | Line::Known(_) | Line::Search | Line::Found(_) | Line::Tools(_) | Line::Tool(..) | Line::Logs(_));
        let keyed = focused && p.adding.is_none();
        if let Some(Line::Server(n)) = p.row.and_then(|r| lines.get(r)).copied().filter(|_| keyed) {
            if opened != Some(n) && ui.key(NamedKey::ArrowRight) {
                self.mcp_open(Some(list[n].name.clone()), p.folder.clone());
            } else if opened == Some(n) && ui.key(NamedKey::ArrowLeft) {
                self.mcp_open(None, None);
            }
        }
        let step = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 {
            let mut i = p.row.filter(|r| *r < lines.len()).map_or(if step > 0 { -1 } else { lines.len() as i32 }, |r| r as i32);
            while (0..lines.len() as i32).contains(&(i + step)) {
                i += step;
                if usable(&lines[i as usize]) {
                    p.row = Some(i as usize);
                    let top = i as f32 * row;
                    p.scroll.target = p.scroll.target.clamp((top + row - view.h).min(top), top);
                    break;
                }
            }
        }
        let space = keyed && ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        let activate = keyed && (space || ui.key(NamedKey::Enter));
        let delete = keyed && ui.key(NamedKey::Delete);
        if p.adding.is_some() && focused {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                let text = ui.inputs[p.input].text().trim().to_string();
                match cs::mcp_add(&text, scope) {
                    _ if text.is_empty() => p.adding = None,
                    Ok(args) => {
                        let name = args[args.iter().position(|a| a == "--").map_or(args.len() - 2, |at| at - 1)].clone();
                        self.mcp_cli(&name, args, "Adding…", format!("Added {name}: new chats start it"), p.folder.clone());
                        p.adding = None;
                        ui.set_input(p.input, "");
                    }
                    Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                }
            }
        }
        folds.resize(lines.len(), 1.0);
        if p.reveal && p.section == 0 {
            p.row = lines.iter().position(|l| matches!(l, Line::Server(n) if opened == Some(*n)));
            p.scroll.target = p.row.map_or(0.0, |i| i as f32 * row);
            p.reveal = servers.is_none();
        } else if p.reveal {
            p.scroll.target = lines.iter().position(|l| *l == Line::Search).map_or(0.0, |k| k as f32 * row);
            p.reveal = searching || (searched.is_none() && results.is_empty());
        }
        let (tops, tall) = fold_tops(&folds, row);
        let y0 = ui.scroll_top(&mut p.scroll, view, tall);
        let solid = ui.alpha;
        for (i, &line) in lines.iter().enumerate() {
            let r = Rect::new(view.x, y0 + tops[i].0, view.w, row);
            let view = if folds[i] < 1.0 { view.intersect(&Rect { h: tops[i].1, ..r }) } else { view };
            ui.alpha = solid * folds[i];
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let inset = ui.px(8.0);
            let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            let typing = line == Line::Hand && p.adding.is_some();
            let picked = activate && p.row == Some(i);
            if usable(&line) && (typing || ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            match line {
                Line::Note | Line::Searched => {
                    let ((said, tone), key) = if line == Line::Note { (note.clone().unwrap_or_default(), "mcp-note") } else { (searched.clone().unwrap_or_default(), "mcp-searched") };
                    if if line == Line::Note { servers.is_none() } else { searching } {
                        ui.loading(&said, label, size, tone, Some(view));
                    } else {
                        let fitted = ui.fit(&said, size, Font::Text, label.w);
                        ui.text_in(&fitted, label, size, tone, Font::Text, Some(view));
                        ui.hint(shown, &said);
                    }
                    ui.describe(key, if tone == RED { Role::Alert } else { Role::Label }, said, shown);
                }
                Line::Head(h) => {
                    ui.text_in(HEADS[h], Rect { y: r.y + ui.px(4.0), ..label }, small, DIM, Font::Text, Some(view));
                    ui.describe(format!("mcp-head:{h}"), Role::Heading, HEADS[h], shown);
                }
                Line::Server(n) => {
                    let s = &list[n];
                    let doing = busy.get(&s.name).copied();
                    let google = s.scope == "claude.ai" && s.target.contains(".googleapis.com/");
                    let on = s.state != "off";
                    let asked = format!("mcp:{}", s.name);
                    let confirm = self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                    let right = label.x + label.w - ui.px(26.0);
                    let kill = s.added().then(|| Rect::new(right, r.y + ui.px(4.0), ui.px(26.0), row - ui.px(8.0)));
                    let mut right = right;
                    let track = (doing.is_none() && !s.state.starts_with("waiting")).then(|| {
                        let t = switch_track(ui, right - ui.px(S12), r);
                        right = t.x;
                        t
                    });
                    let shared = shares.as_ref().filter(|_| s.scope == "user").and_then(|(v, _)| v.mcp.get(&s.name)).filter(|v| !v.is_empty());
                    let sharing = shares.as_ref().is_some_and(|(_, d)| d.contains(&format!("mcp:{}", s.name)));
                    let share = shared.filter(|_| doing.is_none() && !sharing).and_then(share_row::act).map(|a| {
                        let c = word_chip(ui, if matches!(a, share_row::Act::TakeBack) { "Take back" } else { "Share" }, right - ui.px(S12), r, view);
                        right = c.x;
                        (c, a)
                    });
                    let chip = (doing.is_none() && s.state == "needs sign-in").then(|| {
                        let c = word_chip(ui, if google { "Open claude.ai" } else { "Sign in" }, right - ui.px(S12), r, view);
                        right = c.x;
                        c
                    });
                    let fold = ui.px(18.0);
                    ui.text_in(if opened == Some(n) { CHEVRON_DOWN } else { CHEVRON_RIGHT }, Rect { w: fold, ..label }, ui.px(10.0), DIM, Font::Icon, Some(view));
                    let text = Rect { x: label.x + fold, w: (right - label.x - fold - ui.px(8.0)).max(0.0), ..label };
                    let mut place = if s.scope.is_empty() { String::new() } else { format!(" · {}", s.scope) };
                    if let Some(st) = shared {
                        place = format!("{place} · {}", if sharing { "sharing…".to_string() } else { share_row::count(ui, &format!("mcp:{}", s.name), st) });
                    }
                    let (said, tone) = match (doing, failed.get(&s.name)) {
                        (Some(d), _) => (d.to_string(), DIM),
                        (_, Some(e)) => (e.clone(), RED),
                        _ if s.state == "needs sign-in" => (format!("{}{place}", s.state), super::super::AMBER),
                        _ if s.state.starts_with("failed") => (format!("{}{place}", s.state), RED),
                        _ if !on => (place.trim_start_matches(" · ").to_string(), DIM),
                        _ => (format!("{}{place}", s.state), DIM),
                    };
                    if confirm {
                        let ask = ui.fit(&format!("Click again to remove {} from the {} config", s.name, s.scope), size, Font::Text, text.w);
                        ui.text_in(&ask, text, size, RED, Font::Text, Some(view));
                    } else {
                        let name = ui.fit(&s.name, size, Font::Text, text.w * 0.55);
                        let nw = ui.text_in(&name, text, size, if on { TEXT } else { DIM }, Font::Text, Some(view)) + ui.px(S12);
                        let after = Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text };
                        if doing.is_some() {
                            ui.loading(&said, after, small, tone, Some(view));
                        } else {
                            let rest = ui.fit(&said, small, Font::Text, after.w);
                            ui.text_in(&rest, after, small, tone, Font::Text, Some(view));
                        }
                    }
                    ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &format!("{}: {said}", s.target));
                    ui.describe(asked.clone(), Role::Label, format!("{}, {said}", s.name), shown);
                    let fold_zone = Rect { w: (right - shown.x).max(0.0), ..shown };
                    let unfold = if opened == Some(n) { format!("Hide the tools and logs of {}", s.name) } else { format!("Show the tools and logs of {}", s.name) };
                    ui.describe(format!("mcp-open:{}", s.name), Role::Button, unfold, fold_zone);
                    if ui.clicked(fold_zone) {
                        self.mcp_open((opened != Some(n)).then(|| s.name.clone()), p.folder.clone());
                    }
                    if let (Some((c, a)), Some(st)) = (&share, shared) {
                        let push = !matches!(a, share_row::Act::TakeBack);
                        let what = if push { format!("Copies {} into the config of each CLI that misses it", s.name) } else { "Removes the copies Nova added; copies changed by hand stay".to_string() };
                        ui.hint(*c, &format!("{what}. {}", share_row::detail(st)));
                        ui.describe(format!("mcp-share:{}", s.name), Role::Button, format!("{} {} {} every CLI, {}", if push { "Share" } else { "Take back" }, s.name, if push { "with" } else { "from" }, share_row::detail(st)), *c);
                        if ui.clicked(*c) {
                            self.share_mcp(&s.name, push);
                        }
                    }
                    if let Some(c) = chip {
                        let (tip, label) = if google { ("Gmail, Google Drive and Google Calendar are turned on at claude.ai", format!("Open claude.ai to connect {}", s.name)) } else { ("Opens your browser to sign in; no console window", format!("Sign in to {}", s.name)) };
                        ui.hint(c, tip);
                        ui.describe(format!("mcp-login:{}", s.name), Role::Button, label, c);
                        if ui.clicked(c) || picked {
                            match google {
                                true if !demo => crate::platform::browse(CLAUDE_CONNECTORS),
                                true => {}
                                false => self.mcp_login(&s.name, p.folder.clone()),
                            }
                        }
                    }
                    if let Some(t) = track {
                        if t.within(&view) {
                            ui.switch(&format!("switch:mcp:{}", s.name), t, on, super::super::KEY);
                        }
                        let zone = Rect::new(t.x - ui.px(4.0), r.y, t.w + ui.px(8.0), row).intersect(&view);
                        ui.hint(zone, if on { "Turn it off in this folder" } else { "Turn it on in this folder" });
                        ui.describe(format!("mcp-switch:{}", s.name), Role::CheckBox, format!("{} on in this folder", s.name), zone);
                        let node = ui.access.len() - 1;
                        ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                        if ui.clicked(zone) || (picked && chip.is_none()) {
                            self.mcp_toggle(&s.name, !on, p.folder.clone());
                        }
                    }
                    if let Some(k) = kill {
                        ui.button(k);
                        let w = ui.measure(CROSS, small, Font::Icon);
                        ui.text_in(CROSS, Rect { x: k.x + (k.w - w) * 0.5, ..k }, small, if confirm { RED } else { DIM }, Font::Icon, Some(view));
                        ui.hint(ui.reach(k), &format!("Remove it from the {} config", s.scope));
                        ui.describe(format!("mcp-remove:{}", s.name), Role::Button, format!("Remove {} ({} scope)", s.name, s.scope), ui.reach(k));
                        if ui.clicked(ui.reach(k)) || (delete && p.row == Some(i)) {
                            if confirm {
                                self.removing = None;
                                self.mcp_remove(&s.name, &s.scope, p.folder.clone());
                            } else {
                                self.removing = Some((asked, ui.time));
                            }
                        }
                    }
                }
                Line::Hand => {
                    let names = &LEVELS[..levels];
                    let chip = word_chip(ui, &format!("{} scope", names[p.tab]), label.x + label.w, r, view);
                    ui.hint(chip, "Where it is saved: User for every folder, Project in this folder's .mcp.json, Local for you in this folder. Click to change");
                    ui.describe("mcp-scope", Role::Button, format!("{} scope", names[p.tab]), chip);
                    if ui.clicked(chip) {
                        p.tab = (p.tab + 1) % levels;
                    }
                    let area = Rect { w: (chip.x - label.x - ui.px(8.0)).max(0.0), ..label };
                    if typing {
                        let what = "A name, then its URL or the command that starts it. Enter adds it, Esc cancels";
                        connector_field(ui, p.input, (area, r, view), focused, "name https://example.com/mcp   or   name npx -y package", ("mcp-field", what));
                        if ui.input.pressed && !ui.hovered(shown) {
                            p.adding = None;
                        }
                    } else {
                        ui.text_in("Add a server by hand…", area, size, TEXT, Font::Text, Some(view));
                        ui.hint(Rect { w: area.w, ..shown }, "A name, then its URL or the command that starts it");
                        ui.describe("mcp-add", Role::Button, "Add a server by hand", Rect { w: area.w, ..shown });
                        if ui.clicked(Rect { w: area.w, ..shown }) || picked {
                            (p.adding, p.row) = (Some(0), Some(i));
                            ui.set_input_in(p.input, "", Font::Mono);
                        }
                    }
                }
                Line::Known(k) => {
                    let (name, about, url, ..) = KNOWN[k];
                    let id = known_id(k);
                    let doing = busy.get(&id).copied();
                    let word = known_word(k);
                    let mut right = label.x + label.w;
                    let chip = match doing {
                        Some(d) => {
                            right = ui.loading_before(d, right, label, small, DIM, Some(view));
                            None
                        }
                        None => Some(word_chip(ui, word, right, r, view)),
                    };
                    right = chip.map_or(right, |c| c.x);
                    let text = Rect { w: (right - label.x - ui.px(8.0)).max(0.0), ..label };
                    let nw = ui.text_in(name, text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                    let rest = ui.fit(about, small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&rest, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, DIM, Font::Text, Some(view));
                    ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &format!("{about}. {url}"));
                    ui.describe(format!("mcp-known:{id}"), Role::Label, format!("{name}, {about}"), shown);
                    if let Some(c) = chip {
                        ui.hint(c, &known_tip(k));
                        ui.describe(format!("mcp-get:{id}"), Role::Button, format!("{word}: {name}"), c);
                        if ui.clicked(c) || picked {
                            self.get_known(k, p.folder.clone());
                        }
                    }
                }
                Line::Search => {
                    let said = if p.search.is_empty() { "Search the registry…".to_string() } else { format!("Registry results for “{}”", p.search) };
                    ui.text_in(FIND, label, small, DIM, Font::Icon, Some(view));
                    let fitted = ui.fit(&said, size, Font::Text, label.w - ui.px(S24));
                    ui.text_in(&fitted, Rect { x: label.x + ui.px(S24), w: label.w - ui.px(S24), ..label }, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, "Type in the box above, then pick Search the MCP registry. Nova adds only remote https servers that need no key");
                    ui.describe("mcp-search", Role::Button, said, shown);
                    if ui.clicked(shown) || picked {
                        self.library_ask(ui, &p.search);
                    }
                }
                Line::Found(n) => {
                    let f = &results[n];
                    let doing = busy.get(&f.name).copied();
                    let mut right = label.x + label.w;
                    let chip = match (doing, &f.url) {
                        (Some(d), _) => {
                            right = ui.loading_before(d, right, label, small, DIM, Some(view));
                            None
                        }
                        (None, None) => {
                            let d = "No remote URL";
                            let w = ui.measure(d, small, Font::Text);
                            ui.text_in(d, Rect { x: right - w, w, ..label }, small, DIM, Font::Text, Some(view));
                            right -= w;
                            None
                        }
                        (None, Some(_)) => Some(word_chip(ui, "Add", right, r, view)),
                    };
                    right = chip.map_or(right, |c| c.x);
                    let text = Rect { w: (right - label.x - ui.px(8.0)).max(0.0), ..label };
                    let name = ui.fit(&f.name, size, Font::Text, text.w * 0.4);
                    let nw = ui.text_in(&name, text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                    let rest = ui.fit(&f.about, small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&rest, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, DIM, Font::Text, Some(view));
                    ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &format!("{} in the registry. {}", f.id, f.about));
                    ui.describe(format!("mcp-found:{n}"), Role::Label, format!("{}, {}", f.name, f.about), shown);
                    if let (Some(c), Some((url, kind))) = (chip, &f.url) {
                        ui.hint(c, "Adds it for every folder. Registry entries are not checked by anyone: trust the URL first");
                        ui.describe(format!("mcp-found-add:{n}"), Role::Button, format!("Add {}", f.name), c);
                        if ui.clicked(c) || picked {
                            let args = ["mcp", "add", "--scope", "user", "--transport", kind, f.name.as_str(), url.as_str()].map(String::from).to_vec();
                            self.mcp_cli(&f.name, args, "Adding…", format!("Added {}: sign in to it above if it asks", f.name), p.folder.clone());
                        }
                    }
                }
                Line::Url(n) => {
                    let said = results[n].url.as_ref().map_or("Runs on your computer, so Nova does not add it".to_string(), |u| u.0.clone());
                    let nested = Rect { x: label.x + ui.px(12.0), w: label.w - ui.px(12.0), ..label };
                    let fitted = ui.fit(&said, small, Font::Mono, nested.w);
                    ui.text_in(&fitted, Rect { y: r.y - ui.px(8.0), ..nested }, small, DIM, Font::Mono, Some(view));
                    ui.describe(format!("mcp-url:{n}"), Role::Label, said, shown);
                }
                Line::Tools(n) => {
                    let (s, names) = (&list[n], &names[n]);
                    let nested = Rect { x: label.x + ui.px(S16), w: label.w - ui.px(S16), ..label };
                    let states: Vec<Switch> = names.iter().map(|t| mcp::state(&rules, &s.name, t)).collect();
                    let any_on = states.contains(&Switch::On);
                    let free = states.iter().any(|st| !matches!(st, Switch::Locked(_)));
                    let chip = free.then(|| word_chip(ui, if any_on { "All off" } else { "All on" }, label.x + label.w, r, view));
                    let reported = tools.as_ref().and_then(|t| t.as_ref().ok()).and_then(|t| t.get(&mcp::key(&s.name)));
                    let (said, tone) = match &tools {
                        _ if looking && names.is_empty() => ("Looking up tools: this starts the servers once and uses no tokens".to_string(), DIM),
                        Some(Err(e)) if names.is_empty() => (format!("Could not look up the tools: {e}"), RED),
                        _ if names.is_empty() => (reported.map_or("This server reported no tools".to_string(), |r| format!("No tools: the server is {}", r.0)), DIM),
                        _ => (format!("{} · new chats follow these, restart a running one", ui.tally(&format!("mcp-tools:{}", s.name), names.len(), "tool")), DIM),
                    };
                    let room = Rect { w: (chip.map_or(label.x + label.w, |c| c.x) - nested.x - ui.px(8.0)).max(0.0), ..nested };
                    let fitted = ui.fit(&said, small, Font::Text, room.w);
                    ui.text_in(&fitted, room, small, tone, Font::Text, Some(view));
                    ui.hint(room, &format!("{said}. Off adds a deny rule to your user settings.json"));
                    ui.describe(format!("mcp-tools:{}", s.name), Role::Label, said, room);
                    if let Some(c) = chip {
                        let tip = if any_on { format!("Adds mcp__{}__* to the deny list in your user settings", mcp::key(&s.name)) } else { format!("Removes the deny rules for {} from your user settings", s.name) };
                        ui.hint(c, &tip);
                        ui.describe(format!("mcp-all:{}", s.name), Role::Button, format!("Turn every {} tool {}", s.name, if any_on { "off" } else { "on" }), c);
                        if ui.clicked(c) || picked {
                            self.tool_switch(&s.name, names, None, !any_on, p.folder.as_deref());
                        }
                    }
                }
                Line::Tool(n, k) => {
                    let (s, t) = (&list[n], &names[n][k]);
                    let st = mcp::state(&rules, &s.name, t);
                    let (tw, th) = (ui.px(30.0), ui.px(16.0));
                    let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                    let nested = Rect { x: label.x + ui.px(S16), w: (track.x - label.x - ui.px(28.0)).max(0.0), ..label };
                    let name = ui.fit(t, small, Font::Mono, nested.w * 0.6);
                    let nw = ui.text_in(&name, nested, small, if st == Switch::On { TEXT } else { DIM }, Font::Mono, Some(view)) + ui.px(S12);
                    let rule = format!("mcp__{}__{t}", mcp::key(&s.name));
                    ui.hint(Rect { w: nw, ..nested }.intersect(&view), &rule);
                    if let Switch::Locked(why) = &st {
                        let rest = ui.fit(why, small, Font::Text, (nested.w - nw).max(0.0));
                        ui.text_in(&rest, Rect { x: nested.x + nw, w: (nested.w - nw).max(0.0), ..nested }, small, super::super::AMBER, Font::Text, Some(view));
                        let w = ui.measure(LOCK, small, Font::Icon);
                        ui.text_in(LOCK, Rect { x: track.x + (track.w - w) * 0.5, w, ..label }, small, DIM, Font::Icon, Some(view));
                    } else if track.within(&view) {
                        ui.switch(&format!("switch:mcp-tool:{rule}"), track, st == Switch::On, super::super::KEY);
                    }
                    let zone = Rect::new(track.x - ui.px(4.0), r.y, track.w + ui.px(8.0), row).intersect(&view);
                    let tip = match &st {
                        Switch::Locked(why) => format!("{why}: change it there"),
                        Switch::On => format!("Turn it off for new chats: adds {rule} to the deny list in your user settings"),
                        Switch::Off => "Turn it on for new chats: removes its deny rule from your user settings".to_string(),
                    };
                    ui.hint(zone, &tip);
                    let locked = if let Switch::Locked(why) = &st { format!(", locked: {why}") } else { String::new() };
                    ui.describe(format!("mcp-tool:{t}"), Role::CheckBox, format!("{t} tool of {}{locked}", s.name), zone);
                    let node = ui.access.len() - 1;
                    ui.access[node].value = Some(if st == Switch::On { "on" } else { "off" }.into());
                    if ui.clicked(zone) || picked {
                        match &st {
                            Switch::Locked(why) => (self.notice_ok, self.notice) = (false, Some(format!("{why}, so it stays off here"))),
                            _ => self.tool_switch(&s.name, &names[n], Some(t), st != Switch::On, p.folder.as_deref()),
                        }
                    }
                }
                Line::Logs(n) => {
                    let s = &list[n];
                    let nested = Rect { x: label.x + ui.px(S16), w: label.w - ui.px(S16), ..label };
                    ui.text_in(LOG, nested, small, DIM, Font::Icon, Some(view));
                    let text = Rect { x: nested.x + ui.px(S24), w: (nested.w - ui.px(S24)).max(0.0), ..nested };
                    let nw = ui.text_in("Server logs", text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                    let rest = ui.fit("The newest lines the CLI wrote for this server", small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&rest, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, DIM, Font::Text, Some(view));
                    ui.hint(shown, "Opens the newest log of this server in this folder");
                    ui.describe(format!("mcp-logs:{}", s.name), Role::Button, format!("Show the logs of {}", s.name), shown);
                    if ui.clicked(shown) || picked {
                        let mut c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
                        (c.logs, c.log, c.log_at) = (Some(s.name.clone()), None, f32::MIN);
                        p.tree_scroll = Scroll::default();
                    }
                }
            }
            if focused && p.row == Some(i) {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        ui.alpha = solid;
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
    }

    pub(super) fn mcp_logs(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool, name: &str, state: &str) {
        let (size, small, row, line) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(18.0));
        self.mcp_log(ui.time, name, p.folder.clone());
        let log = self.connectors.lock().unwrap_or_else(|e| e.into_inner()).log.clone();
        let head = Rect { h: row, ..view };
        let back = Rect::new(head.x, head.y + ui.px(4.0), ui.px(26.0), row - ui.px(8.0));
        ui.button(back);
        let w = ui.measure(CHEVRON_LEFT, small, Font::Icon);
        ui.text_in(CHEVRON_LEFT, Rect { x: back.x + (back.w - w) * 0.5, ..back }, small, TEXT, Font::Icon, None);
        ui.hint(ui.reach(back), "Back to the servers · Esc");
        ui.describe("mcp-logs-back", Role::Button, "Back to the servers", ui.reach(back));
        let chip = word_chip(ui, "Show folder", head.x + head.w, head, view);
        let title = Rect { x: back.x + back.w + ui.px(8.0), w: (chip.x - back.x - back.w - ui.px(16.0)).max(0.0), ..head };
        let named = ui.fit(&format!("{name} logs"), size, Font::Text, title.w * 0.6);
        let tw = ui.text_in(&named, title, size, TEXT, Font::Text, None) + ui.px(S12);
        let sub = if state.is_empty() { "newest first, times in UTC".to_string() } else { format!("{state} · newest first, times in UTC") };
        let subbed = ui.fit(&sub, small, Font::Text, (title.w - tw).max(0.0));
        ui.text_in(&subbed, Rect { x: title.x + tw, w: (title.w - tw).max(0.0), ..title }, small, DIM, Font::Text, None);
        ui.describe("mcp-logs-title", Role::Heading, format!("{name} logs, {sub}"), title);
        let dir = crate::agents::mcp::log_dir(p.folder.as_deref(), name);
        ui.hint(chip, &dir.as_ref().map_or("The CLI's cache folder was not found".to_string(), |d| format!("Opens {}", privacy::place(d))));
        ui.describe("mcp-logs-folder", Role::Button, "Show the log folder in Explorer", chip);
        if ui.clicked(chip) {
            match dir.filter(|d| d.is_dir()) {
                _ if self.repos.demo.is_some() => (self.notice_ok, self.notice) = (true, Some("The demo opens nothing".into())),
                Some(d) => _ = crate::platform::open(d),
                None => (self.notice_ok, self.notice) = (false, Some("No log folder yet: the server has not started in this folder".into())),
            }
        }
        if ui.clicked(ui.reach(back)) || (focused && ui.key(NamedKey::Escape)) {
            self.connectors.lock().unwrap_or_else(|e| e.into_inner()).logs = None;
        }
        let body = Rect { y: view.y + row + ui.px(4.0), h: (view.h - row - ui.px(4.0)).max(0.0), ..view };
        ui.fill(body, ui.px(ROUND), super::super::WELL);
        let inner = Rect::new(body.x + ui.px(8.0), body.y + ui.px(S8), body.w - ui.px(16.0), (body.h - ui.px(12.0)).max(0.0));
        let lines: Vec<(bool, String)> = match &log {
            None => vec![(false, "Reading…".into())],
            Some(Err(e)) => std::iter::once((false, e.clone())).chain((!state.is_empty()).then(|| (state.starts_with("failed"), format!("Status from claude mcp list: {state}")))).collect(),
            Some(Ok(l)) if l.is_empty() => vec![(false, "The log is empty".into())],
            Some(Ok(l)) => l.iter().rev().cloned().collect(),
        };
        let y0 = ui.scroll_top(&mut p.tree_scroll, inner, lines.len() as f32 * line);
        for (i, (bad, text)) in lines.iter().enumerate() {
            let r = Rect::new(inner.x, y0 + i as f32 * line, inner.w, line);
            let shown = r.intersect(&inner);
            if shown.h < 1.0 {
                continue;
            }
            if log.is_none() {
                ui.loading(text, r, small, DIM, Some(inner));
                continue;
            }
            let fitted = ui.fit(text, small, Font::Mono, r.w);
            ui.text_in(&fitted, r, small, if *bad { RED } else { TEXT }, Font::Mono, Some(inner));
            if fitted != *text {
                ui.hint(shown, text);
            }
            ui.describe(format!("mcp-log:{i}"), if *bad { Role::Alert } else { Role::Label }, text.clone(), shown);
        }
        ui.scroll_cue(p.tree_scroll.pos, p.tree_scroll.content, inner);
    }
}
