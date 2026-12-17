use super::*;
use crate::doctor::{self, Mark};
use crate::notes::{self, Notes};

pub(super) const HEALTH: &str = "\u{E95E}";
pub(super) const NOTES: &str = "\u{E8A5}";
pub(super) const SIGN_OUT: &str = "sign-out";
const TABS: [&str; 2] = ["Nova", "Claude Code"];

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
        ui.fill(area, ui.px(8.0), crate::ui::BUBBLE);
        let pad = ui.px(8.0);
        let view = Rect::new(area.x + pad, area.y + pad, area.w - pad * 2.0, (area.h - pad * 2.0).max(0.0));
        let d = doctor::lock(&self.doctor).clone();
        let count = |m: Mark| d.checks.iter().filter(|c| c.mark == m).count();
        let status = match () {
            _ if d.checks.is_empty() && d.running => "Checking the CLI, sign-in, settings and MCP servers…".to_string(),
            _ if d.checks.is_empty() => "Not checked yet".to_string(),
            _ => format!("{} passed · {} · {}", count(Mark::Pass), inspect::plural(count(Mark::Warn), "warning"), inspect::plural(count(Mark::Fail), "problem")),
        };
        let mut rows = vec![Row { chip: !d.running, icon: (d.running && d.checks.is_empty()).then_some(("", DIM)), ..row("doctor-status".into(), &status, "", TEXT) }];
        for (i, c) in d.checks.iter().enumerate() {
            let icon = match c.mark {
                Mark::Pass => (inspect::status_icon(crate::agents::Status::Done), crate::ui::ADDED),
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
        let column = d.checks.iter().map(|c| ui.measure(&c.name, size, Font::Text)).fold(widest, f32::max) + ui.px(42.0);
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
            let indent = if r.icon.is_some() || r.thin { x + ui.px(22.0) } else { x };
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
        let (size, tab_h, tall) = (ui.px(13.0), ui.px(34.0), ui.px(32.0));
        let tips = ["Nova's changelog, built into this version".to_string(), "Claude Code's release notes from its GitHub repository".to_string()];
        let step = focused.then(|| self.tab_step(ui)).flatten().map(|s| cycle(p.tab, s, TABS.len()));
        if let Some(i) = pills(ui, &TABS, p.tab, p.tab_pos, area, "notes-tab", &tips).or(step) {
            (p.tab, p.scroll) = (i, Scroll::default());
        }
        let body = Rect { y: area.y + tab_h, h: (area.h - tab_h).max(0.0), ..area };
        ui.fill(body, ui.px(8.0), crate::ui::BUBBLE);
        let view = Rect::new(body.x + ui.px(14.0), body.y + ui.px(10.0), body.w - ui.px(28.0), (body.h - ui.px(20.0)).max(0.0));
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
        let secs = &p.texts[&key];
        let gap = ui.px(18.0);
        let heights: Vec<f32> = secs.iter().map(|s| ui.markdown_height(s, size, view.w)).collect();
        let total = note.map_or(0.0, |_| tall) + heights.iter().sum::<f32>() + gap * heights.len().saturating_sub(1) as f32;
        let total = if total > view.h { total + ui.px(34.0) } else { total };
        if focused {
            scroll_keys(ui, &mut p.scroll, view);
        }
        let mut retry = focused && note.is_some_and(|n| n.2) && ui.key(NamedKey::Enter);
        let mut y = ui.scroll_top(&mut p.scroll, view, total);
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
        for (i, (s, h)) in secs.iter().zip(heights).enumerate() {
            let at = Rect::new(view.x, y, view.w, h);
            if at.overlaps(&view) {
                ui.markdown(s, Vec2::new(view.x, y), size, TEXT, view.w, view);
                ui.describe(format!("notes-section:{}:{i}", p.tab), Role::Label, s.lines().next().unwrap_or_default().trim_start_matches("## "), at.intersect(&view));
            }
            y += h + gap;
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        back.draw(ui, &mut p.scroll);
        if retry && demo {
            (self.notice_ok, self.notice) = (true, Some("The demo downloads nothing".into()));
        } else if retry {
            notes::load(&self.release, true);
        }
    }
}
