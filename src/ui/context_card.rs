use super::*;
use crate::scene::srgb;
use crate::ui::{CONTEXT_OTHER, CONTEXT_PARTS, HAIRLINE, TRACK, UNUSED};

pub(super) struct ContextCard {
    pub(super) id: String,
    anchor: Rect,
    pub(super) menu: Menu,
    tall: Glide,
    filled: f32,
}

fn color(slot: Option<usize>) -> [f32; 4] {
    slot.map_or(UNUSED, |s| CONTEXT_PARTS.get(s).map_or(CONTEXT_OTHER, |&c| srgb(c).extend(1.0).to_array()))
}

impl Shell {
    pub(super) fn context_ring(&mut self, ui: &mut Ui, a: &Agent, ring: Rect) -> Option<Action> {
        if ring.w <= 0.0 {
            return None;
        }
        let card = self.context_card.as_mut().filter(|c| c.id == a.id);
        let open = card.as_ref().is_some_and(|c| !c.menu.closing);
        if !open {
            ui.hint(ring, "See what fills the context window");
        }
        ui.describe("context-ring", Role::Button, format!("Context: {:.0}% used, {} what fills it", a.context_pct(), if open { "hide" } else { "show" }), ring);
        let clicked = ui.clicked(ring);
        if let Some(c) = card {
            c.anchor = ring;
            c.menu.closing |= clicked;
        }
        if !clicked || open {
            return None;
        }
        self.context_card = Some(ContextCard { id: a.id.clone(), anchor: ring, menu: Menu::default(), tall: Glide::default(), filled: 0.0 });
        Some(Action::ContextUse(a.id.clone()))
    }

    pub(super) fn context_open(&self, id: &str) -> bool {
        self.context_card.as_ref().is_some_and(|c| c.id == id && !c.menu.closing)
    }

