use super::{DIM, Font, KEY, LINE, Rect, Scroll, TEXT, Ui};
use crate::agents::Permission;
use accesskit::Role;
use glam::Vec2;
use serde_json::{Map, Value, json};
use winit::keyboard::NamedKey;

const PICKED: [f32; 4] = [0.35, 0.55, 1.0, 0.26];

#[derive(Default)]
pub struct Asked {
    pub request: String,
    pub page: usize,
    pub picks: Vec<Vec<usize>>,
    pub other: Vec<String>,
    pub typing: bool,
    pub scroll: Scroll,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Approve(&'static str),
    Keep,
    Next,
    Back,
    Submit,
    Decline,
}

pub fn is_card(p: &Permission) -> bool {
    matches!(p.tool.as_str(), "ExitPlanMode" | "AskUserQuestion" | "Elicitation")
}

pub fn declined() -> Value {
    json!({"action": "decline"})
}

pub fn elicited(p: &Permission, a: &Asked) -> Result<Value, String> {
    let mut content = Map::new();
    for (i, q) in questions(p).iter().enumerate() {
        let said = answer(q, a.picks.get(i).map(Vec::as_slice).unwrap_or_default(), a.other.get(i).map_or("", String::as_str));
        let name = q["question"].as_str().unwrap_or_default().lines().last().unwrap_or_default();
        let number = || format!("{name} needs a number");
        let value: Value = match q["kind"].as_str() {
            _ if said.is_empty() && q["optional"] == true => continue,
            _ if said.is_empty() => return Err(format!("{name} needs an answer")),
            Some("confirm") if said == "Decline" => return Ok(declined()),
            Some("confirm") => continue,
            Some("boolean") => (said == "Yes").into(),
            Some("integer") => said.parse::<i64>().map_err(|_| number())?.into(),
            Some("number") => said.parse::<f64>().map_err(|_| number())?.into(),
            Some("array") => said.split(", ").collect::<Vec<_>>().into(),
            _ => said.into(),
        };
        content.insert(q["key"].as_str().unwrap_or_default().into(), value);
    }
    Ok(if p.input["url"].is_string() { json!({"action": "accept"}) } else { json!({"action": "accept", "content": content}) })
}

fn questions(p: &Permission) -> &[Value] {
    p.input["questions"].as_array().map(Vec::as_slice).unwrap_or_default()
}

pub fn approve(p: &Permission, mode: &str) -> Value {
    json!({"behavior": "allow", "updatedInput": p.input, "updatedPermissions": [{"type": "setMode", "mode": mode, "destination": "session"}]})
}

pub fn deny(message: &str) -> Value {
    json!({"behavior": "deny", "message": message})
}

fn answer(q: &Value, picks: &[usize], other: &str) -> String {
    let options = q["options"].as_array().map(Vec::as_slice).unwrap_or_default();
    let chosen = picks.iter().filter_map(|&k| if k == options.len() { Some(other.trim()) } else { options.get(k)?["label"].as_str() });
    chosen.filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
}

pub fn answers(p: &Permission, a: &Asked) -> Option<Value> {
    let mut map = Map::new();
    for (i, q) in questions(p).iter().enumerate() {
        let said = answer(q, a.picks.get(i).map(Vec::as_slice).unwrap_or_default(), a.other.get(i).map_or("", String::as_str));
        if said.is_empty() {
            return None;
        }
        map.insert(q["question"].as_str()?.into(), said.into());
    }
    let mut input = p.input.clone();
    input["answers"] = map.into();
    Some(json!({"behavior": "allow", "updatedInput": input}))
}

pub fn height(ui: &mut Ui, p: &Permission, a: &Asked, w: f32, most: f32) -> f32 {
    let (size, row, buttons) = (ui.px(13.0), ui.px(30.0), ui.px(40.0));
    let body = match questions(p).get(a.page) {
        Some(q) => {
            let options = q["options"].as_array().map_or(0, Vec::len);
            (size * LINE).round() + ui.wrapped_height(q["question"].as_str().unwrap_or_default(), ui.px(14.0), w) + ui.px(8.0) + (options + 1) as f32 * row
        }
        None => ui.markdown_height(p.input["plan"].as_str().unwrap_or_default(), size, w - ui.px(20.0)) + ui.px(16.0),
    };
    (body + buttons).min(most).max(ui.px(120.0)).round()
}

fn button(ui: &mut Ui, right: f32, y: f32, label: &str, primary: bool, key: &str) -> (Rect, bool) {
    let (size, h) = (ui.px(13.0), ui.px(30.0));
    let w = ui.measure(label, size, Font::Text) + ui.px(24.0);
    let r = Rect::new((right - w).round(), y, w, h);
    ui.fill(r, ui.px(7.0), if primary { PICKED } else { KEY });
    let clicked = ui.button(r);
    ui.text_in(label, Rect { x: r.x + ui.px(12.0), ..r }, size, TEXT, Font::Text, None);
    ui.describe(key.to_string(), Role::Button, label, r);
    (r, clicked)
}

pub fn card(ui: &mut Ui, p: &Permission, a: &mut Asked, area: Rect, input: usize, focused: bool) -> Option<Step> {
    let (size, row, gap) = (ui.px(13.0), ui.px(30.0), ui.px(8.0));
    let bottom = area.y + area.h - ui.px(32.0);
    let mut step = None;
    let qs = questions(p);
    let Some(q) = qs.get(a.page) else {
        let view = Rect::new(area.x, area.y, area.w, (bottom - area.y - gap).max(0.0));
        ui.fill(view, ui.px(8.0), super::BUBBLE);
        let inner = Rect::new(view.x + ui.px(10.0), view.y + ui.px(8.0), view.w - ui.px(20.0), (view.h - ui.px(16.0)).max(0.0));
        let plan = p.input["plan"].as_str().unwrap_or_default();
        let content = ui.markdown_height(plan, size, inner.w);
        let y = ui.scroll_top(&mut a.scroll, inner, content);
        ui.markdown(plan, Vec2::new(inner.x, y), size, TEXT, inner.w, inner);
        let (keep, kept) = button(ui, area.x + area.w, bottom, "Keep planning", false, "plan:keep");
        let (auto, auto_on) = button(ui, keep.x - gap, bottom, "Approve + auto-accept edits", false, "plan:auto");
        let (_, approved) = button(ui, auto.x - gap, bottom, "Approve", true, "plan:approve");
        ui.hint(keep, "Sends the message box text as feedback");
        ui.hint(auto, "Approve, then accept edits without asking");
        if approved {
            step = Some(Step::Approve("default"));
        } else if auto_on {
            step = Some(Step::Approve("acceptEdits"));
        } else if kept {
            step = Some(Step::Keep);
        }
        return step;
    };
    let options = q["options"].as_array().map(Vec::as_slice).unwrap_or_default();
    let multi = q["multiSelect"] == true;
    a.picks.resize(qs.len(), Vec::new());
    a.other.resize(qs.len(), String::new());
    if options.is_empty() && a.picks[a.page].is_empty() {
        (a.picks[a.page], a.typing) = (vec![0], true);
    }
    let (other, typing, line) = (options.len(), a.typing && focused, (size * LINE).round());
    let view = Rect::new(area.x, area.y, area.w, (bottom - gap - area.y).max(0.0));
    let asked = q["question"].as_str().unwrap_or_default();
    let content = line + ui.wrapped_height(asked, ui.px(14.0), area.w) + ui.px(8.0) + (options.len() + 1) as f32 * row;
    let mut y = ui.scroll_top(&mut a.scroll, view, content);
    ui.scroll_cue(a.scroll.pos, content, view);
    let head = format!("Question {} of {} · {}", a.page + 1, qs.len(), q["header"].as_str().unwrap_or_default());
    ui.text(&head, Vec2::new(area.x, y), size, DIM, Font::Text, Some(view));
    y += line;
    y += ui.wrapped(asked, Vec2::new(area.x, y), ui.px(14.0), TEXT, Font::Text, area.w, Some(view)).y + ui.px(8.0);
    let mut enter = false;
    for k in 0..=options.len() {
        let full = Rect::new(area.x, y, area.w, row);
        let r = full.intersect(&view);
        y += row;
        let mark = Rect::new(r.x + ui.px(4.0), full.y + ((row - ui.px(18.0)) * 0.5).round(), ui.px(18.0), ui.px(18.0));
        let lx = mark.x + mark.w + ui.px(10.0);
        let field = Rect::new(lx, full.y + ((row - line) * 0.5).round(), (r.x + r.w - lx - ui.px(8.0)).max(0.0), line).intersect(&r);
        let picked = a.picks[a.page].contains(&k);
        if ui.button(r) && !(k == other && picked && ui.hovered(field)) {
            let picks = &mut a.picks[a.page];
            match (multi, picked) {
                (true, true) => picks.retain(|&i| i != k),
                (true, false) => picks.push(k),
                (false, _) => *picks = vec![k],
            }
        }
        if k == other && ui.input.pressed {
            a.typing = ui.hovered(r) && a.picks[a.page].contains(&k);
        }
        if mark.intersect(&view) == mark {
            ui.checkbox(&format!("option:{}:{k}", a.page), mark, picked, false);
        }
        let (label, about) = match options.get(k) {
            Some(o) => (o["label"].as_str().unwrap_or_default().to_string(), o["description"].as_str().unwrap_or_default()),
            None => (format!("Other: {}", a.other[a.page].trim()), ""),
        };
        if k == other {
            if typing {
                enter = ui.key(NamedKey::Enter);
                a.typing &= !ui.key(NamedKey::Escape);
                ui.input_field(input, field, size);
                a.other[a.page] = ui.inputs[input].text();
            } else {
                ui.input_text(input, field);
            }
            if a.other[a.page].trim().is_empty() {
                let ask = if options.is_empty() { "Type your answer" } else { "Other: type your own answer" };
                ui.text_in(ask, Rect { x: field.x + ui.caret_room(), ..full }, size, DIM, Font::Text, Some(r));
            }
        } else {
            let room = (r.x + r.w - lx - ui.px(8.0)).max(0.0);
            let name = ui.fit(&label, size, Font::Text, room);
            let lw = ui.text_in(&name, Rect { x: lx, ..full }, size, TEXT, Font::Text, Some(r));
            let rest = room - lw - ui.px(10.0);
            let said = if name == label && rest > 0.0 { ui.fit(about, size, Font::Text, rest) } else { String::new() };
            ui.text_in(&said, Rect { x: lx + lw + ui.px(10.0), ..full }, size, DIM, Font::Text, Some(r));
            if said != about {
                ui.hint(r, &if about.is_empty() { label.clone() } else { format!("{label}: {about}") });
            }
        }
        if r.h > 0.0 {
            let node = ui.access.len();
            ui.describe(format!("option:{k}"), if multi { Role::CheckBox } else { Role::RadioButton }, format!("{label}. {about}"), r);
            ui.access[node].value = Some(if picked { "selected" } else { "not selected" }.into());
        }
    }
    let last = a.page + 1 == qs.len();
    let ready = q["optional"] == true || !answer(q, &a.picks[a.page], &a.other[a.page]).is_empty();
    let (next, go) = button(ui, area.x + area.w, bottom, if last { "Submit" } else { "Next" }, ready, if last { "question:submit" } else { "question:next" });
    let mut left = next.x;
    if a.page > 0 {
        let (back, went) = button(ui, left - gap, bottom, "Back", false, "question:back");
        left = back.x;
        if went {
            step = Some(Step::Back);
        }
    }
    if p.tool == "Elicitation" && button(ui, left - gap, bottom, "Decline", false, "question:decline").1 {
        step = Some(Step::Decline);
    }
    if (go || enter) && ready {
        step = Some(if last { Step::Submit } else { Step::Next });
    }
    step
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_join_picks_and_other_and_wait_for_every_question() {
        let input = json!({"questions": [
            {"question": "Which?", "header": "Pick", "multiSelect": true, "options": [{"label": "A"}, {"label": "B"}]},
            {"question": "Why?", "header": "Reason", "options": [{"label": "Speed"}]}]});
        let p = Permission { request_id: "r".into(), tool: "AskUserQuestion".into(), description: String::new(), input, tool_use: String::new(), suggestions: Default::default() };
        let mut a = Asked { picks: vec![vec![0, 2], Vec::new()], other: vec!["C".into(), String::new()], ..Asked::default() };
        assert!(answers(&p, &a).is_none(), "the second question has no answer yet");
        a.picks[1] = vec![0];
        let sent = answers(&p, &a).unwrap();
        assert_eq!(sent["updatedInput"]["answers"], json!({"Which?": "A, C", "Why?": "Speed"}));
        assert_eq!(approve(&p, "acceptEdits")["updatedPermissions"][0]["mode"], "acceptEdits");
    }

    #[test]
    fn an_mcp_form_answers_with_typed_values_and_can_be_declined() {
        let request = json!({"type": "control_request", "request_id": "e1", "request": {"subtype": "elicitation", "mcp_server_name": "deploy", "message": "Where should this deploy?", "mode": "form",
            "requested_schema": {"type": "object", "required": ["environment", "replicas"], "properties": {
                "environment": {"type": "string", "title": "Environment", "enum": ["staging", "production"], "enumNames": ["Staging", "Production"]},
                "replicas": {"type": "integer", "title": "Replicas"},
                "notify": {"type": "boolean", "title": "Notify the team"},
                "note": {"type": "string"}}},
            "property_order": ["environment", "replicas", "notify", "note"]}});
        let events = crate::agents::parse::parse(&request, "a");
        let Some((_, crate::agents::AgentEvent::Permission(Some(p)))) = events.into_iter().next() else { panic!("an elicitation becomes a card") };
        assert!(is_card(&p) && p.request_id == "e1");
        assert_eq!(p.input["questions"][0]["question"], "Where should this deploy?\nEnvironment");
        assert_eq!(p.input["questions"][0]["options"][1], json!({"label": "production", "description": "Production"}));
        let mut a = Asked { picks: vec![vec![0], vec![0], vec![1], vec![0]], other: vec![String::new(), "two".into(), String::new(), String::new()], ..Asked::default() };
        assert_eq!(elicited(&p, &a), Err("Replicas needs a number".into()));
        a.other[1] = "2".into();
        assert_eq!(elicited(&p, &a), Ok(json!({"action": "accept", "content": {"environment": "staging", "replicas": 2, "notify": false}})), "the empty optional note is left out");
        a.picks[0].clear();
        assert_eq!(elicited(&p, &a), Err("Environment needs an answer".into()));

        let link = json!({"type": "control_request", "request_id": "e2", "request": {"subtype": "elicitation", "mcp_server_name": "deploy", "message": "Sign in to continue", "mode": "url", "url": "https://example.com/login"}});
        let Some((_, crate::agents::AgentEvent::Permission(Some(p)))) = crate::agents::parse::parse(&link, "a").into_iter().next() else { panic!() };
        assert_eq!(elicited(&p, &Asked { picks: vec![vec![0]], ..Asked::default() }), Ok(json!({"action": "accept"})));
        assert_eq!(elicited(&p, &Asked { picks: vec![vec![1]], ..Asked::default() }), Ok(declined()));
    }

    #[test]
    fn options_in_a_short_card_scroll_above_the_buttons() {
        let options: Vec<Value> = (0..6).map(|i| json!({"label": format!("Option {i}")})).collect();
        let input = json!({"questions": [{"question": "Which?", "header": "Pick", "options": options}]});
        let p = Permission { request_id: "r".into(), tool: "AskUserQuestion".into(), description: String::new(), input, tool_use: String::new(), suggestions: Default::default() };
        let (mut ui, mut a) = (Ui::new(), Asked::default());
        let field = ui.new_input();
        let area = Rect::new(20.0, 20.0, 300.0, 160.0);
        let frame = |ui: &mut Ui, a: &mut Asked, wheel: f32| {
            ui.input.cursor = Some(Vec2::new(100.0, 60.0));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            ui.input.scroll = wheel;
            card(&mut *ui, &p, a, area, field, false);
            let submit = ui.access.iter().find(|n| n.key == "question:submit").unwrap().rect.y;
            assert!(ui.access.iter().filter(|n| n.key.starts_with("option:")).all(|n| n.rect.y + n.rect.h <= submit), "no option row reaches the buttons");
            ui.access.iter().any(|n| n.key == "option:6")
        };
        assert!(!frame(&mut ui, &mut a, 0.0), "Other is below the fold at first");
        frame(&mut ui, &mut a, -20.0);
        let shown = (0..120).map(|_| frame(&mut ui, &mut a, 0.0)).last().unwrap();
        assert!(shown, "scrolling reaches the last row");
    }

    #[test]
    fn an_option_too_long_for_its_row_ends_in_dots_and_shows_in_full_on_hover() {
        let about = "a description far too long to fit in a narrow card ".repeat(4);
        let input = json!({"questions": [{"question": "Which?", "header": "Pick", "options": [{"label": "Long", "description": about}, {"label": "B"}]}]});
        let p = Permission { request_id: "r".into(), tool: "AskUserQuestion".into(), description: String::new(), input, tool_use: String::new(), suggestions: Default::default() };
        let mut ui = Ui::new();
        let field = ui.new_input();
        let area = Rect::new(20.0, 20.0, 300.0, 300.0);
        let over = |ui: &mut Ui, key: &str| {
            ui.input.cursor = ui.access.iter().find(|n| n.key == key).map(|n| Vec2::new(n.rect.x + 5.0, n.rect.y + 5.0));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            card(&mut *ui, &p, &mut Asked::default(), area, field, false);
            ui.hint.take().map(|h| h.1)
        };
        over(&mut ui, "");
        assert_eq!(over(&mut ui, "option:0"), Some(format!("Long: {about}")));
        assert_eq!(over(&mut ui, "option:1"), None, "a short option needs no tooltip");
    }
}
