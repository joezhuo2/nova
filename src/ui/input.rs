use super::{Font, Key, Rect, Src, Ui, attrs};
use crate::privacy;
use glam::Vec2;
use glyphon::cosmic_text::{BufferRef, Motion, Selection};
use glyphon::{Action, AttrsList, Buffer, Color, Cursor, Edit, Editor, FontSystem, Metrics, Shaping};
use std::path::Path;
use winit::keyboard::NamedKey;

const BLINK_SECONDS: f32 = 0.53;
const SHAPE_BUDGET: usize = 300;
const UNDO_STEPS: usize = 200;
const COUNT_MAX: usize = 9999;

pub struct TextInput {
    pub(super) names: bool,
    touched: u32,
    editor: Editor<'static>,
    dragging: bool,
    scroll: f32,
    target: f32,
    vim: bool,
    normal: bool,
    pending: Option<char>,
    count: usize,
    pre: usize,
    most: usize,
    reg: (String, bool),
    visual: Option<(Cursor, bool)>,
    /// The text an input method is still composing, from its start to its end.
    marked: Option<(Cursor, Cursor)>,
    file: Option<String>,
    font: Font,
    light: bool,
    undo: Vec<(String, Cursor)>,
    redo: Vec<(String, Cursor)>,
    // what the last edit was, so a typed run undoes as one step: 1 a character, 2 a space, 3 a deletion, 4 anything else
    group: u8,
}

pub(super) fn clipboard() -> Option<arboard::Clipboard> {
    if cfg!(test) { None } else { arboard::Clipboard::new().ok() }
}

pub fn path_text(path: &Path) -> String {
    let p = path.to_string_lossy();
    if p.contains(char::is_whitespace) { format!("\"{p}\" ") } else { format!("{p} ") }
}

pub(super) fn pasted() -> Option<String> {
    let mut clip = clipboard()?;
    if let Ok(text) = clip.get_text() {
        return Some(text.replace("\r\n", "\n"));
    }
    if let Ok(files) = clip.get().file_list() {
        return Some(files.iter().map(|f| path_text(f)).collect());
    }
    let shot = clip.get_image().ok()?;
    let path = crate::config::scratch_dir().ok()?.join("paste.png");
    image::save_buffer(&path, &shot.bytes, shot.width as u32, shot.height as u32, image::ExtendedColorType::Rgba8).ok()?;
    Some(path_text(&path))
}

impl TextInput {
    pub fn new(fonts: &mut FontSystem) -> Self {
        TextInput { names: false, touched: 0, editor: Editor::new(Buffer::new(fonts, Metrics::new(14.0, 18.0))), dragging: false, scroll: 0.0, target: 0.0, vim: false, normal: false, pending: None, count: 0, pre: 0, most: 0, reg: (String::new(), false), visual: None, marked: None, file: None, font: Font::Text, light: false, undo: Vec::new(), redo: Vec::new(), group: 0 }
    }

    pub fn scroll(&self) -> f32 {
        self.scroll.round()
    }

    pub fn jump(&mut self, y: f32) {
        (self.scroll, self.target) = (y, y);
    }

    pub fn set_file(&mut self, text: &str, syntax: &str, keep: bool) {
        let at = self.editor.cursor();
        self.editor.with_buffer_mut(|b| b.set_text(text, &attrs(Font::Mono), Shaping::Advanced, None));
        (self.file, self.font, self.marked) = (Some(syntax.into()), Font::Mono, None);
        if !keep {
            self.forget();
        }
        let lines = &self.buffer().lines;
        let line = if keep { at.line.min(lines.len().saturating_sub(1)) } else { 0 };
        let t = lines.get(line).map_or("", |l| l.text());
        let index = if keep { (0..=at.index.min(t.len())).rev().find(|i| t.is_char_boundary(*i)).unwrap_or(0) } else { 0 };
        self.editor.set_cursor(Cursor::new(line, index));
        self.editor.set_selection(Selection::None);
        if !keep {
            (self.scroll, self.target) = (0.0, 0.0);
        }
    }

