use super::*;
use crate::memory::{self, Entry, Kind};
use crate::ui::{BUBBLE, FAINT};

pub(super) const NOTES: &str = "\u{E70B}";
const DELETE: &str = "\u{E74D}";

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Place,
    Loading,
    Head(usize),
    About(usize),
    File(usize, usize),
    New(usize),
}

enum Do {
    Open(PathBuf, bool),
    Create(PathBuf),
    Delete(PathBuf),
    New(usize),
    Name(usize),
}

impl Shell {
    pub fn toggle_memory(&mut self, ui: &mut Ui, folder: Option<PathBuf>, chat: bool) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.memory && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.open_memory(ui, folder, chat, false);
        }
    }

    pub fn open_memory(&mut self, ui: &mut Ui, folder: Option<PathBuf>, chat: bool, select: bool) {
        let roots = memory::roots(&self.config.agent_env(), folder.as_deref(), self.repos.demo.is_some());
        let fresh = !self.panels.iter().any(|p| p.memory);
        self.focus_on(ui, "", Panel { memory: true, ..Panel::default() });
        let Some(p) = self.panels.last_mut() else { return };
        // wide enough for the list beside the editor; a resize by the user is kept on reopen
        if fresh {
            p.grow.x = ui.px(240.0);
        }
        (p.folder, p.tab) = (folder, chat as usize);
        p.sub = roots.as_ref().and_then(|r| r.project.as_ref()).filter(|_| select).map(|d| d.join("CLAUDE.md").display().to_string());
        self.memory_at = ui.time;
        match roots {
            Some(r) => memory::refresh(&self.memory, r),
            None => (self.notice_ok, self.notice) = (false, Some("Could not find your home folder".into())),
        }
    }

    fn memory_rescan(&mut self) {
        let want = memory::lock(&self.memory).want.clone();
        if let Some(r) = want {
            memory::refresh(&self.memory, r);
        }
    }

    pub(super) fn memory_show(&mut self, ui: &mut Ui, p: &mut Panel, pick: Option<(PathBuf, bool)>) {
        if p.file.as_ref().is_some_and(|f| pick.as_ref().is_some_and(|(path, _)| f.path == *path)) {
            return;
        }
        if let Some(f) = p.file.take() {
            if f.edited { p.kept.push(f) } else { self.spare.push(f.input) }
        }
        let Some((path, locked)) = pick else { return };
        if let Some(i) = p.kept.iter().position(|f| f.path == path) {
            p.file = Some(p.kept.remove(i));
            return;
        }
        let input = self.spare.pop().unwrap_or_else(|| ui.new_input());
        let mut f = FileView::open(ui, input, path.display().to_string(), path);
        f.locked = locked;
        p.file = Some(f);
    }

    pub(super) fn memory_create(&mut self, ui: &mut Ui, p: &mut Panel, path: PathBuf, text: &str) {
        let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        match memory::create(&path, text) {
            Ok(()) => {
                (self.notice_ok, self.notice) = (true, Some(format!("Created {name}")));
                self.memory_show(ui, p, Some((path, false)));
                if let Some(f) = &mut p.file {
                    f.focus = true;
                }
            }
            Err(e) => (self.notice_ok, self.notice) = (false, Some(format!("Could not create {name}: {e}"))),
        }
        self.memory_rescan();
    }

    fn memory_delete(&mut self, ui: &Ui, p: &mut Panel, path: PathBuf) {
        let asked = format!("memory:{}", path.display());
        if !self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS) {
            return self.removing = Some((asked, ui.time));
        }
        self.removing = None;
        let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        // the demo and the tests remove their own fixtures instead of filling the Recycle Bin
        let gone = if self.repos.demo.is_some() || cfg!(test) { std::fs::remove_file(&path).is_ok() } else { crate::platform::recycle(&path) };
        if gone {
            let shut = p.file.take_if(|f| f.path == path).into_iter();
            let (shut, kept): (Vec<FileView>, Vec<FileView>) = shut.chain(std::mem::take(&mut p.kept)).partition(|f| f.path == path);
            self.spare.extend(shut.iter().map(|f| f.input));
            p.kept = kept;
        }
        (self.notice_ok, self.notice) = (gone, Some(if gone { format!("Moved {name} to the Recycle Bin") } else { format!("Could not move {name} to the Recycle Bin") }));
        self.memory_rescan();
    }

    pub(super) fn memory_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        if ui.time - self.memory_at > RECHECK_SECS {
            self.memory_at = ui.time;
            self.memory_rescan();
        }
        let (project, groups) = {
            let h = memory::lock(&self.memory);
            (h.want.as_ref().and_then(|r| r.project.clone()), h.found.clone())
        };
        let place = match (&project, p.folder.as_deref().and_then(crate::config::folder_name)) {
            (Some(_), Some(name)) => format!("Project: {name}, the {} folder", if p.tab == 1 { "open chat's" } else { "bar's" }),
            _ => "No project: the scratch folder keeps none. Open a chat or pick a folder in the bar".into(),
        };
        self.file_list(ui, p, area, focused, &place, groups);
    }

    pub(super) fn file_list(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool, place: &str, groups: Option<Vec<memory::Group>>) {
        let demo = self.repos.demo.is_some();
        let mut lines = vec![Line::Place];
        match &groups {
            None => lines.push(Line::Loading),
            Some(gs) => {
                for (g, group) in gs.iter().enumerate() {
                    lines.extend([Line::Head(g), Line::About(g)]);
                    lines.extend((0..group.files.len()).map(|f| Line::File(g, f)));
                    lines.extend(group.new_in.as_ref().map(|_| Line::New(g)));
                }
            }
        }
        let gs = groups.unwrap_or_default();
        let entry = |l: Line| match l {
            Line::File(g, f) => Some(&gs[g].files[f]),
            _ => None,
        };
        let creatable = |e: &Entry| !e.exists && matches!(e.kind, Kind::Level | Kind::Note);
        if let Some(want) = p.sub.take_if(|_| !gs.is_empty()) {
            match lines.iter().position(|&l| entry(l).is_some_and(|e| e.path.display().to_string() == want)) {
                Some(i) if entry(lines[i]).is_some_and(|e| e.exists) => self.memory_show(ui, p, entry(lines[i]).map(|e| (e.path.clone(), false))),
                i => p.row = i,
            }
        }
        let (size, small) = (ui.px(13.0), ui.px(12.0));
        let narrow = area.w < ui.px(560.0);
        let list_w = match (narrow, p.file.is_some()) {
            (true, true) => 0.0,
            (true, false) => area.w,
            _ => (area.w * 0.36).clamp(ui.px(220.0), ui.px(300.0)),
        };
        let mut did = None;
        if list_w > 0.0 {
            let list = Rect { w: list_w, ..area };
            ui.fill(list, ui.px(8.0), BUBBLE);
            let pad = ui.px(6.0);
            let view = Rect::new(list.x + pad, list.y + pad, list.w - pad * 2.0, (list.h - pad * 2.0).max(0.0));
            let heights: Vec<f32> = lines.iter().map(|l| ui.px(match l { Line::Head(_) => 26.0, Line::About(_) => 18.0, _ => 28.0 })).collect();
            let keyed = focused && p.adding.is_none() && !p.file.as_ref().is_some_and(|f| f.focus && !f.locked);
            let usable: Vec<usize> = (0..lines.len()).filter(|&i| matches!(lines[i], Line::New(_)) || entry(lines[i]).is_some()).collect();
            let step_by = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
            if step_by != 0 && !usable.is_empty() {
                let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
                let next = at.map_or(if step_by > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step_by).clamp(0, usable.len() as i32 - 1) as usize);
                p.row = Some(usable[next]);
            }
            let (activate, erase) = (keyed && ui.key(NamedKey::Enter), keyed && ui.key(NamedKey::Delete));
            if let Some(g) = p.adding.filter(|_| focused) {
                if ui.key(NamedKey::Escape) {
                    p.adding = None;
                } else if ui.key(NamedKey::Enter) {
                    did = Some(Do::Name(g));
                }
            }
            let mut y = ui.scroll_top(&mut p.scroll, view, heights.iter().sum());
            for (i, (&line, &h)) in lines.iter().zip(&heights).enumerate() {
                let r = Rect::new(view.x, y, view.w, h);
                y += h;
                let shown = r.intersect(&view);
                if shown.h < 1.0 {
                    continue;
                }
                let inset = ui.px(8.0);
                let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
                let (picked, lit) = (activate && p.row == Some(i), keyed && p.row == Some(i));
                let mut right = label.x + label.w;
                let said = |ui: &mut Ui, key: String, text: &str, at: Rect, tone, font: Font, role| {
                    let fitted = ui.fit(text, if font == Font::Title { size } else { small }, font, at.w);
                    ui.text_in(&fitted, at, if font == Font::Title { size } else { small }, tone, font, Some(view));
                    if fitted != text {
                        ui.hint(at.intersect(&view), text);
                    }
                    ui.describe(key, role, text, shown);
                };
                match line {
                    Line::Place => said(ui, "memory-place".into(), place, label, DIM, Font::Text, Role::Label),
                    Line::Loading => {
                        ui.loading("Looking for memory files…", label, small, DIM, Some(view));
                        ui.describe("memory-loading", Role::Label, "Looking for memory files…", shown);
                    }
                    Line::Head(g) => said(ui, format!("memory-head:{g}"), gs[g].title, Rect { y: r.y + ui.px(4.0), ..label }, TEXT, Font::Title, Role::Heading),
                    Line::About(g) => said(ui, format!("memory-about:{g}"), gs[g].about, Rect { y: r.y - ui.px(3.0), ..label }, FAINT, Font::Text, Role::Label),
                    Line::File(g, f) => {
                        let e = &gs[g].files[f];
                        if p.file.as_ref().is_some_and(|v| v.path == e.path) {
                            ui.fill(shown, ui.px(7.0), FROST);
                        } else if ui.hovered(shown) || lit {
                            ui.fill(shown, ui.px(7.0), HOVER);
                        }
                        let asked = format!("memory:{}", e.path.display());
                        let confirm = self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                        if e.exists && e.kind == Kind::Note {
                            let k = Rect::new(right - ui.px(26.0), r.y + ui.px(3.0), ui.px(26.0), h - ui.px(6.0));
                            right = k.x - ui.px(4.0);
                            ui.button(k);
                            let w = ui.measure(DELETE, small, Font::Icon);
                            ui.text_in(DELETE, Rect { x: k.x + (k.w - w) * 0.5, ..k }, small, if confirm { RED } else { DIM }, Font::Icon, Some(view));
                            ui.hint_row(k, shown, "Delete: the file goes to the Recycle Bin");
                            ui.describe(format!("memory-delete:{g}:{f}"), Role::Button, format!("Delete {}", e.name), k);
                            if ui.clicked(k) || (erase && p.row == Some(i)) {
                                did = Some(Do::Delete(e.path.clone()));
                            }
                        }
                        let chip = creatable(e).then(|| {
                            let c = word_chip(ui, "Create", right, r, view);
                            right = c.x - ui.px(6.0);
                            c
                        });
                        if let Some(c) = chip {
                            ui.hint_row(c, shown, "Creates the file, and its folders");
                            ui.describe(format!("memory-create:{g}:{f}"), Role::Button, format!("Create {} in {}", e.name, gs[g].title), c);
                            if ui.clicked(c) || picked {
                                did = Some(Do::Create(e.path.clone()));
                            }
                        }
                        let side = match (e.kind, e.exists) {
                            (Kind::Managed, false) => "not set",
                            (Kind::Managed, true) => "read-only",
                            (_, false) => "not created",
                            _ => "",
                        };
                        if !side.is_empty() {
                            let sw = ui.measure(side, small, Font::Text);
                            ui.text_in(side, Rect { x: right - sw, w: sw, ..label }, small, DIM, Font::Text, Some(view));
                            right -= sw + ui.px(8.0);
                        }
                        let indent = if e.kind == Kind::Import { ui.px(14.0) } else { 0.0 };
                        let text = Rect { x: label.x + indent, w: (right - label.x - indent).max(0.0), ..label };
                        let ask = format!("Click again to delete {}", e.name);
                        let shown_name = ui.fit(if confirm { &ask } else { &e.name }, size, Font::Text, text.w);
                        ui.text_in(&shown_name, text, size, if confirm { RED } else if e.exists { TEXT } else { DIM }, Font::Text, Some(view));
                        let where_ = e.path.display().to_string();
                        let row = Rect { w: (right - shown.x).max(0.0), ..shown };
                        ui.hint_row(row, shown, &where_);
                        let spoken = if side.is_empty() { format!("{}: {}", gs[g].title, e.name) } else { format!("{}: {}, {side}", gs[g].title, e.name) };
                        ui.describe(format!("memory-file:{g}:{f}"), if e.exists { Role::Button } else { Role::Label }, spoken, row);
                        if e.exists && (ui.clicked(row) || (picked && chip.is_none())) {
                            did = Some(Do::Open(e.path.clone(), gs[g].files.first().is_some_and(|f| f.kind == Kind::Managed)));
                        }
                    }
                    Line::New(g) => {
                        if ui.hovered(shown) || lit || p.adding == Some(g) {
                            ui.fill(shown, ui.px(7.0), HOVER);
                        }
                        if p.adding == Some(g) {
                            connector_field(ui, p.input, (label, r, view), focused, "A file name, like testing", ("memory-name", "The new file's name, Enter creates it, Esc cancels"));
                            continue;
                        }
                        let c = word_chip(ui, "New file", right, r, view);
                        ui.hint_row(c, shown, "Adds a Markdown file here");
                        ui.describe(format!("memory-new:{g}"), Role::Button, format!("New file in {}", gs[g].title), c);
                        ui.text_in("New file…", label, size, DIM, Font::Text, Some(view));
                        if ui.clicked(shown) || picked {
                            did = Some(Do::New(g));
                        }
                    }
                }
            }
            ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        }
        if p.file.is_some() {
            p.scroll.content = p.scroll.content.max(ui.px(440.0));
        }
        match did {
            Some(Do::Open(path, locked)) => self.memory_show(ui, p, Some((path, locked))),
            Some(Do::Create(path)) => self.memory_create(ui, p, path, ""),
            Some(Do::Delete(path)) => self.memory_delete(ui, p, path),
            Some(Do::New(g)) => {
                (p.adding, p.row) = (Some(g), lines.iter().position(|&l| l == Line::New(g)));
                ui.set_input(p.input, "");
            }
            Some(Do::Name(g)) => match (memory::note_name(&ui.inputs[p.input].text()), gs.get(g).and_then(|g| g.new_in.clone())) {
                (Some(name), Some(dir)) => {
                    p.adding = None;
                    ui.set_input(p.input, "");
                    let head = format!("# {}\n", name.trim_end_matches(".md"));
                    self.memory_create(ui, p, dir.join(name), &head);
                }
                _ => (self.notice_ok, self.notice) = (false, Some("Type a plain file name, with no slashes, colons or ..".into())),
            },
            None => {}
        }
        let gap = if list_w > 0.0 { ui.px(6.0) } else { 0.0 };
        let side = Rect { x: area.x + list_w + gap, w: area.w - list_w - gap, ..area };
        if side.w < ui.px(40.0) {
            return;
        }
        let event = match p.file.as_mut() {
            Some(f) => {
                let home = std::env::home_dir().unwrap_or_default();
                let title = f.path.strip_prefix(&home).map_or(f.path.display().to_string(), |r| format!("~\\{}", r.display()));
                f.draw(ui, side, &title, focused, self.config.key("save"), self.config.vim, demo)
            }
            None => {
                ui.fill(side, ui.px(8.0), BUBBLE);
                let text = "Pick a file on the left to read or edit it here";
                let at = Rect::new(side.x + ui.px(14.0), side.y + ui.px(8.0), side.w - ui.px(28.0), ui.px(28.0));
                let fitted = ui.fit(text, size, Font::Text, at.w);
                ui.text_in(&fitted, at, size, DIM, Font::Text, Some(side));
                ui.describe("memory-pick", Role::Label, text, at);
                None
            }
        };
        match event {
            Some(editor::Event::Close) => self.memory_show(ui, p, None),
            Some(editor::Event::Notice(ok, said)) => {
                (self.notice_ok, self.notice) = (ok, Some(said));
                self.memory_rescan();
            }
            None => {}
        }
    }
}
