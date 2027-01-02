use super::*;

pub(super) fn attach(text: &str, images: &[PathBuf], folder: &Path) -> String {
    let paths: String = images.iter().filter_map(|p| crate::remote::seen(folder, p)).map(|p| super::super::input::path_text(&p)).collect();
    format!("{text}{}{paths}", below(text)).trim().to_string()
}

pub(super) fn below(text: &str) -> &'static str {
    if text.lines().last().is_some_and(|l| l.trim_start().starts_with('>')) { "\n\n" } else { " " }
}

pub(super) enum Talk {
    Listening(Option<(String, std::time::Instant)>),
    Thinking(bool),
    Speaking(crate::voice::Speech),
}

impl Talk {
    fn state(&self) -> &'static str {
        match self {
            Talk::Listening(_) => "listening",
            Talk::Thinking(_) => "thinking",
            Talk::Speaking(_) => "speaking",
        }
    }
}

pub(super) fn reply(a: &Agent) -> String {
    let last = a.messages.iter().rposition(|m| m.user).map_or(0, |i| i + 1);
    a.messages.iter().skip(last).filter(|m| !m.thinking && !m.marker).map(|m| crate::voice::prose(&m.text)).collect::<Vec<_>>().join("\n")
}

pub(super) fn hint(agent: Option<&Agent>, typed: &str) -> String {
    let said: Vec<&str> = agent.map_or(Vec::new(), |a| a.messages.iter().filter(|m| !m.thinking).map(|m| m.text.as_str()).collect());
    crate::voice::context(typed, &said[said.len().saturating_sub(6)..])
}

pub(super) fn current_step(a: &Agent, kind: &str) -> Option<String> {
    let call = |s: &crate::agents::Step| format!("{} {}", s.tool, s.arg);
    let text = match kind {
        "off" => None,
        "tool" => a.steps.back().map(call),
        "file" => a.steps.iter().rev().find(|s| FILE_TOOLS.contains(&s.tool.as_str())).map(call),
        "text" => a.messages.iter().rev().find(|m| !m.user && !m.thinking).and_then(|m| super::super::markdown::plain(&m.text).lines().rev().find(|l| !l.trim().is_empty()).map(String::from)),
        "error" => a.error.clone(),
        _ => {
            let todo = a.todos.iter().find(|t| t.status == "in_progress").map(|t| if t.active.is_empty() { &t.text } else { &t.active }).cloned();
            todo.or_else(|| a.steps.back().map(call))
        }
    }?;
    Some(text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty())
}

struct Typing<'a> {
    agent: Option<&'a Agent>,
    sub: Option<&'a Agent>,
    blocked: Option<&'a str>,
    text: &'a str,
    ghost: Option<&'a str>,
    here: &'a str,
    waits: bool,
    asking: bool,
    zoomed: bool,
    docked: bool,
    shared_box: bool,
    rect: Rect,
    outer: Rect,
    crown: f32,
}

