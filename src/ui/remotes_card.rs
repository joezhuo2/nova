use super::*;

impl Shell {
    pub fn open_remotes(&mut self, ui: &mut Ui) {
        self.focus_on(ui, "", Panel { remotes: true, ..Panel::default() });
    }

    // asks the remote for its claude off the UI thread; the Installation tab for it opens if claude is missing or signed out
    pub fn check_remote(&mut self, folder: PathBuf) {
        let Some(h) = crate::remote::host(&folder) else { return };
        crate::remote::check(self.remote_hubs.entry(h.remote.target().into()).or_default(), folder.clone());
        self.remote_watch = Some(folder);
    }

    pub(super) fn pick_remote(&mut self, ui: &mut Ui, i: usize) {
        (self.remote_draft, self.remote_for) = (None, None);
        self.open_remotes(ui);
        if let (Some(p), Some(h)) = (self.panels.last_mut(), self.config.remotes.get(i)) {
            let last = self.config.recent.iter().find_map(|r| crate::remote::split(r).filter(|s| s.0 == h.remote).map(|s| s.1));
            ui.set_input(p.input, &last.unwrap_or(h.folder.clone()));
            (p.adding, p.row, self.remote_for) = (Some(FOLDER), Some(0), Some(i));
        }
    }

    pub fn toggle_dispatch(&mut self) {
        let say = |s: &mut Shell, ok: bool, text: String| (s.notice_ok, s.notice) = (ok, Some(text));
        if self.config.dispatch.take().is_some() {
            self.stop_phone();
            self.config.save();
            return say(self, true, "Dispatch from phone is off".into());
        }
        let listed = || self.projects().into_iter().next().filter(|_| self.config.dispatch_all);
        match self.config.folder.clone().or_else(listed) {
            Some(f) if !self.config.dispatch_all && crate::remote::split(&f).is_some() => say(self, false, "Dispatch from phone runs in a folder on this computer, not over SSH or WSL".into()),
            None => say(self, false, "Choose a folder on the bar first: agents you start from your phone run there".into()),
            Some(f) => {
                self.config.dispatch = Some(f);
                self.config.save();
                self.serve_phone(true);
                let name = match self.config.dispatch_all {
                    true => inspect::plural(self.dispatch.len(), "project"),
                    false => self.config.dispatch.as_deref().and_then(crate::config::folder_shown).unwrap_or_default(),
                };
                say(self, true, format!("Starting Dispatch from phone in {name}…"));
            }
        }
    }

    pub(super) fn stop_phone(&mut self) {
        self.dispatch.drain(..).for_each(|d| crate::dispatch::stop(&d));
        self.serving = None;
    }

    pub fn serve_phone(&mut self, loud: bool) {
        self.stop_phone();
        let Some(folder) = self.config.dispatch.clone() else { return };
        if self.config.dispatch_all {
            self.serving = Some(Vec::new());
            return self.serve_projects();
        }
        self.serve_in(folder, loud);
    }

    pub(super) fn serve_in(&mut self, folder: PathBuf, loud: bool) {
        let hub = crate::dispatch::Hub::default();
        crate::dispatch::start(&hub, folder, &self.config.mode, self.config.agent_env(), self.repos.demo.is_some(), loud);
        self.dispatch.push(hub);
    }

    pub(super) fn serve_projects(&mut self) {
        let Some(seen) = &self.serving else { return };
        let wanted = self.projects();
        if *seen == wanted {
            return;
        }
        let here = self.repos.demo.is_some() || cfg!(test);
        for f in wanted.iter().filter(|f| crate::remote::split(f).is_none() && (here || f.is_dir())) {
            let running = self.dispatch.iter().any(|d| crate::dispatch::lock(d).folder.as_ref() == Some(f));
            if !running && self.dispatch.len() < remote_rows::MOST_SERVED {
                self.serve_in(f.clone(), false);
            }
        }
        self.serving = Some(wanted);
    }

