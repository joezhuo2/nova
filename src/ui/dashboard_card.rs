use super::*;

pub const SECTIONS: [(&str, &str, &str, &str); 7] = [
    ("usage", CHART, "Usage", "Your plan limits and today's tokens"),
    ("needs", NEEDS, "Needs you", "Agents that wait for an answer"),
    ("tasks", ACTIVITY, "Background tasks", "Shells and agents your chats left running"),
    ("schedules", CLOCK, "Scheduled prompts", "The next prompts that start by themselves"),
    ("agents", CHATS, "Active agents", "Chats that are working now"),
    ("system", help::HEALTH, "System", "Processor, memory, disk and graphics use"),
    ("notes", help::NOTES, "Release notes", "What this version of Nova changed"),
];
const MOST: usize = 4;
const FRESH_USAGE: f32 = 600.0;

pub fn known(names: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for n in names {
        if SECTIONS.iter().any(|s| s.0 == n) && !kept.contains(&n) {
            kept.push(n);
        }
    }
    kept
}

pub fn every() -> Vec<String> {
    SECTIONS.map(|s| s.0.to_string()).to_vec()
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Go {
    Section(&'static str),
    Chat(String),
    Task(String, String),
}

struct Line {
    key: String,
    text: String,
    side: String,
    tone: [u8; 4],
    go: Option<Go>,
}

impl Shell {
    pub fn toggle_dashboard(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.dashboard && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.focus_on(ui, "", Panel { dashboard: true, ..Panel::default() });
        }
    }

    fn dashboard_lines(&mut self, ui: &Ui, v: &View, p: &mut Panel, id: &'static str) -> (Vec<Line>, &'static str) {
        let line = |key: String, text: String, side: String, go: Go| Line { key, text, side, tone: DIM, go: Some(go) };
        let title = |a: &Agent| if a.title.is_empty() { "Untitled agent".to_string() } else { inspect::short(&a.title, 200) };
        let mut rows = Vec::new();
        let none = match id {
            "usage" => {
                if ui.time - self.usage_read > FRESH_USAGE && !cfg!(test) {
                    self.usage_read = ui.time;
                    self.read_usage();
                }
                let (usage, limits, names) = self.in_use(v.store, None);
                let sets = ring_sets(&self.config.providers, usage, &limits, v.now);
                for (provider, name, _, text) in &sets {
                    for (i, l) in text.lines().filter(|l| *l != *name).enumerate() {
                        let mut cells = l.split('\t');
                        let what = cells.next().unwrap_or_default();
                        let cells: Vec<&str> = cells.collect();
                        let used = cells.first().and_then(|c| c.strip_suffix('%')?.parse::<f64>().ok()).unwrap_or(0.0);
                        let side = spoken(&cells.join(" · "));
                        let text = if let Some(login) = names.get(*provider) { format!("{login} {what}") } else if sets.len() > 1 { format!("{name} {what}") } else { what.to_string() };
                        rows.push(Line { tone: usage_color(used / 100.0), ..line(format!("{provider}:{i}"), text, side, Go::Section(id)) });
                    }
                }
                if let Some(n) = self.history.today() {
                    rows.push(line("today".into(), "Tokens today".into(), inspect::count(n), Go::Section(id)));
                }
                ""
            }
            "needs" => {
                rows.extend(needing(v.store).into_iter().map(|(chat, text)| line(chat.clone(), text, String::new(), Go::Chat(chat))));
                "Nothing needs you"
            }
            "tasks" => {
                let now = v.now * 1000;
                rows.extend(v.store.agents.iter().flat_map(|a| a.tasks.iter().map(move |t| (a, t))).map(|(a, t)| line(t.id.clone(), inspect::short(&t.description, 200), format!("{} · {}", inspect::short(&title(a), 20), inspect::ago(now.saturating_sub(t.started_ms) / 1000)), Go::Task(a.id.clone(), t.id.clone()))));
                "No background tasks running"
            }
            "schedules" => {
                let mut next: Vec<_> = self.config.schedules.iter().enumerate().collect();
                next.sort_by_key(|s| s.1.next);
                rows.extend(next.into_iter().map(|(i, s)| line(i.to_string(), inspect::short(&s.prompt, 200), format!("in {}", inspect::ago(s.next.saturating_sub(v.now))), Go::Section(id))));
                "Nothing scheduled"
            }
            "agents" => {
                let working = super::super::sessions::listed(v.store, "", 0, std::time::SystemTime::now()).into_iter().filter(|a| a.status == Status::Working);
                rows.extend(working.map(|a| line(a.id.clone(), title(a), crate::config::folder_name(&a.home).unwrap_or_default(), Go::Chat(a.id.clone()))));
                "No agents working"
            }
            "system" => {
                let t = self.system_use(v.store).totals.clone();
                let of = |v: Option<[u64; 2]>| v.map(|[used, all]| used as f32 / all.max(1) as f32);
                for (name, share) in [("CPU", t.cpu), ("Memory", of(t.memory)), ("Disk", of(t.disk)), ("GPU", t.gpu)] {
                    let share = share.map(|s| (system_card::percent(s), usage_color(s as f64)));
                    rows.extend(share.map(|(side, tone)| Line { tone, ..line(name.into(), name.into(), side, Go::Section(id)) }));
                }
                "Measuring…"
            }
            _ => {
                let version = env!("CARGO_PKG_VERSION");
                let lines = p.texts.entry("dashboard-notes".into()).or_insert_with(|| {
                    let all = crate::notes::sections(crate::notes::NOVA, Some(version), "running");
                    all.iter().find(|s| s.lines().next().is_some_and(|h| h.ends_with(" · running"))).map_or(Vec::new(), |s| s.lines().filter_map(|l| l.strip_prefix("- ")).map(|l| crate::ui::markdown::plain(l).trim().to_string()).collect())
                });
                rows.extend(lines.iter().enumerate().map(|(i, l)| line(i.to_string(), l.clone(), String::new(), Go::Section(id))));
                "No notes for this version"
            }
        };
        (rows, none)
    }

    pub(super) fn dashboard_card(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, area: Rect, focused: bool) {
        if p.arranging {
            return self.dashboard_choice(ui, p, area, focused);
        }
        let (size, small, row, inset) = (ui.px(13.0), ui.px(12.0), ui.px(28.0), ui.px(8.0));
        let view = ui.well(area);
        let mut lines: Vec<(usize, Line)> = Vec::new();
        for name in self.config.dashboard.clone() {
            let Some(k) = SECTIONS.iter().position(|s| s.0 == name) else { continue };
            let id = SECTIONS[k].0;
            let (mut rows, none) = self.dashboard_lines(ui, v, p, id);
            let more = if id == "usage" { 0 } else { rows.len().saturating_sub(MOST) };
            rows.truncate(rows.len() - more);
            let head = if more > 0 { format!("{} in all", rows.len() + more) } else { String::new() };
            lines.push((0, Line { key: format!("dash:{id}"), text: SECTIONS[k].2.into(), side: head, tone: DIM, go: Some(Go::Section(id)) }));
            if rows.is_empty() {
                rows.push(Line { key: "none".into(), text: none.into(), side: String::new(), tone: DIM, go: None });
            }
            lines.extend(rows.into_iter().map(|r| (2, Line { key: format!("dash-{id}:{}", r.key), ..r })));
        }
        if lines.is_empty() {
            lines.push((1, Line { key: "dash-empty".into(), text: "Every section is off. Edit turns them on".into(), side: String::new(), tone: DIM, go: None }));
        }
        let usable: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].1.go.is_some()).collect();
        let step = if focused { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 && !usable.is_empty() {
            let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
            let next = at.map_or(if step > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step).clamp(0, usable.len() as i32 - 1) as usize);
            p.row = Some(usable[next]);
        }
        let entered = focused && ui.key(NamedKey::Enter);
        let gap = ui.px(S12);
        let tops: Vec<f32> = lines.iter().enumerate().scan(0.0, |y, (i, l)| {
            *y += if l.0 == 0 && i > 0 { gap } else { 0.0 };
            Some(std::mem::replace(y, *y + row))
        }).collect();
        if let Some(top) = p.row.filter(|_| step != 0).map(|r| tops[r]) {
            p.scroll.target = p.scroll.target.min(top).max(top + row - view.h);
        }
        let y0 = ui.scroll_top(&mut p.scroll, view, tops.last().map_or(0.0, |t| t + row));
        for (i, ((kind, l), top)) in lines.iter().zip(&tops).enumerate() {
            let r = Rect::new(view.x, y0 + top, view.w, row);
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            if l.go.is_some() && (ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let mut at = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            if let Some(s) = SECTIONS.iter().find(|s| *kind == 0 && l.go == Some(Go::Section(s.0))) {
                ui.text_in(s.1, at, small, DIM, Font::Icon, Some(view));
            }
            if *kind != 1 {
                at = Rect { x: at.x + ui.px(S24), w: at.w - ui.px(S24), ..at };
            }
            let side = ui.fit(&l.side, small, Font::Text, at.w * 0.5);
            let sw = ui.measure(&side, small, Font::Text);
            ui.text_in(&side, Rect { x: at.x + at.w - sw, w: sw, ..at }, small, l.tone, Font::Text, Some(view));
            let room = (at.w - if sw > 0.0 { sw + ui.px(S12) } else { 0.0 }).max(0.0);
            let (font, tone) = if *kind == 0 { (Font::Label, TEXT) } else if l.go.is_none() { (Font::Text, DIM) } else { (Font::Text, TEXT) };
            let fitted = ui.fit(&l.text, size, font, room);
            ui.text_in(&fitted, Rect { w: room, ..at }, size, tone, font, Some(view));
            if fitted != l.text || side != l.side {
                ui.hint(shown, &[l.text.as_str(), l.side.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"));
            }
            let spoken = if l.side.is_empty() { l.text.clone() } else { format!("{}, {}", l.text, l.side) };
            ui.describe(l.key.clone(), if l.go.is_some() { Role::Button } else { Role::Label }, spoken, shown);
            if l.go.is_some() && (ui.clicked(shown) || (entered && p.row == Some(i))) {
                self.went = l.go.clone();
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
    }

    fn dashboard_choice(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        let (size, small, row, inset) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(8.0));
        let view = ui.well(area);
        let on = self.config.dashboard.len();
        let order: Vec<usize> = self.config.dashboard.iter().filter_map(|n| SECTIONS.iter().position(|s| s.0 == n)).chain((0..SECTIONS.len()).filter(|&k| !self.config.dashboard.iter().any(|n| n == SECTIONS[k].0))).collect();
        let step = if focused { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        let shift = ui.input.mods.shift_key();
        let mut moved = None;
        match p.row {
            Some(r) if step != 0 && shift && r < on => moved = Some((r, r as i32 + step)),
            _ if step != 0 => p.row = Some(p.row.map_or(0, |r| (r as i32 + step).clamp(0, order.len() as i32 - 1) as usize)),
            _ => {}
        }
        let entered = focused && (ui.key(NamedKey::Enter) || ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some());
        if focused && ui.key(NamedKey::Escape) {
            (p.arranging, p.row, p.scroll) = (false, None, Scroll::default());
        }
        let mut flipped = None;
        let mut y = ui.scroll_top(&mut p.scroll, view, order.len() as f32 * row);
        for (i, &k) in order.iter().enumerate() {
            let (id, icon, name, about) = SECTIONS[k];
            let r = Rect::new(view.x, y, view.w, row);
            y += row;
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            if ui.hovered(shown) || (focused && p.row == Some(i)) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let at = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            let t = switch_track(ui, at.x + at.w, r);
            if t.within(&view) {
                ui.switch(&format!("switch:dash:{id}"), t, i < on, super::super::KEY);
            }
            let mut right = t.x - ui.px(S8);
            let mut taken = false;
            for (icon, way, word, live) in [(CHEVRON_DOWN, 1, "down", i + 1 < on), (CHEVRON_UP, -1, "up", i > 0 && i < on)] {
                let b = Rect::new(right - ui.px(24.0), r.y + ((row - ui.px(24.0)) * 0.5).round(), ui.px(24.0), ui.px(24.0));
                right = b.x;
                if !live {
                    continue;
                }
                if ui.button(b) {
                    (moved, taken) = (Some((i, i as i32 + way)), true);
                }
                let w = ui.measure(icon, small, Font::Icon);
                ui.text_in(icon, Rect { x: (b.x + (b.w - w) * 0.5).round(), ..b }, small, DIM, Font::Icon, Some(view));
                ui.hint_row(b, shown, &format!("Move {word} (Shift+{})", if way > 0 { "↓" } else { "↑" }));
                ui.describe(format!("dash-{word}:{id}"), Role::Button, format!("Move {name} {word}"), b.intersect(&view));
            }
            ui.text_in(icon, at, small, DIM, Font::Icon, Some(view));
            let text = Rect { x: at.x + ui.px(S24), w: (right - at.x - ui.px(S24)).max(0.0), ..at };
            let fitted = ui.fit(name, size, Font::Text, text.w);
            ui.text_in(&fitted, text, size, if i < on { TEXT } else { DIM }, Font::Text, Some(view));
            let node = ui.access.len();
            ui.describe(format!("dash-show:{id}"), Role::CheckBox, format!("{name}: {about}"), Rect { w: right - shown.x, ..shown });
            ui.access[node].value = Some(if i < on { "on" } else { "off" }.into());
            if (ui.clicked(shown) && !taken) || (entered && p.row == Some(i)) {
                flipped = Some((i, id));
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        if let Some((from, to)) = moved.filter(|m| (0..on as i32).contains(&m.1)) {
            self.config.dashboard.swap(from, to as usize);
            p.row = Some(to as usize);
            self.config.save();
        } else if let Some((i, id)) = flipped {
            if i < on {
                self.config.dashboard.remove(i);
            } else {
                self.config.dashboard.push(id.into());
            }
            p.row = None;
            self.config.save();
        }
    }

    pub(super) fn arrange_chip(&mut self, ui: &mut Ui, p: &mut Panel, row: Rect, end: Rect) -> Rect {
        let word = if p.arranging { "Done" } else { "Edit" };
        let c = word_chip(ui, word, end.x - ui.px(S8), Rect { y: row.y + ((row.h - ui.px(ROW)) * 0.5).round(), h: ui.px(ROW), ..row }, row);
        ui.hint(c, if p.arranging { "Back to the dashboard" } else { "Choose the sections and their order" });
        ui.describe("dash-edit", Role::Button, if p.arranging { "Done, back to the dashboard" } else { "Edit the dashboard's sections" }, c);
        if ui.clicked(c) {
            (p.arranging, p.row, p.scroll) = (!p.arranging, None, Scroll::default());
        }
        c
    }

    pub(super) fn go(&mut self, ui: &mut Ui, v: &View, to: Go) -> Option<Action> {
        match to {
            Go::Chat(id) => return self.bring(ui, v.store, id),
            Go::Task(agent, task) => {
                self.toggle_tasks(ui);
                if let Some(p) = self.panels.last_mut().filter(|p| p.tasks) {
                    p.task = Some((agent, task));
                }
            }
            Go::Section("usage") => self.open_history(ui),
            Go::Section("system") => self.toggle_system(ui),
            Go::Section("needs") => {
                let needs = needing(v.store);
                if !needs.is_empty() {
                    self.next_needing(ui, &needs);
                }
            }
            Go::Section("agents") if self.sessions.open => self.sessions_top = true,
            Go::Section("agents") => return self.more_run(ui, "sessions", None),
            Go::Section(id) => return self.more_run(ui, id, None),
        }
        None
    }
}
