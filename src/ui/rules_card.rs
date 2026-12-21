use super::*;
use crate::rules::{Rule, Verdict};
use crate::ui::BUBBLE;

const NEW: usize = usize::MAX;
const GROUPS: [&str; 3] = ["Deny", "Ask", "Allow"];
pub(super) const ADD: &str = "\u{E710}";
const ASK: &str = "\u{E897}";
const SAVE: &str = "\u{E74E}";
const DELETE: &str = "\u{E74D}";

#[derive(Clone)]
enum Do {
    New,
    Verdict,
    Scope,
    Save,
    Edit(usize),
    Delete(usize),
}

struct Row {
    key: String,
    text: String,
    side: String,
    tone: [u8; 4],
    tip: String,
    chips: Vec<(String, Do, &'static str)>,
    field: bool,
}

fn line(key: impl Into<String>, text: impl Into<String>, tone: [u8; 4]) -> Row {
    Row { key: key.into(), text: text.into(), side: String::new(), tone, tip: String::new(), chips: Vec::new(), field: false }
}

fn scope(folder: Option<&Path>) -> String {
    folder.map_or("Everywhere".into(), |f| format!("In {}", crate::config::folder_name(f).unwrap_or_else(|| f.display().to_string())))
}

impl Shell {
    pub fn toggle_rules(&mut self, ui: &mut Ui, folder: Option<PathBuf>) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.rules && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { rules: true, ..Panel::default() });
        if let Some(p) = self.panels.last_mut().filter(|p| p.adding.is_none()) {
            p.folder = folder;
        }
    }

    pub(super) fn rules_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(32.0));
        let mut rows = vec![line("rules-note", "These rules apply to every provider and are checked before a request reaches you", DIM)];
        let draft_scope = (p.section == 1).then_some(p.folder.as_deref()).flatten();
        rows.push(match p.adding {
            Some(_) => {
                let verdict = GROUPS[p.tab.min(2)].to_string();
                let chips = vec![
                    (verdict, Do::Verdict, "Deny, ask or allow: click to change"),
                    (scope(draft_scope), Do::Scope, "Everywhere, or only in this folder: click to change"),
                    ("Save".into(), Do::Save, "Saves the rule (Enter); Esc cancels"),
                ];
                Row { chips, field: true, ..line("rules-new", "Rule", TEXT) }
            }
            None => Row { chips: vec![("Add".into(), Do::New, "Type a pattern like Bash(cargo test:*), Edit(src/**) or WebFetch(domain:example.com)")], ..line("rules-add", "Add a rule", TEXT) },
        });
        for (g, verdict) in Verdict::ALL.into_iter().enumerate() {
            let mine: Vec<(usize, &Rule)> = self.rules.iter().enumerate().filter(|(_, r)| r.verdict == verdict).collect();
            let head = ["Checked first: a match answers no", "A match always shows you the card", "A match answers yes when every part of the request is allowed"][g];
            rows.push(Row { side: if mine.is_empty() { "None yet".into() } else { String::new() }, tip: head.into(), ..line(format!("rules-group:{}", verdict.word()), GROUPS[g], DIM) });
            for (i, r) in mine {
                let used = crate::rules::check(&r.pattern, r.verdict);
                let side = match &used {
                    Ok(()) => scope(r.folder.as_deref()),
                    Err(_) => "Not used".into(),
                };
                let tip = used.err().unwrap_or_else(|| format!("{} {}", GROUPS[g], r.folder.as_ref().map_or("in every folder".into(), |f| format!("in {}", f.display()))));
                let chips = vec![("Edit".into(), Do::Edit(i), "Change the pattern, the verdict or where it applies"), ("Delete".into(), Do::Delete(i), "Deletes the rule; Undo puts it back")];
                rows.push(Row { side, tip, chips, ..line(format!("rule:{i}"), format!("    {}", r.pattern), TEXT) });
            }
        }
        let mut did = None;
        ui.fill(area, ui.px(8.0), BUBBLE);
        let pad = ui.px(8.0);
        let list = Rect::new(area.x + pad, area.y + pad, area.w - pad * 2.0, (area.h - pad * 2.0).max(0.0));
        let keyed = focused && p.adding.is_none();
        let usable: Vec<usize> = (0..rows.len()).filter(|&i| !rows[i].chips.is_empty()).collect();
        let step_by = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step_by != 0 && !usable.is_empty() {
            let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
            let next = at.map_or(if step_by > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step_by).clamp(0, usable.len() as i32 - 1) as usize);
            p.row = Some(usable[next]);
        }
        let activate = keyed && ui.key(NamedKey::Enter);
        if p.adding.is_some() && focused {
            if ui.key(NamedKey::Escape) {
                (p.adding, p.row) = (None, None);
            } else if ui.key(NamedKey::Enter) {
                did = Some(Do::Save);
            }
        }
        let mut y = ui.scroll_top(&mut p.scroll, list, row * rows.len() as f32);
        for (i, r) in rows.iter().enumerate() {
            let at = Rect::new(list.x, y, list.w, row);
            y += row;
            let shown = at.intersect(&list);
            if shown.h < 1.0 {
                continue;
            }
            let lit = focused && p.row == Some(i);
            if !r.chips.is_empty() && (ui.hovered(shown) || lit) && !r.field {
                ui.fill(shown, ui.px(7.0), HOVER);
            }
            let inset = ui.px(8.0);
            let label = Rect { x: at.x + inset, w: at.w - inset * 2.0, ..at };
            let mut right = label.x + label.w;
            for (k, (word, act, tip)) in r.chips.iter().enumerate().rev() {
                let name = if r.field { ["verdict", "scope", "save"][k.min(2)].to_string() } else { word.to_lowercase() };
                let key = format!("{}-{name}", r.key);
                let icon = match act {
                    Do::New => Some(ADD),
                    Do::Verdict => Some([CROSS, ASK, CHECK][p.tab.min(2)]),
                    Do::Save => Some(SAVE),
                    Do::Edit(_) => Some(inspect::EDIT),
                    Do::Delete(_) => Some(DELETE),
                    Do::Scope => None,
                };
                let c = match icon {
                    Some(icon) => icon_chip(ui, &key, icon, right, at, list),
                    None => word_chip(ui, word, right, at, list),
                };
                right = c.x - ui.px(6.0);
                match icon {
                    Some(_) => ui.hint(c.intersect(&list), &format!("{word}\n{tip}")),
                    None => ui.hint_row(c, shown, tip),
                }
                ui.describe(key, Role::Button, format!("{word}: {}", r.text.trim()), c);
                if ui.clicked(c) || (activate && lit && k == 0) {
                    did = Some(act.clone());
                }
            }
            if r.field {
                connector_field(ui, p.input, (Rect { w: (right - label.x).max(0.0), ..label }, at, list), focused, "Bash(cargo test:*), Edit(src/**), Read(~/.ssh/**)", ("rules-pattern", "Rule pattern, Enter saves, Esc cancels"));
                continue;
            }
            if !r.side.is_empty() {
                let side = ui.fit(&r.side, small, Font::Text, (right - label.x) * 0.45);
                let sw = ui.measure(&side, small, Font::Text);
                ui.text_in(&side, Rect { x: right - sw, w: sw, ..label }, small, DIM, Font::Text, Some(list));
                right -= sw + ui.px(10.0);
            }
            let text = Rect { w: (right - label.x).max(0.0), ..label };
            let fitted = ui.fit(&r.text, size, Font::Text, text.w);
            ui.text_in(&fitted, text, size, r.tone, Font::Text, Some(list));
            let tip = if r.tip.is_empty() && fitted != r.text { r.text.trim() } else { &r.tip };
            if !tip.is_empty() {
                ui.hint_row(Rect { w: (right - shown.x).max(0.0), ..shown }, shown, tip);
            }
            let spoken = [r.text.trim(), r.side.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            ui.describe(r.key.clone(), Role::Label, spoken, Rect { w: (right - shown.x).max(0.0), ..shown });
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
        let say = |s: &mut Shell, ok: bool, said: String| (s.notice_ok, s.notice) = (ok, Some(said));
        match did {
            Some(Do::New) => {
                (p.adding, p.tab, p.section, p.row) = (Some(NEW), 0, p.folder.is_some() as usize, Some(1));
                ui.set_input(p.input, "");
            }
            Some(Do::Verdict) => p.tab = (p.tab.min(2) + 1) % 3,
            Some(Do::Scope) if p.folder.is_some() => p.section = 1 - p.section.min(1),
            Some(Do::Scope) => say(self, false, "Open this from a chat, or pick a folder on the bar, to make a rule for one folder".into()),
            Some(Do::Edit(i)) => {
                let r = self.rules[i].clone();
                if r.folder.is_some() {
                    p.folder = r.folder.clone();
                }
                (p.adding, p.tab, p.section, p.row) = (Some(i), Verdict::ALL.iter().position(|v| *v == r.verdict).unwrap_or(0), r.folder.is_some() as usize, Some(1));
                ui.set_input(p.input, &r.pattern);
            }
            Some(Do::Delete(i)) => {
                let gone = self.rules.remove(i);
                crate::rules::save(&self.rules);
                self.removed(format!("Deleted the rule {}", gone.pattern), Undo::Rule(i, gone));
            }
            Some(Do::Save) => {
                let (pattern, verdict) = (ui.inputs[p.input].text().trim().to_string(), Verdict::ALL[p.tab.min(2)]);
                match crate::rules::check(&pattern, verdict) {
                    Err(why) => say(self, false, why),
                    Ok(()) => {
                        let rule = Rule { verdict, pattern, folder: (p.section == 1).then(|| p.folder.clone()).flatten() };
                        let place = rule.folder.as_deref().map_or("everywhere".into(), |f| scope(Some(f)).replacen("In ", "in ", 1));
                        let said = format!("Saved the rule: {} {}, {place}", verdict.word(), rule.pattern);
                        match p.adding {
                            Some(i) if i < self.rules.len() => self.rules[i] = rule,
                            _ => self.rules.push(rule),
                        }
                        crate::rules::save(&self.rules);
                        (p.adding, p.row) = (None, None);
                        ui.set_input(p.input, "");
                        say(self, true, said);
                    }
                }
            }
            None => {}
        }
    }
}