    pub(super) fn remotes_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        use crate::remote::{self, Host, Remote};
        #[derive(Clone, Copy, PartialEq)]
        enum Do {
            Add,
            Edit(usize),
            Remove(usize),
            Use(usize),
            Type(usize),
            Kind,
            Distro,
            Password,
            Keep,
            Drop,
            Open,
            Send(u64),
            Refuse(u64),
        }
        #[derive(Default)]
        struct Row {
            key: String,
            text: String,
            side: String,
            tone: [u8; 4],
            mono: bool,
            chips: Vec<(&'static str, Option<Do>, String)>,
            field: Option<usize>,
        }
        let (size, small, row, lh) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(18.0));
        let view = ui.well(area);
        let demo = self.repos.demo.is_some();
        let line = |key: &str, text: &str, tone: [u8; 4], chips: Vec<(&'static str, Option<Do>, String)>| Row { key: key.into(), text: text.into(), tone, chips, ..Row::default() };
        let mut rows: Vec<Row> = Vec::new();
        let question = remote::question();
        if let Some(q) = &question {
            let name = self.config.remotes.iter().find(|h| h.remote.target() == q.target).map_or(privacy::server(&q.target).into_owned(), |h| privacy::server(&h.name).into_owned());
            rows.push(line("ask-head", &format!("{name} ({}) asks:", privacy::server(&q.target)), TEXT, Vec::new()));
            let (width, mut lines) = (view.w - ui.px(16.0), Vec::new());
            // wrapped at spaces, never cut, so the whole fingerprint shows
            for l in q.prompt.lines().filter(|l| !l.trim().is_empty()) {
                let mut cur = String::new();
                for w in l.split(' ') {
                    let next = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
                    match !cur.is_empty() && ui.measure(&next, small, Font::Mono) > width {
                        true => lines.push(std::mem::replace(&mut cur, w.to_string())),
                        false => cur = next,
                    }
                }
                lines.push(cur);
            }
            rows.extend(lines.iter().enumerate().map(|(k, l)| Row { mono: true, ..line(&format!("ask-line:{k}"), l, DIM, Vec::new()) }));
            if q.refused {
                rows.push(line("ask-refused", "The last password was refused, so Nova asks instead of trying it again", super::super::AMBER, Vec::new()));
            }
            rows.push(match q.secret {
                true => Row { field: Some(SECRET), ..line("ask-secret", "Type it here", TEXT, vec![("Send", Some(Do::Send(q.id)), "Nova keeps it in memory until it quits and never saves it".into()), ("Cancel", Some(Do::Refuse(q.id)), "Stops asking for this remote until you reconnect".into())]) },
                false => line("ask-trust", "Trust it only if the fingerprint matches", TEXT, vec![("Trust", Some(Do::Send(q.id)), "Answers yes: ssh remembers the key in known_hosts".into()), ("Don't trust", Some(Do::Refuse(q.id)), "Answers no: ssh stops and nothing is saved".into())]),
            });
        } else if let Some(h) = self.remote_for.and_then(|i| self.config.remotes.get(i)) {
            rows.push(Row { field: Some(FOLDER), ..line("remote-folder", &format!("Folder on {}", privacy::server(&h.name)), TEXT, vec![("Open", Some(Do::Open), format!("New agents start in this folder on {}", h.remote.shown()))]) });
            rows.push(line("remote-folder-note", "A path there, like ~/project. Enter opens it, Esc goes back", DIM, Vec::new()));
        } else if let Some((_, d)) = &self.remote_draft {
            let tip = |t: &str| t.to_string();
            rows.push(Row { field: Some(0), side: privacy::server(&d.name).into_owned(), ..line("draft-name", "Name", TEXT, Vec::new()) });
            let kind = if matches!(d.remote, Remote::Ssh { .. }) { "SSH" } else { "WSL" };
            rows.push(Row { side: kind.into(), ..line("draft-kind", "Kind", TEXT, vec![("Switch", Some(Do::Kind), tip("SSH reaches another machine, WSL a Linux distro on this PC"))]) });
            match &d.remote {
                Remote::Ssh { target, port } => {
                    rows.push(Row { field: Some(1), side: privacy::server(target).into_owned(), ..line("draft-target", "Target, user@host", TEXT, Vec::new()) });
                    rows.push(Row { field: Some(2), side: port.map_or("22".into(), |p| p.to_string()), ..line("draft-port", "Port", TEXT, Vec::new()) });
                    let on = if d.password { "on" } else { "off: keys only" };
                    rows.push(Row { side: on.into(), ..line("draft-password", "Ask for a password", TEXT, vec![("Switch", Some(Do::Password), tip("Keys are the recommended way. With this on, Nova asks once per run and never saves the password"))]) });
                }
                Remote::Wsl { distro } => rows.push(Row { field: Some(1), side: privacy::server(distro).into_owned(), ..line("draft-target", "Distro", TEXT, vec![("Next", Some(Do::Distro), tip("Picks the next distro wsl.exe lists"))]) }),
            }
            rows.push(Row { field: Some(3), side: privacy::place(Path::new(&d.folder)), ..line("draft-folder", "Default folder", TEXT, Vec::new()) });
            rows.push(line("draft-save", "Click a row to change it", DIM, vec![("Save", Some(Do::Keep), tip("Keeps this remote in config.toml, with no password")), ("Cancel", Some(Do::Drop), tip("Drops the changes"))]));
        } else {
            for (i, h) in self.config.remotes.iter().enumerate() {
                let chips = vec![("Use", Some(Do::Use(i)), format!("Pick a folder on {} for new agents", privacy::server(&h.name))), ("Edit", Some(Do::Edit(i)), "Change this remote".into()), ("Remove", Some(Do::Remove(i)), "Forget this remote".into())];
                rows.push(Row { side: format!("{} · {}{}", h.remote.shown(), privacy::place(Path::new(&h.folder)), if h.password { " · password" } else { "" }), ..line(&format!("remote:{i}"), &privacy::server(&h.name), TEXT, chips) });
            }
            if rows.is_empty() {
                rows.push(line("remotes-none", "No remotes yet. Agents, git, the terminal and files then run on that machine", DIM, Vec::new()));
            }
            rows.push(line("remote-add", "Add an SSH machine or a WSL distro", TEXT, vec![("Add", Some(Do::Add), "Name it, then give its address or distro and a default folder".into())]));
        }
        let keyed = focused && p.adding.is_none();
        let secret = question.as_ref().is_some_and(|q| q.secret) && focused;
        let mut did = None;
        if secret {
            for k in std::mem::take(&mut ui.input.keys) {
                match k {
                    Key::Text(t) => self.secret.extend(t.chars().filter(|c| !c.is_control())),
                    Key::Named(NamedKey::Backspace) => _ = self.secret.pop(),
                    Key::Named(NamedKey::Enter) => did = question.as_ref().map(|q| Do::Send(q.id)),
                    Key::Named(NamedKey::Escape) => did = question.as_ref().map(|q| Do::Refuse(q.id)),
                    Key::Shortcut(c) if c == "Ctrl+V" => self.secret.extend(arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default().chars().filter(|c| !c.is_control())),
                    other => ui.input.keys.push(other),
                }
            }
        }
        let usable: Vec<usize> = (0..rows.len()).filter(|&i| !rows[i].chips.is_empty() || rows[i].field.is_some()).collect();
        let step_by = if keyed && !secret { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step_by != 0 && !usable.is_empty() {
            let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
            let next = at.map_or(if step_by > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step_by).clamp(0, usable.len() as i32 - 1) as usize);
            p.row = Some(usable[next]);
        }
        let activate = keyed && !secret && ui.key(NamedKey::Enter);
        let mut typed = None;
        if let Some(code) = p.adding.filter(|_| focused) {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
                if code == FOLDER {
                    self.remote_for = None;
                }
            } else if ui.key(NamedKey::Enter) {
                typed = Some((code, ui.inputs[p.input].text().trim().to_string()));
            }
        } else if keyed && !secret && ui.key(NamedKey::Escape) && (self.remote_draft.is_some() || self.remote_for.is_some()) {
            (self.remote_draft, self.remote_for) = (None, None);
        }
        let heights: Vec<f32> = rows.iter().map(|r| if r.mono { lh } else { row }).collect();
        let mut y = ui.scroll_top(&mut p.scroll, view, heights.iter().sum());
        for (i, (r, h)) in rows.iter().zip(heights).enumerate() {
            let at = Rect::new(view.x, y, view.w, h);
            y += h;
            let shown = at.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            if (!r.chips.is_empty() || r.field.is_some()) && (ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let inset = ui.px(8.0);
            let label = Rect { x: at.x + inset, w: at.w - inset * 2.0, ..at };
            let mut right = label.x + label.w;
            for (k, (word, act, tip)) in r.chips.iter().enumerate().rev() {
                let c = word_chip(ui, word, right, at, view);
                right = c.x - ui.px(S8);
                ui.hint(c, tip);
                ui.describe(format!("{}-{}", r.key, word.to_lowercase().replace(' ', "-")), Role::Button, format!("{word}: {}", r.text), c);
                if ui.clicked(c) || (activate && p.row == Some(i) && k == 0) {
                    did = *act;
                }
            }
            let typing = r.field.is_some() && p.adding == r.field;
            let cut = if typing || r.field == Some(SECRET) { ui.measure(&r.text, size, Font::Text).min((right - label.x) * 0.4) + ui.px(12.0) } else { 0.0 };
            if !r.side.is_empty() && !typing {
                let side = ui.fit(&r.side, small, Font::Text, (right - label.x) * 0.55);
                let sw = ui.measure(&side, small, Font::Text);
                ui.text_in(&side, Rect { x: right - sw, w: sw, ..label }, small, DIM, Font::Text, Some(view));
                right -= sw + ui.px(S12);
            }
            let text = Rect { w: (right - label.x).max(0.0), ..label };
            if r.field != Some(SECRET) || cut > 0.0 {
                let (font, tsize) = if r.mono { (Font::Mono, small) } else { (Font::Text, size) };
                let room = if cut > 0.0 { cut - ui.px(12.0) } else { text.w };
                let fitted = ui.fit(&r.text, tsize, font, room);
                ui.text_in(&fitted, text, tsize, r.tone, font, Some(view));
                if fitted != r.text {
                    ui.hint(text.intersect(&view), &r.text);
                }
            }
            let rest = Rect { x: text.x + cut, w: (text.w - cut).max(0.0), ..text };
            if r.field == Some(SECRET) {
                let dots = "•".repeat(self.secret.chars().count());
                ui.text_in(if dots.is_empty() { "Type, then press Enter" } else { &dots }, rest, size, if dots.is_empty() { DIM } else { TEXT }, Font::Text, Some(view));
                let node = ui.access.len();
                ui.describe("ask-secret-field", Role::PasswordInput, "Password, Enter sends it, Esc cancels", shown);
                ui.access[node].value = Some(super::super::inspect::plural(self.secret.chars().count(), "character"));
            } else if typing {
                connector_field(ui, p.input, (rest, at, view), focused, "", (&format!("{}-field", r.key), &format!("{}, Enter keeps it, Esc cancels", r.text)));
            } else {
                let spoken = if r.side.is_empty() { r.text.clone() } else { format!("{}, {}", r.text, r.side) };
                ui.describe(r.key.clone(), if r.field.is_some() { Role::Button } else { Role::Label }, spoken, shown);
                let hit = ui.clicked(Rect { w: (right - shown.x).max(0.0), ..shown }) || (activate && p.row == Some(i) && r.chips.is_empty());
                if let (Some(f), true) = (r.field, hit) {
                    did = Some(Do::Type(f));
                }
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        let notice = |s: &mut Self, ok: bool, said: &str| (s.notice_ok, s.notice) = (ok, Some(said.to_string()));
        if let Some((code, text)) = typed {
            match (code, &mut self.remote_draft) {
                (FOLDER, _) => did = Some(Do::Open),
                (0, Some((_, d))) if !text.is_empty() => d.name = text.chars().filter(|c| !c.is_control()).take(40).collect(),
                (1, Some((_, d))) => match &mut d.remote {
                    Remote::Ssh { target, .. } if remote::valid_target(&text) => *target = text,
                    Remote::Wsl { distro } if remote::valid_distro(&text) => *distro = text,
                    _ => notice(self, false, "Use user@host or a host name from your ssh config, with letters, digits, dots, dashes and one @"),
                },
                (2, Some((_, d))) => match (&mut d.remote, text.parse::<u16>()) {
                    (Remote::Ssh { port, .. }, Ok(n)) if n > 0 => *port = (n != 22).then_some(n),
                    (Remote::Ssh { port, .. }, _) if text.is_empty() => *port = None,
                    _ => notice(self, false, "A port is a number from 1 to 65535"),
                },
                (3, Some((_, d))) if remote::valid_folder(&text) => d.folder = text,
                (3, Some(_)) => notice(self, false, "A folder starts with / or ~/"),
                _ => {}
            }
            if code != FOLDER {
                p.adding = None;
            }
        }
        match did {
            Some(Do::Add) => self.remote_draft = Some((None, Host { name: format!("Remote {}", self.config.remotes.len() + 1), remote: Remote::Ssh { target: String::new(), port: None }, folder: "~".into(), password: false })),
            Some(Do::Edit(i)) => self.remote_draft = self.config.remotes.get(i).map(|h| (Some(i), h.clone())),
            Some(Do::Remove(i)) => {
                let h = self.config.remotes.remove(i);
                self.config.save();
                remote::set_hosts(&self.config.remotes);
                self.removed(format!("Removed {}", privacy::server(&h.name)), Undo::Remote(i, h));
            }
            Some(Do::Use(i)) => {
                self.remote_for = Some(i);
                let h = &self.config.remotes[i];
                let last = self.config.recent.iter().find_map(|r| remote::split(r).filter(|s| s.0 == h.remote).map(|s| s.1));
                ui.set_input(p.input, &last.unwrap_or(h.folder.clone()));
                (p.adding, p.row) = (Some(FOLDER), Some(0));
            }
            Some(Do::Type(f)) => {
                let d = self.remote_draft.as_ref().map(|d| &d.1);
                let now = match (f, d) {
                    (0, Some(d)) => d.name.clone(),
                    (1, Some(d)) => d.remote.target().to_string(),
                    (2, Some(Host { remote: Remote::Ssh { port, .. }, .. })) => port.map_or(String::new(), |p| p.to_string()),
                    (3, Some(d)) => d.folder.clone(),
                    _ => ui.inputs[p.input].text(),
                };
                ui.set_input(p.input, &now);
                p.adding = Some(f);
            }
            Some(Do::Kind) => {
                self.load_distros(demo);
                if let Some((_, d)) = &mut self.remote_draft {
                    d.remote = match d.remote {
                        Remote::Ssh { .. } => Remote::Wsl { distro: self.distros.lock().unwrap().first().cloned().unwrap_or("Ubuntu".into()) },
                        Remote::Wsl { .. } => Remote::Ssh { target: String::new(), port: None },
                    };
                }
            }
            Some(Do::Distro) => {
                let list = self.distros.lock().unwrap().clone();
                if let Some((_, Host { remote: Remote::Wsl { distro }, .. })) = &mut self.remote_draft {
                    let at = list.iter().position(|d| d == distro).map_or(0, |k| (k + 1) % list.len().max(1));
                    match list.get(at) {
                        Some(next) => *distro = next.clone(),
                        None => notice(self, false, "wsl.exe lists no distro: type its name instead"),
                    }
                }
            }
            Some(Do::Password) => _ = self.remote_draft.as_mut().map(|d| d.1.password ^= true),
            Some(Do::Keep) => match self.remote_draft.take() {
                Some((_, d)) if !remote::valid_target(d.remote.target()) && matches!(d.remote, Remote::Ssh { .. }) => {
                    notice(self, false, "Give the target as user@host first");
                    self.remote_draft = Some((None, d));
                }
                Some((at, d)) => {
                    match at.filter(|&i| i < self.config.remotes.len()) {
                        Some(i) => self.config.remotes[i] = d,
                        None => self.config.remotes.push(d),
                    }
                    self.config.save();
                    remote::set_hosts(&self.config.remotes);
                }
                None => {}
            },
            Some(Do::Drop) => self.remote_draft = None,
            Some(Do::Open) => {
                let text = ui.inputs[p.input].text().trim().to_string();
                match self.remote_for.and_then(|i| self.config.remotes.get(i)).cloned() {
                    Some(h) if remote::valid_folder(&text) => {
                        let folder = h.remote.path(&text);
                        self.config.set_folder(Some(folder.clone()));
                        self.config.save();
                        (self.remote_for, p.adding) = (None, None);
                        if !demo {
                            remote::retry(h.remote.target());
                            self.check_remote(folder);
                        }
                        notice(self, true, &format!("New agents start in {} on {}", privacy::place(Path::new(&text)), privacy::server(&h.name)));
                        (p.closing, self.open) = (true, false);
                    }
                    Some(_) => notice(self, false, "A folder there starts with / or ~/"),
                    None => {}
                }
            }
            Some(Do::Send(id)) => {
                let secret = question.as_ref().is_some_and(|q| q.secret);
                remote::answer(id, Some(if secret { std::mem::take(&mut self.secret) } else { "yes".into() }));
            }
            Some(Do::Refuse(id)) => {
                self.secret.clear();
                remote::answer(id, None);
            }
            None => {}
        }
    }

    pub(super) fn load_distros(&mut self, demo: bool) {
        if !self.distros.lock().unwrap().is_empty() {
            return;
        }
        if demo {
            *self.distros.lock().unwrap() = vec!["Ubuntu-24.04".into(), "Debian".into()];
        } else if !cfg!(test) {
            let found = self.distros.clone();
            std::thread::spawn(move || *found.lock().unwrap() = crate::remote::list_distros());
        }
    }
}