    // shortcut: a line the caret jumps to before its turn is laid out without colours until it is edited; colour it on the jump if that shows
    // a file's lines get their colours at most `SHAPE_BUDGET` a frame, so a long file shows at once
    fn shape(&mut self, fonts: &mut FontSystem) {
        let Some(syntax) = &self.file else { return self.editor.shape_as_needed(fonts, false) };
        let todo = self.editor.with_buffer_mut(|b| {
            let todo: Vec<usize> = (0..b.lines.len()).filter(|&i| b.lines[i].layout_opt().is_none()).take(SHAPE_BUDGET + 1).collect();
            for &i in &todo {
                let line = &mut b.lines[i];
                if line.shape_opt().is_some() {
                    continue;
                }
                let plain = attrs(Font::Mono);
                let mut list = AttrsList::new(&plain);
                let mut at = 0;
                for (end, tone) in super::syntax::spans(line.text(), syntax) {
                    if let Some(c) = tone.color().map(|c| if self.light { super::tint::text(c) } else { c }) {
                        list.add_span(at..end, &plain.clone().color(Color::rgba(c[0], c[1], c[2], c[3])));
                    }
                    at = end;
                }
                line.set_attrs_list(list);
            }
            if todo.len() > SHAPE_BUDGET {
                todo.iter().take(SHAPE_BUDGET).for_each(|&i| _ = b.line_layout(fonts, i));
            }
            todo.len()
        });
        if todo <= SHAPE_BUDGET {
            self.editor.shape_as_needed(fonts, false);
        }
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

    pub fn at_end(&self) -> bool {
        let (b, c) = (self.buffer(), self.editor.cursor());
        self.editor.selection() == Selection::None && c.line + 1 >= b.lines.len() && c.index >= b.lines.last().map_or(0, |l| l.text().len())
    }

    pub fn lines(&self) -> usize {
        self.buffer().layout_runs().count().max(1)
    }

    pub fn around_caret(&self) -> (Option<char>, Option<char>) {
        let (at, lines) = (self.editor.cursor(), &self.buffer().lines);
        let line = lines.get(at.line).map_or("", |l| l.text());
        let (head, tail) = line.split_at(at.index.min(line.len()));
        (head.chars().next_back().or((at.line > 0).then_some('\n')), tail.chars().next().or((at.line + 1 < lines.len()).then_some('\n')))
    }

    pub(super) fn selected(&self) -> bool {
        self.editor.copy_selection().is_some_and(|t| !t.is_empty())
    }

    pub(super) fn deselect(&mut self) {
        self.editor.set_selection(Selection::None);
    }

    pub fn set_text(&mut self, fonts: &mut FontSystem, text: &str, font: Font) {
        self.editor.with_buffer_mut(|b| b.set_text(text, &attrs(font), Shaping::Advanced, None));
        (self.file, self.font, self.visual, self.marked, self.most, self.touched) = (None, font, None, None, 0, 0);
        self.forget();
        let b = self.buffer();
        let end = Cursor::new(b.lines.len().saturating_sub(1), b.lines.last().map_or(0, |l| l.text().len()));
        self.editor.set_cursor(end);
        self.editor.set_selection(Selection::None);
        self.editor.shape_as_needed(fonts, false);
    }

    fn forget(&mut self) {
        (self.undo, self.redo, self.group) = (Vec::new(), Vec::new(), 0);
    }

    fn snapshot(&self) -> (String, Cursor) {
        (self.text(), self.editor.cursor())
    }

    fn remember(&mut self, before: (String, Cursor)) {
        if self.undo.len() == UNDO_STEPS {
            self.undo.remove(0);
        }
        self.undo.push(before);
        self.redo.clear();
    }

    fn step(&mut self, back: bool) {
        let Some((text, at)) = (if back { &mut self.undo } else { &mut self.redo }).pop() else { return };
        let now = self.snapshot();
        (if back { &mut self.redo } else { &mut self.undo }).push(now);
        let font = attrs(self.font);
        self.editor.with_buffer_mut(|b| b.set_text(&text, &font, Shaping::Advanced, None));
        self.editor.set_cursor(at);
        self.editor.set_selection(Selection::None);
        (self.group, self.marked, self.visual) = (0, None, None);
    }

    pub fn replace(&mut self, fonts: &mut FontSystem, text: &str) {
        let (before, kept) = (self.snapshot(), std::mem::take(&mut self.undo));
        self.set_text(fonts, text, self.font);
        self.undo = kept;
        if before.0 != text {
            self.remember(before);
        }
    }

    fn motion(&mut self, fonts: &mut FontSystem, motion: Motion, select: bool) {
        match (select, self.editor.selection()) {
            (true, Selection::None) => self.editor.set_selection(Selection::Normal(self.editor.cursor())),
            (false, _) => self.editor.set_selection(Selection::None),
            _ => {}
        }
        self.editor.action(fonts, Action::Motion(motion));
    }

    fn unmark(&mut self) {
        if let Some((from, to)) = self.marked.take() {
            self.editor.set_selection(Selection::Normal(from));
            self.editor.set_cursor(to);
            self.editor.delete_selection();
        }
    }

    /// Where the word after the caret starts, as Vim's `w` counts it.
    fn next_word(&self) -> Cursor {
        let c = self.editor.cursor();
        let lines = &self.buffer().lines;
        let text = lines.get(c.line).map_or("", |l| l.text());
        let rest = &text[c.index.min(text.len())..];
        let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let gap = rest[word..].find(|ch: char| !ch.is_whitespace()).unwrap_or(rest.len() - word);
        if word + gap == rest.len() && c.line + 1 < lines.len() { Cursor::new(c.line + 1, 0) } else { Cursor::new(c.line, c.index + word + gap) }
    }

    fn line_len(&self, line: usize) -> usize {
        self.buffer().lines.get(line).map_or(0, |l| l.text().len())
    }

    fn after(&self, c: Cursor) -> Cursor {
        let t = self.buffer().lines.get(c.line).map_or("", |l| l.text());
        t.get(c.index..).and_then(|r| r.chars().next()).map_or(c, |ch| Cursor::new(c.line, c.index + ch.len_utf8()))
    }

    fn keep(&mut self, text: String, line: bool, append: bool) {
        match (text.is_empty() && !line, append) {
            (true, _) => {}
            (false, true) => self.reg.0.push_str(&text),
            (false, false) => self.reg = (text, line),
        }
    }

    fn to_line(&mut self, fonts: &mut FontSystem, line: usize) {
        let line = line.min(self.buffer().lines.len().saturating_sub(1));
        self.editor.set_cursor(Cursor::new(line, 0));
        self.editor.action(fonts, Action::Motion(Motion::SoftHome));
    }

    fn go(&mut self, fonts: &mut FontSystem, c: char, n: usize, counted: bool) -> bool {
        let m = match c {
            'h' => Motion::Left,
            'l' => Motion::Right,
            'j' => Motion::Down,
            'k' => Motion::Up,
            'e' => {
                for m in [Motion::Right, Motion::RightWord, Motion::Left].repeat(n) {
                    self.editor.action(fonts, Action::Motion(m));
                }
                return true;
            }
            'b' => Motion::LeftWord,
            '0' => Motion::Home,
            '^' => Motion::SoftHome,
            '$' => Motion::End,
            'G' if counted => {
                self.to_line(fonts, n - 1);
                return true;
            }
            'G' => Motion::BufferEnd,
            'w' => {
                for _ in 0..n {
                    let to = self.next_word();
                    self.editor.set_cursor(to);
                }
                return true;
            }
            _ => return false,
        };
        (0..n).for_each(|_| self.editor.action(fonts, Action::Motion(m)));
        true
    }

    fn span(&mut self, a: Cursor, b: Cursor, op: char) {
        self.editor.set_selection(Selection::Normal(a));
        self.editor.set_cursor(b);
        let text = self.editor.copy_selection().unwrap_or_default();
        self.keep(text, false, false);
        if op == 'y' {
            self.editor.set_selection(Selection::None);
            self.editor.set_cursor(a);
        } else {
            self.editor.delete_selection();
            self.normal = op != 'c';
        }
    }

    fn linewise(&mut self, fonts: &mut FontSystem, op: char, first: usize, last: usize) {
        let all = self.buffer().lines.len();
        let last = last.min(all.saturating_sub(1));
        let text = (first..=last).map(|i| self.buffer().lines[i].text()).collect::<Vec<_>>().join("\n");
        self.keep(text, true, false);
        let end = |s: &Self, i: usize| Cursor::new(i, s.line_len(i));
        let (from, to) = match op {
            'y' => return,
            'c' => (Cursor::new(first, 0), end(self, last)),
            _ if last + 1 < all => (Cursor::new(first, 0), Cursor::new(last + 1, 0)),
            _ if first > 0 => (end(self, first - 1), end(self, last)),
            _ => (Cursor::new(0, 0), end(self, last)),
        };
        self.editor.set_selection(Selection::Normal(from));
        self.editor.set_cursor(to);
        self.editor.delete_selection();
        if op == 'c' {
            self.normal = false;
        } else {
            let line = self.editor.cursor().line;
            self.to_line(fonts, line);
        }
    }

    fn operate(&mut self, fonts: &mut FontSystem, op: char, m: char, n: usize, counted: bool) {
        let from = self.editor.cursor();
        let m = if op == 'c' && m == 'w' { 'e' } else { m };
        if m == 'w' {
            for k in 0..n {
                let (c, to) = (self.editor.cursor(), self.next_word());
                self.editor.set_cursor(if to.line != c.line && k + 1 == n { Cursor::new(c.line, self.line_len(c.line)) } else { to });
            }
        } else if !self.go(fonts, m, n, counted) {
            return;
        }
        let to = self.editor.cursor();
        if matches!(m, 'j' | 'k' | 'G') {
            self.editor.set_cursor(from);
            return self.linewise(fonts, op, from.line.min(to.line), from.line.max(to.line));
        }
        let (a, b) = if (to.line, to.index) < (from.line, from.index) { (to, from) } else { (from, to) };
        let b = if m == 'e' { self.after(b) } else { b };
        self.span(a, b, op);
    }

    fn put(&mut self, fonts: &mut FontSystem, after: bool, n: usize) {
        let (text, line) = self.reg.clone();
        let c = self.editor.cursor();
        self.editor.set_selection(Selection::None);
        if line {
            let body = vec![text.as_str(); n].join("\n");
            let (at, text, to) = if after { (Cursor::new(c.line, self.line_len(c.line)), format!("\n{body}"), c.line + 1) } else { (Cursor::new(c.line, 0), format!("{body}\n"), c.line) };
            self.editor.set_cursor(at);
            self.editor.insert_string(&text, None);
            self.to_line(fonts, to);
        } else if !text.is_empty() {
            if after && c.index < self.line_len(c.line) {
                self.editor.action(fonts, Action::Motion(Motion::Right));
            }
            self.editor.insert_string(&text.repeat(n), None);
            self.editor.action(fonts, Action::Motion(Motion::Left));
        }
    }

    fn show_visual(&mut self) {
        let sel = match self.visual {
            None => Selection::None,
            Some((a, true)) => Selection::Line(a),
            Some((a, false)) => {
                let c = self.editor.cursor();
                Selection::Normal(if (c.line, c.index) < (a.line, a.index) { self.after(a) } else { a })
            }
        };
        self.editor.set_selection(sel);
    }

    fn visual_key(&mut self, fonts: &mut FontSystem, c: char, pending: Option<char>, n: usize, counted: bool) {
        let Some((anchor, line)) = self.visual else { return };
        if self.buffer().lines.get(anchor.line).is_none_or(|l| !l.text().is_char_boundary(anchor.index)) {
            self.visual = None;
            return self.show_visual();
        }
        match (pending, c) {
            (Some('g'), 'g') => self.to_line(fonts, if counted { n - 1 } else { 0 }),
            (None, 'g') => (self.pending, self.pre) = (Some('g'), if counted { n } else { 0 }),
            (None, 'v' | 'V') if (c == 'V') == line => self.visual = None,
            (None, 'v' | 'V') => self.visual = Some((anchor, c == 'V')),
            (None, 'd' | 'x' | 'y' | 'c') => {
                let op = if c == 'x' { 'd' } else { c };
                let at = self.editor.cursor();
                let (a, b) = if (at.line, at.index) < (anchor.line, anchor.index) { (at, anchor) } else { (anchor, at) };
                self.visual = None;
                if line {
                    self.editor.set_cursor(Cursor::new(a.line, 0));
                    self.linewise(fonts, op, a.line, b.line);
                } else {
                    let end = if b.index < self.line_len(b.line) { self.after(b) } else if b.line + 1 < self.buffer().lines.len() { Cursor::new(b.line + 1, 0) } else { b };
                    self.span(a, end, op);
                }
            }
            (None, m) => _ = self.go(fonts, m, n, counted),
            _ => {}
        }
        self.show_visual();
    }

    // shortcut: one unnamed register per field, with no named registers, text objects or dot repeat; add them if Vim users ask
    fn command(&mut self, fonts: &mut FontSystem, c: char) {
        if let Some(d) = c.to_digit(10).filter(|d| *d > 0 || self.count > 0) {
            self.count = (self.count * 10 + d as usize).min(COUNT_MAX);
            return;
        }
        let pending = self.pending.take();
        let (n, counted) = (self.pre.max(1) * self.count.max(1), self.pre > 0 || self.count > 0);
        (self.pre, self.count) = (0, 0);
        if self.visual.is_some() {
            return self.visual_key(fonts, c, pending, n, counted);
        }
        let mut insert = |s: &mut Self, to: Option<Motion>| {
            to.into_iter().for_each(|m| s.motion(fonts, m, false));
            s.normal = false;
        };
        let at = self.editor.cursor();
        match (pending, c) {
            (None, 'i') => insert(self, None),
            (None, 'a') => insert(self, Some(Motion::Right)),
            (None, 'I') => insert(self, Some(Motion::SoftHome)),
            (None, 'A') => insert(self, Some(Motion::End)),
            (None, 'o') => {
                insert(self, Some(Motion::End));
                self.editor.action(fonts, Action::Enter);
            }
            (None, 'O') => {
                insert(self, Some(Motion::Home));
                self.editor.action(fonts, Action::Enter);
                self.motion(fonts, Motion::Up, false);
            }
            (None, 'v' | 'V') => {
                self.visual = Some((at, c == 'V'));
                self.show_visual();
            }
            (Some('g'), 'g') => {
                self.editor.set_selection(Selection::None);
                if counted { self.to_line(fonts, n - 1) } else { self.editor.action(fonts, Action::Motion(Motion::BufferStart)) }
            }
            (None, 'x') => {
                self.editor.set_selection(Selection::None);
                for k in 0..n {
                    let c = self.editor.cursor();
                    if c.index >= self.line_len(c.line) {
                        break;
                    }
                    self.motion(fonts, Motion::Right, true);
                    let text = self.editor.copy_selection().unwrap_or_default();
                    self.editor.delete_selection();
                    self.keep(text, false, k > 0);
                }
            }
            (None, 'D') => self.operate(fonts, 'd', '$', 1, false),
            (None, 'C') => self.operate(fonts, 'c', '$', 1, false),
            (None, 'Y') => self.linewise(fonts, 'y', at.line, at.line + n - 1),
            (None, 'p' | 'P') => self.put(fonts, c == 'p', n),
            (Some(op @ ('d' | 'c' | 'y')), same) if same == op => self.linewise(fonts, op, at.line, at.line + n - 1),
            (Some(op @ ('d' | 'c' | 'y')), m) => self.operate(fonts, op, m, n, counted),
            (None, 'd' | 'c' | 'y' | 'g') => (self.pending, self.pre) = (Some(c), if counted { n } else { 0 }),
            (None, m) => {
                self.editor.set_selection(Selection::None);
                self.go(fonts, m, n, counted);
            }
            _ => {}
        }
    }

    fn key(&mut self, fonts: &mut FontSystem, key: &Key, shift: bool, ctrl: bool) {
        let normal = self.vim && self.normal && self.marked.is_none();
        let kind = match key {
            Key::Shortcut(c) if c == "Ctrl+Z" => return self.step(true),
            Key::Shortcut(c) if c == "Ctrl+Y" || c == "Ctrl+Shift+Z" || (c == "Ctrl+R" && normal) => return self.step(false),
            Key::Text(t) if normal && t == "u" => return self.step(true),
            Key::Text(t) if !normal && t.chars().count() == 1 => if t.chars().all(char::is_whitespace) { 2 } else { 1 },
            Key::Named(NamedKey::Backspace | NamedKey::Delete) => 3,
            Key::Text(_) | Key::Named(NamedKey::Enter) => 4,
            Key::Shortcut(c) if c == "Ctrl+X" || c == "Ctrl+V" => 4,
            _ => 0,
        };
        let edits = kind >= 3 && !matches!(key, Key::Text(_));
        if (matches!(key, Key::Text(_)) && !normal) || (edits && self.editor.selection() == Selection::None) {
            self.unmark();
        }
        let before = (kind != 0 && (kind != self.group || kind == 4) && !(self.group == 2 && kind == 1)).then(|| self.snapshot());
        self.act(fonts, key, shift, ctrl);
        if edits {
            self.marked = None;
        }
        if edits || (matches!(key, Key::Text(_)) && !normal) {
            self.visual = None;
        }
        if self.most > 0 && self.marked.is_none() {
            self.trim();
        }
        match before {
            Some(b) if b.0 != self.text() => {
                self.remember(b);
                self.group = kind;
            }
            Some(_) => self.group = 0,
            None if !matches!(key, Key::Preedit(_)) => self.group = kind,
            None => {}
        }
    }

    pub(super) fn limit(&mut self, most: usize) {
        self.most = most;
    }

    fn trim(&mut self) {
        let (text, c) = self.snapshot();
        let over = text.chars().count().saturating_sub(self.most);
        let at = text.split('\n').take(c.line).map(|l| l.len() + 1).sum::<usize>() + c.index;
        let (Some(head), Some(tail)) = (text.get(..at), text.get(at..)) else { return };
        let Some((cut, _)) = over.checked_sub(1).and_then(|n| head.char_indices().rev().nth(n)) else { return };
        let (kept, font) = (&head[..cut], attrs(self.font));
        self.editor.with_buffer_mut(|b| b.set_text(&format!("{kept}{tail}"), &font, Shaping::Advanced, None));
        self.editor.set_cursor(Cursor::new(kept.matches('\n').count(), cut - kept.rfind('\n').map_or(0, |i| i + 1)));
        self.editor.set_selection(Selection::None);
    }

    fn act(&mut self, fonts: &mut FontSystem, key: &Key, shift: bool, ctrl: bool) {
        let word = |plain, word| if ctrl { word } else { plain };
        match key {
            Key::Text(t) if self.vim && self.normal && self.marked.is_none() && t.chars().count() == 1 => self.command(fonts, t.chars().next().unwrap_or(' ')),
            Key::Text(t) => {
                self.unmark();
                self.editor.insert_string(t, None);
            }
            Key::Preedit(t) => {
                self.unmark();
                if t.is_empty() {
                    return;
                }
                if self.editor.selection() != Selection::None {
                    let before = self.snapshot();
                    if self.editor.delete_selection() {
                        self.remember(before);
                        self.group = 0;
                    }
                }
                let from = self.editor.cursor();
                self.editor.insert_string(t, None);
                self.marked = Some((from, self.editor.cursor()));
            }
            Key::Named(NamedKey::Enter) => {
                let c = self.editor.cursor();
                let line = self.buffer().lines.get(c.line).map_or(String::new(), |l| l.text().to_string());
                let indent = line.len() - line.trim_start().len();
                let bullet = line[indent..].get(..2).filter(|b| matches!(*b, "- " | "* ") && c.index >= indent + 2);
                match bullet {
                    Some(_) if line.len() == indent + 2 => {
                        self.editor.set_selection(Selection::Normal(Cursor::new(c.line, 0)));
                        self.editor.delete_selection();
                    }
                    Some(b) => self.editor.insert_string(&format!("\n{}{b}", &line[..indent]), None),
                    None => self.editor.action(fonts, Action::Enter),
                }
            }
            Key::Named(n @ (NamedKey::Backspace | NamedKey::Delete)) if ctrl => {
                if self.editor.selection() == Selection::None {
                    self.motion(fonts, if *n == NamedKey::Backspace { Motion::LeftWord } else { Motion::RightWord }, true);
                }
                self.editor.delete_selection();
            }
            Key::Named(NamedKey::Backspace) => {
                let c = self.editor.cursor();
                let line = self.buffer().lines.get(c.line).map_or("", |l| l.text());
                let chip = super::draft::tokens(line).into_iter().find(|t| t.1 == c.index).filter(|_| self.editor.selection() == Selection::None);
                match chip {
                    Some((from, _)) => {
                        self.editor.set_selection(Selection::Normal(Cursor::new(c.line, from)));
                        self.editor.delete_selection();
                    }
                    None => self.editor.action(fonts, Action::Backspace),
                }
            }
            Key::Named(NamedKey::Delete) => self.editor.action(fonts, Action::Delete),
            Key::Named(NamedKey::ArrowLeft) => self.motion(fonts, word(Motion::Left, Motion::LeftWord), shift),
            Key::Named(NamedKey::ArrowRight) => self.motion(fonts, word(Motion::Right, Motion::RightWord), shift),
            Key::Named(n @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
                let (step, edge) = if *n == NamedKey::ArrowUp { (Motion::Up, Motion::BufferStart) } else { (Motion::Down, Motion::BufferEnd) };
                let at = |e: &Editor| (e.cursor().line, e.cursor().index);
                let before = at(&self.editor);
                self.motion(fonts, step, shift);
                if at(&self.editor) == before {
                    self.motion(fonts, edge, shift);
                }
            }
            Key::Named(NamedKey::Home) => self.motion(fonts, word(Motion::Home, Motion::BufferStart), shift),
            Key::Named(NamedKey::End) => self.motion(fonts, word(Motion::End, Motion::BufferEnd), shift),
            Key::Shortcut(c) => match c.as_str() {
                "Ctrl+A" => {
                    self.editor.set_selection(Selection::Normal(Cursor::new(0, 0)));
                    self.editor.action(fonts, Action::Motion(Motion::BufferEnd));
                }
                "Ctrl+C" | "Ctrl+X" => {
                    if let (Some(text), Some(mut clip)) = (self.editor.copy_selection(), clipboard()) {
                        let _ = clip.set_text(text);
                        if c == "Ctrl+X" {
                            self.editor.delete_selection();
                        }
                    }
                }
                "Ctrl+V" => {
                    if let Some(text) = pasted() {
                        self.editor.insert_string(&text, None);
                    }
                }
                _ => {}
            },
            Key::Named(_) => {}
        }
    }
}

impl Ui {
    /// Turns Vim keys on or off for a field; true when Esc was taken to leave insert mode.
    pub fn vim_escape(&mut self, input: usize, on: bool) -> bool {
        let inp = &mut self.inputs[input];
        (inp.vim, inp.normal) = (on, inp.normal && on);
        let esc = self.input.keys.iter().position(|k| *k == Key::Named(NamedKey::Escape)).filter(|_| on && (!inp.normal || inp.visual.is_some()));
        if let Some(i) = esc {
            self.input.keys.remove(i);
            if inp.visual.take().is_some() {
                inp.editor.set_selection(Selection::None);
            }
            (inp.normal, inp.pending, inp.count, inp.pre) = (true, None, 0, 0);
            self.typed_at = self.time;
        }
        esc.is_some()
    }

