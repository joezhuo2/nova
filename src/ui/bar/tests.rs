use super::claude_card::*;
use super::panes::*;
use super::*;
use crate::agents::{AgentEvent, Message, Source};
use crate::ui::Key;

mod bar;
mod cards;
mod chat;
mod console;
mod drafts;
mod masked;
mod settings;

fn frame_with(ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, store: &Store, live: bool) -> Option<Action> {
    ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
    ui.input.keys = keys;
    let nucleus = store.agents.is_empty().then_some((Vec2::new(640.0, 400.0), 30.0));
    let view = View { store, now: 0, hover: None, live: &|_| live, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus };
    let action = shell.build(ui, view);
    ui.end();
    action
}

fn frame(ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>) -> Option<Action> {
    frame_with(ui, shell, keys, &Store::default(), true)
}

fn long_chat() -> (Ui, Shell, Store) {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("s", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    let text = |i: usize| if i == 4 || i == 302 { "the walrus ask".into() } else { format!("line {i}") };
    (0..400).for_each(|i| store.apply("s", AgentEvent::Text(Message { user: i % 2 == 0, text: text(i), ..Default::default() })));
    assert_eq!(store.get("s").map(|a| (a.messages.len(), a.past.len())), Some((crate::agents::MESSAGES, 400 - crate::agents::MESSAGES)));
    shell.open_aimed(&mut ui, "s".into());
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
    (ui, shell, store)
}

fn settle(ui: &mut Ui, shell: &mut Shell, store: &mut Store, frames: usize) -> usize {
    (0..frames).filter(|_| match frame_with(ui, shell, Vec::new(), store, true) {
        Some(Action::Older(id, n)) => {
            store.older(&id, n);
            true
        }
        Some(Action::Trim(id)) => {
            store.trim(&id);
            false
        }
        _ => false,
    }).count()
}

fn click(ui: &mut Ui, shell: &mut Shell, key: &str) -> Option<Action> {
    let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
    let action = frame(ui, shell, Vec::new());
    ui.input.pressed = false;
    action
}

struct Chat { ui: Ui, shell: Shell, store: Store, last: Option<Action> }

impl Chat {
    fn new() -> Chat {
        Chat::laid("orbit")
    }

    fn laid(layout: &str) -> Chat {
        let mut ui = Ui::new();
        let shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
        Chat { ui, shell, store, last: None }
    }

    fn say(&mut self, user: bool, text: &str) {
        let n = self.store.get("a").map_or(0, |a| a.messages.len() as u64);
        self.store.apply("a", AgentEvent::Text(Message { user, text: text.into(), id: user.then(|| format!("u{n}")), at: 10 + n * 10, ..Default::default() }));
    }

    fn open(&mut self) {
        self.shell.open_aimed(&mut self.ui, "a".into());
        self.shell.panels.last_mut().unwrap().expanded = true;
        self.rest();
    }

    fn fill(&mut self, text: &str, quotes: &[&str]) {
        self.ui.set_input(self.shell.top().input, text);
        self.shell.panels.last_mut().unwrap().quotes = quotes.iter().map(|q| q.to_string()).collect();
        self.shell.compose = true;
        self.rest();
    }

    fn step(&mut self, keys: Vec<Key>) {
        let action = frame_with(&mut self.ui, &mut self.shell, keys, &self.store, true);
        self.last = action.filter(|a| !matches!(a, Action::Older(..) | Action::Trim(_))).or(self.last.take());
    }

    fn rest(&mut self) {
        (0..40).for_each(|_| self.step(Vec::new()));
    }

    fn key(&mut self, key: Key) {
        self.step(vec![key]);
        self.rest();
    }

    fn mouse(&mut self, at: Vec2, pressed: bool, down: bool) {
        (self.ui.input.cursor, self.ui.input.pressed, self.ui.input.down) = (Some(at), pressed, down);
        self.step(Vec::new());
        self.ui.input.pressed = false;
    }

    fn click(&mut self, key: &str) {
        let r = self.spot(key);
        let at = Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5);
        self.mouse(at, false, false);
        self.mouse(at, true, true);
        self.mouse(at, false, false);
        self.rest();
    }

    fn select(&mut self, row: &str, wide: f32) {
        let r = self.spot(row);
        self.mouse(Vec2::new(r.x + 1.0, r.y + 8.0), true, true);
        self.mouse(Vec2::new(r.x + wide, r.y + 8.0), false, true);
        self.mouse(Vec2::new(r.x + wide, r.y + 8.0), false, false);
        self.rest();
    }

    fn right(&mut self, row: &str) {
        let r = self.spot(row);
        (self.ui.input.cursor, self.ui.input.secondary) = (Some(Vec2::new(r.x + 10.0, r.y + 8.0)), true);
        self.step(Vec::new());
        self.ui.input.secondary = false;
        self.rest();
    }

    fn spot(&self, key: &str) -> Rect {
        self.ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("no {key} in {:?}", self.ui.access.iter().map(|a| a.key.as_str()).collect::<Vec<_>>()))
    }

    fn shown(&self) -> (String, Vec<String>) {
        (self.ui.inputs[self.shell.top().input].text(), self.shell.top().quotes.clone())
    }

    fn sent(&mut self) -> Option<String> {
        self.last.take().map(|a| match a {
            Action::Send(_, text) => text,
            Action::Rewind(_, _, _, text) => format!("again {}", text.unwrap_or_default()),
            Action::Slash(_, name, args) => format!("/{name} {args}").trim().into(),
            _ => "something else".into(),
        })
    }
}

fn has(text: &str, quotes: &[&str]) -> (String, Vec<String>) {
    (text.into(), quotes.iter().map(|q| q.to_string()).collect())
}
