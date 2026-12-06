use super::inspect::{self, Tip};
use super::{DIM, Font, HOVER, Key, LINE, Menu, Rect, Scroll, TEXT, Ui, ease};
use accesskit::Role;
use crate::agents::{Source, Store, Usage, Window};
use crate::config::Config;
use crate::scene::live::model_color;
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
const CHEVRON_UP: &str = "\u{E70E}";
const CHEVRON_DOWN: &str = "\u{E70D}";
const PROMPT_LINES: usize = 6;
const PRESS_SECONDS: f32 = 0.22;
const MINIMIZE: &str = "\u{E921}";
const MAXIMIZE: &str = "\u{E922}";
const RESTORE: &str = "\u{E923}";
const CLOSE: &str = "\u{E8BB}";
const CLOSE_HOVER: [f32; 4] = [0.77, 0.17, 0.12, 0.9];
const PICKS: [Pick; 4] = [Pick::Folder, Pick::Model, Pick::Effort, Pick::Mode];

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Folder,
    Model,
    Effort,
    Mode,
}

pub enum Action {
    Launch(String),
    Send(String, String),
    Answer(String, bool),
    ChooseFolder,
    Minimize,
    Maximize,
    Close,
}

pub struct View<'a> {
    pub store: &'a Store,
    pub now: u64,
    pub hover: Option<(&'a str, Vec2)>,
    pub live: &'a dyn Fn(&str) -> bool,
    pub tips: Vec<Tip>,
    pub folders: Vec<(Vec2, String)>,
    pub maximized: bool,
}

pub struct Shell {
    pub config: Config,
    pub commands: HashMap<PathBuf, Vec<String>>,
    pub latest_commands: Vec<String>,
    pub notice: Option<String>,
    pub card: Option<Rect>,
    pressed: Option<(String, bool, f32)>,
    prompt: usize,
    open: bool,
    open_t: f32,
    aim: Option<String>,
    expanded: bool,
    expand_t: f32,
    tab: usize,
    scroll: Scroll,
    offset: Vec2,
    grab: Option<Vec2>,
    handle: Rect,
    pick: Option<(Pick, Rect, Menu)>,
    focus: Option<usize>,
    complete: Menu,
    shown: Vec<String>,
}

fn label(choices: &Choices, id: &str) -> String {
    choices.iter().find(|c| c.1 == id).map_or(id, |c| c.0).to_string()
}

pub fn model_label(id: &str) -> String {
    label(MODELS, id)
}