    pub fn edit_input(&mut self, input: usize, text: &str) {
        self.inputs[input].replace(&mut self.fonts, text);
        self.typed_at = self.time;
    }

    pub fn type_ahead(&mut self, input: usize) {
        let Some(enter) = self.input.keys.iter().position(|k| *k == Key::Named(NamedKey::Enter)) else { return };
        let (typed, kept): (Vec<Key>, Vec<Key>) = self.input.keys.drain(..enter).partition(|k| matches!(k, Key::Text(_)) || *k == Key::Shortcut("Ctrl+V".into()));
        self.input.keys.splice(0..0, kept);
        let (shift, ctrl) = (self.input.mods.shift_key(), self.input.mods.control_key());
        for key in &typed {
            self.inputs[input].key(&mut self.fonts, key, shift, ctrl);
            self.inputs[input].touched = privacy::turns();
        }
        if !typed.is_empty() {
            self.typed_at = self.time;
        }
    }

    pub fn can_undo(&self, input: usize) -> bool {
        !self.inputs[input].undo.is_empty()
    }

    pub fn can_redo(&self, input: usize) -> bool {
        !self.inputs[input].redo.is_empty()
    }

    pub fn vim_normal(&self, input: usize) -> bool {
        self.inputs[input].vim && self.inputs[input].normal
    }

