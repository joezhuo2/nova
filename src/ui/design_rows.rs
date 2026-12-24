use super::*;
use crate::design::{self, FIELDS, Fields, GROUPS, NOTES};

const ALL: [&str; 2] = ["Give agents your design system", "When an agent designs or changes an interface, it follows the choices below. What you ask for and a project's own rules win. Each project can change them in Code > Projects. Applies to new and resumed chats"];
const OWN: [&str; 2] = ["Use a design system in this project", "When an agent designs or changes an interface here, it follows the choices below. Empty ones come from Settings > Behaviour. Applies to new and resumed chats"];
const FILE: usize = FIELDS.len();
const LINES: f32 = 4.0;
const DOTS: usize = 5;
const TIP: usize = 400;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    All,
    Field(usize),
}

#[derive(Clone, PartialEq)]
pub(super) struct Edit {
    who: Option<usize>,
    k: usize,
    was: String,
    seen: bool,
}

pub(super) struct Cell {
    pub who: Option<usize>,
    pub i: usize,
    pub label: Rect,
    pub r: Rect,
    pub shown: Rect,
    pub view: Rect,
    pub picked: bool,
    pub focused: bool,
}

pub(super) fn head(row: Row, card: bool) -> Option<&'static str> {
    match row {
        Row::All => (!card).then_some("Design system"),
        Row::Field(k) => FIELDS.get(k).filter(|f| k == 0 || FIELDS[k - 1].group != f.group).map(|f| GROUPS[f.group]),
    }
}

pub(super) fn tall(ui: &Ui, row: Row) -> f32 {
    if row == Row::Field(NOTES) { ((ui.px(12.0) * LINE).round() * LINES).round() + ui.px(S8) * 3.0 } else { ui.px(ROW) }
}

pub(super) fn slot_of(key: &str) -> Option<(Option<usize>, usize)> {
    let (who, k) = key.strip_prefix("design:")?.split_once(':')?;
    Some((who.parse().ok(), k.parse().ok()?))
}

fn words_in(ui: &mut Ui, words: &str, area: Rect, field: Option<Rect>, tone: [u8; 4], view: Rect) -> bool {
    let small = ui.px(12.0);
    let said = match field {
        Some(f) => cut(ui, words, small, f.w, f.h),
        None => ui.fit(words, small, Font::Text, area.w),
    };
    match field {
        Some(f) => _ = ui.wrapped(&said, Vec2::new(f.x, f.y), small, tone, Font::Text, f.w, Some(f.intersect(&view))),
        None => _ = ui.text_in(&said, area, small, tone, Font::Text, Some(view)),
    }
    said == words
}

fn cut(ui: &mut Ui, text: &str, size: f32, wrap: f32, most: f32) -> String {
    let mut n = text.chars().count();
    let mut said = text.to_string();
    loop {
        let h = ui.cached(&said, size, Font::Text, wrap).1.y;
        if h <= most + 1.0 || n < 2 {
            return said;
        }
        n = ((n as f32 * (most / h).clamp(0.5, 0.95)) as usize).max(1);
        said = format!("{}…", text.chars().take(n).collect::<String>().trim_end());
    }
}

impl Shell {
    pub(super) fn design_rows(&self) -> Vec<Row> {
        std::iter::once(Row::All).chain((0..FIELDS.len()).map(Row::Field).filter(|_| self.config.design_on)).collect()
    }

    pub(super) fn design_words(&self, row: Row) -> String {
        match row {
            Row::All => {
                let hidden = FIELDS.iter().filter(|_| !self.config.design_on).map(|f| f.name).collect::<Vec<_>>().join(" ");
                format!("{}\t{} style theme {hidden}", ALL[0], ALL[1])
            }
            Row::Field(k) => format!("{}\tdesign system {}", FIELDS[k].name, self.config.design[k]),
        }
    }

    pub(super) fn design_slot(&mut self, who: Option<usize>, k: usize) -> Option<&mut String> {
        match who {
            None => self.config.design.get_mut(k),
            Some(i) => self.config.projects.get_mut(i).and_then(|p| if k == FILE { Some(&mut p.design_file) } else { p.design.get_mut(k) }),
        }
    }

    pub(super) fn design_settle(&mut self) {
        if self.design_edit.as_mut().is_some_and(|e| !std::mem::take(&mut e.seen)) {
            self.design_edit = None;
            self.config.save();
        }
    }

    pub(super) fn design_undo(&mut self) {
        if let Some(e) = self.design_edit.take() {
            if let Some(slot) = self.design_slot(e.who, e.k) {
                *slot = e.was;
            }
            self.config.save();
        }
    }

