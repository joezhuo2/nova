use super::bar::{shortcut, word_chip, FROST};
use super::{Font, Key, Rect, Ui, AMBER, BUBBLE, DIM, FAINT, RED, TEXT};
use accesskit::Role;
use glam::Vec2;
use crate::remote::Meta;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::SystemTime;
use winit::keyboard::NamedKey;

pub const MAX_BYTES: u64 = 1 << 20;
const CHECK_SECS: f32 = 1.0;
const SAVE: &str = "\u{E74E}";
const OPEN: &str = "\u{E8A7}";
const EXPLORE: &str = "\u{E838}";
const CLOSE: &str = "\u{E711}";
const EDIT_KEYS: [&str; 7] = ["Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z"];
const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Debug, PartialEq)]
pub enum Body {
    Loading,
    Text { text: String, crlf: bool, bom: bool },
    Binary,
    TooBig(u64),
    Missing,
    Failed(String),
}

pub fn read(path: &Path) -> Read {
    let (len, stamp) = match crate::remote::meta(path) {
        Ok(Meta::File(len, stamp)) => (len, stamp),
        Ok(Meta::Missing) => return (Body::Missing, None),
        Ok(Meta::Other) => return (Body::Failed("it is not a regular file".into()), None),
        Err(e) => return (Body::Failed(e.to_string()), None),
    };
    if len > MAX_BYTES {
        return (Body::TooBig(len), stamp);
    }
    let bytes = match crate::remote::read(path) {
        Ok(b) => b,
        Err(e) => return (Body::Failed(e.to_string()), stamp),
    };
    let (bom, rest) = bytes.strip_prefix(BOM).map_or((false, &bytes[..]), |r| (true, r));
    let body = match std::str::from_utf8(rest) {
        Ok(t) if !t.contains('\0') => Body::Text { text: t.replace("\r\n", "\n"), crlf: t.contains("\r\n"), bom },
        _ => Body::Binary,
    };
    (body, stamp)
}

type Read = (Body, Option<SystemTime>);

pub fn encode(text: &str, crlf: bool, bom: bool) -> Vec<u8> {
    let text = if crlf { text.replace('\n', "\r\n") } else { text.to_string() };
    [if bom { BOM } else { b"" }, text.as_bytes()].concat()
}

fn stamp(path: &Path) -> Option<SystemTime> {
    match crate::remote::meta(path) {
        Ok(Meta::File(_, at)) => at,
        _ => None,
    }
}

fn changed(now: std::io::Result<Meta>, known: Option<SystemTime>) -> Result<bool, String> {
    match now.map_err(|e| e.to_string())? {
        Meta::File(_, at) => Ok(at != known),
        _ => Ok(known.is_some()),
    }
}

pub enum Event {
    Close,
    Notice(bool, String),
}

pub struct FileView {
    pub key: String,
    pub path: PathBuf,
    pub input: usize,
    pub body: Body,
    stamp: Option<SystemTime>,
    seen: f32,
    pub edited: bool,
    pub newer: bool,
    asking: bool,
    pub focus: bool,
    fresh: bool,
    loading: Option<(Receiver<Read>, bool)>,
    far: bool,
    saving: Option<(Receiver<Result<Option<SystemTime>, Option<String>>>, String)>,
    pub locked: bool,
    cells: Option<String>,
    scroll: super::Scroll,
}

impl FileView {
    pub fn open(ui: &mut Ui, input: usize, key: String, path: PathBuf) -> Self {
        let far = crate::remote::local(&path).is_none();
        let mut f = FileView { key, path, input, body: Body::Loading, stamp: None, seen: ui.time, edited: false, newer: false, asking: false, focus: false, fresh: true, loading: None, far, saving: None, locked: false, cells: None, scroll: super::Scroll::default() };
        f.load(true);
        f
    }