    pub fn input_field(&mut self, input: usize, rect: Rect, size: f32) {
        self.field(input, rect, size, true);
    }

    pub fn field(&mut self, input: usize, rect: Rect, size: f32, caret: bool) {
        let line = (size * super::LINE).round();
        let (shift, ctrl) = (self.input.mods.shift_key(), self.input.mods.control_key());
        let light = self.lit();
        let still = self.input.keys.is_empty() && !self.input.pressed;
        let starred = self.starred(input).filter(|kept| still && !kept.contains('\n'));
        let stood = starred.map(|kept| {
            let i = &self.inputs[input];
            let (before, font) = (i.text().get(..i.editor.cursor().index).map_or(0, |t| t.chars().count()), i.font);
            self.measure(&kept.chars().take(before).collect::<String>(), size, font)
        }).filter(|x| *x <= rect.w);
        let inp = &mut self.inputs[input];
        let turned = std::mem::replace(&mut inp.light, light) != light && inp.file.is_some();
        inp.editor.with_buffer_mut(|b| {
            if turned {
                b.lines.iter_mut().for_each(|l| l.reset_shaping());
            }
            b.set_metrics(Metrics::new(size, line));
            b.set_size(Some(rect.w), None);
        });
        let typed = !self.input.keys.is_empty();
        if typed || (self.input.pressed && self.input.cursor.is_some_and(|p| rect.contains(p))) {
            self.typed_at = self.time;
        }
        for key in std::mem::take(&mut self.input.keys) {
            self.spare_tab |= key == Key::Named(NamedKey::Tab);
            inp.key(&mut self.fonts, &key, shift, ctrl);
            inp.touched = privacy::turns();
        }
        let hovered = self.input.cursor.is_some_and(|p| rect.contains(p));
        if let Some(p) = self.input.cursor {
            let (x, y) = ((p.x - rect.x) as i32, (p.y - rect.y + inp.scroll) as i32);
            if self.input.pressed && rect.contains(p) {
                (inp.dragging, inp.group, inp.touched) = (true, 0, privacy::turns());
                let action = if self.input.double { Action::DoubleClick { x, y } } else { Action::Click { x, y } };
                inp.editor.action(&mut self.fonts, action);
            } else if inp.dragging && self.input.down && self.input.moved {
                inp.editor.action(&mut self.fonts, Action::Drag { x, y });
            }
        }
        inp.dragging &= self.input.down;
        inp.shape(&mut self.fonts);
        if hovered {
            inp.target = super::wheeled(inp.scroll, inp.target, -std::mem::take(&mut self.input.scroll) * line * 2.0);
        }
        let over = (inp.buffer().layout_runs().count() as f32 * line - rect.h).max(0.0);
        inp.target = inp.target.clamp(0.0, over).round();
        super::ease(&mut inp.scroll, inp.target, super::SCROLL_RATE, if self.reduced { 1.0 } else { self.dt });
        if let Some((_, y)) = inp.editor.cursor_position().filter(|_| typed || inp.dragging) {
            let y = y as f32;
            inp.target = inp.scroll.clamp(y + line - rect.h, y.max(y + line - rect.h)).clamp(0.0, over).round();
            inp.scroll = inp.target;
        }
        if (inp.target - inp.scroll).abs() < 0.5 {
            inp.scroll = inp.target;
        }
        let scroll = inp.scroll.round();

        let quad = |x: f32, y: f32, w: f32, color| {
            let r = Rect::new(rect.x + x, rect.y + y - scroll, w, line).intersect(&rect);
            (r.h > 0.0).then_some(super::Quad { rect: [r.x, r.y, r.w, r.h], color, border: [0.0; 4], params: [0.0, 0.0, 0.0, 1.0], extra: [0.0; 4] })
        };
        if let Some((start, end)) = inp.editor.selection_bounds() {
            for run in inp.buffer().layout_runs().filter(|r| (start.line..=end.line).contains(&r.line_i)) {
                self.quads.extend(run.highlight(start, end).filter_map(|(x, w)| quad(x, run.line_top, w, super::MARKED)));
            }
        }
        let mut found = (usize::MAX, Vec::new());
        for run in inp.buffer().layout_runs().filter(|_| inp.file.is_none()) {
            if found.0 != run.line_i {
                found = (run.line_i, super::draft::tokens(run.text).into_iter().collect());
            }
            for &(s, e) in &found.1 {
                self.quads.extend(run.highlight(Cursor::new(run.line_i, s), Cursor::new(run.line_i, e)).filter_map(|(x, w)| quad(x, run.line_top, w, super::TOKEN)));
            }
        }
        if let Some((from, to)) = inp.marked {
            let under = (self.scale * 1.0).round().max(1.0);
            for run in inp.buffer().layout_runs().filter(|r| (from.line..=to.line).contains(&r.line_i)) {
                let marks = run.highlight(from, to).map(|(x, w)| Rect::new(rect.x + x, rect.y + run.line_top - scroll + line - under * 2.0, w, under).intersect(&rect));
                self.quads.extend(marks.filter(|r| r.h > 0.0).map(|r| super::Quad { rect: [r.x, r.y, r.w, r.h], color: super::CARET, border: [0.0; 4], params: [0.0, 0.0, 0.0, 1.0], extra: [0.0; 4] }));
            }
        }
        let block = inp.vim && inp.normal;
        if let Some((x, y)) = inp.editor.cursor_position().filter(|_| caret) {
            let x = stood.map_or(x, |s| s.round() as i32);
            self.writing |= inp.buffer().lines.iter().any(|l| !l.text().is_empty());
            self.caret = Some(Rect::new(rect.x + x as f32, rect.y + y as f32 - scroll, 1.0, line));
            let (w, color) = if block { ((size * 0.55).round(), super::veil(super::CARET, 0.45)) } else { (self.caret_w(), super::CARET) };
            if self.typing.is_none() && (block || self.caret_lit()) {
                self.quads.extend(quad(x as f32, y as f32, w, color));
            }
        }
        self.scroll_cue(scroll, over + rect.h, rect);
        let color = self.faded(super::TEXT);
        let src = self.input_src(input, rect.w);
        self.push_text(src, Vec2::new(rect.x, rect.y - scroll), rect, color);
    }