pub fn effort_label(id: &str) -> String {
    label(EFFORTS, id)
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
            card: None,
            pressed: None,
            prompt: ui.new_input(),
            open: false,
            open_t: 0.0,
            aim: None,
            expanded: false,
            expand_t: 0.0,
            tab: 0,
            scroll: Scroll::default(),
            offset: Vec2::ZERO,
            grab: None,
            handle: Rect::default(),
            pick: None,
            focus: None,
            complete: Menu::default(),
            shown: Vec::new(),
        }
    }

    fn pressing(&self, id: &str) -> Option<(bool, f32)> {
        self.pressed.as_ref().filter(|p| p.0 == id).map(|p| (p.1, p.2))
    }

    pub fn prompt_open(&self) -> bool {
        self.open
    }

    pub fn wants_keys(&self) -> bool {
        self.open || self.focus.is_some() || self.pick.as_ref().is_some_and(|p| !p.2.closing)
    }

    pub fn focus_bar(&mut self) {
        self.focus = Some(0);
    }

    pub fn focus_key(&self) -> Option<String> {
        if self.open {
            return Some("prompt".into());
        }
        self.focus.map(|i| format!("bar:{i}"))
    }

    pub fn open_prompt(&mut self, ui: &mut Ui, text: &str) {
        (self.open, self.open_t, self.pick, self.notice, self.aim, self.focus) = (true, 0.0, None, None, None, None);
        (self.complete, self.shown) = (Menu::default(), Vec::new());
        ui.set_input(self.prompt, text);
        ui.input.pressed = false;
    }

    pub fn open_aimed(&mut self, ui: &mut Ui, id: String) {
        self.open_prompt(ui, "");
        self.aim = Some(id);
        (self.expanded, self.expand_t, self.tab, self.scroll) = (false, 0.0, 0, Scroll::default());
        (self.grab, self.handle) = (None, Rect::default());
    }

    pub fn aim_at(&mut self, id: String) {
        self.aim = Some(id);
    }

    pub fn build(&mut self, ui: &mut Ui, v: View) -> Option<Action> {
        let mut action = None;
        if let Some((id, allow, t)) = self.pressed.take() {
            let t = t + ui.dt / PRESS_SECONDS;
            if t >= 1.0 {
                action = Some(Action::Answer(id, allow));
            } else {
                self.pressed = Some((id, allow, t));
            }
        }
        self.card = None;
        action = self.chrome(ui, v.maximized).or(action);
        self.bar(ui, v.store.usage, v.now);
        if let Some((kind, anchor, mut menu)) = self.pick.take() {
            let name = |p: &PathBuf| p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().into_owned());
            let recent = self.config.recent.iter().map(name);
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
                menu.closing = true;
            } else if !menu.closing && ui.key(NamedKey::Escape) {
                menu.closing = true;
            }
            if !menu.done() {
                self.pick = Some((kind, anchor, menu));
            }
        }
        if self.open {
            action = self.prompt(ui, &v).or(action);
        } else if let Some((a, anchor)) = v.hover.and_then(|(id, at)| Some((v.store.get(id)?, at))) {
            let subagents = v.store.agents.iter().filter(|s| s.parent.as_deref() == Some(a.id.as_str())).count();
            let (rect, answer) = inspect::card(ui, a, subagents, anchor, self.pressing(&a.id));
            self.card = Some(rect);
            self.pressed = answer.map(|allow| (a.id.clone(), allow, 0.0)).or(self.pressed.take());
        }
        if ui.input.pressed && !ui.input.cursor.is_some_and(|p| ui.over_ui(p)) {
            (self.open, self.focus) = (false, None);
            if let Some(p) = &mut self.pick {
                p.2.closing = true;
            }
        }
        inspect::labels(ui, v.tips, v.folders);
        action
    }

    fn chrome(&mut self, ui: &mut Ui, maximized: bool) -> Option<Action> {
        let (w, h, size) = (ui.px(46.0), ui.px(32.0), ui.px(10.0));
        let controls = [(MINIMIZE, "Minimise"), (if maximized { RESTORE } else { MAXIMIZE }, if maximized { "Restore" } else { "Maximise" }), (CLOSE, "Close to tray")];
        let mut action = None;
        for (i, (icon, name)) in controls.into_iter().enumerate() {
            let r = Rect::new(ui.size.x - w * (3 - i) as f32, 0.0, w, h);
            ui.hits.push(r);
            let hovered = ui.hovered(r);
            if hovered {
                ui.fill(r, 0.0, if i == 2 { CLOSE_HOVER } else { HOVER });
            }
            let iw = ui.measure(icon, size, Font::Icon);
            ui.text_in(icon, Rect { x: (r.x + (w - iw) * 0.5).round(), ..r }, size, if hovered { TEXT } else { DIM }, Font::Icon, None);
            ui.describe(format!("chrome:{i}"), Role::Button, name, r);
            if ui.clicked(r) {
                action = Some([Action::Minimize, Action::Maximize, Action::Close].into_iter().nth(i)?);
            }
        }
        action
    }

    fn bar_keys(&mut self, ui: &mut Ui, segs: &[Rect; 4]) {
        let Some(f) = self.focus.filter(|_| self.pick.as_ref().is_none_or(|p| p.2.closing)) else { return };
        if ui.key(NamedKey::Escape) || ui.key(NamedKey::F6) {
            self.focus = None;
            return;
        }
        let mut f = f;
        if ui.key(NamedKey::ArrowLeft) {
            f = f.saturating_sub(1);
        }
        if ui.key(NamedKey::ArrowRight) {
            f = (f + 1).min(PICKS.len() - 1);
        }
        self.focus = Some(f);
        let space = ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        if ui.key(NamedKey::Enter) || space {
            let c = &self.config;
            let index = match PICKS[f] {
                Pick::Folder => 0,
                Pick::Model => MODELS.iter().position(|m| m.1 == c.model).unwrap_or(0),
                Pick::Effort => EFFORTS.iter().position(|m| m.1 == c.effort).unwrap_or(0),
                Pick::Mode => MODES.iter().position(|m| m.1 == c.mode).unwrap_or(0),
            };
            self.pick = Some((PICKS[f], segs[f], Menu { sel: index, ..Menu::default() }));
        }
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
        ui.panel(bar, ui.px(11.0), 1.0);
        if let Some(notice) = &self.notice {
            let w = ui.measure(notice, size, Font::Text);
            ui.text(notice, Vec2::new(((ui.size.x - w) * 0.5).round(), bar.y - ui.px(28.0)), size, [255, 150, 120, 255], Font::Text, None);
        }
        let mut x = bar.x + gap;
        let mut segs = [Rect::default(); 4];
        for ((pick, text, index), w) in segments.into_iter().zip(widths) {
            let seg = Rect::new(x, bar.y + gap, w, h - gap * 2.0);
            let mut tx = seg.x + pad;
            let slot = pick.and_then(|k| PICKS.iter().position(|p| *p == k));
            let name = match slot {
                Some(i) => ["Folder", "Model", "Effort", "Permission mode"][i],
                None => "Usage",
            };
            match slot {
                Some(i) => {
                    segs[i] = seg;
                    ui.describe(format!("bar:{i}"), Role::Button, format!("{name}: {text}"), seg);
                    if self.focus == Some(i) {
                        ui.ring(seg, ui.px(7.0));
                    }
                }
                None => ui.describe(format!("usage:{}", &text[..2]), Role::Label, text.clone(), seg),
            }
            if let Some(kind) = pick {
                if ui.button(seg) {
                    match &mut self.pick {
                        Some(p) if p.0 == kind => p.2.closing = !p.2.closing,
                        _ => self.pick = Some((kind, seg, Menu { sel: index, ..Menu::default() })),
                    }
                }
                if kind == Pick::Folder {
                    ui.text_in(FOLDER_ICON, Rect { x: tx, ..seg }, size, DIM, Font::Icon, None);
                    tx += icon;
                }
            }
            ui.text_in(&text, Rect { x: tx, ..seg }, size, if pick.is_some() { TEXT } else { DIM }, Font::Text, None);
            x += w + gap;
        }
        self.bar_keys(ui, &segs);
    }

    fn prompt(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let (size, small, pad) = (ui.px(15.0), ui.px(13.0), ui.px(14.0));
        let line = (size * LINE).round();
        let w = ui.px(640.0).min(ui.size.x - ui.px(48.0));
        let agent = self.aim.as_deref().and_then(|id| v.store.get(id));
        let blocked = agent.and_then(|a| match a.parent {
            Some(_) => Some("Subagents take no messages"),
            None if !(v.live)(&a.id) && a.source == Source::External && a.busy() => Some("Running elsewhere, it can be resumed here once idle"),
            None => None,
        });
        let resumes = blocked.is_none() && agent.is_some_and(|a| !(v.live)(&a.id));
        let lines = if blocked.is_some() { 1 } else { ui.inputs[self.prompt].lines().min(PROMPT_LINES) };
        ease(&mut self.open_t, 1.0, 20.0, ui.dt);
        ease(&mut self.expand_t, if self.expanded { 1.0 } else { 0.0 }, 20.0, ui.dt);
        let base_y = (ui.size.y * 0.58).round();
        let (head, tabs, ask) = (ui.px(36.0), ui.px(32.0), ui.px(40.0));
        let list = ui.px(240.0).min(base_y - ui.px(150.0)).max(0.0);
        let history = ((tabs + list) * self.expand_t).round();
        let above = agent.map_or(0.0, |a| head + history + if a.pending_permission.is_some() { ask } else { 0.0 });
        let height = above + lines as f32 * line + pad * 2.0;
        let home = Vec2::new(((ui.size.x - w) * 0.5).round(), base_y - above);
        let mut at = home;
        if agent.is_some() {
            match (self.grab, ui.input.cursor) {
                (Some(grab), Some(p)) if ui.input.down => self.offset = p - grab,
                (None, Some(p)) if ui.input.pressed && self.handle.contains(p) => self.grab = Some(p - self.offset),
                (Some(_), _) if !ui.input.down => self.grab = None,
                _ => {}
            }
            at = (home + self.offset).min(ui.size - Vec2::new(w, height)).max(Vec2::ZERO).round();
            self.offset = at - home;
        }
        let rect = Rect::new(at.x, at.y, w, height);
        let input_y = rect.y + above;
        ui.panel(rect, ui.px(12.0), self.open_t);

        let (x, inner_w) = (rect.x + pad, rect.w - pad * 2.0);
        let mut action = None;
        if let Some(a) = agent {
            let row = Rect::new(x, rect.y + ui.px(2.0), inner_w, head);
            let dot = ui.px(8.0);
            ui.fill(Rect::new(x, row.y + ((head - dot) * 0.5).round(), dot, dot), dot, model_color(&a.model).extend(1.0).to_array());
            let chevron = Rect::new(x + inner_w - ui.px(30.0), row.y + ui.px(4.0), ui.px(30.0), head - ui.px(8.0));
            let status = a.status.label();
            let status_x = chevron.x - ui.px(10.0) - ui.measure(status, small, Font::Text);
            let title = Rect { x: x + dot + ui.px(8.0), w: status_x - ui.px(18.0) - x - dot, ..row };
            let (shown, big) = (inspect::short(&a.title, 90), ui.px(14.0));
            ui.text_in(&shown, title, big, TEXT, Font::Title, Some(title));
            if a.status == crate::agents::Status::Working {
                let y = title.y + (title.h - (big * LINE).round()) * 0.5;
                ui.ripple(&shown, Vec2::new(title.x, y), big, inspect::GLOW, Font::Title, 0.0, title);
            }
            self.handle = Rect { w: chevron.x - x, ..row };
            ui.text_in(status, Rect { x: status_x, ..row }, small, inspect::status_color(a.status), Font::Text, None);
            if ui.button(chevron) {
                self.expanded = !self.expanded;
            }
            let icon = if self.expanded { CHEVRON_DOWN } else { CHEVRON_UP };
            ui.text_in(icon, Rect { x: chevron.x + ui.px(8.0), ..chevron }, small, DIM, Font::Icon, None);

            let mut y = row.y + head;
            if history > 1.0 {
                let area = Rect::new(x, y, inner_w, history);
                let mut tx = x;
                for (i, name) in inspect::TABS.iter().enumerate() {
                    let tw = ui.measure(name, small, Font::Text) + ui.px(20.0);
                    let r = Rect::new(tx, y, tw, tabs - ui.px(6.0)).intersect(&area);
                    if i == self.tab {
                        ui.fill(r, ui.px(7.0), HOVER);
                    }
                    if ui.button(r) && i != self.tab {
                        (self.tab, self.scroll) = (i, Scroll::default());
                    }
                    ui.text_in(name, Rect { x: tx + ui.px(10.0), ..r }, small, if i == self.tab { TEXT } else { DIM }, Font::Text, Some(area));
                    tx += tw + ui.px(2.0);
                }
                let view = Rect::new(x, y + tabs, inner_w, (history - tabs - ui.px(6.0)).max(0.0));
                inspect::history(ui, a, self.tab, &mut self.scroll, view);
                y += history;
            }
            if let Some(p) = &a.pending_permission {
                let answer = inspect::permission(ui, p, Rect::new(x, y, inner_w, ask), self.pressing(&a.id));
                self.pressed = answer.map(|allow| (a.id.clone(), allow, 0.0)).or(self.pressed.take());
            }
        }

        let text = ui.inputs[self.prompt].text();
        let folder = agent.map(|a| a.folder.clone()).or(self.config.folder.clone()).unwrap_or_default();
        let found = match blocked {
            Some(_) => Vec::new(),
            None => matches(self.commands.get(&folder).unwrap_or(&self.latest_commands), &text),
        };
        let tab = ui.key(NamedKey::Tab);
        if !found.is_empty() {
            self.complete.closing = false;
            let picked = ui.menu(&mut self.complete, rect, true, rect.w, &found);
            if let Some(i) = picked.or(tab.then_some(self.complete.sel)) {
                ui.set_input(self.prompt, &format!("{} ", found[i]));
            }
            self.shown = found;
        } else {
            if tab && agent.is_some() {
                self.expanded = !self.expanded;
            }
            if !self.shown.is_empty() {
                self.complete.closing = true;
                ui.menu(&mut self.complete, rect, true, rect.w, &self.shown);
                if self.complete.done() {
                    (self.complete, self.shown) = (Menu::default(), Vec::new());
                }
            }
        }
        if ui.key(NamedKey::Escape) {
            self.open = false;
        } else if blocked.is_none() && !ui.input.mods.shift_key() && ui.key(NamedKey::Enter) && !text.trim().is_empty() {
            let prompt = text.trim().to_string();
            action = Some(match agent {
                Some(a) => {
                    ui.set_input(self.prompt, "");
                    Action::Send(a.id.clone(), prompt)
                }
                None => {
                    self.open = false;
                    Action::Launch(prompt)
                }
            });
        }
        let inner = Rect::new(x, input_y + pad, inner_w, PROMPT_LINES as f32 * line);
        let hint = blocked.unwrap_or(match agent {
            Some(_) if resumes => "Message to resume this session in Nova",
            Some(_) => "Message this agent, Tab shows its history",
            None => "Ask a new agent, or type / for commands",
        });
        if blocked.is_some() || text.is_empty() {
            ui.text(hint, Vec2::new(inner.x, inner.y), size, DIM, Font::Text, None);
        }
        let access = ui.access.len();
        ui.describe("prompt", if blocked.is_some() { Role::Label } else { Role::MultilineTextInput }, hint, inner);
        ui.access[access].value = Some(text);
        match blocked {
            Some(_) => ui.input.keys.clear(),
            None => ui.input_field(self.prompt, inner, size),
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentEvent, Source};
    use crate::ui::Key;

    fn frame_with(ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, store: &Store, live: bool) -> Option<Action> {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        ui.input.keys = keys;
        let view = View { store, now: 0, hover: None, live: &|_| live, tips: Vec::new(), folders: Vec::new(), maximized: false };
        let action = shell.build(ui, view);
        ui.end();
        action
    }

    fn frame(ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>) -> Option<Action> {
        frame_with(ui, shell, keys, &Store::default(), true)
    }

    #[test]
    fn allow_click_answers_after_its_animation() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        let p = crate::agents::Permission { request_id: "r".into(), tool: "Write".into(), description: "x".into(), input: serde_json::json!({}) };
        store.apply("a", AgentEvent::Permission(Some(p)));
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(893.0, 444.0)), true);
        assert!(frame_with(&mut ui, &mut shell, Vec::new(), &store, true).is_none(), "the press plays first");
        let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        assert!(matches!(answer, Some(Action::Answer(id, true)) if id == "a"));
    }

    #[test]
    fn dragging_the_header_moves_the_agent_panel() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let grab = Vec2::new(shell.handle.x + 40.0, shell.handle.y + 10.0);
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(grab), true, true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        ui.input.cursor = Some(grab + Vec2::new(-120.0, 60.0));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert_eq!(shell.offset, Vec2::new(-120.0, 60.0));
        assert!(shell.prompt_open());
        ui.input.cursor = Some(Vec2::new(-5000.0, -5000.0));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(shell.handle.x >= 0.0 && shell.handle.y >= 0.0, "the panel stays in the window");
    }

    #[test]
    fn aimed_prompt_sends_stays_open_and_expands() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Text("go on".into())], &store, true).is_none());
        let action = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        assert!(matches!(action, Some(Action::Send(id, text)) if id == "a" && text == "go on"));
        assert!(shell.prompt_open() && ui.inputs[shell.prompt].text().is_empty());

        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)], &store, true);
        assert!(shell.expanded);

        let mut say = |store: &Store| {
            frame_with(&mut ui, &mut shell, vec![Key::Text("again".into())], store, false);
            frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], store, false)
        };
        assert!(matches!(say(&store), Some(Action::Send(id, text)) if id == "a" && text == "again"), "an ended session resumes");

        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
        assert!(say(&store).is_none(), "a session busy elsewhere takes no message");
        store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
        assert!(matches!(say(&store), Some(Action::Send(_, text)) if text == "again"), "once idle it can be resumed");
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
