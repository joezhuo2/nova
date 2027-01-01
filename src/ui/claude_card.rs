use super::*;

pub(super) fn plugin_on(own: &Value, under: &[Value], id: &str) -> bool {
    under.iter().chain([own]).rev().find_map(|v| v["enabledPlugins"][id].as_bool()).unwrap_or(false)
}

impl Shell {
    /// The settings.json card for a project folder, on its User tab or, for a folder, its Project tab.
    pub fn open_claude(&mut self, ui: &mut Ui, folder: Option<PathBuf>, project: bool) {
        let tab = (project && folder.is_some()) as usize;
        self.focus_on(ui, "", Panel { claude: true, folder, tab, tab_pos: [tab as f32; 2], tab_glide: Rubber::new(tab as f32), ..Panel::default() });
    }

    pub(super) fn keep_settings(&mut self, path: &Path, before: Option<Value>, v: &Value) -> bool {
        let saved = if self.repos.demo.is_some() { Ok(()) } else { crate::agents::settings::save(path, v) };
        match &saved {
            Ok(()) => {
                let said = format!("Saved {}", path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()));
                (self.notice_ok, self.notice, self.notice_at.0) = (true, Some(said.clone()), String::new());
                self.undo = before.map(|b| (said, Undo::Settings(path.to_path_buf(), b)));
            }
            Err(e) => (self.notice_ok, self.notice) = (false, Some(e.clone())),
        }
        saved.is_ok()
    }

    pub(super) fn run_claude(&self, args: &[&str], folder: Option<PathBuf>, done: String) {
        let (out, env) = (self.ran.clone(), self.config.agent_env());
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        std::thread::spawn(move || {
            let result = crate::agents::slash::cli(&args, folder.as_deref(), &env).map(|_| done);
            out.lock().unwrap_or_else(|e| e.into_inner()).push(result);
        });
    }

    pub(super) fn install_plugin(&mut self, id: &str, scope: &str, folder: Option<PathBuf>) {
        (self.notice_ok, self.notice) = (true, Some(format!("Installing {id}…")));
        self.run_claude(&["plugin", "install", id, "--scope", scope], folder, format!("Installed {id}: new chats load it"));
    }

    pub(super) fn load_catalog(&mut self) {
        if std::mem::replace(&mut self.catalog_asked, true) {
            return;
        }
        let (catalog, out, env) = (self.catalog.clone(), self.ran.clone(), self.config.agent_env());
        std::thread::spawn(move || {
            let args = ["plugin", "list", "--json", "--available"].map(String::from);
            let listed = crate::agents::slash::cli(&args, None, &env).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| format!("Could not read the plugin list: {e}")));
            let row = |p: &Value| p["pluginId"].as_str().map(|id| (id.to_string(), p["description"].as_str().unwrap_or_default().to_string(), id.to_lowercase()));
            let all = listed.as_ref().ok().and_then(|v| v["available"].as_array()).map_or(Vec::new(), |a| a.iter().filter_map(row).collect());
            *catalog.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(all));
            if let Err(e) = listed {
                out.lock().unwrap_or_else(|e| e.into_inner()).push(Err(e));
            }
        });
    }

    pub(super) fn claude_card(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool, only: Option<usize>) {
        use crate::agents::settings::{self as cs, LEVELS, SCOPES};
        #[derive(Clone, Copy, PartialEq)]
        enum Line {
            Error,
            Note,
            Choice(usize),
            Head(usize),
            Item(usize, usize),
            Field(usize, usize),
            Found(usize),
            Add(usize),
            All,
            Open,
        }
        const HEADS: [&str; 7] = ["Allow", "Ask first", "Deny", "Environment", "Hooks", "Plugins", "Subagents"];
        const ADDS: [&str; 7] = ["Add an allow rule…", "Add an ask rule…", "Add a deny rule…", "Add a variable…", "Add a hook…", "Install a plugin…", "Add a subagent…"];
        const EXAMPLES: [&str; 7] = ["Bash(npm test:*)", "Bash(git push:*)", "Read(./secrets/**)", "KEY=value", "PreToolUse Bash = npm run lint", "name@marketplace", "reviewer: reviews a diff for bugs"];
        const RULE_TIP: &str = "A tool, or a tool with a pattern in brackets";
        const ADD_TIPS: [&str; 7] = [
            RULE_TIP,
            RULE_TIP,
            RULE_TIP,
            "Set for every session in this scope",
            "An event, a tool to match if it needs one, then = and the command to run",
            "Type to search the marketplaces; Enter installs the first match",
            "A name, a colon, then what it is for",
        ];
        const FIELDS: [(&str, &str, &str); 3] =
            [("Description", "description", "When Claude should hand work to it"), ("Model", "model", "inherit, sonnet, opus, haiku or a model id"), ("Tools", "tools", "Read, Grep, Bash and so on; empty allows every tool")];
        const UNSET: [&str; 3] = ["", "inherit", "every tool"];
        const ON_OFF: &Choices = &[("On", "true"), ("Off", "false")];
        const FOUND: usize = 6;
        const LOADING: usize = usize::MAX;
        const EDITING: usize = 100;
        let (size, small, row, inset, tab_h) = (ui.px(14.0), ui.px(12.0), ui.px(ROW), ui.px(S8), ui.px(ROW_LIST + S8));
        let levels = if p.folder.is_some() { LEVELS.len() } else { 1 };
        self.refresh_accounts();
        let user = if only.is_some() { self.skills_root() } else { self.config_dir.clone() };
        let Some(paths) = (0..levels).map(|l| cs::path(l, p.folder.as_deref(), user.as_deref())).collect::<Option<Vec<_>>>() else { return };
        p.tab = p.tab.min(paths.len() - 1);
        let tips: Vec<String> = paths.iter().zip(LEVELS).map(|(path, name)| format!("{name}: {}", privacy::place(path))).collect();
        let arrows = |ui: &mut Ui| Some(ui.key(NamedKey::ArrowRight) as isize - ui.key(NamedKey::ArrowLeft) as isize).filter(|s| *s != 0);
        let mut levels_at = view;
        if only.is_none() {
            let page_tips = CLAUDE_PAGES.map(|name| format!("{name} settings"));
            let pill = self.claude_pill.toward(self.claude_page as f32, ui.motion_dt());
            let step = focused.then(|| self.tab_step(ui)).flatten().map(|s| cycle(self.claude_page, s, CLAUDE_PAGES.len()));
            if let Some(i) = pills(ui, &CLAUDE_PAGES, self.claude_page, pill, view, "claude-page", &page_tips).or(step) {
                (self.claude_page, p.row, p.adding, p.scroll, p.sub) = (i, None, None, Scroll::default(), None);
            }
            let span = |ui: &mut Ui, names: &[&str]| names.iter().map(|n| ui.measure(n, ui.px(13.0), Font::Text) + ui.px(S24 + 2.0)).sum::<f32>() - ui.px(2.0);
            let (pages_w, levels_w) = (span(ui, &CLAUDE_PAGES), span(ui, &LEVELS[..paths.len()]));
            levels_at = match pages_w + ui.px(S12) + levels_w <= view.w {
                true => Rect { x: view.x + view.w.min(ui.px(CONTENT_W)).max(pages_w + ui.px(S12) + levels_w) - levels_w, w: levels_w, ..view },
                false => Rect { y: view.y + tab_h, h: (view.h - tab_h).max(0.0), ..view },
            };
        }
        let step = (only.is_some() && focused && p.adding.is_none()).then(|| arrows(ui)).flatten().map(|s| cycle(p.tab, s, paths.len()));
        if let Some(i) = pills(ui, &LEVELS[..paths.len()], p.tab, p.tab_pos, levels_at, "claude-level", &tips).or(step) {
            (p.tab, p.row, p.adding, p.scroll, p.sub) = (i, None, None, Scroll::default(), None);
        }
        let (path, scope) = (paths[p.tab].clone(), SCOPES[p.tab]);
        let demo = self.repos.demo.is_some();
        if p.doc.as_ref().is_none_or(|d| d.0 != path || (ui.time - d.2 > 2.0 && !demo)) {
            p.doc = Some((path.clone(), cs::load(&path), ui.time));
        }
        let agents_dir = cs::agents_dir(p.tab, p.folder.as_deref(), user.as_deref());
        if p.extras.as_ref().is_none_or(|e| e.0 != path || ((ui.time - e.1 > 2.0 || e.1 < self.ran_at) && !demo)) {
            let (folder, user) = (p.folder.as_deref(), user.as_deref());
            let agents = agents_dir.as_ref().map_or(Vec::new(), |d| cs::subagents(d));
            let extras = Extras { styles: cs::output_styles(folder, user), plugins: cs::plugins(user), agents, installs: crate::agents::skills::installed(user), under: paths[..p.tab].iter().map(|f| cs::load(f).unwrap_or_default()).collect(), ..Extras::default() };
            p.extras = Some((path.clone(), ui.time, extras));
        }
        let ex = p.extras.as_ref().map(|e| e.2.clone()).unwrap_or_default();
        let (mut doc, error) = match p.doc.as_ref().map(|d| &d.1) {
            Some(Ok(v)) => (Some(v.clone()), None),
            Some(Err(e)) => (None, Some(e.clone())),
            None => (None, None),
        };
        let styles: Vec<(&str, &str)> = ex.styles.iter().map(|s| (if s == "default" { "Default" } else { s.as_str() }, s.as_str())).collect();
        let choices: [(&str, &[&str], &[(&str, &str)]); 7] = [
            ("Model", &["model"], CLAUDE_MODELS),
            ("Effort", &["effortLevel"], &EFFORTS[..4]),
            ("Permission mode", &["permissions", "defaultMode"], JSON_MODES),
            ("Output style", &["outputStyle"], &styles),
            ("Sandbox for commands", &["sandbox", "enabled"], ON_OFF),
            ("Sandboxed commands run without asking", &["sandbox", "autoAllowBashIfSandboxed"], ON_OFF),
            ("Commands may leave the sandbox", &["sandbox", "allowUnsandboxedCommands"], ON_OFF),
        ];
        let switches = 4..choices.len();
        let wide = ui.bleed(Rect { y: levels_at.y + tab_h, h: (view.y + view.h - levels_at.y - tab_h).max(0.0), ..view });
        let view = Rect { w: if only.is_some() { wide.w } else { wide.w.min(ui.px(CONTENT_W) + inset * 2.0) }, ..wide };
        let page = self.claude_page;
        let mut lists: Vec<Vec<String>> = doc.as_ref().map_or(Vec::new(), |v| (0..cs::LISTS.len()).map(|k| cs::entries(v, k)).collect());
        if doc.is_some() {
            lists.push(ex.plugins.clone());
            lists.push(ex.agents.iter().map(|a| format!("{}: {}", a.name, a.description)).collect());
        }
        let catalog = self.catalog.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let query = if p.adding == Some(5) { ui.inputs[p.input].text().trim().to_lowercase() } else { String::new() };
        let found: Vec<(String, String)> = match &catalog {
            Some(all) if !query.is_empty() => all.iter().filter(|c| c.2.contains(&query) && !ex.plugins.contains(&c.0)).take(FOUND).map(|c| (c.0.clone(), c.1.clone())).collect(),
            _ => Vec::new(),
        };
        let searching = ui.collapse("fold:plugin-search", p.adding == Some(5) && (catalog.is_none() || !found.is_empty()));
        if !found.is_empty() {
            self.plugins_found.clone_from(&found);
        }
        let found = if found.is_empty() && searching > 0.0 { self.plugins_found.clone() } else { found };
        let (mut lines, mut folds) = (Vec::new(), Vec::new());
        if error.is_some() {
            lines.push(Line::Error);
        }
        if doc.is_some() {
            lines.extend((0..choices.len()).filter(|_| only.is_none() && page == 0).map(Line::Choice));
            let on_page = |k: usize| match page {
                1 => k < 3,
                2 => k == 3,
                3 => k == 6,
                _ => false,
            };
            if only.is_none() && page == 3 && agents_dir.is_none() {
                lines.push(Line::Note);
            }
            for (k, items) in lists.iter().enumerate().filter(|(k, _)| (*k != 6 || agents_dir.is_some()) && only.map_or(on_page(*k), |o| o == *k)) {
                if only.is_none() {
                    lines.push(Line::Head(k));
                }
                let hold = ui.hovered(wide) || p.row.is_some();
                let traits = items.iter().map(|id| {
                    let on = k == 5 && doc.as_ref().is_some_and(|v| plugin_on(v, &ex.under, id));
                    let on = k == 5 && self.library.hold(format!("plugin:{}:{id}", p.tab), on as u64, hold) == 1;
                    library_card::Traits { name: id.clone(), on: Some(on), ..Default::default() }
                });
                let traits: Vec<library_card::Traits> = traits.collect();
                let by = match k {
                    4 => self.library.by(2, 2),
                    5 => self.library.by(2, 0),
                    _ => "",
                };
                for j in library_card::sorted(by, &traits) {
                    lines.push(Line::Item(k, j));
                    folds.resize(lines.len(), 1.0);
                    let e = if k == 6 { ui.collapse(&format!("fold:agent:{}", ex.agents[j].name), p.sub.as_deref() == Some(ex.agents[j].name.as_str())) } else { 0.0 };
                    if e > 0.0 {
                        lines.extend((0..FIELDS.len() + 2).map(|f| Line::Field(j, f)));
                        folds.resize(lines.len(), e);
                    }
                }
                lines.push(Line::Add(k));
                if k == 5 && searching > 0.0 {
                    folds.resize(lines.len(), 1.0);
                    lines.extend(if catalog.is_none() { vec![Line::Found(LOADING)] } else { (0..found.len()).map(Line::Found).collect() });
                    folds.resize(lines.len(), searching);
                }
                if k == 5 && !ex.installs.is_empty() {
                    lines.push(Line::All);
                }
            }
        }
        lines.push(Line::Open);
        let usable = |l: &Line| !matches!(l, Line::Error | Line::Note | Line::Head(_) | Line::Found(LOADING));
        let busy = p.menu.as_ref().filter(|m| !m.2.closing).map(|m| m.0);
        let keyed = focused && p.adding.is_none() && busy.is_none();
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
        let mut changed = false;
        let edited = ex.agents.iter().find(|a| p.sub.as_deref() == Some(a.name.as_str()));
        if let Some(code) = p.adding.filter(|_| focused) {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                let text = ui.inputs[p.input].text().trim().to_string();
                let done: Result<bool, String> = match code {
                    0..EDITING if text.is_empty() => Ok(false),
                    0..=4 => doc.as_mut().map_or(Ok(false), |v| cs::add(v, code, &text).map(|()| true)),
                    _ if demo => Ok(false),
                    5 => {
                        self.install_plugin(found.first().map_or(text.as_str(), |f| f.0.as_str()), scope, p.folder.clone());
                        Ok(false)
                    }
                    6 => agents_dir.as_ref().ok_or("Subagents live in the User and Project scopes".to_string()).and_then(|d| cs::subagent_new(d, &text)).map(|made| {
                        p.sub = made.file_stem().map(|n| n.to_string_lossy().into_owned());
                        false
                    }),
                    _ if code == EDITING && text.is_empty() => Err("A subagent needs a description".into()),
                    _ => edited.map_or(Ok(false), |a| cs::subagent_set(&a.path, FIELDS[code - EDITING].1, &text).map(|()| false)),
                };
                match done {
                    Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                    Ok(saved) => {
                        (changed, p.adding, p.extras) = (saved, None, None);
                        ui.set_input(p.input, "");
                    }
                }
            }
        }
        let label_of = |list: &[(&str, &str)], id: &str| label(list, id);
        folds.resize(lines.len(), 1.0);
        let (tops, tall) = fold_tops(&folds, row);
        let y0 = ui.scroll_top(&mut p.scroll, wide, tall + inset);
        let solid = ui.alpha;
        for (i, &line) in lines.iter().enumerate() {
            let r = Rect::new(view.x, y0 + tops[i].0, view.w, row);
            let view = if folds[i] < 1.0 { view.intersect(&Rect { h: tops[i].1, ..r }) } else { view };
            ui.alpha = solid * folds[i];
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            let nested = Rect { x: label.x + ui.px(16.0), w: label.w - ui.px(16.0), ..label };
            let code = match line {
                Line::Add(k) => Some(k),
                Line::Field(_, f) if f < FIELDS.len() => Some(EDITING + f),
                _ => None,
            };
            let typing = code.is_some() && code == p.adding;
            let free = busy.is_none_or(|c| line == Line::Choice(c));
            let hit = usable(&line) && !typing && free && ui.clicked(shown);
            let picked = hit || (activate && p.row == Some(i));
            if hit {
                p.row = None;
            }
            if usable(&line) && (typing || (free && ui.hovered(shown))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let key = format!("claude:{i}");
            let node = ui.access.len();
            if typing {
                let (what, ghost, font, area) = match line {
                    Line::Add(k) => (ADDS[k].trim_end_matches('…'), EXAMPLES[k], if k <= 4 { Font::Mono } else { Font::Text }, label),
                    Line::Field(_, f) => (FIELDS[f].0, FIELDS[f].2, Font::Text, nested),
                    _ => ("", "", Font::Text, label),
                };
                let h = (size * LINE).round();
                let field = Rect::new(area.x, r.y + ((row - h) * 0.5).round(), area.w, h);
                if ui.input.pressed && !ui.hovered(shown) {
                    p.adding = None;
                }
                let text = ui.inputs[p.input].text();
                if text.is_empty() {
                    ui.text_in(ghost, Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, font, Some(view));
                }
                ui.describe("claude-field", Role::TextInput, format!("{what}, Enter saves it, Esc cancels"), shown);
                ui.access[node].value = Some(ui.spoken(p.input));
                if focused {
                    ui.input_field(p.input, field, size);
                } else {
                    ui.input_text(p.input, field, size);
                }
                continue;
            }
            match line {
                Line::Note => {
                    let said = "Subagents live in the User and Project scopes";
                    ui.text_in(said, label, size, DIM, Font::Text, Some(view));
                    ui.describe(key, Role::Label, said, shown);
                }
                Line::Error => {
                    let e = error.as_deref().unwrap_or_default();
                    ui.text_in(e, label, size, RED, Font::Text, Some(view));
                    ui.hint(shown, &format!("{e}. Fix it in an editor; Nova leaves the file alone until then"));
                    ui.describe(key, Role::Alert, e, shown);
                }
                Line::Choice(c) => {
                    let (name, keys, list) = choices[c];
                    let now = doc.as_ref().and_then(|v| cs::text_at(v, keys));
                    let value = now.as_deref().map_or("Not set".to_string(), |id| label_of(list, id));
                    ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
                    let anchor = choice_chip(ui, &value, label, r, view);
                    let open = busy == Some(c);
                    if !open {
                        ui.hint(shown, "Click to choose");
                    }
                    ui.describe(key, Role::ComboBox, name, shown);
                    ui.access[node].value = Some(value.clone());
                    if let Some(m) = p.menu.as_mut().filter(|m| m.0 == c) {
                        m.1 = anchor;
                    }
                    if picked {
                        let sel = now.as_deref().and_then(|id| list.iter().position(|x| x.1 == id)).map_or(0, |at| at + 1);
                        match &mut p.menu {
                            Some(m) if open => m.2.closing = true,
                            _ => p.menu = Some((c, anchor, Menu { sel, right: true, ..Menu::default() })),
                        }
                    }
                }
                Line::Head(k) => {
                    ui.text_in(HEADS[k], Rect { y: r.y + ui.px(4.0), ..label }, small, DIM, Font::Text, Some(view));
                    ui.describe(key, Role::Heading, HEADS[k], shown);
                }
                Line::Item(k, j) => {
                    let entry = &lists[k][j];
                    let secret = k == 3 && entry.split_once('=').is_some_and(|(name, _)| SECRET_WORDS.iter().any(|w| name.to_uppercase().contains(w)));
                    let name = entry.split('=').next().filter(|_| k == 3).unwrap_or(entry).to_string();
                    let text = if secret { format!("{name}=••••••") } else { entry.clone() };
                    let asked = format!("{}:{k}:{entry}", path.display());
                    let confirm = (3..=4).contains(&k) && self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                    let font = if k <= 4 { Font::Mono } else { Font::Text };
                    let state = doc.as_ref().filter(|_| k == 5).and_then(|v| v["enabledPlugins"][entry.as_str()].as_bool());
                    let open = k == 6 && p.sub.as_deref() == Some(ex.agents[j].name.as_str());
                    let on = k == 5 && doc.as_ref().is_some_and(|v| plugin_on(v, &ex.under, entry));
                    let above = ex.under.iter().rposition(|v| v["enabledPlugins"][entry.as_str()].is_boolean());
                    let (mark, mark_font) = match k {
                        6 => (if open { CHEVRON_UP } else { CHEVRON_DOWN }, Font::Icon),
                        _ => (CROSS, Font::Icon),
                    };
                    let track = (k == 5).then(|| switch_track(ui, label.x + label.w, r));
                    let mw = track.map_or_else(|| ui.measure(mark, small, mark_font), |t| t.w);
                    let (room, over) = if k == 5 { self.plugin_chips(ui, entry, &ex.installs, Rect { w: label.w - mw - ui.px(S12), ..label }, r, view, p.folder.clone()) } else { (label.w - mw - ui.px(12.0), false) };
                    let picked = picked && !over;
                    let fitted = ui.fit(&text, size, font, room);
                    let tip = match k {
                        5 => {
                            let verb = if on { "off" } else { "on" };
                            match (state, above) {
                                (None, Some(l)) => format!("Not set here, so the {} setting counts. Click to turn it {verb} in this scope", LEVELS[l]),
                                (None, None) => "Not set yet. Click to turn it on in this scope".into(),
                                _ => format!("Click to turn it {verb} in this scope"),
                            }
                        }
                        6 => "Click to edit".into(),
                        _ => "Click to remove".into(),
                    };
                    if confirm {
                        let ask = ui.fit(&format!("Click again to remove {name}"), size, Font::Text, label.w - ui.px(24.0));
                        ui.text_in(&ask, label, size, RED, Font::Text, Some(view));
                    } else {
                        ui.text_in(&fitted, label, size, TEXT, font, Some(view));
                        ui.hint(shown, &if fitted == text { tip } else { format!("{text}. {tip}") });
                    }
                    match track {
                        Some(t) if t.within(&view) => ui.switch(&format!("switch:plugin:{}:{entry}", p.tab), t, on, super::super::KEY),
                        Some(_) => {}
                        None => _ = ui.text_in(mark, Rect { x: label.x + label.w - mw, ..label }, small, if confirm { RED } else { DIM }, mark_font, Some(view)),
                    }
                    let said = match k {
                        3 => format!("Remove variable {text}"),
                        5 => format!("Plugin {text}"),
                        6 => format!("Subagent {text}"),
                        _ => format!("Remove {} {text}", HEADS[k]),
                    };
                    ui.describe(key, if k == 5 { Role::CheckBox } else { Role::Button }, said, shown);
                    let node = ui.access.len() - 1;
                    ui.access[node].value = if confirm { Some("press again to remove".into()) } else { (k == 5).then(|| if on { "on" } else { "off" }.to_string()) };
                    match (k, doc.as_mut().filter(|_| picked)) {
                        (5, Some(v)) => {
                            let same = above.is_some_and(|l| ex.under[l]["enabledPlugins"][entry.as_str()] == !on);
                            cs::set(v, &["enabledPlugins", entry.as_str()], (!same).then_some(Value::Bool(!on)));
                            changed = true;
                        }
                        (6, Some(_)) => p.sub = if open { None } else { Some(ex.agents[j].name.clone()) },
                        (3..=4, Some(_)) if !confirm => self.removing = Some((asked, ui.time)),
                        (_, Some(v)) => {
                            cs::remove(v, k, j);
                            (changed, self.removing) = (true, None);
                        }
                        (_, None) => {}
                    }
                }
                Line::Field(j, f) if f < FIELDS.len() => {
                    let a = &ex.agents[j];
                    let (name, _, about) = FIELDS[f];
                    let value = [&a.description, &a.model, &a.tools][f];
                    let nw = ui.text_in(name, nested, size, DIM, Font::Text, Some(view)) + ui.px(12.0);
                    let fitted = if value.is_empty() { UNSET[f].to_string() } else { ui.fit(value, size, Font::Text, nested.w - nw) };
                    ui.text_in(&fitted, Rect { x: nested.x + nw, ..nested }, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, &if fitted == *value || value.is_empty() { format!("{about}. Click to change") } else { format!("{value}. Click to change") });
                    ui.describe(key, Role::Button, format!("{name} of {}", a.name), shown);
                    ui.access[node].value = Some(value.clone());
                    if picked {
                        (p.adding, p.row) = (Some(EDITING + f), Some(i));
                        ui.set_input(p.input, value);
                    }
                }
                Line::Field(j, f) => {
                    let a = &ex.agents[j];
                    let removes = f > FIELDS.len();
                    let asked = format!("{}", a.path.display());
                    let confirm = removes && self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                    let (said, tone) = match (removes, confirm) {
                        (false, _) => ("Edit the prompt…".to_string(), TEXT),
                        (true, false) => ("Remove this subagent".to_string(), TEXT),
                        (true, true) => (format!("Click again to delete {}.md", a.name), RED),
                    };
                    ui.text_in(&said, nested, size, tone, Font::Text, Some(view));
                    ui.hint(shown, &if removes { format!("Deletes {}", privacy::place(&a.path)) } else { format!("Opens {} in your editor", privacy::place(&a.path)) });
                    ui.describe(key, Role::Button, format!("{said} {}", a.name), shown);
                    match (picked, removes, confirm) {
                        (true, false, _) => _ = crate::platform::open(&a.path),
                        (true, true, false) => self.removing = Some((asked, ui.time)),
                        (true, true, true) if !demo => {
                            let removed = std::fs::remove_file(&a.path);
                            (self.notice_ok, self.notice) = match removed {
                                Ok(()) => (true, Some(format!("Deleted the subagent {}", a.name))),
                                Err(e) => (false, Some(format!("Could not delete it: {e}"))),
                            };
                            (self.removing, p.sub, p.extras) = (None, None, None);
                        }
                        _ => {}
                    }
                }
                Line::Found(LOADING) => {
                    ui.loading("Loading the plugin list…", nested, size, DIM, Some(view));
                    ui.describe(key, Role::Label, "Loading the plugin list", shown);
                }
                Line::Found(n) => {
                    let (id, about) = &found[n];
                    let name = ui.fit(id, size, Font::Text, nested.w);
                    let nw = ui.text_in(&name, nested, size, TEXT, Font::Text, Some(view)) + ui.px(12.0);
                    let rest = ui.fit(about, size, Font::Text, (nested.w - nw).max(0.0));
                    ui.text_in(&rest, Rect { x: nested.x + nw, ..nested }, size, DIM, Font::Text, Some(view));
                    ui.hint(shown, &if about.is_empty() { format!("Click to install {id}") } else { format!("{about}. Click to install") });
                    ui.describe(key, Role::Button, format!("Install {id}"), shown);
                    if picked && !demo {
                        self.install_plugin(id, scope, p.folder.clone());
                        p.adding = None;
                        ui.set_input(p.input, "");
                    }
                }
                Line::Add(k) => {
                    ui.text_in(ADDS[k], label, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, ADD_TIPS[k]);
                    ui.describe(key, Role::Button, ADDS[k].trim_end_matches('…'), shown);
                    if picked {
                        (p.adding, p.row) = (Some(k), Some(i));
                        ui.set_input_in(p.input, "", if k <= 4 { Font::Mono } else { Font::Text });
                        if k == 5 && !demo {
                            self.load_catalog();
                        }
                    }
                }
                Line::All => self.update_all_row(ui, &ex.installs, (label, shown, view), picked, p.folder.clone()),
                Line::Open => {
                    ui.text_in("Open the file…", label, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, &format!("Other keys stay as they are. {}", privacy::place(&path)));
                    ui.describe(key, Role::Button, format!("Open {}", privacy::place(&path)), shown);
                    if picked {
                        if !path.exists() && !demo {
                            _ = path.parent().map(std::fs::create_dir_all);
                            _ = std::fs::write(&path, "{}\n");
                        }
                        p.doc = None;
                        _ = crate::platform::open(&path);
                    }
                }
            }
            if focused && p.row == Some(i) {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        ui.alpha = solid;
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        if let Some((c, anchor, mut menu)) = p.menu.take() {
            let (_, keys, list) = choices[c];
            let items: Vec<String> = std::iter::once("Not set").chain(list.iter().map(|x| x.0)).map(String::from).collect();
            let widest = items.iter().map(|i| ui.measure(i, ui.px(13.0), Font::Text)).fold(0.0, f32::max);
            match ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items) {
                Some(i) => {
                    menu.closing = true;
                    let to = i.checked_sub(1).map(|n| list[n].1);
                    if let Some(v) = doc.as_mut().filter(|v| cs::text_at(v, keys).as_deref() != to) {
                        cs::set(v, keys, to.map(|t| if switches.contains(&c) { Value::Bool(t == "true") } else { t.into() }));
                        changed = true;
                    }
                }
                None if !menu.closing && (!focused || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(view.x, anchor.y - ui.px(S4), view.w, row))) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                p.menu = Some((c, anchor, menu));
            }
        }
        if let Some(v) = doc.filter(|_| changed) {
            let before = p.doc.as_ref().and_then(|d| d.1.clone().ok());
            if self.keep_settings(&path, before, &v) {
                p.doc = Some((path, Ok(v), ui.time));
            }
        }
    }
}
