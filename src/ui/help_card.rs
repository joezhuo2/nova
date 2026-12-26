use super::*;
use crate::doctor::{self, Mark};
use crate::notes::{self, Notes};
use crate::report;

pub(super) const HEALTH: &str = "\u{E95E}";
pub(super) const NOTES: &str = "\u{E8A5}";
pub(super) const ABOUT: &str = "\u{E897}";
const REPO: &str = "https://github.com/joezhuo2/nova";
const SAID: &str = "A native app for managing AI coding agents from Claude, Codex, Gemini and other providers in one window.";
pub(super) const SIGN_OUT: &str = "sign-out";
const TABS: [&str; 2] = ["Nova", "Claude Code"];

#[derive(Default)]
pub(super) struct Report {
    title: String,
    pub text: String,
    body: String,
}

fn scroll_keys(ui: &mut Ui, s: &mut Scroll, view: Rect) {
    let step = ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32;
    let page = ui.key(NamedKey::PageDown) as i32 - ui.key(NamedKey::PageUp) as i32;
    s.target += step as f32 * ui.px(60.0) + page as f32 * view.h * 0.9;
}

impl Shell {
    pub fn open_doctor(&mut self, ui: &mut Ui, folder: Option<PathBuf>) {
        // shortcut: a remote folder's project settings are not checked, only this PC's install; check them over crate::remote when someone asks
        let folder = folder.filter(|f| crate::remote::split(f).is_none());
        self.focus_on(ui, "", Panel { doctor: true, ..Panel::default() });
        if let Some(p) = self.panels.last_mut() {
            p.folder = folder.clone();
        }
        self.run_doctor(folder);
    }

    fn run_doctor(&mut self, folder: Option<PathBuf>) {
        if self.repos.demo.is_some() {
            return *doctor::lock(&self.doctor) = doctor::demo();
        }
        doctor::run(&self.doctor, &self.setup, self.config.agent_env(), folder);
    }

    pub fn open_notes(&mut self, ui: &mut Ui) {
        self.focus_on(ui, "", Panel { notes: true, ..Panel::default() });
    }

