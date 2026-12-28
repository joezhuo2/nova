use super::*;
use crate::agents::Status;
use crate::term::{Screen, Term};
use std::path::Path;
use std::sync::{Arc, Mutex};

const ROWS: usize = 14;
const STOP_SECS: f32 = 1.5;
const STOP: &str = "\u{E71A}";
const AGAIN: &str = "\u{E72C}";
const OPEN: &str = "\u{E756}";
const CLOSE: &str = "\u{E711}";

pub struct Ask {
    pub place: u64,
    pub piece: usize,
    pub script: String,
    pub card: Rect,
}

pub struct RunBox {
    pub chat: String,
    place: u64,
    piece: usize,
    script: String,
    term: Option<Term>,
    screen: Arc<Mutex<Screen>>,
    failed: Option<String>,
    alive: bool,
    code: Option<u32>,
    stopped: Option<f32>,
    closing: bool,
    scroll: Scroll,
    rect: Rect,
    h: f32,
    seen: f32,
}

pub enum Wish {
    Again(u64),
    Open(u64),
}

fn id_of(place: u64, piece: usize) -> u64 {
    let mut h = super::hasher();
    (place, piece).hash(&mut h);
    h.finish()
}

pub fn pushed(rect: Rect, view: Rect, grown: f32) -> f32 {
    let room = view.y + view.h - rect.y - rect.h;
    if rect.y < view.y {
        0.0
    } else if grown < 0.0 || room < -1.0 {
        grown
    } else {
        grown.min(room.max(0.0))
    }
}

impl RunBox {
    pub fn new(chat: &str, ask: &Ask, now: f32) -> Self {
        RunBox {
            chat: chat.into(),
            place: ask.place,
            piece: ask.piece,
            script: ask.script.clone(),
            term: None,
            screen: Arc::new(Mutex::new(Screen::new(80, ROWS))),
            failed: None,
            alive: false,
            code: None,
            stopped: None,
            closing: false,
            scroll: Scroll::default(),
            rect: Rect { y: ask.card.y + ask.card.h, h: 0.0, ..ask.card },
            h: 0.0,
            seen: now,
        }
    }

    pub fn id(&self) -> u64 {
        id_of(self.place, self.piece)
    }

    pub fn running(&self) -> bool {
        self.alive
    }

    pub fn text(&self) -> String {
        self.term.as_ref().map_or(String::new(), Term::text)
    }

    pub fn start(&mut self, folder: Result<&Path, String>, shell: &str) {
        self.term = None;
        let cols = self.screen.lock().unwrap().cols;
        let made = folder.and_then(|f| if cfg!(test) { Err("no terminal in tests".into()) } else { Term::once(f, cols, ROWS, shell, &self.script).map_err(|e| format!("Could not run it: {e}")) });
        (self.code, self.stopped, self.closing, self.scroll) = (None, None, false, Scroll::default());
        self.alive = made.is_ok();
        match made {
            Ok(t) => (self.screen, self.term, self.failed) = (t.screen.clone(), Some(t), None),
            Err(e) => (self.screen, self.failed) = (Arc::new(Mutex::new(Screen::new(cols, ROWS))), Some(e)),
        }
    }

    fn state(&self) -> (Status, String) {
        match (self.alive, self.stopped, self.code) {
            _ if self.failed.is_some() => (Status::Error, "Not run".into()),
            (true, Some(_), _) => (Status::Working, "Stopping".into()),
            (true, None, _) => (Status::Working, "Running".into()),
            (false, Some(_), _) => (Status::Done, "Stopped".into()),
            (false, None, Some(0)) => (Status::Done, "Exit 0".into()),
            (false, None, code) => (Status::Error, format!("Exit {}", code.unwrap_or(1) as i32)),
        }
    }

    fn lines(&self) -> usize {
        let s = self.screen.lock().unwrap();
        s.used().max(if self.alive { s.top() + s.cursor.0 + 1 } else { 1 })
    }

