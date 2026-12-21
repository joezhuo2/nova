use super::*;
use crate::config::{NO_MODE, WORK_MODES};
use crate::ui::BUBBLE;
use crate::workflows::{self as wf, Act, Rule, Trigger};

const EXAMPLES: [(&str, &str); 4] = [
    ("Coding", "New chats that no other rule picks"),
    ("Review", "Review (/review) from a chat's ⋯ menu or its hotkey"),
    ("Design", "Prompts that mention design, UI, CSS or layout"),
    ("Security", "Security review (/security-review)"),
];
const CHAT_EFFORT: &str = "Chat's choice";
const BAR_MODE: &str = "Bar's choice";
const MODE_IDS: [&str; 7] = ["", NO_MODE, WORK_MODES[0].1, WORK_MODES[1].1, WORK_MODES[2].1, WORK_MODES[3].1, WORK_MODES[4].1];

#[derive(Clone)]
enum Do {
    Edit(usize),
    Up(usize),
    Down(usize),
    Remove(usize),
    Add,
    Example(usize),
    Back,
    Type(usize),
    Pick(usize),
}

#[derive(Default)]
struct Row {
    key: String,
    text: String,
    side: String,
    tone: [u8; 4],
    warn: bool,
    click: Option<Do>,
    chips: Vec<(&'static str, Do, String)>,
    choice: Option<String>,
    field: Option<usize>,
}

fn line(key: impl Into<String>, text: impl Into<String>, tone: [u8; 4]) -> Row {
    Row { key: key.into(), text: text.into(), tone, ..Row::default() }
}

pub(super) fn count(c: &Config) -> String {
    match c.workflows.len() {
        0 => "No rules yet".into(),
        n => inspect::plural(n, "rule"),
    }
}

fn target(r: &Rule) -> String {
    if r.model.is_empty() { "No model yet".into() } else { wf::target(r) }
}

fn text_of(t: &Trigger) -> String {
    match t {
        Trigger::Prefix(x) | Trigger::Keywords(x) => x.clone(),
        Trigger::Action(_) => String::new(),
    }
}

impl Shell {
    pub fn toggle_workflows(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.workflows && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { workflows: true, ..Panel::default() });
    }

    pub(super) fn rule_chip(&mut self, ui: &mut Ui, p: &Panel, row: Rect, focused: bool, settings: &mut String) -> f32 {
        let typed = ui.inputs[p.input].text();
        if typed.trim().is_empty() {
            self.skip_rule = None;
        }
        let Some(r) = wf::routed(&self.config, Act::NewChat, &typed).cloned() else { return 0.0 };
        let key = self.config.key("workflow").to_string();
        let pressed = focused && shortcut(ui, &key);
        if self.skip_rule.as_ref() == Some(&r.name) {
            if pressed {
                self.skip_rule = None;
            }
            return 0.0;
        }
        *settings = new_agent(&wf::apply(self.config.clone(), Some(&r))).1.split_once(" · ").map_or(String::new(), |s| s.1.to_string());
        let gap = ui.px(8.0);
        let sw = ui.measure(settings, ui.px(12.0), Font::Text);
        let label = wf::chip(&r);
        let chip = word_chip(ui, &label, row.x + row.w - sw - gap, row, row);
        let why = format!("The {} workflow rule runs this prompt on {}. Click or press {key} to use the bar's model", r.name, model_label(&r.model));
        ui.hint(chip, &why);
        ui.describe("workflow-chip", Role::Button, format!("{label}. {why}"), chip);
        if ui.clicked(chip) || pressed {
            self.skip_rule = Some(r.name);
        }
        chip.w + gap
    }

