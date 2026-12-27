use super::library_card::{Traits, sorted};
use super::*;
use crate::agents::skills::{self as sk, Install};

pub(super) const PUZZLE: &str = "\u{EA86}";
const SECTIONS: [&str; 5] = ["Skills", "Browse", "Plugins", "Marketplaces", "Hooks"];
const SECTION_TIPS: [&str; 5] = [
    "Your own skills, the project's, and the ones plugins bring",
    "Find a skill on skills.sh or a plugin in your marketplaces and install it",
    "Turn plugins on or off in each scope, update and uninstall them",
    "Where plugins come from: add, update, remove and browse",
    "Commands Claude Code runs on its events",
];
const ALL: &str = "*";
const ADDING: &str = "+";

#[derive(Default)]
pub(super) struct Hub {
    pub markets: Option<Result<Vec<sk::Market>, String>>,
    pub busy: HashMap<String, String>,
    pub failed: HashMap<String, String>,
    /// The skill folders last read off the UI thread, with the folders they were read from.
    pub scan: Option<(Vec<PathBuf>, Vec<sk::Skill>, Vec<Install>)>,
    scanning: bool,
    public: Option<Result<Vec<sk::Public>, String>>,
    searching: bool,
    asked: Option<String>,
    hits: Vec<(String, String)>,
}

pub(super) fn lock(hub: &Mutex<Hub>) -> std::sync::MutexGuard<'_, Hub> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

fn kill_button(ui: &mut Ui, right: f32, r: Rect, view: Rect, red: bool) -> Rect {
    let k = Rect::new(right - ui.px(26.0), r.y + ui.px(4.0), ui.px(26.0), r.h - ui.px(8.0));
    ui.button(k);
    let (small, w) = (ui.px(12.0), ui.measure(CROSS, ui.px(12.0), Font::Icon));
    ui.text_in(CROSS, Rect { x: k.x + (k.w - w) * 0.5, ..k }, small, if red { RED } else { DIM }, Font::Icon, Some(view));
    k
}

impl Shell {
    pub fn toggle_skills(&mut self, ui: &mut Ui, folder: Option<PathBuf>, plugins: bool) {
        if let Some(p) = self.panels.last_mut().filter(|p| (if plugins { p.plugins } else { p.skills }) && self.open) {
            (p.closing, self.open) = (true, false);
            return;
        }
        let folder = self.skills_folder(folder);
        self.focus_on(ui, "", Panel { skills: !plugins, plugins, ..Panel::default() });
        if let Some(p) = self.panels.last_mut() {
            p.folder = folder.clone();
        }
        self.plugin_job(folder, None, |_, _| Ok(String::new()));
    }

    pub(super) fn skills_folder(&self, folder: Option<PathBuf>) -> Option<PathBuf> {
        // shortcut: a remote folder shows only this computer's skills, plugins and hooks, until the card goes through crate::remote
        let folder = folder.filter(|f| crate::remote::split(f).is_none());
        match &self.repos.demo {
            Some(_) => folder.as_deref().and_then(crate::agents::demo::project_home).or(folder),
            None => folder,
        }
    }

    pub(super) fn scan_skills(&self, dirs: &[PathBuf], user: &Option<PathBuf>) {
        if std::mem::replace(&mut lock(&self.skills).scanning, true) {
            return;
        }
        let (hub, dirs, user) = (self.skills.clone(), dirs.to_vec(), user.clone());
        // reading every skill folder can take longer than a frame, so it is done off the UI thread
        let scan = move || {
            let installs = sk::installed(user.as_deref());
            let mut skills: Vec<sk::Skill> = dirs.iter().zip(["user", "project"]).flat_map(|(d, s)| sk::list(d, s)).collect();
            skills.extend(sk::plugin_skills(&installs));
            let mut h = lock(&hub);
            (h.scan, h.scanning) = (Some((dirs, skills, installs)), false);
        };
        if cfg!(test) { scan() } else { _ = std::thread::spawn(scan) }
    }

    // The demo keeps its skills, plugins and settings under the private APPDATA.
    pub(super) fn skills_root(&self) -> Option<PathBuf> {
        if cfg!(test) {
            return Some(std::env::temp_dir().join(format!("nova-skills-home-{}", std::process::id())));
        }
        self.repos.demo.as_ref().and_then(|_| crate::agents::demo::claude_home()).or_else(|| self.config_dir.clone())
    }

    pub(super) fn plugin_job(&mut self, folder: Option<PathBuf>, task: Option<(String, &'static str)>, job: impl FnOnce(&[(String, String)], &Mutex<Hub>) -> Result<String, String> + Send + 'static) {
        if cfg!(test) {
            return lock(&self.skills).markets = Some(Ok(Vec::new()));
        }
        if self.repos.demo.is_some() {
            match task {
                Some(_) => (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into())),
                None => lock(&self.skills).markets = Some(Ok(crate::agents::demo::markets())),
            }
            return;
        }
        let (hub, ran, env) = (self.skills.clone(), self.ran.clone(), self.config.agent_env());
        if let Some((name, doing)) = &task {
            let mut h = lock(&hub);
            h.busy.insert(name.clone(), doing.to_string());
            h.failed.remove(name);
        }
        std::thread::spawn(move || {
            let done = job(&env, &hub);
            let listed = sk::markets(|args| crate::agents::slash::cli(args, folder.as_deref(), &env));
            let mut h = lock(&hub);
            if let Some((name, _)) = task {
                h.busy.remove(&name);
                if let Err(e) = &done {
                    h.failed.insert(name, e.clone());
                }
                ran.lock().unwrap_or_else(|e| e.into_inner()).push(done);
            }
            h.markets = Some(listed);
        });
    }

    pub(super) fn plugin_cli(&mut self, name: &str, args: Result<Vec<String>, String>, doing: &'static str, said: String, folder: Option<PathBuf>) {
        let args = match args {
            Ok(a) => a,
            Err(e) => return (self.notice_ok, self.notice) = (false, Some(e)),
        };
        let here = folder.clone();
        self.plugin_job(folder, Some((name.into(), doing)), move |env, _| crate::agents::slash::cli(&args, here.as_deref(), env).map(|_| said));
    }