    pub fn toggle_notes(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.notes && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.open_notes(ui);
        }
    }

    pub fn demo_notes(&mut self, ui: &mut Ui, name: &str) {
        if self.repos.demo.is_none() {
            return;
        }
        *notes::lock(&self.release) = Notes { text: (name != "offline").then(|| notes::DEMO.into()), failed: name == "offline", loading: false };
        self.open_notes(ui);
        let tab = (name != "nova") as usize;
        if let Some(p) = self.panels.last_mut() {
            (p.tab, p.tab_pos, p.tab_glide, p.scroll) = (tab, [tab as f32; 2], Rubber::new(tab as f32), Scroll::default());
        }
    }

    pub fn sign_out(&mut self, ui: &mut Ui) {
        let s = crate::setup::lock(&self.setup).clone();
        self.open_setup(ui);
        if s.checked && !s.signed_in {
            return (self.notice_ok, self.notice) = (false, Some("You are not signed in to Claude".into()));
        }
        if let Some(p) = self.panels.last_mut() {
            p.sub = Some(SIGN_OUT.into());
        }
    }

    pub fn feedback(&mut self, ui: &mut Ui, title: &str) {
        let cli = crate::setup::lock(&self.setup).version.clone();
        ui.link = Some(notes::feedback_url(title, env!("CARGO_PKG_VERSION"), &crate::platform::os_version(), cli.as_deref()));
        let said = if self.repos.demo.is_some() { "The demo opens no browser" } else { "Opened a new Nova issue in your browser: say what happened, then submit it" };
        (self.notice_ok, self.notice) = (true, Some(said.into()));
    }

    pub fn report(&mut self, ui: &mut Ui, title: &str) {
        let c = &self.config;
        let names = report::names();
        let pick = |k: Pick, v: &str| k.choices().iter().find(|x| x.1 == v).map_or("custom".to_string(), |x| x.1.to_string());
        let on = |b: bool| if b { "on" } else { "off" };
        let count = |n: usize| n.to_string();
        let known: Vec<_> = crate::agents::acp::PROVIDERS.iter().map(|p| p.id).filter(|id| c.providers.iter().any(|x| x == id)).collect();
        let versions = self.versions.1.lock().unwrap().clone();
        let clis = crate::agents::acp::PROVIDERS.iter().zip(versions).filter_map(|(p, v)| Some(format!("{} {}", p.name, v.0?))).collect::<Vec<_>>().join(", ");
        let facts = [
            format!("Nova: {}", env!("CARGO_PKG_VERSION")),
            format!("OS: {}", crate::platform::os_version()),
            format!("GPU: {}", report::scrub(&self.adapter, &names)),
            format!("Window: {:.0} x {:.0} at {:.0}%, {}", ui.size.x, ui.size.y, ui.scale * 100.0, crate::config::LAYOUTS.iter().find(|l| l.1 == c.layout).map_or("Orbit", |l| l.0)),
            format!("Claude CLI: {}", crate::setup::lock(&self.setup).version.as_deref().unwrap_or("not found")),
            format!("Other CLIs: {}", if clis.is_empty() { "not checked" } else { &clis }),
        ];
        let settings = [
            format!("Providers: {}", if known.is_empty() { "Claude only".into() } else { known.join(", ") }),
            format!("Theme: {}, zoom {}%", c.theme, c.zoom),
            format!("Permission mode: {}, effort: {}", pick(Pick::Mode, &c.mode), pick(Pick::Effort, &c.effort)),
            format!("Frame rate: {}, reduced motion: {}", c.frame_rate, c.reduced_motion.map_or("system", on)),
            format!("Strands at most: {}, bent space: {}, bent strands: {}", c.max_strands, on(c.bend_space), on(c.bend_strands)),
            format!("Hover tips: {}, Vim keys: {}, tools in messages: {}", on(c.hover_tips), on(c.vim), on(c.tools_in_messages)),
            format!("Worktrees: {}, Chrome: {}, computer use: {}", on(c.worktree), on(c.chrome), on(c.computer)),
            format!("Shared memory: {}, one instructions file: {}, sharing: {}, chats call chats: {}, lessons: {}, accepted by themselves: {}", on(c.shared_memory), on(c.unified_instructions), on(c.share), on(c.calls), on(c.lessons), on(c.accept_lessons)),
            format!("Remotes: {}, projects: {}, local servers: {}, schedules: {}", count(c.remotes.len()), count(c.projects.len()), count(c.servers.len()), count(c.schedules.len())),
        ];
        let log = if self.repos.demo.is_some() || cfg!(test) { String::new() } else { report::read(crate::crash::files()) };
        let log: Vec<String> = report::log(&log).iter().map(|l| report::scrub(l, &names)).collect();
        let made = Report { title: title.into(), text: report::full(&facts, &settings, &log), body: report::body(&facts) };
        self.focus_on(ui, "", Panel { report: Some(Report::default()), ..Panel::default() });
        if let Some(p) = self.panels.last_mut() {
            (p.report, p.scroll) = (Some(made), Scroll::default());
        }
    }

    pub(super) fn report_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        const SAID: &str = "Nothing is sent yet. This is all of it, with paths, names and chat text left out. Open issue copies it and opens GitHub, where you say what happened and submit.";
        let Some(r) = &p.report else { return };
        let (small, tall, gap) = (ui.px(12.0), ui.px(32.0), ui.px(8.0));
        let said = ui.wrapped_height(SAID, small, area.w);
        ui.wrapped(SAID, Vec2::new(area.x, area.y), small, DIM, Font::Text, area.w, Some(area));
        ui.describe("report-note", Role::Label, SAID, Rect { h: said, ..area }.intersect(&area));
        let top = said + gap + tall + gap;
        let row = Rect { y: area.y + said + gap, h: tall, ..area };
        let open = word_chip(ui, "Open issue", area.x + area.w, row, area);
        let copy = word_chip(ui, "Copy", open.x - gap, row, area);
        ui.hint(open, "Copies the text and opens a new issue in your browser");
        for (key, name, at) in [("report-open", "Copy the text and open a new issue on GitHub", open), ("report-copy", "Copy the text", copy)] {
            ui.describe(key, Role::Button, name, at.intersect(&area));
        }
        let (opened, copied) = (ui.clicked(open.intersect(&area)), ui.clicked(copy.intersect(&area)));
        let view = ui.well(Rect { y: area.y + top, h: (area.h - top).max(0.0), ..area });
        let (x, w) = (view.x + gap, view.w - gap * 2.0);
        if focused {
            scroll_keys(ui, &mut p.scroll, view);
        }
        let tall = ui.wrapped_height(&r.text, small, w);
        let y = ui.scroll_top(&mut p.scroll, view, tall);
        ui.wrapped(&r.text, Vec2::new(x, y), small, TEXT, Font::Text, w, Some(view));
        ui.describe("report-text", Role::Document, r.text.clone(), view);
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        p.scroll.content += top;
        if (opened || copied) && !cfg!(test) {
            Ui::copy(r.text.clone());
        }
        if opened {
            ui.link = Some(notes::issue_url(&r.title, &r.body));
        }
        if opened || copied {
            let demo = self.repos.demo.is_some();
            let said = match opened {
                true if demo => "The demo opens no browser",
                true => "Copied the details and opened a new issue: say what happened, paste the details, then submit it",
                false => "Copied the bug report",
            };
            (self.notice_ok, self.notice) = (true, Some(said.into()));
        }
    }

    pub(super) fn toggle_about(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.about && self.open) {
            (p.closing, self.open) = (true, false);
            return;
        }
        self.focus_on(ui, "", Panel { about: true, ..Panel::default() });
        if let Some(p) = self.panels.last_mut() {
            p.sub = Some(format!("{} · {}", env!("CARGO_PKG_VERSION"), crate::platform::os_version()));
        }
    }

    pub(super) fn about_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect) {
        let (size, small, tall) = (ui.px(13.0), ui.px(12.0), ui.px(32.0));
        let view = ui.well(area);
        let version = p.sub.clone().unwrap_or_default();
        let (x, w) = (view.x + ui.px(8.0), view.w - ui.px(16.0));
        let (head, gap) = (ui.px(48.0), ui.px(12.0));
        let said = ui.wrapped_height(SAID, size, w);
        let y = ui.scroll_top(&mut p.scroll, view, head + gap + said + gap + tall);
        let orb = ui.px(40.0);
        let mark = Rect::new(x, y + ((head - orb) * 0.5).round(), orb, orb);
        if mark.within(&view) {
            ui.orb(mark, orb);
        }
        let row = Rect::new(x + orb + gap, y, w - orb - gap, head);
        ui.text_in("Nova", Rect { h: ui.px(26.0), ..row }, ui.px(18.0), TEXT, Font::Title, Some(view));
        let copy = Rect::new(row.x + row.w - ui.px(28.0), y + ui.px(10.0), ui.px(28.0), ui.px(28.0));
        let line = Rect { y: y + ui.px(26.0), w: row.w - ui.px(36.0), h: ui.px(20.0), ..row };
        let shown = ui.fit(&version, small, Font::Text, line.w);
        ui.text_in(&shown, line, small, DIM, Font::Text, Some(view));
        ui.describe("about-version", Role::Label, version.clone(), line.intersect(&view));
        ui.press_icon("about:copy", copy, "\u{E8C8}", size, DIM);
        ui.hint(copy, "Copy the version and system");
        ui.describe("about-copy", Role::Button, "Copy the version and system", copy.intersect(&view));
        if ui.clicked(copy.intersect(&view)) {
            if !cfg!(test) {
                Ui::copy(format!("Nova {version}"));
            }
            (self.notice_ok, self.notice) = (true, Some("Copied the version and system".into()));
        }
        ui.wrapped(SAID, Vec2::new(x, y + head + gap), size, TEXT, Font::Text, w, Some(view));
        let links = Rect::new(x, y + head + gap * 2.0 + said, w, tall);
        let mut right = x;
        for (key, name, to) in [("source", "Source on GitHub", ""), ("releases", "Release notes", "/releases"), ("privacy", "Privacy", "/blob/main/docs/privacy.md"), ("licence", "MIT licence", "/blob/main/LICENSE")] {
            right += ui.measure(name, small, Font::Text) + ui.px(S16);
            let c = word_chip(ui, name, right, links, view);
            right += ui.px(8.0);
            let to = format!("{REPO}{to}");
            ui.hint(c, &to);
            ui.describe(format!("about-{key}"), Role::Link, name, c.intersect(&view));
            if ui.clicked(c.intersect(&view)) {
                ui.link = Some(to);
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
    }

    pub(super) fn doctor_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        struct Row {
            key: String,
            icon: Option<(&'static str, [u8; 4])>,
            name: String,
            said: String,
            tone: [u8; 4],
            thin: bool,
            mono: bool,
            chip: bool,
        }
        let row = |key: String, name: &str, said: &str, tone: [u8; 4]| Row { key, icon: None, name: name.into(), said: said.into(), tone, thin: false, mono: false, chip: false };
        let (size, small, tall, lh) = (ui.px(13.0), ui.px(12.0), ui.px(32.0), ui.px(18.0));
        let view = ui.well(area);
        let d = doctor::lock(&self.doctor).clone();
        let count = |m: Mark| d.checks.iter().filter(|c| c.mark == m).count();
        let status = match () {
            _ if d.checks.is_empty() && d.running => "Checking the CLI, sign-in, settings and MCP servers…".to_string(),
            _ if d.checks.is_empty() => "Not checked yet".to_string(),
            _ => ui.counted("doctor", [Mark::Pass, Mark::Warn, Mark::Fail].map(|m| count(m) as f64), |[pass, warn, fail]| format!("{pass} passed · {} · {}", inspect::plural(warn as usize, "warning"), inspect::plural(fail as usize, "problem"))),
        };
        let mut rows = vec![Row { chip: !d.running, icon: (d.running && d.checks.is_empty()).then_some(("", DIM)), ..row("doctor-status".into(), &status, "", TEXT) }];
        for (i, c) in d.checks.iter().enumerate() {
            let icon = match c.mark {
                Mark::Pass => (inspect::status_icon(crate::agents::Status::Done), TEXT),
                Mark::Warn => (MAX_WARNING, crate::ui::AMBER),
                Mark::Fail => (inspect::status_icon(crate::agents::Status::Error), RED),
            };
            let mark = format!("{:?}", c.mark).to_lowercase();
            rows.push(Row { icon: Some(icon), ..row(format!("doctor-check:{i}:{mark}"), &c.name, &c.said, TEXT) });
            if !c.fix.is_empty() {
                rows.push(Row { thin: true, ..row(format!("doctor-fix:{i}"), "", &c.fix, DIM) });
            }
        }
        match &d.report {
            Some(Ok(lines)) => {
                rows.push(row("doctor-report".into(), "claude doctor", "", DIM));
                rows.extend(lines.iter().enumerate().map(|(k, l)| Row { thin: true, mono: true, ..row(format!("doctor-out:{k}"), "", l, DIM) }));
            }
            Some(Err(e)) => rows.push(row("doctor-report".into(), "claude doctor", &format!("Did not run: {e}"), DIM)),
            None if !d.checks.is_empty() => rows.push(row("doctor-report".into(), "claude doctor", "Running…", DIM)),
            None => {}
        }
        let widest = ui.measure("claude doctor", size, Font::Text);
        let column = d.checks.iter().map(|c| ui.measure(&c.name, size, Font::Text)).fold(widest, f32::max) + ui.px(S24 + S16);
        if focused {
            scroll_keys(ui, &mut p.scroll, view);
        }
        let mut again = focused && !d.running && ui.key(NamedKey::Enter);
        let heights: Vec<f32> = rows.iter().map(|r| if r.thin { lh } else { tall }).collect();
        let mut y = ui.scroll_top(&mut p.scroll, view, heights.iter().sum());
        for (r, h) in rows.iter().zip(heights) {
            let at = Rect::new(view.x, y, view.w, h);
            y += h;
            let shown = at.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let inset = ui.px(8.0);
            let mut right = at.x + at.w - inset;
            if r.chip {
                let c = word_chip(ui, "Run again", right, at, view);
                right = c.x - ui.px(8.0);
                ui.hint(c, "Runs every check and claude doctor again");
                ui.describe("doctor-again", Role::Button, "Run again", c);
                again |= ui.clicked(c);
            }
            let x = at.x + inset;
            match r.icon {
                Some(("", _)) => _ = ui.row_orb(Rect { x, ..at }, Some(view)),
                Some((icon, tone)) => _ = ui.text_in(icon, Rect { x, ..at }, small, tone, Font::Icon, Some(view)),
                None => {}
            }
            let indent = if r.icon.is_some() || r.thin { x + ui.px(S24) } else { x };
            let name_w = if r.said.is_empty() { right - indent } else if r.name.is_empty() { 0.0 } else { column - (indent - x) };
            ui.text_in(&r.name, Rect { x: indent, w: name_w.max(0.0), ..at }, size, r.tone, Font::Text, Some(view));
            let said = Rect { x: indent + name_w, w: (right - indent - name_w).max(0.0), ..at };
            let (font, tsize) = if r.mono { (Font::Mono, small) } else { (Font::Text, size) };
            let fitted = ui.fit(&r.said, tsize, font, said.w);
            ui.text_in(&fitted, said, tsize, if r.icon.is_some() { DIM } else { r.tone }, font, Some(view));
            if fitted != r.said {
                ui.hint(said.intersect(&view), &r.said);
            }
            let spoken = [r.name.as_str(), r.said.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(": ");
            ui.describe(r.key.clone(), if r.icon.is_some_and(|i| i.1 == RED) { Role::Alert } else { Role::Label }, spoken, shown);
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        if again {
            self.run_doctor(p.folder.clone());
        }
    }

    pub(super) fn notes_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        let (size, tab_h, tall) = (ui.px(13.0), ui.px(ROW_LIST + S8), ui.px(ROW));
        let before = ui.inputs[p.input].text();
        let field = Rect { h: tall, ..area };
        if (focused && shortcut(ui, "Ctrl+F")) || ui.clicked(field) {
            p.finding = true;
        }
        if focused && ui.key(NamedKey::Escape) {
            match before.is_empty() {
                true => (p.closing, self.open) = (true, false),
                false => ui.set_input(p.input, ""),
            }
        }
        let top = tall + ui.px(S12);
        let under = Rect { y: area.y + top, h: (area.h - top).max(0.0), ..area };
        let side = Rect { w: ui.px(RAIL_W), ..under };
        let body = Rect { x: side.x + side.w + ui.px(S24), w: under.w - side.w - ui.px(S24), ..under };
        let tips = ["Nova's changelog, built into this version".to_string(), "Claude Code's release notes from its GitHub repository".to_string()];
        let step = focused.then(|| self.tab_step(ui)).flatten().map(|s| cycle(p.tab, s, TABS.len()));
        if let Some(i) = pills(ui, &TABS, p.tab, p.tab_pos, side, "notes-tab", &tips).or(step) {
            (p.tab, p.section, p.scroll, p.tree_scroll) = (i, 0, Scroll::default(), Scroll::default());
        }
        let versions = Rect { y: side.y + tab_h, h: (side.h - tab_h).max(0.0), ..side };
        let view = Rect { x: body.x, w: body.w, ..ui.well(body) };
        let demo = self.repos.demo.is_some();
        if p.tab == 1 && demo {
            let mut n = notes::lock(&self.release);
            if n.text.is_none() && !n.failed {
                n.text = Some(notes::DEMO.into());
            }
        } else if p.tab == 1 {
            notes::load(&self.release, false);
        }
        let cli = crate::setup::lock(&self.setup).version.clone().or_else(|| demo.then(|| "2.1.337".into()));
        let (loading, failed, len) = {
            let n = notes::lock(&self.release);
            (n.loading, n.failed, n.text.as_ref().map(String::len))
        };
        let key = if p.tab == 0 { format!("notes:0:{}", env!("CARGO_PKG_VERSION")) } else { format!("notes:1:{}:{}", cli.as_deref().unwrap_or_default(), len.unwrap_or(0)) };
        if !p.texts.contains_key(&key) {
            let found = match p.tab {
                0 => notes::sections(notes::NOVA, Some(env!("CARGO_PKG_VERSION")), "running"),
                _ => notes::lock(&self.release).text.as_deref().map_or(Vec::new(), |t| notes::sections(t, cli.as_deref(), "installed")),
            };
            let tab = format!("notes:{}:", p.tab);
            p.texts.retain(|k, _| !k.starts_with(&tab));
            p.texts.insert(key.clone(), found);
        }
        let note = match (p.tab, len, failed) {
            (0, ..) => None,
            (_, None, true) => Some(("notes-offline", "Could not load them. You may be offline", true)),
            (_, None, false) => Some(("notes-loading", if loading { "Loading Claude Code's release notes…" } else { "No release notes yet" }, false)),
            (_, Some(_), true) => Some(("notes-stale", "Could not refresh them, so this is the copy saved earlier", true)),
            _ => None,
        };
        if focused {
            scroll_keys(ui, &mut p.scroll, view);
        }
        let mut retry = focused && note.is_some_and(|n| n.2) && ui.key(NamedKey::Enter);
        search_bar(ui, p.input, field, focused && p.finding, "Search release notes", "Search every version (Ctrl+F)", "notes");
        let typed = ui.inputs[p.input].text();
        if typed != before {
            (p.section, p.scroll, p.tree_scroll) = (0, Scroll::default(), Scroll::default());
        }
        let query = typed.trim().to_lowercase();
        let secs: Vec<(usize, &String)> = p.texts[&key].iter().enumerate().filter(|(_, s)| query.is_empty() || s.to_lowercase().contains(&query)).collect();
        let none = secs.is_empty() && !query.is_empty() && note.is_none_or(|n| n.0 == "notes-stale");
        let gap = ui.px(S24);
        let mut end = note.map_or(0.0, |_| tall);
        let reach = p.scroll.pos.max(p.scroll.target) + view.h;
        let heights: Vec<f32> = secs.iter().scan(end, |at, (_, s)| {
            let h = ui.tall(s, size, view.w, true, *at < reach);
            *at += h + gap;
            Some(h)
        }).collect();
        let tops: Vec<f32> = heights.iter().map(|h| (end, end += h + gap).0).collect();
        let total = tops.last().zip(heights.last()).map_or(end.max(tall), |(t, h)| if secs.len() > 1 { t + h.max(view.h) } else { t + h });
        let stops: Vec<RailRow> = secs.iter().map(|(i, s)| {
            let head = s.lines().next().unwrap_or_default().trim_start_matches("## ");
            let version = head.split_whitespace().next().unwrap_or_default().trim_start_matches('v');
            let tag = ["running", "installed"].into_iter().find(|t| head.ends_with(&format!(" · {t}"))).unwrap_or("");
            RailRow { icon: "", name: format!("v{version}"), tag: tag.into(), key: format!("notes-nav:{i}"), tip: head.to_string() }
        }).collect();
        let row = rail_step(ui);
        let y0 = ui.scroll_top(&mut p.tree_scroll, versions, row * stops.len() as f32);
        let glide = p.section_glide.toward(p.section as f32, ui.motion_dt());
        if let Some(k) = rail(ui, &stops, p.section, glide, (y0, row), versions) {
            p.scroll.target = tops[k];
        }
        ui.scroll_cue(p.tree_scroll.pos, p.tree_scroll.content, versions);
        let mut y = ui.scroll_top(&mut p.scroll, view, total);
        let at = tops.iter().rposition(|t| *t <= p.scroll.target + 1.0).unwrap_or(0);
        if at != p.section {
            p.section = at;
            p.tree_scroll.target = p.tree_scroll.target.max((at + 1) as f32 * row - versions.h).min(at as f32 * row);
        }
        let back = crate::ui::sessions::BackToTop::new(ui, &p.scroll, view, "notes-top");
        if let Some((nkey, said, can_retry)) = note {
            let at = Rect::new(view.x, y, view.w, tall);
            y += tall;
            let mut right = at.x + at.w;
            if can_retry {
                let c = word_chip(ui, "Retry", right, at, view);
                right = c.x - ui.px(8.0);
                ui.hint(c, "Downloads Claude Code's release notes again");
                ui.describe("notes-retry", Role::Button, format!("Retry: {said}"), c);
                retry |= ui.clicked(c);
            }
            let text = Rect { w: (right - at.x).max(0.0), ..at };
            if loading && nkey == "notes-loading" {
                ui.loading(said, text, size, DIM, Some(view));
            } else {
                let fitted = ui.fit(said, size, Font::Text, text.w);
                ui.text_in(&fitted, text, size, if can_retry { crate::ui::AMBER } else { DIM }, Font::Text, Some(view));
            }
            ui.describe(nkey, if can_retry { Role::Alert } else { Role::Label }, said, at.intersect(&view));
        }
        if none {
            let at = Rect::new(view.x, y, view.w, tall);
            ui.text_in("No versions match", at, size, DIM, Font::Text, Some(view));
            ui.describe("notes-none", Role::Label, "No versions match", at.intersect(&view));
        }
        ui.find = query;
        for ((i, s), h) in secs.iter().zip(heights) {
            let at = Rect::new(view.x, y, view.w, h);
            if at.overlaps(&view) {
                ui.markdown(s, Vec2::new(view.x, y), size, TEXT, view.w, view);
                ui.describe(format!("notes-section:{}:{i}", p.tab), Role::Label, s.lines().next().unwrap_or_default().trim_start_matches("## "), at.intersect(&view));
            }
            y += h + gap;
        }
        ui.find.clear();
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        back.draw(ui, &mut p.scroll);
        if retry && demo {
            (self.notice_ok, self.notice) = (true, Some("The demo downloads nothing".into()));
        } else if retry {
            notes::load(&self.release, true);
        }
    }
}
