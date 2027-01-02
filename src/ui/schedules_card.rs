use super::source_card::shown as shown_title;
use super::*;

const NEW: &str = "New chat each time";
const KEEP: &str = "Keep one chat";
const HERE: &str = "Continue this chat";

impl Shell {
    pub(super) fn schedules_card(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        let (size, small, line) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let row = line * 2.0 + ui.px(S4);
        let view = ui.well(area);
        if self.config.schedules.is_empty() {
            let none = "Nothing scheduled. Type /schedule every 30m PROMPT or /schedule daily 09:00 PROMPT in a chat to continue it, or /schedule new every 30m PROMPT to start a new chat each time. To run one when something happens, type /schedule on ci-failed PROMPT, or comment, issue, chat-done or signal:NAME in place of ci-failed";
            let inset = ui.px(S8);
            let h = ui.wrapped_height(none, size, view.w - inset * 2.0) + inset * 2.0;
            ui.wrapped(none, Vec2::new(view.x + inset, view.y + inset), size, DIM, Font::Text, view.w - inset * 2.0, Some(view));
            ui.describe("schedules-none", Role::Label, none, Rect { h, ..view }.intersect(&view));
            (p.scroll.content, p.menu) = (h, None);
            return None;
        }
        let now = crate::util::now();
        let mut open = p.from.as_deref().and_then(|id| v.store.get(id));
        while let Some(up) = open.and_then(|a| a.parent.as_deref()).and_then(|id| v.store.get(id)) {
            open = Some(up);
        }
        let open = open.map(|a| (a.id.clone(), shown_title(a)));
        let mut soonest: Vec<usize> = (0..self.config.schedules.len()).collect();
        soonest.sort_by_key(|&i| self.config.schedules[i].next);
        let under = p.menu.as_ref().is_some_and(|m| ui.input.cursor.is_some_and(|c| m.2.rect.contains(c)));
        let (mut removed, mut retry, mut go) = (None, None, None);
        let mut y = ui.scroll_top(&mut p.scroll, view, soonest.len() as f32 * row);
        for i in soonest {
            let s = &self.config.schedules[i];
            let r = Rect::new(view.x, y, view.w, row);
            y += row;
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            if ui.hovered(shown) && !under {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let (top, low) = (Rect { h: line, ..r }, Rect { y: r.y + line - ui.px(S4), h: line, ..r });
            let kill = Rect::new(r.x + r.w - ui.px(30.0), r.y + ui.px(S4), ui.px(26.0), line - ui.px(S8));
            let at = Rect { x: r.x + ui.px(S8), w: r.w - ui.px(46.0), ..top };
            ui.text_in(CLOCK, at, small, DIM, Font::Icon, Some(shown));
            let prompt = inspect::short(&s.prompt, 200);
            let next = if s.waiting.is_some() { "waiting for its chat".to_string() } else if matches!(s.when, crate::schedule::When::On(_)) { "watching".to_string() } else { format!("in {}", inspect::ago(ui.count_until(&format!("schedule:{i}:{}", s.prompt), s.next, now).saturating_sub(now))) };
            let side = ui.fit(&format!("{} · {next}", s.when.shown()), small, Font::Text, at.w * 0.45);
            let sw = ui.measure(&side, small, Font::Text);
            let name = Rect { x: at.x + ui.px(S24), w: (at.w - ui.px(S32) - sw).max(0.0), ..at };
            let fitted = ui.fit(&prompt, size, Font::Text, name.w);
            ui.text_in(&fitted, name, size, TEXT, Font::Text, Some(name.intersect(&shown)));
            let tail = Rect { x: at.x + at.w - sw, w: sw, ..at };
            ui.text_in(&side, tail, small, DIM, Font::Text, Some(tail.intersect(&shown)));

            let bound = s.bound();
            let chat = bound.map(|id| v.store.get(id).map_or_else(|| crate::privacy::chat(id, &s.title).into_owned(), shown_title)).map(|t| if t.is_empty() { "Untitled agent".into() } else { t });
            let place = s.folder.as_deref().and_then(crate::config::folder_shown).unwrap_or("a scratch folder".into());
            let how = match (&chat, &s.chat) {
                (Some(t), _) => format!("continues {t}"),
                (None, Some(_)) => format!("the next run starts the chat it keeps, in {place} with {}", model_label(&s.model)),
                (None, None) => format!("a new chat each time, in {place} with {}", model_label(&s.model)),
            };
            let why = s.failed.as_ref().map(|e| crate::schedule::said(s.folder.as_deref(), e));
            let failed = why.as_ref().map_or(String::new(), |e| format!(". Did not run: {e}"));
            let whole: String = s.prompt.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect();
            let hit = Rect { w: kill.x - r.x, ..top }.intersect(&view);
            let about = format!("{whole}\n{}, {next}, {how}{failed}", s.when.shown());
            ui.describe(format!("schedule:{i}"), if bound.is_some() { Role::Button } else { Role::Label }, format!("{prompt}, {}, {next}, {how}{failed}", s.when.shown()), hit);

            let value = match bound {
                _ if s.chat.is_none() => NEW,
                Some(id) if open.as_ref().is_some_and(|o| o.0 == id) => HERE,
                _ => KEEP,
            };
            let cw = ui.measure(value, small, Font::Text) + ui.px(S8 * 3.0 + 10.0);
            let chip = choice_chip(ui, value, Rect { x: name.x, w: cw, ..low }, low, view);
            let press = ui.reach(chip).intersect(&view);
            if !ui.hovered(press) {
                ui.hint(shown, &about);
            } else if !under {
                ui.fill(chip.intersect(&view), ui.px(ROUND), HOVER);
            }
            let node = ui.access.len();
            ui.describe(format!("schedule-chat:{i}"), Role::ComboBox, format!("Chat for: {prompt}"), press);
            ui.access[node].value = Some(value.into());
            if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i) {
                m.1 = chip;
            }
            let picked = ui.clicked(press) && !under;
            if picked {
                let sel = match value {
                    NEW => 0,
                    KEEP => 1,
                    _ => 2,
                };
                match &mut p.menu {
                    Some(m) if m.0 == i && !m.2.closing => m.2.closing = true,
                    _ => p.menu = Some((i, chip, Menu { sel, ..Menu::default() })),
                }
            }
            let mut right = r.x + r.w - ui.px(S8);
            let tried = right - ui.measure("Try again", small, Font::Text) - ui.px(S8 * 3.0);
            let mut named = Rect::default();
            if s.failed.is_some() {
                let c = word_chip(ui, "Try again", right, low, view);
                right = c.x - ui.px(S8);
                ui.hint(c, "Run this prompt now");
                ui.describe(format!("retry-schedule:{i}"), Role::Button, format!("Try again: {prompt}"), c.intersect(&view));
                if ui.clicked(c) && !under {
                    retry = Some(i);
                }
            }
            let mut x = chip.x + chip.w + ui.px(S8);
            if let Some(t) = &chat {
                let left = (right - x).max(0.0);
                let room = why.as_ref().map_or(left, |e| (left - ui.measure(e, small, Font::Text) - ui.px(S12)).max(left * 0.3));
                let t = ui.fit(t, small, Font::Text, room);
                ui.text_in(&t, Rect { x, w: room, ..low }, small, TEXT, Font::Text, Some(view));
                let tw = ui.measure(&t, small, Font::Text);
                named = Rect { x, w: tw.min(tried - x).max(0.0), ..low }.intersect(&view);
                x += tw + ui.px(S12);
            }
            if let Some(e) = &why {
                let room = (right - x).max(0.0);
                let e = ui.fit(e, small, Font::Text, room);
                ui.text_in(&e, Rect { x, w: room, ..low }, small, crate::ui::AMBER, Font::Text, Some(view));
            }

            ui.button(kill);
            let cut = ui.reach(kill);
            if ui.clicked(cut) && !under {
                removed = Some(i);
            } else if let Some(id) = bound.filter(|_| (ui.clicked(hit) || ui.clicked(named)) && !under && !picked) {
                go = Some(id.to_string());
            }
            let w = ui.measure(CROSS, small, Font::Icon);
            ui.text_in(CROSS, Rect { x: kill.x + (kill.w - w) * 0.5, ..kill }, small, DIM, Font::Icon, Some(shown));
            ui.hint(cut, "Remove this schedule");
            ui.describe(format!("remove-schedule:{i}"), Role::Button, format!("Remove the schedule: {prompt}"), cut.intersect(&view));
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        if let Some((i, anchor, mut menu)) = p.menu.take().filter(|m| m.0 < self.config.schedules.len()) {
            let mut items = vec![NEW.to_string(), KEEP.to_string()];
            items.extend(open.as_ref().map(|o| format!("{HERE}\t{}", inspect::short(&o.1, 40))));
            match ui.menu(&mut menu, anchor, false, ui.px(160.0), &items) {
                Some(k) => {
                    menu.closing = true;
                    let s = &mut self.config.schedules[i];
                    match k {
                        0 => s.aim(None),
                        1 if s.failed.is_none() && s.chat.is_some() && s.bound() != open.as_ref().map(|o| o.0.as_str()) => {}
                        1 => s.aim(Some(Default::default())),
                        _ => s.aim(open),
                    }
                    self.config.save();
                }
                None if !menu.closing && (!focused || ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                p.menu = Some((i, anchor, menu));
            }
        }
        if let Some(i) = retry {
            let s = &mut self.config.schedules[i];
            (s.failed, s.waiting) = (None, Some(now));
            self.config.save();
        }
        if let Some(i) = removed {
            let s = self.config.schedules.remove(i);
            p.menu = None;
            self.config.save();
            self.removed(format!("Removed the schedule: {}", inspect::short(&s.prompt.replace('\n', " "), 40)), Undo::Schedule(i, s));
        }
        go.map(Action::Open)
    }
}
