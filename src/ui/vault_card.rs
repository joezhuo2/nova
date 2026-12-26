use super::source_card::since;
use super::*;
use crate::ui::{ADD_BG, ADDED, AMBER, DEL_BG, REMOVED};
use crate::vault::{self, Kind, Place, Proposal};

pub(super) const BOOK: &str = LOG;
pub(super) const NO_FOLDER: &str = "No notes folder yet. Choose a folder of Markdown files, such as an Obsidian vault, and search and read it here. Your agents can then use it too";
pub(super) const DEMO: &str = "The demo reads no notes. In Nova, a folder of Markdown files you choose in Settings shows up here";
const PICK: &str = "Pick a note on the left to read or edit it here";
const SLOW: f32 = 0.3;

#[derive(Default)]
pub(super) struct Card {
    pub(super) root: Option<PathBuf>,
    pub(super) open: Option<String>,
    asked: Option<String>,
    scroll: Scroll,
    editing: Option<(String, PathBuf)>,
    chip: Option<usize>,
    since: f32,
}

enum Did {
    Hit(usize),
    Proposal(String),
}

fn named(kind: Kind) -> &'static str {
    match kind {
        Kind::New => "New note",
        Kind::Add => "Addition",
        Kind::Change => "Change",
        Kind::Outdated => "Looks outdated",
    }
}

pub(super) fn title(path: &str) -> (&str, &str) {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    (name.get(..name.len().saturating_sub(3)).unwrap_or(name), dir)
}

pub(super) const KEPT: &str = "Your changes are kept in the proposed note";

fn drafts() -> Option<PathBuf> {
    if cfg!(test) { Some(std::env::temp_dir().join(format!("nova-notes-drafts-{}", std::process::id()))) } else { crate::config::dir().map(|d| d.join("notes-drafts")) }
}

fn failure(ui: &mut Ui, text: &str, at: Rect, clip: Rect) -> bool {
    let (size, small, bar, gap) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(S8));
    let h = ui.wrapped_height(text, size, at.w);
    ui.wrapped(text, Vec2::new(at.x, at.y), size, RED, Font::Text, at.w, Some(clip));
    ui.describe("notes-failed", Role::Label, text, Rect { h, ..at }.intersect(&clip));
    let wide = ui.measure("Choose again", small, Font::Text) + ui.px(S16);
    let c = word_chip(ui, "Choose again", at.x + wide, Rect::new(at.x, at.y + h + gap, at.w, bar), clip);
    ui.describe("notes-choose", Role::Button, "Choose the notes folder again", c);
    ui.clicked(c)
}

pub(super) struct Entry<'a> {
    pub(super) key: String,
    pub(super) text: &'a str,
    pub(super) side: &'a str,
    pub(super) about: &'a str,
    pub(super) tip: String,
    pub(super) lit: bool,
    pub(super) open: bool,
}