    pub(super) fn workflows_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(32.0));
        self.refresh_providers(ui);
        if p.rule.is_some_and(|i| i >= self.config.workflows.len()) {
            (p.rule, p.adding, p.menu) = (None, None, None);
        }
        let mut rows = Vec::new();
        let mut did = None;
        match p.rule {
            Some(i) => {
                let r = self.config.workflows[i].clone();
                rows.push(Row { chips: vec![("All rules", Do::Back, "Back to the list (Esc)".into())], ..line("workflow-at", format!("Rule {} of {}", i + 1, self.config.workflows.len()), DIM) });
                rows.push(Row { side: r.name.clone(), click: Some(Do::Type(0)), field: Some(0), ..line("workflow-name", "Name", TEXT) });
                rows.push(Row { choice: Some(wf::KINDS[wf::kind(&r.trigger)].into()), click: Some(Do::Pick(0)), ..line("workflow-kind", "Trigger", TEXT) });
                match &r.trigger {
                    Trigger::Action(a) => rows.push(Row { choice: Some(wf::act_name(*a).into()), click: Some(Do::Pick(1)), ..line("workflow-action", "Nova action", TEXT) }),
                    t => {
                        let (name, none) = if wf::kind(t) == 1 { ("Starts with", "Type a slash command or a prefix") } else { ("Words", "Type a few words") };
                        let side = Some(text_of(t)).filter(|x| !x.trim().is_empty()).unwrap_or(none.into());
                        rows.push(Row { side, click: Some(Do::Type(1)), field: Some(1), ..line("workflow-text", name, TEXT) });
                    }
                }
                rows.push(Row { choice: Some(if r.model.is_empty() { target(&r) } else { model_label(&r.model) }), click: Some(Do::Pick(2)), ..line("workflow-model", "Provider and model", TEXT) });
                let effort = if r.effort.is_empty() { CHAT_EFFORT.into() } else { label(EFFORTS, &r.effort) };
                rows.push(Row { choice: Some(effort), click: Some(Do::Pick(3)), ..line("workflow-effort", "Effort", TEXT) });
                let mode = if r.mode == NO_MODE { "None" } else { wf::mode_name(&r.mode).unwrap_or(BAR_MODE) };
                rows.push(Row { choice: Some(mode.into()), click: Some(Do::Pick(4)), ..line("workflow-mode", "Mode", TEXT) });
                let said = match (wf::skipped(&self.config, &r), &r.trigger) {
                    (Some(why), _) => format!("Skipped until fixed: {why}"),
                    (None, Trigger::Action(Act::NewChat)) => "New chats that no other rule picks start on this model".into(),
                    (None, Trigger::Action(a)) => format!("{} runs on this model, in a new chat when the chat uses another", wf::act_name(*a)),
                    (None, Trigger::Prefix(x)) => format!("Prompts that start with {} start on this model", x.trim()),
                    (None, Trigger::Keywords(_)) => "Prompts with any of these words start on this model".into(),
                };
                let warn = said.starts_with("Skipped");
                rows.push(Row { warn, ..line("workflow-said", said, if warn { crate::ui::AMBER } else { DIM }) });
            }
            None => {
                let n = self.config.workflows.len();
                for (i, r) in self.config.workflows.iter().enumerate() {
                    let skipped = wf::skipped(&self.config, r);
                    let side = match &skipped {
                        Some(why) => format!("Skipped: {why}"),
                        None => format!("{} → {}", wf::describe(&r.trigger), target(r)),
                    };
                    let mut chips = Vec::new();
                    if i > 0 {
                        chips.push(("Up", Do::Up(i), "Move it up: the first rule that matches wins".into()));
                    }
                    if i + 1 < n {
                        chips.push(("Down", Do::Down(i), "Move it down".into()));
                    }
                    chips.push(("Remove", Do::Remove(i), "Removes the rule; Undo puts it back".into()));
                    let name = if r.name.trim().is_empty() { "Untitled rule".to_string() } else { r.name.clone() };
                    rows.push(Row { side, warn: skipped.is_some(), click: Some(Do::Edit(i)), chips, ..line(format!("workflow:{i}"), name, TEXT) });
                }
                if n == 0 {
                    rows.push(line("workflows-none", "No rules yet: every chat starts on the bar's model", DIM));
                }
                rows.push(Row { chips: vec![("Add", Do::Add, "A rule you name and fill in".into())], ..line("workflow-add", "New rule", TEXT) });
                let free: Vec<usize> = (0..EXAMPLES.len()).filter(|&k| !self.config.workflows.iter().any(|r| r.name == EXAMPLES[k].0)).collect();
                if !free.is_empty() {
                    let chips = free.iter().map(|&k| (EXAMPLES[k].0, Do::Example(k), format!("Adds a {} rule for {}; you pick its model", EXAMPLES[k].0, EXAMPLES[k].1.to_lowercase()))).collect();
                    rows.push(Row { chips, ..line("workflow-examples", "Start from", TEXT) });
                }
                rows.push(line("workflows-note", "First match wins: a Nova action's rule, then prefixes, then keywords", DIM));
            }
        }
        ui.fill(area, ui.px(8.0), BUBBLE);
        let pad = ui.px(8.0);
        let list = Rect::new(area.x + pad, area.y + pad, area.w - pad * 2.0, (area.h - pad * 2.0).max(0.0));
        let keyed = focused && p.adding.is_none() && p.menu.is_none();
        let usable: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].click.is_some() || !rows[i].chips.is_empty()).collect();
        let step_by = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step_by != 0 && !usable.is_empty() {
            let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
            let next = at.map_or(if step_by > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step_by).clamp(0, usable.len() as i32 - 1) as usize);
            p.row = Some(usable[next]);
        }
        let activate = keyed && ui.key(NamedKey::Enter);
        let mut typed = None;
        if p.adding.is_some() && focused {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                typed = p.adding.take();
            }
        }
        let mut anchor_of = None;
        let under = p.menu.as_ref().is_some_and(|m| ui.input.cursor.is_some_and(|c| m.2.rect.contains(c)));
        let mut y = ui.scroll_top(&mut p.scroll, list, row * rows.len() as f32);
        for (i, r) in rows.iter().enumerate() {
            let at = Rect::new(list.x, y, list.w, row);
            y += row;
            let shown = at.intersect(&list);
            if shown.h < 1.0 {
                continue;
            }
            let (live, lit) = (r.click.is_some() || !r.chips.is_empty(), focused && p.row == Some(i));
            if live && (ui.hovered(shown) || lit) {
                ui.fill(shown, ui.px(7.0), HOVER);
            }
            let inset = ui.px(8.0);
            let label = Rect { x: at.x + inset, w: at.w - inset * 2.0, ..at };
            let mut right = label.x + label.w;
            for (k, (word, act, tip)) in r.chips.iter().enumerate().rev() {
                let c = word_chip(ui, word, right, at, list);
                right = c.x - ui.px(6.0);
                ui.hint_row(c, shown, tip);
                ui.describe(format!("{}-{}", r.key, word.to_lowercase().replace(' ', "-")), Role::Button, format!("{word}: {}", r.text), c);
                if (ui.clicked(c) && !under) || (activate && lit && k == 0 && r.click.is_none()) {
                    did = Some(act.clone());
                }
            }
            let anchor = r.choice.as_ref().map(|value| choice_chip(ui, value, Rect { w: right - label.x, ..label }, at, list));
            if let Some(a) = anchor {
                right = a.x - ui.px(8.0);
                if let (Some(m), Some(Do::Pick(c))) = (p.menu.as_mut(), &r.click) {
                    m.1 = if m.0 == *c { a } else { m.1 };
                }
            }
            let name_w = ui.measure(&r.text, size, Font::Text).min((right - label.x) * 0.4);
            if r.field.is_some() && r.field == p.adding {
                let ghost = if r.field == Some(0) { "A name, like Design" } else if r.key == "workflow-text" && r.text == "Words" { "design, ui, css" } else { "/design or design:" };
                let fx = label.x + name_w + ui.px(16.0);
                ui.text_in(&r.text, Rect { w: name_w, ..label }, size, r.tone, Font::Text, Some(list));
                connector_field(ui, p.input, (Rect { x: fx, w: (right - fx).max(0.0), ..label }, at, list), focused, ghost, (&format!("{}-field", r.key), "Type, then Enter saves and Esc cancels"));
                continue;
            }
            let hit = Rect { w: (right - shown.x).max(0.0), ..shown };
            if !r.side.is_empty() {
                let side = ui.fit(&r.side, small, Font::Text, (right - label.x) * 0.62);
                let sw = ui.measure(&side, small, Font::Text);
                ui.text_in(&side, Rect { x: right - sw, w: sw, ..label }, small, if r.warn { crate::ui::AMBER } else { DIM }, Font::Text, Some(list));
                if side != r.side {
                    ui.hint_row(Rect { x: right - sw, w: sw, ..shown }, shown, &r.side);
                }
                right -= sw + ui.px(10.0);
            }
            let text = Rect { w: (right - label.x).max(0.0), ..label };
            let fitted = ui.fit(&r.text, size, Font::Text, text.w);
            ui.text_in(&fitted, text, size, r.tone, Font::Text, Some(list));
            let spoken = [r.text.as_str(), r.side.as_str(), r.choice.as_deref().unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            let hit = if anchor.is_some() { shown } else { hit };
            ui.describe(r.key.clone(), if r.choice.is_some() { Role::ComboBox } else if r.click.is_some() { Role::Button } else { Role::Label }, spoken, hit);
            if r.click.is_some() && ((ui.clicked(hit) && !under) || (activate && lit)) {
                (did, anchor_of) = (r.click.clone(), anchor);
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
        if p.rule.is_some() && focused && p.adding.is_none() && p.menu.as_ref().is_none_or(|m| m.2.closing) && ui.key(NamedKey::Escape) {
            did = Some(Do::Back);
        }
        if let (Some(f), Some(i)) = (typed, p.rule) {
            let text = ui.inputs[p.input].text().trim().to_string();
            let r = &mut self.config.workflows[i];
            match (f, &mut r.trigger) {
                (0, _) if text.is_empty() => (self.notice_ok, self.notice) = (false, Some("Give the rule a name".into())),
                (0, _) => r.name = text,
                (_, Trigger::Prefix(x) | Trigger::Keywords(x)) => *x = text,
                _ => {}
            }
            self.config.save();
        }
        let n = self.config.workflows.len();
        match did {
            Some(Do::Edit(i)) => (p.rule, p.row, p.scroll) = (Some(i), None, Scroll::default()),
            Some(Do::Up(i)) if i > 0 => {
                self.config.workflows.swap(i, i - 1);
                self.config.save();
            }
            Some(Do::Down(i)) if i + 1 < n => {
                self.config.workflows.swap(i, i + 1);
                self.config.save();
            }
            Some(Do::Remove(i)) if i < n => {
                let gone = self.config.workflows.remove(i);
                self.config.save();
                self.removed(format!("Removed the rule {}", gone.name), Undo::Workflow(i, gone));
            }
            Some(Do::Add) => {
                self.config.workflows.push(Rule { name: "New rule".into(), trigger: Trigger::Prefix(String::new()), model: String::new(), effort: String::new(), mode: String::new() });
                self.config.save();
                (p.rule, p.row, p.scroll, p.adding) = (Some(n), None, Scroll::default(), Some(0));
                ui.set_input(p.input, "");
            }
            Some(Do::Example(k)) => {
                self.config.workflows.push(wf::examples()[k].clone());
                self.config.save();
                (p.rule, p.row, p.scroll) = (Some(n), None, Scroll::default());
            }
            Some(Do::Back) => (p.rule, p.row, p.scroll, p.menu, p.adding) = (None, None, Scroll::default(), None, None),
            Some(Do::Type(f)) => {
                let now = p.rule.and_then(|i| self.config.workflows.get(i)).map(|r| if f == 0 { r.name.clone() } else { text_of(&r.trigger) }).unwrap_or_default();
                (p.adding, p.menu) = (Some(f), None);
                ui.set_input(p.input, &now);
            }
            Some(Do::Pick(c)) => match (&mut p.menu, anchor_of) {
                (Some(m), _) if m.0 == c => m.2.closing = !m.2.closing,
                (_, Some(a)) => p.menu = Some((c, a, Menu { right: true, ..Menu::default() })),
                _ => {}
            },
            _ => {}
        }
        let Some(i) = p.rule else { return };
        let Some((c, anchor, mut menu)) = p.menu.take() else { return };
        let r = self.config.workflows[i].clone();
        let models = models();
        let items: Vec<String> = match c {
            0 => wf::KINDS.map(String::from).to_vec(),
            1 => wf::ACTS.iter().map(|a| a.2.to_string()).collect(),
            2 => {
                menu.locked = models.iter().enumerate().filter(|m| locked(m.1.1).is_some()).map(|m| m.0).collect();
                models.iter().map(|m| format!("{}{}", m.0, locked(m.1).map_or(String::new(), |why| format!("\t{why}")))).collect()
            }
            4 => [BAR_MODE, "None"].into_iter().chain(WORK_MODES.iter().map(|m| m.0)).map(String::from).collect(),
            _ => std::iter::once(CHAT_EFFORT.to_string()).chain(EFFORTS.iter().map(|e| e.0.to_string())).collect(),
        };
        if !menu.closing && menu.sel == 0 {
            menu.sel = match c {
                0 => wf::kind(&r.trigger),
                1 => wf::ACTS.iter().position(|a| Trigger::Action(a.0) == r.trigger).unwrap_or(0),
                2 => models.iter().position(|m| m.1 == r.model).unwrap_or(0),
                4 => MODE_IDS.iter().position(|m| *m == r.mode).unwrap_or(0),
                _ => EFFORTS.iter().position(|e| e.1 == r.effort).map_or(0, |k| k + 1),
            };
        }
        let widest = items.iter().map(|t| ui.measure(t.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
        match ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(34.0), &items) {
            Some(k) => {
                menu.closing = true;
                let r = &mut self.config.workflows[i];
                match c {
                    0 => {
                        let text = text_of(&r.trigger);
                        r.trigger = match k {
                            0 => Trigger::Action(if let Trigger::Action(a) = r.trigger { a } else { Act::NewChat }),
                            1 => Trigger::Prefix(text),
                            _ => Trigger::Keywords(text),
                        };
                    }
                    1 => r.trigger = Trigger::Action(wf::ACTS[k].0),
                    2 => r.model = models[k].1.to_string(),
                    4 => r.mode = MODE_IDS[k].into(),
                    _ => r.effort = k.checked_sub(1).map_or(String::new(), |e| EFFORTS[e].1.to_string()),
                }
                self.config.save();
            }
            None if !menu.closing && (!focused || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(area.x, anchor.y - ui.px(5.0), area.w, row))) => menu.closing = true,
            None => {}
        }
        if !menu.done() {
            p.menu = Some((c, anchor, menu));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>) -> Option<Action> {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        ui.input.keys = keys;
        let store = Store::default();
        let view = View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
        let action = shell.build(ui, view);
        ui.end();
        action
    }

    fn settle(ui: &mut Ui, shell: &mut Shell) {
        (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    }

    fn click(ui: &mut Ui, shell: &mut Shell, key: &str) -> Option<Action> {
        let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame(ui, shell, Vec::new());
        ui.input.pressed = false;
        action
    }

    fn on(ui: &Ui, key: &str) -> bool {
        ui.access.iter().any(|a| a.key == key)
    }

    #[test]
    fn the_card_adds_edits_reorders_and_removes_rules() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_workflows(&mut ui);
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "workflows-none") && on(&ui, "workflow-examples-design"), "an empty card offers the starting points");
        assert!(shell.config.workflows.is_empty(), "nothing is made until a starting point is picked");
        click(&mut ui, &mut shell, "workflow-examples-design");
        settle(&mut ui, &mut shell);
        assert_eq!(shell.config.workflows[0].name, "Design");
        assert!(ui.access.iter().any(|a| a.key == "workflow-said" && a.label.contains("Pick a model")), "an example waits for its model and says so");
        click(&mut ui, &mut shell, "workflow-model");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:1:Opus 5.5");
        assert_eq!(shell.config.workflows[0].model, "claude-opus-5-5");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "workflow-mode");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:5:Feather");
        assert_eq!(shell.config.workflows[0].mode, "feather");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "workflow-text");
        let input = shell.top().input;
        ui.set_input(input, "figma, css");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.workflows[0].trigger, Trigger::Keywords("figma, css".into()));
        click(&mut ui, &mut shell, "workflow-name");
        ui.set_input(input, "Looks");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.workflows[0].name, "Looks");
        click(&mut ui, &mut shell, "workflow-kind");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:0:Nova action");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "workflow-action");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:3:Fix CI");
        assert_eq!(shell.config.workflows[0].trigger, Trigger::Action(Act::FixCi));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        assert!(shell.top().workflows && on(&ui, "workflow:0"), "Esc goes back to the list and keeps the card open");
        click(&mut ui, &mut shell, "workflow-examples-security");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "workflow:1" && a.label.contains("Skipped: Pick a model")), "the list shows a rule that cannot run as skipped");
        click(&mut ui, &mut shell, "workflow:1-up");
        assert_eq!(shell.config.workflows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Security", "Looks"]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "workflow:0-down");
        assert_eq!(shell.config.workflows[1].name, "Security");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "workflow:0-remove");
        assert!(shell.config.workflows.len() == 1 && shell.notice.as_deref() == Some("Removed the rule Looks"));
        shell.take_back(&mut ui);
        assert_eq!(shell.config.workflows[0].name, "Looks", "Undo puts it back in its place");
    }

    #[test]
    fn the_prompt_shows_the_rule_it_would_use_and_a_click_or_key_turns_it_off() {
        let mut ui = Ui::new();
        let rule = Rule { name: "Design".into(), trigger: Trigger::Prefix("/design".into()), model: "claude-opus-5-5".into(), effort: String::new(), mode: String::new() };
        let mut shell = Shell::new(&mut ui, Config { workflows: vec![rule], ..Config::default() });
        shell.open_prompt(&mut ui, "/design a logo");
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "workflow-chip" && a.label.starts_with("Design: Opus 5.5")), "the matched rule shows on the prompt");
        click(&mut ui, &mut shell, "workflow-chip");
        settle(&mut ui, &mut shell);
        assert!(!on(&ui, "workflow-chip"), "a click turns it off for this prompt");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(shell.unrouted, "the launch uses the bar's model");
        shell.unrouted = false;
        shell.open_prompt(&mut ui, "/design a logo");
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "workflow-chip"), "a new prompt shows the rule again");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+W".into())]);
        settle(&mut ui, &mut shell);
        assert!(!on(&ui, "workflow-chip"), "the hotkey turns it off");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+W".into())]);
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "workflow-chip"), "and on again");
        assert!(matches!(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]), Some(Action::Launch(p)) if p == "/design a logo") && !shell.unrouted, "a launch with the rule on is routed");
    }
}
