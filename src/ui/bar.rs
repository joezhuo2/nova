use super::{DIM, Font, Menu, Rect, TEXT, Ui, ease};
use crate::agents::{Usage, Window};
use crate::config::Config;
use glam::Vec2;
use std::collections::HashMap;
use std::path::PathBuf;
use winit::keyboard::NamedKey;

type Choices = [(&'static str, &'static str)];
const MODELS: &Choices = &[
    ("Fable 5.2", "claude-fable-5-2"),
    ("Opus 5.5", "claude-opus-5-5"),
    ("Sonnet 5.5", "claude-sonnet-5-5"),
    ("Haiku 5.5", "claude-haiku-5-5"),
];
const EFFORTS: &Choices = &[("Low", "low"), ("Medium", "medium"), ("High", "high"), ("Extra high", "xhigh"), ("Max", "max")];
const MODES: &Choices = &[("Auto", "auto"), ("Manual", "manual"), ("Accept Edits", "acceptEdits"), ("Plan", "plan")];
const FOLDER_ICON: &str = "\u{E8B7}";
const PROMPT_LINES: usize = 6;

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Folder,
    Model,
    Effort,
    Mode,
}

pub enum Action {
    Launch(String),
    ChooseFolder,
}

pub struct Shell {
    pub config: Config,
    pub commands: HashMap<PathBuf, Vec<String>>,
    pub latest_commands: Vec<String>,
    pub notice: Option<String>,
    prompt: usize,
    open: bool,
    open_t: f32,
    pick: Option<(Pick, Rect, Menu)>,
    complete: Menu,
}

fn label(choices: &Choices, id: &str) -> String {
    choices.iter().find(|c| c.1 == id).map_or(id, |c| c.0).to_string()
}

fn remaining(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    match (d, h) {
        (0, 0) => format!("{m}m"),
        (0, _) => format!("{h}h{m:02}m"),
        _ => format!("{d}d{h}h"),
    }
}

fn usage_text(name: &str, window: Option<Window>, now: u64) -> String {
    match window {
        Some(w) => format!("{name} {:.0}% ⟳ {}", w.used * 100.0, remaining(w.resets_at.saturating_sub(now))),
        None => format!("{name} –"),
    }
}

fn matches(commands: &[String], text: &str) -> Vec<String> {
    match text.strip_prefix('/') {
        Some(q) if !q.contains(char::is_whitespace) => {
            commands.iter().filter(|c| c.starts_with(q) && c.as_str() != q).map(|c| format!("/{c}")).collect()
        }
        _ => Vec::new(),
    }
}

impl Shell {
    pub fn new(ui: &mut Ui, config: Config) -> Self {
        Shell {
            config,
            commands: HashMap::new(),
            latest_commands: Vec::new(),
            notice: None,
            prompt: ui.new_input(),
            open: false,
            open_t: 0.0,
            pick: None,
            complete: Menu::default(),
        }
    }

    pub fn prompt_open(&self) -> bool {
        self.open
    }

    pub fn wants_keys(&self) -> bool {
        self.open || self.pick.is_some()
    }

    pub fn open_prompt(&mut self, ui: &mut Ui, text: &str) {
        (self.open, self.open_t, self.pick, self.notice) = (true, 0.0, None, None);
        self.complete = Menu::default();
        ui.set_input(self.prompt, text);
        ui.input.pressed = false;
    }