    // Reads the file on a thread, so a slow disk or a virus scan does not hold up the window; `force` drops edits made meanwhile.
    fn load(&mut self, force: bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (path, known) = (self.path.clone(), (self.far && !force).then_some(self.stamp));
        // over SSH the change check is a round trip, so it runs here and reads the file only when its time changed
        std::thread::spawn(move || _ = tx.send(match known.map(|k| (k, stamp(&path))) { Some((k, now)) if k == now => (Body::Loading, k), _ => read(&path) }));
        self.loading = Some((rx, force));
    }

    pub fn arrive(&mut self, ui: &mut Ui, wait: bool) {
        let Some((rx, force)) = &self.loading else { return };
        let got = if wait { rx.recv().ok() } else { match rx.try_recv() { Err(TryRecvError::Empty) => return, r => r.ok() } };
        let ((body, stamp), force) = (got.unwrap_or((Body::Failed("the read stopped".into()), None)), *force);
        self.loading = None;
        if body == Body::Loading {
            return;
        }
        if self.edited && !force {
            self.newer = true;
            return;
        }
        if let Body::Text { text, .. } = &body {
            let syntax = self.path.extension().map_or(String::new(), |e| e.to_string_lossy().into_owned());
            ui.inputs[self.input].set_file(text, &syntax, self.body != Body::Loading);
            self.cells = (syntax == "ipynb").then(|| crate::agents::notebook::file(text)).flatten();
        }
        (self.body, self.stamp, self.edited, self.newer, self.asking) = (body, stamp, false, false, false);
    }

    pub fn sync(&mut self, ui: &mut Ui) {
        self.seen = ui.time;
        if self.far {
            if self.loading.is_none() && self.saving.is_none() {
                self.load(false);
            }
        } else if self.loading.is_none() && stamp(&self.path) != self.stamp {
            if self.edited { self.newer = true } else { self.load(false) }
        }
    }

    pub fn name(&self) -> String {
        self.path.file_name().map_or(self.path.display().to_string(), |n| n.to_string_lossy().into_owned())
    }

    pub fn save(&mut self, ui: &mut Ui, over: bool) -> Option<Event> {
        let Body::Text { crlf, bom, .. } = self.body else { return None };
        if !self.far && !over && stamp(&self.path) != self.stamp {
            (self.asking, self.newer) = (true, true);
            return None;
        }
        let text = ui.inputs[self.input].text();
        if self.far {
            let (tx, rx) = std::sync::mpsc::channel();
            let (path, known, bytes) = (self.path.clone(), self.stamp, encode(&text, crlf, bom));
            std::thread::spawn(move || {
                _ = tx.send(match (over, changed(crate::remote::meta(&path), known)) {
                    (false, Err(e)) => Err(Some(e)),
                    (false, Ok(true)) => Err(None),
                    _ => crate::remote::write(&path, &bytes).map(|()| stamp(&path)).map_err(|e| Some(e.to_string())),
                });
            });
            self.saving = Some((rx, text));
            return None;
        }
        if let Err(e) = crate::remote::write(&self.path, &encode(&text, crlf, bom)) {
            return Some(Event::Notice(false, format!("Could not save {}: {e}", self.name())));
        }
        (self.body, self.stamp, self.edited, self.newer, self.asking) = (Body::Text { text, crlf, bom }, stamp(&self.path), false, false, false);
        Some(Event::Notice(true, format!("Saved {}", self.name())))
    }

