use super::*;

pub(super) fn icon_menu(ui: &mut Ui, m: &mut Menu, anchor: Rect, items: &[(&str, &str, &str, Option<bool>)]) -> Option<usize> {
    let (cell, pad, size) = (ui.px(ROW), ui.px(S8), ui.px(16.0));
    let live = !m.closing;
    m.t = (m.t + ui.motion_dt() / if live { super::super::anim::BASE } else { -super::super::anim::FAST }).clamp(0.0, 1.0);
    let (w, full) = (cell * items.len() as f32 + pad * 2.0, cell + pad * 2.0);
    let h = (full * super::super::anim::bezier(super::super::anim::EASE, m.t)).round();
    let x = (anchor.x + (anchor.w - w) * 0.5).min(ui.size.x - w - pad).max(pad).round();
    let panel = Rect::new(x, anchor.y - ui.px(8.0) - h, w, h);
    m.rect = if h < 2.0 { Rect::default() } else { panel };
    if h < 2.0 {
        return None;
    }
    ui.popup(panel, ui.px(ROUND_CARD), m.t);
    ui.occlude(Rect { h: panel.h + ui.px(8.0), ..panel });
    ui.menus.push(panel);
    let n = items.len();
    if live && ui.key(NamedKey::ArrowRight) {
        m.sel = (m.sel + 1) % n;
    }
    if live && ui.key(NamedKey::ArrowLeft) {
        m.sel = (m.sel + n - 1) % n;
    }
    let mut picked = (live && ui.key(NamedKey::Enter)).then_some(m.sel);
    let spot = |i: usize| Rect::new(x + pad + cell * i as f32, panel.y + pad, cell, cell);
    let over = (0..n).find(|&i| live && ui.input.moved && ui.hovered(spot(i).intersect(&panel)));
    m.sel = over.unwrap_or(m.sel);
    let lit = m.glide(cell * m.sel as f32, over.is_some(), ui.motion_dt());
    ui.fill(Rect { x: x + pad + lit, ..spot(0) }.intersect(&panel), ui.px(ROUND_CARD) - pad, super::super::HOVER);
    for (i, &(icon, name, about, on)) in items.iter().enumerate() {
        let r = spot(i);
        let seen = r.intersect(&panel);
        if live && ui.hovered(seen) {
            if ui.input.pressed {
                picked = Some(i);
            }
        }
        let off = m.locked.contains(&i);
        let color = if on == Some(true) { super::super::LIT } else if i == m.sel && !off { TEXT } else { DIM };
        let mark = ui.measure(icon, size, Font::Icon);
        ui.text_in(icon, Rect { x: (r.x + (cell - mark) * 0.5).round(), ..r }, size, [color[0], color[1], color[2], (color[3] as f32 * m.t * if off && on != Some(true) { 0.4 } else { 1.0 }) as u8], Font::Icon, Some(seen));
        if live {
            let state = on.map_or("", |on| if on { "on" } else { "off" });
            let [spoken, shown] = if state.is_empty() { [String::new(), String::new()] } else { [format!(", {state}"), format!(": {state}")] };
            ui.describe(format!("menu:{i}:{name}"), Role::MenuItem, format!("{name}{spoken}, {about}"), seen);
            ui.hint(r, &format!("{name}{shown}\n{about}"));
        }
    }
    picked.filter(|i| !m.locked.contains(i))
}

pub(super) fn task_badge(ui: &mut Ui, n: usize, icon: &str, at: Rect) {
    let spot = Vec2::new(at.x + ui.px(S8) + ui.measure(icon, ui.px(13.0), Font::Icon) - ui.px(5.0), at.y + ui.px(3.0));
    ui.count_badge(n, spot);
}

pub(super) fn strayed(ui: &Ui, menu: &Menu, anchor: Rect) -> bool {
    ui.input.pressed && !ui.input.cursor.is_some_and(|p| menu.rect.contains(p) || anchor.contains(p))
}

/// Takes the space key if it was pressed.
pub(super) fn take_space(ui: &mut Ui) -> bool {
    ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some()
}

/// How far the up and down arrows move a pick this frame, if this list has the keys.
pub(super) fn arrow_step(ui: &mut Ui, keyed: bool) -> i32 {
    if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 }
}

