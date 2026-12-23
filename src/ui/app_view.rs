use super::{DIM, Font, KEY, LINE, Rect, ROUND, S8, Ui};
use crate::agents::Agent;
use accesskit::Role;
use glam::Vec2;

#[derive(Clone)]
pub struct Slot {
    pub chat: String,
    pub call: String,
    pub height: f32,
    pub said: String,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub struct Embed {
    pub key: String,
    pub rect: Rect,
    pub clip: Rect,
    pub since: usize,
    pub alpha: f32,
}

pub fn of(ui: &Ui, a: &Agent) -> Vec<(usize, Slot)> {
    let row = |s: &Slot| Some((a.steps.iter().rev().find(|t| t.id == s.call)?.after.checked_sub(a.past.len() + 1)?, s.clone()));
    ui.slots.iter().filter(|s| s.chat == a.id).filter_map(row).collect()
}

const WIDE: f32 = 760.0;

fn line(ui: &Ui) -> f32 {
    (ui.px(13.0) * LINE).round() + ui.px(S8)
}

pub fn height(ui: &Ui, s: &Slot) -> f32 {
    line(ui) + ui.px(s.height).round()
}

pub fn draw(ui: &mut Ui, s: &Slot, at: Vec2, w: f32, view: Rect) {
    let (size, head, w) = (ui.px(13.0), line(ui), w.min(ui.px(WIDE)));
    let said = ui.fit(&s.said, size, Font::Text, w);
    ui.text(&said, at, size, DIM, Font::Text, Some(view));
    let rect = Rect::new(at.x, at.y + head, w, ui.px(s.height).round());
    let clip = rect.intersect(&view);
    ui.describe(format!("page:{}", s.call), Role::Label, s.said.clone(), Rect::new(at.x, at.y, w, head + rect.h).intersect(&view));
    if clip.w >= 1.0 && clip.h >= 1.0 {
        ui.fill(clip, ui.px(ROUND), KEY);
    }
    if clip.w >= 1.0 && (clip.h >= 1.0 || s.height == 0.0) {
        ui.embeds.push(Embed { key: s.call.clone(), rect, clip, since: ui.quads.len(), alpha: ui.alpha });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{Store, Touched};
    use crate::ui::inspect::history;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn a_page_sits_under_its_tool_call_inside_the_view_and_a_covering_card_hides_it() {
        let mut store = Store::default();
        store.apply_line("s", &json!({"type": "system", "subtype": "init", "cwd": "work"}));
        store.apply_line("s", &json!({"type": "user", "message": {"content": "draw it"}, "uuid": "u"}));
        store.apply_line("s", &json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "mcp__demo__chart", "input": {}}]}}));
        let a = store.get("s").unwrap();
        let mut ui = Ui::new();
        let mut frame = |slots: Vec<Slot>, h: f32| {
            ui.begin(Vec2::new(600.0, 400.0), 1.0, 0.016);
            ui.slots = slots;
            let view = Rect::new(0.0, 0.0, 400.0, h);
            history(&mut ui, a, &Touched::of(a), 0, true, 0, &mut Default::default(), &mut HashSet::new(), &mut None, view, 0.0, None);
            let seen = ui.embeds.first().map(|e| (e.rect, e.clip, e.since));
            seen.map(|(rect, clip, since)| {
                let before = ui.covered(clip, since);
                ui.fill(Rect::new(clip.x, clip.y, 10.0, 10.0), 0.0, KEY);
                (rect, clip, before, ui.covered(clip, since))
            })
        };
        let slot = |call: &str| vec![Slot { chat: "s".into(), call: call.into(), height: 200.0, said: "Page from demo".into() }];
        let (rect, clip, before, after) = frame(slot("t1"), 400.0).unwrap();
        assert_eq!((rect.h, before, after), (200.0, false, true));
        assert!(clip.within(&rect));
        let (rect, clip, ..) = frame(slot("t1"), 120.0).unwrap();
        assert!(rect.h == 200.0 && clip.h < 120.0, "{rect:?} is cut to the view: {clip:?}");
        assert!(frame(slot("other"), 400.0).is_none());
    }
}
