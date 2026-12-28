use super::*;

const SECS: f32 = 3.0;
const SHOWN: usize = 3;
const PEEK: f32 = 12.0;
const TUCK: f32 = 0.05;
const STIFF: f32 = 320.0;
const DAMP: f32 = 30.0;
const STEP: f32 = 1.0 / 240.0;

type Button = (&'static str, &'static str, String, &'static str);

#[derive(Default)]
pub(super) struct Toasts {
    list: Vec<Toast>,
    area: Rect,
}

struct Toast {
    text: String,
    ok: bool,
    age: f32,
    gone: bool,
    t: f32,
    y: Option<[f32; 2]>,
    depth: [f32; 2],
}

struct Plan {
    w: f32,
    h: f32,
    room: f32,
    wide: f32,
    tall: f32,
    below: bool,
    widths: Vec<f32>,
}

fn spring([x, v]: &mut [f32; 2], to: f32, dt: f32, reduced: bool) -> bool {
    if reduced || ((*x - to).abs() < 0.002 && v.abs() < 0.01) {
        (*x, *v) = (to, 0.0);
        return false;
    }
    let mut left = dt.min(0.1);
    while left > 0.0 {
        let step = left.min(STEP);
        *v += (STIFF * (to - *x) - DAMP * *v) * step;
        *x += *v * step;
        left -= step;
    }
    true
}

fn words(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter(|c| !c.is_ascii_digit())
}

fn plan(ui: &mut Ui, text: &str, buttons: &[Button]) -> Plan {
    let (size, pad, gap, lead, high) = (ui.px(13.0), ui.px(S12), ui.px(S8), ui.px(S24), ui.px(S24));
    let line = (size * LINE).round();
    let widths: Vec<f32> = buttons.iter().map(|b| ui.measure(b.0, size, Font::Label).ceil() + ui.px(S16)).collect();
    let acts: f32 = widths.iter().map(|w| w + gap).sum();
    let most = (ui.size.x - ui.px(S16) * 2.0).min(ui.px(400.0)) - pad * 2.0 - lead;
    let wide = ui.measure(text, size, Font::Text).ceil() + 1.0;
    let below = buttons.len() > 1 && wide + acts > most;
    let room = if below { most } else { most - acts };
    let tall = if wide > room { ui.wrapped_height(text, size, room).max(line) } else { line };
    let across = if below { wide.min(room).max(acts - gap) } else { wide.min(room) + acts };
    let h = if below { tall + gap + high } else { tall.max(high) } + pad * 2.0;
    Plan { w: lead + across + pad * 2.0, h, room, wide, tall, below, widths }
}

fn draw(ui: &mut Ui, r: Rect, p: &Plan, icon: Option<(&str, [u8; 4])>, text: &str, key: &str, buttons: &[Button], (e, seen): (f32, f32)) -> Option<usize> {
    let (size, pad, gap, lead, high) = (ui.px(13.0), ui.px(S12), ui.px(S8), ui.px(S24), ui.px(S24));
    ui.popup(r, ui.px(ROUND_CARD), e);
    ui.occlude(r);
    let alpha = ui.alpha;
    ui.alpha *= e * seen;
    let at = Rect::new(r.x + pad + lead, if p.below { r.y + pad } else { (r.y + (r.h - p.tall) * 0.5).round() }, p.wide.min(p.room), p.tall);
    ui.describe(key.to_string(), Role::Alert, text.to_string(), at);
    let mut picked = None;
    if seen > 0.01 {
        let first = Rect { x: r.x + pad, h: (size * LINE).round(), ..at };
        match icon {
            Some((icon, tone)) => _ = ui.text_in(icon, first, size, tone, Font::Icon, Some(r)),
            None => _ = ui.row_orb(first, Some(r)),
        }
        ui.wrapped(text, Vec2::new(at.x, at.y), size, TEXT, Font::Text, if p.wide > p.room { p.room } else { 0.0 }, Some(r));
    }
    if seen > 0.5 {
        let mut x = r.x + r.w - pad - p.widths.iter().map(|w| w + gap).sum::<f32>() + gap;
        let y = if p.below { at.y + p.tall + gap } else { (r.y + (r.h - high) * 0.5).round() };
        for (i, ((label, key, said, tip), w)) in buttons.iter().zip(&p.widths).enumerate() {
            let b = Rect::new(x.round(), y, *w, high);
            ui.fill(b, ui.px(ROUND), super::super::KEY);
            if ui.button(b) {
                picked = Some(i);
            }
            ui.text_in(label, Rect { x: b.x + ui.px(S8), ..b }, size, TEXT, Font::Label, Some(r));
            ui.describe(key.to_string(), Role::Button, said.clone(), b);
            ui.hint(b, tip);
            x += w + gap;
        }
    }
    ui.alpha = alpha;
    picked
}

impl Shell {
    fn hear_notice(&mut self) {
        let list = &mut self.toasts.list;
        let Some(said) = self.notice.clone() else {
            if let Some(t) = list.last_mut() {
                t.gone = true;
            }
            return self.notice_at.0.clear();
        };
        if said == self.notice_at.0 {
            return;
        }
        let same = list.pop_if(|t| t.text.ends_with('…') || words(&t.text).eq(words(&said)));
        let (t, y, depth) = same.map_or((0.0, None, [0.0; 2]), |t| (t.t, t.y, t.depth));
        list.push(Toast { text: said.clone(), ok: self.notice_ok, age: 0.0, gone: false, t, y, depth });
        self.notice_at.0 = said;
        let over = list.iter().filter(|t| !t.gone).count().saturating_sub(SHOWN);
        list.iter_mut().filter(|t| !t.gone).take(over).for_each(|t| t.gone = true);
    }

    pub(super) fn notices(&mut self, ui: &mut Ui) -> Option<Action> {
        if self.config.first_run {
            return None;
        }
        self.hear_notice();
        let mut action = None;
        let (gap, dt) = (ui.px(S8), ui.dt);
        let mut top = ui.px(super::super::CAPTION + S12);
        let offer = self.resume_offer.clone().map(|text| {
            let buttons: [Button; 2] = [
                ("Dismiss", "dismiss-resume", "Dismiss: Leave them stopped (Esc)".into(), "Leave them stopped (Esc)"),
                ("Resume", "resume-chats", "Resume: Start the interrupted chats again where they were (Enter)".into(), "Start the interrupted chats again where they were (Enter)"),
            ];
            let p = plan(ui, &text, &buttons);
            (text, buttons, p)
        });
        if let Some((text, buttons, p)) = offer {
            let right = self.toast_edge(ui, top, p.w, p.h);
            let r = Rect::new(right - p.w, top, p.w, p.h);
            if let Some(i) = draw(ui, r, &p, Some((REOPEN, TEXT)), &text, "resume-offer", &buttons, (1.0, 1.0)) {
                action = Some(Action::Interrupted(i == 1));
            }
            top += p.h + gap;
        }

        let mut list = std::mem::take(&mut self.toasts.list);
        let open = !list.is_empty() && ui.input.cursor.is_some_and(|c| self.toasts.area.contains(c));
        for t in &mut list {
            t.age += if open { 0.0 } else { ui.passed };
            t.gone |= t.age > SECS;
            t.t = (t.t + ui.motion_dt() / if t.gone { -BASE } else { BASE }).clamp(0.0, 1.0);
        }
        list.retain(|t| !t.gone || t.t > 0.0);
        if self.notice.is_some() && !list.last().is_some_and(|t| Some(&t.text) == self.notice.as_ref()) {
            (self.notice, self.notice_ok) = (None, false);
            self.notice_at.0.clear();
        }
        if self.undo.as_ref().is_some_and(|u| !list.iter().any(|t| t.text == u.0)) {
            self.undo = None;
        }
        let buttons: Vec<Vec<Button>> = list.iter().map(|t| self.undo.iter().filter(|u| u.0 == t.text).map(|_| ("Undo", "undo", format!("Undo: {}, Ctrl+Z", t.text), "Undo (Ctrl+Z)")).collect()).collect();
        let plans: Vec<Plan> = list.iter().zip(&buttons).map(|(t, b)| plan(ui, &t.text, b)).collect();
        let live = list.iter().filter(|t| !t.gone).count();
        let front = plans.last().map_or((0.0, 0.0), |p| (p.w, p.h));
        let right = self.toast_edge(ui, top, plans.iter().map(|p| p.w).fold(0.0, f32::max), front.1);
        let (mut y, mut place, mut taken, mut area) = (top, 0, false, Rect::default());
        let last = list.len().saturating_sub(1);
        for (i, ((t, p), buttons)) in list.iter_mut().zip(&plans).zip(&buttons).enumerate() {
            let to = if open { y } else { top + ui.px(PEEK) * place as f32 };
            let back = if open || t.gone { 0.0 } else { live.saturating_sub(place + 1) as f32 };
            if !t.gone {
                (y, place) = (y + p.h + gap, place + 1);
            }
            let at = t.y.get_or_insert([to, 0.0]);
            let mut moving = !t.gone && spring(at, to, dt, ui.reduced);
            moving |= !t.gone && spring(&mut t.depth, back, dt, ui.reduced);
            ui.breathing |= moving || t.t < 1.0;
            let depth = t.depth[0].max(0.0);
            let tucked = depth.min(1.0);
            let e = bezier(EASE, t.t);
            let (w, h) = (p.w + (front.0 - p.w) * tucked, p.h + (front.1 - p.h) * tucked);
            let inset = w * TUCK * 0.5 * depth;
            let r = Rect::new((right - w + inset + (1.0 - e) * ui.px(S16)).round(), at[0].round(), (w - inset * 2.0).round(), h.round());
            let warn = [ULTRA_WARN, AUTO_ULTRA].contains(&t.text.as_str());
            let icon = if warn { Some((MAX_WARNING, super::super::AMBER)) } else if !t.ok { Some((MAX_WARNING, RED)) } else if t.text.ends_with('…') { None } else { Some((inspect::status_icon(crate::agents::Status::Done), TEXT)) };
            let key = if i == last { "notice".to_string() } else { format!("notice:{}", last - i) };
            taken |= draw(ui, r, p, icon, &t.text, &key, buttons, (e, 1.0 - tucked)).is_some() && !t.gone;
            area = if area.w > 0.0 { Rect::new(area.x.min(r.x), area.y.min(r.y), area.w.max(right - area.x.min(r.x)), (r.y + r.h).max(area.y + area.h) - area.y.min(r.y)) } else { r };
        }
        (self.toasts.list, self.toasts.area) = (list, area);
        if taken {
            action = self.take_back(ui).or(action);
        }
        action
    }

    /// Where a toast ends on the right: the window's edge, or left of a page it would hide.
    fn toast_edge(&self, ui: &Ui, top: f32, w: f32, h: f32) -> f32 {
        let edge = ui.size.x - ui.px(S16);
        let spot = Rect::new(edge - w, top, w, h);
        let page = ui.natives.iter().filter(|n| n.1.overlaps(&spot)).map(|n| n.1.x - ui.px(S32)).fold(edge, f32::min);
        if page - w >= ui.px(S16) { page } else { edge }
    }
}
