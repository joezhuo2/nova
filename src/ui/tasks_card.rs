use super::*;

impl Shell {
    pub fn toggle_tasks(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.tasks && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.focus_on(ui, "", Panel { tasks: true, ..Panel::default() });
        }
    }

    pub(super) fn tasks_card(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, area: Rect) -> Option<Action> {
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let running: Vec<(&Agent, &crate::agents::Task)> = v.store.agents.iter().flat_map(|a| a.tasks.iter().map(move |t| (a, t))).collect();
        if p.task.as_ref().is_some_and(|(_, id)| !running.iter().any(|(_, t)| t.id == *id)) {
            p.task = None;
        }
        if p.task.is_none() {
            p.task = running.first().map(|(a, t)| (a.id.clone(), t.id.clone()));
        }
        let view = ui.well(area);
        let view = self.queue_rows(ui, view);
        if running.is_empty() {
            ui.text_in("No background tasks running", Rect { x: area.x, w: area.w, h: row, ..view }, size, DIM, Font::Text, Some(view));
            p.scroll.content = row;
            return None;
        }
        let list_h = (running.len() as f32 * row).min(view.h * 0.45);
        let list = Rect { h: list_h, ..view };
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let mut action = None;
        let mut y = ui.scroll_top(&mut p.scroll, list, running.len() as f32 * row);
        for (a, t) in &running {
            let r = Rect::new(list.x, y, list.w, row);
            y += row;
            let shown = r.intersect(&list);
            if shown.h < 1.0 {
                continue;
            }
            let chosen = p.task.as_ref().is_some_and(|(_, id)| *id == t.id);
            if chosen || ui.hovered(shown) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let kill = Rect::new(r.x + r.w - ui.px(30.0), r.y + ui.px(4.0), ui.px(26.0), row - ui.px(8.0));
            let icon = if t.kind.contains("bash") || t.kind.contains("shell") { TERMINAL } else { ACTIVITY };
            let at = Rect { x: r.x + ui.px(8.0), w: r.w - ui.px(46.0), ..r };
            ui.text_in(icon, at, small, DIM, Font::Icon, Some(shown));
            let elapsed = inspect::duration(now_ms.saturating_sub(t.started_ms));
            let (owner, mut cut) = (inspect::short(&privacy::agent(a), 28), privacy::agent(a).into_owned());
            let mut side = format!("{owner} · {elapsed}");
            while ui.measure(&side, small, Font::Text) > at.w * 0.45 && cut.pop().is_some() {
                side = format!("{}… · {elapsed}", cut.trim_end());
            }
            let sw = ui.measure(&side, small, Font::Text).min(at.w * 0.45);
            let name = Rect { x: at.x + ui.px(S24), w: at.w - ui.px(S32) - sw, ..at };
            let fitted = ui.fit(&t.description, size, Font::Text, name.w.max(0.0));
            ui.text_in(&fitted, name, size, TEXT, Font::Text, Some(name.intersect(&shown)));
            let tail = Rect { x: at.x + at.w - sw, w: sw, ..at };
            ui.text_in(&side, tail, small, DIM, Font::Text, Some(tail.intersect(&shown)));
            let what = if icon == TERMINAL { "Shell" } else { "Agent" };
            let whole: String = t.description.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect();
            ui.hint(Rect { w: kill.x - shown.x, ..shown }, &format!("{whole}\n{what} started by {}, running {elapsed}", inspect::short(&privacy::agent(a), 80)));
            ui.describe(format!("task:{}", t.id), Role::Button, format!("{}, from {owner}, running {elapsed}", t.description), shown);
            ui.button(kill);
            if ui.clicked(ui.reach(kill)) {
                action = Some(Action::StopTask(a.id.clone(), t.id.clone()));
            } else if ui.clicked(shown) {
                p.task = Some((a.id.clone(), t.id.clone()));
                self.task_asked = f32::MIN;
            }
            let w = ui.measure(CROSS, small, Font::Icon);
            ui.text_in(CROSS, Rect { x: kill.x + (kill.w - w) * 0.5, ..kill }, small, DIM, Font::Icon, Some(shown));
            ui.hint(ui.reach(kill), "Stop this task");
            ui.describe(format!("stop-task:{}", t.id), Role::Button, format!("Stop {}", t.description), ui.reach(kill));
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
        let Some((agent, task)) = p.task.clone() else { return action };
        if action.is_none() && ui.time - self.task_asked > 1.0 {
            self.task_asked = ui.time;
            action = Some(Action::TaskOutput(agent, task.clone()));
        }
        let out = Rect { y: list.y + list.h + ui.px(8.0), h: (view.h - list.h - ui.px(8.0)).max(0.0), ..view };
        ui.fill(out, ui.px(ROUND), super::super::BUBBLE);
        let inner = Rect::new(out.x + ui.px(S12), out.y + ui.px(8.0), out.w - ui.px(S24), (out.h - ui.px(16.0)).max(0.0));
        let text = self.task_output.get(&task).map_or("Waiting for output…", String::as_str);
        let lh = (small * LINE).round();
        let lines: Vec<&str> = text.lines().collect();
        let fit = (inner.h / lh).floor().max(1.0) as usize;
        for (i, l) in lines.iter().skip(lines.len().saturating_sub(fit)).enumerate() {
            if !self.task_output.contains_key(&task) {
                ui.loading(l, Rect::new(inner.x, inner.y, inner.w, lh), small, DIM, Some(inner));
                continue;
            }
            ui.text(l, Vec2::new(inner.x, inner.y + i as f32 * lh), small, TEXT, Font::Mono, Some(inner));
        }
        ui.describe("task-output", Role::Terminal, lines.iter().rev().take(fit).rev().copied().collect::<Vec<_>>().join("\n"), out);
        action
    }
}