    pub(super) fn show_skill_file(&mut self, ui: &mut Ui, p: &mut Panel, path: Option<PathBuf>) {
        if let Some(f) = p.file.take() {
            if f.edited { p.kept.push(f) } else { self.spare.push(f.input) }
        }
        let Some(path) = path else { return };
        let key = path.display().to_string();
        if let Some(i) = p.kept.iter().position(|f| f.key == key) {
            p.file = Some(p.kept.remove(i));
            return;
        }
        let input = self.spare.pop().unwrap_or_else(|| ui.new_input());
        p.file = Some(FileView::open(ui, input, key, path));
    }

    pub(super) fn skills_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        let tab_h = ui.px(ROW_LIST + S8);
        let own = if p.plugins { 2..SECTIONS.len() } else { 0..2 };
        let (names, tips) = (&SECTIONS[own.clone()], &SECTION_TIPS.map(String::from)[own.clone()]);
        let free = focused && p.adding.is_none() && p.file.as_ref().is_none_or(|f| !f.focus);
        let step = free.then(|| self.tab_step(ui)).flatten().map(|s| cycle(p.section, s, names.len()));
        let pos = p.section_glide.toward(p.section as f32, ui.motion_dt());
        if let Some(i) = pills(ui, names, p.section, pos, area, "skills-section", tips).or(step) {
            (p.section, p.tab, p.row, p.adding, p.scroll, p.sub, p.doc, p.extras, p.menu) = (i, 0, None, None, Scroll::default(), None, None, None, None);
            self.show_skill_file(ui, p, None);
        }
        let body = Rect { y: area.y + tab_h, h: (area.h - tab_h).max(0.0), ..area };
        match own.start + p.section {
            0 => self.skills_list(ui, p, body, focused),
            1 => self.browse_list(ui, p, ui.bleed(body), focused),
            3 => self.markets_list(ui, p, ui.bleed(body), focused),
            s => self.claude_card(ui, p, body, focused, Some(if s == 2 { 5 } else { 4 })),
        }
        p.scroll.content += tab_h;
    }

    fn skills_list(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool) {
        #[derive(Clone, Copy, PartialEq)]
        enum Line {
            Head(usize),
            Empty(usize),
            Skill(usize),
            File(usize, usize),
            Delete(usize),
            Create,
        }
        const HEADS: [&str; 3] = ["Your skills", "Project skills", "From plugins, read-only"];
        const EMPTY: [&str; 2] = ["No skills of your own yet", "No skills in this project yet"];
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let demo = self.repos.demo.is_some();
        self.refresh_accounts();
        let user = self.skills_root();
        let shares = self.share_survey(ui.time);
        let dirs: Vec<PathBuf> = (0..2).map_while(|s| sk::dir(s, p.folder.as_deref(), user.as_deref())).collect();
        if dirs.is_empty() {
            return;
        }
        p.tab = p.tab.min(dirs.len() - 1);
        let key = PathBuf::from("skills");
        let stale = p.extras.as_ref().is_none_or(|e| e.0 != key || ui.time - e.1 > 2.0 || e.1 < self.ran_at);
        if stale {
            self.scan_skills(&dirs, &user);
        }
        if let Some((_, skills, installs)) = lock(&self.skills).scan.take_if(|s| s.0 == dirs) {
            p.extras = Some((key.clone(), ui.time, Extras { skills, installs, ..Extras::default() }));
        }
        if let Some(f) = p.file.as_mut() {
            let title = dirs.iter().find_map(|d| f.path.strip_prefix(d).ok()).map_or(f.path.display().to_string(), |r| r.display().to_string());
            let event = f.draw(ui, view, &title, focused, self.config.key("save"), self.config.vim, demo);
            let typing = f.focus;
            match event {
                Some(editor::Event::Close) => self.show_skill_file(ui, p, None),
                Some(editor::Event::Notice(ok, said)) => (self.notice_ok, self.notice) = (ok, Some(said)),
                None if focused && !typing && ui.key(NamedKey::Escape) => self.show_skill_file(ui, p, None),
                None => {}
            }
            p.scroll.content = ui.px(4000.0);
            return;
        }
        let view = ui.bleed(view);
        let Some(all) = p.extras.as_ref().filter(|e| e.0 == key).map(|e| e.2.skills.clone()) else {
            let at = Rect::new(view.x + ui.px(8.0), view.y, view.w - ui.px(16.0), row);
            ui.loading("Reading your skills…", at, size, DIM, Some(view));
            ui.describe("skills-loading", Role::Label, "Reading your skills…", at.intersect(&view));
            p.scroll.content = row;
            return;
        };
        let sub = p.sub.clone();
        let opened = |s: &sk::Skill| sub.as_deref() == Some(s.dir.to_string_lossy().as_ref());
        let traits: Vec<Traits> = all.iter().map(|s| Traits { name: s.name.clone(), n: s.edited, ..Traits::default() }).collect();
        let order = sorted(self.library.by(1, 0), &traits);
        let (mut lines, mut folds) = (Vec::new(), Vec::new());
        for (s, scope) in ["user", "project"].iter().enumerate().take(dirs.len()) {
            lines.push(Line::Head(s));
            let mine: Vec<usize> = order.iter().copied().filter(|&i| all[i].scope == *scope).collect();
            if mine.is_empty() {
                lines.push(Line::Empty(s));
            }
            for i in mine {
                lines.push(Line::Skill(i));
                folds.resize(lines.len(), 1.0);
                let e = ui.collapse(&format!("fold:skill:{}", all[i].dir.display()), opened(&all[i]));
                if e > 0.0 {
                    lines.extend((0..all[i].files.len()).map(|f| Line::File(i, f)));
                    lines.push(Line::Delete(i));
                    folds.resize(lines.len(), e);
                }
            }
        }
        lines.push(Line::Create);
        let plugged: Vec<usize> = order.into_iter().filter(|&i| all[i].scope.contains('@')).collect();
        if !plugged.is_empty() {
            lines.push(Line::Head(2));
            lines.extend(plugged.into_iter().map(Line::Skill));
        }
        if std::mem::take(&mut p.reveal) {
            p.row = lines.iter().position(|l| matches!(l, Line::Skill(n) if opened(&all[*n])));
            p.scroll.target = p.row.map_or(0.0, |i| i as f32 * row);
        }
        let usable = |l: &Line| match l {
            Line::Skill(i) => !all[*i].scope.contains('@'),
            Line::File(..) | Line::Delete(_) | Line::Create => true,
            _ => false,
        };
        let keyed = focused && p.adding.is_none();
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
        let mut open = None;
        if p.adding.is_some() && focused {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                let text = ui.inputs[p.input].text().trim().to_string();
                match sk::create(&dirs[p.tab], &text) {
                    _ if text.is_empty() => p.adding = None,
                    Ok(file) => {
                        let name = text.split(':').next().unwrap_or_default().trim().to_string();
                        (self.notice_ok, self.notice) = (true, Some(format!("Created the skill {name}: new chats can use it")));
                        (p.adding, p.extras, p.sub) = (None, None, file.parent().map(|d| d.to_string_lossy().into_owned()));
                        ui.set_input(p.input, "");
                        open = Some(file);
                    }
                    Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                }
            }
        }
        let mut remove = None;
        folds.resize(lines.len(), 1.0);
        let (tops, tall) = fold_tops(&folds, row);
        let y0 = ui.scroll_top(&mut p.scroll, view, tall + ui.px(S8));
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
            let nested = Rect { x: label.x + ui.px(16.0), w: label.w - ui.px(16.0), ..label };
            let typing = line == Line::Create && p.adding.is_some();
            let picked = usable(&line) && !typing && (ui.clicked(shown) || (activate && p.row == Some(i)));
            if usable(&line) && (typing || ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            match line {
                Line::Head(h) => {
                    ui.text_in(HEADS[h], Rect { y: r.y + ui.px(4.0), ..label }, small, DIM, Font::Text, Some(view));
                    if let Some(d) = dirs.get(h) {
                        ui.hint(shown, &crate::privacy::place(d));
                    }
                    ui.describe(format!("skills-head:{h}"), Role::Heading, HEADS[h], shown);
                }
                Line::Empty(s) => {
                    ui.text_in(EMPTY[s], label, size, DIM, Font::Text, Some(view));
                    ui.describe(format!("skills-none:{s}"), Role::Label, EMPTY[s], shown);
                }
                Line::Skill(n) => {
                    let s = &all[n];
                    let plugin = s.scope.split_once('@').map(|(name, _)| name);
                    let (mark, font) = match plugin {
                        Some(name) => (name, Font::Text),
                        None if opened(s) => (CHEVRON_UP, Font::Icon),
                        None => (CHEVRON_DOWN, Font::Icon),
                    };
                    let mark = ui.fit(mark, small, font, label.w * 0.3);
                    let mut mw = ui.measure(&mark, small, font);
                    ui.text_in(&mark, Rect { x: label.x + label.w - mw, ..label }, small, DIM, font, Some(view));
                    let folder = s.dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                    let shared = shares.as_ref().filter(|_| s.scope == "user").and_then(|(v, _)| v.skills.get(&folder)).filter(|v| !v.is_empty());
                    let sharing = shares.as_ref().is_some_and(|(_, d)| d.contains(&format!("skill:{folder}")));
                    let asked = format!("share:{}", s.dir.display());
                    let sure = self.removing.as_ref().is_some_and(|(k, t)| *k == asked && ui.time - t < CONFIRM_SECS);
                    let share = shared.filter(|_| !sharing).and_then(share_row::act).map(|a| {
                        let word = match a {
                            share_row::Act::Push => "Share",
                            share_row::Act::Replace if sure => "Click again to replace",
                            share_row::Act::Replace => "Replace theirs",
                            share_row::Act::TakeBack => "Take back",
                        };
                        let c = word_chip(ui, word, label.x + label.w - mw - ui.px(S12), r, view);
                        mw = label.x + label.w - c.x;
                        (c, a)
                    });
                    let on_chip = share.as_ref().is_some_and(|(c, _)| ui.hovered(*c));
                    let text = Rect { w: (label.w - mw - ui.px(12.0)).max(0.0), ..label };
                    let name = ui.fit(&s.name, size, Font::Text, text.w * 0.45);
                    let nw = ui.text_in(&name, text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                    let (rest, tone) = s.error.as_ref().map_or((s.description.clone(), DIM), |e| (e.clone(), RED));
                    let rest = match shared {
                        Some(_) if sharing => format!("sharing… · {rest}"),
                        Some(st) => format!("{} · {rest}", share_row::count(ui, &format!("skill:{}", s.name), st)),
                        None => rest,
                    };
                    let fitted = ui.fit(&rest, small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&fitted, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, tone, Font::Text, Some(view));
                    let tip = match plugin {
                        Some(_) => format!("{rest}. Comes with the plugin {}, so it is not edited here", s.scope),
                        None => format!("{rest}. {}. Click to show its files", crate::privacy::place(&s.dir)),
                    };
                    ui.hint(shown, tip.trim_start_matches(". "));
                    ui.describe(format!("skill:{}:{}", s.scope, s.name), if plugin.is_some() { Role::Label } else { Role::Button }, format!("Skill {}, {rest}", s.name), shown);
                    let node = ui.access.len() - 1;
                    ui.access[node].value = plugin.is_none().then(|| if opened(s) { "open" } else { "closed" }.into());
                    if let (Some((c, a)), Some(st)) = (share, shared) {
                        let what = match a {
                            share_row::Act::Push => format!("Copies the {folder} folder to each CLI that misses it"),
                            share_row::Act::Replace => "A CLI has a different folder of this name: replacing moves it to the Recycle Bin".to_string(),
                            share_row::Act::TakeBack => "Moves the copies Nova added to the Recycle Bin; copies changed by hand stay".to_string(),
                        };
                        ui.hint(c, &format!("{what}. {}", share_row::detail(st)));
                        ui.describe(format!("skill-share:{folder}"), Role::Button, format!("{}, {}", what.split(':').next().unwrap_or_default(), share_row::detail(st)), c);
                        if ui.clicked(c) {
                            match a {
                                share_row::Act::Replace if !sure => self.removing = Some((asked, ui.time)),
                                a => {
                                    self.removing = None;
                                    self.share_skill(&folder, a);
                                }
                            }
                        }
                    }
                    if picked && !on_chip {
                        p.sub = if opened(s) { None } else { Some(s.dir.to_string_lossy().into_owned()) };
                    }
                }
                Line::File(n, f) => {
                    let (s, path) = (&all[n], &all[n].files[f]);
                    let rel = path.strip_prefix(&s.dir).map_or(path.display().to_string(), |r| r.display().to_string());
                    let fitted = ui.fit(&rel, small, Font::Mono, nested.w);
                    ui.text_in(&fitted, nested, small, TEXT, Font::Mono, Some(view));
                    ui.hint(shown, &format!("{}. Click to edit it here", crate::privacy::place(&path)));
                    ui.describe(format!("skill-file:{}:{rel}", s.name), Role::Button, format!("Edit {rel} of {}", s.name), shown);
                    if picked {
                        open = Some(path.clone());
                    }
                }
                Line::Delete(n) => {
                    let s = &all[n];
                    let asked = format!("skill:{}", s.dir.display());
                    let confirm = self.removing.as_ref().is_some_and(|(k, t)| *k == asked && ui.time - t < CONFIRM_SECS);
                    let (said, tone) = if confirm { (format!("Click again to move {} to the Recycle Bin", s.name), RED) } else { ("Delete this skill…".to_string(), TEXT) };
                    let fitted = ui.fit(&said, size, Font::Text, nested.w);
                    ui.text_in(&fitted, nested, size, tone, Font::Text, Some(view));
                    ui.hint(shown, &format!("Moves {} to the Recycle Bin", crate::privacy::place(&s.dir)));
                    ui.describe(format!("skill-delete:{}", s.name), Role::Button, said, shown);
                    if picked && confirm {
                        remove = Some(n);
                    } else if picked {
                        self.removing = Some((asked, ui.time));
                    }
                }
                Line::Create => {
                    let chip = word_chip(ui, &format!("{} skill", sk::SCOPES[p.tab]), label.x + label.w, r, view);
                    ui.hint(chip, "Where it is saved: User in ~/.claude/skills for every folder, Project in this folder's .claude/skills. Click to change");
                    ui.describe("skill-scope", Role::Button, format!("{} skill", sk::SCOPES[p.tab]), chip);
                    let on_chip = ui.hovered(chip);
                    if ui.clicked(chip) {
                        p.tab = (p.tab + 1) % dirs.len();
                    }
                    let area = Rect { w: (chip.x - label.x - ui.px(8.0)).max(0.0), ..label };
                    if typing {
                        let what = "A lowercase name, a colon, then what the skill does and when to use it. Enter creates it, Esc cancels";
                        connector_field(ui, p.input, (area, r, view), focused, "name: what it does and when Claude should use it", ("skill-field", what));
                        if ui.input.pressed && !ui.hovered(shown) {
                            p.adding = None;
                        }
                    } else {
                        ui.text_in("Create a skill…", area, size, TEXT, Font::Text, Some(view));
                        ui.hint(Rect { w: area.w, ..shown }, "A name of lowercase letters, digits and hyphens, then what it does; it opens to edit");
                        ui.describe("skill-create", Role::Button, "Create a skill", Rect { w: area.w, ..shown });
                        if picked && !on_chip {
                            (p.adding, p.row) = (Some(0), Some(i));
                            ui.set_input_in(p.input, "", Font::Text);
                        }
                    }
                }
            }
            if focused && p.row == Some(i) {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        ui.alpha = solid;
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        if let Some(path) = open {
            self.show_skill_file(ui, p, Some(path));
        }
        if let Some(s) = remove.map(|n| &all[n]) {
            let base = &dirs[(s.scope == "project") as usize];
            let gone = sk::delete(&s.dir, base, |d| if demo || cfg!(test) { std::fs::remove_dir_all(d).is_ok() } else { crate::platform::recycle(d) });
            (self.notice_ok, self.notice) = match gone {
                Ok(()) => (true, Some(format!("Moved the skill {} to the Recycle Bin", s.name))),
                Err(e) => (false, Some(e)),
            };
            for f in std::mem::take(&mut p.kept) {
                if f.path.starts_with(&s.dir) { self.spare.push(f.input) } else { p.kept.push(f) }
            }
            (self.removing, p.sub, p.extras) = (None, None, None);
        }
    }

    fn skill_search(&mut self, query: &str) {
        let hub = self.skills.clone();
        let q = query.to_lowercase();
        let mut h = lock(&hub);
        let plugins = h.markets.iter().flatten().flatten().flat_map(|m| m.plugins.iter().map(move |(name, about)| (format!("{name}@{}", m.name), about.clone())));
        h.hits = if q.chars().count() < 2 { Vec::new() } else { plugins.filter(|(id, about)| id.to_lowercase().contains(&q) || about.to_lowercase().contains(&q)).take(20).collect() };
        h.asked = Some(query.to_string());
        if cfg!(test) || self.repos.demo.is_some() {
            (h.searching, h.public) = (false, Some(Ok(crate::agents::demo::public_skills().into_iter().filter(|s| s.name.contains(&q) || s.source.contains(&q)).collect())));
            return;
        }
        h.searching = true;
        drop(h);
        let (url, query) = (sk::public_url(query), query.to_string());
        std::thread::spawn(move || {
            let got = crate::update::curl(&["--max-time", "20", "-H", "User-Agent: nova", &url]).ok_or("Could not reach skills.sh".to_string());
            let found = got.and_then(|b| sk::public(&String::from_utf8_lossy(&b)));
            let mut h = lock(&hub);
            if h.asked.as_deref() == Some(&query) {
                (h.public, h.searching) = (Some(found), false);
            }
        });
    }

    fn browse_list(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool) {
        #[derive(Clone, Copy, PartialEq)]
        enum Line {
            Search,
            Note,
            Head(&'static str),
            Plugin(usize),
            Skill(usize),
        }
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        self.refresh_accounts();
        let user = self.skills_root();
        let key = PathBuf::from("browse");
        if p.extras.as_ref().is_none_or(|e| e.0 != key || ui.time - e.1 > 2.0 || e.1 < self.ran_at) {
            let have = sk::dir(0, None, user.as_deref()).and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            p.extras = Some((key, ui.time, Extras { installs: sk::installed(user.as_deref()), have, ..Extras::default() }));
        }
        let (installs, have) = p.extras.as_ref().map(|e| (e.2.installs.clone(), e.2.have.clone())).unwrap_or_default();
        if { let h = lock(&self.skills); h.asked.as_deref() != Some(&p.search) && h.markets.is_some() } {
            self.skill_search(&p.search);
        }
        let (public, searching, hits, busy, failed) = {
            let h = lock(&self.skills);
            (h.public.clone(), h.searching, h.hits.clone(), h.busy.clone(), h.failed.clone())
        };
        let list = public.as_ref().and_then(|f| f.as_ref().ok()).cloned().unwrap_or_default();
        let note = match &public {
            _ if searching => Some(("Asking skills.sh…".to_string(), DIM)),
            None => Some(("Loading…".to_string(), DIM)),
            Some(Err(e)) => Some((format!("Could not list the skills: {e}"), RED)),
            Some(Ok(v)) if v.is_empty() && hits.is_empty() => Some((format!("Nothing found for “{}”", p.search), DIM)),
            _ => None,
        };
        let by = self.library.by(1, 1);
        let order = |names: Vec<String>| sorted(by, &names.into_iter().map(|name| Traits { name, ..Traits::default() }).collect::<Vec<_>>());
        let mut lines = vec![Line::Search];
        lines.extend(note.iter().map(|_| Line::Note));
        if !hits.is_empty() {
            lines.push(Line::Head("Plugins in your marketplaces"));
            lines.extend(order(hits.iter().map(|h| h.0.clone()).collect()).into_iter().map(Line::Plugin));
        }
        if !list.is_empty() && !searching {
            lines.push(Line::Head(if p.search.chars().count() < 2 { "Most installed on skills.sh" } else { "Skills on skills.sh" }));
            lines.extend(order(list.iter().map(|s| s.name.clone()).collect()).into_iter().map(Line::Skill));
        }
        let usable = |l: &Line| !matches!(l, Line::Note | Line::Head(_));
        let keyed = focused && p.adding.is_none();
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
        let activate = keyed && ui.key(NamedKey::Enter);
        let y0 = ui.scroll_top(&mut p.scroll, view, lines.len() as f32 * row + ui.px(S8));
        for (i, &line) in lines.iter().enumerate() {
            let r = Rect::new(view.x, y0 + i as f32 * row, view.w, row);
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let inset = ui.px(8.0);
            let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            let picked = usable(&line) && (ui.clicked(shown) || (activate && p.row == Some(i)));
            if usable(&line) && (ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let entry = match line {
                Line::Search => {
                    let said = if p.search.is_empty() { "Search skills.sh…".to_string() } else { format!("Results for “{}”", p.search) };
                    ui.text_in(FIND, label, small, DIM, Font::Icon, Some(view));
                    let fitted = ui.fit(&said, size, Font::Text, label.w - ui.px(S24));
                    ui.text_in(&fitted, Rect { x: label.x + ui.px(S24), w: label.w - ui.px(S24), ..label }, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, "Type in the box above, then pick Search skills.sh. The words are sent to skills.sh");
                    ui.describe("skill-search", Role::Button, said, shown);
                    if picked {
                        self.library_ask(ui, &p.search);
                    }
                    None
                }
                Line::Note => {
                    let (said, tone) = note.clone().unwrap_or_default();
                    if tone == DIM && (searching || public.is_none()) {
                        ui.loading(&said, label, size, tone, Some(view));
                    } else {
                        let fitted = ui.fit(&said, size, Font::Text, label.w);
                        ui.text_in(&fitted, label, size, tone, Font::Text, Some(view));
                        ui.hint(shown, &said);
                    }
                    ui.describe("browse-note", if tone == RED { Role::Alert } else { Role::Label }, said, shown);
                    None
                }
                Line::Head(said) => {
                    ui.text_in(said, label, small, DIM, Font::Text, Some(view));
                    ui.describe(format!("browse-head:{said}"), Role::Label, said, shown);
                    None
                }
                Line::Plugin(k) => {
                    let (id, about) = &hits[k];
                    let tip = if about.is_empty() { id.clone() } else { format!("{id}. {about}") };
                    Some((id.split('@').next().unwrap_or(id).to_string(), about.clone(), id.clone(), installs.iter().any(|x| x.id == *id), format!("{tip}. Install adds the plugin for you in every folder"), None))
                }
                Line::Skill(k) => {
                    let s = &list[k];
                    let rest = format!("{} · {} installs", s.source, inspect::count(s.installs));
                    let tip = format!("skills.sh/{}/{}. Install copies it into your skills folder with npx skills add. Read a skill before you use it: it runs with the agent's permissions", s.source, s.name);
                    Some((s.name.clone(), rest, format!("skill:{}/{}", s.source, s.name), have.contains(&s.name), tip, Some(s.clone())))
                }
            };
            if let Some((name, about, id, installed, tip, skill)) = entry {
                let mut right = label.x + label.w;
                let chip = match busy.get(&id) {
                    _ if installed => {
                        let w = ui.measure("Installed", small, Font::Text);
                        ui.text_in("Installed", Rect { x: right - w, w, ..label }, small, DIM, Font::Text, Some(view));
                        right -= w + ui.px(8.0);
                        None
                    }
                    Some(doing) => {
                        right = ui.loading_before(doing, right, label, small, DIM, Some(view)) - ui.px(8.0);
                        None
                    }
                    None => Some(word_chip(ui, "Install", right, r, view)),
                };
                right = chip.map_or(right, |c| c.x - ui.px(8.0));
                let text = Rect { w: (right - label.x).max(0.0), ..label };
                let (rest, tone) = failed.get(&id).map_or((about, DIM), |e| (e.clone(), RED));
                let shown_name = ui.fit(&name, size, Font::Text, text.w * 0.45);
                let nw = ui.text_in(&shown_name, text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                let fitted = ui.fit(&rest, small, Font::Text, (text.w - nw).max(0.0));
                ui.text_in(&fitted, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, tone, Font::Text, Some(view));
                ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &if tone == RED { rest.clone() } else { tip });
                ui.describe(format!("browse:{id}"), Role::Label, format!("{name}, {rest}{}", if installed { ", installed" } else { "" }), shown);
                if let Some(c) = chip {
                    ui.hint(c, if skill.is_some() { "Copies it into your skills folder; new chats load it" } else { "Installs it for you in every folder; new chats load it" });
                    ui.describe(format!("browse-install:{id}"), Role::Button, format!("Install {name}"), c);
                    if ui.clicked(c) || (activate && p.row == Some(i)) {
                        match skill {
                            Some(s) => {
                                let user = user.clone();
                                self.plugin_job(p.folder.clone(), Some((id, "Installing…")), move |env, _| sk::public_add(&s, env, user.as_deref()));
                            }
                            None => self.plugin_cli(&id, sk::plugin_args("install", &id, "user"), "Installing…", format!("Installed {id}: new chats load it"), p.folder.clone()),
                        }
                    }
                }
            }
            if focused && p.row == Some(i) {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
    }

    fn markets_list(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool) {
        #[derive(Clone, Copy, PartialEq)]
        enum Line {
            Note,
            Market(usize),
            Plugin(usize, usize),
            Add,
        }
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        self.refresh_accounts();
        let user = self.skills_root();
        let key = PathBuf::from("markets");
        if p.extras.as_ref().is_none_or(|e| e.0 != key || ui.time - e.1 > 2.0 || e.1 < self.ran_at) {
            p.extras = Some((key, ui.time, Extras { installs: sk::installed(user.as_deref()), ..Extras::default() }));
        }
        let installs = p.extras.as_ref().map(|e| e.2.installs.clone()).unwrap_or_default();
        let (markets, busy, failed) = {
            let h = lock(&self.skills);
            (h.markets.clone(), h.busy.clone(), h.failed.clone())
        };
        let list = markets.as_ref().and_then(|m| m.as_ref().ok()).cloned().unwrap_or_default();
        let note = match &markets {
            None => Some(("Loading…".to_string(), DIM)),
            Some(Err(e)) => Some((format!("Could not list the marketplaces: {e}"), RED)),
            Some(Ok(v)) if v.is_empty() => Some(("No marketplaces added yet; Claude Code's own directory is always there".to_string(), DIM)),
            _ => None,
        };
        let mut lines: Vec<Line> = note.iter().map(|_| Line::Note).collect();
        let mut folds = Vec::new();
        let traits: Vec<Traits> = list.iter().map(|m| Traits { name: m.name.clone(), n: m.plugins.len() as u64, ..Traits::default() }).collect();
        for n in sorted(self.library.by(2, 1), &traits) {
            let m = &list[n];
            lines.push(Line::Market(n));
            folds.resize(lines.len(), 1.0);
            let e = ui.collapse(&format!("fold:market:{}", m.name), p.sub.as_deref() == Some(m.name.as_str()));
            if e > 0.0 {
                lines.extend((0..m.plugins.len()).map(|j| Line::Plugin(n, j)));
                folds.resize(lines.len(), e);
            }
        }
        lines.push(Line::Add);
        if p.reveal {
            p.row = lines.iter().position(|l| matches!(l, Line::Market(n) if p.sub.as_deref() == Some(list[*n].name.as_str())));
            p.scroll.target = p.row.map_or(0.0, |i| i as f32 * row);
            p.reveal = markets.is_none();
        }
        let usable = |l: &Line| !matches!(l, Line::Note);
        let keyed = focused && p.adding.is_none();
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
                match sk::market_add(&text) {
                    _ if text.is_empty() => p.adding = None,
                    Ok(args) => {
                        self.plugin_cli(ADDING, Ok(args), "Adding…", format!("Added the marketplace {text}"), p.folder.clone());
                        p.adding = None;
                        ui.set_input(p.input, "");
                    }
                    Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                }
            }
        }
        folds.resize(lines.len(), 1.0);
        let (tops, tall) = fold_tops(&folds, row);
        let y0 = ui.scroll_top(&mut p.scroll, view, tall + ui.px(S8));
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
            let nested = Rect { x: label.x + ui.px(16.0), w: label.w - ui.px(16.0), ..label };
            let typing = line == Line::Add && p.adding.is_some();
            let picked = usable(&line) && !typing && (ui.clicked(shown) || (activate && p.row == Some(i)));
            if usable(&line) && (typing || ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let side = |ui: &mut Ui, said: &str, right: f32| {
                let w = ui.measure(said, small, Font::Text);
                ui.text_in(said, Rect { x: right - w, w, ..label }, small, DIM, Font::Text, Some(view));
                right - w - ui.px(8.0)
            };
            match line {
                Line::Note => {
                    let (said, tone) = note.clone().unwrap_or_default();
                    if markets.is_none() {
                        ui.loading(&said, label, size, tone, Some(view));
                    } else {
                        let fitted = ui.fit(&said, size, Font::Text, label.w);
                        ui.text_in(&fitted, label, size, tone, Font::Text, Some(view));
                        ui.hint(shown, &said);
                    }
                    ui.describe("markets-note", if tone == RED { Role::Alert } else { Role::Label }, said, shown);
                }
                Line::Market(n) => {
                    let m = &list[n];
                    let asked = format!("market:{}", m.name);
                    let confirm = self.removing.as_ref().is_some_and(|(k, t)| *k == asked && ui.time - t < CONFIRM_SECS);
                    let expanded = p.sub.as_deref() == Some(m.name.as_str());
                    let mut right = label.x + label.w;
                    let mut chips = None;
                    match busy.get(&m.name) {
                        Some(doing) => right = ui.loading_before(doing, right, label, small, DIM, Some(view)) - ui.px(8.0),
                        None => {
                            let k = kill_button(ui, right, r, view, confirm);
                            let u = word_chip(ui, "Update", k.x - ui.px(S8), r, view);
                            right = u.x - ui.px(8.0);
                            chips = Some((k, u));
                        }
                    }
                    let text = Rect { w: (right - label.x).max(0.0), ..label };
                    let (rest, tone) = match failed.get(&m.name) {
                        Some(e) => (e.clone(), RED),
                        None => (format!("{} · {}", m.source, ui.tally(&format!("market:{}", m.name), m.plugins.len(), "plugin")), DIM),
                    };
                    if confirm {
                        let ask = ui.fit(&format!("Click again to remove {}; its plugins stop loading", m.name), size, Font::Text, text.w);
                        ui.text_in(&ask, text, size, RED, Font::Text, Some(view));
                    } else {
                        let name = ui.fit(&m.name, size, Font::Text, text.w * 0.5);
                        let nw = ui.text_in(&name, text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                        let fitted = ui.fit(&rest, small, Font::Text, (text.w - nw).max(0.0));
                        ui.text_in(&fitted, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, tone, Font::Text, Some(view));
                    }
                    ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &format!("{rest}. Click to {} its plugins", if expanded { "hide" } else { "browse" }));
                    ui.describe(asked.clone(), Role::Button, format!("Marketplace {}, {rest}", m.name), shown);
                    let node = ui.access.len() - 1;
                    ui.access[node].value = Some(if expanded { "open" } else { "closed" }.into());
                    let mut over = false;
                    if let Some((k, u)) = chips {
                        let reach = ui.reach(k);
                        ui.hint(u, "Pulls the newest plugin list from its source");
                        ui.describe(format!("market-update:{}", m.name), Role::Button, format!("Update {}", m.name), u);
                        ui.hint(reach, "Remove this marketplace");
                        ui.describe(format!("market-remove:{}", m.name), Role::Button, format!("Remove {}", m.name), reach);
                        over = ui.hovered(u) || ui.hovered(reach);
                        if ui.clicked(u) {
                            self.plugin_cli(&m.name, sk::market_args("update", &m.name), "Updating…", format!("Updated {}", m.name), p.folder.clone());
                        } else if ui.clicked(reach) || (delete && p.row == Some(i)) {
                            if confirm {
                                self.removing = None;
                                self.plugin_cli(&m.name, sk::market_args("remove", &m.name), "Removing…", format!("Removed {}", m.name), p.folder.clone());
                            } else {
                                self.removing = Some((asked, ui.time));
                            }
                        }
                    }
                    if picked && !over {
                        p.sub = if expanded { None } else { Some(m.name.clone()) };
                    }
                }
                Line::Plugin(n, j) => {
                    let (name, about) = &list[n].plugins[j];
                    let id = format!("{name}@{}", list[n].name);
                    let mut right = nested.x + nested.w;
                    let chip = match busy.get(&id) {
                        _ if installs.iter().any(|x| x.id == id) => {
                            right = side(ui, "Installed", right);
                            None
                        }
                        Some(doing) => {
                            right = ui.loading_before(doing, right, label, small, DIM, Some(view)) - ui.px(8.0);
                            None
                        }
                        None => Some(word_chip(ui, "Install", right, r, view)),
                    };
                    right = chip.map_or(right, |c| c.x - ui.px(8.0));
                    let text = Rect { w: (right - nested.x).max(0.0), ..nested };
                    let (rest, tone) = failed.get(&id).map_or((about.clone(), DIM), |e| (e.clone(), RED));
                    let shown_name = ui.fit(name, size, Font::Text, text.w * 0.45);
                    let nw = ui.text_in(&shown_name, text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                    let fitted = ui.fit(&rest, small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&fitted, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, tone, Font::Text, Some(view));
                    ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &if rest.is_empty() { id.clone() } else { format!("{id}. {rest}") });
                    ui.describe(format!("market-plugin:{id}"), Role::Label, format!("{name}, {rest}"), shown);
                    if let Some(c) = chip {
                        ui.hint(c, "Installs it for you in every folder; new chats load it");
                        ui.describe(format!("market-install:{id}"), Role::Button, format!("Install {id}"), c);
                        if ui.clicked(c) || (activate && p.row == Some(i)) {
                            self.plugin_cli(&id, sk::plugin_args("install", &id, "user"), "Installing…", format!("Installed {id}: new chats load it"), p.folder.clone());
                        }
                    }
                }
                Line::Add => {
                    if typing {
                        let what = "A GitHub owner/repo, a git or https URL, or a folder path. Enter adds it, Esc cancels";
                        connector_field(ui, p.input, (label, r, view), focused, "owner/repo, a git URL or a folder path", ("market-field", what));
                        if ui.input.pressed && !ui.hovered(shown) {
                            p.adding = None;
                        }
                    } else {
                        let (said, tone) = match (busy.get(ADDING), failed.get(ADDING)) {
                            (Some(doing), _) => (doing.clone(), DIM),
                            (_, Some(e)) => (format!("Could not add it: {e}"), RED),
                            _ => ("Add a marketplace…".to_string(), TEXT),
                        };
                        if busy.contains_key(ADDING) {
                            ui.loading(&said, label, size, tone, Some(view));
                        } else {
                            let fitted = ui.fit(&said, size, Font::Text, label.w);
                            ui.text_in(&fitted, label, size, tone, Font::Text, Some(view));
                        }
                        ui.hint(shown, &if tone == RED { said.clone() } else { "A GitHub owner/repo, a git or https URL, or a folder path".to_string() });
                        ui.describe("market-add", Role::Button, said, shown);
                        if picked {
                            (p.adding, p.row) = (Some(0), Some(i));
                            ui.set_input_in(p.input, "", Font::Mono);
                        }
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

    pub(super) fn plugin_chips(&mut self, ui: &mut Ui, id: &str, installs: &[Install], area: Rect, r: Rect, view: Rect, folder: Option<PathBuf>) -> (f32, bool) {
        let Some(install) = installs.iter().find(|i| i.id == id) else { return (area.w, false) };
        let small = ui.px(12.0);
        let (doing, failed) = {
            let h = lock(&self.skills);
            (h.busy.get(id).cloned(), h.failed.get(id).cloned())
        };
        let mut right = area.x + area.w;
        let note = |ui: &mut Ui, said: &str, right: f32, tone, room: f32| {
            let said = ui.fit(said, small, Font::Text, room);
            let w = ui.measure(&said, small, Font::Text);
            ui.text_in(&said, Rect { x: right - w, w, ..area }, small, tone, Font::Text, Some(view));
            right - w - ui.px(8.0)
        };
        if let Some(d) = doing {
            let left = note(ui, &d, right, DIM, area.w * 0.5);
            return (left - ui.row_orb(Rect { x: left - ui.px(16.0), ..area }, Some(view)) - area.x, false);
        }
        let asked = format!("plugin:{id}");
        let confirm = self.removing.as_ref().is_some_and(|(k, t)| *k == asked && ui.time - t < CONFIRM_SECS);
        let kill = kill_button(ui, right, r, view, confirm);
        let reach = ui.reach(kill);
        ui.hint(reach, "Uninstall it");
        ui.describe(format!("plugin-uninstall:{id}"), Role::Button, format!("Uninstall {id}"), reach);
        let node = ui.access.len() - 1;
        ui.access[node].value = confirm.then(|| "press again to uninstall".into());
        let update = word_chip(ui, "Update", kill.x - ui.px(4.0), r, view);
        ui.hint(update, "Updates it to its newest version; new chats load it");
        ui.describe(format!("plugin-update:{id}"), Role::Button, format!("Update {id}"), update);
        right = update.x - ui.px(8.0);
        if confirm {
            right = note(ui, "Click again to uninstall", right, RED, area.w * 0.5);
        } else if let Some(e) = &failed {
            right = note(ui, e, right, RED, area.w * 0.4);
        }
        let scope = install.scope.clone();
        if ui.clicked(update) {
            let (args, before, root, here) = (sk::plugin_args("update", id, &scope), vec![install.clone()], self.skills_root(), folder.clone());
            match args {
                Ok(args) => self.plugin_job(folder, Some((id.into(), "Updating…")), move |env, _| crate::agents::slash::cli(&args, here.as_deref(), env).map(|_| sk::updated(&before, &sk::installed(root.as_deref())))),
                Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
            }
        } else if ui.clicked(reach) {
            if confirm {
                self.removing = None;
                self.plugin_cli(id, sk::plugin_args("uninstall", id, &scope), "Uninstalling…", format!("Uninstalled {id}"), folder);
            } else {
                self.removing = Some((asked, ui.time));
            }
        }
        ((right - area.x).max(0.0), ui.hovered(update) || ui.hovered(reach))
    }

    pub(super) fn update_all_row(&mut self, ui: &mut Ui, installs: &[Install], (label, shown, view): (Rect, Rect, Rect), picked: bool, folder: Option<PathBuf>) {
        let doing = lock(&self.skills).busy.get(ALL).cloned();
        let said = doing.clone().unwrap_or_else(|| "Update all plugins".into());
        if doing.is_some() {
            ui.loading(&said, label, ui.px(14.0), DIM, Some(view));
        } else {
            let fitted = ui.fit(&said, ui.px(14.0), Font::Text, label.w);
            ui.text_in(&fitted, label, ui.px(14.0), TEXT, Font::Text, Some(view));
        }
        ui.hint(shown, "Updates every installed plugin, one after another");
        ui.describe("plugins-update-all", Role::Button, said, shown);
        if !picked || doing.is_some() {
            return;
        }
        let all: Vec<(String, String)> = installs.iter().map(|i| (i.id.clone(), i.scope.clone())).collect();
        let (here, before, root) = (folder.clone(), installs.to_vec(), self.skills_root());
        self.plugin_job(folder, Some((ALL.into(), "Updating…")), move |env, hub| {
            let mut failed = Vec::new();
            for (k, (id, scope)) in all.iter().enumerate() {
                {
                    let mut h = lock(hub);
                    h.busy.insert(ALL.into(), format!("Updating {} of {}: {id}…", k + 1, all.len()));
                    h.busy.insert(id.clone(), "Updating…".into());
                    h.failed.remove(id);
                }
                let done = sk::plugin_args("update", id, scope).and_then(|args| crate::agents::slash::cli(&args, here.as_deref(), env));
                let mut h = lock(hub);
                h.busy.remove(id);
                if let Err(e) = done {
                    h.failed.insert(id.clone(), e);
                    failed.push(id.clone());
                }
            }
            if failed.is_empty() { Ok(sk::updated(&before, &sk::installed(root.as_deref()))) } else { Err(format!("Could not update {}", failed.join(", "))) }
        });
    }
}