    pub fn draw(&mut self, ui: &mut Ui, area: Rect, title: &str, keys: bool, save_key: &str, vim: bool, demo: bool) -> Option<Event> {
        let fresh = std::mem::take(&mut self.fresh);
        self.arrive(ui, false);
        if ui.time - self.seen > if self.far { CHECK_SECS * 5.0 } else { CHECK_SECS } {
            self.sync(ui);
        }
        let mut saved = None;
        if let Some((rx, text)) = self.saving.take() {
            let (crlf, bom) = if let Body::Text { crlf, bom, .. } = self.body { (crlf, bom) } else { (false, false) };
            match rx.try_recv() {
                Err(TryRecvError::Empty) => self.saving = Some((rx, text)),
                Ok(Ok(at)) => {
                    self.edited = ui.inputs[self.input].text() != text;
                    (self.body, self.stamp, self.newer, self.asking) = (Body::Text { text, crlf, bom }, at, false, false);
                    saved = Some(Event::Notice(true, format!("Saved {}", self.name())));
                }
                Ok(Err(None)) => (self.asking, self.newer) = (true, true),
                Ok(Err(Some(e))) => saved = Some(Event::Notice(false, format!("Could not save {}: {e}", self.name()))),
                Err(_) => saved = Some(Event::Notice(false, format!("Could not save {}: the save stopped", self.name()))),
            }
        }
        let (size, row, pad) = (ui.px(12.5), ui.px(28.0), ui.px(8.0));
        ui.fill(area, ui.px(8.0), BUBBLE);
        let head = Rect::new(area.x + pad, area.y + ui.px(4.0), area.w - pad * 2.0, row);
        let text = matches!(self.body, Body::Text { .. });
        let mut event = saved;
        let mut right = head.x + head.w;
        let mut button = |ui: &mut Ui, icon: &str, key: &str, tip: &str, lit: Option<bool>| {
            let r = Rect::new(right - row, head.y, row, row);
            right -= row + ui.px(2.0);
            if lit == Some(true) {
                ui.fill(r, ui.px(7.0), FROST);
            }
            let clicked = ui.button(r) && lit != Some(false);
            let w = ui.measure(icon, size, Font::Icon);
            ui.text_in(icon, Rect { x: (r.x + (row - w) * 0.5).round(), ..r }, size, if lit == Some(false) { FAINT } else { TEXT }, Font::Icon, None);
            ui.hint(r, tip);
            ui.describe(key, Role::Button, tip, r);
            clicked
        };
        if button(ui, CLOSE, "file-close", "Close the file (Esc)", None) {
            event = Some(Event::Close);
        }
        let path = crate::remote::local(&self.path);
        let mut outside = |ui: &mut Ui, icon, key, tip| button(ui, icon, key, tip, None).then(|| if demo { Event::Notice(true, "The demo opens nothing".into()) } else { launch(path.as_deref().unwrap_or(Path::new("")), key == "file-explore") });
        if self.body != Body::Missing && path.is_some() {
            event = outside(ui, EXPLORE, "file-explore", "Show in File Explorer").or(event);
            event = outside(ui, OPEN, "file-open", "Open in its default app").or(event);
        }
        let save = text && !self.locked && (button(ui, SAVE, "file-save", &format!("Save ({save_key})"), Some(self.edited)) || (keys && shortcut(ui, save_key) && self.edited));
        let label = Rect { w: (right - head.x - pad).max(0.0), ..head };
        if self.asking {
            let over = word_chip(ui, "Overwrite", label.x + label.w, head, head);
            let back = word_chip(ui, "Reload", over.x - ui.px(6.0), head, head);
            let said = "Changed on disk since it was opened";
            let room = Rect { w: (back.x - label.x - pad).max(0.0), ..label };
            let shown = ui.fit(said, size, Font::Text, room.w);
            ui.text_in(&shown, room, size, AMBER, Font::Text, Some(room));
            ui.describe("file-asked", Role::Label, said, label);
            ui.describe("file-overwrite", Role::Button, "Overwrite the file on disk with your edits", over);
            ui.describe("file-reload", Role::Button, "Reload the file from disk and drop your edits", back);
            if ui.clicked(over) {
                event = self.save(ui, true).or(event);
            } else if ui.clicked(back) {
                self.load(true);
            }
        } else {
            let mark = match (self.edited, self.newer) {
                (true, true) => "edited · changed on disk",
                (true, false) => "edited",
                _ if self.locked => "read-only",
                _ => "",
            };
            let mw = if mark.is_empty() { 0.0 } else { ui.measure(mark, size, Font::Text) + pad };
            let shown = ui.fit(title, size, Font::Mono, label.w - mw);
            let tw = ui.text_in(&shown, label, size, TEXT, Font::Mono, Some(label));
            ui.text_in(mark, Rect { x: label.x + tw + pad, ..label }, size, AMBER, Font::Text, Some(label));
            ui.describe("file-title", Role::Label, if mark.is_empty() { title.to_string() } else { format!("{title}, {mark}") }, label);
        }
        if save {
            event = self.save(ui, false).or(event);
        }
        let top = head.y + row + ui.px(4.0);
        let body = Rect::new(area.x + pad, top, area.w - pad * 2.0, (area.y + area.h - top - pad).max(0.0));
        let said = match &self.body {
            Body::Text { .. } => None,
            Body::Loading => Some("Loading…".to_string()),
            Body::Binary => Some("This file is not text, so it opens only in its own app".to_string()),
            Body::TooBig(n) => Some(format!("This file is {:.1} MB, too big to show here, so it opens only in its own app", *n as f64 / 1e6)),
            Body::Missing => Some("This file no longer exists".to_string()),
            Body::Failed(e) => Some(format!("Could not open this file: {e}")),
        };
        if let Some(said) = said {
            let at = Vec2::new(body.x + ui.px(4.0), body.y + ui.px(4.0));
            if self.body == Body::Loading {
                ui.loading(&said, Rect::new(at.x, at.y, body.w - ui.px(8.0), (size * super::LINE).round()), size, DIM, Some(body));
                ui.describe("file-said", Role::Label, said, body);
                return event;
            }
            let h = ui.wrapped(&said, at, size, if matches!(self.body, Body::Failed(_)) { RED } else { DIM }, Font::Text, body.w - ui.px(8.0), Some(body)).y;
            ui.describe("file-said", Role::Label, said, Rect { h, ..body }.intersect(&body));
            return event;
        }
        if let Some(cells) = &self.cells {
            let wrap = body.w - ui.px(8.0);
            let total = ui.markdown_height(cells, size, wrap);
            let top = ui.scroll_top(&mut self.scroll, body, total);
            ui.markdown(cells, Vec2::new(body.x + ui.px(4.0), top), size, TEXT, wrap, body);
            ui.describe("file-text", Role::Document, format!("{title}, notebook cells"), body);
            return event;
        }
        let lines = ui.inputs[self.input].buffer().lines.len();
        let gutter = ui.measure(&"0".repeat(lines.to_string().len().max(3)), size, Font::Mono) + ui.px(14.0);
        let field = Rect { x: body.x + gutter, w: (body.w - gutter - ui.px(6.0)).max(0.0), ..body };
        if let Some(c) = ui.input.cursor.filter(|_| ui.input.pressed && !fresh) {
            self.focus = field.contains(c) || (self.focus && area.contains(c));
        }
        let typing = keys && self.focus && !self.locked;
        if ui.vim_escape(self.input, vim && typing) {
        } else if keys && self.asking && ui.key(NamedKey::Escape) {
            self.asking = false;
        } else if typing && ui.key(NamedKey::Escape) {
            event = Some(Event::Close);
        }
        let mine = |k: &Key| match k {
            Key::Text(_) | Key::Preedit(_) => true,
            Key::Named(n) => matches!(n, NamedKey::Enter | NamedKey::Backspace | NamedKey::Delete | NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::Home | NamedKey::End),
            Key::Shortcut(c) => EDIT_KEYS.contains(&c.as_str()),
        };
        let (given, kept): (Vec<Key>, Vec<Key>) = std::mem::take(&mut ui.input.keys).into_iter().partition(|k| typing && mine(k));
        let typed = !given.is_empty();
        ui.input.keys = given;
        ui.field(self.input, field, size, typing);
        ui.input.keys = kept;
        if let (true, Body::Text { text, .. }) = (typed, &self.body) {
            self.edited = ui.inputs[self.input].text() != *text;
        }
        let (scroll, lh) = (ui.inputs[self.input].scroll(), (size * super::LINE).round());
        let mut last = usize::MAX;
        let numbers: Vec<(usize, f32)> = ui.inputs[self.input]
            .buffer()
            .layout_runs()
            .filter(|r| std::mem::replace(&mut last, r.line_i) != r.line_i)
            .map(|r| (r.line_i, field.y + r.line_top - scroll))
            .skip_while(|(_, y)| y + lh < field.y)
            .take_while(|(_, y)| *y < field.y + field.h)
            .collect();
        for (i, y) in numbers {
            let n = (i + 1).to_string();
            let w = ui.measure(&n, size, Font::Mono);
            ui.text(&n, Vec2::new(field.x - ui.px(10.0) - w, y), size, FAINT, Font::Mono, Some(body));
        }
        let node = ui.access.len();
        ui.describe("file-text", Role::MultilineTextInput, format!("{title}, {}", super::inspect::plural(lines, "line")), field);
        ui.access[node].value = typing.then(|| "has the keyboard".into());
        event
    }
}

