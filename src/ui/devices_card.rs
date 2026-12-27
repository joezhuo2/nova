use super::*;
use crate::devices::{self, KINDS};

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Head(usize),
    None(usize),
    Device(usize),
    Fact(usize, usize),
    Note(usize),
}

impl Shell {
    pub fn toggle_devices(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.devices && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.find_devices();
        self.focus_on(ui, "", Panel { devices: true, ..Panel::default() });
    }

    fn find_devices(&self) {
        let claude = crate::setup::lock(&self.setup).version.clone();
        devices::start(&self.devices, &self.config.remotes, claude, self.repos.demo.is_some());
    }

    pub(super) fn devices_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let view = ui.well(area);
        let (list, none, left) = {
            let s = devices::lock(&self.devices);
            (s.devices.clone(), s.none, s.left)
        };
        let top = Rect { h: row, ..view };
        let again = Rect::new(top.x + top.w - ui.px(30.0), top.y + ui.px(S4), ui.px(30.0), row - ui.px(S8));
        let line = Rect { x: top.x + ui.px(8.0), w: (again.x - top.x - ui.px(16.0)).max(0.0), ..top };
        let said = if left > 0 { "Looking for devices…".to_string() } else { ui.tally("devices", list.len(), "device") };
        if left > 0 {
            ui.loading(&said, line, size, DIM, Some(view));
        } else {
            ui.text_in(&said, line, size, DIM, Font::Text, Some(view));
            ui.fill(again, ui.px(ROUND), if ui.hovered(again) { KEY_HOVER } else { crate::ui::KEY });
            let icon = ui.px(13.0) * ui.squeeze("devices-refresh", again);
            let w = ui.measure(REFRESH, icon, Font::Icon);
            ui.text_in(REFRESH, Rect { x: again.x + (again.w - w) * 0.5, ..again }, icon, TEXT, Font::Icon, Some(view));
            ui.hint(again, "Look again\nAsks each remote, phone and simulator once more");
            ui.describe("devices-refresh", Role::Button, "Refresh the devices", again);
            if ui.clicked(again) {
                self.find_devices();
            }
        }
        ui.describe("devices-count", Role::Label, said, line);
        let body = Rect { y: view.y + row, h: (view.h - row).max(0.0), ..view };
        let sub = p.sub.clone();
        let opened = |d: &devices::Device| sub.as_deref() == Some(d.key.as_str());
        let (mut lines, mut folds) = (Vec::new(), Vec::new());
        for k in 0..KINDS.len() {
            if none[k].is_empty() && !list.iter().any(|d| d.kind == k) {
                continue;
            }
            lines.push(Line::Head(k));
            for (i, d) in list.iter().enumerate().filter(|(_, d)| d.kind == k) {
                lines.push(Line::Device(i));
                folds.resize(lines.len(), 1.0);
                let e = ui.collapse(&format!("fold:device:{}", d.key), opened(d));
                if e > 0.0 {
                    lines.extend((!d.note.is_empty()).then_some(Line::Note(i)));
                    lines.extend((0..d.facts.len()).map(|f| Line::Fact(i, f)));
                    folds.resize(lines.len(), e);
                }
            }
            lines.extend((!none[k].is_empty()).then_some(Line::None(k)));
        }
        folds.resize(lines.len(), 1.0);
        let step = if focused { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 {
            let mut i = p.row.filter(|r| *r < lines.len()).map_or(if step > 0 { -1 } else { lines.len() as i32 }, |r| r as i32);
            while (0..lines.len() as i32).contains(&(i + step)) {
                i += step;
                if matches!(lines[i as usize], Line::Device(_)) {
                    p.row = Some(i as usize);
                    let top = i as f32 * row;
                    p.scroll.target = p.scroll.target.clamp((top + row - body.h).min(top), top);
                    break;
                }
            }
        }
        let space = focused && ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        let activate = focused && (space || ui.key(NamedKey::Enter));
        let (tops, tall) = fold_tops(&folds, row);
        let y0 = ui.scroll_top(&mut p.scroll, body, tall);
        let solid = ui.alpha;
        for (i, &line) in lines.iter().enumerate() {
            let r = Rect::new(body.x, y0 + tops[i].0, body.w, row);
            let view = if folds[i] < 1.0 { body.intersect(&Rect { h: tops[i].1, ..r }) } else { body };
            ui.alpha = solid * folds[i];
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let label = Rect { x: r.x + ui.px(8.0), w: r.w - ui.px(16.0), ..r };
            let fold = ui.px(18.0);
            let nested = Rect { x: label.x + fold, w: label.w - fold, ..label };
            match line {
                Line::Head(k) => {
                    ui.text_in(KINDS[k], Rect { y: r.y + ui.px(4.0), ..label }, small, DIM, Font::Text, Some(view));
                    ui.describe(format!("devices-head:{k}"), Role::Heading, KINDS[k], shown);
                }
                Line::None(k) => {
                    let fitted = ui.fit(none[k], small, Font::Text, label.w);
                    ui.text_in(&fitted, label, small, DIM, Font::Text, Some(view));
                    ui.hint(shown, none[k]);
                    ui.describe(format!("devices-none:{k}"), Role::Label, none[k], shown);
                }
                Line::Device(n) => {
                    let d = &list[n];
                    if ui.hovered(shown) || (focused && p.row == Some(i)) {
                        ui.fill(shown, ui.px(ROUND), HOVER);
                    }
                    let check = d.asleep.then(|| word_chip(ui, "Check", label.x + label.w, r, view));
                    let right = check.map_or(label.x + label.w, |c| c.x - ui.px(S12));
                    ui.text_in(if opened(d) { CHEVRON_DOWN } else { CHEVRON_RIGHT }, Rect { w: fold, ..label }, ui.px(10.0), DIM, Font::Icon, Some(view));
                    let text = Rect { w: (right - nested.x).max(0.0), ..nested };
                    let name = ui.fit(&d.name, size, Font::Text, text.w * 0.55);
                    let nw = ui.text_in(&name, text, size, if d.on || d.busy { TEXT } else { DIM }, Font::Text, Some(view)) + ui.px(S12);
                    let side = if d.system.is_empty() { d.state.to_string() } else { format!("{} · {}", d.state, d.system) };
                    let after = Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text };
                    if d.busy {
                        ui.loading(&side, after, small, DIM, Some(view));
                    } else {
                        let fitted = ui.fit(&side, small, Font::Text, after.w);
                        ui.text_in(&fitted, after, small, if d.on && !d.note.is_empty() { crate::ui::AMBER } else { DIM }, Font::Text, Some(view));
                    }
                    let zone = Rect { w: (right - shown.x).max(0.0), ..shown };
                    let node = ui.access.len();
                    ui.hint(zone, format!("{}\n{side}\n{}", d.name, d.note).trim_end());
                    ui.describe(format!("device:{}", d.key), Role::Button, format!("{}, {side}", d.name), zone);
                    ui.access[node].value = Some(if opened(d) { "open" } else { "closed" }.into());
                    if let Some(c) = check {
                        ui.hint(c, &format!("Starts {} and reads its details", d.name));
                        ui.describe(format!("device-check:{}", d.key), Role::Button, format!("Start {} and check it", d.name), c);
                        if ui.clicked(c) {
                            devices::wake(&self.devices, &self.config.remotes, &d.key);
                        }
                    }
                    if ui.clicked(zone) || (activate && p.row == Some(i)) {
                        p.sub = (!opened(d)).then(|| d.key.clone());
                    }
                }
                Line::Fact(n, f) => {
                    let (what, value) = &list[n].facts[f];
                    let column = ui.px(92.0);
                    ui.text_in(what, nested, small, DIM, Font::Text, Some(view));
                    let at = Rect { x: nested.x + column, w: (nested.w - column).max(0.0), ..nested };
                    let fitted = ui.fit(value, small, Font::Text, at.w);
                    ui.text_in(&fitted, at, small, TEXT, Font::Text, Some(view));
                    if fitted != *value {
                        ui.hint(shown, value);
                    }
                    ui.describe(format!("device-fact:{}:{f}", list[n].key), Role::Label, format!("{what}: {value}"), shown);
                }
                Line::Note(n) => {
                    let note = &list[n].note;
                    let fitted = ui.fit(note, small, Font::Text, nested.w);
                    ui.text_in(&fitted, nested, small, crate::ui::AMBER, Font::Text, Some(view));
                    ui.hint(shown, note);
                    ui.describe(format!("device-note:{}", list[n].key), Role::Label, note.clone(), shown);
                }
            }
        }
        ui.alpha = solid;
        ui.scroll_cue(p.scroll.pos, p.scroll.content, body);
    }
}