    fn tick(&mut self, now: f32) {
        let Some(t) = &mut self.term else { return };
        if self.alive && !t.alive() {
            (self.alive, self.code) = (false, t.exit_code());
        }
        if self.alive && self.stopped.is_some_and(|s| now - s > STOP_SECS) {
            t.end();
        }
    }
}

impl Ui {
    fn run_sizes(&mut self) -> (f32, Vec2, f32) {
        let size = self.px(12.0);
        (size, Vec2::new(self.measure("M", size, Font::Mono).max(1.0), (size * LINE).round()), self.px(S12))
    }

    fn run_body(&self, rect: Rect) -> Rect {
        let head = self.px(ROW_LIST);
        Rect { y: rect.y + head, h: (rect.h - head - self.px(S8)).max(0.0), ..rect }
    }

    pub fn open_run(&mut self, chat: &str, ask: &Ask, folder: Result<&Path, String>, shell: &str) {
        let id = id_of(ask.place, ask.piece);
        let at = self.runs.iter().position(|b| b.id() == id).unwrap_or_else(|| {
            self.collapse(&format!("run-box:{id}"), false);
            self.runs.push(RunBox::new(chat, ask, self.time));
            self.runs.len() - 1
        });
        if self.runs[at].alive {
            self.typing = Some(id);
            return;
        }
        let (_, cell, pad) = self.run_sizes();
        let b = &mut self.runs[at];
        b.screen.lock().unwrap().cols = (((ask.card.w - pad * 2.0) / cell.x).floor() as usize).max(10);
        b.start(folder, shell);
    }

    pub fn tend_runs(&mut self, chat: &str, focused: bool, view: Rect, scroll: &mut Scroll) {
        if self.runs.is_empty() {
            return;
        }
        let (_, cell, pad) = self.run_sizes();
        let mut all = std::mem::take(&mut self.runs);
        for b in all.iter_mut().filter(|b| b.chat == chat) {
            let id = b.id();
            let key = format!("run:{id}");
            b.tick(self.time);
            let seen = self.time - b.seen <= self.dt * 1.5;
            let shown = b.rect.intersect(&view);
            let body = self.run_body(b.rect);
            let into = body.intersect(&view);
            if self.input.pressed && focused && seen && b.alive && self.clicked(into) {
                self.typing = Some(id);
                self.typed_at = self.time;
            } else if self.typing == Some(id) && (self.input.pressed || !seen || !b.alive || shown.h <= 0.0) {
                self.typing = None;
            }
            if focused && seen {
                term_view::copied(self, &key, &b.screen);
            }
            if focused && self.typing == Some(id) {
                if self.key(NamedKey::Escape) {
                    self.typing = None;
                } else if let Some(t) = &mut b.term {
                    if term_view::typed(self, t) {
                        b.scroll = Scroll::default();
                    }
                }
            }
            let lines = b.lines();
            let (rows, content) = (lines.min(ROWS), lines as f32 * cell.y);
            let wheel = self.input.scroll;
            let over = (content - body.h).max(0.0);
            if wheel != 0.0 && seen && self.hovered(into) && (if wheel > 0.0 { b.scroll.target < over } else { b.scroll.target > 0.0 }) {
                b.scroll.target = wheeled(b.scroll.pos, b.scroll.target, wheel * self.px(60.0)).clamp(0.0, over);
                self.input.scroll = 0.0;
            }
            self.live |= b.alive;
            if seen && b.alive && b.rect.w > 0.0 {
                let cols = (((b.rect.w - pad * 2.0) / cell.x).floor() as usize).max(10);
                if let Some(t) = b.term.as_mut().filter(|_| b.screen.lock().is_ok_and(|s| s.cols != cols)) {
                    t.resize(cols, ROWS);
                }
            }
            let whole = self.px(ROW_LIST) + rows as f32 * cell.y + self.px(S8);
            let share = self.collapse(&format!("run-box:{id}"), !b.closing);
            let h = (whole * share).round();
            let grown = h + if h > 0.0 { self.px(S4) } else { 0.0 } - b.h - if b.h > 0.0 { self.px(S4) } else { 0.0 };
            if grown != 0.0 && seen && scroll.target > 0.5 {
                let under = scroll.anchor.is_some_and(|(.., was)| view.y + scroll.pos - was <= b.rect.y);
                let by = pushed(b.rect, view, grown) - if under { grown } else { 0.0 };
                (scroll.pos, scroll.target) = ((scroll.pos + by).max(0.0), (scroll.target + by).max(0.0));
            }
            b.h = h;
        }
        all.retain(|b| !b.closing || b.h > 0.0);
        self.runs = all;
    }