// Kinds whose default app runs them as a program, which an agent could have written.
const RUNS: [&str; 16] = ["bat", "cmd", "com", "cpl", "exe", "hta", "js", "jse", "lnk", "msi", "pif", "reg", "scr", "vbe", "vbs", "wsf"];

#[cfg(unix)]
const UNIX_RUNS: [&str; 10] = ["app", "appimage", "command", "desktop", "jar", "scpt", "sh", "terminal", "tool", "workflow"];

fn runs(path: &Path) -> bool {
    let kind = |list: &[&str]| path.extension().is_some_and(|e| list.iter().any(|r| e.eq_ignore_ascii_case(r)));
    #[cfg(unix)]
    if kind(&UNIX_RUNS) || std::fs::metadata(path).is_ok_and(|m| m.is_file() && std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0) {
        return true;
    }
    kind(&RUNS)
}

const GOTO: [&str; 5] = ["code", "code-insiders", "codium", "cursor", "windsurf"];

// the editor Claude Code uses too, when it is one that opens a file at a line with `-g file:line:column`
fn goto_editor() -> Option<String> {
    let set = std::env::var("VISUAL").ok().filter(|v| !v.trim().is_empty()).or_else(|| std::env::var("EDITOR").ok())?;
    let cmd = set.split(" -").next()?.trim().trim_matches('"').to_string();
    let name = Path::new(&cmd).file_stem()?.to_string_lossy().to_lowercase();
    GOTO.contains(&name.as_str()).then_some(cmd)
}