    fn caret_w(&self) -> f32 {
        (self.scale * 1.5).round().max(1.0)
    }

    pub fn caret_room(&self) -> f32 {
        self.caret_w() + self.px(2.0)
    }

    pub fn caret_lit(&self) -> bool {
        self.reduced || ((self.time - self.typed_at) / BLINK_SECONDS) as u32 % 2 == 0
    }

    pub fn input_text(&mut self, input: usize, rect: Rect, size: f32) {
        let color = self.faded(super::DIM);
        self.inputs[input].editor.with_buffer_mut(|b| {
            b.set_metrics(Metrics::new(size, (size * super::LINE).round()));
            b.set_size(Some(rect.w), None);
        });
        self.inputs[input].shape(&mut self.fonts);
        let scroll = self.inputs[input].scroll.round();
        let src = self.input_src(input, rect.w);
        self.push_text(src, Vec2::new(rect.x, rect.y - scroll), rect, color);
    }

    pub fn spoken(&self, input: usize) -> String {
        self.starred(input).unwrap_or_else(|| self.inputs[input].text())
    }

    fn starred(&self, input: usize) -> Option<String> {
        let i = &self.inputs[input];
        if !privacy::on() || i.file.is_some() || i.touched == privacy::turns() {
            return None;
        }
        let text = i.text();
        let kept = if i.names { "*".repeat(text.chars().count()) } else { privacy::held(&text).into_owned() };
        (kept != text).then_some(kept)
    }