/// Moves the picked row among the given rows with the arrow keys.
pub(super) fn walk_rows(ui: &mut Ui, p: &mut Panel, keyed: bool, usable: &[usize]) {
    let step = arrow_step(ui, keyed);
    if step != 0 && !usable.is_empty() {
        let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
        let next = at.map_or(if step > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step).clamp(0, usable.len() as i32 - 1) as usize);
        p.row = Some(usable[next]);
    }
}

/// Moves the picked line with the arrow keys, over the lines that cannot be picked, and scrolls it into view.
pub(super) fn walk_lines<L>(ui: &mut Ui, p: &mut Panel, keyed: bool, lines: &[L], usable: impl Fn(&L) -> bool, row: f32, tall: f32) {
    let step = arrow_step(ui, keyed);
    if step == 0 {
        return;
    }
    let mut i = p.row.filter(|r| *r < lines.len()).map_or(if step > 0 { -1 } else { lines.len() as i32 }, |r| r as i32);
    while (0..lines.len() as i32).contains(&(i + step)) {
        i += step;
        if usable(&lines[i as usize]) {
            p.row = Some(i as usize);
            let top = i as f32 * row;
            p.scroll.target = p.scroll.target.clamp((top + row - tall).min(top), top);
            break;
        }
    }
}

pub(super) fn arrow(ui: &Ui, key: &Key) -> Option<String> {
    let name = match key {
        Key::Named(NamedKey::ArrowLeft) => "Left",
        Key::Named(NamedKey::ArrowRight) => "Right",
        Key::Named(NamedKey::ArrowUp) => "Up",
        Key::Named(NamedKey::ArrowDown) => "Down",
        _ => return None,
    };
    let mods = ui.input.mods;
    (mods.control_key() || mods.alt_key()).then(|| super::super::chord(mods, name))
}

pub(in crate::ui) fn shortcut(ui: &mut Ui, c: &str) -> bool {
    let found = ui.input.keys.iter().position(|k| *k == Key::Shortcut(c.into()) || (!ui.wrote && arrow(ui, k).is_some_and(|a| a == c)));
    found.map(|i| ui.input.keys.remove(i)).is_some()
}

pub(in crate::ui) fn edge_at(ui: &Ui, r: Rect, c: Vec2) -> Vec2 {
    let (e, arm, round) = (ui.px(6.0), ui.px(24.0), ui.px(16.0));
    let side = |v: f32, lo: f32, len: f32, m: f32| if v < lo + m { -1.0 } else if v > lo + len - m { 1.0 } else { 0.0 };
    let within = |m: f32| Vec2::new(side(c.x, r.x, r.w, m), side(c.y, r.y, r.h, m));
    let (edge, wide) = (within(e), within(arm));
    // a corner takes hold along both edges that meet there and a little way in, not only at its tip
    let tip = Vec2::new(if wide.x < 0.0 { r.x } else { r.x + r.w }, if wide.y < 0.0 { r.y } else { r.y + r.h });
    if wide.x != 0.0 && wide.y != 0.0 && (edge != Vec2::ZERO || c.distance(tip) < round) { wide } else { edge }
}

pub(super) fn cycle(at: usize, step: isize, len: usize) -> usize {
    (at as isize + step).rem_euclid(len as isize) as usize
}

/// Pill tabs along the top of `view`; returns a clicked tab other than `at`.
pub(in crate::ui) fn pills(ui: &mut Ui, names: &[&str], at: usize, pos: [f32; 2], view: Rect, key: &str, tips: &[String]) -> Option<usize> {
    pills_in(ui, names, at, pos, view, view, key, tips)
}

