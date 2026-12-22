use super::*;
use crate::ui::{ACTION_FILL, BUBBLE, KEY};

const LINES: usize = 8;

impl Shell {
    pub(super) fn cloud_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        let (size, small, pad, inset) = (ui.px(13.0), ui.px(12.0), ui.px(8.0), ui.px(10.0));
        ui.fill(area, ui.px(8.0), BUBBLE);
        let view = Rect::new(area.x + pad, area.y + pad, area.w - pad * 2.0, (area.h - pad * 2.0).max(0.0));
        let about = format!("Sends a prompt to a new session on claude.ai/code. It runs in Anthropic's cloud, also while Nova is closed; {} in its chat brings it here.", self.config.key("teleport"));
        let wide = (view.w - pad * 2.0).max(1.0);
        let about_h = ui.wrapped_height(&about, size, wide);
        ui.wrapped(&about, Vec2::new(view.x + pad, view.y + pad), size, DIM, Font::Text, wide, Some(view));
        ui.describe("cloud-about", Role::Label, about.clone(), Rect { h: about_h + pad * 2.0, ..view }.intersect(&view));
        let send = focused && !ui.input.mods.shift_key() && ui.key(NamedKey::Enter);
        let line = (size * LINE).round();
        let lines = ui.inputs[p.input].lines().clamp(4, LINES) as f32;
        let field = Rect::new(view.x, view.y + about_h + pad * 2.5, view.w, lines * line + inset * 2.0).intersect(&view);
        ui.fill(field, ui.px(7.0), KEY);
        let text = Rect::new(field.x + inset, field.y + inset, field.w - inset * 2.0, (field.h - inset * 2.0).max(0.0));
        if focused {
            ui.input_field(p.input, text, size);
        } else {
            ui.input_text(p.input, text);
        }
        let typed = ui.inputs[p.input].text();
        if typed.is_empty() {
            ui.text_in("What should the cloud session do?", Rect { x: text.x + ui.caret_room(), h: line, ..text }, size, DIM, Font::Text, Some(field));
        }
        let node = ui.access.len();
        ui.describe("cloud-prompt", Role::MultilineTextInput, "Prompt for the cloud session, Enter sends it", field);
        ui.access[node].value = Some(typed.clone());
        let row = Rect::new(view.x, field.y + field.h + pad, view.w, ui.px(32.0));
        let chip = word_chip(ui, "Send", row.x + row.w, row, view);
        ui.fill(chip, ui.px(6.0), ACTION_FILL);
        ui.hint(chip, "Starts the cloud session (Enter)");
        ui.describe("cloud-send", Role::Button, "Send", chip);
        let place = self.config.folder.as_deref().and_then(crate::config::folder_name).map_or("Starts in a scratch folder: pick a folder on the bar to change it".to_string(), |n| format!("Starts from {n}, the bar's folder"));
        let left = Rect { x: row.x + pad, w: (chip.x - row.x - pad * 2.0).max(0.0), ..row };
        let place = ui.fit(&place, small, Font::Text, left.w);
        ui.text_in(&place, left, small, DIM, Font::Text, Some(view));
        ui.describe("cloud-folder", Role::Label, place, left);
        if typed.trim().is_empty() || !(send || ui.clicked(chip)) {
            return None;
        }
        ui.set_input(p.input, "");
        self.prompts.push(format!("/cloud {}", typed.trim()));
        if !p.pinned {
            (p.closing, self.open) = (true, false);
        }
        Some(Action::Slash(None, "cloud".into(), typed.trim().into()))
    }
}
