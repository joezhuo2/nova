use super::source_card::since;
use super::vault_card::{Entry, entry};
use super::*;
use crate::lessons::{self, Form, Lesson, Scope, State};
use crate::rules::{Rule, Verdict};

pub(super) const LESSONS: &str = "\u{E7BE}";
pub(super) const NAME: &str = "Learn from mistakes";
pub(super) const TIP: &str = "Nova notices when you correct an agent, undo or deny something, and when a command, a check or CI fails and gets fixed. Claude Haiku reads only those moments and proposes a lesson; the ones you accept are told to later chats, on every provider. Uses a little of your Claude plan";
pub(super) const AUTO: &str = "Accept lessons without asking";
pub(super) const AUTO_TIP: &str = "While Learn from mistakes is on, new lessons are used at once, also as a permission rule, a line in NOVA.md or a skill, and a notice says so. Lessons that already wait stay for you. Remove one in More > Code > Lessons";
const EMPTY: &str = "Nothing learned yet. After you correct an agent, or it fixes something that kept failing, a lesson can wait here for you to accept";
const OFF: &str = "Off. Turned on, Nova learns from your corrections and from what goes wrong, and proposes lessons here for you to accept";
const PICK: &str = "Pick a lesson to see where it came from";
const GROUPS: [(State, &str); 4] = [(State::Waiting, "Proposed"), (State::On, "In use"), (State::Seen, "Seen in one chat so far"), (State::Idle, "Retired, not needed for a long time")];

#[derive(Default)]
pub(super) struct Card {
    open: Option<String>,
    scroll: Scroll,
    chip: Option<usize>,
    editing: Option<(String, usize)>,
}

fn target(l: &Lesson) -> &str {
    if l.form == Form::Rule { &l.pattern } else { &l.rule }
}

fn place(l: &Lesson) -> String {
    match l.scope {
        Scope::User => "Every project".into(),
        Scope::Project => crate::privacy::dir(&l.folder).to_string(),
        Scope::Model => model_label(&l.model).to_string(),
    }
}

fn deny(l: &Lesson) -> Rule {
    Rule { verdict: Verdict::Deny, pattern: l.pattern.clone(), folder: (l.scope == Scope::Project).then(|| l.folder.clone()) }
}

fn times(n: u32) -> String {
    if n == 1 { "once".into() } else { format!("{n} times") }
}