pub fn open_hint(path: &str, line: u32) -> String {
    match goto_editor().filter(|_| line > 0) {
        Some(_) => format!("Open {path} at line {line} in your editor"),
        None => format!("Open {path} in its default app"),
    }
}

pub fn open_at(target: &str) -> Event {
    let Some((path, line, column)) = super::markdown::file_ref(target) else { return Event::Notice(false, "Could not read that file link".into()) };
    let program = goto_editor().filter(|_| line > 0).and_then(|cmd| if cmd.contains(['\\', '/']) { Some(PathBuf::from(cmd)) } else { crate::agents::acp::find(&cmd) });
    let Some(program) = program else { return launch(Path::new(path), false) };
    let mut cmd = std::process::Command::new(program);
    cmd.arg("-g").arg(format!("{path}:{line}:{}", column.max(1)));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    match cmd.spawn() {
        Ok(_) => Event::Notice(true, format!("Opened {path} at line {line}")),
        Err(e) => Event::Notice(false, format!("Could not open your editor: {e}")),
    }
}

fn launch(path: &Path, select: bool) -> Event {
    if !select && runs(path) {
        return Event::Notice(false, "Nova does not start programs: use Show in File Explorer".into());
    }
    match if select { crate::platform::reveal(path) } else { crate::platform::open(path) } {
        Ok(_) => Event::Notice(true, if select { "Shown in File Explorer".into() } else { "Opened in its default app".into() }),
        Err(e) => Event::Notice(false, format!("Could not open it: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-editor-{}-{name}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_reads_and_saves_back_with_its_own_line_endings_and_byte_order_mark() {
        let dir = temp("round");
        let path = dir.join("a.rs");
        for raw in [&b"\xEF\xBB\xBFfn a() {}\r\n// \xC3\xA9\r\n"[..], b"one\ntwo"] {
            std::fs::write(&path, raw).unwrap();
            let (body, stamp) = read(&path);
            let Body::Text { text, crlf, bom } = body else { panic!("{body:?}") };
            assert!(stamp.is_some() && !text.contains('\r'));
            assert_eq!(encode(&text, crlf, bom), raw);
        }
        std::fs::write(&path, b"\x89PNG\r\n\x00\x00").unwrap();
        assert_eq!(read(&path).0, Body::Binary);
        std::fs::write(&path, b"caf\xE9").unwrap();
        assert_eq!(read(&path).0, Body::Binary, "text that is not UTF-8 is never opened for editing");
        std::fs::write(&path, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
        assert_eq!(read(&path).0, Body::TooBig(MAX_BYTES + 1));
        assert_eq!(read(&dir).0, Body::Failed("it is not a regular file".into()));
        assert_eq!(read(&dir.join("gone.rs")).0, Body::Missing);
        assert!(runs(Path::new("C:\\w\\setup.BAT")) && runs(Path::new("x.js")) && !runs(Path::new("a.rs")) && !runs(Path::new("Makefile")), "programs are never started from the viewer");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_change_on_disk_reloads_quietly_unless_edited_and_then_save_asks_first() {
        let dir = temp("disk");
        let path = dir.join("notes.md");
        std::fs::write(&path, "first\n").unwrap();
        let mut ui = Ui::new();
        let input = ui.new_input();
        let mut f = FileView::open(&mut ui, input, "notes.md".into(), path.clone());
        let touch = |text: &str, secs: u64| {
            std::fs::write(&path, text).unwrap();
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
        };
        f.arrive(&mut ui, true);
        assert_eq!(ui.inputs[input].text(), "first\n");
        let follow = |f: &mut FileView, ui: &mut Ui| {
            f.sync(ui);
            f.arrive(ui, true);
        };
        touch("agent\n", 1_000);
        follow(&mut f, &mut ui);
        assert_eq!((ui.inputs[input].text().as_str(), f.edited, f.newer), ("agent\n", false, false), "no edits: the new text shows");
        touch("agent twice\n", 1_500);
        f.sync(&mut ui);
        f.edited = true;
        f.arrive(&mut ui, true);
        assert_eq!((ui.inputs[input].text().as_str(), f.newer), ("agent\n", true), "an edit made while the reload ran is kept");
        ui.inputs[input].set_file("mine\n", "md", true);
        touch("agent again\n", 2_000);
        follow(&mut f, &mut ui);
        assert_eq!((ui.inputs[input].text().as_str(), f.newer), ("mine\n", true), "edits are kept");
        assert!(f.save(&mut ui, false).is_none() && f.asking, "save asks before overwriting the newer file");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "agent again\n");
        assert!(matches!(f.save(&mut ui, true), Some(Event::Notice(true, _))));
        assert_eq!((std::fs::read_to_string(&path).unwrap().as_str(), f.edited, f.asking), ("mine\n", false, false));
        std::fs::remove_file(&path).unwrap();
        follow(&mut f, &mut ui);
        assert_eq!(f.body, Body::Missing);
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_remote_save_that_cannot_reach_the_file_says_why_instead_of_changed_on_disk() {
        let at = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(5));
        assert_eq!(changed(Ok(Meta::File(3, at)), at), Ok(false));
        assert_eq!((changed(Ok(Meta::File(3, None)), at), changed(Ok(Meta::Missing), at), changed(Ok(Meta::Missing), None)), (Ok(true), Ok(true), Ok(false)));
        let lost = std::io::Error::other("ssh: connect to host dev port 22: Connection timed out");
        assert_eq!(changed(Err(lost), at), Err("ssh: connect to host dev port 22: Connection timed out".into()));
    }
}
