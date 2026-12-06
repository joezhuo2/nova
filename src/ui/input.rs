use super::{Font, Key, Rect, Src, TextItem, Ui, attrs};
use glam::Vec2;
use glyphon::cosmic_text::{BufferRef, Motion, Selection};
use glyphon::{Action, Buffer, Cursor, Edit, Editor, FontSystem, Metrics, Shaping};
use winit::keyboard::NamedKey;

const SELECTION: [f32; 4] = [0.35, 0.55, 1.0, 0.35];
const CARET: [f32; 4] = [1.0, 0.62, 0.28, 1.0];

pub struct TextInput {
    editor: Editor<'static>,
    dragging: bool,
}

pub(super) fn clipboard() -> Option<arboard::Clipboard> {
    arboard::Clipboard::new().ok()
}

impl TextInput {
    pub fn new(fonts: &mut FontSystem) -> Self {
        TextInput { editor: Editor::new(Buffer::new(fonts, Metrics::new(14.0, 18.0))), dragging: false }
    }

    pub fn buffer(&self) -> &Buffer {
        match self.editor.buffer_ref() {
            BufferRef::Owned(b) => b,
            BufferRef::Borrowed(b) => b,
            BufferRef::Arc(b) => b,
        }
    }

    pub fn text(&self) -> String {
        self.buffer().lines.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n")
    }

    pub fn lines(&self) -> usize {
        self.buffer().layout_runs().count().max(1)
    }

    pub fn set_text(&mut self, fonts: &mut FontSystem, text: &str) {
        self.editor.with_buffer_mut(|b| b.set_text(text, &attrs(Font::Text), Shaping::Advanced, None));
        let b = self.buffer();
        let end = Cursor::new(b.lines.len().saturating_sub(1), b.lines.last().map_or(0, |l| l.text().len()));
        self.editor.set_cursor(end);
        self.editor.set_selection(Selection::None);
        self.editor.shape_as_needed(fonts, false);
    }

    fn motion(&mut self, fonts: &mut FontSystem, motion: Motion, select: bool) {
        match (select, self.editor.selection()) {
            (true, Selection::None) => self.editor.set_selection(Selection::Normal(self.editor.cursor())),
            (false, _) => self.editor.set_selection(Selection::None),
            _ => {}
        }
        self.editor.action(fonts, Action::Motion(motion));
    }

    fn key(&mut self, fonts: &mut FontSystem, key: &Key, shift: bool, ctrl: bool) {
        let word = |plain, word| if ctrl { word } else { plain };
        match key {
            Key::Text(t) => self.editor.insert_string(t, None),
            Key::Named(NamedKey::Enter) => self.editor.action(fonts, Action::Enter),
            Key::Named(n @ (NamedKey::Backspace | NamedKey::Delete)) if ctrl => {
                if self.editor.selection() == Selection::None {
                    self.motion(fonts, if *n == NamedKey::Backspace { Motion::LeftWord } else { Motion::RightWord }, true);
                }
                self.editor.delete_selection();
            }
            Key::Named(NamedKey::Backspace) => self.editor.action(fonts, Action::Backspace),
            Key::Named(NamedKey::Delete) => self.editor.action(fonts, Action::Delete),
            Key::Named(NamedKey::ArrowLeft) => self.motion(fonts, word(Motion::Left, Motion::LeftWord), shift),
            Key::Named(NamedKey::ArrowRight) => self.motion(fonts, word(Motion::Right, Motion::RightWord), shift),
            Key::Named(NamedKey::ArrowUp) => self.motion(fonts, Motion::Up, shift),
            Key::Named(NamedKey::ArrowDown) => self.motion(fonts, Motion::Down, shift),
            Key::Named(NamedKey::Home) => self.motion(fonts, word(Motion::Home, Motion::BufferStart), shift),
            Key::Named(NamedKey::End) => self.motion(fonts, word(Motion::End, Motion::BufferEnd), shift),
            Key::Shortcut(c) => match c.as_str() {
                "a" => {
                    self.editor.set_selection(Selection::Normal(Cursor::new(0, 0)));
                    self.editor.action(fonts, Action::Motion(Motion::BufferEnd));
                }
                "c" | "x" => {
                    if let (Some(text), Some(mut clip)) = (self.editor.copy_selection(), clipboard()) {
                        let _ = clip.set_text(text);
                        if c == "x" {
                            self.editor.delete_selection();
                        }
                    }
                }
                "v" => {
                    if let Some(text) = clipboard().and_then(|mut clip| clip.get_text().ok()) {
                        self.editor.insert_string(&text.replace("\r\n", "\n"), None);
                    }
                }
                _ => {}
            },
            Key::Named(_) => {}
        }
    }
}

impl Ui {
    pub fn input_field(&mut self, input: usize, rect: Rect, size: f32) {
        let line = (size * super::LINE).round();
        let (shift, ctrl) = (self.input.mods.shift_key(), self.input.mods.control_key());
        let inp = &mut self.inputs[input];
        inp.editor.with_buffer_mut(|b| {
            b.set_metrics(Metrics::new(size, line));
            b.set_size(Some(rect.w), None);
        });
        for key in std::mem::take(&mut self.input.keys) {
            inp.key(&mut self.fonts, &key, shift, ctrl);
        }
        if let Some(p) = self.input.cursor {
            let (x, y) = ((p.x - rect.x) as i32, (p.y - rect.y) as i32);
            if self.input.pressed && rect.contains(p) {
                inp.dragging = true;
                let action = if self.input.double { Action::DoubleClick { x, y } } else { Action::Click { x, y } };
                inp.editor.action(&mut self.fonts, action);
            } else if inp.dragging && self.input.down && self.input.moved {
                inp.editor.action(&mut self.fonts, Action::Drag { x, y });
            }
        }
        inp.dragging &= self.input.down;
        inp.editor.shape_as_needed(&mut self.fonts, false);

        let quad = |x: f32, y: f32, w: f32, color| super::Quad {
            rect: [rect.x + x, rect.y + y, w, line],
            color,
            border: [0.0; 4],
            params: [0.0, 0.0, 0.0, 1.0],
        };
        if let Some((start, end)) = inp.editor.selection_bounds() {
            for run in inp.buffer().layout_runs() {
                self.quads.extend(run.highlight(start, end).map(|(x, w)| quad(x, run.line_top, w, SELECTION)));
            }
        }
        if let Some((x, y)) = inp.editor.cursor_position() {
            self.quads.push(quad(x as f32, y as f32, (self.scale * 1.5).round().max(1.0), CARET));
        }
        self.texts.push(TextItem { src: Src::Input(input), pos: Vec2::new(rect.x, rect.y), clip: rect, color: super::TEXT });
    }
}