    pub fn build(&mut self, ui: &mut Ui, usage: Option<Usage>, now: u64) -> Option<Action> {
        let mut action = None;
        self.bar(ui, usage, now);
        if let Some((kind, anchor, mut menu)) = self.pick.take() {
            let recent = self.config.recent.iter().map(|p| p.display().to_string());
            let labels = |c: &Choices| c.iter().map(|c| c.0.to_string()).collect();
            let items: Vec<String> = match kind {
                Pick::Folder => ["Choose folder…".to_string(), "No folder".to_string()].into_iter().chain(recent).collect(),
                Pick::Model => labels(MODELS),
                Pick::Effort => labels(EFFORTS),
                Pick::Mode => labels(MODES),
            };
            let size = ui.px(13.0);
            let widest = items.iter().map(|i| ui.measure(i, size, Font::Text)).fold(0.0, f32::max);
            let width = widest.max(ui.px(120.0)) + ui.px(34.0);
            let picked = ui.menu(&mut menu, anchor, true, width, &items);
            if let Some(i) = picked {
                match kind {
                    Pick::Folder if i == 0 => action = Some(Action::ChooseFolder),
                    Pick::Folder if i == 1 => self.config.set_folder(None),
                    Pick::Folder => self.config.set_folder(self.config.recent.get(i - 2).cloned()),
                    Pick::Model => self.config.model = MODELS[i].1.into(),
                    Pick::Effort => self.config.effort = EFFORTS[i].1.into(),
                    Pick::Mode => self.config.mode = MODES[i].1.into(),
                }
                self.config.save();
            } else if !ui.key(NamedKey::Escape) {
                self.pick = Some((kind, anchor, menu));
            }
        }
        if self.open {
            action = self.prompt(ui).or(action);
        }
        if ui.input.pressed && !ui.input.cursor.is_some_and(|p| ui.over_ui(p)) {
            (self.open, self.pick) = (false, None);
        }
        action
    }

