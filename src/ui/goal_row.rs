use super::theme::{S4, S8, S12, S24};
use super::{AMBER, DIM, Font, Rect, TEXT, Ui};
use crate::agents::Agent;
use crate::goal::{Do, Goal, State};
use accesskit::Role;

const GOAL: &str = "\u{E7C1}";
const CHECK: &str = "\u{E73E}";
const EDIT: &str = "\u{E70F}";
const PAUSE: &str = "\u{E769}";
const RESUME: &str = "\u{E768}";
const CROSS: &str = "\u{E711}";
const TIP: usize = 400;
const BRIEF: f32 = 280.0;

pub fn height(ui: &Ui) -> f32 {
    ui.px(S24 + S4)
}

pub fn state(a: &Agent, g: &Goal, now: u64) -> (String, [u8; 4]) {
    match g.state {
        State::Met => ("Met".into(), TEXT),
        State::Asks => ("Needs you".into(), AMBER),
        State::Paused => (format!("Paused: {}", g.why), DIM),
        State::Working if a.pending_permission.is_some() => ("Needs you".into(), AMBER),
        State::Working if a.busy() => (format!("Working · round {}", g.round()), DIM),
        State::Working if a.limited_until.is_some_and(|u| u > now) => ("Waiting for the usage limit to reset".into(), DIM),
        State::Working if !a.tasks.is_empty() => ("Waiting for background work".into(), DIM),
        State::Working => (format!("Working · round {}", g.round()), DIM),
    }
}

pub fn draw(ui: &mut Ui, a: &Agent, g: &Goal, row: Rect) -> Option<Do> {
    let alpha = ui.alpha;
    let whole = height(ui);
    ui.alpha *= (row.h / whole * 2.0 - 1.0).clamp(0.0, 1.0);
    let (size, side) = (ui.px(12.0), ui.px(S24));
    let line = Rect { h: side, ..row };
    let icon = Rect { w: ui.px(22.0), ..line };
    let (said, tone) = state(a, g, crate::context::now());
    ui.morph(&format!("goal-icon:{}", a.id), (GOAL, if tone == AMBER { AMBER } else { DIM }), (CHECK, TEXT), g.state == State::Met, icon, size);
    let mut picked = None;
    let mut right = row.x + row.w;
    let mut button = |ui: &mut Ui, key: &str, tip: &str, what: Do, icon: Option<&str>| {
        right -= side;
        let r = Rect { x: right, w: side, ..line };
        if ui.button(r) {
            picked = Some(what);
        }
        match icon {
            Some(icon) => ui.press_icon(&format!("goal-{key}:{}", a.id), r, icon, size, DIM),
            None => ui.morph(&format!("goal-{key}:{}", a.id), (PAUSE, DIM), (RESUME, DIM), g.state == State::Paused, r, size),
        }
        ui.hint(r, tip);
        ui.describe(format!("goal-{key}:{}", a.id), Role::Button, tip, r);
        right
    };
    let mut end = button(ui, "clear", "End the goal", Do::Clear, Some(CROSS));
    if g.state == State::Paused {
        end = button(ui, "pause", "Go on with the goal", Do::Resume, None);
    } else if g.state == State::Working {
        end = button(ui, "pause", "Pause the goal after this turn", Do::Pause, None);
    }
    end = button(ui, "edit", "Edit the goal", Do::Edit, Some(EDIT)).min(end);
    let left = icon.x + icon.w + ui.px(S8);
    let room = (end - ui.px(S8) - left).max(0.0);
    let brief = said.split([':', '·']).next().unwrap_or_default().trim();
    let brief = if ui.measure(&said, size, Font::Text) > room * 0.5 && room < ui.px(BRIEF) { brief } else { &said };
    let short = ui.fit(brief, size, Font::Text, room * 0.5);
    let sw = ui.measure(&short, size, Font::Text);
    let at = Rect { x: end - ui.px(S8) - sw, w: sw, ..line };
    ui.text_in(&short, at, size, tone, Font::Text, Some(line));
    let words = g.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let body = Rect { x: left, w: (room - sw - ui.px(S12)).max(0.0), ..line };
    let shown = ui.fit(&words, size, Font::Text, body.w);
    ui.text_in(&shown, body, size, TEXT, Font::Text, Some(line));
    let clip = |t: &str| super::inspect::short(&t.split_whitespace().collect::<Vec<_>>().join(" "), TIP);
    let whole = match g.state {
        State::Met | State::Asks => format!("{said}: {}", clip(&g.why)),
        _ => said.clone(),
    };
    let tip = format!("{}\n{whole}", clip(&g.text));
    ui.hint(Rect { w: end - ui.px(S8) - icon.x, ..icon }, &tip);
    ui.describe(format!("goal:{}", a.id), Role::Label, format!("Goal: {words}. {whole}"), Rect { w: end - icon.x, ..icon });
    ui.alpha = alpha;
    picked
}