impl Shell {
    pub fn toggle_lessons(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.lessons && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { lessons: true, ..Panel::default() });
    }

    pub(super) fn switch_lessons(&mut self) {
        self.config.lessons ^= true;
        self.config.save();
        if !self.config.lessons {
            lessons::quiet(&self.lessons);
        }
    }

    pub fn lessons_fresh(&mut self) {
        let fresh: Vec<Lesson> = {
            let mut h = lessons::lock(&self.lessons);
            let ids = std::mem::take(&mut h.fresh);
            h.list.iter().filter(|l| l.state == State::Waiting && ids.contains(&l.id)).cloned().collect()
        };
        if fresh.is_empty() {
            return;
        }
        let said = if !(self.config.lessons && self.config.accept_lessons) {
            (true, "Nova learned something: a lesson waits for you in More > Code > Lessons".into())
        } else if let Some(why) = fresh.iter().filter_map(|l| self.lesson_accept(l).err()).last() {
            (false, format!("A lesson could not be used and waits for you in More > Code > Lessons: {why}"))
        } else {
            (true, "Nova learned something and uses it from now on. See or remove it in More > Code > Lessons".into())
        };
        lessons::lock(&self.lessons).said.push(said);
    }

    pub(super) fn lessons_news(&mut self) {
        let said = std::mem::take(&mut lessons::lock(&self.lessons).said);
        if let Some((ok, text)) = said.into_iter().next_back() {
            (self.notice_ok, self.notice) = (ok, Some(text));
        }
    }

    fn lesson_level(&self, l: &Lesson) -> Option<crate::instructions::Level> {
        let at = match l.scope {
            Scope::User => 0,
            Scope::Project => 1,
            Scope::Model => return None,
        };
        let roots = self.config.unified_instructions.then(|| self.memory_roots((at == 1).then_some(l.folder.as_path()))).flatten()?;
        crate::instructions::levels(&roots).into_iter().nth(at).filter(|l| l.nova.is_file())
    }

    fn lesson_plan(&self, l: &Lesson) -> String {
        match l.form {
            Form::Rule => format!("Kept as a permission rule: deny {}", l.pattern),
            Form::Skill => format!("Kept as the skill {}", l.name),
            Form::Always if !l.file.is_empty() || self.lesson_level(l).is_some() => format!("Kept as a line in {}", crate::instructions::FILE),
            Form::Always => "Told to every new chat".into(),
            Form::Memory => "Told to chats where it fits".into(),
        }
    }

    fn lesson_accept(&mut self, l: &Lesson) -> Result<String, String> {
        let mut file = String::new();
        let said = match l.form {
            Form::Rule => {
                crate::rules::check(&l.pattern, Verdict::Deny)?;
                let rule = deny(l);
                if !self.rules.contains(&rule) {
                    self.rules.push(rule);
                    crate::rules::save(&self.rules);
                }
                format!("Saved the permission rule: deny {}", l.pattern)
            }
            Form::Always => match self.lesson_level(l) {
                Some(level) => {
                    let (ok, said) = crate::instructions::said(crate::instructions::add_line(&level, &l.rule), &format!("Added to {}", crate::privacy::place(&level.nova)));
                    if !ok {
                        return Err(said);
                    }
                    file = level.nova.to_string_lossy().into_owned();
                    said
                }
                None => "Every new chat is told this lesson".into(),
            },
            Form::Skill => {
                let (scope, folder) = if l.scope == Scope::Project { (1, Some(l.folder.as_path())) } else { (0, None) };
                let dir = crate::agents::skills::dir(scope, folder, self.skills_root().as_deref()).ok_or("Could not find the skills folder")?;
                let about = if l.when.is_empty() { &l.rule } else { &l.when };
                let path = crate::agents::skills::create(&dir, &format!("{}: {about}", l.name))?;
                let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not read the new skill: {e}"))?;
                let head = text.rsplit_once("\n\n").map_or(text.as_str(), |t| t.0);
                std::fs::write(&path, format!("{head}\n\n{}\n", l.steps)).map_err(|e| format!("Could not write the skill: {e}"))?;
                file = path.to_string_lossy().into_owned();
                format!("Created the skill {}", l.name)
            }
            Form::Memory => "Chats where this lesson fits are told it from now on".into(),
        };
        lessons::lock(&self.lessons).accept(&l.id, &file)?;
        Ok(said)
    }

    fn lesson_drop(&mut self, l: &Lesson) -> Result<(), String> {
        lessons::lock(&self.lessons).change(&l.id, |x| x.state = State::Skipped)?;
        if l.state == State::On && l.form == Form::Rule {
            let rule = deny(l);
            self.rules.retain(|r| *r != rule);
            crate::rules::save(&self.rules);
        }
        let said = match l.state {
            State::On if !l.file.is_empty() => format!("Removed the lesson. What it wrote stays in {}", crate::privacy::place(Path::new(&l.file))),
            State::On => "Removed the lesson".into(),
            _ => "Skipped the lesson".into(),
        };
        self.removed(said, Undo::Lesson(Box::new(l.clone())));
        Ok(())
    }

    pub(super) fn lesson_back(&mut self, l: Lesson) -> String {
        if l.state == State::On && l.form == Form::Rule && !self.rules.contains(&deny(&l)) {
            self.rules.push(deny(&l));
            crate::rules::save(&self.rules);
        }
        let id = l.id.clone();
        match lessons::lock(&self.lessons).change(&id, |x| *x = l) {
            Ok(()) => "Put back the lesson".into(),
            Err(e) => e,
        }
    }

    pub(super) fn lessons_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        let (size, small, bar, row, gap) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(ROW + 18.0), ui.px(S8));
        let all = lessons::lock(&self.lessons).list.clone();
        let groups: Vec<(&str, Vec<&Lesson>)> = GROUPS.iter().map(|(s, name)| (*name, all.iter().rev().filter(|l| l.state == *s).collect::<Vec<_>>())).filter(|g| !g.1.is_empty()).collect();
        let rows: Vec<&Lesson> = groups.iter().flat_map(|g| g.1.iter().copied()).collect();
        if self.lessons_view.open.as_ref().is_some_and(|id| !rows.iter().any(|l| l.id == *id)) {
            (self.lessons_view.open, self.lessons_view.editing) = (None, None);
        }
        if self.lessons_view.editing.as_ref().is_some_and(|e| e.1 != p.input) {
            self.lessons_view.editing = None;
        }
        let editing = self.lessons_view.editing.is_some();
        let narrow = area.w < ui.px(500.0);
        let list_w = match (narrow, self.lessons_view.open.is_some()) {
            (true, true) => 0.0,
            (true, false) => area.w,
            _ if rows.is_empty() => area.w,
            _ => (area.w * 0.4).clamp(ui.px(220.0), ui.px(360.0)),
        };
        if list_w > 0.0 {
            let view = ui.well(Rect { w: list_w, ..area });
            let top = Rect { h: bar, ..view };
            let inner = Rect { x: top.x + gap, w: top.w - gap * 2.0, ..top };
            if ui.hovered(top) {
                ui.fill(top, ui.px(ROUND), HOVER);
            }
            let track = switch_track(ui, inner.x + inner.w, top);
            ui.switch("switch:lessons-card", track, self.config.lessons, super::super::KEY);
            row_name(ui, NAME, inner, track.x, TEXT, view);
            ui.hint(top, TIP);
            ui.describe("lessons-switch", Role::CheckBox, NAME, top);
            if let Some(a) = ui.access.last_mut() {
                a.value = Some(if self.config.lessons { "on" } else { "off" }.into());
            }
            if ui.clicked(top) {
                self.switch_lessons();
            }
            let list = Rect { y: view.y + bar + ui.px(S4), h: (view.h - bar - ui.px(S4)).max(0.0), ..view };
            if rows.is_empty() {
                let text = if self.config.lessons { EMPTY } else { OFF };
                let w = list.w - gap * 2.0;
                let h = ui.wrapped_height(text, size, w);
                let y0 = ui.scroll_top(&mut p.scroll, list, h + gap);
                ui.wrapped(text, Vec2::new(list.x + gap, y0 + gap), size, DIM, Font::Text, w, Some(list));
                ui.describe("lessons-none", Role::Label, text, Rect::new(list.x + gap, y0 + gap, w, h).intersect(&list));
                return;
            }
            let free = focused && !editing;
            let step = if free { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
            if step != 0 {
                p.row = Some(p.row.map_or(0, |r| (r as i32 + step).clamp(0, rows.len() as i32 - 1) as usize));
            }
            let enter = free && self.lessons_view.chip.is_none() && p.row.is_some() && ui.key(NamedKey::Enter);
            let head = ui.px(S24);
            let content = (head + gap) * groups.len() as f32 + row * rows.len() as f32;
            let tops: Vec<f32> = groups.iter().scan((0.0, 0), |(y, n), g| {
                let own: Vec<f32> = (0..g.1.len()).map(|k| *y + head + row * k as f32).collect();
                (*y, *n) = (*y + head + gap + row * g.1.len() as f32, *n + 1);
                Some(own)
            }).flatten().collect();
            if let Some(y) = p.row.filter(|_| step != 0).and_then(|r| tops.get(r)) {
                p.scroll.target = p.scroll.target.min(y - head).max(y + row - list.h).max(0.0);
            }
            let y0 = ui.scroll_top(&mut p.scroll, list, content);
            let mut k = 0;
            for (name, own) in &groups {
                let y = y0 + tops[k] - head;
                let at = Rect::new(list.x + gap, y, list.w - gap * 2.0, head);
                if at.intersect(&list).h >= 1.0 {
                    let fitted = ui.fit(name, small, Font::Text, at.w);
                    ui.text_in(&fitted, at, small, DIM, Font::Text, Some(list));
                    ui.describe(format!("lessons-group:{name}"), Role::Label, *name, at.intersect(&list));
                }
                for l in own {
                    let at = Rect::new(list.x, y0 + tops[k], list.w, row);
                    let (i, side) = (k, place(l));
                    k += 1;
                    if at.intersect(&list).h < 1.0 {
                        continue;
                    }
                    let e = Entry { key: format!("lesson:{i}"), text: &l.rule, side: &side, about: if l.when.is_empty() { "Every task" } else { &l.when }, tip: l.rule.clone(), lit: focused && p.row == Some(i), open: self.lessons_view.open.as_ref() == Some(&l.id) };
                    if entry(ui, at, list, e) || (enter && p.row == Some(i)) {
                        p.row = Some(i);
                        self.lessons_view = Card { open: Some(l.id.clone()), ..Card::default() };
                    }
                }
            }
            ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
        }
        let space = if list_w > 0.0 { ui.px(S8 + S32) } else { 0.0 };
        let side = Rect { x: area.x + list_w + space, w: area.w - list_w - space, ..area };
        if side.w < ui.px(40.0) {
            return;
        }
        match self.lessons_view.open.as_ref().and_then(|id| rows.iter().find(|l| l.id == *id)) {
            Some(l) => {
                p.scroll.content = p.scroll.content.max(ui.px(440.0));
                self.lesson_detail(ui, p, side, focused, l, &all);
            }
            None => {
                let view = ui.well(side);
                let fitted = ui.fit(PICK, size, Font::Text, view.w);
                ui.text_in(&fitted, Rect { h: bar, ..view }, size, DIM, Font::Text, Some(view));
                ui.describe("lessons-pick", Role::Label, PICK, Rect { h: bar, ..view });
            }
        }
    }

    fn lesson_detail(&mut self, ui: &mut Ui, p: &mut Panel, side: Rect, focused: bool, l: &Lesson, all: &[Lesson]) {
        let view = ui.well(side);
        let (size, small, bar, gap) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(S8));
        let editing = self.lessons_view.editing.as_ref().is_some_and(|e| e.0 == l.id);
        let top = Rect { h: bar, ..view };
        let shut = icon_chip(ui, "lessons-shut", CROSS, top.x + top.w, top, view);
        ui.hint(shut, "Close the lesson");
        ui.describe("lessons-shut", Role::Button, "Close the lesson", shut);
        let head = match l.state {
            State::Waiting => "Proposed lesson",
            State::On => "Lesson in use",
            State::Seen => "Seen in one chat so far",
            _ => "Retired lesson",
        };
        let fitted = ui.fit(head, ui.px(14.0), Font::Title, shut.x - gap - top.x);
        ui.text_in(&fitted, top, ui.px(14.0), TEXT, Font::Title, Some(view));
        ui.describe("lessons-head", Role::Heading, head, top);
        let foot = Rect { y: view.y + view.h - bar, h: bar, ..view };
        let mut body = Rect { y: top.y + top.h, h: (foot.y - gap - top.y - top.h).max(0.0), ..view };
        if editing {
            let line = (size * LINE).round();
            let field = Rect { h: line * 5.0 + gap * 2.0, ..body };
            ui.fill(field, ui.px(ROUND), super::super::KEY);
            let inner = Rect::new(field.x + gap, field.y + gap, field.w - gap * 2.0, field.h - gap * 2.0);
            ui.describe("lessons-field", Role::TextInput, "The lesson's text, Enter saves it, Esc cancels", field);
            let value = ui.spoken(p.input);
            if let Some(a) = ui.access.last_mut() {
                a.value = Some(value);
            }
            let (save, cancel) = (focused && ui.key(NamedKey::Enter), focused && ui.key(NamedKey::Escape));
            if focused { ui.input_field(p.input, inner, size) } else { ui.input_text(p.input, inner, size) }
            let text = ui.inputs[p.input].text();
            lessons::lock(&self.lessons).draft(&l.id, if text == target(l) { "" } else { &text });
            if save || cancel {
                self.lesson_edited(ui, p, l, save);
            }
            body = Rect { y: field.y + field.h + gap, h: (body.h - field.h - gap).max(0.0), ..body };
        }
        let mut lines: Vec<(String, [u8; 4])> = Vec::new();
        if !editing || l.form == Form::Rule {
            lines.push((l.rule.clone(), TEXT));
        }
        if !l.when.is_empty() {
            lines.push((format!("When: {}", l.when), TEXT));
        }
        lines.push((format!("{}. {}", self.lesson_plan(l), match l.scope {
            Scope::User => "Applies to every project".to_string(),
            _ => format!("Applies only to {}", place(l)),
        }), TEXT));
        lines.extend(l.steps.lines().filter(|s| !s.trim().is_empty()).map(|s| (s.to_string(), DIM)));
        if let Some(old) = all.iter().find(|x| x.id == l.replaces) {
            lines.push((format!("Replaces: {}", old.rule), DIM));
        }
        lines.push((format!("Why: {}", l.why), DIM));
        let count = |n: usize| if n == 1 { "1 chat".to_string() } else { format!("{n} chats") };
        lines.push((format!("Learned {} from {}", since(crate::context::now(), l.at), count(l.chats.len())), DIM));
        if l.state == State::On && l.file.is_empty() && l.form != Form::Rule {
            let back = if l.back + l.missed > 0 { format!(". The mistake came back {}", times(l.back + l.missed)) } else { String::new() };
            lines.push((format!("{}{back}", if l.shown == 0 { "Not told to a chat yet".to_string() } else { format!("Told to chats {}", times(l.shown)) }), DIM));
        } else if l.state == State::On && l.back + l.missed > 0 {
            lines.push((format!("The mistake came back {}", times(l.back + l.missed)), DIM));
        }
        let heights: Vec<f32> = lines.iter().map(|t| ui.wrapped_height(&t.0, size, body.w) + gap).collect();
        let mut y = ui.scroll_top(&mut self.lessons_view.scroll, body, heights.iter().sum());
        for (i, ((text, tone), h)) in lines.iter().zip(&heights).enumerate() {
            let at = Rect::new(body.x, y, body.w, *h);
            y += h;
            let shown = at.intersect(&body);
            if shown.h >= 1.0 {
                ui.wrapped(text, Vec2::new(at.x, at.y), size, *tone, Font::Text, body.w, Some(body));
                ui.describe(format!("lessons-line:{i}"), Role::Label, text.as_str(), shown);
            }
        }
        ui.scroll_cue(self.lessons_view.scroll.pos, self.lessons_view.scroll.content, body);
        if ui.clicked(shut) {
            self.lessons_view = Card::default();
            return;
        }
        let edit = ("Edit", "Change the text; an unfinished edit is kept");
        let chips: Vec<(&str, &str)> = match l.state {
            _ if editing => vec![("Save", "Keeps the changed text"), ("Cancel", "Leaves the lesson as it was")],
            State::On if l.file.is_empty() && l.form != Form::Rule => vec![edit, ("Remove", "Later chats are no longer told this")],
            State::On => vec![("Remove", if l.form == Form::Rule { "Removes the permission rule too" } else { "Nova forgets the lesson; what it wrote stays in its file" })],
            State::Idle => vec![("Use again", "Later chats are told this again"), ("Remove", "Nova does not propose it again")],
            _ => vec![("Accept", "Nova uses it from now on"), edit, ("Skip", "Nova does not propose it again")],
        };
        if focused && ui.key(NamedKey::Tab) {
            self.lessons_view.chip = Some(self.lessons_view.chip.map_or(0, |c| (c + 1) % chips.len()));
        }
        let pressed = self.lessons_view.chip.filter(|_| focused && ui.key(NamedKey::Enter));
        let (mut right, mut word) = (foot.x + foot.w, pressed.and_then(|k| chips.get(k)).map(|c| c.0));
        for (k, (name, tip)) in chips.iter().enumerate().rev() {
            if focused && self.lessons_view.chip == Some(k) {
                let w = ui.measure(name, small, Font::Text) + ui.px(S16);
                let ring = Rect::new(right - w, foot.y + ui.px(S4), w, foot.h - ui.px(S8));
                let line = ui.px(2.0);
                ui.fill(Rect::new(ring.x - line, ring.y - line, ring.w + line * 2.0, ring.h + line * 2.0), ui.px(ROUND) + line, SELECTED);
            }
            let c = word_chip(ui, name, right, foot, view);
            ui.hint(c, tip);
            ui.describe(format!("lessons-{}", name.to_lowercase().replace(' ', "-")), Role::Button, format!("{name}: {}", l.rule), c);
            if ui.clicked(c) {
                word = Some(name);
            }
            right = c.x - gap;
        }
        let Some(word) = word else { return };
        self.lessons_view.chip = None;
        let done = match word {
            "Save" | "Cancel" => return self.lesson_edited(ui, p, l, word == "Save"),
            "Edit" => {
                ui.set_input(p.input, if l.draft.is_empty() { target(l) } else { &l.draft });
                self.lessons_view.editing = Some((l.id.clone(), p.input));
                return;
            }
            "Skip" | "Remove" => self.lesson_drop(l).map(|()| None),
            _ => self.lesson_accept(l).map(Some),
        };
        match done {
            Ok(Some(said)) => (self.notice_ok, self.notice) = (true, Some(said)),
            Ok(None) => (self.lessons_view, p.row) = (Card::default(), None),
            Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
        }
    }

    fn lesson_edited(&mut self, ui: &mut Ui, p: &Panel, l: &Lesson, save: bool) {
        let text = ui.inputs[p.input].text().split_whitespace().collect::<Vec<_>>().join(" ");
        let bad = match l.form {
            _ if !save => None,
            _ if text.is_empty() => Some("Write the lesson first, or press Esc to cancel".to_string()),
            Form::Rule => crate::rules::check(&text, Verdict::Deny).err(),
            _ if text.chars().count() > lessons::RULE_CHARS => Some(format!("Keep a lesson under {} characters", lessons::RULE_CHARS)),
            _ => None,
        };
        if let Some(why) = bad {
            return (self.notice_ok, self.notice) = (false, Some(why));
        }
        let done = lessons::lock(&self.lessons).change(&l.id, |x| {
            x.draft.clear();
            match (save, x.form) {
                (false, _) => {}
                (_, Form::Rule) => x.pattern = text,
                _ => x.rule = text,
            }
        });
        if let Err(e) = done {
            return (self.notice_ok, self.notice) = (false, Some(e));
        }
        self.lessons_view.editing = None;
        ui.set_input(p.input, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(ui: &mut Ui, shell: &mut Shell, size: Vec2, keys: Vec<Key>, at: Option<Vec2>) {
        ui.begin(size, 1.0, 0.016);
        ui.input.keys = keys;
        (ui.input.cursor, ui.input.pressed) = (at, at.is_some());
        shell.build(ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
    }

    fn settle(ui: &mut Ui, shell: &mut Shell) {
        (0..60).for_each(|_| draw(ui, shell, Vec2::new(1280.0, 800.0), Vec::new(), None));
    }

    fn has(ui: &Ui, key: &str) -> bool {
        ui.access.iter().any(|a| a.key == key)
    }

    fn click(ui: &mut Ui, shell: &mut Shell, key: &str) {
        settle(ui, shell);
        let r = ui.access.iter().find(|a| a.key == key).unwrap_or_else(|| panic!("no {key} in {:?}", ui.access.iter().map(|a| &a.key).collect::<Vec<_>>())).rect;
        draw(ui, shell, Vec2::new(1280.0, 800.0), Vec::new(), Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)));
        settle(ui, shell);
    }

    #[test]
    fn a_lesson_is_edited_accepted_removed_and_put_back() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_lessons(&mut ui);
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "lessons-none" && a.label == OFF));
        click(&mut ui, &mut shell, "lessons-switch");
        assert!(shell.config.lessons && ui.access.iter().any(|a| a.key == "lessons-none" && a.label == EMPTY));
        let base = Lesson { state: State::Waiting, scope: Scope::Project, folder: "/work/api".into(), why: "It rewrote 100 files".into(), when: "formatting".into(), ..Lesson::default() };
        lessons::lock(&shell.lessons).list = vec![
            Lesson { id: "r".into(), form: Form::Rule, rule: "Never run cargo fmt".into(), pattern: "Bash(cargo fmt:*)".into(), ..base.clone() },
            Lesson { id: "m".into(), rule: "Tests need release".into(), ..base.clone() },
        ];
        click(&mut ui, &mut shell, "lesson:0");
        click(&mut ui, &mut shell, "lessons-edit");
        let input = shell.top().input;
        assert_eq!(ui.inputs[input].text(), "Tests need release");
        ui.set_input(input, "Tests need the release build");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "lesson:1");
        assert!(!has(&ui, "lessons-field") && lessons::lock(&shell.lessons).list[1].draft == "Tests need the release build", "a half-done edit is kept");
        click(&mut ui, &mut shell, "lessons-accept");
        assert_eq!(shell.rules, [Rule { verdict: Verdict::Deny, pattern: "Bash(cargo fmt:*)".into(), folder: Some("/work/api".into()) }]);
        click(&mut ui, &mut shell, "lessons-remove");
        assert!(shell.rules.is_empty() && lessons::lock(&shell.lessons).list[0].state == State::Skipped);
        shell.take_back(&mut ui);
        assert!(shell.rules.len() == 1 && lessons::lock(&shell.lessons).list[0].state == State::On);
        click(&mut ui, &mut shell, "lesson:0");
        click(&mut ui, &mut shell, "lessons-edit");
        draw(&mut ui, &mut shell, Vec2::new(1280.0, 800.0), vec![Key::Named(NamedKey::Enter)], None);
        settle(&mut ui, &mut shell);
        assert_eq!(lessons::lock(&shell.lessons).list[1].rule, "Tests need the release build");
        click(&mut ui, &mut shell, "lessons-accept");
        assert_eq!(lessons::lock(&shell.lessons).list[1].state, State::On);
        click(&mut ui, &mut shell, "lessons-switch");
        assert!(!shell.config.lessons && has(&ui, "lesson:0"), "off, but the kept lessons stay in sight");
    }

    #[test]
    fn new_lessons_are_accepted_by_themselves_only_when_switched_on() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { lessons: true, ..Config::default() });
        let rule = |id: &str, pattern: &str| Lesson { id: id.into(), state: State::Waiting, form: Form::Rule, rule: "Never run it".into(), pattern: pattern.into(), ..Lesson::default() };
        let come = |shell: &mut Shell, l: Lesson| {
            let mut h = lessons::lock(&shell.lessons);
            h.fresh.push(l.id.clone());
            h.list.push(l);
            drop(h);
            shell.lessons_fresh();
            let h = lessons::lock(&shell.lessons);
            (h.list.last().unwrap().state, h.said.last().unwrap().0)
        };
        assert_eq!(come(&mut shell, rule("a", "Bash(cargo fmt:*)")), (State::Waiting, true));
        shell.config.accept_lessons = true;
        assert_eq!(come(&mut shell, rule("b", "Bash(git push:*)")), (State::On, true));
        assert_eq!(shell.rules.iter().map(|r| r.pattern.as_str()).collect::<Vec<_>>(), ["Bash(git push:*)"], "one that already waited stays for the user");
        assert_eq!(come(&mut shell, rule("c", "Bash(")), (State::Waiting, false), "one that cannot be used waits and says why");
        shell.config.lessons = false;
        assert_eq!(come(&mut shell, rule("d", "Bash(rm:*)")).0, State::Waiting);
    }

    #[test]
    fn the_smallest_window_shows_every_tab_of_the_code_card_whole() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        shell.toggle_lessons(&mut ui);
        (0..60).for_each(|_| draw(&mut ui, &mut shell, Vec2::new(640.0, 420.0), Vec::new(), None));
        let tabs: Vec<f32> = ui.access.iter().filter(|a| a.key.starts_with("group-tab:")).map(|a| a.rect.h).collect();
        assert!(tabs.len() == 9 && tabs.iter().all(|h| *h == tabs[0]), "{tabs:?}");
    }
}
