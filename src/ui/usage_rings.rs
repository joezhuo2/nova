use super::*;

pub fn remaining(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    match (d, h) {
        (0, 0) => format!("{m}m"),
        (0, _) => format!("{h}h{m:02}m"),
        _ => format!("{d}d{h}h"),
    }
}

pub(super) fn usage_text(name: &str, window: Option<Window>, now: u64) -> String {
    match window {
        Some(w) if w.resets_at == 0 => format!("{name}\t{:.0}%", w.used * 100.0),
        Some(w) => format!("{name}\t{:.0}%\t{REFRESH}{}", w.used * 100.0, remaining(w.resets_at.saturating_sub(now))),
        None => format!("{name}\t–"),
    }
}

pub(super) fn credits_text(c: crate::agents::Credits) -> String {
    let money = |v: f64| if c.usd { format!("${v:.2}") } else { format!("{v:.2}") };
    match c.limit {
        Some(limit) => format!("Credits\t{} / {}", money(c.used), money(limit).trim_end_matches(".00")),
        None => format!("Credits\t{}", money(c.used)),
    }
}

pub(super) fn spoken(lines: &str) -> String {
    lines.replace('\t', " ").replace(REFRESH, "resets in ").replace('\n', ", ")
}

/// Neutral, then yellow past 60%, amber past 75% and red past 90%.
pub(super) fn usage_color(used: f64) -> [u8; 4] {
    let pct = (used * 100.0).round();
    [(90.0, RED), (75.0, super::super::AMBER), (60.0, super::super::CAUTION)].into_iter().find(|t| pct > t.0).map_or(DIM, |t| t.1)
}

/// One line per limit, its cells split by tabs: 5h, 7d, then Fable and usage credits when the account has them.
pub(super) fn usage_lines(usage: Option<Usage>, now: u64) -> String {
    let Some(u) = usage else { return "Usage: not known yet".into() };
    let mut lines = vec![usage_text("5h", Some(u.five_hour), now), usage_text("7d", Some(u.seven_day), now)];
    lines.extend(u.fable.map(|f| usage_text("Fable", Some(f), now)));
    lines.extend(u.credits.map(credits_text));
    lines.join("\n")
}

pub(super) type Known<'a> = (Option<Usage>, &'a BTreeMap<String, Limits>, &'a BTreeMap<String, String>);

pub(super) fn rolled_sets(ui: &mut Ui, place: &str, on: &[String], (usage, limits, names): Known, now: u64) -> (Vec<RingSet>, Vec<RingSet>) {
    let key = |id: &str, name: &str| format!("{place}:{id}:{}:{name}", names.get(id).map_or("", String::as_str));
    let mut roll = |id: &str, name: &str, w: Window| Window { used: ui.count(&key(id, name), w.used), resets_at: ui.count_until(&key(id, &format!("{name}:reset")), w.resets_at, now) };
    let shown = usage.map(|u| Usage { five_hour: roll("claude", "5h", u.five_hour), seven_day: roll("claude", "7d", u.seven_day), fable: u.fable.map(|f| roll("claude", "fable", f)), ..u });
    let moved = limits.iter().map(|(id, all)| (id.clone(), all.iter().map(|(name, w)| (name.clone(), roll(id, name, *w))).collect())).collect();
    let credits = usage.and_then(|u| u.credits).map(|c| crate::agents::Credits { used: ui.count(&key("claude", "credits"), c.used), ..c });
    let shown = shown.map(|u| Usage { credits, ..u });
    [(shown, &moved), (usage, limits)].map(|(usage, limits)| {
        let mut sets = ring_sets(on, usage, limits, now);
        login_rows::name_sets(&mut sets, names);
        sets
    }).into()
}

pub(super) const CYCLE_TIP: &str = "Click for the next provider, Shift+click keeps this open";
pub(super) type RingSet = (&'static str, &'static str, Vec<Window>, String);

pub(super) fn ring_sets(on: &[String], usage: Option<Usage>, limits: &BTreeMap<String, Limits>, now: u64) -> Vec<RingSet> {
    let zero = Window { used: 0.0, resets_at: 0 };
    let claude = ("claude", "Claude", vec![usage.map_or(zero, |u| u.seven_day), usage.map_or(zero, |u| u.five_hour)], usage_lines(usage, now));
    let others = PROVIDERS.iter().filter(|p| on.iter().any(|x| x == p.id)).map(|p| match limits.get(p.id).filter(|l| !l.is_empty()) {
        Some(l) => (p.id, p.name, l.iter().map(|w| w.1).collect(), l.iter().map(|w| usage_text(&w.0, Some(w.1), now)).collect::<Vec<_>>().join("\n")),
        None => (p.id, p.name, vec![zero], String::new()),
    });
    let mut sets: Vec<RingSet> = std::iter::once(claude).chain(others).collect();
    if sets.len() > 1 {
        sets.iter_mut().for_each(|s| s.3 = [s.1, s.3.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"));
    }
    sets
}

pub(super) fn next_ring(sets: &[RingSet], shown: usize) -> &'static str {
    sets[(shown + 1) % sets.len()].0
}

pub(super) type RingNumber = (String, [u8; 4], f32);

pub(super) fn usage_rings(ui: &mut Ui, (id, name, windows, tip): &RingSet, (first, mark, cycle, squeeze): (bool, f32, bool, f32), number: Option<&RingNumber>, at: Rect) {
    let shown = number.map_or(0.0, |n| n.2);
    let centre = Vec2::new(at.x + mark + (at.w - mark - shown) * 0.5, at.y + at.h * 0.5);
    let (outer, thick) = (ui.px(11.0) * squeeze, ui.px(2.5).max(2.0) * squeeze);
    for (k, w) in windows.iter().enumerate() {
        ui.arc(centre, outer - k as f32 * (thick + ui.px(2.0) * squeeze), thick, w.used as f32, inspect::linear(usage_color(w.used)), super::super::RING_TRACK, None);
    }
    if let Some((text, color, w)) = number {
        let size = ui.px(12.0);
        ui.text_in(text, Rect { x: at.x + at.w - w, ..at }, size, *color, Font::Label, None);
    }
    if mark > 0.0 {
        let (letter, size) = (name[..1].to_uppercase(), ui.px(11.0));
        let w = ui.measure(&letter, size, Font::Label);
        ui.text_in(&letter, Rect { x: (at.x + (mark + ui.px(5.0) - w) * 0.5).round(), w, ..at }, size, DIM, Font::Label, None);
    }
    let tip = if cycle { format!("{tip}\n{CYCLE_TIP}") } else { tip.clone() };
    ui.describe(if first { "usage:rings".to_string() } else { format!("usage:rings:{id}") }, Role::Button, spoken(&tip), at);
}

impl Shell {
    pub(super) fn ring_click(&mut self, id: &'static str, next: Option<&str>, shift: bool) {
        match next.filter(|_| !shift) {
            Some(id) => {
                self.config.rings_shown = if id == "claude" { String::new() } else { id.into() };
                self.config.save();
            }
            None => {
                self.usage_open = !(self.usage_open && self.usage_at == id);
                self.usage_at = id;
            }
        }
    }

    pub(super) fn shows(&self, id: &str) -> bool {
        let Some(p) = self.panels.last().filter(|p| self.open && !p.closing && id != "sessions") else { return id == "sessions" && self.sessions.open };
        p.kind() == id || p.group().is_some_and(|(g, _)| GROUPS[g].id == id)
    }
}
