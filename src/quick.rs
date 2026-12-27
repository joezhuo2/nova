use crate::config::Config;
use crate::scene::render::Popup;
use crate::ui::bar::{Action, new_agent};
use crate::ui::{Access, DIM, Font, Key, LINE, Rect, Ui, chord};
use crate::{State, platform};
use accesskit::Role;
use glam::Vec2;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};
use winit::window::{Window, WindowId, WindowLevel};

const WIDTH: f32 = 560.0;
const PAD: f32 = 14.0;
const SIZE: f32 = 14.0;
const SMALL: f32 = 12.0;
const LINES: f32 = 3.0;
const FRAME: Duration = Duration::from_millis(16);

#[derive(Default)]
pub struct Quick {
    pub key: String,
    card: Option<Card>,
}

struct Card {
    window: Arc<Window>,
    popup: Popup,
    ui: Ui,
    input: usize,
    open: bool,
    focused: bool,
    back: usize,
    drawn: Instant,
}

fn height(scale: f32) -> f32 {
    let px = |l: f32| (l * scale).round();
    px(PAD) * 2.0 + LINES * (px(SIZE) * LINE).round() + px(8.0) + (px(SMALL) * LINE).round()
}

fn key_of(event: &KeyEvent, mods: ModifiersState) -> Option<Key> {
    match (&event.logical_key, &event.text) {
        (WinitKey::Character(c), text) if (mods.control_key() || mods.alt_key()) && !(mods.control_key() && mods.alt_key() && text.is_some()) => Some(Key::Shortcut(chord(mods, c))),
        (WinitKey::Named(NamedKey::Space), _) => Some(Key::Text(" ".into())),
        (WinitKey::Named(n), _) => Some(Key::Named(*n)),
        (_, Some(t)) => Some(Key::Text(t.to_string())),
        _ => None,
    }
}

fn build(ui: &mut Ui, input: usize, config: &Config) -> Option<Option<String>> {
    let (pad, size, small) = (ui.px(PAD), ui.px(SIZE), ui.px(SMALL));
    let whole = Rect::new(0.0, 0.0, ui.size.x, ui.size.y);
    ui.panel(whole, ui.px(8.0), 1.0);
    ui.type_ahead(input);
    let text = ui.inputs[input].text();
    let done = if ui.key(NamedKey::Escape) {
        Some(None)
    } else if !ui.input.mods.shift_key() && ui.key(NamedKey::Enter) {
        (!text.trim().is_empty()).then(|| Some(text.trim().to_string()))
    } else {
        None
    };
    let field = Rect::new(pad, pad, whole.w - pad * 2.0, LINES * (size * LINE).round());
    let hint = "Ask a new agent";
    if text.is_empty() {
        ui.text(hint, Vec2::new(field.x + ui.caret_room(), field.y), size, DIM, Font::Text, Some(field));
    }
    let node = ui.access.len();
    ui.describe("quick-prompt", Role::MultilineTextInput, hint, field);
    ui.access[node].value = Some(text);
    ui.input_field(input, field, size);
    let (target, mut settings) = new_agent(config);
    if let Some(r) = crate::workflows::routed(config, crate::workflows::Act::NewChat, &ui.inputs[input].text()) {
        settings = format!("{} rule · {}", r.name, new_agent(&crate::workflows::apply(config.clone(), Some(r))).1);
    }
    let row = Rect::new(pad, field.y + field.h + ui.px(8.0), field.w, (small * LINE).round());
    let shown = ui.fit(&format!("{target} · {settings}"), small, Font::Text, row.w);
    ui.text_in(&shown, row, small, DIM, Font::Text, Some(row));
    ui.describe("quick-target", Role::Label, format!("{target}, {settings}"), row);
    done
}

impl Quick {
    pub fn reset(&mut self) {
        self.card = None;
    }

    pub fn typed(&mut self, key: Key, mods: ModifiersState) -> Option<Key> {
        let Some(c) = self.card.as_mut().filter(|c| c.open) else { return Some(key) };
        c.ui.input.mods = mods;
        c.ui.input.keys.push(key);
        None
    }

