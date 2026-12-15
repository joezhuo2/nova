use super::*;
use crate::instructions::{self, Level, Made};
use crate::memory::{self, Entry, Kind};
use crate::ui::{AMBER, BUBBLE, FAINT};

pub(super) const NOTES: &str = "\u{E70B}";
const DELETE: &str = "\u{E74D}";

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Place,
    Loading,
    Head(usize),
    About(usize),
    File(usize, usize),
    Fix(usize, usize),
    New(usize),
}

enum Do {
    Open(PathBuf, bool),
    Create(PathBuf),
    Delete(PathBuf),
    New(usize),
    Name(usize),
    Adopt(PathBuf),
    Take(PathBuf),
    Write(PathBuf),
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
        let roots = self.memory_roots(folder.as_deref());
        let fresh = !self.panels.iter().any(|p| p.memory);
        self.focus_on(ui, "", Panel { memory: true, ..Panel::default() });
        let Some(p) = self.panels.last_mut() else { return };
        // wide enough for the list beside the editor; a resize by the user is kept on reopen
        if fresh {
            p.grow.x = ui.px(240.0);
        }
        (p.folder, p.tab) = (folder, chat as usize);
        let nova = |d: &Path| Some(d.join(instructions::FILE)).filter(|f| roots.as_ref().is_some_and(|r| r.nova.is_some()) && f.is_file());
        p.sub = roots.as_ref().and_then(|r| r.project.as_ref()).filter(|_| select).map(|d| nova(d).unwrap_or_else(|| d.join("CLAUDE.md")).display().to_string());
        self.memory_at = ui.time;
        match roots {
            Some(r) => memory::refresh(&self.memory, r),
            None => (self.notice_ok, self.notice) = (false, Some("Could not find your home folder".into())),
        }
    }

    fn memory_rescan(&mut self) {
        let want = memory::lock(&self.memory).want.clone();
        if let Some(r) = want {
            memory::refresh(&self.memory, r.with_nova(self.config.unified_instructions.then_some(&self.config.providers[..])));
        }
    }

    pub(super) fn memory_roots(&self, folder: Option<&Path>) -> Option<memory::Roots> {
        let r = memory::roots(&self.config.agent_env(), folder, self.repos.demo.is_some())?;
        Some(r.with_nova(self.config.unified_instructions.then_some(&self.config.providers[..])))
    }

    fn nova_level(&self, path: &Path) -> Option<Level> {
        let want = memory::lock(&self.memory).want.clone();
        let own = self.memory_roots(path.parent()).filter(|_| path.ends_with(instructions::FILE));
        let roots = want.into_iter().chain(own).filter(|_| self.config.unified_instructions);
        roots.flat_map(|r| instructions::levels(&r)).find(|l| l.nova == path || l.targets.iter().any(|t| t.path == path))
    }

    pub fn nova_refresh(&self, folder: &Path) {
        let roots = self.config.unified_instructions.then(|| self.memory_roots(Some(folder))).flatten();
        for l in roots.iter().flat_map(instructions::levels).filter(|l| l.nova.is_file()) {
            _ = instructions::regenerate(&l);
        }
    }

    pub(super) fn nova_line(&mut self, folder: &Path, line: &str) -> bool {
        let level = self.config.unified_instructions.then(|| self.memory_roots(Some(folder))).flatten().and_then(|r| instructions::levels(&r).into_iter().nth(1));
        let Some(l) = level.filter(|l| l.nova.is_file()) else { return false };
        let (ok, said) = instructions::said(instructions::add_line(&l, line), &format!("Added to {}", l.nova.display()));
        (self.notice_ok, self.notice) = (ok, Some(said));
        true
    }

    pub(super) fn nova_saved(&mut self, path: &Path, ok: bool, said: String) {
        let level = self.nova_level(path).filter(|l| ok && l.nova == path && said.starts_with("Saved"));
        let (ok, said) = match level {
            Some(l) => instructions::said(instructions::regenerate(&l), &said),
            None => (ok, said),
        };
        (self.notice_ok, self.notice) = (ok, Some(said));
    }

    fn nova_do(&mut self, ui: &mut Ui, p: &mut Panel, did: Do) {
        let path = match &did {
            Do::Adopt(f) | Do::Take(f) | Do::Write(f) => f.clone(),
            _ => return,
        };
        let Some(l) = self.nova_level(&path) else { return };
        let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let (ok, said) = match did {
            Do::Adopt(_) => match instructions::adopt(&l) {
                Ok(n) => {
                    self.memory_show(ui, p, Some((l.nova.clone(), false)));
                    (true, if n == 1 { "Made NOVA.md from the file here; it stays exactly as it was".into() } else { format!("Made NOVA.md from the {n} files here; each stays exactly as it was") })
                }
                Err(e) => (false, e),
            },
            Do::Take(_) => instructions::said(instructions::take(&l, &path).and_then(|()| instructions::regenerate(&l)), &format!("Took {name} into {}", instructions::FILE)),
            _ => match instructions::write(&l, &path) {
                Ok(()) => (true, format!("Wrote {name} from {}", instructions::FILE)),
                Err(e) => (false, e),
            },
        };
        (self.notice_ok, self.notice) = (ok, Some(said));
        self.memory_rescan();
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
        let level = self.nova_level(&path).filter(|l| l.nova == path);
        let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        // the demo and the tests remove their own fixtures instead of filling the Recycle Bin
        let gone = if self.repos.demo.is_some() || cfg!(test) { std::fs::remove_file(&path).is_ok() } else { crate::platform::recycle(&path) };
        if gone {
            let shut = p.file.take_if(|f| f.path == path).into_iter();
            let (shut, kept): (Vec<FileView>, Vec<FileView>) = shut.chain(std::mem::take(&mut p.kept)).partition(|f| f.path == path);
            self.spare.extend(shut.iter().map(|f| f.input));
            p.kept = kept;
        }
        let kept = level.filter(|_| gone).map_or("", |l| if instructions::forget(&l).is_ok() { "; the files it wrote stay as ordinary files" } else { "" });
        (self.notice_ok, self.notice) = (gone, Some(if gone { format!("Moved {name} to the Recycle Bin{kept}") } else { format!("Could not move {name} to the Recycle Bin") }));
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
        let levels = memory::lock(&self.memory).want.as_ref().map(instructions::levels).unwrap_or_default();
        let readers = |path: &Path| levels.iter().flat_map(|l| &l.targets).find(|t| t.path == path).map(|t| t.clis.iter().map(|c| instructions::name(c)).collect::<Vec<_>>().join(", "));
        let mut lines = vec![Line::Place];
        match &groups {
            None => lines.push(Line::Loading),
            Some(gs) => {
                for (g, group) in gs.iter().enumerate() {
                    lines.extend([Line::Head(g), Line::About(g)]);
                    for (f, e) in group.files.iter().enumerate() {
                        lines.push(Line::File(g, f));
                        lines.extend((e.kind == Kind::Made(Made::Outside)).then_some(Line::Fix(g, f)));
                    }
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
            let heights: Vec<f32> = lines.iter().map(|l| ui.px(match l { Line::Head(_) => 34.0, Line::About(_) => 24.0, _ => 28.0 })).collect();
            let keyed = focused && p.adding.is_none() && !p.file.as_ref().is_some_and(|f| f.focus && !f.locked);
            let usable: Vec<usize> = (0..lines.len()).filter(|&i| matches!(lines[i], Line::New(_) | Line::Fix(..)) || entry(lines[i]).is_some()).collect();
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
                    Line::Head(g) => said(ui, format!("memory-head:{g}"), gs[g].title, Rect { y: r.y + ui.px(5.0), ..label }, TEXT, Font::Title, Role::Heading),
                    Line::About(g) => said(ui, format!("memory-about:{g}"), gs[g].about, Rect { y: r.y - ui.px(2.0), ..label }, FAINT, Font::Text, Role::Label),
                    Line::File(g, f) => {
                        let e = &gs[g].files[f];
                        if p.file.as_ref().is_some_and(|v| v.path == e.path) {
                            ui.fill(shown, ui.px(7.0), FROST);
                        } else if ui.hovered(shown) || lit {
                            ui.fill(shown, ui.px(7.0), HOVER);
                        }
                        let asked = format!("memory:{}", e.path.display());
                        let confirm = self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                        let nova = matches!(e.kind, Kind::Nova(_));
                        if e.exists && (e.kind == Kind::Note || nova) {
                            let k = Rect::new(right - ui.px(26.0), r.y + ui.px(3.0), ui.px(26.0), h - ui.px(6.0));
                            right = k.x - ui.px(4.0);
                            ui.button(k);
                            let w = ui.measure(DELETE, small, Font::Icon);
                            ui.text_in(DELETE, Rect { x: k.x + (k.w - w) * 0.5, ..k }, small, if confirm { RED } else { DIM }, Font::Icon, Some(view));
                            ui.hint_row(k, shown, if nova { "Delete: NOVA.md goes to the Recycle Bin; the files it wrote stay as ordinary files" } else { "Delete: the file goes to the Recycle Bin" });
                            ui.describe(format!("memory-delete:{g}:{f}"), Role::Button, format!("Delete {}", e.name), k);
                            if ui.clicked(k) || (erase && p.row == Some(i)) {
                                did = Some(Do::Delete(e.path.clone()));
                            }
                        }
                        let path = e.path.clone();
                        let chips = match e.kind {
                            _ if e.exists => Vec::new(),
                            Kind::Nova(true) => vec![("Adopt", Do::Adopt(path), "Makes NOVA.md from the instruction files listed here; each file stays exactly as it is")],
                            Kind::Made(_) => vec![("Create", Do::Write(path), "Writes it from NOVA.md")],
                            _ if creatable(e) || nova => vec![("Create", Do::Create(path), "Creates the file, and its folders")],
                            _ => Vec::new(),
                        };
                        let live = !chips.is_empty();
                        for (k, (word, act, tip)) in chips.into_iter().enumerate() {
                            let c = word_chip(ui, word, right, r, view);
                            right = c.x - ui.px(6.0);
                            ui.hint_row(c, shown, tip);
                            ui.describe(format!("memory-{}:{g}:{f}", word.to_lowercase()), Role::Button, format!("{word} {} in {}", e.name, gs[g].title), c);
                            if ui.clicked(c) || (picked && k == 0) {
                                did = Some(act);
                            }
                        }
                        let side = match (e.kind, e.exists) {
                            (Kind::Managed, false) => "not set",
                            (Kind::Managed, true) => "read-only",
                            (Kind::Made(Made::Generated), _) => "from NOVA.md",
                            (Kind::Made(Made::Outside), _) => "changed outside Nova",
                            (_, false) => "not created",
                            _ => "",
                        };
                        if !side.is_empty() {
                            let sw = ui.measure(side, small, Font::Text);
                            ui.text_in(side, Rect { x: right - sw, w: sw, ..label }, small, if e.kind == Kind::Made(Made::Outside) { AMBER } else { DIM }, Font::Text, Some(view));
                            right -= sw + ui.px(8.0);
                        }
                        let under_made = e.kind == Kind::Import && gs[g].files[..f].iter().rev().find(|x| x.kind != Kind::Import).is_some_and(|x| matches!(x.kind, Kind::Made(_)));
                        let indent = ui.px(if under_made { 28.0 } else if matches!(e.kind, Kind::Import | Kind::Made(_)) { 14.0 } else { 0.0 });
                        let text = Rect { x: label.x + indent, w: (right - label.x - indent).max(0.0), ..label };
                        let ask = format!("Click again to delete {}", e.name);
                        let shown_name = ui.fit(if confirm { &ask } else { &e.name }, size, Font::Text, text.w);
                        ui.text_in(&shown_name, text, size, if confirm { RED } else if e.exists { TEXT } else { DIM }, Font::Text, Some(view));
                        let source = gs[g].files.iter().find(|f| matches!(f.kind, Kind::Nova(_))).map(|f| f.path.clone());
                        let where_ = match (e.kind, readers(&e.path)) {
                            (Kind::Made(Made::Generated), Some(who)) => format!("{}. Read by {who}. Nova writes it from NOVA.md, so a click opens NOVA.md", e.path.display()),
                            (_, Some(who)) => format!("{}. Read by {who}", e.path.display()),
                            _ if nova => format!("{}. One file for every CLI: saving it writes the files listed under it", e.path.display()),
                            _ => e.path.display().to_string(),
                        };
                        let row = Rect { w: (right - shown.x).max(0.0), ..shown };
                        ui.hint_row(row, shown, &where_);
                        let spoken = if side.is_empty() { format!("{}: {}", gs[g].title, e.name) } else { format!("{}: {}, {side}", gs[g].title, e.name) };
                        ui.describe(format!("memory-file:{g}:{f}"), if e.exists { Role::Button } else { Role::Label }, spoken, row);
                        if e.exists && (ui.clicked(row) || (picked && !live)) {
                            did = Some(match (e.kind, source) {
                                (Kind::Made(Made::Generated), Some(s)) => Do::Open(s, false),
                                (Kind::Made(_), _) => Do::Open(e.path.clone(), true),
                                _ => Do::Open(e.path.clone(), gs[g].files.first().is_some_and(|f| f.kind == Kind::Managed)),
                            });
                        }
                    }
                    Line::Fix(g, f) => {
                        let e = &gs[g].files[f];
                        if ui.hovered(shown) || lit {
                            ui.fill(shown, ui.px(7.0), HOVER);
                        }
                        let chips = [("Take", Do::Take(e.path.clone()), "Puts its text into NOVA.md, as a part only its CLIs get where it differs"), ("Overwrite", Do::Write(e.path.clone()), "Writes it again from NOVA.md; the edits made outside Nova are lost")];
                        for (k, (word, act, tip)) in chips.into_iter().enumerate() {
                            let c = word_chip(ui, word, right, r, view);
                            right = c.x - ui.px(6.0);
                            ui.hint_row(c, shown, tip);
                            ui.describe(format!("memory-{}:{g}:{f}", word.to_lowercase()), Role::Button, format!("{word} {} in {}", e.name, gs[g].title), c);
                            if ui.clicked(c) || (picked && k == 0) {
                                did = Some(act);
                            }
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
            Some(d) => self.nova_do(ui, p, d),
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
                let path = p.file.as_ref().map(|f| f.path.clone()).unwrap_or_default();
                self.nova_saved(&path, ok, said);
                self.memory_rescan();
            }
            None => {}
        }
    }
}
