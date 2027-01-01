use super::{DIM, Font, KEY, PIN_FILL, ROUND, Rect, S12, S24, S4, S8, TEXT, Ui};
use crate::marks::Mark;
use accesskit::Role;

const BADGE: f32 = 18.0;

pub(super) fn labels(ui: &mut Ui, marks: &[Mark], room: f32) -> Vec<(String, f32)> {
    let small = ui.px(12.0);
    marks.iter().map(|m| {
        let note = ui.fit(&m.note.replace('\n', " "), small, Font::Text, ui.px(200.0).min(room - ui.px(72.0)));
        let w = ui.measure(&note, small, Font::Text) + ui.px(BADGE + S4 + S8 + S4 + S24 + S4);
        (note, w.ceil())
    }).collect()
}

pub(super) fn chips(ui: &mut Ui, marks: &mut Vec<Mark>, labels: &[(String, f32)], row: Rect, mut x: f32) {
    let (small, badge) = (ui.px(12.0), ui.px(BADGE));
    let mut gone = None;
    for (i, (note, w)) in labels.iter().enumerate() {
        let whole = Rect::new(x, row.y, *w, row.h);
        x += w + ui.px(S8);
        let r = whole.intersect(&row);
        if r.w < 1.0 {
            continue;
        }
        ui.fill(r, ui.px(ROUND), KEY);
        let dot = Rect::new(whole.x + ui.px(S4), (whole.y + (whole.h - badge) * 0.5).round(), badge, badge);
        if dot.x >= row.x && dot.x + dot.w <= row.x + row.w {
            ui.fill(dot, badge * 0.5, PIN_FILL);
        }
        let n = (i + 1).to_string();
        let digits = ui.px(11.0);
        let wide = ui.measure(&n, digits, Font::Label);
        ui.text_in(&n, Rect { x: (dot.x + (dot.w - wide) * 0.5).round(), ..dot }, digits, TEXT, Font::Label, Some(row));
        ui.text_in(note, Rect { x: dot.x + dot.w + ui.px(S8), ..whole }, small, TEXT, Font::Text, Some(row));
        let cross = Rect { x: whole.x + whole.w - ui.px(S24 + 2.0), w: ui.px(S24), ..whole };
        let hit = cross.intersect(&row);
        let label = format!("Note {} on {}: {}", i + 1, marks[i].name, marks[i].note);
        ui.hint(Rect { w: (r.w - hit.w).max(0.0), ..r }, &label);
        ui.describe(format!("mark:{i}"), Role::Label, label, r);
        if hit.w >= ui.px(S12) {
            if ui.button(hit) {
                gone = Some(i);
            }
            let wide = ui.measure(super::icons::CROSS, small, Font::Icon);
            ui.text_in(super::icons::CROSS, Rect { x: (cross.x + (cross.w - wide) * 0.5).round(), ..cross }, small, DIM, Font::Icon, Some(row));
            ui.hint(hit, "Remove this note and its pin");
            ui.describe(format!("mark-remove:{i}"), Role::Button, format!("Remove note {}", i + 1), hit);
        }
    }
    if let Some(i) = gone {
        marks.remove(i);
    }
}