    pub(super) fn context_card(&mut self, ui: &mut Ui, v: &View) {
        let Some(mut c) = self.context_card.take() else { return };
        let Some(a) = v.store.get(&c.id) else { return };
        c.menu.closing |= strayed(ui, &c.menu, c.anchor);
        let live = !c.menu.closing;
        c.menu.t = (c.menu.t + ui.motion_dt() / if live { BASE } else { -FAST }).clamp(0.0, 1.0);
        if c.menu.done() {
            return;
        }
        let known = self.context_use.get(&c.id);
        let usage = known.and_then(|k| k.as_ref().ok());
        c.filled = if usage.is_some() { (c.filled + ui.motion_dt() / SLOW).min(1.0) } else { 0.0 };
        let grown = bezier(EASE, c.filled);
        let note = match known {
            None => "Reading what fills it…",
            Some(Err(why)) => why,
            Some(Ok(_)) => "",
        };

        let (pad, edge, gap, size, small) = (ui.px(S16), ui.px(S8), ui.px(S8), ui.px(13.0), ui.px(12.0));
        let (dial, lead, rule) = (ui.px(52.0), ui.px(S12), ui.px(S8));
        let w = ui.px(320.0).min(ui.size.x - pad * 2.0);
        let above = c.anchor.y + c.anchor.h * 0.5 > ui.size.y * 0.5;
        let room = if above { c.anchor.y - ui.px(super::super::CAPTION) } else { ui.size.y - c.anchor.y - c.anchor.h } - gap * 2.0;
        let still = pad * 2.0 + dial + lead;
        let (row, want) = match usage {
            Some(u) => {
                let n = u.parts.len() as f32 + 1.0;
                let row = ((room - still - rule) / n).clamp(ui.px(18.0), ui.px(ROW_LIST)).floor();
                (row, still + rule + row * n - edge)
            }
            None => (0.0, still + ui.wrapped_height(note, small, w - pad * 2.0)),
        };
        let h = c.tall.follow(want, c.menu.t > 0.5, ui.motion_dt()).round();
        let e = bezier(EASE, c.menu.t);
        let drop = (1.0 - e) * gap;
        let top = if above { c.anchor.y - gap - h + drop } else { c.anchor.y + c.anchor.h + gap - drop };
        let top = top.min(ui.size.y - h - edge).max(ui.px(super::super::CAPTION) + edge);
        let x = (c.anchor.x - pad).min(ui.size.x - w - edge).max(edge);
        let r = Rect::new(x.round(), top.round(), w, h);
        c.menu.rect = r;
        ui.popup(r, ui.px(ROUND_CARD), e);
        ui.occlude(r);
        let alpha = ui.alpha;
        ui.alpha *= e;

        let (used, max, pct) = match usage {
            Some(u) => (u.used, u.max.max(a.window()), u.used as f32 / u.max.max(a.window()) as f32),
            None => (a.context_tokens, a.window(), a.context_pct() / 100.0),
        };
        let roll = |ui: &mut Ui, what: &str, n: u64| ui.count(&format!("context:{}:{what}", a.id), n as f64).round() as u64;
        let (used_end, pct_end) = (used, pct);
        let (used, pct) = (roll(ui, "used", used), ui.count(&format!("context:{}:pct", a.id), pct as f64) as f32);
        let parts = usage.map_or(&[][..], |u| &u.parts);
        let first = r.y + pad + dial + lead;
        let spot = |i: usize| Rect::new(r.x + edge, first + i as f32 * row, w - edge * 2.0, row);
        let inside = |s: &Rect| s.y + s.h <= r.y + r.h;
        let over = (0..parts.len()).find(|&i| live && inside(&spot(i)) && ui.hovered(spot(i)));
        let lit = ui.transition("context:lit", over.is_some(), FAST);
        if let Some(i) = over {
            c.menu.sel = i;
        }
        let glide = c.menu.glide(c.menu.sel as f32 * row, lit > 0.0, ui.motion_dt());
        if lit > 0.0 && c.menu.sel < parts.len() {
            let [cr, cg, cb, ca] = HOVER;
            ui.fill(Rect { y: first + glide, ..spot(0) }.intersect(&r), ui.px(ROUND_CARD) - edge, [cr, cg, cb, ca * lit]);
        }

        let centre = Vec2::new(r.x + pad + dial * 0.5, r.y + pad + dial * 0.5);
        let thick = ui.px(6.0);
        let [pr, pg, pb, pa] = inspect::linear(inspect::context_color(pct * 100.0, TEXT));
        ui.arc(centre, dial * 0.5, thick, pct * (1.0 - grown).ceil(), [pr, pg, pb, (pa as f32 * (1.0 - grown)) as u8], TRACK, None);
        let single = over.filter(|&i| parts[i].slot.is_some());
        let mut from = 0.0;
        for (i, p) in parts.iter().enumerate().filter(|p| p.1.slot.is_some()) {
            let to = from + p.tokens as f32 / max.max(1) as f32;
            let quiet = ui.transition(&format!("context:quiet:{i}"), single.is_some_and(|s| s != i), FAST);
            let [sr, sg, sb, sa] = color(p.slot);
            ui.slice(centre, dial * 0.5, thick, [from * grown, to * grown], [sr, sg, sb, sa * (1.0 - quiet * 0.8)], None);
            from = to;
        }
        let said = format!("{:.0}%", pct * 100.0);
        let said_w = ui.measure(&said, size, Font::Label);
        ui.text_in(&said, Rect::new(centre.x - said_w * 0.5, r.y + pad, said_w, dial), size, TEXT, Font::Label, Some(r));
        let text_x = r.x + pad + dial + ui.px(S16);
        let line = Rect::new(text_x, centre.y - ui.px(20.0), r.x + w - pad - text_x, ui.px(20.0));
        ui.text_in("Context", line, ui.px(14.0), TEXT, Font::Title, Some(r));
        let total = format!("{} of {} tokens", inspect::compact(used), inspect::compact(max));
        ui.settles(&said, &format!("{:.0}%", pct_end * 100.0));
        ui.settles(&total, &format!("{} of {} tokens", inspect::compact(used_end), inspect::compact(max)));
        ui.text_in(&total, Rect { y: line.y + line.h, ..line }, small, DIM, Font::Text, Some(r));
        if live {
            ui.describe("context-card", Role::Dialog, format!("Context: {said} used, {total}. {note}"), r);
        }

        ui.alpha *= if usage.is_some() { grown } else { 1.0 };
        if let Some(u) = usage {
            let most = parts.iter().filter(|p| p.slot.is_some()).map(|p| p.tokens).max().unwrap_or(1).max(1) as f32;
            let (bar, number) = (ui.px(72.0), ui.px(46.0));
            for (i, p) in parts.iter().enumerate().filter(|p| inside(&spot(p.0))) {
                let s = spot(i);
                let (left, right) = (r.x + pad, r.x + w - pad);
                let (chip, thin) = (ui.px(9.0), ui.px(5.0));
                let tone = color(p.slot);
                ui.fill(Rect::new(left, (s.y + (row - chip) * 0.5).round(), chip, chip), ui.px(3.0), tone);
                let track = Rect::new(right - number - bar, (s.y + (row - thin) * 0.5).round(), bar, thin);
                if p.slot.is_some() {
                    ui.fill(track, thin * 0.5, TRACK);
                    ui.fill(Rect { w: (bar * p.tokens as f32 / most * grown).max(thin), ..track }, thin * 0.5, tone);
                }
                let name = Rect { x: left + chip + ui.px(9.0), w: track.x - left - chip - ui.px(19.0), ..s };
                let shown = ui.fit(&p.name, size, Font::Text, name.w);
                ui.text_in(&shown, name, size, if p.slot.is_some() { TEXT } else { DIM }, Font::Text, Some(r));
                let n = ui.counted(&format!("context:{}:{}", a.id, p.name), [p.tokens as f64], |[n]| inspect::count(n as u64));
                let n_w = ui.measure(&n, small, Font::Text);
                ui.text_in(&n, Rect { x: right - n_w, ..s }, small, DIM, Font::Text, Some(r));
                if live {
                    ui.describe(format!("context-part:{i}"), Role::Label, format!("{}: {n} tokens{}", p.name, if p.slot.is_some() { "" } else { ", not in use" }), s);
                }
            }
            let last = Rect { y: first + parts.len() as f32 * row + rule, ..spot(0) };
            if inside(&Rect { h: row - edge, ..last }) {
                ui.fill(Rect::new(r.x + pad, last.y - (rule * 0.5).round(), w - pad * 2.0, ui.px(1.0).max(1.0)), 0.0, veil(HAIRLINE, 0.08));
                let n = ui.counted(&format!("context:{}:free", a.id), [u.free as f64], |[n]| inspect::count(n as u64));
                let n_w = ui.measure(&n, small, Font::Text);
                let left = if u.max < max { "Left before it compacts" } else { "Available" };
                ui.text_in(left, Rect { x: r.x + pad, ..last }, small, DIM, Font::Text, Some(r));
                ui.text_in(&n, Rect { x: r.x + w - pad - n_w, ..last }, small, DIM, Font::Text, Some(r));
                if live {
                    ui.describe("context-free", Role::Label, format!("{left}: {n} tokens"), last);
                }
            }
        } else {
            ui.wrapped(note, Vec2::new(r.x + pad, first), small, DIM, Font::Text, w - pad * 2.0, Some(r));
        }
        ui.alpha = alpha;
        self.context_card = Some(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::demo;

    fn frame(ui: &mut Ui, shell: &mut Shell, store: &Store, at: Vec2, pressed: bool, keys: Vec<Key>) -> Option<Action> {
        ui.begin(Vec2::new(1280.0, 900.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed, ui.input.moved, ui.input.keys) = (Some(at), pressed, true, keys);
        let view = View { store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
        let action = shell.build(ui, view);
        ui.end();
        action
    }

    fn part(ui: &Ui, key: &str) -> Option<Rect> {
        ui.access.iter().find(|n| n.key == key).map(|n| n.rect)
    }

    #[test]
    fn the_ring_opens_the_breakdown_and_a_click_inside_stays_open() {
        let (mut ui, store) = (Ui::new(), demo::store());
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.open_aimed(&mut ui, "demo-1".into());
        let away = Vec2::new(2.0, 450.0);
        (0..40).for_each(|_| _ = frame(&mut ui, &mut shell, &store, away, false, Vec::new()));
        let ring = part(&ui, "context-ring").expect("the stats line has a ring");
        let on = Vec2::new(ring.x + ring.w * 0.5, ring.y + ring.h * 0.5);
        assert!(matches!(frame(&mut ui, &mut shell, &store, on, true, Vec::new()), Some(Action::ContextUse(id)) if id == "demo-1"));
        (0..40).for_each(|_| _ = frame(&mut ui, &mut shell, &store, on, false, Vec::new()));
        assert!(part(&ui, "context-card").is_some() && part(&ui, "context-part:0").is_none(), "only the total until the answer arrives");

        let reply = demo::context_use(store.get("demo-1").unwrap());
        shell.context_use.insert("demo-1".into(), crate::agents::slash::context_use(&reply));
        (0..40).for_each(|_| _ = frame(&mut ui, &mut shell, &store, on, false, Vec::new()));
        let row = part(&ui, "context-part:1").expect("one row for each part");
        let card = part(&ui, "context-card").unwrap();
        assert!(part(&ui, "context-free").is_some() && card.y > 0.0 && card.y + card.h < ring.y, "{card:?}");
        frame(&mut ui, &mut shell, &store, Vec2::new(row.x + 20.0, row.y + 5.0), true, Vec::new());
        assert!(shell.context_open("demo-1") && shell.prompt_open());
        frame(&mut ui, &mut shell, &store, on, false, vec![Key::Named(NamedKey::Escape)]);
        assert!(!shell.context_open("demo-1") && shell.prompt_open(), "Esc closes the popup, not the chat");
        (0..40).for_each(|_| _ = frame(&mut ui, &mut shell, &store, away, false, Vec::new()));
        assert!(part(&ui, "context-card").is_none());
    }
}