    pub fn access(&self) -> &[Access] {
        self.card.as_ref().filter(|c| c.open).map_or(&[], |c| &c.ui.access)
    }

    pub fn pace(&self, el: &ActiveEventLoop) {
        let Some(c) = self.card.as_ref().filter(|c| c.open) else { return };
        let due = c.drawn + FRAME;
        match el.control_flow() {
            _ if due <= Instant::now() => c.window.request_redraw(),
            ControlFlow::WaitUntil(t) if t <= due => {}
            ControlFlow::Poll => {}
            _ => el.set_control_flow(ControlFlow::WaitUntil(due)),
        }
    }
}

impl State {
    pub(super) fn open_quick(&mut self, el: &ActiveEventLoop) {
        if self.tray.is_none() {
            return;
        }
        if self.quick.card.as_ref().is_some_and(|c| c.open) {
            return self.close_quick(true);
        }
        let back = platform::foreground();
        let at = platform::cursor();
        let inside = |m: &winit::monitor::MonitorHandle| at.is_some_and(|(x, y)| (m.position().x..m.position().x + m.size().width as i32).contains(&x) && (m.position().y..m.position().y + m.size().height as i32).contains(&y));
        let Some(monitor) = el.available_monitors().find(inside).or_else(|| el.primary_monitor()) else { return };
        let scale = monitor.scale_factor() as f32 * self.text_scale;
        let (w, h) = ((WIDTH * scale).round() as u32, height(scale) as u32);
        let (p, s) = (monitor.position(), monitor.size());
        let place = PhysicalPosition::new(p.x + (s.width as i32 - w as i32) / 2, p.y + (s.height as i32 - h as i32) / 2);
        match self.quick.card.as_mut() {
            Some(c) => {
                c.window.set_outer_position(place);
                _ = c.window.request_inner_size(PhysicalSize::new(w, h));
            }
            None => {
                let attrs = Window::default_attributes()
                    .with_title("Nova prompt")
                    .with_decorations(false)
                    .with_resizable(false)
                    .with_visible(false)
                    .with_window_level(WindowLevel::AlwaysOnTop)
                    .with_position(place)
                    .with_inner_size(PhysicalSize::new(w, h));
                #[cfg(windows)]
                let attrs = {
                    use winit::platform::windows::WindowAttributesExtWindows;
                    attrs.with_skip_taskbar(true).with_undecorated_shadow(true)
                };
                let Ok(window) = el.create_window(attrs).map(Arc::new) else { return };
                platform::round_corners(platform::hwnd(&window));
                platform::ignore_new_taskbars(platform::hwnd(&window));
                window.set_ime_allowed(true);
                let Some(popup) = self.renderer.popup(window.clone()) else { return };
                let mut ui = Ui::bare();
                self.ui.swap_fonts(&mut ui);
                let input = ui.new_input();
                self.ui.swap_fonts(&mut ui);
                self.quick.card = Some(Card { window, popup, ui, input, open: false, focused: false, back: 0, drawn: Instant::now() });
            }
        }
        let Some(c) = self.quick.card.as_mut() else { return };
        (c.open, c.focused, c.back, c.drawn, c.ui.input) = (true, false, back, Instant::now(), Default::default());
        self.quick_frame();
        let Some(c) = self.quick.card.as_mut() else { return };
        c.window.set_visible(true);
        #[cfg(windows)]
        if !self.scripted {
            platform::focus(platform::hwnd(&c.window) as usize);
        }
    }

    pub(super) fn close_quick(&mut self, restore: bool) {
        let Some(c) = self.quick.card.as_mut().filter(|c| c.open) else { return };
        (c.open, c.focused) = (false, false);
        if restore && !self.scripted {
            platform::focus(c.back);
        }
        c.window.set_visible(false);
    }