    pub fn run_marks(&self) -> Vec<(usize, u32)> {
        self.runs.iter().filter(|b| self.runnable && b.place == self.place).map(|b| (b.piece, b.h.to_bits())).collect()
    }

    pub fn run_at(&mut self, piece: usize, card: Rect, clip: Option<Rect>) -> f32 {
        let end = card.y + card.h;
        let Some(at) = self.runs.iter().position(|b| self.runnable && b.place == self.place && b.piece == piece && b.h > 0.0) else { return end };
        let rect = Rect { y: end + self.px(S4), h: self.runs[at].h, ..card };
        if let Some(clip) = clip {
            let mut b = self.runs.remove(at);
            b.rect = rect;
            if rect.overlaps(&clip) {
                b.seen = self.time;
                let origin = self.origin;
                self.draw_run(&mut b, rect, clip.intersect(&rect));
                self.origin = origin;
            }
            self.runs.insert(at, b);
        }
        rect.y + rect.h
    }

    fn draw_run(&mut self, b: &mut RunBox, rect: Rect, clip: Rect) {
        let (size, cell, pad) = self.run_sizes();
        let id = b.id();
        let (status, state) = b.state();
        let typing = self.typing == Some(id);
        self.fill(clip, self.px(ROUND), BUBBLE);
        if typing {
            self.outline(clip, self.px(ROUND), IN_USE);
        }
        let head = Rect { h: self.px(ROW_LIST), ..rect };
        let side = self.px(26.0);
        let tool = |ui: &Ui, n: f32| Rect::new(rect.x + rect.w - ui.px(4.0) - side * n, head.y + ui.px(3.0), side, head.h - ui.px(6.0));
        let turn = if b.alive { (STOP, "Stop the command", "stop") } else { (AGAIN, "Run it again", "again") };
        let tools = [(1.0, CLOSE, if b.alive { "Stop the command and close this" } else { "Close" }, "close"), (2.0, OPEN, "Open it in the Terminal view", "open"), (3.0, turn.0, turn.1, turn.2)];
        for (n, icon, tip, what) in tools {
            let at = tool(self, n);
            if !at.within(&clip) || (what == "open" && b.term.is_none()) {
                continue;
            }
            let hit = self.button(at);
            let (tone, w) = (if self.hovered(at) { TEXT } else { DIM }, self.measure(icon, size, Font::Icon));
            self.text_in(icon, Rect { x: (at.x + (at.w - w) * 0.5).round(), ..at }, size, tone, Font::Icon, Some(clip));
            self.hint(at, tip);
            self.describe(format!("run-{what}:{id}"), accesskit::Role::Button, tip, at);
            match what {
                _ if !hit || b.closing => {}
                "close" => {
                    (b.closing, b.alive) = (true, false);
                    if let Some(t) = &mut b.term {
                        t.end();
                    }
                }
                "stop" => {
                    if let Some(t) = &mut b.term {
                        t.write(&[3]);
                    }
                    b.stopped.get_or_insert(self.time);
                }
                "open" => self.wish = Some(Wish::Open(id)),
                _ => self.wish = Some(Wish::Again(id)),
            }
        }
        let row = Rect { x: rect.x + pad, w: tool(self, 3.0).x - rect.x - pad - self.px(S8), ..head };
        let lead = inspect::mark(self, status, row, clip);
        let sw = self.measure(&state, size, Font::Text);
        let said = Rect { x: row.x + lead, w: (row.w - lead - sw - self.px(S12)).max(0.0), ..row };
        let more = b.script.lines().count().saturating_sub(1);
        let first = b.script.lines().next().unwrap_or_default();
        let line = if more > 0 { format!("{first}  +{}", inspect::plural(more, "line")) } else { first.to_string() };
        let fitted = self.fit(&line, size, Font::Mono, said.w);
        self.text_in(&fitted, said, size, TEXT, Font::Mono, Some(clip));
        self.text_in(&state, Rect { x: row.x + row.w - sw, w: sw, ..row }, size, DIM, Font::Text, Some(clip));
        self.hint(said.intersect(&clip), &b.script);
        self.describe(format!("run-head:{id}"), accesskit::Role::Status, format!("{line}, {state}"), row.intersect(&clip));
        let body = self.run_body(rect);
        let shown = body.intersect(&clip);
        if shown.h <= 0.0 {
            return;
        }
        let lines = b.lines();
        let top = self.scroll(&mut b.scroll, body, lines as f32 * cell.y);
        let key = format!("run:{id}");
        self.grid_select(&key, shown, Vec2::new(body.x + pad, top), cell);
        let s = b.screen.lock().unwrap();
        if let Some(why) = b.failed.clone().or_else(|| (!b.alive && s.used() == 0).then(|| "No output".to_string())) {
            let fitted = self.fit(&why, size, Font::Text, body.w - pad * 2.0);
            self.text_in(&fitted, Rect { x: body.x + pad, h: cell.y, ..body }, size, if b.failed.is_some() { AMBER } else { DIM }, Font::Text, Some(shown));
            self.describe(format!("run-out:{id}"), accesskit::Role::Terminal, why, shown);
            return;
        }
        term_view::paint(self, &key, &s, body, shown, top, &term_view::Look { size, cell, pad, rows: ROWS, lit: typing });
        self.describe(format!("run-out:{id}"), accesskit::Role::Terminal, term_view::tail(&s, ROWS), shown);
        if b.alive {
            self.hint(shown, if typing { "Esc gives the keyboard back to the message box" } else { "Click to type into it" });
        }
        self.scroll_cue((b.scroll.content - body.h - b.scroll.pos).max(0.0), b.scroll.content, Rect { w: body.w - self.px(S8), ..body }.intersect(&shown));
    }