pub(in crate::ui) fn pills_in(ui: &mut Ui, names: &[&str], at: usize, pos: [f32; 2], view: Rect, clip: Rect, key: &str, tips: &[String]) -> Option<usize> {
    let (h, size) = (ui.px(ROW_LIST), ui.px(13.0));
    let mut spans = Vec::with_capacity(names.len());
    let mut tx = view.x;
    let widths: Vec<f32> = names.iter().map(|name| ui.measure(name, size, Font::Text)).collect();
    let n = names.len().max(1) as f32;
    let pad = ((view.w - widths.iter().sum::<f32>() - ui.px(2.0) * (n - 1.0)) / n).clamp(ui.px(S8), ui.px(S24));
    for w in widths {
        spans.push(Rect::new(tx, view.y, w + pad, h));
        tx += w + pad + ui.px(2.0);
    }
    let track = Rect::new(view.x, view.y, tx - view.x - ui.px(2.0), h);
    ui.fill(track.intersect(&clip), ui.px(ROUND), HOVER);
    if at < names.len() {
        tab_mark(ui, stretched(&spans, pos), clip);
    }
    let mut picked = None;
    for (i, (span, name)) in spans.into_iter().zip(names).enumerate() {
        let hit = ui.reach(span).intersect(&clip);
        if ui.clicked(hit) && i != at {
            picked = Some(i);
        }
        let near = if at < names.len() { covered(pos, i) } else { 0.0 };
        let node = ui.access.len();
        ui.describe(format!("{key}:{name}"), Role::Tab, tips[i].clone(), hit);
        ui.access[node].value = (i == at).then(|| "selected".into());
        ui.text_in(name, Rect { x: span.x + pad / 2.0, ..span }, size, blend(DIM, TEXT, near), Font::Text, Some(clip));
    }
    picked
}

pub(in crate::ui) fn tab_mark(ui: &mut Ui, tab: Rect, clip: Rect) {
    ui.fill(tab.intersect(&clip), ui.px(ROUND), super::super::TAB);
    let (inset, thick) = (ui.px(8.0).min(tab.w * 0.25), ui.px(2.0));
    ui.fill(Rect::new(tab.x + inset, tab.y + tab.h - thick, (tab.w - inset * 2.0).max(0.0), thick).intersect(&clip), thick * 0.5, super::super::TAB_MARK);
}

pub(in crate::ui) struct RailRow {
    pub icon: &'static str,
    pub name: String,
    pub tag: String,
    pub key: String,
    pub tip: String,
}

pub(in crate::ui) fn rail_step(ui: &Ui) -> f32 {
    ui.px(ROW)
}

pub(super) fn rail_fit(ui: &Ui, room: f32, rows: usize) -> f32 {
    (room / rows as f32).floor().clamp(ui.px(20.0), rail_step(ui))
}

