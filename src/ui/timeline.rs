use super::{AMBER, DIM, FAINT, RED, Rect, TEXT, Ui};
use crate::agents::{Agent, Status};
use crate::goal::{Goal, State, Verdict};
use accesskit::Role;

const DOT: f32 = 9.0;
const MAX_TRACK: f32 = 380.0;
const MAX_PITCH: f32 = 44.0;
const BREATH: f32 = 3.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dot {
    Pending,
    Active,
    Done,
    Failed,
    Waiting,
}

pub struct Item {
    pub list: usize,
    pub dot: Dot,
    pub text: String,
    pub active: String,
    pub at: Option<usize>,
    pub key: String,
    pub goal: Option<String>,
}

pub fn dot(status: &str, chat: Status) -> Dot {
    match (status, chat) {
        ("completed", _) => Dot::Done,
        ("in_progress", Status::Error) => Dot::Failed,
        ("in_progress", Status::NeedsPermission) => Dot::Waiting,
        ("in_progress", _) => Dot::Active,
        _ => Dot::Pending,
    }
}

pub fn items(a: &Agent, goal: Option<&Goal>) -> Vec<Item> {
    let lists = a.old_todos.iter().chain(std::iter::once(&a.todos)).filter(|l| !l.is_empty());
    let mut out = Vec::new();
    for (list, todos) in lists.enumerate() {
        for (i, t) in todos.iter().enumerate() {
            let chat = if a.pending_permission.is_some() { Status::NeedsPermission } else { a.status };
            out.push(Item { list, dot: dot(&t.status, chat), text: t.text.clone(), active: t.active.clone(), at: t.at, key: format!("tl:{}:{list}:{i}", a.id), goal: None });
        }
    }
    if let Some(g) = goal {
        let list = out.last().map_or(0, |i| i.list + 1);
        let clip = |t: &str| super::inspect::short(&t.split_whitespace().collect::<Vec<_>>().join(" "), 300);
        let mut add = |i: usize, dot: Dot, head: String, text: &str, at: Option<usize>| out.push(Item { list, dot, text: clip(text), active: String::new(), at, key: format!("tl:{}:goal:{i}", a.id), goal: Some(head) });
        for (i, r) in g.rounds.iter().enumerate() {
            let said = match r.verdict {
                Verdict::Met => "goal met",
                Verdict::Left => "goal not met yet",
                Verdict::Asks => "the goal needed you",
            };
            let dot = if r.verdict == Verdict::Asks && i + 1 == g.rounds.len() && g.state == State::Asks { Dot::Waiting } else { Dot::Done };
            add(i, dot, format!("Round {}, {said}", i + 1), &r.text, r.at);
        }
        let now = match g.state {
            State::Working if a.pending_permission.is_some() => Some((Dot::Waiting, "waiting for you")),
            State::Working => Some((Dot::Active, "in progress")),
            State::Paused => Some((Dot::Pending, "paused")),
            State::Met | State::Asks => None,
        };
        if let Some((dot, said)) = now {
            add(g.rounds.len(), dot, format!("Goal round {}, {said}", g.round()), if g.state == State::Paused { &g.why } else { &g.text }, g.at);
        }
    }
    out
}

pub fn finished(items: &[Item], list: usize, last: usize) -> bool {
    list < last && items.iter().filter(|i| i.list == list).all(|i| i.dot == Dot::Done)
}

pub fn spread(items: &[Item], width: f32, dot: f32, pitch: f32) -> Vec<f32> {
    let last = items.last().map_or(0, |i| i.list);
    let weights: Vec<f32> = items
        .windows(2)
        .map(|w| match (w[0].list == w[1].list, finished(items, w[0].list, last)) {
            (true, true) => 0.35,
            (true, false) => 1.0,
            _ => 1.25,
        })
        .collect();
    let total: f32 = weights.iter().sum();
    let span = (width - dot).max(0.0);
    let span = if total > 0.0 { span.min(total * pitch) } else { 0.0 };
    let mut x = dot * 0.5;
    let mut out = vec![x];
    for w in &weights {
        x += span * w / total;
        out.push(x);
    }
    out.truncate(items.len());
    out
}

pub fn target(a: &Agent, at: Option<usize>) -> Option<usize> {
    let from = at?.checked_sub(a.past.len())?;
    (!a.messages.is_empty()).then(|| from.saturating_sub(1).min(a.messages.len() - 1))
}