    pub(super) fn design_restore(&mut self, ui: &mut Ui, folder: &Path, (fields, file, off): (Fields, String, bool)) {
        self.panels.iter_mut().filter(|p| p.projects).for_each(|p| p.stop_typing(ui));
        self.design_edit = None;
        if let Some(p) = self.config.projects.iter_mut().find(|p| p.folder == folder) {
            (p.design, p.design_file, p.design_off) = (fields, file, off);
        }
    }

    fn file_state(&mut self, now: f32, i: usize) -> Option<&'static str> {
        let p = &self.config.projects[i];
        let key = p.folder.join(&p.design_file);
        if self.design_seen.1 != key || now - self.design_seen.0 > 2.0 {
            let state = match design::inside(&p.folder, &p.design_file) {
                None => Some("Not in this project"),
                Some(f) if crate::remote::split(&p.folder).is_none() && !crate::config::in_wsl(&p.folder) && !p.folder.join(&f).is_file() => Some("Not found"),
                Some(_) => None,
            };
            self.design_seen = (now, key, state);
        }
        self.design_seen.2
    }

    pub(super) fn design_row(&mut self, ui: &mut Ui, p: &mut Panel, row: Row, c: Cell) {
        match row {
            Row::All => self.design_switch(ui, p, c),
            Row::Field(k) => self.design_field(ui, p, k, c),
        }
    }

    fn design_switch(&mut self, ui: &mut Ui, p: &mut Panel, c: Cell) {
        let ([name, tip], on) = match c.who {
            None => (ALL, self.config.design_on),
            Some(i) => (OWN, !self.config.projects[i].design_off),
        };
        if ui.hovered(c.shown) {
            ui.fill(c.shown, ui.px(ROUND), HOVER);
        }
        let track = switch_track(ui, c.label.x + c.label.w, c.r);
        if track.within(&c.view) {
            ui.switch(&format!("switch:design:{:?}", c.who), track, on, super::super::KEY);
        }
        let node = ui.access.len();
        ui.describe(if c.who.is_some() { "project-design" } else { "design" }, Role::CheckBox, name, c.shown);
        ui.access[node].value = Some(if on { "on" } else { "off" }.into());
        let (mut said, mut reset, mut until) = (tip, false, track.x);
        if let Some(i) = c.who.filter(|&i| self.config.projects[i].own_design()) {
            let chip = word_chip(ui, "Reset", until - ui.px(S12), c.r, c.view);
            ui.describe("project-design-reset", Role::Button, format!("Reset the design of {}", crate::privacy::project(&self.config.projects[i].name)), chip.intersect(&c.view));
            if ui.hovered(chip.intersect(&c.view)) {
                (said, reset) = ("Clears this project's own values and design file, so it uses the ones in Settings", true);
            }
            until = chip.x;
        }
        row_name(ui, name, c.label, until, TEXT, c.view);
        ui.hint(c.shown, said);
        match c.who {
            _ if !c.picked => return,
            Some(i) if reset && ui.input.pressed => {
                p.stop_typing(ui);
                self.design_edit = None;
                let pr = &mut self.config.projects[i];
                let old = (std::mem::take(&mut pr.design), std::mem::take(&mut pr.design_file), pr.design_off);
                let (name, folder) = (pr.name.clone(), pr.folder.clone());
                self.removed(format!("{} uses the design system from Settings", crate::privacy::project(&name)), Undo::Design(folder, Box::new(old)));
            }
            Some(i) => self.config.projects[i].design_off ^= true,
            None => self.config.design_on ^= true,
        }
        self.config.save();
    }

    fn design_field(&mut self, ui: &mut Ui, p: &mut Panel, k: usize, c: Cell) {
        let Cell { who, i, label, r, shown, view, picked, focused } = c;
        let small = ui.px(12.0);
        let line = (small * LINE).round();
        let (name, ghost) = FIELDS.get(k).map_or(("Design file", "DESIGN.md"), |f| (f.name, f.ghost));
        let own = self.design_slot(who, k).map(|s| s.clone()).unwrap_or_default();
        let global = who.filter(|_| own.is_empty() && self.config.design_on).and_then(|_| self.config.design.get(k).cloned()).filter(|v| !v.is_empty());
        let mut typing = p.typing == Some(i);
        if ui.hovered(shown) || typing {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let first = Rect { h: ui.px(ROW), ..label };
        let w = (label.w * 0.62).round();
        let key = Rect::new(label.x + label.w - w, r.y + ui.px(S4), w, r.h - ui.px(S8));
        row_name(ui, name, first, key.x, TEXT, view);
        ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
        let value = global.as_ref().unwrap_or(&own);
        let marks = design::colours(k, value);
        let (mut x, dot) = (key.x + ui.px(S8), ui.px(12.0));
        let at = |x: f32| Rect::new(x, key.y + ((key.h - dot) * 0.5).round(), dot, dot);
        let mut over_dot = false;
        if design::single(k) {
            let sw = at(x);
            if sw.within(&view) {
                match marks.first().and_then(|m| m.1) {
                    Some(rgb) => ui.swatch(sw, crate::scene::srgb(rgb).extend(1.0).to_array()),
                    None => ui.spectrum(sw, dot, None),
                }
                let hit = Rect::new(key.x, key.y, dot + ui.px(S8) * 2.0, key.h).intersect(&view);
                over_dot = ui.hovered(hit) && !typing;
                let id = format!("design:{}:{k}", who.map_or(String::new(), |w| w.to_string()));
                if let Some(open) = self.picker.as_mut().filter(|o| o.key == id) {
                    (open.anchor, open.seen) = (hit, true);
                }
                ui.describe(format!("design-pick:{}", FIELDS[k].id), Role::Button, format!("Pick the {}", name.to_lowercase()), hit);
                if over_dot && picked && ui.input.pressed {
                    let now = marks.first().and_then(|m| m.1).or_else(|| design::rgb(ghost)).unwrap_or_default();
                    self.picker = match self.picker.take() {
                        Some(o) if o.key == id && !o.closing => Some(Picker { closing: true, ..o }),
                        _ => Some(Picker { key: id, name: name.into(), hsv: to_hsv(now), start: now, was: own.clone(), anchor: hit, seen: true, ..Picker::default() }),
                    };
                    return;
                }
            }
            x += dot + ui.px(S8);
        } else if marks.iter().any(|m| m.1.is_some()) {
            for rgb in marks.iter().filter_map(|m| m.1).take(DOTS) {
                if at(x).within(&view) {
                    ui.swatch(at(x), crate::scene::srgb(rgb).extend(1.0).to_array());
                }
                x += dot + ui.px(S4);
            }
            x += ui.px(S4);
        }
        let mut area = Rect::new(x, key.y, key.x + key.w - ui.px(S8) - x, key.h);
        let notes = k == NOTES;
        let inner = |a: Rect| if notes { Rect { y: a.y + ui_pad(line, a.h, LINES), h: line * LINES, ..a } } else { Rect { y: a.y + ((a.h - line) * 0.5).round(), h: line, ..a } };
        let bad = marks.iter().any(|m| m.1.is_none());
        let state = if k == FILE && !own.is_empty() && !typing { self.file_state(ui.time, who.unwrap_or(0)) } else { bad.then_some("Not a colour") };
        let note = state.map(|s| (s, RED)).or(global.as_ref().map(|_| ("Global", DIM)));
        let full = area;
        if let Some((said, tone)) = note.filter(|_| !typing || own.is_empty()) {
            let nw = ui.measure(said, small, Font::Text);
            ui.text_in(said, Rect { x: area.x + area.w - nw, w: nw, h: ui.px(ROW - S8), ..area }, small, tone, Font::Text, Some(view));
            area.w = (area.w - nw - ui.px(S12)).max(0.0);
        }
        let (words, tone) = match value.is_empty() {
            true if notes => (ghost.to_string(), DIM),
            true => (format!("e.g. {ghost}"), DIM),
            false => (if k == FILE { crate::privacy::file(&value) } else { value.clone() }, if global.is_some() { DIM } else { TEXT }),
        };
        let lines = notes.then(|| inner(area));
        if typing {
            if self.design_edit.as_ref().is_none_or(|e| (e.who, e.k) != (who, k)) {
                self.config.save();
                self.design_edit = Some(Edit { who, k, was: own.clone(), seen: true });
            }
            self.design_edit.iter_mut().for_each(|e| e.seen = true);
            let newline = notes && ui.input.mods.shift_key();
            let done = focused && !newline && ui.key(NamedKey::Enter);
            if focused && ui.key(NamedKey::Escape) {
                self.design_undo();
                typing = false;
            } else {
                let field = if shown.h < 1.0 { Rect { x: -ui.size.x - full.w, ..inner(full) } } else { inner(full) };
                if focused {
                    ui.input_field(p.input, field, small);
                } else {
                    ui.input_text(p.input, field, small);
                }
                let typed = ui.inputs[p.input].text();
                if typed.is_empty() && own.is_empty() {
                    words_in(ui, &words, area, lines, tone, view);
                }
                let value = design::clean(k, &typed);
                if let Some(slot) = self.design_slot(who, k).filter(|s| **s != value) {
                    *slot = value;
                }
                typing = !done && !(ui.input.pressed && !ui.hovered(shown));
            }
            if !typing {
                p.stop_typing(ui);
            }
            ui.describe("number-field", Role::TextInput, format!("{name}, Enter saves, Esc cancels{}", if notes { ", Shift+Enter starts a new line" } else { "" }), shown);
            return;
        }
        let whole = words_in(ui, &words, area, lines, tone, view);
        let tip = match state {
            _ if over_dot => "Pick a colour".to_string(),
            Some("Not a colour") => {
                let wrong: Vec<&str> = marks.iter().filter(|m| m.1.is_none()).map(|m| m.0.as_str()).collect();
                format!("Agents are not told \"{}\". Write a colour like #FF7A1A, rgb(255, 122, 26) or hsl(25, 100%, 55%)", wrong.join(", "))
            }
            Some("Not in this project") => "Write a path inside the project's folder, like docs/DESIGN.md. Agents are not told about this one".into(),
            Some(_) => "There is no such file in the project's folder yet, so agents are not told about it".into(),
            None if k == FILE => "Agents read this file first, and it wins over the values below".into(),
            None if whole => String::new(),
            None => value.chars().take(TIP).collect(),
        };
        if !tip.is_empty() {
            ui.hint(shown, &tip);
        }
        let node = ui.access.len();
        ui.describe(format!("design-field:{}", FIELDS.get(k).map_or("file", |f| f.id)), Role::Button, format!("{name}, click to change"), shown);
        ui.access[node].value = Some([if k == FILE { crate::privacy::file(&value) } else { value.clone() }.as_str(), note.map_or("", |n| n.0)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")).filter(|v| !v.is_empty());
        if picked && !over_dot {
            p.typing = Some(i);
            ui.set_input(p.input, &own);
            ui.inputs[p.input].limit(design::most(k).max(own.chars().count()));
        }
    }

    pub(super) fn project_design(&mut self, ui: &mut Ui, p: &mut Panel, i: usize, view: Rect, focused: bool) {
        let mut rows = vec![Row::All];
        if !self.config.projects[i].design_off {
            rows.extend(std::iter::once(FILE).chain(0..FIELDS.len()).map(Row::Field));
        }
        let picking = self.picker.as_ref().is_some_and(|k| !k.closing);
        let over = self.picker.as_ref().is_some_and(|k| ui.input.cursor.is_some_and(|c| k.rect.contains(c)));
        let list = ui.well(view);
        let (name_h, apart) = (ui.px(S24), ui.px(S16));
        let mut total = 0.0;
        let tops: Vec<f32> = rows.iter().map(|&row| {
            let top = total + head(row, true).map_or(0.0, |_| name_h + apart);
            total = top + tall(ui, row);
            top
        }).collect();
        let keyed = focused && p.typing.is_none() && !picking;
        let step = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 {
            let next = p.row.map_or(0, |r| (r as i32 + step).clamp(0, rows.len() as i32 - 1) as usize);
            p.row = Some(next);
            p.scroll.target = p.scroll.target.clamp((tops[next] + tall(ui, rows[next]) - list.h).min(tops[next]), if next == 0 { 0.0 } else { tops[next] });
        }
        if let Some(n) = p.typing.filter(|&n| focused && n < rows.len() && !ui.input.keys.is_empty()) {
            p.scroll.target = p.scroll.target.clamp((tops[n] + tall(ui, rows[n]) - list.h).min(tops[n]), tops[n]);
        }
        let space = keyed && ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        let activate = keyed && (space || ui.key(NamedKey::Enter));
        let y0 = ui.scroll_top(&mut p.scroll, list, total);
        let (inset, w) = (ui.px(S8), list.w.min(ui.px(CONTENT_W) + ui.px(S8) * 2.0));
        for (n, &row) in rows.iter().enumerate() {
            let r = Rect::new(list.x, y0 + tops[n], w, tall(ui, row));
            let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            let above = Rect { y: r.y - name_h, h: name_h, ..label };
            if let Some(name) = head(row, true).filter(|_| above.intersect(&list).h >= 1.0) {
                ui.text_in(name, above, ui.px(11.0), DIM, Font::Tag, Some(list));
                ui.describe(format!("heading:{name}"), Role::Label, name, above.intersect(&list));
            }
            let shown = r.intersect(&list);
            if shown.h < 1.0 && p.typing != Some(n) {
                continue;
            }
            let hit = ui.clicked(shown) && !over;
            let picked = hit || (activate && p.row == Some(n));
            if hit {
                p.row = None;
            }
            self.design_row(ui, p, row, Cell { who: Some(i), i: n, label, r, shown, view: list, picked, focused });
            if focused && p.row == Some(n) && p.typing.is_none() {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
        self.color_picker(ui, view, focused);
    }
}

fn ui_pad(line: f32, h: f32, lines: f32) -> f32 {
    ((h - line * lines) * 0.5).round().max(0.0)
}