pub(in crate::ui) fn rail(ui: &mut Ui, rows: &[RailRow], at: usize, [l, r]: [f32; 2], (top, step): (f32, f32), view: Rect) -> Option<usize> {
    let (h, size, small, pad) = (step, ui.px(13.0), ui.px(11.0), ui.px(S12));
    if at < rows.len() {
        let pill = Rect::new(view.x, top + l * step, view.w, (r - l) * step + h);
        ui.fill(pill.intersect(&view), ui.px(ROUND), SELECTED);
    }
    let mut picked = None;
    for (i, row) in rows.iter().enumerate() {
        let span = Rect::new(view.x, top + i as f32 * step, view.w, h);
        let shown = span.intersect(&view);
        if shown.h < 1.0 {
            continue;
        }
        if ui.hovered(shown) && i != at {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        if ui.clicked(shown) {
            picked = Some(i);
        }
        let near = if at < rows.len() { covered([l, r], i) } else { 0.0 };
        let color = blend(DIM, TEXT, near);
        let mut x = span.x + pad;
        if !row.icon.is_empty() {
            ui.text_in(row.icon, Rect { x, ..span }, size, color, Font::Icon, Some(view));
            x += ui.px(24.0);
        }
        let tag_w = if row.tag.is_empty() { 0.0 } else { ui.measure(&row.tag, small, Font::Text) };
        ui.text_in(&row.tag, Rect { x: span.x + span.w - pad - tag_w, w: tag_w, ..span }, small, DIM, Font::Text, Some(view));
        let name = ui.fit(&row.name, size, Font::Text, span.x + span.w - pad * 1.5 - tag_w - x);
        ui.text_in(&name, Rect { x, ..span }, size, color, Font::Text, Some(view));
        let node = ui.access.len();
        ui.describe(row.key.clone(), Role::Tab, row.tip.clone(), shown);
        ui.access[node].value = (i == at).then(|| "selected".into());
    }
    picked
}

pub(in crate::ui) fn search_bar(ui: &mut Ui, input: usize, field: Rect, typing: bool, ghost: &str, tip: &str, key: &str) {
    let (size, small) = (ui.px(14.0), ui.px(12.0));
    let query = ui.inputs[input].text();
    ui.fill(field, ui.px(ROUND), if typing { HOVER } else { super::super::KEY });
    let icon_w = ui.measure(FIND, small, Font::Icon) + ui.px(8.0);
    ui.text_in(FIND, Rect { x: field.x + ui.px(S8), ..field }, small, DIM, Font::Icon, Some(field));
    let line = (size * LINE).round();
    let text = Rect::new(field.x + ui.px(S8) + icon_w, field.y + ((field.h - line) * 0.5).round(), field.w - icon_w - ui.px(S8) - field.h, line);
    if !query.is_empty() {
        let clear = Rect::new(field.x + field.w - field.h, field.y, field.h, field.h);
        if ui.button(clear) {
            ui.set_input(input, "");
        }
        let w = ui.measure(CROSS, small, Font::Icon);
        ui.text_in(CROSS, Rect { x: (clear.x + (clear.w - w) * 0.5).round(), ..clear }, small, DIM, Font::Icon, Some(field));
        ui.hint(clear, "Clear the search");
        ui.describe(format!("{key}-clear"), Role::Button, "Clear the search", clear);
    }
    if typing {
        ui.input_field(input, text, size);
    } else {
        ui.input_text(input, text, size);
    }
    let query = ui.inputs[input].text();
    if query.is_empty() {
        ui.text_in(ghost, Rect { x: text.x + ui.caret_room(), ..text }, size, DIM, Font::Text, Some(field));
        ui.hint(text, tip);
    }
    let n = ui.access.len();
    ui.describe(format!("{key}-search"), Role::SearchInput, format!("{ghost}, Ctrl+F"), field);
    ui.access[n].value = Some(query);
}

/// Where each row of a list starts and how much of it shows when a run of rows folding open or shut shows `open` of its height, and the list's whole height.
pub(in crate::ui) fn fold_tops(open: &[f32], row: f32) -> (Vec<(f32, f32)>, f32) {
    let (mut y, mut tops) = (0.0, Vec::with_capacity(open.len()));
    while tops.len() < open.len() {
        let e = open[tops.len()];
        let n = if e < 1.0 { open[tops.len()..].iter().take_while(|&&f| f == e).count() } else { 1 };
        let h = (row * n as f32 * e).round();
        tops.extend((0..n).map(|k| (y + k as f32 * row, (h - k as f32 * row).clamp(0.0, row))));
        y += h;
    }
    (tops, y)
}

pub(in crate::ui) fn row_name(ui: &mut Ui, name: &str, label: Rect, until: f32, color: [u8; 4], view: Rect) -> f32 {
    let (size, right) = (ui.px(14.0), (until - ui.px(S12)).min(label.x + label.w));
    let words = ui.fit(name, size, Font::Text, (right - label.x).max(0.0));
    if words != name {
        ui.hint(label.intersect(&view), name);
    }
    ui.text_in(&words, label, size, color, Font::Text, Some(view))
}

pub(in crate::ui) fn row_note(ui: &mut Ui, note: &str, after: f32, until: f32, label: Rect, view: Rect) {
    let (x, small) = (label.x + after + ui.px(S8), ui.px(12.0));
    if x + ui.measure(note, small, Font::Text) + ui.px(S12) <= until {
        ui.text_in(note, Rect { x, ..label }, small, DIM, Font::Text, Some(view));
    }
}

pub(super) fn choice_chip(ui: &mut Ui, value: &str, label: Rect, r: Rect, view: Rect) -> Rect {
    let small = ui.px(12.0);
    let cw = ui.measure(value, small, Font::Text) + ui.px(S8 * 3.0 + 10.0);
    let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, r.h - ui.px(S8));
    ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
    ui.text_in(value, Rect { x: key.x + ui.px(S8), ..key }, small, TEXT, Font::Text, Some(view));
    ui.text_in(CHEVRON_DOWN, Rect { x: key.x + key.w - ui.px(S8 + 10.0), y: key.y + ui.px(1.0), ..key }, ui.px(10.0), DIM, Font::Icon, Some(view));
    key
}

pub(in crate::ui) fn add_row(ui: &mut Ui, text: &str, key: &str, label: Rect, r: Rect, view: Rect) {
    let words = ui.fit(text, ui.px(14.0), Font::Text, label.w - ui.px(30.0 + S12));
    ui.text_in(&words, label, ui.px(14.0), TEXT, Font::Text, Some(view));
    filled_chip(ui, &format!("{key}-plus"), ADD, label.x + label.w, r, view, [veil(ACTION_FILL, 0.85), ACTION_FILL]);
}