    fn quick_frame(&mut self) {
        let Some(c) = self.quick.card.as_mut().filter(|c| c.open) else { return };
        let now = Instant::now();
        let dt = (now - c.drawn).as_secs_f32().min(0.1);
        c.drawn = now;
        let size = c.window.inner_size();
        self.ui.swap_fonts(&mut c.ui);
        (c.ui.reduced, c.ui.contrast) = (self.ui.reduced, self.ui.contrast);
        c.ui.begin(Vec2::new(size.width as f32, size.height as f32), c.window.scale_factor() as f32 * self.text_scale, dt);
        let done = build(&mut c.ui, c.input, &self.shell.config);
        self.renderer.render_popup(&mut c.popup, &mut c.ui, (size.width, size.height));
        c.ui.end();
        if let Some(Some(_)) = done {
            c.ui.set_input(c.input, "");
        }
        self.ui.swap_fonts(&mut c.ui);
        if let Some(prompt) = done {
            self.close_quick(true);
            self.act(prompt.map(Action::Launch));
        }
    }

    pub(super) fn quick_event(&mut self, id: WindowId, event: &WindowEvent) -> bool {
        let Some(c) = self.quick.card.as_mut().filter(|c| c.window.id() == id) else { return false };
        let input = matches!(event, WindowEvent::CursorMoved { .. } | WindowEvent::CursorLeft { .. } | WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::KeyboardInput { .. });
        let i = &mut c.ui.input;
        match event {
            _ if input && self.scripted => {}
            WindowEvent::RedrawRequested => self.quick_frame(),
            WindowEvent::CloseRequested => self.close_quick(true),
            WindowEvent::Focused(true) => c.focused = true,
            WindowEvent::Focused(false) if c.focused && !self.scripted => self.close_quick(false),
            WindowEvent::ModifiersChanged(m) => i.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => (i.cursor, i.moved) = (Some(Vec2::new(position.x as f32, position.y as f32)), true),
            WindowEvent::CursorLeft { .. } => i.cursor = None,
            WindowEvent::MouseWheel { delta, .. } => i.scroll += match delta {
                MouseScrollDelta::LineDelta(_, y) => *y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 50.0,
            },
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let down = *state == ElementState::Pressed;
                (i.pressed, i.down) = (i.pressed || down, down);
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state.is_pressed() => {
                if let Some(k) = key_of(event, i.mods) {
                    i.keys.push(k);
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => i.keys.push(Key::Text(text.clone())),
            WindowEvent::Ime(Ime::Preedit(text, _)) => i.keys.push(Key::Preedit(text.clone())),
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_sends_the_trimmed_prompt_shift_enter_adds_a_line_and_escape_closes() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let config = Config { folder: Some("/work/api".into()), ..Config::default() };
        let mut press = |keys: Vec<Key>, shift: bool| {
            ui.begin(Vec2::new(560.0, 106.0), 1.0, 0.016);
            ui.input.mods = if shift { ModifiersState::SHIFT } else { ModifiersState::empty() };
            ui.input.keys = keys;
            let done = build(&mut ui, input, &config);
            let target = ui.access.iter().find(|a| a.key == "quick-target").map(|a| a.label.clone());
            ui.end();
            (done, target)
        };
        let enter = || vec![Key::Named(NamedKey::Enter)];
        assert_eq!(press(enter(), false).0, None, "an empty box sends nothing");
        let (done, target) = press(vec![Key::Text(" fix".into()), Key::Text(" it ".into())], false);
        assert_eq!(done, None);
        assert!(target.is_some_and(|t| t.starts_with("New agent in api, ")), "the line says where the chat starts");
        assert_eq!(press(enter(), true).0, None, "Shift+Enter adds a line");
        assert_eq!(press(vec![Key::Text("now".into()), Key::Named(NamedKey::Enter)], false).0, Some(Some("fix it \nnow".into())), "text typed with Enter in one frame goes too");
        assert_eq!(press(vec![Key::Named(NamedKey::Escape)], false).0, Some(None));
    }
}