    fn bar(&mut self, ui: &mut Ui, usage: Option<Usage>, now: u64) {
        let (size, h, pad, gap) = (ui.px(13.0), ui.px(40.0), ui.px(10.0), ui.px(4.0));
        let folder = self.config.folder.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned());
        let c = &self.config;
        let current = |choices: &Choices, id: &str| choices.iter().position(|c| c.1 == id).unwrap_or(0);
        let segments = [
            (None, usage_text("5h", usage.map(|u| u.five_hour), now), 0),
            (None, usage_text("7d", usage.map(|u| u.seven_day), now), 0),
            (Some(Pick::Folder), folder.unwrap_or("none".into()), 0),
            (Some(Pick::Model), label(MODELS, &c.model), current(MODELS, &c.model)),
            (Some(Pick::Effort), label(EFFORTS, &c.effort), current(EFFORTS, &c.effort)),
            (Some(Pick::Mode), label(MODES, &c.mode), current(MODES, &c.mode)),
        ];
        let icon = ui.measure(FOLDER_ICON, size, Font::Icon) + ui.px(7.0);
        let widths: Vec<f32> = segments
            .iter()
            .map(|(pick, text, _)| ui.measure(text, size, Font::Text) + pad * 2.0 + if *pick == Some(Pick::Folder) { icon } else { 0.0 })
            .collect();
        let total = widths.iter().sum::<f32>() + gap * (segments.len() + 1) as f32;
        let bar = Rect::new(((ui.size.x - total) * 0.5).round(), ui.size.y - h - ui.px(18.0), total, h);
        ui.panel(bar, ui.px(14.0), 1.0);
        if let Some(notice) = &self.notice {
            let w = ui.measure(notice, size, Font::Text);
            ui.text(notice, Vec2::new(((ui.size.x - w) * 0.5).round(), bar.y - ui.px(28.0)), size, [255, 150, 120, 255], Font::Text, None);
        }
        let mut x = bar.x + gap;
        for ((pick, text, index), w) in segments.into_iter().zip(widths) {
            let seg = Rect::new(x, bar.y + gap, w, h - gap * 2.0);
            let mut tx = seg.x + pad;
            if let Some(kind) = pick {
                if ui.button(seg) {
                    let open = self.pick.as_ref().is_some_and(|p| p.0 == kind);
                    self.pick = (!open).then(|| (kind, seg, Menu { sel: index, ..Menu::default() }));
                }
                if kind == Pick::Folder {
                    ui.text_in(FOLDER_ICON, Rect { x: tx, ..seg }, size, DIM, Font::Icon, None);
                    tx += icon;
                }
            }
            ui.text_in(&text, Rect { x: tx, ..seg }, size, if pick.is_some() { TEXT } else { DIM }, Font::Text, None);
            x += w + gap;
        }
    }

    fn prompt(&mut self, ui: &mut Ui) -> Option<Action> {
        let (size, pad) = (ui.px(15.0), ui.px(14.0));
        let line = (size * super::LINE).round();
        let w = ui.px(640.0).min(ui.size.x - ui.px(48.0));
        let lines = ui.inputs[self.prompt].lines().min(PROMPT_LINES) as f32;
        let rect = Rect::new(((ui.size.x - w) * 0.5).round(), (ui.size.y * 0.58).round(), w, lines * line + pad * 2.0);
        ease(&mut self.open_t, 1.0, 20.0, ui.dt);
        ui.panel(rect, ui.px(16.0), self.open_t);

        let text = ui.inputs[self.prompt].text();
        let folder = self.config.folder.clone().unwrap_or_default();
        let found = matches(self.commands.get(&folder).unwrap_or(&self.latest_commands), &text);
        if !found.is_empty() {
            let tab = ui.key(NamedKey::Tab);
            let picked = ui.menu(&mut self.complete, rect, true, rect.w, &found);
            if let Some(i) = picked.or(tab.then_some(self.complete.sel)) {
                ui.set_input(self.prompt, &format!("{} ", found[i]));
            }
        }
        let mut action = None;
        if ui.key(NamedKey::Escape) {
            self.open = false;
        } else if !ui.input.mods.shift_key() && ui.key(NamedKey::Enter) && !text.trim().is_empty() {
            action = Some(Action::Launch(text.trim().to_string()));
            self.open = false;
        }
        let inner = Rect::new(rect.x + pad, rect.y + pad, rect.w - pad * 2.0, PROMPT_LINES as f32 * line);
        if text.is_empty() {
            ui.text("Ask a new agent, or type / for commands", Vec2::new(inner.x, inner.y), size, DIM, Font::Text, None);
        }
        ui.input_field(self.prompt, inner, size);
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Key;

    fn frame(ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>) -> Option<Action> {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        ui.input.keys = keys;
        let action = shell.build(ui, None, 0);
        ui.end();
        action
    }

    #[test]
    fn prompt_types_completes_and_launches() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.latest_commands = vec!["clear".into(), "review".into()];
        shell.open_prompt(&mut ui, "/");
        assert!(frame(&mut ui, &mut shell, vec![Key::Text("cl".into())]).is_none());
        assert!(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)]).is_none());
        assert_eq!(ui.inputs[shell.prompt].text(), "/clear ");
        assert!(frame(&mut ui, &mut shell, vec![Key::Text("now".into())]).is_none());
        let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(matches!(action, Some(Action::Launch(p)) if p == "/clear now"));
        assert!(!shell.prompt_open());
    }

    #[test]
    fn escape_and_outside_click_close_the_prompt() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.open_prompt(&mut ui, "");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert!(!shell.prompt_open());
        shell.open_prompt(&mut ui, "");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(5.0, 5.0)), true);
        frame(&mut ui, &mut shell, Vec::new());
        assert!(!shell.prompt_open());
    }

    #[test]
    fn reset_times_read_like_the_design() {
        assert_eq!(remaining(2 * 3600 + 15 * 60), "2h15m");
        assert_eq!(remaining(3 * 86400 + 9 * 3600 + 59), "3d9h");
        assert_eq!(remaining(5 * 60 + 30), "5m");
        assert_eq!(remaining(3600 + 5 * 60), "1h05m");
    }

    #[test]
    fn usage_shows_percent_and_reset() {
        let w = Window { used: 0.349, resets_at: 1000 + 8100 };
        assert_eq!(usage_text("5h", Some(w), 1000), "5h 35% ⟳ 2h15m");
        assert_eq!(usage_text("7d", None, 0), "7d –");
    }

    #[test]
    fn slash_completion_matches_prefix_until_a_space() {
        let commands = ["clear".to_string(), "compact".to_string(), "review".to_string()];
        assert_eq!(matches(&commands, "/c"), ["/clear", "/compact"]);
        assert!(matches(&commands, "/clear").is_empty());
        assert!(matches(&commands, "/c x").is_empty());
        assert!(matches(&commands, "hello").is_empty());
    }
}