pub(super) fn icon_chip(ui: &mut Ui, key: &str, icon: &str, right: f32, r: Rect, view: Rect) -> Rect {
    filled_chip(ui, key, icon, right, r, view, [super::super::KEY, KEY_HOVER])
}

pub(super) fn filled_chip(ui: &mut Ui, key: &str, icon: &str, right: f32, r: Rect, view: Rect, [rest, hover]: [[f32; 4]; 2]) -> Rect {
    let w = ui.px(30.0);
    let chip = Rect::new(right - w, r.y + ui.px(S4), w, r.h - ui.px(S8));
    ui.fill(chip.intersect(&view), ui.px(ROUND), if ui.hovered(chip) { hover } else { rest });
    let size = ui.px(13.0) * ui.squeeze(key, chip);
    let iw = ui.measure(icon, size, Font::Icon);
    ui.text_in(icon, Rect { x: chip.x + (w - iw) * 0.5, ..chip }, size, TEXT, Font::Icon, Some(view));
    chip
}

pub(in crate::ui) fn switch_track(ui: &Ui, right: f32, r: Rect) -> Rect {
    let (w, h) = (ui.px(30.0), ui.px(16.0));
    Rect::new(right - w, r.y + ((r.h - h) * 0.5).round(), w, h)
}

pub(in crate::ui) fn word_chip(ui: &mut Ui, word: &str, right: f32, r: Rect, view: Rect) -> Rect {
    let small = ui.px(12.0);
    let w = ui.measure(word, small, Font::Text) + ui.px(S16);
    let key = Rect::new(right - w, r.y + ui.px(S4), w, r.h - ui.px(S8));
    ui.fill(key.intersect(&view), ui.px(ROUND), if ui.hovered(key) { KEY_HOVER } else { super::super::KEY });
    ui.text_in(word, Rect { x: key.x + ui.px(S8), ..key }, small, TEXT, Font::Text, Some(view));
    key
}

pub(super) fn below_line(ui: &Ui, r: Rect) -> Rect {
    let gap = ui.px(S12);
    Rect { y: r.y + gap, h: (r.h - gap).max(0.0), ..r }
}

pub(super) fn split_lines(ui: &mut Ui, card: Rect, top: f32, content: f32) {
    let one = ui.px(1.0).round().max(1.0);
    ui.fill(Rect::new(card.x, top.round(), card.w, one), 0.0, super::super::HAIR);
    let y = top.round() + one;
    ui.fill(Rect::new((content - ui.px(S24)).round(), y, one, (card.y + card.h - y).max(0.0)), 0.0, super::super::HAIR);
}

/// The up and down buttons of a row in an ordered list, left of `right`: the one under the cursor with its tip, and whether Shift sends the row to the end.
pub(super) fn move_arrows(ui: &mut Ui, (list, key, name): (&str, &str, &str), right: f32, (side, small): (f32, f32), r: Rect, view: Rect) -> (Option<(bool, &'static str)>, bool) {
    let (far, mut over) = (ui.input.mods.shift_key(), None);
    for (n, up) in [(2.0, true), (1.0, false)] {
        let zone = Rect::new(right - side * n, r.y + ((r.h - side) * 0.5).round(), side, side);
        let lit = ui.hovered(zone.intersect(&view));
        if zone.within(&view) {
            ui.button(zone);
        }
        let icon = match (up, far && lit) {
            (true, false) => CHEVRON_UP,
            (false, false) => CHEVRON_DOWN,
            (true, true) => TO_TOP,
            (false, true) => TO_BOTTOM,
        };
        let w = ui.measure(icon, small, Font::Icon);
        ui.text_in(icon, Rect { x: zone.x + ((side - w) * 0.5).round(), y: r.y, h: r.h, ..zone }, small, if lit { TEXT } else { DIM }, Font::Icon, Some(view));
        let what = match (up, far) {
            (true, false) => "Move up (hold Shift to move it to the top)",
            (false, false) => "Move down (hold Shift to move it to the bottom)",
            (true, true) => "Move to the top",
            (false, true) => "Move to the bottom",
        };
        ui.describe(format!("{list}-{}:{key}", if up { "up" } else { "down" }), Role::Button, format!("{name}: {what}"), zone.intersect(&view));
        if lit {
            over = Some((up, what));
        }
    }
    (over, far)
}
