use super::*;
use crate::ping;

pub(super) const HEADING: &str = "Other models and backup";
const WORDS: [&str; 2] = ["Keywords for models", "Start a message with @ and a keyword to ask that model in its own chat. Write them like g = gemini-4-hydrogen xhigh, o = opus. Names such as @opus always work"];
const AUTO: [&str; 2] = ["Second opinion after changes", "When a chat finishes a turn that changed files, another model reads the changes and says what it would question. Each one is a new chat and uses that model's limits"];
const MODEL: [&str; 2] = ["Second opinion model", "Which model gives it, like opus high or one of your keywords. Empty picks a model of another provider when there is one"];
const BACKUP: [&str; 2] = ["Settings backup", "One file with your settings, hotkeys, projects, workflow rules and NOVA.md, to restore here or on another PC. Logins, keys, environment variables and chats are left out"];
pub(super) const ROWS: [Row; 4] = [Row::Words, Row::Auto, Row::Model, Row::Backup];

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    Words,
    Auto,
    Model,
    Backup,
}

fn texts(row: Row) -> [&'static str; 2] {
    match row {
        Row::Words => WORDS,
        Row::Auto => AUTO,
        Row::Model => MODEL,
        Row::Backup => BACKUP,
    }
}

pub(super) fn words(row: Row) -> String {
    let more = match row {
        Row::Words => "ping mention ask several",
        Row::Auto | Row::Model => "review check",
        Row::Backup => "export import restore sync",
    };
    format!("{} {more}", texts(row).join("\t"))
}

impl Shell {
    fn extra_text(&mut self, row: Row) -> &mut String {
        if row == Row::Words { &mut self.config.ping_words } else { &mut self.config.second_model }
    }

    fn extra_wrong(&self, row: Row, text: &str) -> Option<String> {
        let choices = self.config.model_choices();
        match row {
            Row::Words => ping::wrong(text, &choices),
            _ if text.trim().is_empty() || ping::said(text, &self.config, &choices).is_some() => None,
            _ => Some(format!("No model in your list matches \"{}\"", text.trim())),
        }
    }

    pub(super) fn extra_row(&mut self, ui: &mut Ui, p: &mut Panel, row: Row, focused: bool, at: remote_rows::At) -> Option<Action> {
        let remote_rows::At { i, label, r, shown, view, picked, .. } = at;
        let (typing, [name, tip], small) = (p.typing == Some(i), texts(row), ui.px(12.0));
        if ui.hovered(shown) || typing {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let (right, node) = (label.x + label.w, ui.access.len());
        match row {
            Row::Auto => {
                let track = switch_track(ui, right, r);
                if track.within(&view) {
                    ui.switch(&format!("switch:{name}"), track, self.config.second_opinion, super::super::KEY);
                }
                row_name(ui, name, label, track.x, TEXT, view);
                ui.hint(shown, tip);
                ui.describe("second-opinion", Role::CheckBox, name, shown);
                ui.access[node].value = Some(if self.config.second_opinion { "on" } else { "off" }.into());
                if picked {
                    self.config.second_opinion ^= true;
                    self.config.save();
                }
            }
            Row::Backup => {
                let restore = word_chip(ui, "Restore…", right, r, view);
                let save = word_chip(ui, "Back up…", restore.x - ui.px(S8), r, view);
                row_name(ui, name, label, save.x, TEXT, view);
                let over = ui.hovered(restore.intersect(&view));
                ui.hint(shown, if over { "Pick a backup file. Nova keeps a copy of the settings you have now and uses the new ones after you open it again" } else { tip });
                ui.describe("settings-backup", Role::Button, "Back up settings", save.intersect(&view));
                ui.describe("settings-restore", Role::Button, "Restore settings", restore.intersect(&view));
                if picked {
                    return Some(if over { Action::Restore } else { Action::Backup });
                }
            }
            Row::Words | Row::Model => {
                let own = self.extra_text(row).clone();
                let shown_as = if !own.is_empty() { own.clone() } else if row == Row::Words { "None".into() } else { "Automatic".into() };
                let value = ui.fit(&shown_as, small, Font::Text, label.w * 0.5);
                let w = if typing { (label.w * 0.62).round() } else { ui.measure(&value, small, Font::Text) + ui.px(S16) };
                let key = Rect::new(right - w, r.y + ui.px(S4), w, r.h - ui.px(S8));
                row_name(ui, name, label, key.x, TEXT, view);
                ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
                if !typing {
                    ui.text_in(&value, Rect { x: key.x + ui.px(S8), ..key }, small, TEXT, Font::Text, Some(view));
                    ui.hint(shown, &if value == shown_as { tip.to_string() } else { format!("{own}\n{tip}") });
                    ui.describe(if row == Row::Words { "ping-words" } else { "second-model" }, Role::Button, format!("{name}, click to change"), shown);
                    ui.access[node].value = Some(shown_as);
                    if picked {
                        p.typing = Some(i);
                        ui.set_input(p.input, &own);
                    }
                    return None;
                }
                let (enter, escape) = (focused && ui.key(NamedKey::Enter), focused && ui.key(NamedKey::Escape));
                let h = (small * LINE).round();
                let field = Rect::new(key.x + ui.px(S8), key.y + ((key.h - h) * 0.5).round(), w - ui.px(S16), h);
                if focused {
                    ui.input_field(p.input, field, small);
                } else {
                    ui.input_text(p.input, field, small);
                }
                let typed = ui.inputs[p.input].text();
                if typed.is_empty() {
                    let ghost = if row == Row::Words { "g = gemini-4-hydrogen xhigh, o = opus" } else { "opus high" };
                    ui.text_in(ghost, Rect { x: field.x + ui.caret_room(), ..field }, small, DIM, Font::Text, Some(view));
                }
                ui.describe("number-field", Role::TextInput, format!("{name}, {tip}, Enter saves, Esc cancels"), shown);
                ui.access[node].value = Some(typed.clone());
                let away = ui.input.pressed && !ui.hovered(shown);
                if enter || away {
                    match self.extra_wrong(row, &typed) {
                        Some(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                        None => {
                            *self.extra_text(row) = typed.trim().to_string();
                            self.config.save();
                            p.stop_typing(ui);
                        }
                    }
                } else if escape {
                    p.stop_typing(ui);
                }
            }
        }
        None
    }
}