pub fn height(ui: &Ui) -> f32 {
    ui.px(22.0)
}

fn tone(d: Dot) -> [u8; 4] {
    match d {
        Dot::Pending | Dot::Done => FAINT,
        Dot::Active => TEXT,
        Dot::Failed => RED,
        Dot::Waiting => AMBER,
    }
}

fn state_name(d: Dot) -> &'static str {
    match d {
        Dot::Pending => "Pending",
        Dot::Active => "In progress",
        Dot::Done => "Done",
        Dot::Failed => "Failed",
        Dot::Waiting => "Waiting for you",
    }
}

pub fn draw(ui: &mut Ui, a: &Agent, goal: Option<&Goal>, row: Rect, open: &mut bool) -> Option<usize> {
    let all = items(a, goal);
    if all.is_empty() || row.h < 1.0 {
        return None;
    }
    let mut jump = None;
    let (d, gap) = (ui.px(DOT), ui.px(8.0));
    let icon = Rect::new(row.x, row.y, row.h.min(ui.px(22.0)), row.h);
    let shut = ui.px(2.0);
    let hot = ui.hovered(icon);
    let ink = if hot { TEXT } else { DIM };
    let mid = icon.y + icon.h * 0.5;
    let step = ui.px(5.0);
    ui.fill(Rect::new(icon.x + icon.w * 0.5 - step - shut * 0.5, mid - shut * 0.25, step * 2.0 + shut, shut * 0.5), 0.0, super::veil(super::STEP_LINE, if hot { 0.5 } else { 0.28 }));
    for k in 0..3 {
        let c = icon.x + icon.w * 0.5 + (k as f32 - 1.0) * step;
        let s = if k == 1 { shut * 1.8 } else { shut * 1.4 };
        ui.fill(Rect::new(c - s * 0.5, mid - s * 0.5, s, s), s * 0.5, [ink[0] as f32 / 255.0, ink[1] as f32 / 255.0, ink[2] as f32 / 255.0, ink[3] as f32 / 255.0]);
    }
    ui.hint(icon, if *open { "Hide the progress timeline" } else { "Show the progress timeline" });
    ui.describe(format!("timeline-toggle:{}", a.id), Role::Button, if *open { "Hide the progress timeline" } else { "Show the progress timeline" }, icon);
    if ui.clicked(icon) {
        *open = !*open;
    }
    let t = ui.collapse(&format!("timeline-open:{}", a.id), *open);
    if t < 0.01 {
        return None;
    }
    let avail = (row.w - icon.w - gap).max(0.0);
    let width = avail.min(ui.px(MAX_TRACK)) * t;
    let left = row.x + icon.w + gap;
    let xs = spread(&all, width, d, ui.px(MAX_PITCH));
    let last = all.last().map_or(0, |i| i.list);
    let alpha = ui.alpha;
    ui.alpha *= t;
    let total = all.iter().filter(|i| i.goal.is_none()).count();
    let working = a.status == Status::Working;
    let mut centres = Vec::with_capacity(all.len());
    let mut before: Option<(f32, f32, usize, Dot)> = None;
    for (i, item) in all.iter().enumerate() {
        let x = ui.count(&format!("{}:x", item.key), xs[i] as f64) as f32;
        let squeeze = finished(&all, item.list, last);
        let scale = ui.count(&format!("{}:s", item.key), if squeeze { 0.72 } else { 1.0 }) as f32;
        let [r, g, b, al] = super::inspect::linear(tone(item.dot)).map(|c| c as f64);
        let (r, g, b, al) = (
            ui.count(&format!("{}:r", item.key), r) as f32,
            ui.count(&format!("{}:g", item.key), g) as f32,
            ui.count(&format!("{}:b", item.key), b) as f32,
            ui.count(&format!("{}:a", item.key), al) as f32,
        );
        let filled = ui.count(&format!("{}:f", item.key), (item.dot != Dot::Pending) as u8 as f64) as f32;
        let enter = ui.count(&format!("{}:e", item.key), 1.0) as f32;
        centres.push(x);
        let breathe = item.dot == Dot::Active && working && !ui.reduced;
        let swell = if breathe { (ui.time * std::f32::consts::TAU / BREATH).sin() * 0.5 + 0.5 } else { 0.0 };
        ui.breathing |= breathe;
        let size = d * scale * (1.0 + swell * 0.18) * (0.4 + 0.6 * enter);
        let c = (left + x.max(0.0), row.y + row.h * 0.5);
        let rect = Rect::new((c.0 - size * 0.5).round(), (c.1 - size * 0.5).round(), size.round(), size.round());
        let colour = [r / 255.0, g / 255.0, b / 255.0, al / 255.0];
        if let Some((px, ps, _, dot)) = before.filter(|b| b.2 == item.list) {
            let (from, to, thick) = (px + ps * 0.5 + ui.px(3.0), c.0 - size * 0.5 - ui.px(3.0), ui.px(1.5));
            let lit = ui.count(&format!("{}:l", item.key), if dot == Dot::Done { 0.42 } else { 0.14 }) as f32;
            if to > from {
                ui.fill(Rect::new(from, c.1 - thick * 0.5, to - from, thick), thick * 0.5, super::veil(super::STEP_LINE, lit * enter));
            }
        }
        before = Some((c.0, size, item.list, item.dot));
        if item.dot == Dot::Active && breathe {
            let halo = size * (1.5 + swell * 0.5);
            ui.fill(Rect::new(c.0 - halo * 0.5, c.1 - halo * 0.5, halo, halo), halo * 0.5, [colour[0], colour[1], colour[2], 0.16 * (1.0 - swell * 0.5)]);
        }
        if filled < 0.999 {
            ui.outline(rect, size * 0.5, [colour[0], colour[1], colour[2], colour[3] * (1.0 - filled)]);
        }
        if filled > 0.001 {
            ui.fill(rect, size * 0.5, [colour[0], colour[1], colour[2], colour[3] * filled]);
        }
        let hit = Rect::new(c.0 - d, row.y, d * 2.0, row.h);
        let head = item.goal.clone().unwrap_or_else(|| format!("Step {} of {total}, {}", i + 1, state_name(item.dot)));
        let mut tip = format!("{head}\n{}", item.text);
        if !item.active.is_empty() && item.active != item.text {
            tip.push_str(&format!("\n{}", item.active));
        }
        ui.hint(hit, &tip);
        ui.describe(format!("{}:dot", item.key), Role::Button, tip.replace('\n', ": "), hit);
        if ui.clicked(hit) {
            jump = target(a, item.at);
        }
    }
    ui.alpha = alpha;
    jump
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentEvent, Message, Store, Todo};

    fn todo(text: &str, status: &str) -> Todo {
        Todo { id: String::new(), text: text.into(), active: String::new(), status: status.into(), at: None }
    }

    fn items_of(lists: &[&[&str]]) -> Vec<Item> {
        lists
            .iter()
            .enumerate()
            .flat_map(|(l, v)| v.iter().enumerate().map(move |(i, s)| Item { list: l, dot: dot(s, Status::Working), text: String::new(), active: String::new(), at: None, key: format!("{l}{i}"), goal: None }))
            .collect()
    }

    #[test]
    fn a_step_shows_the_chats_trouble_only_while_it_is_in_progress() {
        assert_eq!(dot("pending", Status::Error), Dot::Pending);
        assert_eq!(dot("completed", Status::Error), Dot::Done);
        assert_eq!(dot("in_progress", Status::Working), Dot::Active);
        assert_eq!(dot("in_progress", Status::NeedsPermission), Dot::Waiting);
        assert_eq!(dot("in_progress", Status::Error), Dot::Failed);
    }

    #[test]
    fn no_todos_means_no_items_and_each_status_maps_to_its_dot() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: crate::agents::Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
        assert!(items(store.get("a").unwrap(), None).is_empty());
        store.apply("a", AgentEvent::Todos(vec![todo("One", "completed"), todo("Two", "in_progress"), todo("Three", "pending")]));
        let a = store.get("a").unwrap();
        assert_eq!(items(a, None).iter().map(|i| i.dot).collect::<Vec<_>>(), [Dot::Done, Dot::Active, Dot::Pending]);
    }

    #[test]
    fn a_goal_adds_its_rounds_after_the_todos_as_their_own_list() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: crate::agents::Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Todos(vec![todo("One", "completed")]));
        let mut g = crate::goal::Goal::new("tests pass");
        g.rounds.push(crate::goal::Round { verdict: Verdict::Left, text: "docs".into(), at: Some(1) });
        let shape = |g: &Goal| items(store.get("a").unwrap(), Some(g)).iter().map(|i| (i.list, i.dot)).collect::<Vec<_>>();
        assert_eq!(shape(&g), [(0, Dot::Done), (1, Dot::Done), (1, Dot::Active)]);
        g.halt("you stopped it");
        assert_eq!(shape(&g)[2], (1, Dot::Pending));
        g.state = State::Asks;
        g.rounds[0].verdict = Verdict::Asks;
        assert_eq!(shape(&g), [(0, Dot::Done), (1, Dot::Waiting)]);
    }

    #[test]
    fn the_same_total_width_is_shared_by_more_dots_as_they_are_added() {
        let wide = 600.0;
        for n in [3usize, 6, 12] {
            let it = items_of(&[&vec!["pending"; n]]);
            let xs = spread(&it, wide, 9.0, 1e6);
            assert_eq!(xs.len(), n);
            assert!((xs[n - 1] - (wide - 4.5)).abs() < 0.01, "the last dot stays at the end: {xs:?}");
            assert!(xs.windows(2).all(|w| w[1] > w[0]));
        }
        let few = spread(&items_of(&[&["pending", "pending"]]), wide, 9.0, 44.0);
        assert!((few[1] - few[0] - 44.0).abs() < 0.01, "a short list does not stretch past the pitch cap");
    }

    #[test]
    fn finished_lists_squeeze_and_the_current_one_keeps_its_room() {
        let it = items_of(&[&["completed", "completed", "completed"], &["pending", "pending", "pending"]]);
        let xs = spread(&it, 400.0, 9.0, 1e6);
        let (old, new) = (xs[1] - xs[0], xs[4] - xs[3]);
        assert!(old < new * 0.5, "finished {old} against current {new}");
        assert!(xs[3] - xs[2] > old, "a gap separates the lists");
        let lone = items_of(&[&["completed", "completed"]]);
        assert!(!finished(&lone, 0, 0), "a list with nothing after it is still the current one");
        assert!(finished(&it, 0, 1) && !finished(&it, 1, 1));
    }

    #[test]
    fn spread_handles_one_dot_and_no_room() {
        assert_eq!(spread(&items_of(&[&["pending"]]), 100.0, 9.0, 44.0), [4.5]);
        assert!(spread(&[], 100.0, 9.0, 44.0).is_empty());
        assert_eq!(spread(&items_of(&[&["pending", "pending"]]), 0.0, 9.0, 44.0), [4.5, 4.5]);
    }

    #[test]
    fn a_step_remembers_where_it_started_and_a_click_goes_to_the_message_before_its_tool_call() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: crate::agents::Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
        for k in 0..4 {
            store.apply("a", AgentEvent::Text(Message { user: k == 0, text: format!("m{k}"), ..Default::default() }));
        }
        store.apply("a", AgentEvent::Todos(vec![todo("One", "in_progress"), todo("Two", "pending")]));
        store.apply("a", AgentEvent::Text(Message { text: "later".into(), ..Default::default() }));
        store.apply("a", AgentEvent::Todos(vec![todo("One", "completed"), todo("Two", "in_progress")]));
        let a = store.get("a").unwrap();
        assert_eq!(a.todos.iter().map(|t| t.at).collect::<Vec<_>>(), [Some(4), Some(5)]);
        assert_eq!(target(a, a.todos[0].at), Some(3));
        assert_eq!(target(a, None), None);
    }

    #[test]
    fn a_finished_list_is_kept_when_a_new_one_replaces_it_and_dropped_dots_leave() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: crate::agents::Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Todos(vec![todo("One", "completed"), todo("Two", "completed")]));
        store.apply("a", AgentEvent::Todos(vec![todo("Three", "in_progress"), todo("Four", "pending")]));
        let a = store.get("a").unwrap();
        assert_eq!(a.old_todos.len(), 1);
        let all = items(a, None);
        assert_eq!(all.iter().map(|i| i.list).collect::<Vec<_>>(), [0, 0, 1, 1]);
        store.apply("a", AgentEvent::Todos(vec![todo("Three", "completed")]));
        assert_eq!(items(store.get("a").unwrap(), None).len(), 3);
    }
}
