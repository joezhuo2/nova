use super::*;

pub(super) struct Leave {
    update: bool,
    closing: bool,
}

pub(super) fn wide_button(ui: &mut Ui, r: Rect, label: &str, primary: bool) -> bool {
    let size = ui.px(13.0);
    ui.fill(r, ui.px(ROUND), if primary { ACTION_FILL } else { super::super::KEY });
    let clicked = ui.button(r);
    let w = ui.measure(label, size, Font::Text);
    ui.text_in(label, Rect { x: (r.x + (r.w - w) * 0.5).round(), ..r }, size, TEXT, Font::Text, None);
    clicked
}

impl Shell {
    pub fn ask_leave(&mut self, ui: &mut Ui, update: bool) {
        ui.ring = None;
        ui.transition("leave", false, BASE);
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
        let title = format!("{verb} Nova?");
        let edits = self.unsaved();
        let about = ui.counted("leave", [busy.len() as f64], |[n]| {
            let agents = if n as usize == 1 { "1 agent".to_string() } else { format!("{n} agents") };
            match (n as usize, leave.update) {
                (0, _) if edits => "An edited file is not saved yet.".to_string(),
                (0, _) => "Your agents have finished.".to_string(),
                (_, _) if edits => format!("Stops {agents} and loses file edits."),
                (_, true) => format!("Stops {agents}, then opens again."),
                (_, false) => format!("This stops {agents}."),
            }
        });

        let (pad, size, gap) = (ui.px(S24), ui.px(13.0), ui.px(S8));
        let (glow, line, high) = (ui.px(S32), ui.px(S24), ui.px(ROW));
        let w = (ui.size.x - ui.px(S24)).min(ui.px(288.0));
        let h = pad * 2.0 + glow + ui.px(S12) + line * 2.0 + ui.px(S24) + high * 2.0 + gap;
        let r = Rect::new(((ui.size.x - w) * 0.5).round(), ((ui.size.y - h) * 0.5 + (1.0 - e) * ui.px(8.0)).round(), w, h);
        let alpha = ui.alpha;
        ui.fill(Rect::new(0.0, 0.0, ui.size.x, ui.size.y), 0.0, veil(super::super::SCRIM, 0.5 * e));
        ui.popup(r, ui.px(ROUND_CARD), e);
        ui.occlude(r);
        ui.hits.push(Rect::new(0.0, 0.0, ui.size.x, ui.size.y));
        ui.alpha *= e;
        let first = ui.access.len();
        let inner = Rect::new(r.x + pad, r.y + pad, r.w - pad * 2.0, line);
        for step in (0..=12).rev() {
            let d = ui.px(5.0 + step as f32);
            let tint = if step == 0 { super::super::ORBIT_CORE } else { veil(super::super::ORBIT_GLOW, 0.03) };
            ui.fill(Rect::new(r.x + r.w * 0.5 - d, inner.y + glow * 0.5 - d, d * 2.0, d * 2.0), d, tint);
        }
        let mut y = inner.y + glow + ui.px(S12);
        for (text, size, tone, font) in [(&title, ui.px(16.0), TEXT, Font::Title), (&about, size, DIM, Font::Text)] {
            let wide = ui.measure(text, size, font);
            ui.text_in(text, Rect { x: (r.x + (r.w - wide) * 0.5).round(), y, ..inner }, size, tone, font, Some(r));
            y += line;
        }
        ui.describe("leave:title", Role::Label, format!("{title} {about}"), Rect { y: inner.y + glow + ui.px(S12), h: line * 2.0, ..inner });
        y += ui.px(S24);
        let go = Rect { y, h: high, ..inner };
        let sure = wide_button(ui, go, verb, true);
        ui.describe("leave:yes", Role::Button, verb, go);
        let stay = Rect { y: y + high + gap, ..go };
        let not = wide_button(ui, stay, "Not now", false);
        ui.describe("leave:no", Role::Button, "Not now", stay);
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