    pub fn take_run(&mut self, id: u64) -> Option<Term> {
        let at = self.runs.iter().position(|b| b.id() == id)?;
        self.runs.remove(at).term
    }

    pub fn run_again(&mut self, id: u64, folder: Result<&Path, String>, shell: &str) {
        if let Some(b) = self.runs.iter_mut().find(|b| b.id() == id) {
            b.start(folder, shell);
        }
    }

    pub fn runs_busy(&self) -> bool {
        self.runs.iter().any(RunBox::running)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Rect = Rect { x: 0.0, y: 0.0, w: 600.0, h: 400.0 };

    fn frame(ui: &mut Ui, scroll: &mut Scroll, src: &str) -> f32 {
        ui.begin(Vec2::new(600.0, 400.0), 1.0, 0.016);
        (ui.runnable, ui.place) = (true, 7);
        ui.tend_runs("a", true, VIEW, scroll);
        let h = ui.markdown_height(src, 13.0, 500.0);
        let y = ui.scroll(scroll, VIEW, h);
        assert_eq!(ui.markdown(src, Vec2::new(20.0, y), 13.0, TEXT, 500.0, VIEW), h, "the measured and the drawn height agree");
        let spare = ui.input.scroll;
        ui.end();
        ui.input.scroll = 0.0;
        spare
    }

    fn rect(ui: &Ui, key: &str) -> Rect {
        ui.access.iter().find(|a| a.key.starts_with(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"))
    }

    fn print(ui: &Ui, lines: usize) {
        let mut s = ui.runs[0].screen.lock().unwrap();
        vte::Parser::new().advance(&mut *s, "out\r\n".repeat(lines).as_bytes());
    }

    #[test]
    fn a_run_opens_under_its_block_grows_to_a_limit_and_then_scrolls_inside() {
        let src = "before\n\n```sh\necho one\n```\n\nafter";
        let (mut ui, mut scroll) = (Ui::new(), Scroll::default());
        frame(&mut ui, &mut scroll, src);
        let bare = scroll.content;
        let run = rect(&ui, "run:");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(run.x + 5.0, run.y + 5.0)), true);
        frame(&mut ui, &mut scroll, src);
        let ask = ui.run.take().expect("the button asks for a run");
        assert_eq!(ask.script, "echo one");
        ui.open_run("a", &ask, Err("not here".into()), "");
        (0..60).for_each(|_| _ = frame(&mut ui, &mut scroll, src));
        assert!(scroll.content > bare + 40.0 && rect(&ui, "run-head").y >= run.y + 20.0, "the box takes its room under the block");
        assert!(ui.access.iter().any(|a| a.key.starts_with("run-out") && a.label == "not here"));
        (ui.runs[0].failed, ui.runs[0].alive) = (None, true);
        print(&ui, 3);
        (0..60).for_each(|_| _ = frame(&mut ui, &mut scroll, src));
        let short = ui.runs[0].h;
        print(&ui, 40);
        (0..60).for_each(|_| _ = frame(&mut ui, &mut scroll, src));
        let tall = ui.runs[0].h;
        assert!(tall > short && ui.runs[0].lines() > ROWS && rect(&ui, "run-out").h <= ROWS as f32 * 16.0 + 1.0);
        let out = rect(&ui, "run-out");
        ui.input.cursor = Some(Vec2::new(out.x + 40.0, out.y + 20.0));
        ui.input.scroll = 1.0;
        assert_eq!(frame(&mut ui, &mut scroll, src), 0.0);
        assert!(ui.runs[0].scroll.target > 0.0 && scroll.target == 0.0, "the wheel scrolls the box first");
        ui.runs[0].scroll = Scroll::default();
        ui.input.scroll = -1.0;
        frame(&mut ui, &mut scroll, src);
        assert_eq!(ui.runs[0].scroll.target, 0.0, "at its end the wheel is left to the chat");
        ui.input.pressed = true;
        frame(&mut ui, &mut scroll, src);
        assert_eq!(ui.typing, Some(ui.runs[0].id()), "a click gives it the keyboard");
        ui.input.keys = vec![Key::Named(NamedKey::Escape)];
        ui.begin(Vec2::new(600.0, 400.0), 1.0, 0.016);
        ui.tend_runs("a", true, VIEW, &mut scroll);
        assert!(ui.typing.is_none() && ui.input.keys.is_empty(), "Esc gives it back and closes nothing else");
        ui.runs[0].closing = true;
        (0..60).for_each(|_| _ = frame(&mut ui, &mut scroll, src));
        assert!(ui.runs.is_empty() && scroll.content == bare, "a closed box leaves no room behind");
    }

    #[test]
    fn output_pushes_what_is_under_the_box_down_until_the_box_reaches_the_end_of_the_view() {
        let at = |y: f32, h: f32| Rect { x: 0.0, y, w: 100.0, h };
        assert_eq!(pushed(at(100.0, 50.0), VIEW, 16.0), 16.0, "there is room below, so what is above stays put");
        assert_eq!(pushed(at(300.0, 90.0), VIEW, 16.0), 10.0);
        assert_eq!(pushed(at(300.0, 100.0), VIEW, 16.0), 0.0, "a box at the bottom edge keeps its last line in view");
        assert_eq!(pushed(at(380.0, 90.0), VIEW, 16.0), 16.0, "a box the reader scrolled half away moves nothing");
        assert_eq!(pushed(at(-20.0, 90.0), VIEW, 16.0), 0.0, "text under a box that starts above the view stays put");
    }
}