    fn input_src(&mut self, input: usize, w: f32) -> Src {
        let Some(kept) = self.starred(input) else { return Src::Input(input) };
        let i = &self.inputs[input];
        let (size, font) = (i.buffer().metrics().font_size, i.font);
        Src::Label(self.cached_as(&kept, size, font, w).0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_quoted_only_when_they_hold_spaces() {
        assert_eq!(path_text(Path::new("C:\\clips\\a.mp4")), "C:\\clips\\a.mp4 ");
        assert_eq!(path_text(Path::new("C:\\my clips\\a.png")), "\"C:\\my clips\\a.png\" ");
    }

    #[test]
    fn a_full_field_refuses_new_letters_and_keeps_its_end() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        ui.set_input(input, "héad\ntail");
        let Ui { inputs, fonts, .. } = &mut ui;
        let field = &mut inputs[input];
        field.limit(11);
        field.editor.set_cursor(Cursor::new(0, 3));
        for text in ["x", "yz\nlong", "q"] {
            field.key(fonts, &Key::Text(text.into()), false, false);
        }
        assert_eq!(field.text(), "héxyad\ntail");
        assert_eq!(field.editor.cursor().index, 5);
        field.key(fonts, &Key::Shortcut("Ctrl+Z".into()), false, false);
        assert_eq!(field.text(), "héxad\ntail");
    }

    #[test]
    fn typed_text_is_starred_when_the_mask_turns_on_until_a_key_or_a_click() {
        let mut ui = Ui::new();
        let (name, note) = (ui.new_input(), ui.new_input());
        ui.inputs[name].names = true;
        let mut draw = |keys: &[&str], click: bool| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = keys.iter().map(|k| Key::Text((*k).into())).collect();
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(5.0, 5.0)), click);
            ui.input_field(name, Rect::new(0.0, 0.0, 300.0, 20.0), 14.0);
            ui.input_text(note, Rect::new(0.0, 40.0, 300.0, 20.0), 14.0);
            (ui.drawn()[0].clone(), ui.spoken(name), ui.inputs[name].text())
        };
        let all = |t: &str| (t.to_string(), t.to_string(), t.to_string());
        let hid = ("*".repeat(9), "*".repeat(9), "Layoffs 5".to_string());
        assert_eq!(draw(&["Layoffs 5"], false), all("Layoffs 5"));
        privacy::set(privacy::ALWAYS, None);
        assert_eq!(draw(&[], false), hid);
        assert_eq!(draw(&["!"], false), all("Layoffs 5!"), "a key shows it, with nothing lost");
        privacy::set("off", None);
        assert_eq!(draw(&[], false), all("Layoffs 5!"));
        privacy::set(privacy::ALWAYS, None);
        assert_eq!(draw(&[], false).0, "*".repeat(10), "each time it turns on");
        assert_eq!(draw(&[], true), all("Layoffs 5!"), "a click shows it too");
        privacy::set("off", None);
    }

    #[test]
    fn enter_continues_a_bullet_and_long_text_scrolls_to_the_caret() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let rect = Rect::new(0.0, 0.0, 300.0, 60.0);
        let press = |ui: &mut Ui, keys: Vec<Key>| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = keys;
            ui.input_field(input, rect, 14.0);
            ui.inputs[input].text()
        };
        let enter = || vec![Key::Named(NamedKey::Enter)];
        assert_eq!(press(&mut ui, vec![Key::Text("  - one".into()), Key::Named(NamedKey::Enter), Key::Text("two".into())]), "  - one\n  - two");
        assert_eq!(press(&mut ui, enter()), "  - one\n  - two\n  - ");
        assert_eq!(press(&mut ui, enter()), "  - one\n  - two\n", "Enter on an empty bullet ends the list");
        assert_eq!(press(&mut ui, vec![Key::Text("plain".into()), Key::Named(NamedKey::Enter)]), "  - one\n  - two\nplain\n");
        (0..6).for_each(|_| drop(press(&mut ui, enter())));
        let caret = ui.quads.last().unwrap().rect;
        assert!(ui.inputs[input].scroll > 0.0 && caret[1] + caret[3] <= 60.0, "the caret stays inside the field");
        let before = ui.inputs[input].scroll;
        (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(10.0, 10.0)), 1.0);
        press(&mut ui, Vec::new());
        let (now, target) = (ui.inputs[input].scroll, ui.inputs[input].target);
        assert!(target < now && now < before, "the wheel eases the field instead of jumping: {target} {now} {before}");
    }

    #[test]
    fn text_replaced_or_edited_while_words_are_still_being_heard_never_breaks() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let press = |ui: &mut Ui, keys: Vec<Key>| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = keys;
            ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 60.0), 14.0);
            ui.inputs[input].text()
        };
        let live = || vec![Key::Text("fix ".into()), Key::Preedit("the parser".into())];
        press(&mut ui, live());
        ui.set_input(input, "é");
        assert_eq!(press(&mut ui, vec![Key::Text("!".into())]), "é!", "words of the old text do not reach into the new one");
        for (key, left) in [(NamedKey::Backspace, "fixnow"), (NamedKey::Delete, "fix now"), (NamedKey::Enter, "fix \nnow")] {
            ui.set_input(input, "");
            press(&mut ui, live());
            assert_eq!(press(&mut ui, vec![Key::Named(key), Key::Text("now".into())]), left, "{key:?} edits the typed text, and the heard words come after it");
        }
        ui.set_input(input, "");
        press(&mut ui, live());
        assert_eq!(press(&mut ui, vec![Key::Shortcut("Ctrl+A".into()), Key::Named(NamedKey::Delete), Key::Text("new".into())]), "new");
    }

    #[test]
    fn vim_keys_move_and_edit_in_normal_mode_and_type_in_insert_mode() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let press = |ui: &mut Ui, keys: &str| {
            for key in keys.chars() {
                ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
                ui.input.keys = vec![if key == '~' { Key::Named(NamedKey::Escape) } else { Key::Text(key.to_string()) }];
                let taken = ui.vim_escape(input, true);
                assert_eq!(taken, key == '~' && ui.input.keys.is_empty());
                ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0);
            }
            ui.inputs[input].text()
        };
        ui.set_input(input, "one two\nthree");
        assert_eq!(press(&mut ui, "x"), "one two\nthreex", "a field starts in insert mode");
        assert_eq!(press(&mut ui, "~x"), "one two\nthreex", "x at the end of a line has nothing to delete");
        assert!(ui.vim_normal(input));
        assert_eq!(press(&mut ui, "hx"), "one two\nthree");
        assert_eq!(press(&mut ui, "gg0dw"), "two\nthree");
        assert_eq!(press(&mut ui, "Ione ~0w"), "one two\nthree");
        assert_eq!(ui.inputs[input].editor.cursor().index, 4, "w stops at the start of the next word");
        assert_eq!(press(&mut ui, "jdd"), "one two");
        assert_eq!(press(&mut ui, "A!~0cwOne~"), "One two!");
        assert_eq!(press(&mut ui, "obelow~kOabove~"), "above\nOne two!\nbelow");
        assert_eq!(press(&mut ui, "Gcclast~ggD"), "\nOne two!\nlast");
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        ui.input.keys = vec![Key::Text("C:\\a.png ".into())];
        ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0);
        assert!(ui.inputs[input].text().starts_with("C:\\a.png "), "a dropped path is text in any mode");
        assert!(!ui.vim_escape(input, false) && !ui.vim_normal(input), "turning the setting off returns to plain typing");
    }

    #[test]
    fn vim_counts_yank_and_paste_and_visual_mode_share_one_register() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let press = |ui: &mut Ui, keys: &str| {
            for key in keys.chars() {
                ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
                ui.input.keys = vec![if key == '~' { Key::Named(NamedKey::Escape) } else { Key::Text(key.to_string()) }];
                ui.vim_escape(input, true);
                ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0);
            }
            ui.inputs[input].text()
        };
        ui.set_input(input, "one\ntwo\nthree\nfour");
        assert_eq!(press(&mut ui, "~gg2dd"), "three\nfour");
        assert_eq!(press(&mut ui, "p"), "three\none\ntwo\nfour", "p puts deleted lines below");
        assert_eq!(press(&mut ui, "u"), "three\nfour");
        assert_eq!(press(&mut ui, "yyjp"), "three\nfour\nthree");
        assert_eq!(press(&mut ui, "gg0vlld"), "ee\nfour\nthree", "v takes the character under the caret too");
        assert_eq!(press(&mut ui, "$p"), "eethr\nfour\nthree");
        assert_eq!(press(&mut ui, "jVjd"), "eethr");
        assert_eq!(press(&mut ui, "3x"), "hr");
        assert_eq!(press(&mut ui, "P"), "eethr");
        assert_eq!(press(&mut ui, "0cwnew~"), "new");
        ui.set_input(input, "a b c d e");
        assert_eq!(press(&mut ui, "03wx"), "a b c  e", "3w moves three words");
        press(&mut ui, "0vl~");
        assert!(ui.inputs[input].visual.is_none() && ui.vim_normal(input) && ui.inputs[input].editor.selection() == Selection::None, "Esc leaves visual mode for normal mode");
        assert_eq!(press(&mut ui, "0vly$p"), "a b c  ea ");
        ui.set_input(input, "one\ntwo\nthree");
        press(&mut ui, "~GvggV");
        for key in [Key::Named(NamedKey::Delete), Key::Shortcut("Ctrl+A".into()), Key::Named(NamedKey::Backspace)] {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = vec![key];
            ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0);
        }
        assert_eq!(press(&mut ui, "ky"), "", "a mark on text that is gone is dropped");
        ui.set_input(input, "say hi now");
        assert_eq!(press(&mut ui, "0wvey$p"), "say hi nowhi", "e stops on the last letter of the word");
    }

    #[test]
    fn text_an_input_method_is_composing_shows_at_the_caret_until_it_is_committed() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let press = |ui: &mut Ui, key: Key| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = vec![key];
            ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0);
            (ui.inputs[input].text(), ui.quads.len())
        };
        ui.set_input(input, "ab");
        press(&mut ui, Key::Named(NamedKey::ArrowLeft));
        let plain = press(&mut ui, Key::Named(NamedKey::ArrowLeft)).1;
        assert_eq!(press(&mut ui, Key::Preedit("ni".into())), ("niab".into(), plain + 1), "the composing text is underlined");
        assert_eq!(press(&mut ui, Key::Preedit("nih".into())).0, "nihab", "each update replaces the one before");
        assert_eq!(press(&mut ui, Key::Preedit(String::new())).0, "ab", "cancelling removes it");
        press(&mut ui, Key::Preedit("ni".into()));
        assert_eq!(press(&mut ui, Key::Text("\u{4f60}".into())), ("\u{4f60}ab".into(), plain), "the committed text takes its place");
        assert!(ui.caret.is_some_and(|c| c.x > 0.0), "the caret is reported for the candidate window");
        ui.set_input(input, "keep me");
        press(&mut ui, Key::Shortcut("Ctrl+A".into()));
        assert_eq!(press(&mut ui, Key::Preedit(String::new())).0, "keep me", "an empty composition deletes nothing");
        assert_eq!(press(&mut ui, Key::Preedit("ni".into())).0, "ni");
        press(&mut ui, Key::Preedit(String::new()));
        assert_eq!(press(&mut ui, Key::Shortcut("Ctrl+Z".into())).0, "keep me", "what the composition replaced can be undone");
    }

    #[test]
    fn a_long_file_lays_out_a_share_of_its_lines_each_frame_in_its_colours() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let text: String = (0..1000).map(|k| format!("let v{k} = {k};\n")).collect();
        ui.inputs[input].set_file(&text, "rs", false);
        let laid = |ui: &mut Ui| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0, false);
            ui.inputs[input].buffer().layout_runs().count()
        };
        assert_eq!(laid(&mut ui), SHAPE_BUDGET, "the first frame lays out the top of the file only");
        assert_eq!((0..5).map(|_| laid(&mut ui)).last(), Some(1001), "then the rest over the next frames");
        let tones: std::collections::HashSet<_> = ui.inputs[input].buffer().layout_runs().last().into_iter().chain(ui.inputs[input].buffer().layout_runs().nth(999)).flat_map(|r| r.glyphs.iter().map(|g| g.color_opt.map(|c| c.0))).collect();
        assert_eq!(tones.len(), 3, "keyword, number and plain text, down to the last lines");
        assert!(ui.caret.is_none(), "no caret while another control has the keyboard");
        ui.set_input(input, "plain");
        assert!(ui.inputs[input].file.is_none(), "a field that gets plain text again stops colouring");
    }

    #[test]
    fn undo_takes_back_a_typed_word_at_a_time_and_redo_brings_it_again() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let press = |ui: &mut Ui, keys: Vec<Key>| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = keys;
            ui.vim_escape(input, ui.inputs[input].vim);
            ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0);
            ui.inputs[input].text()
        };
        let typed = |s: &str| s.chars().map(|c| Key::Text(c.to_string())).collect::<Vec<_>>();
        let chord = |c: &str| vec![Key::Shortcut(c.into())];
        press(&mut ui, typed("hello big world"));
        assert_eq!(press(&mut ui, chord("Ctrl+Z")), "hello big");
        assert_eq!(press(&mut ui, chord("Ctrl+Z")), "hello");
        assert_eq!(press(&mut ui, chord("Ctrl+Y")), "hello big");
        assert_eq!(press(&mut ui, chord("Ctrl+Shift+Z")), "hello big world");
        press(&mut ui, vec![Key::Named(NamedKey::Backspace); 3]);
        assert_eq!(press(&mut ui, chord("Ctrl+Z")), "hello big world", "a run of Backspace is one step");
        press(&mut ui, chord("Ctrl+Z"));
        assert_eq!(press(&mut ui, typed("!")), "hello big!", "typing after an undo drops what redo held");
        assert_eq!(press(&mut ui, chord("Ctrl+Y")), "hello big!");
        ui.edit_input(input, "replaced");
        assert_eq!(press(&mut ui, chord("Ctrl+Z")), "hello big!", "a change made for the user can be undone too");
        ui.set_input(input, "fresh");
        assert!(!ui.can_undo(input), "new text from elsewhere starts a new history");
        ui.inputs[input].vim = true;
        press(&mut ui, typed(" text"));
        let mut esc = vec![Key::Named(NamedKey::Escape)];
        esc.extend(typed("u"));
        assert_eq!(press(&mut ui, esc), "fresh", "u undoes in Vim normal mode");
        assert_eq!(press(&mut ui, chord("Ctrl+R")), "fresh text", "and Ctrl+R redoes");
    }

    #[test]
    fn a_paste_before_enter_in_the_same_frame_lands_in_the_field_before_enter_is_read() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        ui.input.keys = vec![Key::Text("a".into()), Key::Shortcut("Ctrl+V".into()), Key::Named(NamedKey::Enter), Key::Text("b".into())];
        ui.type_ahead(input);
        assert_eq!(ui.input.keys, vec![Key::Named(NamedKey::Enter), Key::Text("b".into())], "the paste is applied, Enter and what follows wait for the field");
        assert!(ui.inputs[input].text().starts_with('a'));
    }

    #[test]
    fn backspace_after_a_pasted_text_chip_removes_the_whole_chip() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        ui.set_input(input, "fix [Pasted text #1 +141 lines]");
        ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
        ui.input.keys = vec![Key::Named(NamedKey::Backspace)];
        ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0);
        assert_eq!(ui.inputs[input].text(), "fix ");
        assert!(ui.quads.iter().all(|q| q.color != crate::ui::TOKEN), "no chip is left to shade");
    }

    #[test]
    fn arrows_past_the_first_and_last_line_go_to_the_ends_and_a_selection_shades_only_its_lines() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        let press = |ui: &mut Ui, key: NamedKey| {
            ui.begin(Vec2::new(800.0, 600.0), 1.0, 0.016);
            ui.input.keys = vec![Key::Named(key)];
            ui.input_field(input, Rect::new(0.0, 0.0, 300.0, 80.0), 14.0);
            let c = ui.inputs[input].editor.cursor();
            (c.line, c.index)
        };
        ui.set_input(input, "one\ntwo\nthree");
        assert_eq!(press(&mut ui, NamedKey::ArrowLeft), (2, 4));
        assert_eq!(press(&mut ui, NamedKey::ArrowDown), (2, 5), "Down on the last line goes to its end");
        assert_eq!(press(&mut ui, NamedKey::ArrowUp).0, 1, "between lines the arrows still step a line");
        assert_eq!(press(&mut ui, NamedKey::ArrowUp).0, 0);
        assert_eq!(press(&mut ui, NamedKey::ArrowUp), (0, 0), "Up on the first line goes to its start");
        ui.input.mods = winit::keyboard::ModifiersState::SHIFT;
        press(&mut ui, NamedKey::ArrowRight);
        let shaded = ui.quads.iter().filter(|q| q.color == crate::ui::MARKED).count();
        assert_eq!(shaded, 1, "one selected character shades one line, not the lines after it");
    }
}
