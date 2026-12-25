use super::*;
use crate::joint::queue::Place;

fn heading(list: &[Place]) -> String {
    let running = list.iter().filter(|p| p.began > 0).count();
    format!("Heavy commands · {running} running · {} waiting", list.len() - running)
}

impl Shell {
    pub(super) fn queue_rows(&mut self, ui: &mut Ui, view: Rect) -> Rect {
        self.joint.shared.look();
        let list = self.joint.shared.list.lock().unwrap_or_else(|e| e.into_inner()).0.clone();
        if list.is_empty() {
            return view;
        }
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let most = (((view.h * 0.45) / row).floor() as usize).max(3) - 1;
        let shown = if list.len() > most { most - 1 } else { list.len() };
        let x = view.x + ui.px(S8);
        let w = view.w - ui.px(S16);
        let head = heading(&list);
        let fitted = ui.fit(&head, small, Font::Text, w);
        ui.text_in(&fitted, Rect { x, w, h: row, ..view }, small, DIM, Font::Text, Some(view));
        ui.describe("queue-head", Role::Label, head, Rect { h: row, ..view }.intersect(&view));
        let now = crate::context::now();
        let mut line = 0;
        for (i, p) in list.iter().take(shown).enumerate() {
            let r = Rect { y: view.y + row * (i + 1) as f32, h: row, ..view };
            let hit = r.intersect(&view);
            if hit.h < 1.0 {
                break;
            }
            if ui.hovered(hit) {
                ui.fill(hit, ui.px(ROUND), HOVER);
            }
            line += (p.began == 0) as usize;
            let state = if p.began > 0 { format!("running {}", inspect::ago(now.saturating_sub(p.began))) } else { format!("number {line} in line") };
            let title = crate::privacy::chat(&p.chat, &p.title).into_owned();
            let side = ui.fit(&format!("{} · {state}", inspect::short(&title, 28)), small, Font::Text, w * 0.5);
            let sw = ui.measure(&side, small, Font::Text);
            ui.text_in(if p.began > 0 { ACTIVITY } else { CLOCK }, Rect { x, w: ui.px(S16), ..r }, small, DIM, Font::Icon, Some(hit));
            let name = Rect { x: x + ui.px(S24), w: (w - sw - ui.px(S32)).max(0.0), ..r };
            let what = ui.fit(&p.what, size, Font::Text, name.w);
            ui.text_in(&what, name, size, if p.began > 0 { TEXT } else { DIM }, Font::Text, Some(name.intersect(&hit)));
            ui.text_in(&side, Rect { x: x + w - sw, w: sw, ..r }, small, DIM, Font::Text, Some(hit));
            ui.hint(hit, &format!("{}\n{title}, {state}. Its place frees itself after {} minutes", p.what, p.limit / 60));
            ui.describe(format!("queue:{}", p.chat), Role::Label, format!("{}, {title}, {state}", p.what), hit);
        }
        if shown < list.len() {
            let more = format!("{} more", list.len() - shown);
            let r = Rect { x: x + ui.px(S24), y: view.y + row * (shown + 1) as f32, w: w - ui.px(S24), h: row };
            ui.text_in(&more, r, small, DIM, Font::Text, Some(view));
            let rest: Vec<_> = list.iter().skip(shown).take(10).map(|p| format!("{} · {}", inspect::short(&p.what, 40), inspect::short(&crate::privacy::chat(&p.chat, &p.title), 28))).collect();
            ui.hint(r.intersect(&view), &rest.join("\n"));
            ui.describe("queue-more", Role::Label, more, r.intersect(&view));
        }
        let used = row * (shown + 1 + (shown < list.len()) as usize) as f32 + ui.px(S16);
        Rect { y: view.y + used, h: (view.h - used).max(0.0), ..view }
    }
}
