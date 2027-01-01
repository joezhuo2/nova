use super::*;

pub(super) fn look_up_versions(out: &Mutex<[(Option<String>, Option<String>); PROVIDERS.len()]>, which: [bool; PROVIDERS.len()]) {
    for (k, p) in PROVIDERS.iter().enumerate().filter(|(k, _)| which[*k]) {
        let found = crate::agents::acp::versions(p);
        out.lock().unwrap()[k] = found;
    }
}

impl Shell {
    pub fn toggle_setup(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.setup && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.open_setup(ui);
        }
    }

    pub fn open_setup(&mut self, ui: &mut Ui) {
        self.setup_auto = false;
        self.focus_on(ui, "", Panel { setup: true, ..Panel::default() });
    }

    pub fn check_cli(&mut self) {
        (self.versions.0, self.clis.0) = (false, f32::MIN);
        if self.repos.demo.is_none() {
            crate::setup::lock(&self.setup).codex = self.config.logins.get("codex").cloned();
            crate::setup::check(&self.setup, self.config.agent_env());
        }
    }

    pub fn setup_job(&mut self, job: crate::setup::Job) {
        if self.repos.demo.is_some() {
            return (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
        }
        crate::setup::start(&self.setup, job, self.config.agent_env());
    }

    pub fn demo_setup(&mut self, ui: &mut Ui, name: &str) {
        if let (Some(state), Some(h)) = (name.strip_prefix("remote-"), self.config.remotes.first().filter(|_| self.repos.demo.is_some()).cloned()) {
            let folder = h.remote.path("/home/dev/tide-cli");
            if let Some(s) = crate::setup::demo(state) {
                *crate::setup::lock(self.remote_hubs.entry(h.remote.target().into()).or_default()) = s;
                self.focus_on(ui, "", Panel { setup: true, folder: Some(folder), ..Panel::default() });
            }
            return;
        }
        if let Some(s) = crate::setup::demo(name).filter(|_| self.repos.demo.is_some()) {
            *crate::setup::lock(&self.setup) = s;
            self.open_setup(ui);
        }
    }

    pub(super) fn refresh_providers(&mut self, ui: &Ui) {
        if ui.time - self.clis.0 > RECHECK_SECS {
            let found = PROVIDERS.each_ref().map(|p| crate::agents::acp::find(p.cmd).is_some());
            let fresh: [bool; PROVIDERS.len()] = std::array::from_fn(|k| found[k] && !self.clis.1[k]);
            self.clis = (ui.time, found);
            (0..PROVIDERS.len()).filter(|&k| fresh[k]).for_each(|k| _ = crate::setup::clis(&self.cli_jobs).remove(PROVIDERS[k].id));
            if self.versions.0 && fresh.contains(&true) && self.repos.demo.is_none() && !cfg!(test) {
                let out = self.versions.1.clone();
                std::thread::spawn(move || look_up_versions(&out, fresh));
            }
        }
        if ui.time - self.signed.0 > RECHECK_SECS * 4.0 && self.repos.demo.is_none() && !cfg!(test) {
            let (out, installed, home, states) = (self.signed.1.clone(), self.clis.1, std::env::home_dir(), self.login_states.clone());
            self.signed.0 = ui.time;
            std::thread::spawn(move || {
                let signed: [bool; PROVIDERS.len()] = std::array::from_fn(|k| installed[k] && home.as_deref().is_some_and(|h| crate::agents::acp::signed_in(&PROVIDERS[k], h)));
                crate::workflows::signed(PROVIDERS.iter().zip(signed).filter(|p| !p.1).map(|p| p.0.id).collect());
                *out.lock().unwrap() = signed;
                *states.lock().unwrap() = crate::accounts::states();
            });
        }
        if !self.versions.0 && self.repos.demo.is_none() && !cfg!(test) {
            self.versions.0 = true;
            let (out, on) = (self.versions.1.clone(), PROVIDERS.each_ref().map(|p| self.config.providers.iter().any(|x| x == p.id)));
            std::thread::spawn(move || look_up_versions(&out, on));
        }
    }

    pub(super) fn update_cli(&mut self, id: &str) {
        let Some(k) = PROVIDERS.iter().position(|p| p.id == id) else { return };
        let (have, newest) = self.versions.1.lock().unwrap()[k].clone();
        let newer = newest.filter(|n| have.as_ref().is_some_and(|h| crate::update::numbers(n) > crate::update::numbers(h)));
        let out = self.versions.1.clone();
        let look = move || {
            let found = crate::agents::acp::versions(&PROVIDERS[k]);
            out.lock().unwrap()[k] = found.clone();
            found.0
        };
        crate::setup::update_cli(&self.cli_jobs, PROVIDERS[k].id, crate::agents::acp::update_line(&PROVIDERS[k]), self.config.agent_env(), crate::agents::acp::shares_npm(&PROVIDERS[k]), have, newer, look);
    }

    pub(super) fn setup_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        use crate::setup::{self, Job};
        #[derive(Clone, Copy, PartialEq)]
        enum Do {
            Run(Job),
            Update(&'static str),
            UpdateAll,
            Get(&'static str),
            SignIn(&'static str),
            Check,
            Open,
            Paste,
            Plan(&'static str),
        }
        #[derive(Default)]
        struct Row {
            key: String,
            icon: Option<(&'static str, [u8; 4])>,
            text: String,
            side: String,
            tone: [u8; 4],
            mono: bool,
            chip: Option<(&'static str, Do, &'static str)>,
        }
        let (size, small, row, lh) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(18.0));
        let view = ui.well(area);
        let demo = self.repos.demo.is_some();
        let far = p.folder.clone().and_then(|f| Some((crate::remote::host(&f)?, f)));
        let hub = far.as_ref().map_or(self.setup.clone(), |(h, _)| self.remote_hubs.entry(h.remote.target().into()).or_default().clone());
        let mut s = setup::lock(&hub).clone();
        if far.is_some() {
            s.newest = setup::lock(&self.setup).newest.clone();
        }
        let step = s.step();
        let line = |key: &str, text: &str, tone: [u8; 4], chip: Option<(&'static str, Do, &'static str)>| Row { key: key.into(), text: text.into(), tone, chip, ..Row::default() };
        let mut rows: Vec<Row> = ["Install Claude Code", "Sign in", "Done"]
            .iter()
            .enumerate()
            .map(|(i, title)| {
                let (icon, tone, state) = match () {
                    _ if !s.checked => (RING, DIM, "waiting"),
                    _ if s.job.is_some_and(|j| j as usize == i) => (inspect::status_icon(crate::agents::Status::Working), TEXT, "running"),
                    _ if s.failed.as_ref().is_some_and(|f| f.0 as usize == i) => (inspect::status_icon(crate::agents::Status::Error), RED, "failed"),
                    _ if i < step || step == 2 => (inspect::status_icon(crate::agents::Status::Done), TEXT, "done"),
                    _ if i == step => (DOT, TEXT, "current"),
                    _ => (RING, DIM, "waiting"),
                };
                let side = [s.version.as_ref().map(|v| format!("Claude CLI {v}")), s.account.clone().filter(|_| s.signed_in), None][i].clone().unwrap_or_default();
                Row { key: format!("setup-step:{i}:{state}"), icon: Some((icon, tone)), text: title.to_string(), side, tone: if state == "waiting" { DIM } else { TEXT }, ..Row::default() }
            })
            .collect();
        let tail_of = |lines: &[String], n: usize| lines.iter().rev().take(n).rev().enumerate().map(|(k, l)| Row { key: format!("setup-out:{k}"), text: l.clone(), tone: DIM, mono: true, ..Row::default() }).collect::<Vec<_>>();
        let out = |n: usize| tail_of(&s.lines, n);
        if !s.checked {
            rows.push(Row { icon: Some(("", DIM)), ..line("setup-note", "Checking the Claude CLI…", DIM, None) });
        } else if let Some(j) = s.job {
            let open = (j == Job::SignIn && s.url.is_some()).then_some(("Open the page", Do::Open, "Opens the sign-in page, if your browser did not open by itself"));
            rows.push(Row { icon: Some(("", DIM)), ..line("setup-doing", j.doing(), DIM, open) });
            if j == Job::SignIn {
                rows.push(line("setup-code", "Paste the code here if the page shows one…", TEXT, Some((if p.adding.is_some() { "Send" } else { "Paste" }, Do::Paste, "Sends the code the sign-in page shows to Claude Code"))));
            } else {
                rows.extend(out(6));
            }
        } else {
            if let Some((j, e)) = s.failed.as_ref() {
                rows.push(line("setup-failed", e, RED, Some(("Retry", Do::Run(*j), "Run it again"))));
                rows.extend(out(3).into_iter().filter(|r| r.text != *e));
            }
            if p.sub.as_deref() == Some(help::SIGN_OUT) && s.signed_in && far.is_none() {
                rows.push(line("setup-sign-out", "Sign out of Claude on this PC?", TEXT, Some(("Sign out", Do::Run(Job::SignOut), "Runs claude auth logout with no console window; agents cannot run until you sign in again"))));
            }
            match step {
                _ if step < 2 && s.failed.as_ref().is_some_and(|f| f.0 as usize == step) => {}
                0 if far.is_some() => rows.push(line("setup-install", &format!("Claude Code is not on {} yet", far.as_ref().map_or(String::new(), |f| f.0.name.clone())), TEXT, Some(("Install", Do::Run(Job::Install), "Runs curl -fsSL https://claude.ai/install.sh | bash on the remote, only when you click")))),
                1 if far.is_some() => rows.push(line("setup-sign-in", "Sign in there: Nova opens the link here and you paste the code back", TEXT, Some(("Sign in", Do::Run(Job::SignIn), "Runs claude auth login on the remote")))),
                0 => rows.push(line("setup-install", "Install it with Anthropic's script in a hidden PowerShell", TEXT, Some(("Install", Do::Run(Job::Install), "Runs irm https://claude.ai/install.ps1 | iex with no window")))),
                1 => rows.push(line("setup-sign-in", "Sign in to your Claude account in your browser", TEXT, Some(("Sign in", Do::Run(Job::SignIn), "Runs claude auth login with no console window")))),
                _ => {
                    let checking = s.checking.then_some("Checking…").unwrap_or_default();
                    let now = s.version.as_deref().map_or(String::new(), |v| format!("Claude Code {v} is installed"));
                    rows.push(Row { side: checking.into(), icon: s.checking.then_some(("", DIM)), ..line("setup-version", &now, TEXT, (!s.checking).then_some(("Check again", Do::Check, "Looks up the installed and the newest versions again, for Claude Code and for the providers below"))) });
                    if let Some(said) = &s.updated {
                        rows.push(line("setup-updated", said, TEXT, None));
                    }
                    let plan = s.plan.as_deref().map_or("Claude plan not known".into(), |x| format!("Claude plan: {}", crate::config::plan_name(x)));
                    rows.push(line("setup-plan", &plan, TEXT, Some(("Change plan", Do::Plan(PLAN_PAGE), "Opens your plan and billing page on claude.ai in your browser"))));
                    if let Some(x) = s.codex_plan.as_deref().filter(|_| self.config.providers.iter().any(|x| x == "codex")) {
                        rows.push(line("setup-codex-plan", &format!("Codex plan: {}", crate::config::plan_name(x)), TEXT, Some(("Change plan", Do::Plan(CODEX_PLAN_PAGE), "Opens ChatGPT's plans in your browser"))));
                    }
                    rows.push(match (s.update(), &s.newest) {
                        (Some(n), _) => line("setup-newest", &format!("Version {n} is out"), TEXT, Some(("Update", Do::Run(Job::Update), "Runs claude update with no window"))),
                        (None, Some(_)) => line("setup-newest", "Up to date", DIM, None),
                        (None, None) => line("setup-newest", "Could not look up the newest version", DIM, None),
                    });
                }
            }
        }
        let mut all: Vec<&'static str> = Vec::new();
        if far.is_none() {
            self.refresh_providers(ui);
            let (signed, versions, jobs) = (*self.signed.1.lock().unwrap(), self.versions.1.lock().unwrap().clone(), setup::clis(&self.cli_jobs).clone());
            let (at, mut ready) = (rows.len(), Vec::new());
            for (k, pr) in PROVIDERS.iter().enumerate().filter(|(_, pr)| self.config.providers.iter().any(|x| x == pr.id)) {
                let (have, newest) = &versions[k];
                let newer = newest.as_ref().filter(|n| have.as_ref().is_some_and(|h| crate::update::numbers(n) > crate::update::numbers(h)));
                let job = jobs.get(pr.id);
                let update = match (newer, crate::agents::acp::checks_itself(pr)) {
                    (Some(_), _) => Some(("Update", Do::Update(pr.id), "Runs its own update command with no window")),
                    (None, true) if have.is_some() => Some(("Update", Do::Update(pr.id), "Runs its own update command with no window; it looks for a newer version itself")),
                    _ => None,
                };
                let download = if pr.install.starts_with("http") { "Opens its download page in your browser; click Check again once it is installed" } else { "Runs its installer in a console window; click Check again once it is installed" };
                let (state, icon, tone, chip) = match (self.clis.1[k], signed[k]) {
                    (false, _) => ("not installed", RING, DIM, Some(("Download", Do::Get(pr.id), download))),
                    (true, false) => ("installed", DOT, TEXT, Some(("Sign in", Do::SignIn(pr.id), "Opens its own sign-in in a console window"))),
                    (true, true) => ("signed in", inspect::status_icon(crate::agents::Status::Done), TEXT, update),
                };
                if newer.is_some() && chip.is_some_and(|c| matches!(c.1, Do::Update(_))) && !job.is_some_and(|j| matches!(j.phase, setup::Phase::Waiting | setup::Phase::Running)) {
                    ready.push(pr.id);
                }
                let side = [Some(state.to_string()), have.clone().filter(|_| self.clis.1[k]), newer.map(|n| format!("{n} is out"))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                let key = format!("setup-provider:{}", pr.id);
                match job.map(|j| (&j.phase, &j.lines)) {
                    Some((setup::Phase::Waiting, _)) => rows.push(Row { key, icon: Some(("", DIM)), text: pr.name.into(), side: "Waiting for another update…".into(), tone: TEXT, ..Row::default() }),
                    Some((setup::Phase::Running, lines)) => {
                        rows.push(Row { key, icon: Some(("", DIM)), text: pr.name.into(), side: "Updating…".into(), tone: TEXT, ..Row::default() });
                        rows.extend(tail_of(lines, 6));
                    }
                    done => {
                        rows.push(Row { key, icon: Some((icon, tone)), text: pr.name.into(), side, tone: TEXT, chip, ..Row::default() });
                        match done {
                            Some((setup::Phase::Failed(e), lines)) => {
                                rows.push(line(&format!("setup-failed:{}", pr.id), &format!("The {} update failed: {e}", pr.name), RED, None));
                                rows.extend(tail_of(lines, 3).into_iter().filter(|r| !e.contains(&r.text)));
                            }
                            Some((setup::Phase::Done(said), _)) => rows.push(line(&format!("setup-updated:{}", pr.id), &format!("{}: {said}", pr.name), TEXT, None)),
                            _ => {}
                        }
                    }
                }
            }
            if ready.len() > 1 {
                rows.insert(at, line("setup-update-all", &ui.counted("setup:updates", [ready.len() as f64], |[n]| format!("{n} updates are out")), TEXT, Some(("Update all", Do::UpdateAll, "Updates each of them at the same time; CLIs that install through npm go one after another"))));
            }
            all = ready;
        }
        let keyed = focused && p.adding.is_none();
        let usable: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].chip.is_some()).collect();
        let step_by = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step_by != 0 && !usable.is_empty() {
            let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
            let next = at.map_or(if step_by > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step_by).clamp(0, usable.len() as i32 - 1) as usize);
            p.row = Some(usable[next]);
        }
        let activate = keyed && ui.key(NamedKey::Enter);
        let mut did = None;
        if p.adding.is_some() && focused {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                did = Some(Do::Paste);
            }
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
            if r.chip.is_some() && (ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let inset = ui.px(8.0);
            let mut label = Rect { x: at.x + inset, w: at.w - inset * 2.0, ..at };
            let mut right = label.x + label.w;
            if let Some((word, act, tip)) = r.chip {
                let icon = match word {
                    "Sign in" => LOGIN,
                    "Check again" | "Retry" => REFRESH,
                    "Open the page" | "Change plan" => GLOBE,
                    "Paste" => inspect::EDIT,
                    "Send" => CHECK,
                    "Sign out" => CROSS,
                    _ => TO_BOTTOM,
                };
                let c = icon_chip(ui, &format!("{}-button", r.key), icon, right, at, view);
                right = c.x - ui.px(8.0);
                ui.hint(c, &format!("{word}\n{tip}"));
                ui.describe(format!("{}-button", r.key), Role::Button, format!("{word}: {}", r.text), c);
                if ui.clicked(c) || (activate && p.row == Some(i)) {
                    did = Some(act);
                }
            }
            if let Some((icon, tone)) = r.icon {
                match icon.is_empty() {
                    true => _ = ui.row_orb(label, Some(view)),
                    false => _ = ui.text_in(icon, label, small, tone, Font::Icon, Some(view)),
                }
                (label.x, label.w) = (label.x + ui.px(S24), label.w - ui.px(S24));
            }
            if !r.side.is_empty() {
                let side = ui.fit(&r.side, small, Font::Text, (right - label.x) * 0.5);
                let sw = ui.measure(&side, small, Font::Text);
                ui.text_in(&side, Rect { x: right - sw, w: sw, ..label }, small, DIM, Font::Text, Some(view));
                right -= sw + ui.px(S12);
            }
            let text = Rect { w: (right - label.x).max(0.0), ..label };
            let spoken = if r.side.is_empty() { r.text.clone() } else { format!("{}, {}", r.text, r.side) };
            if r.key == "setup-code" && p.adding.is_some() {
                connector_field(ui, p.input, (text, at, view), focused, "The code from the sign-in page", ("setup-code-field", "The code from the sign-in page, Enter sends it, Esc cancels"));
                continue;
            }
            let (font, tsize) = if r.mono { (Font::Mono, small) } else { (Font::Text, size) };
            let fitted = ui.fit(&r.text, tsize, font, text.w);
            ui.text_in(&fitted, text, tsize, r.tone, font, Some(view));
            if fitted != r.text {
                ui.hint(text.intersect(&view), &r.text);
            }
            ui.describe(r.key.clone(), if r.tone == RED { Role::Alert } else { Role::Label }, spoken, shown);
            if r.key == "setup-code" && ui.clicked(Rect { w: (right - shown.x).max(0.0), ..shown }) {
                did = Some(Do::Paste);
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        match did {
            Some(Do::Run(job)) if !demo && far.is_some() => crate::remote::start(&hub, job, far.map(|f| f.1).unwrap_or_default()),
            Some(Do::Check) if !demo && far.is_some() => crate::remote::check(&hub, far.map(|f| f.1).unwrap_or_default()),
            Some(Do::Run(job)) if far.is_none() => {
                p.sub = None;
                self.setup_job(job);
            }
            Some(Do::Check) if !demo => self.check_cli(),
            Some(Do::Get(id)) if !demo => return Some(Action::Provider(id)),
            Some(Do::Update(id)) if !demo => self.update_cli(id),
            Some(Do::UpdateAll) if !demo => all.into_iter().for_each(|id| self.update_cli(id)),
            Some(Do::SignIn(id)) if !demo => return Some(Action::SignIn(id, None)),
            Some(Do::Plan(url)) => self.plan_page(url),
            Some(Do::Open) if !demo => _ = s.url.as_deref().map(crate::platform::browse),
            Some(Do::Paste) if p.adding.is_none() => {
                p.adding = Some(0);
                p.row = rows.iter().position(|r| r.key == "setup-code");
                ui.set_input_in(p.input, "", Font::Mono);
            }
            Some(Do::Paste) => {
                let code = ui.inputs[p.input].text();
                let (ok, said) = match () {
                    _ if demo => (true, "The demo changes nothing"),
                    _ if setup::paste(&hub, &code) => (true, "Sent the code to Claude Code"),
                    _ => (false, "Paste the code the sign-in page shows"),
                };
                (self.notice_ok, self.notice) = (ok, Some(said.into()));
                p.adding = None;
                ui.set_input(p.input, "");
            }
            Some(_) => (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into())),
            None => {}
        }
        None
    }
}
