use super::*;
use crate::ui::{ACTION_FILL, KEY};

const LINES: usize = 8;

impl Shell {
    pub(super) fn cloud_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        let (size, small, pad, inset) = (ui.px(13.0), ui.px(12.0), ui.px(S8), ui.px(S8));
        let view = ui.well(area);
        let hosts: Vec<_> = crate::agents::cloud::HOSTS.iter().filter(|h| h.0 == "claude" || self.config.providers.iter().any(|p| p == h.0)).collect();
        let host = hosts.get(p.picked_cloud).copied().unwrap_or(hosts[0]);
        let about = match host.0 {
            "claude" => format!("Sends a prompt to a new session on claude.ai/code. It runs in Anthropic's cloud, also while Nova is closed; {} in its chat brings it here.", self.config.key("teleport")),
            "copilot" => "Gives the task to Copilot on GitHub. It works on the folder's repository and opens a pull request.".into(),
            "kiro" => "Sends a prompt to a new session in Kiro's cloud, on the folder's GitHub repository. It starts from what is pushed, and its tools run without asking.".into(),
            _ => "Sends a prompt to a new session on Codex Cloud. Its answer appears in its chat.".into(),
        };
        let wide = (view.w - pad * 2.0).max(1.0);
        let about_h = ui.wrapped_height(&about, size, wide);
        ui.wrapped(&about, Vec2::new(view.x + pad, view.y + pad), size, DIM, Font::Text, wide, Some(view));
        ui.describe("cloud-about", Role::Label, about.clone(), Rect { h: about_h + pad * 2.0, ..view }.intersect(&view));
        let send = focused && !ui.input.mods.shift_key() && ui.key(NamedKey::Enter);
        let line = (size * LINE).round();
        let lines = ui.inputs[p.input].lines().clamp(4, LINES) as f32;
        let field = Rect::new(view.x, view.y + about_h + pad * 2.0, view.w, lines * line + inset * 2.0).intersect(&view);
        ui.fill(field, ui.px(ROUND), KEY);
        let text = Rect::new(field.x + inset, field.y + inset, field.w - inset * 2.0, (field.h - inset * 2.0).max(0.0));
        if focused {
            ui.input_field(p.input, text, size);
        } else {
            ui.input_text(p.input, text, size);
        }
        let typed = ui.inputs[p.input].text();
        if typed.is_empty() {
            ui.text_in("What should the cloud session do?", Rect { x: text.x + ui.caret_room(), h: line, ..text }, size, DIM, Font::Text, Some(field));
        }
        let node = ui.access.len();
        ui.describe("cloud-prompt", Role::MultilineTextInput, "Prompt for the cloud session, Enter sends it", field);
        ui.access[node].value = Some(ui.spoken(p.input));
        let row = Rect::new(view.x, field.y + field.h + pad, view.w, ui.px(ROW));
        let chip = word_chip(ui, "Send", row.x + row.w, row, view);
        ui.fill(chip, ui.px(ROUND), ACTION_FILL);
        ui.hint(chip, "Starts the cloud session (Enter)");
        ui.describe("cloud-send", Role::Button, "Send", chip);
        let mut end = chip.x - pad;
        if hosts.len() > 1 {
            let pick = choice_chip(ui, host.1, Rect { w: end - row.x, ..row }, row, view);
            let press = ui.reach(pick).intersect(&view);
            let under = p.menu.as_ref().is_some_and(|m| ui.input.cursor.is_some_and(|c| m.2.rect.contains(c)));
            if ui.hovered(press) && !under {
                ui.fill(pick, ui.px(ROUND), HOVER);
                ui.hint(press, "Whose cloud runs it");
            }
            let node = ui.access.len();
            ui.describe("cloud-host", Role::ComboBox, "Whose cloud runs it", press);
            ui.access[node].value = Some(host.1.into());
            if ui.clicked(press) && !under {
                match &mut p.menu {
                    Some(m) if !m.2.closing => m.2.closing = true,
                    _ => p.menu = Some((0, pick, Menu { sel: p.picked_cloud, ..Menu::default() })),
                }
            }
            if let Some(m) = &mut p.menu {
                m.1 = pick;
            }
            end = pick.x - pad;
        }
        let place = self.config.folder.as_deref().and_then(crate::config::folder_shown).map_or("Starts in a scratch folder: pick a folder on the bar to change it".to_string(), |n| format!("Starts from {n}, the bar's folder"));
        let left = Rect { x: row.x + pad, w: (end - row.x - pad).max(0.0), ..row };
        let place = ui.fit(&place, small, Font::Text, left.w);
        ui.text_in(&place, left, small, DIM, Font::Text, Some(view));
        ui.describe("cloud-folder", Role::Label, place, left);
        let choosing = p.menu.is_some();
        if let Some((i, anchor, mut menu)) = p.menu.take() {
            let items: Vec<String> = hosts.iter().map(|h| format!("{}\tRuns {}", h.1, h.2)).collect();
            match ui.menu(&mut menu, anchor, false, ui.px(160.0), &items) {
                Some(k) => (menu.closing, p.picked_cloud) = (true, k),
                None if !menu.closing && (!focused || ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                p.menu = Some((i, anchor, menu));
            }
        }
        if choosing || typed.trim().is_empty() || !(send || ui.clicked(chip)) {
            return None;
        }
        ui.set_input(p.input, "");
        let task = if host.0 == "claude" { typed.trim().to_string() } else { format!("{}: {}", host.0, typed.trim()) };
        self.prompts.push(format!("/cloud {task}"));
        if !p.pinned {
            (p.closing, self.open) = (true, false);
        }
        Some(Action::Slash(None, "cloud".into(), task))
    }
}
