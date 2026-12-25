use super::*;

const SHOWN: usize = 4;

pub(super) struct Leave {
    update: bool,
    closing: bool,
}

impl Shell {
    pub fn ask_leave(&mut self, ui: &mut Ui, update: bool) {
        ui.ring = None;
        self.leave = Some(Leave { update, closing: false });
    }

    pub(super) fn leaving(&self) -> bool {
        self.leave.as_ref().is_some_and(|l| !l.closing)
    }

    pub(super) fn leave_card(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let mut leave = self.leave.take()?;
        let live = !leave.closing;
        let e = bezier(EASE, ui.transition("leave", live, if live { BASE } else { FAST }));
        let demo = self.repos.demo.is_some();
        let busy: Vec<&Agent> = v.store.agents.iter().filter(|a| a.busy() && a.parent.is_none() && (demo || (v.live)(&a.id))).collect();
        let verb = if leave.update { "Update" } else { "Quit" };
        let title = ui.counted("leave", [busy.len() as f64], |[n]| match n as usize {
            0 => "Your agents have finished".to_string(),
            1 => "1 agent is still running".to_string(),
            n => format!("{n} agents are still running"),
        });
        let about = match (leave.update, busy.len()) {
            (true, 0) => "Nova updates, then opens again.",
            (true, 1) => "Updating stops it, then Nova opens again.",
            (true, _) => "Updating stops them, then Nova opens again.",
            (false, 0) => "Nothing is left to stop.",
            (false, 1) => "Quitting Nova stops it.",
            (false, _) => "Quitting Nova stops them.",
        };
        let yes = if busy.is_empty() { verb.to_string() } else { format!("{verb} anyway") };
        let mut names: Vec<String> = busy.iter().take(SHOWN).map(|a| if a.title.is_empty() { "Untitled agent".into() } else { crate::privacy::agent(a).into_owned() }).collect();
        if busy.len() > SHOWN {
            names.push(ui.counted("leave:more", [(busy.len() - SHOWN) as f64], |[n]| format!("and {n} more")));
        }

        let (pad, size, row, gap) = (ui.px(S24), ui.px(13.0), ui.px(ROW_LIST), ui.px(S8));
        let w = (ui.size.x - ui.px(24.0)).min(ui.px(400.0));
        let list = if names.is_empty() { 0.0 } else { names.len() as f32 * row + gap * 2.0 };
        let h = pad * 2.0 + ui.px(24.0) + ui.px(S24) + list + gap * 2.0 + ui.px(ROW);
        let r = Rect::new(((ui.size.x - w) * 0.5).round(), ((ui.size.y - h) * 0.5 - (1.0 - e) * ui.px(8.0)).round(), w, h);
        let alpha = ui.alpha;
        ui.panel(r, ui.px(ROUND_CARD), e);
        ui.occlude(r);
        ui.hits.push(Rect::new(0.0, 0.0, ui.size.x, ui.size.y));
        ui.alpha *= e;
        let first = ui.access.len();
        let inner = Rect::new(r.x + pad, r.y + pad, r.w - pad * 2.0, ui.px(24.0));
        ui.text_in(&title, inner, ui.px(16.0), TEXT, Font::Text, Some(r));
        ui.describe("leave:title", Role::Label, format!("{title}. {about}"), inner);
        ui.text_in(about, Rect { y: inner.y + inner.h, h: ui.px(22.0), ..inner }, size, DIM, Font::Text, Some(r));
        let mut y = inner.y + inner.h + ui.px(S24) + gap;
        for (i, name) in names.iter().enumerate() {
            let line = Rect { y, h: row, ..inner };
            ui.text_in(name, line, size, if i < SHOWN { TEXT } else { DIM }, Font::Text, Some(line));
            ui.describe(format!("leave:agent:{i}"), Role::Label, name.clone(), line);
            y += row;
        }
        let bottom = r.y + r.h - pad - ui.px(ROW);
        let (go, sure) = super::super::ask::button(ui, r.x + r.w - pad, bottom, &yes, true, "leave:yes");
        let (_, not) = super::super::ask::button(ui, go.x - gap, bottom, "Not now", false, "leave:no");
        ui.alpha = alpha;
        if live {
            ui.scope(first, true);
        }
        let away = ui.input.pressed && !ui.input.cursor.is_some_and(|p| r.contains(p));
        let done = live && sure;
        leave.closing |= done || (live && (not || away || ui.key(NamedKey::Escape)));
        let update = leave.update;
        if live || e > 0.0 {
            self.leave = Some(leave);
        }
        done.then_some(Action::Leave(update))
    }
}
