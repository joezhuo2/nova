use super::*;

const WIDE: f32 = 560.0;
const TALL: f32 = 0.6;

pub(super) struct Peek {
    id: String,
    at: Vec2,
    t: f32,
    held: bool,
    scroll: Scroll,
    open: std::collections::HashSet<u64>,
}

impl Shell {
    pub fn peek(&mut self, id: &str, at: Vec2) {
        if self.peeked.as_ref().is_none_or(|k| !k.held) {
            self.peeked = Some(Peek { id: id.into(), at, t: 0.0, held: true, scroll: Scroll::default(), open: Default::default() });
        }
    }

    pub fn unpeek(&mut self) {
        self.peeked.iter_mut().for_each(|k| k.held = false);
    }

    pub fn peeking(&self) -> Option<&str> {
        self.peeked.as_ref().filter(|k| k.held).map(|k| k.id.as_str())
    }

    pub(super) fn peek_card(&mut self, ui: &mut Ui, v: &View) {
        let wanted = !self.wants_keys() && !self.covers_scene();
        let Some(mut k) = self.peeked.take() else { return };
        k.held &= wanted;
        k.t = (k.t + ui.motion_dt() / if k.held { FAST } else { -FAST }).clamp(0.0, 1.0);
        let Some(a) = v.store.get(&k.id).filter(|_| k.held || k.t > 0.0) else { return };
        let (pad, margin, big) = (ui.px(S16), ui.px(S12), ui.px(15.0));
        let (head, low) = (ui.px(ROW_HEAD), ui.px(58.0));
        let w = ui.px(WIDE).min(ui.size.x - margin * 2.0);
        let body = (k.scroll.content + ui.px(S16)).clamp(ui.px(48.0), (ui.size.y * TALL).max(ui.px(48.0)));
        let h = head + body + pad;
        let top = ui.px(32.0) + margin;
        let r = Rect::new(k.at.x.min(ui.size.x - w - margin).max(margin), k.at.y.min(ui.size.y - low - h - margin).max(top), w, h);
        let (alpha, cursor, first) = (ui.alpha, ui.input.cursor.take(), ui.access.len());
        ui.alpha = bezier(EASE, k.t);
        ui.panel(r, ui.px(ROUND_CARD), ui.alpha);
        ui.occlude(r);
        k.scroll.target += std::mem::take(&mut ui.input.scroll) * ui.px(60.0);
        let inner = Rect::new(r.x + pad, r.y, r.w - pad * 2.0, head);
        let status = a.status.label();
        let sw = ui.measure(status, ui.px(12.0), Font::Text);
        let title = &*a.title.lines().next().filter(|t| !t.is_empty()).map_or("Untitled agent".into(), |t| crate::privacy::chat(&a.id, t));
        let shown = ui.fit(title, big, Font::Title, (inner.w - sw - pad).max(1.0));
        ui.text_in(&shown, inner, big, TEXT, Font::Title, Some(inner));
        ui.text_in(status, Rect { x: inner.x + inner.w - sw, ..inner }, ui.px(12.0), DIM, Font::Text, Some(inner));
        let view = Rect::new(inner.x, r.y + head, inner.w, body);
        ui.pins = self.config.pins_said(&a.home);
        let slots = std::mem::take(&mut ui.slots);
        inspect::history(ui, a, &Touched::of(a), 0, self.config.tools_in_messages, v.now, &mut k.scroll, &mut k.open, &mut None, view, 0.0, None);
        ui.slots = slots;
        ui.pins.clear();
        ui.access.truncate(first);
        (ui.alpha, ui.input.cursor) = (alpha, cursor);
        ui.describe("peek", Role::Label, format!("Peek at {title}, {status}"), r);
        self.peeked = Some(k);
    }
}