impl Shell {
    pub(super) fn group_rail(&mut self, ui: &mut Ui, p: &mut Panel, (g, at): (usize, usize), area: Rect, tasks: usize, focused: bool) -> Rect {
        let tabs = GROUPS[g].tabs;
        self.group_at[g] = at;
        let rolled = ui.count_n("rail:tasks", tasks);
        let waiting = lock(&self.vault).waiting.len();
        let proposed = ui.count_n("rail:vault", waiting);
        let learned = lock(&self.lessons).waiting();
        let lessons = ui.count_n("rail:lessons", learned);
        let row = |(&(id, icon, name), key): (&(&'static str, &'static str, &'static str), &str)| {
            let (tag, said) = match id {
                "tasks" if tasks > 0 => (rolled.to_string(), format!("{name}, {tasks} running")),
                "vault" if waiting > 0 => (proposed.to_string(), format!("{name}, {waiting} proposed")),
                "lessons" if learned > 0 => (lessons.to_string(), format!("{name}, {learned} proposed")),
                _ => (String::new(), name.to_string()),
            };
            RailRow { icon, name: name.into(), tag, key: format!("group-tab:{id}"), tip: [said.as_str(), self.config.key(key)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ") }
        };
        let rows: Vec<RailRow> = tabs.iter().zip(TAB_KEYS.into_iter().chain(std::iter::repeat(""))).map(row).collect();
        let widest = tabs.iter().map(|t| ui.measure(t.2, ui.px(13.0), Font::Text)).fold(0.0, f32::max) + ui.px(S24 + S32);
        let side = Rect { w: widest.max(ui.px(RAIL_W)).min(area.w * 0.4).round(), ..area };
        let pill = p.rail.toward(at as f32, ui.motion_dt());
        let sought = g == library_card::LIBRARY && !self.library_query(ui).is_empty();
        let step = rail_fit(ui, side.h, rows.len());
        let mut to = rail(ui, &rows, if sought && !self.library.here { usize::MAX } else { at }, pill, (side.y, step), side).filter(|_| p.menu.is_none());
        if let Some(i) = to.filter(|_| sought) {
            self.library.here = true;
            if i >= library_card::SEARCHED {
                ui.set_input(self.library.input, "");
            }
        }
        for (i, key) in TAB_KEYS.iter().take(tabs.len()).enumerate() {
            if focused && shortcut(ui, self.config.key(key)) {
                to = Some(i);
            }
        }
        self.turn_to = to.filter(|&i| i != at).map(|i| tabs[i].0).or(self.turn_to);
        let x = side.x + side.w + ui.px(S32);
        Rect { x, w: area.x + area.w - x, ..area }
    }

    pub(super) fn pinned_strip(&mut self, ui: &mut Ui, p: &mut Panel, a: &Agent, view: Rect, action: &mut Option<Action>) -> f32 {
        let (row, small, pins) = (ui.px(ROW), ui.px(12.0), ui.kept.clone());
        let shown = pins.len().min(PINS_SHOWN);
        if view.h < row * (shown as f32 + 4.0) {
            return 0.0;
        }
        for (k, said) in pins.iter().rev().take(shown).enumerate() {
            let r = Rect { y: view.y + row * k as f32, h: row, ..view };
            let over = ui.hovered(r);
            ui.fill(r, ui.px(ROUND), if over { HOVER } else { super::super::FLOAT });
            let mark = Rect { x: r.x + ui.px(S8), ..r };
            ui.text_in(PIN, mark, small, DIM, Font::Icon, Some(view));
            let off = Rect { x: r.x + r.w - row, w: row, ..r };
            if ui.hovered(off) {
                ui.fill(off, ui.px(ROUND), super::super::KEY);
            }
            let w = ui.measure(CLOSE, small, Font::Icon);
            ui.text_in(CLOSE, Rect { x: (off.x + (off.w - w) * 0.5).round(), ..off }, small, DIM, Font::Icon, Some(view));
            let label = Rect { x: mark.x + ui.px(S24), w: (off.x - mark.x - ui.px(S32)).max(0.0), ..r };
            let line = said.split_whitespace().collect::<Vec<_>>().join(" ");
            let fitted = ui.fit(&line, ui.px(13.0), Font::Text, label.w);
            ui.text_in(&fitted, label, ui.px(13.0), TEXT, Font::Text, Some(view));
            ui.hint(off, "Unpin");
            ui.hint(Rect { w: off.x - r.x, ..r }, "Go to this message");
            ui.describe(format!("pinned-message:{k}"), Role::Button, format!("Pinned: {fitted}"), Rect { w: off.x - r.x, ..r });
            ui.describe(format!("unpin-message:{k}"), Role::Button, "Unpin", off);
            if ui.clicked(off) {
                ui.keep = Some(said.clone());
            } else if ui.clicked(r) {
                match a.messages.iter().position(|m| m.text.starts_with(said.as_str())) {
                    Some(i) => p.jump = Some(i),
                    None if !a.past.is_empty() => {
                        *action = Some(Action::Older(a.id.clone(), OLDER_PART));
                        (self.notice_ok, self.notice) = (true, Some("Reading older messages: click the pin again in a moment".into()));
                    }
                    None => (self.notice_ok, self.notice) = (false, Some("This message is no longer in the chat".into())),
                }
            }
        }
        row * shown as f32 + ui.px(S8)
    }

    pub(super) fn step(&mut self, ui: &mut Ui, input: usize, p: &Permission, id: &str, s: Step, typed: &str) -> Option<Action> {
        let other = self.other_input;
        let a = &mut self.asked;
        match s {
            Step::Approve(mode) => Some(Action::Respond(id.into(), ask::approve(p, mode))),
            Step::Keep => {
                ui.set_input(input, "");
                let feedback = if typed.trim().is_empty() { "Keep planning." } else { typed.trim() };
                Some(Action::Respond(id.into(), ask::deny(feedback)))
            }
            Step::Back | Step::Next => {
                a.page = if s == Step::Back { a.page.saturating_sub(1) } else { a.page + 1 };
                a.typing = false;
                ui.set_input(other, a.other.get(a.page).map_or("", String::as_str));
                None
            }
            Step::Submit if p.tool == "Elicitation" => match elicit(p, a) {
                Ok(r) => Some(Action::Respond(id.into(), r)),
                Err(e) => {
                    (self.notice_ok, self.notice) = (false, Some(e));
                    None
                }
            },
            Step::Submit => ask::answers(p, a).map(|r| Action::Respond(id.into(), r)),
            Step::Decline => Some(Action::Respond(id.into(), ask::declined())),
        }
    }

    pub fn next_queued(&mut self, store: &Store) -> Option<Action> {
        let due = self.queued.keys().find(|id| !self.config.paused(id) && !self.reading.contains(id.as_str()) && store.get(id).is_none_or(|a| !a.busy())).cloned();
        let (id, text) = self.queued.remove_entry(&due?)?;
        let (first, rest) = crate::agents::relay::dequeue(&text);
        store.get(&id)?;
        if !rest.is_empty() {
            self.queued.insert(id.clone(), rest.into());
        }
        Some(Action::Send(id, first.into()))
    }

    pub fn hold(&mut self, id: &str, text: &str, first: bool) {
        let queue = self.queued.entry(id.into()).or_default();
        if first && !queue.is_empty() {
            *queue = format!("{text}\u{C}{queue}");
        } else {
            crate::agents::relay::enqueue(queue, text);
        }
    }

    pub fn queue_once(&mut self, id: &str, text: &str) {
        crate::agents::relay::enqueue_once(self.queued.entry(id.into()).or_default(), text);
    }

    pub fn queue_holds(&self, id: &str, text: &str) -> bool {
        self.queued.get(id).is_some_and(|q| crate::agents::relay::holds(q, text))
    }

    pub fn relink_undo(&mut self, from: &str, to: &str) {
        if let Some((_, Undo::Schedule(_, s))) = self.undo.as_mut().filter(|u| matches!(&u.1, Undo::Schedule(_, s) if s.bound() == Some(from))) {
            s.chat = Some(to.into());
        }
    }

    pub fn has_queued(&self, id: &str) -> bool {
        self.queued.contains_key(id)
    }

    pub(super) fn show_file(&mut self, ui: &mut Ui, p: &mut Panel, folder: &Path, key: Option<String>) {
        if let Some(f) = p.file.take() {
            if f.edited { p.kept.push(f) } else { self.spare.push(f.input) }
        }
        let Some(key) = key else { return };
        if let Some(i) = p.kept.iter().position(|f| f.key == key) {
            p.file = Some(p.kept.remove(i));
            return;
        }
        let rel = Path::new(&key);
        let path = match &self.repos.demo {
            _ if rel.components().any(|c| c == std::path::Component::ParentDir) => None,
            Some(_) => crate::agents::demo::fixture(folder, rel),
            None => Some(crate::remote::locate(folder, &key).unwrap_or_else(|| folder.join(rel))),
        };
        let Some(path) = path else {
            (self.notice_ok, self.notice) = (false, Some("Nova opens only the files this tab lists".into()));
            return;
        };
        let input = self.spare.pop().unwrap_or_else(|| ui.new_input());
        p.file = Some(FileView::open(ui, input, key, path));
    }

    pub(super) fn file_tab(&mut self, ui: &mut Ui, p: &mut Panel, a: &Agent, t: &Touched, view: Rect, focused: bool) {
        if p.file.as_ref().is_some_and(|f| !t.files.contains_key(f.key.as_str())) {
            return self.show_file(ui, p, &a.folder, None);
        }
        let tree_w = if view.w < ui.px(480.0) { 0.0 } else { (view.w * 0.28).clamp(ui.px(150.0), ui.px(240.0)) };
        if tree_w > 0.0 {
            let files: Vec<(&str, &[Hunk])> = t.files.keys().map(|k| (*k, &[][..])).collect();
            let open = p.file.as_ref().map(|f| f.key.clone());
            if let Some(pick) = inspect::file_tree(ui, &a.id, &files, &|f| t.whose(a, f), &a.folder, open.as_deref(), &mut p.tree_scroll, Rect { w: tree_w, ..view }) {
                return self.show_file(ui, p, &a.folder, pick);
            }
        }
        let Some(f) = p.file.as_mut() else { return };
        let gap = if tree_w > 0.0 { ui.px(S8 + S32) } else { 0.0 };
        let mut area = Rect { x: view.x + tree_w + gap, w: view.w - tree_w - gap, ..view };
        if cfg!(windows) && matches!(crate::artifacts::kind(&f.key), Some("html" | "htm")) {
            if super::super::artifacts::choice(ui, Rect { h: ui.px(ROW_LIST), ..area }, false, "file-view") == Some(true) {
                ui.preview = Some((PathBuf::from(&f.key), 0));
            }
            area = Rect { y: area.y + ui.px(ROW_LIST + S8), h: (area.h - ui.px(ROW_LIST + S8)).max(0.0), ..area };
        }
        let title = Path::new(&f.key).strip_prefix(&a.folder).map_or(f.key.clone(), |r| r.display().to_string());
        match f.draw(ui, area, &title, focused, self.config.key("save"), self.config.vim, self.repos.demo.is_some()) {
            Some(editor::Event::Close) => {
                self.show_file(ui, p, &a.folder, None);
                if let Some(back) = p.back.take() {
                    p.show(0);
                    p.scroll = back;
                }
            }
            Some(editor::Event::Notice(ok, said)) => (self.notice_ok, self.notice) = (ok, Some(said)),
            None => {}
        }
    }

    pub(super) fn run_events(&mut self, ui: &mut Ui, p: &mut Panel, a: &Agent) {
        let (ask, wish) = (ui.run.take(), ui.wish.take());
        if ask.is_none() && wish.is_none() {
            return;
        }
        let demo = self.repos.demo.is_some();
        let folder = if demo { crate::agents::demo::folder(&a.folder).unwrap_or_default() } else { a.folder.clone() };
        let there = folder.is_dir() || (!demo && crate::remote::split(&folder).is_some());
        let place = if there { Ok(folder.as_path()) } else if demo { Err("The demo starts no shell".to_string()) } else { Err(format!("{} was not found, so nothing ran", privacy::place(&a.folder))) };
        let shell = &self.config.terminal_shell;
        if let Some(ask) = ask {
            ui.open_run(&a.id, &ask, place.clone(), shell);
        }
        match wish {
            Some(run_box::Wish::Again(id)) => ui.run_again(id, place, shell),
            Some(run_box::Wish::Open(id)) => {
                if let Some(t) = ui.take_run(id) {
                    if let Some(Ok(old)) = self.terms.insert(a.id.clone(), Ok(t)).filter(|o| o.as_ref().is_ok_and(crate::term::Term::alive)) {
                        self.shelved.entry(a.id.clone()).or_default().push(old);
                    }
                    p.show(TERMINAL_TAB);
                }
            }
            None => {}
        }
    }

    pub(super) fn terminal(&mut self, ui: &mut Ui, a: &Agent, view: Rect, focused: bool, scroll: &mut Scroll) {
        let (size, pad) = (ui.px(12.5), ui.px(S8));
        let (cw, lh) = (ui.measure("M", size, Font::Mono).max(1.0), (size * LINE).round());
        let mut view = ui.well(view);
        if self.repos.demo.is_some() && !self.terms.contains_key(&a.id) {
            ui.text_in("The demo starts no shell", Rect { x: view.x + pad, h: lh, ..view }, size, DIM, Font::Text, Some(view));
            return;
        }
        if self.repos.demo.is_none() && !a.folder.is_dir() && crate::remote::split(&a.folder).is_none() {
            let name = privacy::dir(&a.folder);
            let cwd = std::env::current_dir().map_or(String::new(), |d| privacy::place(&d));
            ui.text_in(&format!("{name} was not found, so this shell started in {cwd}"), Rect { x: view.x + pad, h: lh, ..view }, size, super::super::AMBER, Font::Text, Some(view));
            view = Rect { y: view.y + lh, h: (view.h - lh).max(0.0), ..view };
        }
        let (cols, rows) = (((view.w - pad * 2.0) / cw).floor().max(10.0) as usize, (view.h / lh).floor().max(2.0) as usize);
        let restart = focused && self.terms.get(&a.id).is_some_and(|t| t.as_ref().is_ok_and(|t| !t.alive()) || t.is_err()) && ui.key(NamedKey::Enter);
        let mut before = self.shelved.remove(&a.id).unwrap_or_default();
        if restart {
            self.terms.remove(&a.id);
            if let Some(t) = before.pop() {
                self.terms.insert(a.id.clone(), Ok(t));
            }
        }
        let under = !before.is_empty();
        if under {
            self.shelved.insert(a.id.clone(), before);
        }
        let entry = self.terms.entry(a.id.clone()).or_insert_with(|| if cfg!(test) { Err("no terminal in tests".into()) } else { crate::term::Term::spawn(&a.folder, cols, rows, &self.config.terminal_shell).map_err(|e| e.to_string()) });
        let t = match entry {
            Ok(t) => t,
            Err(e) => {
                let said = format!("Could not start a terminal: {e}. Press Enter to try again.");
                ui.text_in(&said, Rect { x: view.x + pad, h: lh, ..view }, size, RED, Font::Text, Some(view));
                return;
            }
        };
        let fits = t.screen.lock().is_ok_and(|s| (s.cols, s.rows) == (cols, rows));
        if !fits {
            t.resize(cols, rows);
        }
        let alive = t.alive();
        ui.live |= alive;
        let screen = t.screen.clone();
        let top = {
            let lines = screen.lock().unwrap().lines.len();
            ui.scroll(scroll, view, lines as f32 * lh + pad)
        };
        let key = format!("term:{}", a.id);
        ui.grid_select(&key, view, Vec2::new(view.x + pad, top), Vec2::new(cw, lh));
        if focused {
            term_view::copied(ui, &key, &screen);
            if alive && term_view::typed(ui, t) {
                *scroll = Scroll::default();
            }
        }
        let s = screen.lock().unwrap();
        term_view::paint(ui, &key, &s, view, view, top, &term_view::Look { size, cell: Vec2::new(cw, lh), pad, rows, lit: alive && focused });
        ui.describe("terminal", Role::Terminal, term_view::tail(&s, rows), view);
        drop(s);
        if !alive {
            let note = if under { "The command ended. Press Enter to go back to the shell." } else { "The shell exited. Press Enter to start a new one." };
            ui.text_in(note, Rect { x: view.x + pad, y: view.y + view.h - lh - pad, h: lh, ..view }, size, DIM, Font::Text, Some(view));
        }
    }

    pub(super) fn cost(&mut self, store: &Store, a: &Agent) -> Option<f64> {
        let provider = crate::agents::acp::provider(&a.model).map(|p| p.0.id);
        if !self.config.cost_estimate || a.parent.is_some() || provider.is_some_and(|p| p != "codex") || crate::remote::split(&a.folder).is_some() {
            return None;
        }
        let tokens = store.agents.iter().filter(|x| x.id == a.id || x.parent.as_ref() == Some(&a.id)).map(|x| x.tokens).sum();
        self.costs.of(&a.id, provider.is_some(), (tokens, a.busy()), &self.roots)
    }

    pub(super) fn panel(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, focused: bool) -> Option<Action> {
        let (size, small, pad) = (ui.px(13.0), ui.px(13.0), ui.px(S24) - ui.px(CARD_GLASS).round());
        let line = (size * LINE).round();
        let agent = p.aim.as_deref().and_then(|id| v.store.get(id));
        let send = std::mem::take(&mut p.send);
        let mut sending = focused && send.w > 0.0 && ui.clicked(send);
        let base_y = (ui.size.y * 0.58).round();
        let plain = Vec2::new(ui.px(640.0).min(ui.size.x - ui.px(48.0)), ui.px(240.0).min(base_y - ui.px(150.0)).max(0.0));
        let least = plain.min(Vec2::new(ui.px(360.0), ui.px(80.0)));
        let g = ui.px(CARD_GLASS).round();
        let (top, floor) = (ui.px(super::super::CAPTION + 12.0) + g, ui.size.y - ui.px(88.0) - g);
        let most = Vec2::new(ui.size.x - ui.px(48.0), if p.card() { floor - top - ui.px(52.0) } else { ui.size.y - ui.px(270.0) }).max(plain);
        let motion = ui.motion_dt();
        let shown = agent.is_some_and(|a| self.previews.shows(&a.id)) && p.expanded;
        p.aside_t = if p.open_t == 0.0 { shown as u8 as f32 } else { (p.aside_t + (if shown { motion } else { -motion }) / SLOW).clamp(0.0, 1.0) };
        let side_room = Vec2::from(SIDE_ROOM.map(|r| ui.px(r)));
        let room = side_room * bezier(EASE, p.aside_t);
        let fit_in = move |grow: Vec2, room: Vec2| {
            let s = (plain + grow + room).max(least).min(most);
            Vec2::new((s.x * 0.5).round() * 2.0, s.y.round())
        };
        let fit = move |grow: Vec2| fit_in(grow, room);
        let (head, tabs, ask) = (ui.px(ROW_HEAD), ui.px(ROW_LIST + S8), ui.px(48.0));
        let tab_row = if p.aim.is_some() && self.console() { tabs } else { 0.0 };
        let r = p.rect;
        let zoom = self.zoom.as_ref().filter(|z| p.aim.as_deref() == Some(z.id.as_str())).map_or(0.0, |_| bezier(EASE, self.zoom_t));
        let free = (agent.is_some() || p.card()) && !p.closing && p.grab.is_none() && zoom == 0.0 && p.dock_t == 0.0;
        let near = ui.input.cursor.filter(|c| free && r.contains(*c)).map_or(Vec2::ZERO, |c| edge_at(ui, r, c));
        match (p.resize, ui.input.cursor) {
            (Some((dir, from, grow, _)), Some(c)) if ui.input.down => {
                let mut to = grow + dir * (c - from);
                if dir.y != 0.0 && to.y == 0.0 {
                    to.y = 0.1;
                }
                p.expanded |= dir.y != 0.0 && to.y > grow.y + ui.px(4.0);
                p.grow = if p.expanded { to } else { Vec2::new(to.x, p.grow.y) };
            }
            (Some(_), _) if !ui.input.down => {
                p.resize = None;
                if let Some(id) = &p.aim {
                    self.sessions.keep_chat_size(id, p.grow);
                }
            }
            (None, Some(c)) if ui.input.pressed && near != Vec2::ZERO => {
                let held = fit(p.grow);
                let list = if !p.expanded { -tab_row } else if p.grow.y == 0.0 || p.card() { p.list_h.max(least.y) } else { held.y };
                let from = Vec2::new(held.x - plain.x - room.x, if near.y == 0.0 { p.grow.y } else { list - plain.y - room.y });
                p.resize = Some((near, c, from, p.offset - Vec2::new(near.x * 0.5, near.y.max(0.0)) * Vec2::new(r.w - g * 2.0, r.h - g * 2.0)));
            }
            _ => {}
        }
        let pull = p.resize.map_or(near, |r| r.0);
        if pull != Vec2::ZERO {
            self.resize = pull;
        }
        let fitted = fit(p.grow);
        let (w, list) = (fitted.x, fitted.y);
        let greets = self.main.filter(|_| agent.is_none() && !p.card() && !p.slotted && ui.flat > 0.0);
        let w = greets.filter(|_| ui.flat >= 1.0).map_or(w, |m| w.min(m.w - ui.px(48.0)));
        let unable = agent.filter(|a| a.parent.is_some()).and_then(|a| crate::agents::relay::able(v.store, a).err());
        let blocked = unable.as_deref().or(agent.and_then(|a| a.cloud.as_ref().map(|c| if crate::agents::cloud::ours(c) { "A cloud session: teleport it from ⋯ to chat here" } else { "A cloud session: it answers here, and takes no more messages" })));
        let sub = agent.filter(|a| a.parent.is_some() && blocked.is_none());
        let waits = agent.is_some_and(|a| a.parent.is_none() && !(v.live)(&a.id) && a.source == Source::External && a.busy());
        let resumes = blocked.is_none() && sub.is_none() && !waits && agent.is_some_and(|a| !(v.live)(&a.id));
        let lines = if blocked.is_some() { 1 } else { ui.inputs[p.input].lines().min(PROMPT_LINES) };
        let found = match p.spot() {
            Some(id) if !p.card() => self.berths.get(id).copied(),
            None if p.side() => self.side_cell(p.kind()).or(self.column.filter(|_| self.stack.is_empty())).map(|cell| Berth { cell, slot: None, rest: cell.w }),
            _ => None,
        };
        if found.is_some() || !p.closing {
            p.berth = found;
        }
        let berth = p.berth;
        p.dock_t = (p.dock_t + (if berth.is_some() && self.console() { motion } else { -motion }) / SLOW).clamp(0.0, 1.0);
        let dock = if berth.is_some() { bezier(EASE, p.dock_t) } else { 0.0 };
        p.expanded |= dock > 0.0;
        let field = self.field.filter(|_| berth.is_some_and(|b| b.slot.is_some()));
        let dip = if field.is_some() { ui.px(4.0) * dock } else { 0.0 };
        let heir = berth.filter(|_| p.closing && self.console()).and_then(|b| {
            let takes = |q: &&Panel| !q.closing && if p.side() { q.side() && q.open_t < 1.0 && self.side_cell(q.kind()).is_some_and(|c| (c.x, c.y) == (b.cell.x, b.cell.y)) } else { q.spot().and_then(|id| self.berths.get(id)).is_some_and(|c| c.cell.x == b.cell.x && c.cell.y == b.cell.y) };
            self.panels.iter().find(takes).map(|q| q.open_t)
        });
        match heir {
            Some(n) => p.open_t = p.open_t.min(1.0 - n * n * n),
            None => ease(&mut p.open_t, if p.closing { 0.0 } else { 1.0 }, if p.closing { 33.0 } else { 14.0 }, motion),
        }
        p.expand_t = (p.expand_t + (if p.expanded { motion } else { -motion }) / SLOW).clamp(0.0, 1.0);
        let merged = agent.is_some() && self.config.tools_in_messages;
        if merged && p.tab == 1 {
            p.tab = 0;
        }
        let place = |tab: usize| tab - (merged && tab > 1) as usize - (tab > PREVIEW_TAB) as usize;
        let goal = match (&self.zoom, berth) {
            (Some(z), _) if zoom > 0.0 && !z.leaving => ui.size.x - ui.px(24.0) - g * 2.0,
            (_, Some(b)) if self.console() => b.rest - g * 2.0,
            _ if agent.is_some() => fit_in(p.grow, if shown { side_room } else { Vec2::ZERO }).x,
            _ => w,
        };
        let (side_gap, side_least, share) = (ui.px(SIDE_GAP), ui.px(SIDE_LEAST), self.config.preview_share);
        let solo = goal - pad * 2.0 < side_least * 2.0 + side_gap;
        let split = if solo { 0.0 } else { bezier(EASE, p.aside_t) };
        let page_w = |w: f32| {
            let both = w - pad * 2.0 - side_gap;
            (both * share).min(both - side_least).max(side_least).round()
        };
        let chat_w = |w: f32, split: f32| w - pad * 2.0 - ((page_w(w) + side_gap) * split).round();
        if let Some(a) = agent.filter(|a| self.previews.pages.get(&a.id).is_some_and(|g| g.offered)) {
            let page = self.previews.page(&a.id);
            page.offered = false;
            if !page.open {
                page.chrome.on = Some(chrome_view::Show::Page);
            }
            page.open |= !solo && p.expanded;
        }
        if let Some(a) = agent.filter(|a| v.store.browsing(a)) {
            chrome_view::offer(self.previews.page(&a.id), !solo && p.expanded);
        }
        if let Some(page) = agent.and_then(|a| self.previews.pages.get_mut(&a.id)) {
            super::super::simulator_view::offer(page, !solo && p.expanded);
        }
        let solo = solo && shown;
        p.tab_pos = p.tab_glide.toward(place(p.tab) as f32, motion);
        let task = agent.and_then(|a| v.store.orchestrated(&a.id)).filter(|_| self.config.shared_memory).cloned();
        let on_task = task.is_some() && p.tab == inspect::CONTEXT_TAB;
        if agent.is_some() && p.tab == 0 && p.scroll.content > 0.0 {
            p.fit_h = p.scroll.content + ui.px(24.0);
        }
        let want = if p.sized() {
            list
        } else if p.card() {
            if p.scroll.content > 0.0 { (p.scroll.content + ui.px(S24)).min(list) } else if p.list_h > 1.0 { p.list_h } else { list }
        } else if agent.is_some() && p.grow.y == 0.0 && p.fit_h > 0.0 && !shown && !on_task {
            p.fit_h.max(least.y).min(list)
        } else {
            list
        };
        if p.open_t < 0.99 || p.resize.is_some() {
            p.list_h = want;
        } else {
            ease(&mut p.list_h, want, 14.0, motion);
        }
        let history = ((tab_row + p.list_h) * bezier(EASE, p.expand_t)).round();
        let folded = agent.is_some() && ui.size.y < ui.px(520.0) && p.comment_on.is_none() && p.editing.is_none();
        let stats = if agent.is_some() && !folded { ui.px(24.0) } else { 0.0 };
        let track = agent.filter(|a| p.tab == 0 && !solo && !folded && !p.card() && !super::super::timeline::items(a, self.goals.get(&a.id)).is_empty()).map_or(0.0, |a| (super::super::timeline::height(ui) * ui.collapse(&format!("timeline-row:{}", a.id), true)).round());
        let doing = agent.and_then(|a| if self.handoff.as_deref() == Some(a.id.as_str()) { Some("Writing the handoff summary…".to_string()) } else { current_step(a, &self.config.step_text) });
        let now = if doing.is_some() { (ui.px(24.0) * (1.0 - bezier(EASE, p.expand_t))).round() } else { 0.0 };
        let card = agent.and_then(|a| a.pending_permission.as_ref()).filter(|q| ask::is_card(q));
        let stamp = card.map(|q| if q.tool_use.is_empty() { q.request_id.clone() } else { q.tool_use.clone() });
        if let Some(request) = stamp.filter(|s| *s != self.asked.request) {
            self.asked = Asked { request, ..Asked::default() };
            ui.set_input(self.other_input, "");
        }
        let failed = |a: &Agent| a.status == crate::agents::Status::Error && a.pending_permission.is_none() && blocked.is_none();
        let fixes = agent.filter(|a| failed(a)).map_or(Vec::new(), |a| self.fixes(ui, v.store, a, v.now));
        let across = chat_w(if r.w > 0.0 { r.w - g * 2.0 } else { w }, split);
        let ask = match card {
            _ if !fixes.is_empty() => handoff_ui::fix_spots(ui, &fixes, across).2,
            Some(q) => ask::height(ui, q, &self.asked, if shown && !solo { chat_w(goal, 1.0) } else { w - pad * 2.0 }, list) + ui.px(8.0),
            None => agent.and_then(|a| a.pending_permission.as_ref()).map_or(ask, |p| inspect::ask_height(ui, p) + ui.px(S8)),
        };
        let body = if p.card() { history } else { agent.map_or(0.0, |a| history + if a.pending_permission.is_some() || failed(a) { ask } else { 0.0 }) };
        let here = p.aim.clone().unwrap_or_default();
        let strip = if p.card() || (draft::chips(&ui.inputs[p.input].text(), &p.pastes).is_empty() && p.outside.is_none() && !self.stashes.contains_key(&here) && !self.queued.contains_key(&here)) { 0.0 } else { ui.px(ROW) };
        let quoted = if p.card() || (p.quotes.is_empty() && p.marks.is_empty()) { 0.0 } else { ui.px(ROW + S4) };
        let thumbs = if p.images.is_empty() { 0.0 } else { ui.px(72.0) } + quoted + strip;
        let pursued = agent.filter(|a| a.parent.is_none() && !p.card()).map_or(0.0, |a| (super::super::goal_row::height(ui) * ui.collapse(&format!("goal-row:{}", a.id), self.goals.contains_key(&a.id))).round());
        let above = head + now + pursued + track + stats + body + thumbs;
        let height = above + if p.card() { ui.px(16.0) } else { lines as f32 * line + pad * 2.0 - dip * 2.0 };
        let home = Vec2::new(((ui.size.x - w) * 0.5).round(), (base_y - above).min(floor - height).max(if p.card() { top } else { f32::MIN }));
        let home = greets.map_or(home, |m| Vec2::new((home.x + (m.x + (m.w - w) * 0.5 - home.x) * ui.flat).round(), home.y));
        let mut at = home;
        if agent.is_some() || p.card() || p.slotted {
            if let Some((dir, _, _, base)) = p.resize {
                p.offset = base + Vec2::new(dir.x * 0.5, dir.y.max(0.0)) * Vec2::new(w, height);
            }
            let grip = Rect { y: r.y, h: p.handle.y + p.handle.h - r.y, ..p.handle };
            match (p.grab, ui.input.cursor) {
                (Some(grab), Some(c)) if ui.input.down => p.offset = c - grab,
                (None, Some(c)) if ui.input.pressed && p.resize.is_none() && grip.contains(c) && !p.ring.contains(c) && zoom == 0.0 && dock == 0.0 => p.grab = Some(c - p.offset),
                (None, Some(c)) if ui.input.pressed && grip.contains(c) && !p.ring.contains(c) && zoom == 0.0 && dock == 1.0 && !p.closing && self.veil < 0.5 && self.berths.len() > 1 => self.lift = p.spot().map(|id| (id.into(), c)),
                (Some(_), _) if !ui.input.down => p.grab = None,
                _ => {}
            }
            let edge = ui.px(12.0) + g;
            at = (home + p.offset).min(Vec2::new(ui.size.x - w - edge, floor - height)).max(Vec2::new(edge, top)).round();
            p.offset = at - home;
        }
        let full = Rect::new(ui.px(12.0) + g, top, ui.size.x - ui.px(24.0) - g * 2.0, floor - top);
        let lower = if agent.is_some() || p.slotted { height - above + thumbs } else { 0.0 };
        p.seat = berth.map(|b| match p.seat {
            Some(s) if self.shift > 0.0 => s.toward(&b.cell, 1.0 - (-18.0 * motion).exp()),
            _ => b.cell,
        });
        let (full, zoom, docked) = match p.seat.filter(|_| dock > 0.0) {
            Some(c) => (Rect::new(c.x + g, c.y + g, c.w - g * 2.0, c.h - g * 2.0 + lower).toward(&full, zoom), dock.max(zoom), dock * (1.0 - zoom)),
            None => (full, zoom, 0.0),
        };
        let extra = (if docked > 0.0 { (full.h - height).max(-history) } else { (full.h - height).min(0.0).max(-history) + (full.h - height).max(0.0) * zoom }).round();
        let (history, above, height) = (history + extra, above + extra, height + extra);
        let w = (w + (full.w - w) * zoom).round();
        let (col, col_goal) = (chat_w(w, split), chat_w(goal, (shown && !solo) as u8 as f32));
        p.text_w = if self.sash.is_some() || self.divide.is_some() {
            (col / ui.px(S24 * 2.0)).floor() * ui.px(S24 * 2.0)
        } else if (col_goal - col).abs() < 1.0 || p.text_w == 0.0 {
            col
        } else {
            p.text_w.min(col_goal)
        };
        let at = (at + (Vec2::new(full.x, full.y) - at) * zoom).round();
        let shared = berth.is_some_and(|b| self.panels.iter().any(|q| !(q.side() && q.open_t >= 1.0) && q.berth.is_some_and(|c| c.cell.x == b.cell.x && c.cell.y == b.cell.y)));
        p.seated |= shared && docked > 0.0;
        let seen = p.open_t * if docked > 0.0 && agent.is_some() { 1.0 - self.veil } else { 1.0 };
        let settle = (1.0 - p.open_t) * (1.0 - ui.flat);
        let rect = Rect::new(at.x, (at.y + ui.px(8.0) * settle).round(), w, height);
        let outer = Rect::new(rect.x - g, rect.y - g, rect.w + g * 2.0, rect.h - (lower * docked).round() + g * 2.0);
        p.rect = outer;
        let typed = height - above;
        let (said, big) = (if p.lead.is_some() { LEAD_GREETING } else { GREETINGS[p.greeting % GREETINGS.len()] }, ui.px(24.0));
        let fit = (rect.w - pad * 2.0) / ui.measure(said, big, Font::Title).max(1.0);
        let big = if p.slotted && fit < 1.0 { (big * fit * 0.98).max(ui.px(16.0)) } else { big };
        let wide = if greets.is_some() || p.slotted { ui.measure(said, big, Font::Title) } else { 0.0 };
        let own = (p.slotted && berth.is_some()).then(|| {
            let (greeting, box_w) = ((big * LINE + ui.px(S24)).round(), (rect.w - pad * 2.0).min(ui.px(inspect::READING)));
            let under = outer.y + head + g;
            let room = outer.y + outer.h - pad - under - thumbs - typed;
            let greeting = if room >= greeting && wide <= box_w { greeting } else { 0.0 };
            let y = under + ((room - greeting) * 0.5).max(0.0).round();
            (y, Rect::new((rect.x + (rect.w - box_w) * 0.5).round(), y + greeting, box_w, thumbs + typed))
        });
        let (input_y, lx, lw) = match own {
            Some((_, b)) => (rect.y + above + (b.y + thumbs - rect.y - above) * docked, rect.x + pad + (b.x - rect.x) * docked, col + (b.w - pad * 2.0 - col) * docked),
            None => match berth.filter(|_| docked > 0.0).map(|b| b.slot.map(|s| field.map_or(s, |f| f.0))) {
            Some(Some(s)) => (rect.y + above + (s.y + s.h - typed - rect.y - above) * docked, rect.x + pad + (s.x - rect.x) * docked, col + (s.w - pad * 2.0 - col) * docked),
            Some(None) => (rect.y + above + (ui.size.y + ui.px(80.0) - rect.y - above) * docked, rect.x + pad, col),
            None => (rect.y + above, rect.x + pad, col),
            },
        };
        let (input_y, lx, lw) = (input_y.round(), lx.round(), lw.round());
        let brow = rect.y + above - thumbs - stats;
        let crown = if docked > 0.0 { field.map_or(input_y - thumbs, |f| f.0.y) } else { brow };
        let (fade, hidden) = field.map_or((1.0, false), |f| (1.0 - (1.0 - f.2 * f.2) * docked, f.2 < 0.5 && docked > 0.5));
        p.low = Rect::default();
        if let Some(Berth { slot: Some(_), .. }) = berth.filter(|_| docked > 0.0) {
            p.low = Rect::new(lx - pad, crown, lw + pad * 2.0, input_y + typed - crown);
            self.low_h = p.low.h;
            if let Some((f, to, _)) = field {
                p.low = Rect::new(f.x.min(to.x), crown, f.w.max(to.w), if hidden { 0.0 } else { f.h });
                (self.low_h, self.field_h) = ((f.h - ui.px(40.0)).max(0.0), thumbs + typed);
            }
        }
        let in_use = (berth.is_some_and(|b| b.slot.is_some()) || (own.is_some() && self.pane.as_deref() == Some(FRESH))) && docked > 0.0;
        let inset = (w * 0.02 * settle).round();
        let glass = Rect { x: outer.x + inset, w: outer.w - inset * 2.0, ..outer };
        ui.panel(glass, ui.px(ROUND_CARD), if (shared || (p.seated && !p.closing)) && docked > 0.0 { seen / p.open_t.max(1e-3) } else { seen });
        ease(&mut p.beam, agent.is_some_and(|a| a.status == crate::agents::Status::Working) as u8 as f32, 6.0, motion);
        if p.beam > 0.01 && ui.flat < 1.0 {
            ui.beam(glass, ui.px(ROUND_CARD), p.beam * seen * (1.0 - ui.flat), agent.map_or(super::super::SKETCH, |a| crate::scene::live::model_color(&a.model).extend(1.0).to_array()), agent.is_some_and(|a| self.moded.get(&a.id).is_some_and(|m| m == crate::modes::ULTRACODE)));
        }
        ui.alpha = seen;
        if in_use && self.berths.len() > 1 {
            let (one, tone) = (ui.px(1.0), veil(super::super::IN_USE, super::super::IN_USE[3] * docked * seen));
            ui.outline(glass, ui.px(ROUND_CARD), tone);
            ui.outline(Rect::new(glass.x + one, glass.y + one, glass.w - one * 2.0, glass.h - one * 2.0), ui.px(ROUND_CARD) - one, tone);
        }
        if greets.is_some_and(|m| wide <= m.w) {
            let alpha = std::mem::replace(&mut ui.alpha, p.open_t * ui.flat);
            ui.text(said, Vec2::new((rect.x + (rect.w - wide) * 0.5).round(), rect.y - ui.px(72.0)), big, TEXT, Font::Title, None);
            ui.alpha = alpha;
        } else if let Some((y, b)) = own.filter(|(y, b)| docked > 0.0 && b.y > *y) {
            ui.text(said, Vec2::new((b.x + (b.w - wide) * 0.5).round(), y), big, TEXT, Font::Title, None);
        }
        if (in_use && field.is_none()) || (own.is_some() && docked > 0.0) {
            let [r, g, b] = super::super::RAISED;
            let low = if own.is_some() { Rect { x: lx - pad, w: lw + pad * 2.0, ..p.low } } else { p.low };
            let low = Rect { y: input_y - thumbs, h: thumbs + typed, ..low };
            ui.fill(low, ui.px(ROUND_CARD), [r, g, b, docked * seen]);
            ui.outline(low, ui.px(ROUND_CARD), veil(super::super::PILL_EDGE, docked * seen));
        }

        let (x, inner_w) = (rect.x + pad, rect.w - pad * 2.0);
        let mut action = None;
        if let Some(a) = agent {
            let threads = self.config.threads_of(&a.id).to_vec();
            let touched = v.store.touched(a, &threads);
            let row = Rect::new(x, rect.y, inner_w, head);
            let pin = self.header_buttons(ui, p, row, focused, "chat", "history");
            let status = inspect::status_icon(a.status);
            let known = self.transcripts.get(&a.id).copied();
            if known.is_none_or(|(found, _)| !found) {
                let (roots, id) = (self.roots.clone(), a.id.clone());
                // looking through every project folder takes milliseconds, so it runs on a thread and is picked up on a later frame
                let found = self.transcript_paths.get(&a.id, Duration::from_secs_f32(RECHECK_SECS), move || roots.iter().find_map(|r| crate::agents::export::find_in(r, &id))).flatten().is_some();
                self.transcripts.insert(a.id.clone(), (found, ui.time));
            }
            let more = Rect { x: pin.x - ui.px(32.0), ..pin };
            if let Some(m) = self.handoff_menu.as_mut().filter(|m| m.0 == a.id) {
                m.1 = more;
            }
            let open = self.card_menu.as_ref().is_some_and(|m| m.0 == a.id && !m.2.closing);
            if ui.button(more) {
                match &mut self.card_menu {
                    Some(m) if m.0 == a.id => m.2.closing = !m.2.closing,
                    _ => self.card_menu = Some((a.id.clone(), more, Menu { right: true, tips: true, rows: 14, ..Menu::default() })),
                }
            }
            let w = ui.measure(MORE, small, Font::Icon);
            ui.text_in(MORE, Rect { x: (more.x + (more.w - w) * 0.5).round(), ..more }, small, if open { TEXT } else { DIM }, Font::Icon, None);
            let tip = if self.transcripts.get(&a.id).is_some_and(|t| t.0) { "Files, diff, terminal, git and export" } else { "Files, diff, terminal and git" };
            if !open {
                ui.hint(more, tip);
            }
            ui.describe("card-more", Role::Button, tip, more);
            let mut right = more.x - ui.px(S12);
            if cfg!(windows) || a.web.is_some() || self.previews.phones.ready() {
                let globe = Rect { x: more.x - ui.px(32.0), ..more };
                if ui.button(globe) {
                    p.flip_preview(&mut self.previews);
                }
                ui.press_icon(&format!("preview:{}", a.id), globe, GLOBE, small, if shown { TEXT } else { DIM });
                let tip = format!("{} the preview ({})", if shown { "Close" } else { "Open" }, self.config.key("preview"));
                ui.hint(globe, &tip);
                let node = ui.access.len();
                ui.describe("card-preview", Role::Button, tip, globe);
                ui.access[node].value = shown.then(|| "open".into());
                right = globe.x - ui.px(S12);
            }
            let repo = self.repos.get(&a.folder);
            if stoppable(v, a) {
                let (stop, clicked) = inspect::icon_button(ui, right, row, STOP_ICON, None);
                ui.hint(stop, &format!("Stop ({})", self.config.key("stop")));
                ui.describe("stop", Role::Button, format!("Stop this agent, {}", self.config.key("stop")), stop);
                if clicked {
                    action = Some(Action::Stop(a.id.clone()));
                }
                right = stop.x - ui.px(12.0);
            }
            let (working, orb) = (a.status == crate::agents::Status::Working, ui.px(18.0));
            let status_x = right - if working { orb } else { ui.measure(status, small, Font::Icon) };
            let big = ui.px(14.0);
            let mut left = x;
            let mode = self.moded.get(&a.id).and_then(|m| crate::config::WORK_MODES.iter().find(|w| w.1 == m)).map(|m| (mode_icon(m.1), super::super::LIT, format!("{} mode is on for this chat", m.0)));
            let role = role_menu::worn(self.role_of(&a.id)).map(|(icon, name)| (icon, super::super::LIT, format!("This chat's specialization is {name}")));
            for (key, worn) in [("mode", mode), ("role", role)] {
                let room = (ui.px(S24) * bezier(EASE, ui.transition(&format!("head-{key}:{}", a.id), worn.is_some(), BASE))).round();
                if let Some((icon, tone, tip)) = worn {
                    let at = Rect { x: left, w: ui.px(S16), ..row };
                    ui.text_in(icon, at, big, tone, Font::Icon, Some(Rect { w: room, ..at }));
                    ui.hint(at, &tip);
                    ui.describe(format!("head-{key}"), Role::Label, tip, at);
                }
                left += room;
            }
            let title = Rect { x: left, w: (status_x - ui.px(S16) - left).max(0.0), ..row };
            let full = &*privacy::chat(&a.id, a.title.lines().next().unwrap_or_default());
            let shown = ui.fit(full, big, Font::Title, if folded { title.w * 0.45 } else { title.w });
            ui.text_in(&shown, title, big, TEXT, Font::Title, Some(title));
            if shown != full {
                ui.hint(title, full);
            }
            p.ring = Rect::default();
            if folded {
                let at = title.x + ui.measure(&shown, big, Font::Title) + ui.px(S16);
                let room = Rect { x: at, w: (title.x + title.w - at).max(0.0), ..row };
                let cost = self.cost(v.store, a);
                let (_, [ring, changes]) = inspect::stats(ui, a, &touched, room, v.now, repo.as_ref().and_then(|r| r.pr.as_ref()).filter(|p| p.open).and_then(|p| p.ci), [self.context_open(&a.id), self.files_open(&a.id)], v.store.left(&a.id), cost);
                p.ring = ring;
                action = self.context_ring(ui, a, ring).or(action);
                self.changed_files(ui, a, &touched, changes);
            }
            p.handle = Rect { w: status_x - x, ..row };
            if working {
                ui.orb(Rect::new(status_x, row.y + ((row.h - orb) * 0.5).round(), orb, orb), orb);
            } else {
                ui.text_in(status, Rect { x: status_x, ..row }, small, inspect::status_color(a.status), Font::Icon, None);
            }
            ui.hint(Rect::new(status_x - ui.px(S8), pin.y, right - status_x + ui.px(12.0), pin.h), &inspect::status_word(a.status));
            if focused && shortcut(ui, self.config.key("export")) {
                action = Some(Action::Export(a.id.clone(), a.title.clone()));
            }
            let names = inspect::tabs(a, task.is_some());
            p.tab = p.tab.min(names.len() - 1);
            let keyed = inspect::TABS.len() + task.is_some() as usize;
            for (i, hotkey) in TAB_KEYS.iter().take(keyed).enumerate() {
                if focused && shortcut(ui, self.config.key(hotkey)) {
                    match i {
                        PREVIEW_TAB => p.flip_preview(&mut self.previews),
                        _ => p.show(if merged && i == 1 { 0 } else { i }),
                    }
                }
            }
            let order: Vec<usize> = (0..names.len()).filter(|i| !(merged && *i == 1) && *i != PREVIEW_TAB).collect();
            if let Some(step) = focused.then(|| self.tab_step(ui)).flatten() {
                p.show(order[cycle(place(p.tab), step, order.len())]);
            }
            if let Some((path, line)) = p.goto.take() {
                let back = p.back.take().unwrap_or_else(|| if p.tab == 0 { std::mem::take(&mut p.scroll) } else { Scroll::default() });
                p.show(2);
                p.back = Some(back);
                if p.file.as_ref().is_none_or(|f| f.key != path) {
                    self.show_file(ui, p, &a.folder, Some(path));
                }
                p.file.iter_mut().for_each(|f| f.at = Some(line));
            }
            if let Some(f) = p.file.as_mut().filter(|_| (p.tab != 2 && !on_task) || !p.expanded) {
                f.focus = false;
            }

            if let Some(ask) = a.pending_permission.as_ref().filter(|_| focused) {
                if self.review.as_ref().is_none_or(|r| r.request != ask.request_id) {
                    self.review = review(ask);
                    if self.review.is_some() {
                        p.show(3);
                    }
                }
            }
            if std::mem::take(&mut p.turned) && solo {
                self.previews.page(&a.id).open = false;
            }
            let solo = solo && self.previews.shows(&a.id);
            let mut y = row.y + head;
            if split > 0.0 {
                let left = x + col + side_gap;
                let side = Rect::new(left, y, (x + inner_w - left).max(0.0), (outer.y + outer.h - ui.px(S8) - y).max(0.0));
                let sash = Rect::new(left - side_gap * 0.5 - ui.px(7.0), side.y, ui.px(14.0), side.h);
                if let Some(c) = ui.input.cursor.filter(|_| split >= 1.0 && p.resize.is_none() && p.grab.is_none()) {
                    if ui.clicked(sash) {
                        self.divide = Some((a.id.clone(), c.x, side.w));
                        ui.input.pressed = false;
                    }
                    let held = self.divide.as_ref().filter(|d| d.0 == a.id).map(|d| d.2 + d.1 - c.x);
                    if let Some(w) = held {
                        let both = inner_w - side_gap;
                        self.config.preview_share = w.min(both - side_least).max(side_least) / both;
                    }
                    if held.is_some() || (self.divide.is_none() && ui.hovered(sash)) {
                        self.sash_line(ui, sash, true, held.is_some());
                    }
                }
                ui.alpha = seen * (split * 2.0 - 1.0).clamp(0.0, 1.0);
                action = self.aside(ui, v, p, a, &touched, side, focused).or(action);
                ui.alpha = seen;
                if docked > 0.0 && self.berths.len() == 1 {
                    self.lane = Some([rect.x, col + pad * 2.0]);
                }
            }
            let inner_w = col;
            if history > 1.0 {
                let area = Rect::new(x, y, inner_w, history);
                let nav = match self.console() {
                    true => tabs,
                    false => (tabs * bezier(EASE, ui.transition(&format!("card-back:{}", a.id), p.tab != 0 || solo, BASE))).round(),
                };
                if self.console() {
                    self.tab_strip(ui, p, (&names, &order, keyed), area, tabs, solo);
                } else if nav > 0.0 {
                    let side = self.previews.pages.get(&a.id).filter(|_| solo).map(|page| chrome_view::shown(page, a.web.is_some(), &self.previews.phones));
                    let name = match side {
                        Some(chrome_view::Show::Chrome) => "Chrome",
                        Some(chrome_view::Show::Simulator) => "Simulator",
                        _ => names[if solo { PREVIEW_TAB } else { p.tab }],
                    };
                    let shown = ui.alpha;
                    ui.alpha *= nav / tabs;
                    let back = Rect::new(x - ui.px(S8), y, ui.px(S32 + S8) + ui.measure(name, small, Font::Text), tabs - ui.px(S8)).intersect(&Rect { x: x - ui.px(S8), h: nav, ..area });
                    if ui.button(back) {
                        p.show(0);
                    }
                    ui.text_in(CHEVRON_LEFT, Rect { x: x + ui.px(2.0), ..back }, ui.px(11.0), DIM, Font::Icon, Some(area));
                    ui.text_in(name, Rect { x: x + ui.px(S24), ..back }, small, TEXT, Font::Text, Some(area));
                    let tip = format!("Back to the messages · {}", self.config.key("messages"));
                    ui.hint(back, &tip);
                    ui.describe("tab:0", Role::Button, format!("{name}. {tip}"), back);
                    ui.alpha = shown;
                }
                if p.tab == 3 && !solo {
                    action = self.send_comments(ui, a, area, tabs).or(action);
                }
                let view = Rect::new(x, y + nav, inner_w, (history - nav - ui.px(S8)).max(0.0));
                p.tab_glide.toward(place(p.tab) as f32, 0.0);
                let slide = p.tab_glide.left();
                ui.alpha = seen * if solo { bezier(EASE, p.aside_t) } else { 1.0 - slide.abs().min(1.0) };
                ui.inside = cfg!(windows) && self.config.links_in_preview;
                if solo {
                    action = self.aside(ui, v, p, a, &touched, view, focused).or(action);
                } else if p.tab == 3 {
                    self.diff_tab(ui, p, a, &touched, view, focused, slide);
                } else if p.tab == TERMINAL_TAB {
                    self.terminal(ui, a, Rect { x: view.x + slide * ui.px(28.0), ..view }, focused, &mut p.scroll);
                } else if let Some(dir) = task.as_deref().filter(|_| on_task) {
                    self.context_tab(ui, p, dir, Rect { x: view.x + slide * ui.px(28.0), ..view }, focused);
                } else if p.tab == inspect::TEAM_TAB + task.is_some() as usize {
                    if let Some(id) = inspect::team(ui, a, &v.store.agents, v.now, &mut p.scroll, &mut self.folds, view, slide * ui.px(28.0)) {
                        action = Some(Action::Open(id));
                    }
                } else if p.tab == 2 && p.file.is_some() {
                    self.file_tab(ui, p, a, &touched, Rect { x: view.x + slide * ui.px(28.0), ..view }, focused);
                } else {
                    let (find_input, mut view) = (self.find_input, view);
                    if p.tab < 2 {
                        ui.tend_runs(&a.id, focused, view, &mut p.scroll);
                    }
                    if p.tab == 0 && focused && shortcut(ui, "Ctrl+F") {
                        (p.finding, p.find_sel) = (true, 0);
                        ui.set_input(find_input, "");
                    }
                    p.finding &= focused;
                    let mut mark = p.jump.take().map(|i| (i, 0, true));
                    ui.folder = match (&self.repos.demo, crate::remote::split(&a.folder)) {
                        (_, Some(_)) => None,
                        (Some(_), None) => crate::agents::demo::folder(&a.folder),
                        (None, None) => Some(a.folder.clone()),
                    };
                    ui.pins = self.config.pins_said(&a.home);
                    if p.tab == 0 && p.finding {
                        let bar = Rect { x: view.x + slide * ui.px(28.0), h: ui.px(28.0), ..view };
                        let older;
                        (mark, older) = find_chat(ui, p, find_input, a, bar);
                        if let Some(older) = older {
                            action = Some(Action::Older(a.id.clone(), older));
                        }
                        view = Rect { y: view.y + bar.h + ui.px(S8), h: (view.h - bar.h - ui.px(S8)).max(0.0), ..view };
                    }
                    ui.kept = self.config.message_pins.iter().filter(|m| m.0 == a.id).map(|m| m.1.clone()).collect();
                    if p.tab == 0 && !ui.kept.is_empty() {
                        let taken = self.pinned_strip(ui, p, a, Rect { x: view.x + slide * ui.px(28.0), ..view }, &mut action);
                        view = Rect { y: view.y + taken, h: (view.h - taken).max(0.0), ..view };
                    }
                    ui.runnable = true;
                    ui.text_room = (view.w - (col - p.text_w).max(0.0)).max(0.0);
                    if self.sash.is_some() || self.divide.is_some() || self.sessions.drag.is_some() {
                        ui.laid = ui.lay_budget;
                    }
                    ui.drafts.live = focused && !p.finding;
                    ui.quoting.on = p.tab == 0 && blocked.is_none();
                    ui.quoting.now = ui.quoting.on && focused && shortcut(ui, self.config.key("quote"));
                    ui.quoting.field = (focused && blocked.is_none()).then_some(if p.finding { find_input } else { p.input });
                    ui.quoting.key = self.config.key("quote").to_string();
                    p.scroll.target += ui.px(-self.apps.wheels.remove(&a.id).unwrap_or(0.0));
                    let picked = inspect::history(ui, a, &touched, p.tab, merged, v.now, &mut p.scroll, &mut self.folds, &mut p.copied, view, slide * ui.px(28.0), mark);
                    if std::mem::take(&mut ui.quoting.now) {
                        (self.notice_ok, self.notice) = (false, Some("Select text in one of the agent's messages first".into()));
                    }
                    if let Some(quote) = ui.quoting.picked.take() {
                        p.quotes.push(quote);
                        (p.finding, self.compose) = (false, true);
                    }
                    if let Some((at, quote, copy)) = ui.quoting.menu.take() {
                        self.quote_menu = Some((a.id.clone(), Rect::new(at.x, at.y, 1.0, 1.0), Menu::default(), quote, copy));
                    }
                    ui.quoting.on = false;
                    if let Some(said) = ui.keep.take() {
                        self.config.pin_message(&a.id, &said);
                    }
                    ui.kept.clear();
                    ui.text_room = f32::INFINITY;
                    ui.find.clear();
                    ui.folder = None;
                    ui.pins.clear();
                    ui.runnable = false;
                    self.run_events(ui, p, a);
                    p.goto = ui.goto.take();
                    if let Some((path, line, _)) = ui.link.as_deref().filter(|_| cfg!(windows)).and_then(|l| l.strip_prefix(super::super::markdown::LOCAL)).and_then(super::super::markdown::file_ref) {
                        ui.preview = Some((path.into(), line));
                        ui.link = None;
                    }
                    if p.tab == 0 && action.is_none() {
                        if !a.past.is_empty() && p.scroll.content - p.scroll.target < view.h * 2.0 {
                            action = Some(Action::Older(a.id.clone(), OLDER_PART));
                        } else if !p.finding && p.scroll.target <= 0.0 && a.messages.len() > LOADED_MOST {
                            action = Some(Action::Trim(a.id.clone()));
                        }
                    }
                    match picked {
                        Some((path, ..)) if p.tab == 2 => self.show_file(ui, p, &a.folder, Some(path)),
                        Some((at, button, false)) => {
                            let plan = self.turn_plan(a, &at);
                            self.rewind_menu = Some((a.id.clone(), at, button, Menu { right: true, ..Menu::default() }, None, plan));
                        }
                        Some((at, button, true)) => {
                            let said = a.messages.iter().find(|m| m.id.as_ref() == Some(&at)).map_or(String::new(), |m| m.text.clone());
                            let draft = p.editing.take().map_or_else(|| p.draft(ui), |e| e.1);
                            p.put(ui, quote::before(&said, Draft::default(), &[]));
                            p.editing = Some((at, draft, button));
                        }
                        None => {}
                    }
                }
                if let Some(text) = self.apps.drafts.remove(&a.id) {
                    let old = ui.inputs[p.input].text();
                    ui.set_input(p.input, &if old.trim().is_empty() { text } else { format!("{}\n{text}", old.trim_end()) });
                }
                if let Some(url) = self.apps.links.remove(&a.id) {
                    ui.link = Some(url);
                }
                let (inside, held) = (std::mem::take(&mut ui.inside), ui.input.mods.control_key());
                if let Some(url) = ui.link.take_if(|l| inside && !held && crate::preview::takes(l)) {
                    self.previews.open_url(&a.id, url);
                    self.previews.page(&a.id).chrome.on = Some(chrome_view::Show::Page);
                }
                if let Some((path, line)) = ui.preview.take() {
                    self.previews.open_file(&a.id, &path, line);
                    self.previews.page(&a.id).chrome.on = Some(chrome_view::Show::Page);
                }
                if let Some(text) = ui.drafts.insert.take() {
                    self.previews.insert(&a.id, text);
                }
                if let Some(told) = self.previews.inserted.borrow_mut().take() {
                    ui.drafts.told = Some((told, ui.time));
                }
                ui.alpha = seen;
                y += history;
            }
            if let Some(q) = a.pending_permission.as_ref().filter(|q| ask::is_card(q)) {
                let typed = ui.inputs[p.input].text();
                let enter = focused && q.tool == "ExitPlanMode" && !typed.trim().is_empty() && !ui.input.mods.shift_key() && (sending || ui.key(NamedKey::Enter));
                sending &= !enter;
                let mut step = ask::card(ui, q, &mut self.asked, Rect::new(x, y, inner_w, ask - ui.px(8.0)), self.other_input, focused);
                if enter && step.is_none() {
                    step = Some(Step::Keep);
                }
                if let Some(s) = step {
                    action = self.step(ui, p.input, q, &a.id, s, &typed).or(action);
                }
            } else if let Some(ask_for) = &a.pending_permission {
                let answer = inspect::permission(ui, ask_for, Rect::new(x, y, inner_w, ask - ui.px(S8)), self.pressing(&a.id), [self.config.key("allow"), self.config.key("deny")], &mut self.always);
                self.pressed = answer.map(|allow| (a.id.clone(), allow, 0.0)).or(self.pressed.take());
            } else if failed(a) {
                let size = ui.px(13.0);
                let said = a.error.clone().unwrap_or_else(|| "The last turn ended with an error".into()).split_whitespace().collect::<Vec<_>>().join(" ");
                let (line, spots, _) = handoff_ui::fix_spots(ui, &fixes, inner_w);
                for (f, r) in fixes.into_iter().zip(spots) {
                    let r = Rect { x: x + r.x, y: y + r.y, ..r };
                    ui.fill(r, ui.px(ROUND), if ui.hovered(r) { KEY_HOVER } else { super::super::KEY });
                    let shown = ui.fit(&f.label, size, Font::Text, r.w - ui.px(S24) + 1.0);
                    ui.text_in(&shown, Rect { x: r.x + ui.px(S12), ..r }, size, TEXT, Font::Text, Some(r));
                    ui.hint(r, &if shown == f.label { f.tip.clone() } else { format!("{}\n{}", f.label, f.tip) });
                    ui.describe(f.key.clone(), Role::Button, format!("{}. {}", f.label, f.tip), r);
                    if !ui.clicked(r) {
                        continue;
                    }
                    if let Some(to) = f.to {
                        action = self.hand_to(&a.id, Some(to));
                    } else if f.key == "error-retry" {
                        action = a.messages.iter().rev().find(|m| m.user && !m.thinking).map(|m| match crate::goal::ours(&m.text) && self.goals.contains_key(&a.id) {
                            true => Action::Goal(a.id.clone(), crate::goal::Do::Resume),
                            false => Action::Send(a.id.clone(), m.text.clone()),
                        });
                    } else if let Some((path, line)) = crate::crash::find(&a.id).filter(|_| self.repos.demo.is_none()) {
                        if let editor::Event::Notice(ok, said) = editor::open_at(&format!("{}:{line}", path.display())) {
                            (self.notice_ok, self.notice) = (ok, Some(said));
                        }
                    } else if let Some(path) = self.transcript_paths.get(&a.id, Duration::MAX, || None).flatten() {
                        _ = crate::platform::reveal(&path);
                    } else {
                        (self.notice_ok, self.notice) = (false, Some("There is no log for this chat yet".into()));
                    }
                }
                let line = Rect { x, y, ..line };
                let shown = ui.fit(&said, size, Font::Text, line.w);
                ui.text_in(&shown, line, size, TEXT, Font::Text, Some(line));
                if shown != said {
                    ui.hint(line, &said);
                }
                ui.describe("error", Role::Label, format!("Failed: {said}"), line);
            }
            if let Some(text) = doing.as_deref().filter(|_| now > 0.5) {
                let (size, orb, full) = (ui.px(12.0), ui.px(16.0), ui.px(24.0));
                let row = Rect::new(x, brow - track - pursued - now, inner_w, now);
                let alpha = ui.alpha;
                ui.alpha *= (1.0 - p.expand_t * 2.0).max(0.0);
                ui.orb_at(Rect::new(x - ui.px(2.0), row.y + ((full - orb) * 0.5).round(), orb, orb), orb, working);
                let line = Rect { x: x + orb + ui.px(4.0), w: inner_w - orb - ui.px(4.0), h: full, ..row };
                if ui.thinking(&format!("now:{}", a.id), text, text, line, size, working, Some(row)) {
                    ui.hint(row, text);
                }
                ui.describe("now", Role::Label, format!("{}: {text}", if working { "Working on" } else { "Last step" }), row);
                ui.alpha = alpha;
            }
            if pursued > 1.0 {
                let line = Rect::new(x, brow - track - pursued, inner_w, pursued);
                match self.goals.get(&a.id).and_then(|g| super::super::goal_row::draw(ui, a, g, line)) {
                    Some(crate::goal::Do::Edit) => self.edit_goal(ui, p, &a.id),
                    Some(what) => action = Some(Action::Goal(a.id.clone(), what)),
                    None => {}
                }
            }
            if track > 1.0 {
                let line = Rect::new(x, brow - track, inner_w, track);
                let mut open = !p.timeline_off;
                if let Some(at) = super::super::timeline::draw(ui, a, self.goals.get(&a.id), line, &mut open) {
                    p.jump = Some(at);
                }
                p.timeline_off = !open;
            }
            let mut row = Rect::new(x, brow, inner_w, stats);
            let chip = p.comment_on.as_ref().map(|(path, line, _)| format!("Commenting on {}:{line}", Path::new(path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned())));
            if let Some(c) = &chip {
                let size = ui.px(12.0);
                let cw = (ui.measure(c, size, Font::Text) + ui.px(16.0)).min(inner_w * 0.6);
                let r = Rect { x: row.x + row.w - cw, w: cw, ..row };
                ui.fill(r, ui.px(ROUND), super::super::NOTE);
                let shown = ui.fit(c, size, Font::Text, cw - ui.px(16.0));
                ui.text_in(&shown, Rect { x: r.x + ui.px(8.0), ..r }, size, TEXT, Font::Text, Some(r));
                ui.describe("commenting", Role::Label, format!("{c}, Enter adds it, Esc cancels"), r);
                row.w -= cw + ui.px(8.0);
            }
            if let Some(e) = &mut p.editing {
                let (size, label) = (ui.px(12.0), "Editing an earlier message");
                let bw = ui.measure("Cancel", size, Font::Text) + ui.px(16.0);
                let cw = (ui.measure(label, size, Font::Text) + ui.px(12.0) + bw).min(inner_w * 0.7);
                let r = Rect { x: row.x + row.w - cw, w: cw, ..row };
                ui.fill(r, ui.px(ROUND), super::super::NOTE);
                let shown = ui.fit(label, size, Font::Text, cw - bw - ui.px(8.0));
                ui.text_in(&shown, Rect { x: r.x + ui.px(8.0), ..r }, size, TEXT, Font::Text, Some(r));
                ui.describe("editing", Role::Label, format!("{label}, Enter resends it, Esc cancels"), r);
                let cancel = Rect { x: r.x + r.w - bw, w: bw, ..r };
                if ui.hovered(cancel) {
                    ui.fill(cancel, ui.px(ROUND), KEY_HOVER);
                }
                ui.text_in("Cancel", Rect { x: cancel.x + ui.px(8.0), ..cancel }, size, TEXT, Font::Text, Some(r));
                ui.describe("edit-cancel", Role::Button, "Cancel editing and bring back the draft", cancel);
                e.2 = r;
                if ui.clicked(cancel) {
                    let draft = std::mem::take(&mut e.1);
                    p.editing = None;
                    p.put(ui, draft);
                }
                row.w -= cw + ui.px(8.0);
            }
            let input = || {
                let transcript = self.transcript_paths.get(&a.id, Duration::MAX, || None).flatten();
                let folder = a.folder.display().to_string();
                serde_json::json!({
                    "session_id": a.id, "transcript_path": transcript, "cwd": folder,
                    "model": {"id": a.model, "display_name": model_label(&a.model)},
                    "workspace": {"current_dir": folder, "project_dir": folder},
                    "context_window": {"used_percentage": a.context_pct(), "context_window_size": a.context_window},
                })
            };
            let known = self.transcripts.get(&a.id).is_some_and(|t| t.0);
            let line = known.then(|| self.statuslines.line(&a.id, input)).flatten().filter(|_| !folded && chip.is_none());
            let used = if folded {
                0.0
            } else {
                let cost = self.cost(v.store, a);
                let (w, [ring, changes]) = inspect::stats(ui, a, &touched, row, v.now, repo.as_ref().and_then(|r| r.pr.as_ref()).filter(|p| p.open).and_then(|p| p.ci), [self.context_open(&a.id), self.files_open(&a.id)], v.store.left(&a.id), cost);
                action = self.context_ring(ui, a, ring).or(action);
                self.changed_files(ui, a, &touched, changes);
                w + ui.px(S16)
            };
            if let Some(line) = line.filter(|_| row.w - used > ui.px(60.0)) {
                let size = ui.px(12.0);
                let (room, mut shown) = (row.w - used, line.clone());
                while ui.measure(&shown, size, Font::Text) > room && shown.pop().is_some() {
                    shown.pop();
                    shown.push('…');
                }
                let w = ui.measure(&shown, size, Font::Text);
                let at = Rect { x: row.x + row.w - w, w, ..row };
                ui.text_in(&shown, at, size, DIM, Font::Text, Some(row));
                ui.hint(at, &line);
                ui.describe("statusline", Role::Label, line.clone(), at);
            }
        } else if p.card() && !p.settings {
            return self.card_panel(ui, v, p, focused, rect, [x, inner_w, history]);
        } else if p.settings {
            return self.settings_panel(ui, p, focused, rect, [x, inner_w, history]);
        } else {
            let row = Rect::new(x, rect.y, inner_w, head);
            let end = if p.slotted && p.dock_t >= 1.0 { self.header_buttons(ui, p, row, focused, "chat", "new-chat-close").x - ui.px(S8) } else { x + inner_w };
            let row = Rect { w: end - x, ..row };
            p.handle = row;
            let lead = p.lead.as_ref().and_then(|f| self.config.projects.iter().position(|x| x.folder == *f));
            let (target, mut settings) = match lead {
                Some(i) => {
                    let mut c = self.config.clone();
                    c.use_project(i);
                    (format!("New coordinator of {}", privacy::project(&c.projects[i].name)), new_agent(&c).1)
                }
                None => new_agent(&self.config),
            };
            let left = if lead.is_some() { 0.0 } else { self.rule_chip(ui, p, row, focused, &mut settings) };
            let sw = ui.measure(&settings, small, Font::Text);
            let mut row = row;
            if lead.is_some() {
                ui.text_in(projects::PROJECTS, row, small, super::super::LIT, Font::Icon, None);
                row = Rect { x: row.x + ui.px(S24), w: row.w - ui.px(S24), ..row };
            }
            let fits = (!p.slotted && lead.is_none()) || ui.measure(&target, ui.px(14.0), Font::Title) + ui.px(12.0) + sw + left <= row.w;
            let title = Rect { w: (row.w - left - if fits { sw + ui.px(12.0) } else { 0.0 }).max(0.0), ..row };
            let shown = ui.fit(&target, ui.px(14.0), Font::Title, title.w);
            ui.text_in(&shown, title, ui.px(14.0), TEXT, Font::Title, Some(title));
            if fits {
                ui.text_in(&settings, Rect { x: end - sw, ..row }, small, DIM, Font::Text, None);
            }
            ui.describe("target", Role::Label, format!("{target}, {settings}"), row);
        }

        let (x, inner_w) = (lx, lw);
        let low = Rect::new(lx - pad, crown, lw + pad * 2.0, input_y + typed - crown);
        let (rect, outer) = if docked > 0.0 { (low, low) } else { (Rect { w: col + pad * 2.0, ..rect }, Rect { w: col + pad * 2.0 + g * 2.0, ..outer }) };
        let held = ui.input.cursor;
        if field.is_some() {
            ui.alpha = seen * fade;
        }
        if hidden {
            ui.input.cursor = None;
        }
        if blocked.is_none() {
            let (kept, found) = take_images(&ui.inputs[p.input].text());
            if !found.is_empty() {
                ui.set_input(p.input, &kept);
                for f in found {
                    if !p.images.contains(&f) {
                        p.images.push(f);
                    }
                }
            }
        }
        if !p.images.is_empty() {
            let side = ui.px(56.0);
            let view = Rect::new(x, input_y - thumbs + ui.px(S8), inner_w, side);
            let all = p.images.len() as f32 * (side + ui.px(8.0)) - ui.px(8.0);
            self.compose |= field.is_some() && all > p.strip.content;
            let mut tx = x - ui.sideways(&mut p.strip, view, all);
            let mut removed = None;
            for (k, path) in p.images.iter().enumerate() {
                let whole = Rect::new(tx, view.y, side, side);
                tx += side + ui.px(8.0);
                let r = whole.intersect(&view);
                if r.w < 1.0 {
                    continue;
                }
                if !ui.image(path, whole, ui.px(ROUND), Some(view)) {
                    ui.fill(r, ui.px(ROUND), super::super::KEY);
                    let w = ui.measure(IMAGE, small, Font::Icon);
                    ui.text_in(IMAGE, Rect { x: whole.x + (whole.w - w) * 0.5, ..whole }, small, DIM, Font::Icon, Some(view));
                }
                let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                if ui.hovered(r) && r.w >= ui.px(24.0) {
                    let dot = Rect::new(r.x + r.w - ui.px(20.0), r.y + ui.px(4.0), ui.px(16.0), ui.px(16.0));
                    ui.fill(dot, ui.px(8.0), veil(super::super::SCRIM, 0.7));
                    let w = ui.measure(CROSS, ui.px(8.0), Font::Icon);
                    ui.text_in(CROSS, Rect { x: dot.x + (dot.w - w) * 0.5, ..dot }, ui.px(8.0), TEXT, Font::Icon, None);
                }
                ui.hint(r, &format!("{name}, click to remove"));
                ui.describe(format!("image:{k}"), Role::Button, format!("Attached image {name}, remove"), r);
                if ui.clicked(r) {
                    removed = Some(k);
                }
            }
            if let Some(k) = removed {
                p.images.remove(k);
            }
        }
        if quoted > 0.0 {
            let row = Rect::new(x, input_y - strip - quoted + ui.px(S8), inner_w, ui.px(24.0));
            let (quotes, notes) = (quote::labels(ui, &p.quotes), super::super::marks::labels(ui, &p.marks, row.w));
            let all = quotes.iter().chain(&notes).map(|l| l.1 + ui.px(S8)).sum::<f32>() - ui.px(S8);
            self.compose |= field.is_some() && !notes.is_empty() && all > p.quote_strip.content + 0.5;
            let start = row.x - ui.sideways(&mut p.quote_strip, row, all);
            let next = quote::chips(ui, &mut p.quotes, &quotes, row, start);
            super::super::marks::chips(ui, &mut p.marks, &notes, row, next);
        }
        if let Some(back) = p.outside.as_mut().and_then(|o| o.saved(ui.time)) {
            ui.edit_input(p.input, &back);
        }
        if strip > 0.0 {
            let chips = draft::chips(&ui.inputs[p.input].text(), &p.pastes);
            action = self.strip(ui, p, Rect::new(x, input_y - strip + ui.px(3.0), inner_w, ui.px(24.0)), &chips, &here).or(action);
        }
        let asking = agent.is_some_and(|a| self.rewind_menu.as_ref().is_some_and(|m| m.0 == a.id && m.4.is_some() && !m.3.closing));
        let typing = focused && !ui.drafting() && blocked.is_none() && !asking && !p.finding && !p.file.as_ref().is_some_and(|f| f.focus) && !(self.asked.typing && agent.is_some_and(|a| a.pending_permission.as_ref().is_some_and(|q| q.tool == "AskUserQuestion")));
        if field.is_some() {
            let keyed = typing && ui.input.keys.iter().any(|k| matches!(k, Key::Text(_) | Key::Preedit(_)) || *k == Key::Shortcut("Ctrl+V".into()));
            self.compose |= keyed || self.dictation.iter().chain(&self.ending).any(|d| d.0 == p.input) || (focused && self.drop.is_some()) || p.editing.is_some() || p.comment_on.is_some();
        }
        if sending && !asking {
            ui.input.keys.push(Key::Named(NamedKey::Enter));
        }
        if typing {
            let paste = ui.input.keys.iter().position(|k| *k == Key::Shortcut("Ctrl+V".into()));
            if let Some((k, (kept, found))) = paste.and_then(|k| Some((k, take_images(&super::super::input::pasted()?)))) {
                let folded = draft::fold(&mut p.pastes, &kept);
                if !found.is_empty() || folded != kept {
                    ui.input.keys[k] = Key::Text(folded);
                }
                p.images.extend(found.into_iter().filter(|f| !p.images.contains(f)).collect::<Vec<_>>());
            }
            ui.type_ahead(p.input);
        }
        let text = ui.inputs[p.input].text();
        let ghost = agent.and_then(|a| a.suggestion.clone()).filter(|_| text.is_empty() && blocked.is_none() && !waits && p.editing.is_none());
        if focused {
            let typing = Typing { agent, sub, blocked, text: &text, ghost: ghost.as_deref(), here: &here, waits, asking, zoomed: zoom > 0.0, docked: dock >= 1.0, shared_box: field.is_some(), rect, outer, crown };
            action = self.type_prompt(ui, v, p, typing).or(action);
        }
        let text = ui.inputs[p.input].text();
        let mic = if blocked.is_none() { ui.px(S32) } else { 0.0 };
        let tail = (mic * fade).round();
        let inner = Rect::new(x, input_y + pad - dip, inner_w - mic - tail, PROMPT_LINES as f32 * line);
        let dictate_key = self.config.key("dictate").to_string();
        if blocked.is_none() && !hidden {
            let b = Rect::new(x + inner_w - ui.px(24.0), inner.y + ((line - ui.px(24.0)) * 0.5).round(), ui.px(24.0), ui.px(24.0));
            let ready = !text.trim().is_empty() || (!p.bare() && p.comment_on.is_none());
            ui.fill(b, ui.px(ROUND), if ready { ACTION_FILL } else { super::super::KEY });
            if ready {
                ui.button(b);
                p.send = b;
            }
            let w = ui.measure(super::super::sessions::MESSAGE, small, Font::Icon);
            ui.text_in(super::super::sessions::MESSAGE, Rect { x: (b.x + (b.w - w) * 0.5).round(), ..b }, small, if ready { TEXT } else { super::super::FAINT }, Font::Icon, None);
            let tip = match agent {
                _ if p.comment_on.is_some() => "Add the comment (Enter)",
                _ if p.editing.is_some() => "Resend (Enter)",
                Some(_) if waits => "Send when it is idle (Enter)",
                Some(a) if a.busy() && sub.is_none() => "Send when this turn ends (Enter), or now (Ctrl+Enter)",
                _ => "Send (Enter)",
            };
            ui.hint(b, tip);
            let node = ui.access.len();
            ui.describe("send", Role::Button, tip, b);
            ui.access[node].value = (!ready).then(|| "nothing to send".into());
        }
        if blocked.is_none() {
            let dimmed = (ui.alpha, ui.input.cursor);
            if field.is_some() {
                (ui.alpha, ui.input.cursor) = (seen, held);
            }
            let sunk = field.map_or(0.0, |f| (lines - 1) as f32 * line * (1.0 - f.2) * docked).round();
            let b = Rect::new(x + inner_w - tail - mic + ui.px(S8), inner.y + sunk + ((line - ui.px(24.0)) * 0.5).round(), mic - ui.px(S8), ui.px(24.0));
            if ui.button(b) {
                self.dictate(p.input, hint(agent, &text));
            }
            let on = self.dictation.as_ref().is_some_and(|d| d.0 == p.input);
            if on {
                let orb = ui.px(16.0);
                ui.orb(Rect::new((b.x + (b.w - orb) * 0.5).round(), (b.y + (b.h - orb) * 0.5).round(), orb, orb), orb);
            } else {
                let w = ui.measure(MIC, small, Font::Icon);
                ui.text_in(MIC, Rect { x: (b.x + (b.w - w) * 0.5).round(), ..b }, small, DIM, Font::Icon, None);
            }
            let talk_key = self.config.key("talk");
            let tip = match (on, &self.talk) {
                (true, Some(_)) => format!("End voice chat ({talk_key} or Esc)"),
                (true, None) => format!("Stop dictation ({dictate_key} or Esc)"),
                _ if sub.is_some() => format!("Dictate with your microphone ({dictate_key})"),
                _ => format!("Dictate with your microphone ({dictate_key}), or talk with this chat by voice ({talk_key})"),
            };
            ui.hint(b, &tip);
            let node = ui.access.len();
            ui.describe("dictate", Role::Button, tip, b);
            ui.access[node].value = on.then(|| self.talk.as_ref().map_or("listening", Talk::state).into());
            (ui.alpha, ui.input.cursor) = dimmed;
        }
        let listening = self.dictation.as_ref().is_some_and(|d| d.0 == p.input);
        let dropping = focused && blocked.is_none() && self.drop.is_some();
        if dropping {
            let edge = ui.px(4.0);
            ui.dashed(Rect::new(rect.x + edge, input_y + edge, rect.w - edge * 2.0, lines as f32 * line + pad * 2.0 - dip * 2.0 - edge * 2.0));
        }
        let commenting = p.comment_on.as_ref().map(|(path, line, _)| {
            let name = Path::new(path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
            format!("Comment on {name} line {line}, Enter adds it, Esc cancels")
        });
        let editing = p.editing.as_ref().map(|_| "Editing an earlier message, Enter resends it, Esc cancels");
        let suggested = ghost.filter(|_| !dropping).map(|g| format!("{g}   Tab takes it"));
        let shows = format!("Message this agent, {} shows its history", self.config.key("fold"));
        let steers = format!("Enter holds it until this turn ends, Ctrl+Enter sends it now, {} stops", self.config.key("stop"));
        let passes = sub.map_or(String::new(), |s| format!("Message {}, the main agent passes it on", privacy::chat(&s.id, &crate::agents::relay::name(s))));
        let hint = blocked.or(commenting.as_deref()).or(editing).or(suggested.as_deref()).unwrap_or(match agent {
            _ if dropping => "Drop the files to add them to this message",
            Some(_) if sub.is_some() => &passes,
            Some(a) if a.pending_permission.as_ref().is_some_and(|q| q.tool == "ExitPlanMode") => "Feedback for Keep planning, Enter sends it",
            Some(_) if waits => "Running elsewhere, Enter queues a message until it is idle",
            Some(a) if stoppable(v, a) => &steers,
            Some(a) if a.pending_permission.is_some() => "Waiting on your answer above, Allow or Deny to continue",
            Some(_) if resumes => "Message to resume this session in Nova",
            Some(_) => &shows,
            None if p.lead.is_some() => "Tell it what you want done",
            None => "Ask a new agent, or type / for commands",
        });
        let normal = blocked.is_none() && ui.vim_normal(p.input);
        let heard = match &self.talk {
            Some(Talk::Listening(_)) => "Voice chat: listening, pause to send. Esc ends it".into(),
            Some(Talk::Thinking(_)) => "Voice chat: working. Speak to add something, or say stop. Esc ends it".into(),
            Some(Talk::Speaking(_)) => "Voice chat: reading aloud. Speak to cut in. Esc ends it".into(),
            None => format!("Listening: speak, then {dictate_key} or Esc stops"),
        };
        let hint = if listening && blocked.is_none() { &heard } else if normal && !dropping { "Vim normal mode: i to type" } else { hint };
        if blocked.is_some() || text.is_empty() {
            let indent = if dropping && agent.is_none() { (pad * 0.5).round() } else if normal { (size * 0.55).round() + ui.px(4.0) } else { ui.caret_room() };
            ui.text(hint, Vec2::new(inner.x + indent, inner.y), size, DIM, Font::Text, Some(inner));
        }
        let access = ui.access.len();
        ui.describe("prompt", if blocked.is_some() { Role::Label } else { Role::MultilineTextInput }, hint, Rect { h: lines as f32 * line, ..inner });
        ui.access[access].value = Some(ui.spoken(p.input));
        match (blocked, focused) {
            (Some(_), true) => ui.input.keys.clear(),
            (None, true) if typing => {
                use crate::voice::{Heard, Live, spaced};
                let (mut said, mut partly, mut failed, vim, talking) = (String::new(), String::new(), false, ui.vim_normal(p.input), self.talk.is_some());
                for (_, d) in self.dictation.iter_mut().chain(self.ending.iter_mut()).filter(|d| d.0 == p.input) {
                    let around = ui.inputs[p.input].around_caret();
                    for h in d.take() {
                        let (t, done) = match h {
                            Heard::Text(t) if talking || vim => {
                                said = format!("{said} {t}");
                                continue;
                            }
                            Heard::Partial(t) if talking || vim => {
                                partly = t;
                                continue;
                            }
                            Heard::Text(t) => (t, true),
                            Heard::Partial(t) => (t, false),
                            Heard::Note(n) => {
                                (self.notice_ok, self.notice) = (true, Some(n));
                                continue;
                            }
                            Heard::Failed(e) => {
                                (failed, d.ended, self.notice_ok, self.notice) = (true, true, false, Some(e));
                                continue;
                            }
                        };
                        match d.live.as_mut() {
                            Some(l) if l.done => {
                                let typed = spaced(l.at, &l.text);
                                let at = (typed.chars().last().or(l.at.0), l.at.1);
                                ui.input.keys.push(Key::Text(typed));
                                d.live = Some(Live::new(at, t, done));
                            }
                            Some(l) => l.revise(t, done),
                            None if t.trim().is_empty() => {}
                            None => d.live = Some(Live::new(around, t, done)),
                        }
                    }
                    if let Some(l) = d.live.as_mut() {
                        l.done |= d.ended;
                        let left = l.text.chars().count() as f32 - l.typed;
                        l.typed = if ui.reduced { f32::MAX } else { l.typed + ui.dt * (TYPED_PER_SECOND).max(left / 0.5) };
                        if l.done && l.typed >= l.text.chars().count() as f32 {
                            let typed = spaced(l.at, &l.text);
                            ui.input.keys.push(if typed.is_empty() { Key::Preedit(typed) } else { Key::Text(typed) });
                            d.live = None;
                        } else {
                            let shown = spaced(l.at, &l.text.chars().take(l.typed as usize).collect::<String>());
                            if shown != l.shown {
                                ui.input.keys.push(Key::Preedit(shown.clone()));
                                l.shown = shown;
                            }
                        }
                    }
                }
                if failed && let Some(d) = self.dictation.take_if(|d| d.1.ended) {
                    self.ending.push(d);
                }
                self.ending.retain(|d| !d.1.ended || d.1.live.is_some());
                if let (Some(talk), Some(a), Some((_, d))) = (self.talk.as_mut(), agent, self.dictation.as_ref()) {
                    use crate::voice::{breaks_in, echo, meant, stops};
                    let late = std::time::Duration::from_millis(3000 + u64::from(self.config.voice.pause));
                    let (now, text) = (std::time::Instant::now(), said.trim().to_string());
                    match talk {
                        Talk::Listening(Some((near, at))) if at.elapsed() < late && (stops(&text) || echo(&text, near)) => {}
                        Talk::Listening(_) if !text.is_empty() => {
                            action = Some(Action::Send(a.id.clone(), text));
                            *talk = Talk::Thinking(false);
                        }
                        Talk::Thinking(_) if a.busy() && stops(&text) => {
                            action = Some(Action::Stop(a.id.clone()));
                            *talk = Talk::Listening(None);
                        }
                        Talk::Thinking(_) if a.busy() && meant(&text) => {
                            action = Some(Action::Send(a.id.clone(), text));
                            *talk = Talk::Thinking(true);
                        }
                        Talk::Thinking(started) if a.busy() => *started = true,
                        Talk::Thinking(true) => {
                            d.hint(self::hint(agent, ""));
                            *talk = Talk::Speaking(crate::voice::Speech::say(reply(a), self.config.voice.clone()));
                        }
                        Talk::Speaking(s) if breaks_in(&text, &s.near(), true) && !stops(&text) => {
                            action = Some(Action::Send(a.id.clone(), text));
                            *talk = Talk::Thinking(false);
                        }
                        Talk::Speaking(s) if s.done() || breaks_in(&text, &s.near(), true) || breaks_in(&partly, &s.near(), false) => *talk = Talk::Listening(Some((s.near(), now))),
                        _ => {}
                    }
                    said.clear();
                }
                if said.trim().is_empty() {
                } else if ui.vim_normal(p.input) {
                    let now = ui.inputs[p.input].text();
                    ui.edit_input(p.input, &format!("{now}{}", crate::voice::spaced((now.chars().last(), None), &said)));
                } else {
                    ui.input.keys.push(Key::Text(crate::voice::spaced(ui.inputs[p.input].around_caret(), &said)));
                }
                ui.field(p.input, inner, size, !hidden)
            }
            (None, _) => ui.input_text(p.input, inner, size),
            (Some(_), false) => {}
        }
        if hidden {
            ui.input.cursor = held;
        }
        ui.alpha = 1.0;
        action
    }

    pub(super) fn dictate(&mut self, input: usize, hint: String) {
        self.talk = None;
        let same = self.dictation.as_ref().is_some_and(|d| d.0 == input);
        self.stop_dictation();
        if !same {
            self.dictation = Some((input, crate::voice::Dictation::start(hint, self.config.voice.clone())));
        }
    }

    pub fn stop_dictation(&mut self) {
        if let Some(d) = self.dictation.take() {
            d.1.finish();
            self.ending.push(d);
        }
    }

    pub(super) fn talk(&mut self, input: usize, agent: Option<&Agent>, typed: &str) {
        if self.talk.is_some() && self.dictation.as_ref().is_some_and(|d| d.0 == input) {
            (self.talk, self.dictation) = (None, None);
        } else if cfg!(unix) {
            (self.notice_ok, self.notice) = (false, Some("Voice chat uses Windows speech, so it is not available on this system".into()));
        } else if let Some(a) = agent {
            self.dictation = Some((input, crate::voice::Dictation::talk(hint(agent, typed), self.config.voice.clone())));
            self.talk = Some(if a.busy() { Talk::Thinking(true) } else { Talk::Listening(None) });
        } else {
            (self.notice_ok, self.notice) = (false, Some("Voice chat talks with an open chat: send it a first message, then start voice chat".into()));
        }
    }

    pub(super) fn edit_goal(&mut self, ui: &mut Ui, p: &mut Panel, id: &str) {
        let Some(goal) = self.goals.get(id).map(|g| format!("/goal {}", g.text)) else { return };
        let text = ui.inputs[p.input].text();
        if text.starts_with("/goal ") {
            return self.compose |= self.field.is_some();
        }
        if !text.starts_with("/goal") && !(text.is_empty() && p.images.is_empty()) {
            let now = Draft { text, pastes: std::mem::take(&mut p.pastes), images: std::mem::take(&mut p.images), quotes: Vec::new(), marks: Vec::new() };
            self.stash_more(id, now);
        }
        ui.set_input(p.input, &goal);
        self.compose |= self.field.is_some();
    }

    pub(super) fn stash_more(&mut self, id: &str, now: Draft) {
        let old = self.stashes.remove(id).unwrap_or_default();
        let now = if old.is_empty() { now } else { Draft { text: format!("{}\n\n{}", old.text, draft::unfold(&now.text, &now.pastes)), images: [old.images, now.images].concat(), pastes: old.pastes, quotes: [old.quotes, now.quotes].concat(), marks: [old.marks, now.marks].concat() } };
        self.stashes.insert(id.into(), now);
    }

    pub fn goal_back(&mut self, ui: &mut Ui, id: &str, goal: &str) {
        let mine = |p: &Panel| p.aim.as_deref() == Some(id);
        let mut p = self.panels.iter_mut().find_map(|p| if mine(p) { Some(p) } else { p.parked.iter_mut().find(|p| mine(p)) });
        let mut now = match &mut p {
            Some(p) => p.draft(ui),
            None => self.drafts.remove(id).unwrap_or_default(),
        };
        let back = Draft { text: goal.into(), quotes: std::mem::take(&mut now.quotes), marks: std::mem::take(&mut now.marks), ..Draft::default() };
        match p {
            Some(p) => p.put(ui, back),
            None => _ = self.drafts.insert(id.into(), back),
        }
        if !now.is_empty() && now.text.trim() != goal {
            self.stash_more(id, now);
        }
    }

    pub fn save_goal(&mut self, id: &str) {
        let now = self.goals.get(id).map(crate::goal::Goal::save);
        self.sessions.keep_goal(id, now);
    }

    pub(super) fn unhold(&self, ui: &mut Ui, p: &mut Panel, queue: &str) {
        let back = crate::agents::relay::queued(queue, crate::agents::relay::typed, "\n\n");
        let draft = quote::before(&back, p.draft(ui), &self.noted);
        p.put(ui, draft);
    }

    fn card_panel(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, focused: bool, rect: Rect, [x, inner_w, history]: [f32; 3]) -> Option<Action> {
        let (small, head, mut action) = (ui.px(13.0), ui.px(ROW_HEAD), None);
        let group = p.group();
        let (icon, name, body, key) = match (group, p.kind()) {
            (Some((g, _)), _) => (GROUPS[g].icon, GROUPS[g].name, GROUPS[g].name, "group-title"),
            (_, "remotes") => (FOLDER_ICON, "Remotes", "remotes", "remotes-title"),
            (_, "dashboard") => (VIEW, "Dashboard", "dashboard", "dashboard-title"),
            (_, "doctor") => (help::HEALTH, "Doctor", "doctor", "doctor-title"),
            (_, "report") => (MAX_WARNING, "Report a bug", "report", "report-title"),
            (_, "issue") => (FEEDBACK, "New issue", "new issue", "issue-head"),
            (_, "pull") => (HANDOFF, "Pull request", "pull request", "pull-title"),
            (_, "about") => (help::ABOUT, "About Nova", "about", "about-title"),
            _ => (help::NOTES, "Release notes", "release notes", "notes-title"),
        };
        let place = match p.folder.as_deref().filter(|_| p.setup).and_then(crate::remote::name) {
            Some(n) => Some(format!("{name} · {n}")),
            None if p.pull => Some(self.code.review.title()),
            None => p.folder.as_deref().filter(|_| p.claude || p.connectors || p.memory || p.skills || p.plugins || p.projects).and_then(crate::config::folder_shown).map(|n| format!("{name} · {n}")),
        };
        let name = place.as_deref().unwrap_or(name);
        let row = Rect::new(x, rect.y, inner_w, head);
        let pin = self.header_buttons(ui, p, row, focused, "panel", body);
        let pin = if p.dashboard { self.arrange_chip(ui, p, row, pin) } else if p.pull { self.pull_chips(ui, row, pin) } else if p.source { self.issue_chip(ui, row, pin) } else if p.worktrees { self.tidy_chips(ui, v, row, pin) } else { pin };
        ui.text_in(icon, row, small, DIM, Font::Icon, None);
        let title = Rect { x: x + ui.px(S24), w: pin.x - x - ui.px(S32), ..row };
        ui.text_in(name, title, ui.px(14.0), TEXT, Font::Title, Some(title));
        ui.describe(key, Role::Label, name, title);
        p.handle = Rect { w: pin.x - x, ..row };
        let mut area = Rect::new(x, row.y + head, inner_w, history - ui.px(S8));
        let shelf = group.filter(|g| g.0 == library_card::LIBRARY && history > 1.0).map(|g| g.1);
        let looking = shelf.is_some() && !self.library_query(ui).is_empty();
        if let Some(at) = group.filter(|_| history > 1.0) {
            let alpha = ui.alpha;
            ui.alpha *= if looking && !self.library.here { 0.5 } else { 1.0 };
            area = self.group_rail(ui, p, at, below_line(ui, area), v.store.agents.iter().map(|a| a.tasks.len()).sum(), focused);
            ui.alpha = alpha;
            split_lines(ui, rect, row.y + head, area.x);
        }
        let field = shelf.map(|at| {
            let (field, rest) = self.library_bar(ui, p, at, area, focused);
            area = rest;
            field
        });
        let sought = shelf.filter(|_| !self.library_query(ui).is_empty());
        let free = focused && p.adding.is_none() && p.file.as_ref().is_none_or(|f| !f.focus);
        let (whole, focused) = (focused, focused && (sought.is_some() || shelf.is_none() || !self.library.typing));
        if let Some(at) = sought {
            self.library_results(ui, v, p, at, area, focused);
        } else if history > 1.0 && p.artifacts {
            self.artifacts_card(ui, v.store, p, area);
        } else if history > 1.0 && p.cloud {
            action = self.cloud_card(ui, p, area, focused);
        } else if history > 1.0 && p.claude {
            self.claude_card(ui, p, area, focused, None);
        } else if history > 1.0 && p.tasks {
            action = self.tasks_card(ui, v, p, area);
        } else if history > 1.0 && (p.skills || p.plugins) {
            self.skills_card(ui, p, area, focused);
        } else if history > 1.0 && p.connectors {
            self.connectors_card(ui, p, area, focused);
        } else if history > 1.0 && p.setup {
            action = self.setup_card(ui, p, area, focused);
        } else if history > 1.0 && p.remotes {
            self.remotes_card(ui, p, area, focused);
        } else if history > 1.0 && p.memory {
            self.memory_card(ui, p, area, focused);
        } else if history > 1.0 && p.projects {
            action = self.projects_card(ui, v, p, area, focused);
        } else if history > 1.0 && p.history {
            match self.history.draw(ui, &mut p.scroll, area, focused) {
                Some(super::super::history::Event::Insights) => self.insights(None),
                Some(super::super::history::Event::Open(path)) => _ = crate::platform::open(path),
                None => {}
            }
        } else if history > 1.0 && p.system {
            self.system_card(ui, v.store, p, area, focused);
        } else if history > 1.0 && p.doctor {
            self.doctor_card(ui, p, area, focused);
        } else if history > 1.0 && p.dashboard {
            self.dashboard_card(ui, v, p, area, focused);
        } else if history > 1.0 && p.about {
            self.about_card(ui, p, area);
        } else if history > 1.0 && p.report.is_some() {
            self.report_card(ui, p, area, focused);
        } else if history > 1.0 && p.notes {
            self.notes_card(ui, p, area, focused);
        } else if history > 1.0 && p.imports {
            action = self.imports_card(ui, v.store, p, area, focused).or(action);
        } else if history > 1.0 && p.devices {
            self.devices_card(ui, p, area, focused);
        } else if history > 1.0 && p.workflows {
            self.workflows_card(ui, p, area, focused);
        } else if history > 1.0 && p.issue {
            self.issue_card(ui, p, below_line(ui, area), focused);
        } else if history > 1.0 && p.pull {
            action = self.pull_card(ui, below_line(ui, area), focused);
        } else if history > 1.0 && p.source {
            action = self.source_card(ui, v, p, area, focused);
        } else if history > 1.0 && p.worktrees {
            self.worktrees_card(ui, v, p, area, focused);
        } else if history > 1.0 && p.vault {
            action = self.vault_card(ui, p, area, focused).or(action);
        } else if history > 1.0 && p.lessons {
            self.lessons_card(ui, p, area, focused);
        } else if history > 1.0 && p.rules {
            self.rules_card(ui, p, area, focused);
        } else if history > 1.0 {
            action = self.schedules_card(ui, v, p, area, focused);
        }
        if let Some((g, at)) = group.filter(|_| free) {
            let tabs = GROUPS[g].tabs;
            self.turn_to = self.tab_step(ui).map(|s| tabs[cycle(at, s, tabs.len())].0).or(self.turn_to);
        }
        if whole && ui.key(NamedKey::Escape) {
            (p.closing, self.open) = (true, false);
        }
        if let Some((field, at)) = field.zip(shelf) {
            let name = GROUPS[library_card::LIBRARY].tabs[at].2;
            let (ghost, tip) = match self.library.here {
                _ if at >= library_card::SEARCHED => ("Search the library".to_string(), "Searches Artifacts, Skills, Plugins and Connectors (Ctrl+F)".into()),
                true => (format!("Search {name}"), format!("Searches only {name} (Ctrl+F). Press Ctrl+F again for the whole library")),
                false => ("Search the library".to_string(), format!("Searches Artifacts, Skills, Plugins and Connectors (Ctrl+F). Press Ctrl+F again for only {name}")),
            };
            search_bar(ui, self.library.input, field, whole && self.library.typing, &ghost, &tip, "library");
        }
        ui.alpha = 1.0;
        action
    }

    fn settings_panel(&mut self, ui: &mut Ui, p: &mut Panel, focused: bool, rect: Rect, [x, inner_w, history]: [f32; 3]) -> Option<Action> {
        let (small, head, mut action) = (ui.px(13.0), ui.px(ROW_HEAD), None);
        let row = Rect::new(x, rect.y, inner_w, head);
        let pin = self.header_buttons(ui, p, row, focused, "settings", "settings");
        ui.text_in(GEAR, row, small, DIM, Font::Icon, None);
        let title = Rect { x: x + ui.px(S24), w: pin.x - x - ui.px(S32), ..row };
        ui.text_in("Settings", title, ui.px(14.0), TEXT, Font::Title, Some(title));
        ui.describe("settings-title", Role::Label, "Settings", title);
        p.handle = Rect { w: pin.x - x, ..row };
        if history > 1.0 {
            let body = below_line(ui, Rect::new(x, row.y + head, inner_w, history));
            split_lines(ui, rect, row.y + head, x + ui.px(RAIL_W + S32));
            action = self.settings(ui, p, body, focused);
        }
        if focused && ui.key(NamedKey::Escape) {
            (p.closing, self.open) = (true, false);
        }
        ui.alpha = 1.0;
        action
    }

    fn type_prompt(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, typing: Typing) -> Option<Action> {
        let Typing { agent, sub, blocked, text, ghost, here, waits, asking, zoomed, docked, shared_box, rect, outer, crown } = typing;
        let mut action = None;
        let listening = self.dictation.as_ref().is_some_and(|d| d.0 == p.input);
        if blocked.is_none() && (shortcut(ui, self.config.key("dictate")) || (listening && ui.key(NamedKey::Escape))) {
            self.dictate(p.input, hint(agent, text));
        }
        if blocked.is_none() && sub.is_none() && shortcut(ui, self.config.key("talk")) {
            self.talk(p.input, agent, text);
        }
        if blocked.is_none() && shortcut(ui, self.config.key("stash")) {
            let now = Draft { text: text.into(), pastes: std::mem::take(&mut p.pastes), images: std::mem::take(&mut p.images), quotes: std::mem::take(&mut p.quotes), marks: std::mem::take(&mut p.marks) };
            let back = self.stashes.remove(here).unwrap_or_default();
            if !now.is_empty() {
                self.stashes.insert(here.into(), now);
            }
            // the words an undo brings back would name pastes that are stashed away
            ui.set_input(p.input, &back.text);
            (p.pastes, p.images, p.quotes, p.marks) = (back.pastes, back.images, back.quotes, back.marks);
        }
        if blocked.is_none() && p.outside.is_none() && shortcut(ui, self.config.key("editor")) {
            match Outside::open(text, p.input, self.repos.demo.is_some(), ui.time) {
                Ok(o) => p.outside = Some(o),
                Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
            }
        }
        let folder = agent.map(|a| a.folder.clone()).or(self.config.folder.clone()).unwrap_or_default();
        if !self.commands.contains_key(&folder) {
            self.want = Some(folder.clone());
        }
        let commands = self.commands.get(&folder).filter(|l| !l.is_empty()).unwrap_or(&self.latest_commands);
        let mut found = if blocked.is_some() || sub.is_some() { Vec::new() } else { matches(commands, text) };
        let known = |q: &str| crate::agents::slash::NATIVE.iter().map(|n| n.0).chain(commands.iter().map(|c| c.0.as_str())).any(|n| n == q);
        let unknown = blocked.is_none() && sub.is_none() && found.is_empty() && text.strip_prefix('/').is_some_and(|q| !q.is_empty() && !q.contains(char::is_whitespace) && !known(q));
        let token = text.rfind(char::is_whitespace).map_or(0, |i| i + 1);
        let at = text[token..].strip_prefix('@').filter(|_| blocked.is_none() && found.is_empty());
        let pings = sub.is_none() && text[..token].split_whitespace().all(|w| w.starts_with('@'));
        if let Some(q) = at {
            let asks = if pings { crate::ping::menu(q, &self.config) } else { Vec::new() };
            let files = self.files.entry(folder.clone()).or_insert_with(|| if folder.as_os_str().is_empty() { Vec::new() } else { walk(&folder) });
            found = agent.filter(|_| token == 0).map_or(Vec::new(), |a| crate::agents::relay::menu(v.store, a, q));
            found.extend(asks);
            found.extend(fuzzy(files, q).into_iter().filter(|f| f[1..] != *q));
        }
        if let Some(g) = ghost.filter(|_| found.is_empty() && (ui.key(NamedKey::Tab) || ui.key(NamedKey::ArrowRight))) {
            ui.edit_input(p.input, g);
        }
        let tab = !found.is_empty() && ui.key(NamedKey::Tab);
        let recalled = p.recall.filter(|&i| self.prompts.get(i).is_some_and(|old| old == text));
        if found.is_empty() && blocked.is_none() && (text.is_empty() || recalled.is_some()) && ui.key(NamedKey::ArrowUp) {
            if let Some(a) = agent.filter(|_| recalled.is_none()) {
                let mut said: Vec<String> = a.messages.iter().filter(|m| m.typed() && !self.prompts.contains(&m.text)).map(|m| m.text.clone()).collect();
                said.dedup();
                self.prompts.splice(0..0, said);
                let over = self.prompts.len().saturating_sub(PROMPTS);
                self.prompts.drain(..over);
            }
            let at = recalled.unwrap_or(self.prompts.len());
            if at > 0 {
                p.recall = Some(at - 1);
                ui.set_input(p.input, &self.prompts[at - 1]);
            }
        } else if blocked.is_none() && !ui.vim_normal(p.input) && shortcut(ui, "Ctrl+R") {
            if recalled.is_none() {
                p.search = text.trim().to_lowercase();
            }
            let before = recalled.unwrap_or(self.prompts.len());
            match self.prompts[..before].iter().rposition(|old| old.to_lowercase().contains(&p.search)) {
                Some(i) => {
                    p.recall = Some(i);
                    ui.set_input(p.input, &self.prompts[i]);
                }
                None => self.notice = Some(format!("No earlier prompt contains \"{}\"", p.search)),
            }
        } else if let Some(i) = recalled.filter(|_| ui.key(NamedKey::ArrowDown)) {
            p.recall = (i + 1 < self.prompts.len()).then_some(i + 1);
            ui.set_input(p.input, p.recall.map_or("", |i| self.prompts[i].as_str()));
        }
        let below = ui.menu_rows(outer).1 >= super::super::MENU_FLOOR;
        let tall = Rect { y: outer.y, h: outer.h, ..rect };
        let anchor = if below { tall } else { Rect { y: crown, h: outer.y + outer.h - crown, ..rect } };
        if !found.is_empty() {
            self.complete.closing = false;
            let picked = ui.menu(&mut self.complete, anchor, !below, rect.w, &found);
            if let Some(i) = picked.or(tab.then_some(self.complete.sel)) {
                let keep = if at.is_some() { &text[..token] } else { "" };
                ui.set_input(p.input, &format!("{keep}{} ", found[i].split('\t').next().unwrap_or_default()));
            }
            self.shown = found;
        } else {
            if unknown {
                (self.complete, self.shown) = (Menu::default(), Vec::new());
                let h = ui.px(ROW_HEAD);
                let r = Rect::new(rect.x, outer.y - ui.px(8.0) - h, rect.w, h);
                ui.popup(r, ui.px(ROUND_CARD), 1.0);
                ui.occlude(r);
                ui.text_in("No commands match", Rect { x: r.x + ui.px(16.0), ..r }, ui.px(13.0), DIM, Font::Text, None);
                ui.describe("no-commands", Role::Label, "No commands match", r);
            }
            if !self.shown.is_empty() {
                self.complete.closing = true;
                ui.menu(&mut self.complete, anchor, !below, rect.w, &self.shown);
                if self.complete.done() {
                    (self.complete, self.shown) = (Menu::default(), Vec::new());
                }
            }
        }
        let comment = p.comment_on.clone().filter(|_| !text.trim().is_empty() && !ui.input.mods.shift_key());
        let resend = p.editing.as_ref().filter(|_| blocked.is_none() && sub.is_none() && !ui.input.mods.shift_key() && !(text.trim().is_empty() && p.bare())).map(|e| (e.0.clone(), e.2));
        let (mut sent, noted) = (false, !p.marks.is_empty());
        if asking {
        } else if ui.vim_escape(p.input, self.config.vim && blocked.is_none()) {
        } else if p.editing.is_some() && ui.key(NamedKey::Escape) {
            let draft = p.editing.take().map(|e| e.1).unwrap_or_default();
            p.put(ui, draft);
        } else if let Some(((at, anchor), a)) = resend.zip(agent).filter(|_| ui.key(NamedKey::Enter)) {
            self.rewind_menu = Some((a.id.clone(), at, anchor, Menu { right: true, ..Menu::default() }, Some(crate::marks::join(&quote::lead(&p.quotes, &crate::agents::relay::real(&attach(draft::unfold(text.trim(), &p.pastes).trim(), &p.images, &folder))), &p.marks, &folder)), None));
        } else if p.comment_on.is_some() && ui.key(NamedKey::Escape) {
            p.comment_on = None;
        } else if let Some((path, line, sign)) = comment.filter(|_| ui.key(NamedKey::Enter)) {
            let id = agent.map_or(String::new(), |a| a.id.clone());
            self.notes.entry(id).or_default().push(inspect::Note { path, line, sign, text: crate::agents::relay::real(text.trim()) });
            inspect::save_notes(&self.notes);
            ui.set_input(p.input, "");
            p.comment_on = None;
        } else if zoomed && self.zoom.as_ref().is_some_and(|z| !z.leaving) && ui.key(NamedKey::Escape) {
            self.toggle_zoom();
        } else if shared_box && self.compose && !(p.slotted && text.is_empty() && p.bare()) && ui.key(NamedKey::Escape) {
            self.compose = false;
        } else if (!docked || p.slotted) && ui.key(NamedKey::Escape) {
            (p.closing, self.open) = (true, false);
        } else if blocked.is_none() && !ui.input.mods.shift_key() && p.images.iter().any(|f| crate::remote::seen(&folder, f).is_none()) && ui.key(NamedKey::Enter) {
            (self.notice_ok, self.notice) = (false, Some("Images on this PC cannot reach an SSH machine: remove them, or copy them there and give the path".into()));
        } else if blocked.is_none() && !ui.input.mods.shift_key() && ui.key(NamedKey::Enter) && !(text.trim().is_empty() && p.bare()) {
            let said = attach(draft::unfold(text.trim(), &p.pastes).trim(), &p.images, &folder);
            let reaches = sub.is_none() && agent.is_some_and(|a| crate::agents::relay::to(v.store, a, &said).is_some());
            let said = if reaches { said } else { crate::agents::relay::real(&said) };
            let memory = said.strip_prefix('#').filter(|m| !m.contains('\n') && !m.starts_with('#')).map(str::trim).filter(|m| !m.is_empty());
            let run = said.strip_prefix('!').map(str::trim).filter(|c| !c.is_empty());
            let command = sub.is_none() && (memory.is_some() || run.is_some() || crate::agents::slash::named(&said));
            let quotes: &[String] = if command { &[] } else { &p.quotes };
            let to = said.split_once(char::is_whitespace).filter(|_| !quotes.is_empty() && agent.is_some_and(|a| crate::agents::relay::to(v.store, a, &said).is_some()));
            let prompt = to.map_or_else(|| quote::lead(quotes, &said), |(name, said)| format!("{name} {}", quote::lead(quotes, said.trim())));
            let whole = if command { prompt.clone() } else { crate::marks::join(&prompt, &p.marks, &folder) };
            sent = match sub {
                Some(s) => crate::agents::relay::send(v.store, &s.id, &whole).is_ok(),
                None => !agent.and_then(|a| crate::agents::relay::to(v.store, a, &whole)).is_some_and(|r| r.is_err()),
            };
            if sent {
                (p.outside, p.pastes, p.images) = (None, Vec::new(), Vec::new());
                if !command {
                    p.quotes.clear();
                }
            }
            let kept = crate::agents::relay::real(&prompt);
            self.prompts.retain(|old| *old != kept);
            if !kept.is_empty() {
                self.prompts.push(kept);
            }
            if self.prompts.len() > PROMPTS {
                self.prompts.remove(0);
            }
            if let Some(file) = crate::config::prompts_path().filter(|_| self.repos.demo.is_none()) {
                _ = file.parent().map(std::fs::create_dir_all);
                _ = std::fs::write(file, serde_json::to_string(&self.prompts).unwrap_or_default());
            }
            p.recall = None;
            if let Some(s) = sub {
                match crate::agents::relay::send(v.store, &s.id, &whole) {
                    Ok((root, said)) => {
                        p.marks.clear();
                        ui.set_input(p.input, "");
                        action = Some(Action::Send(root, said));
                    }
                    Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                }
            } else if memory.is_some_and(|line| self.nova_line(&folder, line)) {
                ui.set_input(p.input, "");
            } else if let Some(line) = memory {
                ui.set_input(p.input, "");
                let file = crate::remote::local(&folder).unwrap_or_default().join("CLAUDE.md");
                let far = crate::remote::local(&folder).is_none().then(|| std::io::Error::other("it is on an SSH machine, so ask the agent to add the line there"));
                let added = far.map_or_else(|| std::fs::OpenOptions::new().create(true).append(true).open(&file).and_then(|mut f| std::io::Write::write_all(&mut f, format!("\n- {line}\n").as_bytes())), Err);
                self.notice_ok = added.is_ok();
                self.notice = Some(match added {
                    Ok(()) => format!("Added to {}", privacy::place(&file)),
                    Err(e) => format!("Could not add to CLAUDE.md: {e}"),
                });
            } else if let Some(id) = agent.map(|a| &a.id).filter(|id| prompt == "/goal" && self.goals.contains_key(*id)) {
                self.edit_goal(ui, p, id);
            } else if agent.is_none() && prompt == "/goal" {
                (self.notice_ok, self.notice) = (false, Some(crate::goal::HOW.into()));
            } else if let Some((name, args)) = crate::agents::slash::native(&prompt).filter(|_| agent.is_some() || crate::goal::asked(&prompt).is_none()) {
                ui.set_input(p.input, "");
                if agent.is_none() {
                    (p.closing, self.open) = (true, false);
                }
                action = Some(Action::Slash(agent.map(|a| a.id.clone()), name.into(), args.into()));
            } else if let Some(command) = run {
                ui.set_input(p.input, "");
                self.run_shell(agent, command, &folder);
            if agent.is_none() {
                    (p.closing, self.open) = (true, false);
                }
            } else if let Some((picks, rest)) = crate::ping::leading(text, &self.config).filter(|_| !reaches && p.lead.is_none()) {
                let words = text.trim();
                let asked = whole.replacen(words[..words.len() - rest.len()].trim_end(), "", 1).trim().to_string();
                if rest.is_empty() && p.bare() {
                    (self.notice_ok, self.notice) = (false, Some(format!("Write what to ask {} after its name", picks[0].name)));
                } else {
                    ui.set_input(p.input, "");
                    if agent.is_none() {
                        (p.closing, p.sent, self.open) = (true, true, false);
                    }
                    action = Some(Action::Ping(agent.map(|a| a.id.clone()), picks, asked));
                }
            } else if let Some(Err(e)) = agent.and_then(|a| crate::agents::relay::to(v.store, a, &whole)) {
                (self.notice_ok, self.notice) = (false, Some(e));
            } else {
                let prompt = agent.and_then(|a| crate::agents::relay::to(v.store, a, &whole)).and_then(Result::ok).map_or(whole, |r| r.1);
                self.noted.append(&mut p.marks);
                self.noted.drain(..self.noted.len().saturating_sub(NOTED));
                match agent {
                    Some(a) if waits || (a.busy() && !ui.input.mods.control_key()) => {
                        ui.set_input(p.input, "");
                        crate::agents::relay::enqueue(self.queued.entry(a.id.clone()).or_default(), &prompt);
                    }
                    Some(a) => {
                        ui.set_input(p.input, "");
                        action = Some(Action::Send(a.id.clone(), prompt));
                    }
                    None => {
                        (p.closing, p.sent, self.open) = (true, true, false);
                        self.unrouted = self.skip_rule.take().is_some_and(|s| crate::workflows::routed(&self.config, crate::workflows::Act::NewChat, &prompt).is_some_and(|r| r.name == s));
                        action = Some(match p.lead.take() {
                            Some(folder) => Action::Lead(folder, prompt),
                            None => Action::Launch(prompt),
                        });
                    }
                }
            }
        } else if text.is_empty() && agent.is_some_and(|a| self.queued.contains_key(&a.id)) && ui.key(NamedKey::Backspace) {
            if let Some(q) = agent.and_then(|a| self.queued.remove(&a.id)) {
                self.unhold(ui, p, &q);
            }
        }
        if let Some(id) = p.aim.as_ref().filter(|_| sent && noted && p.marks.is_empty()) {
            self.previews.page(id).unmark();
        }
        if let Some(back) = (sent && !p.closing && ui.inputs[p.input].text().is_empty()).then(|| self.stashes.remove(here)).flatten() {
            let quotes = std::mem::take(&mut p.quotes).into_iter().chain(back.quotes).collect();
            let marks = std::mem::take(&mut p.marks).into_iter().chain(back.marks).collect();
            p.put(ui, Draft { quotes, marks, ..back });
        }
        action
    }

    fn run_shell(&self, agent: Option<&Agent>, command: &str, folder: &Path) {
        let (done, target, command, dir) = (self.shelled.clone(), agent.map(|a| a.id.clone()), command.to_string(), folder.to_path_buf());
            std::thread::spawn(move || {
                let mut cmd = crate::agents::statusline::shell();
                cmd.arg(&command).current_dir(&dir);
                #[cfg(windows)]
                std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
                let far = crate::remote::split(&dir).is_some();
                let out = if far { crate::remote::output(&dir, &["sh", "-c", &command], None) } else { cmd.output() }.map_or_else(|e| e.to_string(), |o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)));
                let mut out: String = out.trim_end().chars().take(SHELL_CHARS).collect();
                if out.is_empty() {
                    out = "(no output)".into();
                }
                done.lock().unwrap().push((target, format!("I ran `{command}` in the shell:\n```\n{out}\n```")));
            });
    }

    fn diff_tab(&mut self, ui: &mut Ui, p: &mut Panel, a: &Agent, touched: &Touched, view: Rect, focused: bool, slide: f32) {
        let reviewing = self.review.as_ref().is_some_and(|r| a.pending_permission.as_ref().is_some_and(|q| q.request_id == r.request));
        let source = p.diff_source.clone();
        let (mut view, mut git) = (view, None);
        if !reviewing {
            let chips = Rect { x: view.x + slide * ui.px(28.0), h: ui.px(ROW_LIST), ..view };
            self.diff_chips(ui, p, a, chips);
            view = Rect { y: view.y + chips.h + ui.px(S8), h: (view.h - chips.h - ui.px(S8)).max(0.0), ..view };
            if source != DiffSource::Session {
                let (dir, s) = (a.folder.clone(), source.clone());
                let every = Duration::from_secs(if matches!(source, DiffSource::Branches { head: None, .. }) { 5 } else { 60 });
                git = self.git_diffs.get(&(a.folder.clone(), source.clone()), every, move || Arc::new(git::diff(&dir, &s)));
            }
        }
        let mut empty = match (&source, git.as_deref()) {
            (DiffSource::Session, _) => "No edits yet",
            (_, None) => "Loading the diff…",
            (_, Some(Err(e))) => e.as_str(),
            (_, Some(Ok(_))) => "No changes",
        };
        let find_input = self.find_input;
        let pending = self.review.as_ref().filter(|_| reviewing);
        let (files, accepted, area): (Vec<(&str, &[Hunk])>, _, _) = match pending {
            Some(r) => (vec![(r.path.as_str(), r.hunks.as_slice())], Some(r.accepted.as_slice()), view),
            None => {
                let all: Vec<(&str, &[Hunk])> = match git.as_deref() {
                    Some(Ok(files)) => files.iter().map(|f| (f.0.as_str(), f.1.as_slice())).collect(),
                    _ if source == DiffSource::Session => {
                        let mut all: Vec<(&str, &[Hunk])> = touched.diffs.iter().map(|d| (d.path.as_str(), d.hunks.as_slice())).collect();
                        all.sort_by_key(|d| d.0);
                        all
                    }
                    _ => Vec::new(),
                };
                if p.diff_file.as_deref().is_some_and(|f| !all.iter().any(|d| d.0 == f)) {
                    p.diff_file = None;
                }
                let tree_w = (view.w * 0.28).clamp(ui.px(150.0), ui.px(240.0));
                if all.is_empty() || view.w < ui.px(480.0) {
                    (all, None, view)
                } else {
                    let tree = Rect { x: view.x + slide * ui.px(28.0), w: tree_w, ..view };
                    p.finding &= focused;
                    if let Some(file) = find_files(ui, p, find_input, &a.folder, &all, &|f| touched.whose(a, f), tree).filter(|f| *f != p.diff_file) {
                        (p.diff_file, p.scroll, p.file_t) = (file, Scroll::default(), 0.0);
                    }
                    let query = ui.inputs[find_input].text().to_lowercase();
                    let searching = p.finding && !query.trim().is_empty();
                    let shown: Vec<_> = all.into_iter().filter(|d| if searching { finds(&a.folder, d.0, &query) } else { p.diff_file.as_deref().is_none_or(|f| f == d.0) }).collect();
                    if shown.is_empty() {
                        empty = "No files match";
                    }
                    (shown, None, Rect { x: view.x + tree_w + ui.px(S8 + S32), w: view.w - tree_w - ui.px(S8 + S32), ..view })
                }
            }
        };
        // only a session file's newest edit matches the file on disk that fills its folds
        let one = |f: &str| touched.by.get(f).is_none_or(|by| by.len() == 1 && !a.files.contains_key(f));
        let foldable: Vec<bool> = files.iter().enumerate().map(|(i, f)| source != DiffSource::Session || (one(f.0) && (i == 0 || files[i - 1].0 != f.0))).collect();
        let notes = self.notes.get(&a.id).map_or(&[][..], Vec::as_slice);
        if accepted.is_none() {
            let unread: Vec<&str> = files.iter().zip(&foldable).filter(|(f, ok)| **ok && f.0.ends_with(".ipynb") && !p.texts.contains_key(f.0)).map(|(f, _)| f.0).collect();
            for path in unread {
                let lines = git::text(&a.folder, &source, path).map_or_else(Vec::new, |t| t.lines().map(String::from).collect());
                p.texts.insert(path.to_string(), lines);
            }
        }
        ease(&mut p.file_t, 1.0, 10.0, ui.motion_dt());
        let d = inspect::Diffs { files: &files, folder: &a.folder, accepted, split: self.config.diff_split, notes, commenting: p.comment_on.as_ref().map(|c| (c.0.as_str(), c.1, c.2)), unfolded: &p.unfolded, texts: &p.texts, foldable: &foldable, whose: &|f| touched.whose(a, f), empty, slots: None };
        let alpha = ui.alpha;
        ui.alpha *= p.file_t.clamp(0.0, 1.0);
        let picked = inspect::diffs(ui, &d, &mut p.scroll, area, slide * ui.px(28.0) + (1.0 - p.file_t) * ui.px(24.0));
        ui.alpha = alpha;
        match picked {
            Some(inspect::DiffPick::Hunk(k, on)) => {
                if let Some(r) = &mut self.review {
                    r.accepted[k] = on;
                }
            }
            Some(inspect::DiffPick::Line(path, line, sign)) => p.comment_on = Some((path, line, sign)),
            Some(inspect::DiffPick::Unfold(path, start)) => match git::text(&a.folder, &source, &path) {
                Some(text) => {
                    p.texts.insert(path.clone(), text.lines().map(String::from).collect());
                    p.unfolded.insert((path, start));
                }
                None => self.notice = Some("Could not read the file to show those lines".into()),
            },
            Some(inspect::DiffPick::Refold(path, start)) => {
                p.unfolded.remove(&(path, start));
            }
            Some(inspect::DiffPick::Reach(..)) | None => {}
        }
    }

    fn send_comments(&mut self, ui: &mut Ui, a: &Agent, area: Rect, tabs: f32) -> Option<Action> {
        let small = ui.px(13.0);
        let notes = self.notes.get(&a.id).filter(|n| !n.is_empty())?;
        let (label, room) = ui.counted_in(&format!("comments:{}", a.id), [notes.len() as f64], |[n]| format!("Send {}", inspect::plural(n as usize, "comment")));
        let sw = ui.measure(&room, small, Font::Text) + ui.px(S24);
        let send = Rect::new(area.x + area.w - sw, area.y, sw, tabs - ui.px(S8)).intersect(&area);
        ui.fill(send, ui.px(ROUND), ACTION_FILL);
        ui.text_in(&label, Rect { x: send.x + ui.px(S12), ..send }, small, TEXT, Font::Text, Some(area));
        ui.hint(send, "Send the comments to the agent as feedback");
        ui.describe("send-comments", Role::Button, label.clone(), send);
        if !ui.clicked(send) {
            return None;
        }
        let rel = |path: &str| Path::new(path).strip_prefix(&a.folder).map_or(path.to_string(), |r| r.display().to_string());
        let lines: Vec<String> = notes.iter().map(|n| format!("- `{}` {}line {}: {}", rel(&n.path), if n.sign == '-' { "removed " } else { "" }, n.line, n.text)).collect();
        self.notes.remove(&a.id);
        inspect::save_notes(&self.notes);
        Some(Action::Send(a.id.clone(), format!("Review comments on your changes:\n{}\n\nPlease address each one.", lines.join("\n"))))
    }

    fn tab_strip(&mut self, ui: &mut Ui, p: &mut Panel, (names, order, keyed): (&[&str], &[usize], usize), area: Rect, tabs: f32, solo: bool) {
        let (Rect { x, y, w: inner_w, .. }, small) = (area, ui.px(13.0));
        let mut spans = vec![Rect::default(); order.len()];
        let mut tx = x;
        let widths: Vec<f32> = order.iter().map(|&i| ui.measure(names[i], small, Font::Text)).collect();
        let (count, words) = (order.len() as f32, widths.iter().sum::<f32>());
        let room = inner_w - ui.px(2.0) * (count - 1.0);
        let pad = ((room - words) / count).clamp(ui.px(S8), ui.px(S24));
        let fit = (room / (words + pad * count)).min(1.0);
        for (span, w) in spans.iter_mut().zip(&widths) {
            *span = Rect::new(tx, y, ((w + pad) * fit).floor(), tabs - ui.px(S8));
            tx += span.w + ui.px(2.0);
        }
        let track = Rect::new(x, y, tx - x - ui.px(2.0), tabs - ui.px(S8));
        ui.fill(track.intersect(&area), ui.px(ROUND), HOVER);
        if !solo {
            tab_mark(ui, stretched(&spans, p.tab_pos), area);
        }
        for (at, (span, &i)) in spans.into_iter().zip(order).enumerate() {
            let name = names[i];
            let r = span.intersect(&area);
            let hit = Rect { h: span.h.max(ui.px(ROW_LIST)), ..span }.intersect(&area);
            let near = if solo { 0.0 } else { covered(p.tab_pos, at) };
            if ui.clicked(hit) && (solo || i != p.tab) {
                (p.tab, p.scroll, p.turned) = (i, Scroll::default(), true);
            }
            let node = ui.access.len();
            let said = TAB_KEYS.get(i).filter(|_| i < keyed).map_or(name.to_string(), |k| format!("{name}, {}", self.config.key(k)));
            ui.describe(format!("tab:{i}"), Role::Tab, said, hit);
            ui.access[node].value = (i == p.tab && !solo).then(|| "selected".into());
            let shown = if fit < 1.0 { ui.fit(name, small, Font::Text, span.w - pad * fit) } else { name.to_string() };
            ui.text_in(&shown, Rect { x: span.x + (pad * fit * 0.5).round(), ..r }, small, blend(DIM, TEXT, near), Font::Text, Some(area));
            if shown != name {
                ui.hint(hit, name);
            }
        }
    }

    pub(super) fn strip(&mut self, ui: &mut Ui, p: &mut Panel, row: Rect, chips: &[(usize, usize, usize)], here: &str) -> Option<Action> {
        let small = ui.px(12.0);
        let mut tx = row.x;
        let mut action = None;
        if let Some(q) = self.queued.get(here).cloned() {
            let said = crate::agents::relay::queued(&q, crate::agents::relay::shown, " ").lines().map(|l| l.strip_prefix('>').map_or(l, str::trim_start)).collect::<Vec<_>>().join(" ");
            let reading = self.reading.contains(here);
            let until = if reading { "Held until this long chat is read" } else { "Held until this turn ends" };
            let buttons = [("Edit", "Edit: put the held message back in the box; Enter holds it again"), ("Send now", "Send now: the agent reads it at its next step")];
            let buttons = &buttons[..if reading { 1 } else { 2 }];
            let room = buttons.iter().map(|b| ui.measure(b.0, small, Font::Label) + ui.px(S16 + 2.0)).sum::<f32>();
            let label = ui.fit(&format!("{until}: {said}"), small, Font::Text, (row.w * 0.7 - room).max(ui.px(60.0)));
            let r = Rect { x: tx, w: ui.measure(&label, small, Font::Text) + ui.px(S24) + room, ..row };
            ui.fill(r, ui.px(ROUND), super::super::KEY);
            ui.text_in(&label, Rect { x: r.x + ui.px(S12), ..r }, small, DIM, Font::Text, None);
            ui.describe("held", Role::Label, format!("{until}: {said}"), r);
            let mut bx = r.x + ui.px(S12) + ui.measure(&label, small, Font::Text) + ui.px(S8);
            for &(word, about) in buttons {
                let b = Rect { x: bx, w: ui.measure(word, small, Font::Label) + ui.px(16.0), ..row };
                bx += b.w + ui.px(2.0);
                if word == "Send now" {
                    ui.fill(b, ui.px(ROUND), ACTION_FILL);
                }
                let hit = ui.button(b);
                ui.text_in(word, Rect { x: b.x + ui.px(8.0), ..b }, small, TEXT, Font::Label, None);
                ui.hint(b, about);
                ui.describe(format!("held:{word}"), Role::Button, about, b);
                if hit && word == "Edit" {
                    self.queued.remove(here);
                    self.unhold(ui, p, &q);
                } else if hit {
                    let (first, rest) = crate::agents::relay::dequeue(&q);
                    action = Some(Action::Send(here.to_string(), first.to_string()));
                    if rest.is_empty() {
                        self.queued.remove(here);
                    } else {
                        self.queued.insert(here.to_string(), rest.to_string());
                    }
                }
            }
            tx += r.w + ui.px(S8);
        }
        if p.outside.is_some() {
            let said = "Editing in your editor";
            let r = Rect { x: tx, w: ui.measure(said, small, Font::Text), ..row };
            ui.text_in(said, r, small, DIM, Font::Text, None);
            ui.describe("outside", Role::Label, "Editing in your editor; saving the file there brings the text back", r);
            tx += r.w + ui.px(S8);
            let mut done = None;
            for (finish, word, about) in [(true, "Done", "Done: take the text from your editor and stop watching"), (false, "Cancel", "Cancel: put back the text from before and stop watching")] {
                let r = Rect { x: tx, w: ui.measure(word, small, Font::Label) + ui.px(16.0), ..row };
                tx += r.w + ui.px(2.0);
                if ui.button(r) {
                    done = Some(finish);
                }
                ui.text_in(word, Rect { x: r.x + ui.px(8.0), ..r }, small, TEXT, Font::Label, None);
                ui.describe(format!("outside:{word}"), Role::Button, about, r);
            }
            if let Some(finish) = done {
                let back = p.outside.take().and_then(|o| if finish { o.read() } else { Some(o.before.clone()) });
                if let Some(t) = back {
                    ui.edit_input(p.input, &t);
                }
            }
            tx += ui.px(10.0);
        }
        let text = ui.inputs[p.input].text();
        let mut change = None;
        // shortcut: chips past the row's end are not drawn (Backspace still removes them), scroll the row if people paste that many
        for (n, &(s, e, i)) in chips.iter().enumerate() {
            let lines = p.pastes[i].lines().count();
            let label = format!("Pasted text · {lines} {}", if lines == 1 { "line" } else { "lines" });
            let r = Rect { x: tx, w: ui.measure(&label, small, Font::Text) + ui.px(64.0), ..row };
            tx += r.w + ui.px(S8);
            if r.x + r.w > row.x + row.w {
                break;
            }
            ui.fill(r, ui.px(ROUND), super::super::KEY);
            ui.text_in(&label, Rect { x: r.x + ui.px(S12), ..r }, small, TEXT, Font::Text, None);
            ui.describe(format!("paste:{n}"), Role::Label, label.clone(), r);
            for (k, icon, tip, put) in [(1.0, CHEVRON_DOWN, "Expand into the text", p.pastes[i].as_str()), (0.0, CROSS, "Remove this paste", "")] {
                let b = Rect { x: r.x + r.w - ui.px(26.0) - k * ui.px(24.0), w: ui.px(24.0), ..r };
                if ui.button(b) {
                    change = Some(format!("{}{put}{}", &text[..s], &text[e..]));
                }
                let w = ui.measure(icon, small, Font::Icon);
                ui.text_in(icon, Rect { x: b.x + (b.w - w) * 0.5, ..b }, small, DIM, Font::Icon, None);
                ui.hint(b, tip);
                ui.describe(format!("paste:{n}:{k}"), Role::Button, format!("{tip}: {label}"), b);
            }
        }
        if let Some(t) = change {
            ui.edit_input(p.input, &t);
        }
        if let Some(d) = self.stashes.get(here) {
            let key = self.config.key("stash");
            let said = "1 stashed draft";
            let w = ui.measure(said, small, Font::Text);
            let r = Rect { x: row.x + row.w - w, w, ..row };
            ui.text_in(said, r, small, DIM, Font::Text, None);
            ui.hint(r, &format!("{}. {key} brings it back, or it comes back after you send", inspect::short(&d.text.replace('\n', " "), 60)));
            ui.describe("stashed", Role::Label, format!("1 stashed draft, {key} brings it back"), r);
        }
        action
    }

    pub(super) fn header_buttons(&self, ui: &mut Ui, p: &mut Panel, row: Rect, focused: bool, noun: &str, body: &str) -> Rect {
        let small = ui.px(13.0);
        let cross = |ui: &mut Ui, r: Rect| {
            let w = ui.measure(CROSS, ui.px(10.0), Font::Icon);
            ui.text_in(CROSS, Rect { x: (r.x + (r.w - w) * 0.5).round(), ..r }, ui.px(10.0), DIM, Font::Icon, None);
            ui.hint(r, &format!("Close this {noun} ({})", self.config.key("close")));
        };
        let chevron = Rect::new(row.x + row.w - ui.px(22.0), row.y + ui.px(4.0), ui.px(30.0), row.h - ui.px(8.0));
        let shut = chevron;
        let chevron = if p.card() && p.dock_t < 1.0 { Rect { x: chevron.x - ui.px(32.0), ..chevron } } else { chevron };
        let pin = Rect { x: chevron.x - ui.px(32.0), ..chevron };
        let pin_key = self.config.key("pin");
        if p.dock_t >= 1.0 {
            if ui.button(chevron) {
                p.closing = true;
            }
            cross(ui, chevron);
            ui.describe(body, Role::Button, format!("Close this {noun}"), chevron);
            return Rect { x: chevron.x + ui.px(4.0), ..chevron };
        }
        if ui.button(pin) | (focused && shortcut(ui, pin_key)) {
            p.pinned = !p.pinned;
        }
        let (verb, long) = if p.pinned { ("Unpin", format!("Unpin this {noun}")) } else { ("Pin", format!("Pin this {noun} so it stays open")) };
        ui.hint(pin, &format!("{verb} {noun} ({pin_key})"));
        let node = ui.access.len();
        ui.describe("pin", Role::Button, format!("{long}, {pin_key}"), pin);
        ui.access[node].value = p.pinned.then(|| "pinned".into());
        ui.pin(&format!("pin:{}", p.aim.as_deref().unwrap_or(body)), p.pinned, pin, small);
        let fold_key = self.config.key("fold");
        if ui.button(chevron) | (focused && shortcut(ui, fold_key)) {
            p.expanded = !p.expanded;
        }
        let fold = if p.expanded { "Hide" } else { "Show" };
        ui.describe(body, Role::Button, format!("{fold} {body}, {fold_key}"), chevron);
        ui.hint(chevron, &format!("{fold} {body} ({fold_key})"));
        let key = format!("fold:{}", p.aim.as_deref().unwrap_or(body));
        ui.morph(&key, (CHEVRON_UP, DIM), (CHEVRON_DOWN, DIM), p.expanded, chevron, small);
        if p.card() {
            p.closing |= ui.button(shut);
            cross(ui, shut);
            ui.describe("card-close", Role::Button, format!("Close this {noun}, {}", self.config.key("close")), shut);
        }
        pin
    }
}