pub(super) fn entry(ui: &mut Ui, at: Rect, list: Rect, e: Entry) -> bool {
    let (size, small) = (ui.px(13.0), ui.px(12.0));
    let shown = at.intersect(&list);
    if e.open {
        ui.fill(shown, ui.px(ROUND), SELECTED);
    } else if ui.hovered(shown) || e.lit {
        ui.fill(shown, ui.px(ROUND), HOVER);
    }
    let (x, w) = (at.x + ui.px(S8), at.w - ui.px(S16));
    let top = at.y + ((at.h - ui.px(37.0)) * 0.5).round();
    let (first, second) = (Rect::new(x, top, w, ui.px(20.0)), Rect::new(x, top + ui.px(19.0), w, ui.px(18.0)));
    let side = ui.fit(e.side, small, Font::Text, w * 0.4);
    let sw = ui.measure(&side, small, Font::Text);
    ui.text_in(&side, Rect { x: x + w - sw, w: sw, ..first }, small, DIM, Font::Text, Some(list));
    let text = ui.fit(e.text, size, Font::Text, (w - sw - ui.px(S12)).max(0.0));
    ui.text_in(&text, first, size, TEXT, Font::Text, Some(list));
    let about = ui.fit(e.about, small, Font::Text, w);
    ui.text_in(&about, second, small, DIM, Font::Text, Some(list));
    ui.hint_row(shown, shown, &e.tip);
    ui.describe(e.key, Role::Button, [e.text, e.side, e.about].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "), shown);
    ui.clicked(shown)
}

impl Shell {
    pub fn toggle_vault(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.vault && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { vault: true, ..Panel::default() });
        self.notes_again();
    }

    fn notes_again(&mut self) {
        self.vault_view.asked = None;
        self.sky.stale = true;
        let mut hub = vault::lock(&self.vault);
        (hub.found.asked, hub.look) = (None, None);
    }

    pub(super) fn vault_news(&mut self) {
        let said = std::mem::take(&mut vault::lock(&self.vault).said);
        if let Some((ok, text)) = said.into_iter().next_back() {
            (self.notice_ok, self.notice) = (ok, Some(text));
            self.notes_again();
        }
    }

    pub(super) fn vault_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        let demo = self.repos.demo.is_some();
        let places = if demo { Vec::new() } else { self.config.notes_places() };
        let waiting = vault::lock(&self.vault).waiting.clone();
        let (size, small, bar, row, gap) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(ROW + 18.0), ui.px(S8));
        if places.is_empty() && waiting.is_empty() {
            let view = ui.well(area);
            let (text, w) = (if demo { DEMO } else { NO_FOLDER }, (view.w - gap * 2.0).min(ui.px(CONTENT_W)));
            let h = ui.wrapped_height(text, size, w);
            ui.wrapped(text, Vec2::new(view.x + gap, view.y + gap), size, DIM, Font::Text, w, Some(view));
            ui.describe("notes-none", Role::Label, text, Rect::new(view.x + gap, view.y + gap, w, h));
            p.scroll.content = h + bar + gap * 3.0;
            if demo {
                return None;
            }
            let at = Rect::new(view.x + gap, view.y + h + gap * 2.0, view.w, bar);
            let wide = ui.measure("Choose a folder", small, Font::Text) + ui.px(S16);
            let c = word_chip(ui, "Choose a folder", at.x + wide, at, view);
            ui.describe("notes-choose", Role::Button, "Choose a folder", c);
            return (ui.clicked(c) || (focused && ui.key(NamedKey::Enter))).then_some(Action::NotesFolder(None));
        }
        if self.vault_view.open.as_ref().is_some_and(|id| !waiting.iter().any(|w| w.id == *id)) {
            self.vault_view.open = None;
        }
        let place = places.iter().find(|x| Some(&x.root) == self.vault_view.root.as_ref()).or(places.first()).cloned();
        let query = ui.inputs[self.vault_input].text().trim().to_string();
        let found = {
            let mut hub = vault::lock(&self.vault);
            let want = place.clone().map(|x| (x, query.clone()));
            if want.is_some() && hub.found.asked != want {
                hub.found.asked = None;
            }
            hub.found.clone()
        };
        if let Some(x) = place.clone().filter(|_| found.asked.is_none()) {
            if !found.busy {
                self.vault_view.since = ui.time;
            }
            vault::find(&self.vault, |h| &mut h.found, x, crate::privacy::mask(), query.clone());
        }
        let busy = found.asked.is_none() || found.busy;
        ui.breathing |= busy && place.is_some();
        let hits = if found.shown.as_ref().map(|s| &s.0) == place.as_ref() { found.hits.clone() } else { Arc::default() };
        let reading = p.file.is_some() || self.vault_view.open.is_some();
        let narrow = area.w < ui.px(500.0);
        let list_w = match (narrow, reading) {
            (true, true) => 0.0,
            (true, false) => area.w,
            _ => (area.w * 0.4).clamp(ui.px(220.0), ui.px(360.0)),
        };
        let (mut did, mut action) = (None, None);
        if list_w > 0.0 {
            let view = ui.well(Rect { w: list_w, ..area });
            let free = focused && p.menu.is_none() && !p.file.as_ref().is_some_and(|f| f.focus && !f.locked);
            if free && !query.is_empty() && ui.key(NamedKey::Escape) {
                ui.set_input(self.vault_input, "");
            }
            let asked = query.to_lowercase();
            let waiting: Vec<&Proposal> = waiting.iter().filter(|w| {
                let text = [&w.path, &w.heading, &w.why, &w.text].map(|t| t.to_lowercase()).join("\n");
                asked.split_whitespace().all(|word| text.contains(word))
            }).collect();
            let failed = found.failed.as_ref().filter(|_| narrow && !busy);
            let total = waiting.len() + hits.len();
            let step = if free { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
            if step != 0 && total > 0 {
                p.row = Some(p.row.map_or(0, |r| (r as i32 + step).clamp(0, total as i32 - 1) as usize));
            }
            let enter = free && self.vault_view.chip.is_none() && p.row.is_some() && ui.key(NamedKey::Enter);
            let top = Rect { h: bar, ..view };
            let mut field = top;
            if let Some(x) = place.as_ref().filter(|_| places.len() > 1) {
                let name = crate::privacy::dir(&x.root);
                let name = ui.fit(&name, small, Font::Text, view.w * 0.35);
                let c = choice_chip(ui, &name, top, top, view);
                ui.hint(c, &format!("Which notes to search: {}", crate::privacy::place(&x.root)));
                ui.describe("notes-place", Role::ComboBox, "Notes folder", c);
                field.w = c.x - gap - field.x;
                if ui.clicked(c) && p.menu.is_none() {
                    let sel = places.iter().position(|q| q == x).unwrap_or(0);
                    p.menu = Some((0, c, Menu { sel, right: true, ..Menu::default() }));
                } else if let Some(m) = &mut p.menu {
                    m.1 = c;
                }
            }
            let back = Rect { y: field.y + ui.px(2.0), h: field.h - ui.px(S4), ..field };
            ui.fill(back, ui.px(ROUND), super::super::KEY);
            let inner = Rect { x: back.x + gap, w: back.w - gap * 2.0, ..back };
            connector_field(ui, self.vault_input, (inner, back, back), free, "Search your notes", ("notes-search", "Search your notes"));
            let list = Rect { y: view.y + bar + ui.px(S4), h: (view.h - bar - ui.px(S4)).max(0.0), ..view };
            let head = ui.px(S24);
            let asks = if waiting.is_empty() { 0.0 } else { head + row * waiting.len() as f32 + gap };
            let content = asks + head + row * hits.len() as f32 + failed.map_or(0.0, |e| ui.wrapped_height(e, size, view.w - gap * 2.0) + gap + bar);
            if let Some(r) = p.row.filter(|_| step != 0) {
                let y = if r < waiting.len() { head + row * r as f32 } else { asks + head + row * (r - waiting.len()) as f32 };
                p.scroll.target = p.scroll.target.min(y - if r == 0 { head } else { 0.0 }).max(y + row - list.h);
            }
            let y0 = ui.scroll_top(&mut p.scroll, list, content);
            let label = |ui: &mut Ui, key: &str, text: &str, y: f32, tone| {
                let at = Rect::new(list.x + gap, y, list.w - gap * 2.0, head);
                if at.intersect(&list).h >= 1.0 {
                    let fitted = ui.fit(text, small, Font::Text, at.w);
                    ui.text_in(&fitted, at, small, tone, Font::Text, Some(list));
                    if fitted != text {
                        ui.hint(at.intersect(&list), text);
                    }
                    ui.describe(key, Role::Label, text, at.intersect(&list));
                }
            };
            if !waiting.is_empty() {
                label(ui, "notes-proposed", "Proposed by agents", y0, DIM);
            }
            let now = crate::context::now();
            for (i, w) in waiting.iter().enumerate() {
                let at = Rect::new(list.x, y0 + head + row * i as f32, list.w, row);
                if at.intersect(&list).h < 1.0 {
                    continue;
                }
                let e = Entry { key: format!("notes-proposal:{i}"), text: title(&w.path).0, side: named(w.kind), about: &w.why, tip: format!("{}\nFrom {}, {}", w.path, w.by, since(now, w.at)), lit: focused && p.row == Some(i), open: self.vault_view.open.as_ref() == Some(&w.id) && p.file.is_none() };
                if entry(ui, at, list, e) || (enter && p.row == Some(i)) {
                    (did, p.row) = (Some(Did::Proposal(w.id.clone())), Some(i));
                }
            }
            let said = match (&found.failed, hits.len()) {
                _ if place.is_none() => "No notes folder is chosen".into(),
                _ if busy && ui.time - self.vault_view.since > SLOW => "Reading your notes…".to_string(),
                (Some(_), _) => String::new(),
                (_, 0) if busy => String::new(),
                (_, 0) if query.is_empty() => "No Markdown files in this folder".into(),
                (_, 0) => "No note matches".into(),
                (_, n) => {
                    let left = if found.left > 0 { format!(", {} too large or not plain text", found.left) } else { String::new() };
                    format!("{}{left}", inspect::plural(n, if query.is_empty() { "note" } else { "match" }).replace("matchs", "matches"))
                }
            };
            if let Some(e) = failed {
                if failure(ui, e, Rect { x: list.x + gap, y: y0 + asks, w: list.w - gap * 2.0, ..list }, list) {
                    action = Some(self.vault_again(place.as_ref()));
                }
            } else {
                label(ui, "notes-found", &said, y0 + asks, DIM);
            }
            let from = y0 + asks + head;
            let first = ((list.y - from) / row).floor().max(0.0) as usize;
            let last = (((list.y + list.h - from) / row).ceil().max(0.0) as usize).min(hits.len());
            for i in first..last {
                let h = &hits[i];
                let (name, dir) = title(&h.path);
                let under = h.heading.rsplit(" > ").next().unwrap_or_default();
                let text = if under.is_empty() || under == name { name.to_string() } else { format!("{name} \u{203A} {under}") };
                let k = waiting.len() + i;
                let shut = self.vault_view.open.is_none() || p.file.is_some();
                let open = shut && p.file.as_ref().zip(place.as_ref()).is_some_and(|(f, x)| f.path == x.root.join(&h.path)) && p.row.is_none_or(|r| r == k);
                let tip = if h.heading.is_empty() { h.path.clone() } else { format!("{}\n{}", h.path, h.heading) };
                let e = Entry { key: format!("notes-hit:{i}"), text: &text, side: dir, about: &h.text, tip, lit: focused && p.row == Some(k), open };
                if entry(ui, Rect::new(list.x, from + row * i as f32, list.w, row), list, e) || (enter && p.row == Some(k)) {
                    (did, p.row) = (Some(Did::Hit(i)), Some(k));
                }
            }
            ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
        }
        if let Some((c, anchor, mut menu)) = p.menu.take() {
            let names: Vec<String> = places.iter().map(|x| format!("{}\t{}", crate::privacy::dir(&x.root), crate::privacy::place(&x.root))).collect();
            let picked = ui.menu(&mut menu, anchor, false, ui.px(280.0), &names);
            menu.closing |= picked.is_some() || !focused || ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor);
            if let Some(x) = picked.and_then(|k| places.get(k)) {
                (self.vault_view.root, p.row, p.scroll) = (Some(x.root.clone()), None, Scroll::default());
            }
            if !menu.done() {
                p.menu = Some((c, anchor, menu));
            }
        }
        match did {
            Some(Did::Hit(i)) => {
                if let Some(x) = &place {
                    let path = hits[i].path.split('/').fold(x.root.clone(), |d, n| d.join(n));
                    self.vault_view.open = None;
                    self.memory_show(ui, p, Some((path, false)));
                    p.file.iter_mut().for_each(|f| f.at = Some(hits[i].line).filter(|l| *l > 1));
                }
            }
            Some(Did::Proposal(id)) => {
                self.memory_show(ui, p, None);
                (self.vault_view.open, self.vault_view.chip, self.vault_view.scroll) = (Some(id), None, Scroll::default());
            }
            None => {}
        }
        if reading {
            p.scroll.content = p.scroll.content.max(ui.px(440.0));
        }
        let space = if list_w > 0.0 { ui.px(S8 + S32) } else { 0.0 };
        let side = Rect { x: area.x + list_w + space, w: area.w - list_w - space, ..area };
        if side.w < ui.px(40.0) {
            return action;
        }
        if p.file.is_some() {
            self.vault_file(ui, p, side, focused);
        } else if let Some(w) = self.vault_view.open.as_ref().and_then(|id| waiting.iter().find(|w| w.id == *id)) {
            let own = self.config.notes_places().into_iter().find(|x| x.root == w.root);
            self.vault_proposal(ui, p, side, focused, w, own.as_ref());
        } else if let Some(e) = found.failed.as_ref().filter(|_| !busy) {
            let view = ui.well(side);
            if failure(ui, e, view, view) {
                action = Some(self.vault_again(place.as_ref()));
            }
        } else {
            let view = ui.well(side);
            if hits.is_empty() && waiting.is_empty() {
                return action;
            }
            let fitted = ui.fit(PICK, size, Font::Text, view.w);
            ui.text_in(&fitted, Rect { h: bar, ..view }, size, DIM, Font::Text, Some(view));
            ui.describe("notes-pick", Role::Label, PICK, Rect { h: bar, ..view });
        }
        action
    }

    pub(super) fn vault_again(&self, place: Option<&Place>) -> Action {
        let global = place.map(|x| &x.root) == self.config.notes_folder.as_ref();
        Action::NotesFolder(self.config.projects.iter().find(|q| !global && q.notes.as_ref() == place.map(|x| &x.root)).map(|q| q.folder.clone()))
    }

    pub(super) fn vault_keep(&mut self, ui: &Ui, f: &editor::FileView) -> bool {
        let id = f.path.file_stem().filter(|_| f.edited && f.path.parent().map(Path::to_path_buf) == drafts()).map(|s| s.to_string_lossy().into_owned());
        let Some(id) = id.filter(|id| vault::lock(&self.vault).waiting.iter().any(|w| w.id == *id)) else { return false };
        let kept = vault::edit(&self.vault, &id, &ui.inputs[f.input].text()).is_ok();
        self.notes_again();
        kept
    }

    fn vault_file(&mut self, ui: &mut Ui, p: &mut Panel, side: Rect, focused: bool) {
        let Some(f) = p.file.as_mut() else { return };
        let editing = self.vault_view.editing.clone().filter(|e| e.1 == f.path);
        let name = |id: &str| vault::lock(&self.vault).waiting.iter().find(|w| w.id == id).map_or(String::new(), |w| w.path.clone());
        let home = std::env::home_dir().unwrap_or_default();
        let own = self.config.notes_places().iter().find_map(|x| f.path.strip_prefix(&x.root).ok().map(Path::to_path_buf));
        let title = match &editing {
            Some((id, _)) => format!("{} (proposed)", name(id)),
            None if own.is_some() => crate::privacy::place(&own.unwrap_or_default()),
            None => f.path.strip_prefix(&home).map_or(crate::privacy::place(&f.path), |r| crate::privacy::place(&Path::new("~").join(r))),
        };
        let event = f.draw(ui, side, &title, focused, self.config.key("save"), self.config.vim, false);
        match event {
            Some(editor::Event::Close) => self.memory_show(ui, p, None),
            Some(editor::Event::Notice(ok, said)) => {
                (self.notice_ok, self.notice) = (ok, Some(said));
                let Some((id, path)) = editing.filter(|_| ok && !p.file.as_ref().is_some_and(|f| f.edited)) else { return self.notes_again() };
                let kept = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| vault::edit(&self.vault, &id, &text));
                (self.notice_ok, self.notice) = match kept {
                    Ok(()) => (true, Some("Changed the proposal. Accept saves it in your notes".into())),
                    Err(e) => (false, Some(e)),
                };
                if self.notice_ok {
                    _ = std::fs::remove_file(&path);
                    self.vault_view.editing = None;
                    self.spare.extend(p.file.take().map(|f| f.input));
                    self.vault_view.open = Some(id);
                }
                self.notes_again();
            }
            None => {}
        }
    }

    fn vault_proposal(&mut self, ui: &mut Ui, p: &mut Panel, side: Rect, focused: bool, w: &Proposal, place: Option<&Place>) {
        let (look, busy) = {
            let hub = vault::lock(&self.vault);
            (hub.look.clone().filter(|l| l.id == w.id), hub.busy.contains(&w.id))
        };
        if look.is_none() && self.vault_view.asked.as_ref() != Some(&w.id) {
            self.vault_view.asked = Some(w.id.clone());
            vault::show(&self.vault, place.cloned(), w.clone());
        }
        let view = ui.well(side);
        let (size, small, bar, gap) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(S8));
        let top = Rect { h: bar, ..view };
        let shut = icon_chip(ui, "notes-shut", CROSS, top.x + top.w, top, view);
        ui.hint(shut, "Close. The proposal keeps waiting");
        ui.describe("notes-shut", Role::Button, "Close the proposal", shut);
        let head = format!("{}: {}", named(w.kind), w.path);
        let fitted = ui.fit(&head, ui.px(14.0), Font::Title, shut.x - gap - top.x);
        ui.text_in(&fitted, top, ui.px(14.0), TEXT, Font::Title, Some(view));
        if fitted != head {
            ui.hint(Rect { w: shut.x - gap - top.x, ..top }, &head);
        }
        ui.describe("notes-head", Role::Heading, &head, top);
        let foot = Rect { y: view.y + view.h - bar, h: bar, ..view };
        let body = Rect { y: top.y + top.h, h: (foot.y - gap - top.y - top.h).max(0.0), ..view };
        let mut lines: Vec<(String, [u8; 4], Option<[f32; 4]>, Font)> = vec![(w.why.clone(), TEXT, None, Font::Text), (format!("From {}, {}", w.by, since(crate::context::now(), w.at)), DIM, None, Font::Text)];
        let mut ready = false;
        match look.as_ref().map(|l| &l.change) {
            None => ui.breathing = true,
            Some(Err(e)) => lines.push((e.clone(), RED, None, Font::Text)),
            Some(Ok(hunks)) => {
                ready = true;
                if look.as_ref().is_some_and(|l| l.stale) {
                    let rest = if hunks.is_empty() { "" } else { ". What follows is against the note as it is now" };
                    lines.push((format!("This note changed on disk after the proposal{rest}"), AMBER, None, Font::Text));
                }
                for h in hunks {
                    if w.kind != Kind::New {
                        lines.push((format!("Line {}", h.line()), DIM, None, Font::Text));
                    }
                    lines.extend(h.lines.iter().map(|l| match l.as_bytes().first() {
                        Some(b'+') => (l.clone(), ADDED, Some(ADD_BG), Font::Text),
                        Some(b'-') => (l.clone(), REMOVED, Some(DEL_BG), Font::Text),
                        _ => (l.clone(), DIM, Some([0.0; 4]), Font::Text),
                    }));
                }
            }
        }
        let wide = body.w - gap * 2.0;
        let heights: Vec<f32> = lines.iter().map(|l| ui.wrapped_height(if l.0.trim().is_empty() { " " } else { &l.0 }, size, wide) + ui.px(S4)).collect();
        let mut y = ui.scroll_top(&mut self.vault_view.scroll, body, heights.iter().sum());
        for (i, ((text, tone, back, font), h)) in lines.iter().zip(&heights).enumerate() {
            let at = Rect::new(body.x, y, body.w, *h);
            y += h;
            let shown = at.intersect(&body);
            if shown.h < 1.0 {
                continue;
            }
            if let Some(c) = back {
                ui.fill(shown, 0.0, *c);
            }
            ui.wrapped(text, Vec2::new(at.x + if back.is_some() { gap } else { 0.0 }, at.y + ui.px(2.0)), size, *tone, *font, wide, Some(body));
            ui.describe(format!("notes-line:{i}"), Role::Label, text.as_str(), shown);
        }
        ui.scroll_cue(self.vault_view.scroll.pos, self.vault_view.scroll.content, body);
        if ui.clicked(shut) {
            (self.vault_view.open, self.vault_view.chip) = (None, None);
            return;
        }
        if busy || look.is_none() {
            ui.loading(if busy { "Saving…" } else { "Reading the note…" }, foot, small, DIM, Some(view));
            return;
        }
        let asked = format!("notes:{}", w.id);
        let sure = self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
        let chips: Vec<(&str, &str)> = match w.kind {
            Kind::Outdated if sure => vec![("Move to recycle bin", "Removes the note from the folder; you can restore it from the recycle bin"), ("Cancel", "Leaves the note and the proposal")],
            Kind::Outdated if ready => vec![("Open note", "Read it and bring it up to date yourself"), ("Keep", "The note stays as it is and this goes away"), ("Delete", "Asks once more, then moves the note to the recycle bin")],
            Kind::Outdated => vec![("Skip", "Drops the proposal; nothing is written")],
            _ if ready => vec![("Accept", "Saves exactly what is shown above"), ("Edit", "Change the proposed text first"), ("Skip", "Drops the proposal; nothing is written")],
            _ if w.text.trim().is_empty() => vec![("Edit", "Write the text to keep"), ("Skip", "Drops the proposal; nothing is written")],
            _ if look.as_ref().is_some_and(|l| !l.there) => vec![("Skip", "Drops the proposal; nothing is written")],
            _ => vec![("Open note", "Read it and make the change yourself"), ("Skip", "Drops the proposal; nothing is written")],
        };
        if focused && ui.key(NamedKey::Tab) {
            self.vault_view.chip = Some(self.vault_view.chip.map_or(0, |c| (c + 1) % chips.len()));
        }
        let pressed = self.vault_view.chip.filter(|_| focused && ui.key(NamedKey::Enter));
        let (mut right, mut word) = (foot.x + foot.w, pressed.and_then(|k| chips.get(k)).map(|c| c.0));
        for (k, (name, tip)) in chips.iter().enumerate().rev() {
            if focused && self.vault_view.chip == Some(k) {
                let w = ui.measure(name, small, Font::Text) + ui.px(S16);
                let ring = Rect::new(right - w, foot.y + ui.px(S4), w, foot.h - ui.px(S8));
                let line = ui.px(2.0);
                ui.fill(Rect::new(ring.x - line, ring.y - line, ring.w + line * 2.0, ring.h + line * 2.0), ui.px(ROUND) + line, SELECTED);
            }
            let c = word_chip(ui, name, right, foot, view);
            ui.hint(c, tip);
            ui.describe(format!("notes-{}", name.to_lowercase().replace(' ', "-")), Role::Button, format!("{name}: {}", w.path), c);
            if ui.clicked(c) {
                word = Some(name);
            }
            right = c.x - gap;
        }
        if sure {
            let text = ui.fit("Delete it?", small, Font::Text, right - foot.x);
            ui.text_in(&text, foot, small, RED, Font::Text, Some(view));
        }
        let Some(word) = word else { return };
        self.vault_view.chip = None;
        match word {
            "Accept" | "Move to recycle bin" => {
                self.removing = None;
                if let (Some(x), Some(l)) = (place, look) {
                    self.vault_accept(x.clone(), w.id.clone(), l.seen);
                }
            }
            "Delete" => self.removing = Some((asked, ui.time)),
            "Cancel" => self.removing = None,
            "Open note" => {
                let path = w.path.split('/').fold(w.root.clone(), |d, n| d.join(n));
                self.memory_show(ui, p, Some((path, false)));
            }
            "Edit" => {
                let Some(dir) = drafts() else { return };
                let path = dir.join(format!("{}.md", w.id));
                let made = p.kept.iter().any(|f| f.path == path) || std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &w.text)).is_ok();
                if !made {
                    return (self.notice_ok, self.notice) = (false, Some("Could not open the proposed text for editing".into()));
                }
                self.vault_view.editing = Some((w.id.clone(), path.clone()));
                self.memory_show(ui, p, Some((path, false)));
                p.file.iter_mut().for_each(|f| f.focus = true);
            }
            _ => {
                (self.notice_ok, self.notice) = match vault::drop_one(&self.vault, &w.id) {
                    Ok(()) => (true, Some(if word == "Keep" { format!("{} stays as it is", w.path) } else { "Skipped; nothing was written".into() })),
                    Err(e) => (false, Some(e)),
                };
                (self.vault_view.open, p.row) = (None, None);
            }
        }
    }

    fn vault_accept(&mut self, place: Place, id: String, seen: String) {
        if !vault::lock(&self.vault).busy.insert(id.clone()) {
            return;
        }
        let hub = self.vault.clone();
        std::thread::spawn(move || {
            let bin = |path: &Path| if cfg!(test) { std::fs::remove_file(path).is_ok() } else { crate::platform::recycle(path) };
            let done = vault::accept(&hub, &place, &id, &seen, bin);
            let mut h = vault::lock(&hub);
            h.busy.remove(&id);
            h.said.push(match done {
                Ok(said) => (true, said),
                Err(e) => (false, e),
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_searched_opened_and_a_proposal_is_accepted_only_by_a_click() {
        let base = std::env::temp_dir().join(format!("nova-vault-card-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("work")).unwrap();
        std::fs::write(base.join("work").join("release.md"), "# Release\nintro\n## Signing\nThe installer needs a certificate\n").unwrap();
        (0..3000).for_each(|i| std::fs::write(base.join(format!("n{i}.md")), format!("note {i}")).unwrap());
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let draw = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, at: Option<Vec2>| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            ui.input.keys = keys;
            (ui.input.cursor, ui.input.pressed) = (at, at.is_some());
            let did = shell.build(ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
            did
        };
        let until = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            for _ in 0..600 {
                draw(ui, shell, Vec::new(), None);
                if ui.access.iter().any(|a| a.key == key) {
                    (0..60).for_each(|_| _ = draw(ui, shell, Vec::new(), None));
                }
                if let Some(a) = ui.access.iter().find(|a| a.key == key) {
                    return Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("{key} never showed: {:?}", ui.access.iter().map(|a| &a.key).collect::<Vec<_>>());
        };
        shell.toggle_vault(&mut ui);
        let at = until(&mut ui, &mut shell, "notes-choose");
        assert!(matches!(draw(&mut ui, &mut shell, Vec::new(), Some(at)), Some(Action::NotesFolder(None))), "no folder yet, so it offers one");
        shell.choose_notes(None, base.clone());
        until(&mut ui, &mut shell, "notes-hit:0");
        let rows = ui.access.iter().filter(|a| a.key.starts_with("notes-hit:")).count();
        assert!(rows < 40 && ui.access.iter().any(|a| a.key == "notes-found" && a.label == "3001 notes"), "{rows} rows drawn of thousands");
        draw(&mut ui, &mut shell, "certificate".chars().map(|c| Key::Text(c.to_string())).collect(), None);
        for _ in 0..600 {
            draw(&mut ui, &mut shell, Vec::new(), None);
            if ui.access.iter().any(|a| a.key == "notes-found" && a.label == "1 match") {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let at = until(&mut ui, &mut shell, "notes-hit:0");
        draw(&mut ui, &mut shell, Vec::new(), Some(at));
        assert!(shell.top().file.as_ref().is_some_and(|f| f.path == base.join("work").join("release.md")));

        let who = vault::Asker { id: "c1".into(), title: "Fix login".into(), mask: Default::default(), auto: false };
        let place = shell.config.notes_places().remove(0);
        vault::call(&shell.vault, &place, &who, "notes_propose", &serde_json::json!({"kind": "new", "path": "work/login.md", "text": "tokens last an hour", "why": "Cost a day"})).unwrap();
        (0..60).for_each(|_| _ = draw(&mut ui, &mut shell, Vec::new(), None));
        assert!(!ui.access.iter().any(|a| a.key.starts_with("notes-proposal:")), "a search leaves out proposals that do not match");
        let input = shell.vault_input;
        ui.set_input(input, "");
        let at = until(&mut ui, &mut shell, "notes-proposal:0");
        assert!(shell.notice.as_ref().is_some_and(|n| n.contains("Fix login proposes a note")) && !base.join("work").join("login.md").exists());
        draw(&mut ui, &mut shell, Vec::new(), Some(at));
        let at = until(&mut ui, &mut shell, "notes-edit");
        assert!(ui.access.iter().any(|a| a.label == "+tokens last an hour"), "it shows exactly what is added");
        draw(&mut ui, &mut shell, Vec::new(), Some(at));
        until(&mut ui, &mut shell, "file-text");
        let input = shell.top().file.as_ref().unwrap().input;
        for _ in 0..600 {
            if ui.inputs[input].text() == "tokens last an hour" {
                break;
            }
            draw(&mut ui, &mut shell, Vec::new(), None);
            std::thread::sleep(Duration::from_millis(5));
        }
        ui.set_input(input, "tokens last three hours");
        shell.panels.last_mut().unwrap().file.as_mut().unwrap().edited = true;
        shell.save_drafts(&ui);
        assert_eq!(vault::lock(&shell.vault).waiting[0].text, "tokens last three hours", "an unsaved edit outlives a restart");
        let path = shell.panels.last().unwrap().file.as_ref().unwrap().path.clone();
        ui.set_input(input, "tokens last four hours");
        shell.panels.last_mut().unwrap().file.as_mut().unwrap().edited = true;
        let at = until(&mut ui, &mut shell, "notes-proposal:0");
        draw(&mut ui, &mut shell, Vec::new(), Some(at));
        assert_eq!(shell.notice.as_deref(), Some(KEPT), "leaving the editor keeps the edit in the proposal");
        until(&mut ui, &mut shell, "notes-accept");
        assert!(ui.access.iter().any(|a| a.label == "+tokens last four hours"), "Accept saves what is shown");
        let mut p = shell.panels.pop().unwrap();
        assert!(p.file.is_none() && p.kept.is_empty());
        shell.memory_show(&mut ui, &mut p, Some((path, false)));
        shell.panels.push(p);
        let input = shell.top().file.as_ref().unwrap().input;
        for _ in 0..600 {
            if ui.inputs[input].text() == "tokens last an hour" {
                break;
            }
            draw(&mut ui, &mut shell, Vec::new(), None);
            std::thread::sleep(Duration::from_millis(5));
        }
        ui.set_input(input, "tokens last two hours");
        let file = shell.panels.last_mut().unwrap().file.as_mut().unwrap();
        (file.focus, file.edited) = (true, true);
        let save = shell.config.key("save").to_string();
        draw(&mut ui, &mut shell, vec![Key::Shortcut(save)], None);
        let at = until(&mut ui, &mut shell, "notes-accept");
        assert!(ui.access.iter().any(|a| a.label == "+tokens last two hours") && !base.join("work").join("login.md").exists());
        draw(&mut ui, &mut shell, Vec::new(), Some(at));
        for _ in 0..600 {
            draw(&mut ui, &mut shell, Vec::new(), None);
            if shell.notice.as_deref() == Some("Saved work/login.md") {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(std::fs::read_to_string(base.join("work").join("login.md")).unwrap(), "tokens last two hours\n");
        assert!(vault::lock(&shell.vault).waiting.is_empty());
        _ = std::fs::remove_dir_all(base);
        _ = drafts().map(std::fs::remove_dir_all);
    }
}
