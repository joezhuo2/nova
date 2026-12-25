use super::*;
use crate::agents::git::Ci;
use crate::review::{self, Draft, File, Kept, Pull, Said, Sent, Thread};
use crate::ui::{ADDED, AMBER, REMOVED};
use std::sync::Arc;

pub(super) const SIZE: [f32; 2] = [1500.0, 1100.0];
const STORE: &str = "reviews.json";
const SAVE_SECS: f32 = 1.0;
const CHECKS: usize = 8;
const COMMENT: &str = "\u{E90A}";
const DELETE: &str = "\u{E74D}";

enum Node {
    Over,
    Dir(String),
    File(usize),
}

#[derive(Default)]
struct Tree {
    of: Option<Arc<Pull>>,
    nodes: Vec<Node>,
    talks: HashMap<String, usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Typing {
    Comment,
    Message,
}

#[derive(Default)]
pub struct Card {
    pub(super) hub: review::Hub,
    kept: Option<review::All>,
    repo: String,
    number: u64,
    home: PathBuf,
    pick: Option<String>,
    list: Scroll,
    diff: Scroll,
    over: Scroll,
    inputs: Option<[usize; 2]>,
    typing: Option<Typing>,
    finishing: bool,
    dragging: bool,
    reveal: bool,
    opened: HashSet<String>,
    dirty: Option<f32>,
    anchor: u32,
    warned: bool,
    aside: Option<String>,
    tree: Tree,
}

enum Bed<'a> {
    Talk(&'a Thread),
    Note(usize),
    Write,
}

enum Do {
    Edit(usize),
    Delete(usize),
    Move(usize),
    Add,
    Cancel,
    Fold(String),
}

pub(super) struct Chip<'a> {
    pub key: &'a str,
    pub word: &'a str,
    pub tip: &'a str,
    pub off: Option<&'a str>,
    pub on: bool,
}

pub(super) fn chip(ui: &mut Ui, c: Chip, right: f32, row: Rect, view: Rect) -> (Rect, bool) {
    let small = ui.px(12.0);
    let w = ui.measure(c.word, small, Font::Text) + ui.px(S24);
    let at = Rect::new(right - w, row.y + ui.px(S4), w, row.h - ui.px(S8));
    let shown = at.intersect(&view);
    let hot = c.off.is_none() && ui.hovered(shown);
    ui.fill(shown, ui.px(ROUND), if c.on { SELECTED } else if hot { KEY_HOVER } else { super::super::KEY });
    let size = if c.off.is_none() { small * ui.squeeze(c.key, at) } else { small };
    let tw = ui.measure(c.word, size, Font::Text);
    let tone = if c.off.is_some() { [DIM[0], DIM[1], DIM[2], 110] } else { TEXT };
    ui.text_in(c.word, Rect { x: at.x + (w - tw) * 0.5, ..at }, size, tone, Font::Text, Some(view));
    let tip = c.off.unwrap_or(c.tip);
    if !tip.is_empty() {
        ui.hint(shown, tip);
    }
    let node = ui.access.len();
    ui.describe(c.key, Role::Button, if tip.is_empty() { c.word.to_string() } else { format!("{}. {tip}", c.word) }, shown);
    ui.access[node].value = c.off.map(|_| "unavailable".into()).or(c.on.then(|| "selected".into()));
    (at, c.off.is_none() && ui.clicked(shown))
}

pub(super) fn text_box(ui: &mut Ui, input: usize, at: Rect, view: Rect, typing: bool, ghost: &str, key: &str) -> bool {
    let (size, pad) = (ui.px(13.0), ui.px(S8));
    let shown = at.intersect(&view);
    ui.fill(shown, ui.px(ROUND), if typing || ui.hovered(shown) { KEY_HOVER } else { super::super::KEY });
    let inner = Rect::new(at.x + pad, at.y + pad, at.w - pad * 2.0, at.h - pad * 2.0);
    let text = ui.inputs[input].text();
    if text.is_empty() {
        let said = ui.fit(ghost, size, Font::Text, inner.w);
        ui.text_in(&said, Rect { x: inner.x + ui.caret_room(), h: (size * LINE).round(), ..inner }, size, DIM, Font::Text, Some(shown));
    }
    let node = ui.access.len();
    ui.describe(key, Role::TextInput, ghost, shown);
    ui.access[node].value = Some(ui.spoken(input));
    if inner.within(&view) && typing {
        ui.input_field(input, inner, size);
    } else if shown.h > 0.0 {
        let area = inner.intersect(&view);
        if typing {
            ui.input_field(input, area, size);
        } else {
            let (keys, wheel) = (std::mem::take(&mut ui.input.keys), std::mem::take(&mut ui.input.scroll));
            ui.field(input, area, size, false);
            (ui.input.keys, ui.input.scroll) = (keys, wheel);
        }
    } else if typing {
        let solid = std::mem::replace(&mut ui.alpha, 0.0);
        ui.input_field(input, Rect { y: view.y, ..inner }, size);
        ui.alpha = solid;
    }
    ui.clicked(shown)
}

fn box_height(ui: &mut Ui, input: usize, [least, most]: [usize; 2]) -> f32 {
    let line = (ui.px(13.0) * LINE).round();
    ui.inputs[input].lines().clamp(least, most) as f32 * line + ui.px(S16)
}

fn heading(d: &Draft) -> String {
    match d.start.filter(|s| *s < d.line) {
        Some(s) => format!("{} {s} to {}", if d.left { "Old lines" } else { "Lines" }, d.line),
        None => format!("{} {}", if d.left { "Old line" } else { "Line" }, d.line),
    }
}

fn lost(p: &Pull, d: &Draft) -> String {
    match review::file(p, &d.path) {
        Some(_) => format!("New commits changed its place. It was on: {}", d.text.trim()),
        None => format!("{} is not in this diff any more", review::safe(d.path.rsplit('/').next().unwrap_or_default())),
    }
}

fn web_only(ui: &mut Ui) {
    ui.link.take_if(|l| !l.starts_with("https://") && !l.starts_with("http://"));
    ui.preview = None;
}

fn said_height(ui: &mut Ui, s: &Said, w: f32, near: bool) -> f32 {
    ui.px(ROW_LIST) + ui.tall(&s.text, ui.px(13.0), w, true, near) + ui.px(S8)
}

fn say(ui: &mut Ui, who: &str, side: &str, text: &str, at: Rect, view: Rect) -> f32 {
    let (size, small, head) = (ui.px(13.0), ui.px(12.0), ui.px(ROW_LIST));
    let row = Rect { h: head, ..at };
    let shown = ui.fit(who, small, Font::Title, at.w * 0.6);
    let w = ui.text_in(&shown, row, small, TEXT, Font::Title, Some(view));
    let side = ui.fit(side, small, Font::Text, (at.w - w - ui.px(S8)).max(0.0));
    ui.text_in(&side, Rect { x: at.x + w + ui.px(S8), ..row }, small, DIM, Font::Text, Some(view));
    let h = ui.markdown(text, Vec2::new(at.x, at.y + head), size, TEXT, at.w, view);
    web_only(ui);
    head + h + ui.px(S8)
}

fn tight(ui: &mut Ui, area: Rect) -> bool {
    let words = review::EVENTS.iter().map(|e| e.0).chain(["Load new commits", "Submit anyway"]);
    words.map(|w| ui.measure(w, ui.px(12.0), Font::Text) + ui.px(S32)).sum::<f32>() > area.w
}

impl Card {
    fn id(&self) -> String {
        format!("{}#{}", self.repo, self.number)
    }

    pub(super) fn title(&self) -> String {
        format!("{} #{}", crate::privacy::repo(&self.repo), self.number)
    }

    pub(super) fn typing_key(&self) -> Option<&'static str> {
        self.typing.map(|t| if t == Typing::Comment { "review-comment" } else { "review-message" })
    }

    fn mine(&mut self) -> &mut Kept {
        let id = self.id();
        self.kept.get_or_insert_with(Default::default).entry(id).or_default()
    }

    fn change(&mut self, time: f32, f: impl FnOnce(&mut Kept)) {
        let k = self.mine();
        f(k);
        k.at = crate::context::now();
        self.dirty.get_or_insert(time);
    }

    fn save(&mut self, wait: bool) {
        if self.dirty.take().is_some() || review::unsaved(STORE).is_some() {
            review::keep(STORE, review::render(self.kept.get_or_insert_with(Default::default)), wait);
        }
    }

    pub(super) fn flush(&mut self, ui: &Ui, demo: bool) {
        self.read_inputs(ui);
        if !demo {
            self.save(true);
        }
    }

    fn read_inputs(&mut self, ui: &Ui) {
        let Some([comment, message]) = self.inputs.filter(|_| self.number > 0) else { return };
        let (comment, message) = (ui.inputs[comment].text(), ui.inputs[message].text());
        let k = self.mine();
        let moved = k.message != message || k.open.as_ref().is_some_and(|o| o.0.body != comment);
        if moved {
            self.change(ui.time, |k| {
                k.message = message;
                k.open.iter_mut().for_each(|o| o.0.body = comment.clone());
            });
        }
    }

    fn fill(&mut self, ui: &mut Ui) {
        self.anchor = self.mine().open.as_ref().map_or(0, |o| o.0.start.unwrap_or(o.0.line));
        let [comment, message] = *self.inputs.get_or_insert_with(|| [ui.new_input(), ui.new_input()]);
        let (body, said) = {
            let k = self.mine();
            (k.open.as_ref().map_or(String::new(), |o| o.0.body.clone()), k.message.clone())
        };
        ui.set_input(comment, &body);
        ui.set_input(message, &said);
    }

    fn refill(&mut self, ui: &mut Ui) {
        let Some([comment, message]) = self.inputs else { return };
        let k = self.mine();
        let (body, said) = (k.open.as_ref().map_or(String::new(), |o| o.0.body.clone()), k.message.clone());
        for (input, text) in [(comment, body), (message, said)] {
            if ui.inputs[input].text() != text {
                ui.set_input(input, &text);
            }
        }
    }

    fn compose(&mut self, ui: &mut Ui, d: Draft, editing: Option<usize>) {
        self.read_inputs(ui);
        let old = self.mine().open.take();
        let mut d = d;
        if let Some((o, was)) = old.filter(|o| !o.0.body.trim().is_empty()) {
            match was {
                Some(i) => {
                    if let Some(x) = self.mine().drafts.get_mut(i) {
                        x.body = o.body;
                    }
                }
                None if editing.is_none() && o.path == d.path => d.body = o.body,
                None => {
                    self.aside = Some(review::safe(&crate::privacy::file(&o.path)));
                    self.mine().drafts.push(o);
                }
            }
        }
        if let Some([comment, _]) = self.inputs {
            ui.set_input(comment, &d.body);
        }
        self.anchor = d.start.unwrap_or(d.line);
        self.change(ui.time, |k| k.open = Some((d, editing)));
        (self.typing, self.reveal) = (Some(Typing::Comment), true);
    }

    fn plant(&mut self, p: &Arc<Pull>) {
        if self.tree.of.as_ref().is_some_and(|o| Arc::ptr_eq(o, p)) {
            return;
        }
        let (mut nodes, mut last) = (vec![Node::Over], "");
        for (i, f) in p.files.iter().enumerate() {
            let dir = review::folder(&f.path);
            if dir != last {
                nodes.push(Node::Dir(dir.into()));
                last = dir;
            }
            nodes.push(Node::File(i));
        }
        let mut talks = HashMap::new();
        p.threads.iter().for_each(|t| *talks.entry(t.path.clone()).or_default() += 1);
        self.tree = Tree { of: Some(p.clone()), nodes, talks };
        if p.whole && self.pick.as_ref().is_some_and(|x| !p.files.iter().any(|f| f.path == *x)) {
            self.pick = None;
        }
    }
}

impl Shell {
    pub fn open_pull(&mut self, ui: &mut Ui, repo: &str, number: u64, home: PathBuf) {
        let demo = self.repos.demo.is_some();
        let c = &mut self.code.review;
        c.read_inputs(ui);
        let mut bad = None;
        if c.kept.is_none() {
            let text = if demo { None } else { review::fetch(STORE).unwrap_or_else(|e| { bad = Some(e); None }) };
            c.kept = Some(text.map_or(Default::default(), |t| review::parse(&t)));
        }
        if (c.repo.as_str(), c.number) != (repo, number) {
            (c.repo, c.number, c.pick, c.finishing) = (repo.into(), number, None, false);
            (c.list, c.diff, c.over, c.typing) = (Scroll::default(), Scroll::default(), Scroll::default(), None);
            c.opened.clear();
        }
        c.home = home;
        c.fill(ui);
        self.load_pull();
        self.focus_on(ui, "", Panel { pull: true, ..Panel::default() });
        if bad.is_some() {
            (self.notice_ok, self.notice) = (false, bad);
        }
    }

    fn load_pull(&mut self) {
        let c = &self.code.review;
        review::load(&c.hub, &c.repo, c.number, self.repos.demo.is_some() || cfg!(test));
    }

    pub(super) fn tend_pull(&mut self, ui: &mut Ui) {
        let demo = self.repos.demo.is_some();
        let mut c = &mut self.code.review;
        if c.number == 0 {
            return;
        }
        c.read_inputs(ui);
        let (pull, ended) = {
            let mut l = review::lock(&c.hub);
            (l.pull.clone(), std::mem::take(&mut l.ended))
        };
        if let Some(p) = pull.filter(|p| p.whole && c.mine().commit != p.commit) {
            let was = std::mem::replace(&mut c.mine().commit, p.commit.clone());
            c.change(ui.time, |k| {
                k.drafts.iter_mut().chain(k.open.iter_mut().map(|o| &mut o.0)).chain(k.posted.iter_mut().flat_map(|p| &mut p.1)).for_each(|d| review::settle(&p, d));
            });
            let k = c.mine();
            if k.sent == Sent::Moved {
                k.sent = if k.posted.is_empty() { Sent::No } else { Sent::Unsure };
            }
            let (all, lost) = (k.drafts.len(), k.drafts.iter().filter(|d| d.lost).count());
            c.anchor = c.mine().open.as_ref().map_or(0, |o| o.0.start.unwrap_or(o.0.line));
            if !was.is_empty() && all > 0 {
                let said = match lost {
                    0 => "Your comments moved with their lines".to_string(),
                    1 => "1 comment lost its line and needs a new place".into(),
                    n => format!("{n} comments lost their line and need a new place"),
                };
                (self.notice_ok, self.notice) = (lost == 0, Some(format!("The branch has new commits. {said}")));
            }
        }
        for (id, sent) in ended {
            let (here, done) = (id == c.id(), sent == Sent::Done);
            let again = c.kept.as_ref().and_then(|k| k.get(&id)).is_some_and(|k| k.posted.len() > 1);
            let first = if again { ". The first one may already be there" } else { "" };
            let seen = here && self.open && self.panels.iter().any(|p| p.pull && !p.closing);
            let said = match &sent {
                Sent::Done => Some(format!("Your review of {id} is on GitHub")),
                _ if seen => None,
                Sent::Failed(e) => Some(format!("Your review of {id} was not sent. {e}{first}")),
                Sent::Moved => Some(format!("Your review of {id} was not sent: the branch got new commits{first}")),
                _ => Some(format!("{}, so your review of {id} may or may not be there. Open it to choose", review::SILENT)),
            };
            if let Some(said) = said {
                (self.notice_ok, self.notice) = (done, Some(said));
            }
            if let Some(k) = c.kept.as_mut().and_then(|k| k.get_mut(&id)) {
                k.end(sent);
                k.at = crate::context::now();
            }
            c.dirty = Some(f32::MIN);
            if done && here {
                c.refill(ui);
                if c.mine().message.is_empty() {
                    c.finishing = false;
                    c.typing.take_if(|t| *t == Typing::Message);
                }
                self.load_pull();
            }
            c = &mut self.code.review;
        }
        if let Some(path) = c.aside.take() {
            (self.notice_ok, self.notice) = (true, Some(format!("The comment you began in {path} is kept with your review")));
        }
        let bad = review::unsaved(STORE);
        if let Some(e) = bad.as_ref().filter(|_| !c.warned) {
            (self.notice_ok, self.notice) = (false, Some(e.clone()));
        }
        c.warned = bad.is_some();
        let c = &mut self.code.review;
        if !demo && c.dirty.is_some_and(|t| ui.time - t > SAVE_SECS) {
            c.save(false);
        }
    }

    pub(super) fn pull_chips(&mut self, ui: &mut Ui, row: Rect, pin: Rect) -> Rect {
        let (title, busy) = (self.code.review.title(), review::lock(&self.code.review.hub).busy);
        let small = ui.px(13.0);
        let mut at = pin;
        for (key, icon, tip) in [("review-web", GLOBE, "Open on GitHub"), ("review-again", REFRESH, "Load it again")] {
            at = Rect { x: at.x - ui.px(S32), ..pin };
            let hit = ui.button(at);
            ui.press_icon(key, at, icon, small, DIM);
            ui.hint(at, tip);
            ui.describe(key, Role::Button, format!("{tip}, {title}"), at.intersect(&row));
            if hit && key == "review-web" {
                ui.link = Some(format!("https://github.com/{}/pull/{}", self.code.review.repo, self.code.review.number));
            } else if hit && !busy {
                self.load_pull();
            }
        }
        at
    }

    pub(super) fn pull_card(&mut self, ui: &mut Ui, area: Rect, focused: bool) -> Option<Action> {
        let (pull, busy, error) = {
            let l = review::lock(&self.code.review.hub);
            (l.pull.clone(), l.busy, l.error.clone())
        };
        let sent = self.code.review.mine().sent.clone();
        let Some(p) = pull else {
            let well = ui.well(area);
            let view = Rect { x: well.x + ui.px(S8), w: well.w - ui.px(S16), ..well };
            let row = Rect { h: ui.px(ROW), ..view };
            match error {
                Some(e) => {
                    let h = ui.wrapped_height(&e, ui.px(13.0), view.w);
                    ui.wrapped(&e, Vec2::new(view.x, view.y), ui.px(13.0), TEXT, Font::Text, view.w, Some(view));
                    ui.describe("review-error", Role::Label, e, Rect { h, ..view });
                    let c = Chip { key: "review-retry", word: "Try again", tip: "", off: None, on: false };
                    let w = ui.measure(c.word, ui.px(12.0), Font::Text) + ui.px(S24);
                    if chip(ui, c, view.x + w, Rect { y: view.y + h + ui.px(S4), ..row }, view).1 {
                        self.load_pull();
                    }
                }
                None => {
                    ui.loading("Loading the pull request…", row, ui.px(13.0), DIM, Some(view));
                    ui.describe("review-loading", Role::Label, "Loading the pull request…", row);
                }
            }
            return None;
        };
        self.code.review.plant(&p);
        if self.code.review.typing == Some(Typing::Comment) {
            let c = &mut self.code.review;
            let of = c.mine().open.as_ref().map(|o| o.0.path.clone());
            c.typing.take_if(|_| of.is_none_or(|x| review::file(&p, &x).map(|f| &f.path) != c.pick.as_ref()));
        }
        let keyed = focused && self.code.review.typing.is_none();
        if focused && !keyed && ui.key(NamedKey::Escape) {
            let c = &mut self.code.review;
            c.typing = None;
            if c.mine().open.as_ref().is_some_and(|o| o.0.body.trim().is_empty()) {
                c.change(ui.time, |k| k.open = None);
            }
        }
        let list_w = (area.w * 0.26).clamp(ui.px(168.0), ui.px(300.0));
        let gap = ui.px(S32 + S16);
        self.pull_files(ui, &p, busy, Rect { w: list_w, ..area }, keyed);
        let right = Rect { x: area.x + list_w + gap, w: area.w - list_w - gap, ..area };
        let foot = self.pull_foot_height(ui, &p, &sent, &error, right);
        let body = Rect { h: (right.h - foot).max(0.0), ..right };
        let file = self.code.review.pick.clone().and_then(|x| review::file(&p, &x));
        match file {
            _ if body.h < ui.px(ROW) * 3.0 => _ = self.code.review.typing.take_if(|t| *t == Typing::Comment),
            Some(f) => self.pull_file(ui, &p, f, body, focused, keyed),
            None => self.pull_over(ui, &p, body, focused, keyed),
        }
        self.pull_foot(ui, &p, &sent, &error, Rect { y: right.y + right.h - foot, h: foot, ..right }, focused)
    }

    fn pull_files(&mut self, ui: &mut Ui, p: &Arc<Pull>, busy: bool, area: Rect, keyed: bool) {
        let c = &mut self.code.review;
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW_LIST));
        let view = ui.well(area);
        let extra = (!p.whole || p.files.len() < p.changed) as usize;
        let nodes = c.tree.nodes.len();
        let picked = |n: &Node, pick: &Option<String>| match n {
            Node::Over => pick.is_none(),
            Node::Dir(_) => false,
            Node::File(i) => pick.as_deref() == Some(p.files[*i].path.as_str()),
        };
        let step = if keyed && !ui.input.mods.alt_key() { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        let mut go = None;
        if step != 0 {
            let mut at = c.tree.nodes.iter().position(|n| picked(n, &c.pick)).unwrap_or(0) as i32 + step;
            while c.tree.nodes.get(at.max(0) as usize).is_some_and(|n| matches!(n, Node::Dir(_))) {
                at += step;
            }
            if (0..nodes as i32).contains(&at) {
                go = Some(at as usize);
                let y = at as f32 * row;
                c.list.target = c.list.target.min(y).max(y + row - view.h);
            }
        }
        let top = ui.scroll_top(&mut c.list, view, (nodes + extra) as f32 * row);
        let first = (((view.y - top) / row).floor().max(0.0) as usize).min(nodes);
        let last = (((view.y + view.h - top) / row).ceil().max(0.0) as usize).min(nodes);
        let seen = |k: &Kept, f: &File| k.viewed.get(&f.path) == Some(&f.sha);
        let mut mark = None;
        for i in first..last {
            let r = Rect::new(view.x, top + i as f32 * row, view.w, row);
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let label = Rect { x: r.x + ui.px(S8), w: r.w - ui.px(S16), ..r };
            if let Node::Dir(dir) = &c.tree.nodes[i] {
                let dir = if dir.is_empty() { String::new() } else { review::safe(&crate::privacy::place(Path::new(dir))) };
                let name = if dir.is_empty() { "/" } else { dir.as_str() };
                let mut said = ui.fit(name, small, Font::Text, label.w);
                if said != name {
                    let tail = name.rsplit_once('/').map_or(name, |t| t.1);
                    said = ui.fit(&format!("…/{tail}"), small, Font::Text, label.w);
                    ui.hint_row(shown, shown, name);
                }
                ui.text_in(&said, label, small, DIM, Font::Text, Some(view));
                ui.describe(format!("review-dir:{i}"), Role::Label, name, shown);
                continue;
            }
            let on = picked(&c.tree.nodes[i], &c.pick);
            if on || ui.hovered(shown) {
                ui.fill(shown, ui.px(ROUND), if on { SELECTED } else { HOVER });
            }
            let Node::File(n) = c.tree.nodes[i] else {
                let k = c.kept.get_or_insert_with(Default::default).entry(format!("{}#{}", c.repo, c.number)).or_default();
                let done = p.files.iter().filter(|f| seen(k, f)).count();
                let side = if p.files.is_empty() { String::new() } else { ui.counted(&format!("review:viewed:{}#{}", c.repo, c.number), [done as f64, p.files.len() as f64], |[n, all]| format!("{n}/{all} viewed")) };
                let sw = ui.measure(&side, small, Font::Text);
                ui.text_in("Overview", label, size, TEXT, Font::Text, Some(view));
                if ui.measure("Overview", size, Font::Text) + sw + ui.px(S8) < label.w {
                    ui.text_in(&side, Rect { x: label.x + label.w - sw, ..label }, small, DIM, Font::Text, Some(view));
                }
                let node = ui.access.len();
                ui.describe("review-over", Role::Tab, format!("Overview, {side}"), shown);
                ui.access[node].value = on.then(|| "selected".into());
                if ui.clicked(shown) {
                    go = Some(i);
                }
                continue;
            };
            let f = &p.files[n];
            let k = c.mine();
            let (viewed, notes) = (seen(k, f), k.drafts.iter().chain(k.open.iter().filter(|o| o.1.is_none()).map(|o| &o.0)).filter(|d| d.path == f.path).count());
            let talks = notes + c.tree.talks.get(&f.path).copied().unwrap_or(0);
            let tick = Rect::new(label.x, r.y + ((row - ui.px(16.0)) * 0.5).round(), ui.px(16.0), ui.px(16.0));
            if tick.within(&view) {
                if on {
                    ui.fill(tick, ui.px(6.0), super::super::KEY);
                }
                ui.checkbox(&format!("review-seen:{}", f.path), tick, viewed, false);
            }
            let mut right = label.x + label.w;
            for (n, sign, tone) in [(f.removed, '−', REMOVED), (f.added, '+', ADDED)] {
                if n > 0 {
                    let text = format!("{sign}{n}");
                    let w = ui.measure(&text, small, Font::Text);
                    ui.text_in(&text, Rect { x: right - w, w, ..label }, small, tone, Font::Text, Some(view));
                    right -= w + ui.px(S4);
                }
            }
            if talks > 0 {
                let w = ui.measure(COMMENT, small, Font::Icon);
                ui.text_in(COMMENT, Rect { x: right - w, w, ..label }, small, if notes > 0 { AMBER } else { DIM }, Font::Icon, Some(view));
                right -= w + ui.px(S4);
            }
            let path = review::safe(&crate::privacy::file(&f.path));
            let name = path.rsplit_once('/').map_or(path.as_str(), |n| n.1);
            let x = tick.x + tick.w + ui.px(S8);
            let said = ui.fit(name, size, Font::Text, (right - x).max(0.0));
            ui.text_in(&said, Rect { x, ..label }, size, if viewed && !on { DIM } else { TEXT }, Font::Text, Some(view));
            let talk = if talks > 0 { format!("\n{}", inspect::plural(talks, "comment")) } else { String::new() };
            ui.hint_row(shown, shown, &format!("{path}\n+{} −{}{talk}", f.added, f.removed));
            let hit = Rect { w: x - r.x, ..r }.intersect(&view);
            let node = ui.access.len();
            ui.describe(format!("review-file:{}", f.path), Role::Tab, format!("{path}, {} added, {} removed", f.added, f.removed), Rect { x, w: r.x + r.w - x, ..r }.intersect(&view));
            ui.access[node].value = on.then(|| "selected".into());
            ui.describe(format!("review-view:{}", f.path), Role::CheckBox, format!("Viewed {path}"), hit);
            ui.access[node + 1].value = Some(if viewed { "on" } else { "off" }.into());
            if ui.clicked(hit) {
                mark = Some(n);
            } else if ui.clicked(shown) {
                go = Some(i);
            }
        }
        if extra > 0 {
            let r = Rect::new(view.x + ui.px(S8), top + nodes as f32 * row, view.w - ui.px(S16), row);
            if !p.whole && busy {
                ui.loading("Loading the files…", r, small, DIM, Some(view));
            } else {
                let said = if p.whole { format!("{} more files are only on GitHub", p.changed - p.files.len()) } else { "The files did not load".into() };
                let said = ui.fit(&said, small, Font::Text, r.w);
                ui.text_in(&said, r, small, DIM, Font::Text, Some(view));
                ui.hint(r.intersect(&view), &said);
            }
        }
        ui.scroll_cue(c.list.pos, c.list.content, view);
        if let Some(i) = go {
            let to = if let Node::File(n) = c.tree.nodes[i] { Some(p.files[n].path.clone()) } else { None };
            if to != c.pick {
                (c.pick, c.diff) = (to, Scroll::default());
            }
        }
        if let Some(n) = mark {
            c.see(ui.time, &p.files[n]);
        }
    }

    fn pull_file(&mut self, ui: &mut Ui, p: &Arc<Pull>, f: &File, area: Rect, focused: bool, keyed: bool) {
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let bar = Rect { h: row, ..area };
        let viewed = self.code.review.mine().viewed.get(&f.path) == Some(&f.sha);
        let vw = ui.measure("Viewed", small, Font::Text);
        let box_w = ui.px(16.0);
        let hit = Rect { x: bar.x + bar.w - vw - box_w - ui.px(S8), w: vw + box_w + ui.px(S8), ..bar };
        ui.checkbox("review-seen", Rect::new(hit.x, bar.y + ((row - box_w) * 0.5).round(), box_w, box_w), viewed, false);
        ui.text_in("Viewed", Rect { x: hit.x + box_w + ui.px(S8), ..bar }, small, if ui.hovered(hit) || viewed { TEXT } else { DIM }, Font::Text, Some(bar));
        ui.hint(hit, "Marks this version of the file as viewed (V)");
        let node = ui.access.len();
        ui.describe("review-viewed", Role::CheckBox, "Viewed, V", hit);
        ui.access[node].value = Some(if viewed { "on" } else { "off" }.into());
        let letter = |ui: &mut Ui, l: &str| {
            let at = ui.input.keys.iter().position(|k| matches!(k, Key::Text(t) if t.eq_ignore_ascii_case(l)));
            at.filter(|_| keyed).map(|i| ui.input.keys.remove(i)).is_some()
        };
        if ui.clicked(hit) || letter(ui, "v") {
            self.code.review.see(ui.time, f);
        }
        let word = if self.config.diff_split { "Side by side" } else { "Unified" };
        let (split, turn) = chip(ui, Chip { key: "review-split", word, tip: "Switches between one column and two", off: None, on: false }, hit.x - ui.px(S12), bar, bar);
        if turn {
            self.config.diff_split ^= true;
            self.config.save();
        }
        let counts = [(format!("+{}", f.added), ADDED), (format!("−{}", f.removed), REMOVED)];
        let cw: f32 = counts.iter().map(|c| ui.measure(&c.0, small, Font::Text) + ui.px(S8)).sum();
        let path = review::safe(&crate::privacy::file(&f.path));
        let name = if f.old.is_empty() || f.old == path { path } else { format!("{} → {path}", f.old) };
        let room = split.x - bar.x - ui.px(S16) - cw;
        let mut said = name.clone();
        if ui.measure(&said, size, Font::Mono) > room {
            let whole: Vec<char> = name.chars().collect();
            let fits = (room / ui.measure("M", size, Font::Mono).max(1.0)).floor().max(2.0) as usize;
            said = std::iter::once('…').chain(whole[whole.len().saturating_sub(fits - 1)..].iter().copied()).collect();
            ui.hint(Rect { w: room, ..bar }, &name);
        }
        let mut x = bar.x + ui.text_in(&said, bar, size, TEXT, Font::Mono, Some(bar)) + ui.px(S8);
        for (text, tone) in counts.into_iter().filter(|c| c.0.chars().skip(1).ne(['0'])) {
            x += ui.text_in(&text, Rect { x, ..bar }, small, tone, Font::Text, Some(bar)) + ui.px(S8);
        }
        ui.describe("review-path", Role::Label, format!("{name}, {} added, {} removed", f.added, f.removed), Rect { w: x - bar.x, ..bar });
        let mut card = Rect { y: area.y + row + ui.px(S12), h: (area.h - row - ui.px(S12)).max(0.0), ..area };
        if !f.note.is_empty() {
            let h = ui.wrapped_height(f.note, size, card.w);
            ui.wrapped(f.note, Vec2::new(card.x, card.y), size, DIM, Font::Text, card.w, Some(card));
            ui.describe("review-note", Role::Label, f.note, Rect { h, ..card });
            card = Rect { y: card.y + h + ui.px(S16), h: (card.h - h - ui.px(S16)).max(0.0), ..card };
        }
        if keyed {
            let page = ui.key(NamedKey::PageDown) as i32 - ui.key(NamedKey::PageUp) as i32;
            self.code.review.diff.target += page as f32 * card.h * 0.85;
        }
        if letter(ui, "c") {
            let open = self.code.review.mine().open.as_ref().is_some_and(|o| o.0.path == f.path);
            let first = f.hunks.iter().flat_map(review::walk).find(|l| l.0 != ' ').map(|l| if l.0 == '-' { (l.1, true) } else { (l.2, false) });
            match first {
                _ if open => self.code.review.typing = Some(Typing::Comment),
                Some((line, left)) => {
                    let mut d = Draft::default();
                    review::aim(f, &mut d, None, line, left);
                    self.code.review.compose(ui, d, None);
                }
                None => {}
            }
        }
        if focused && self.code.review.typing == Some(Typing::Comment) && ui.input.mods.alt_key() {
            let step = ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32;
            let shift = ui.input.mods.shift_key();
            self.code.review.reveal |= step != 0;
            self.code.review.nudge(ui.time, f, step, shift);
        }
        let c = &mut self.code.review;
        let (kept, w) = (c.mine().clone(), card.w - ui.measure("00000", ui.px(12.0), Font::Mono) - ui.px(S8));
        let writing = kept.open.as_ref().filter(|o| o.0.path == f.path);
        let mut beds: Vec<(Bed, Option<(u32, bool)>)> = p.threads.iter().filter(|t| t.path == f.path).map(|t| (Bed::Talk(t), t.at)).collect();
        let spot = |d: &Draft| if review::fits(p, d) { review::place(&f.hunks, d.line, d.left) } else { None };
        beds.extend(kept.drafts.iter().enumerate().filter(|(i, d)| d.path == f.path && !writing.is_some_and(|o| o.1 == Some(*i))).map(|(i, d)| (Bed::Note(i), spot(d))));
        if let Some((d, _)) = writing.filter(|_| !c.dragging) {
            beds.push((Bed::Write, spot(d)));
        }
        if f.hunks.is_empty() && beds.is_empty() {
            return;
        }
        let rows = beds.iter().map(|(b, at)| (*at, self.bed_height(ui, p, &kept, b, w, false))).collect();
        let range = writing.filter(|o| !o.0.lost).map(|(d, _)| (d.start.unwrap_or(d.line), d.line, d.left));
        let slots = inspect::Slots { rows, range, ..Default::default() };
        let files = [(f.path.as_str(), f.hunks.as_slice())];
        let d = inspect::Diffs { files: &files, folder: Path::new(""), accepted: None, split: self.config.diff_split, notes: &[], commenting: None, unfolded: &HashSet::new(), texts: &HashMap::new(), foldable: &[], whose: &|_| None, empty: "", slots: Some(&slots) };
        let picked = inspect::diffs(ui, &d, &mut self.code.review.diff, card, 0.0);
        let view = { let b = ui.bleed(card); Rect { x: card.x, w: card.w, y: b.y + ui.px(S8), h: (b.h - ui.px(S16)).max(0.0) } };
        let mut act = None;
        for (k, r) in slots.out.take() {
            if matches!(beds[k].0, Bed::Write) && std::mem::take(&mut self.code.review.reveal) {
                let lead = if r.h + ui.px(ROW) <= view.h { ui.px(ROW) } else { 0.0 };
                let over = (r.y + r.h - view.y - view.h).max(0.0).min((r.y - view.y - lead).max(0.0));
                let under = (r.y - lead - view.y).min(0.0);
                self.code.review.diff.target += over + under;
            }
            let writing = matches!(beds[k].0, Bed::Write) && self.code.review.typing == Some(Typing::Comment);
            if !writing && !r.overlaps(&view) {
                continue;
            }
            let h = self.bed_height(ui, p, &kept, &beds[k].0, r.w, true).min(r.h);
            act = self.bed(ui, p, &kept, &beds[k].0, Rect { h, ..r }, view, focused).or(act);
        }
        self.bed_do(ui, act);
        match picked {
            Some(inspect::DiffPick::Line(_, line, sign)) => {
                let (left, c) = (sign == '-', &mut self.code.review);
                match writing {
                    Some((d, _)) if ui.input.mods.shift_key() && d.left == left && !d.lost => c.reach(ui.time, f, line, left),
                    Some((d, Some(_))) if d.lost => {
                        c.put(ui.time, f, line, left);
                        (c.typing, c.reveal, c.dragging) = (Some(Typing::Comment), true, true);
                    }
                    _ => {
                        let mut d = Draft::default();
                        review::aim(f, &mut d, None, line, left);
                        c.compose(ui, d, None);
                        c.dragging = true;
                    }
                }
            }
            Some(inspect::DiffPick::Reach(line, sign)) if self.code.review.dragging => self.code.review.reach(ui.time, f, line, sign == '-'),
            _ => {}
        }
        self.code.review.dragging &= ui.input.down;
    }

    fn bed_height(&self, ui: &mut Ui, p: &Pull, kept: &Kept, bed: &Bed, w: f32, near: bool) -> f32 {
        let (pad, inner) = (ui.px(S8), w - ui.px(S32));
        match bed {
            Bed::Talk(t) => {
                let (head, open) = (ui.px(ROW_LIST), !t.resolved || self.code.review.opened.contains(&t.id));
                let folds = t.resolved || t.at.is_none();
                let e = if t.resolved { ui.collapse(&format!("review-thread:{}", t.id), open) } else { 1.0 };
                let body: f32 = if e > 0.0 { t.said.iter().map(|s| said_height(ui, s, inner, near)).sum::<f32>() + if t.more > 0 { head } else { 0.0 } } else { 0.0 };
                (body * e) + if folds { head } else { 0.0 } + pad * 2.0
            }
            Bed::Note(i) => {
                let d = &kept.drafts[*i];
                let gone = if review::fits(p, d) { 0.0 } else { ui.px(ROW_LIST) };
                ui.px(ROW_LIST) + gone + ui.tall(&d.body, ui.px(13.0), inner, true, near) + pad * 3.0
            }
            Bed::Write => {
                let h = self.code.review.inputs.map_or(0.0, |i| box_height(ui, i[0], [3, 10]));
                ui.px(ROW_LIST) + h + pad + ui.px(ROW) + pad * 2.0
            }
        }
    }

    fn bed(&mut self, ui: &mut Ui, p: &Pull, kept: &Kept, bed: &Bed, r: Rect, view: Rect, focused: bool) -> Option<Do> {
        let (pad, small, head) = (ui.px(S8), ui.px(12.0), ui.px(ROW_LIST));
        let back = Rect { y: r.y + ui.px(S4), h: r.h - pad, w: r.w - pad, ..r };
        let shown = back.intersect(&view);
        ui.fill(shown, ui.px(ROUND), if matches!(bed, Bed::Talk(_)) { super::super::KEY } else { super::super::NOTE });
        let inner = Rect { x: back.x + ui.px(S12), y: back.y + ui.px(S4), w: r.w - ui.px(S32), h: back.h - pad };
        let clip = inner.intersect(&view);
        let now = crate::context::now();
        let mut act = None;
        match bed {
            Bed::Talk(t) => {
                let mut y = inner.y;
                let open = !t.resolved || self.code.review.opened.contains(&t.id);
                if t.resolved || t.at.is_none() {
                    let row = Rect { y, h: head, ..inner };
                    let about = [if t.resolved { "Resolved" } else { "" }, if t.outdated || t.at.is_none() { t.lines.as_str() } else { "" }, t.said.first().filter(|_| !open).map_or("", |s| s.author.as_str())];
                    let about = [about[0].into(), about[1].into(), if about[2].is_empty() { "".into() } else { crate::privacy::account(about[2]) }];
                    let said = about.into_iter().filter(|s: &std::borrow::Cow<str>| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                    let lead = if t.resolved { ui.px(S16) } else { 0.0 };
                    let hit = row.intersect(&view);
                    if t.resolved {
                        ui.text_in(if open { CHEVRON_DOWN } else { CHEVRON_RIGHT }, row, ui.px(10.0), DIM, Font::Icon, Some(clip));
                        ui.describe(format!("review-thread:{}", t.id), Role::Button, format!("{} a resolved conversation, {said}", if open { "Hide" } else { "Show" }), hit);
                        if ui.clicked(hit) {
                            act = Some(Do::Fold(t.id.clone()));
                        }
                    }
                    let tone = if t.resolved && ui.hovered(hit) { TEXT } else { DIM };
                    let said = ui.fit(&said, small, Font::Text, inner.w - lead);
                    ui.text_in(&said, Rect { x: row.x + lead, ..row }, small, tone, Font::Text, Some(clip));
                    y += head;
                }
                if !t.resolved || ui.collapse(&format!("review-thread:{}", t.id), open) > 0.0 {
                    for (i, s) in t.said.iter().enumerate() {
                        let from = y;
                        y += say(ui, &crate::privacy::account(&s.author), &source_card::since(now, s.at), &s.text, Rect { y, ..inner }, clip);
                        ui.describe(format!("review-said:{}:{i}", t.id), Role::Comment, format!("{}: {}", crate::privacy::account(&s.author), s.text), Rect { y: from, h: y - from, ..inner }.intersect(&clip));
                    }
                    if t.more > 0 {
                        let more = format!("{} more on GitHub", inspect::plural(t.more, "reply").replace("replys", "replies"));
                        ui.text_in(&more, Rect { y, h: head, ..inner }, small, DIM, Font::Text, Some(clip));
                    }
                }
            }
            Bed::Note(i) => {
                let d = &kept.drafts[*i];
                let (stray, here) = (!review::fits(p, d), review::file(p, &d.path).is_some());
                let row = Rect { y: inner.y - ui.px(S4), h: ui.px(ROW), ..inner };
                let asked = format!("review-draft:{i}:{}", kept.at);
                let sure = self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                let bin = icon_chip(ui, &format!("review-delete:{i}"), DELETE, inner.x + inner.w, row, view);
                if sure {
                    ui.fill(bin.intersect(&view), ui.px(ROUND), super::super::DEL_ON);
                }
                ui.hint(bin.intersect(&view), if sure { "Click again to delete this comment" } else { "Delete this comment" });
                ui.describe(format!("review-delete:{i}"), Role::Button, format!("Delete the comment on {}", heading(d)), bin.intersect(&view));
                if ui.clicked(bin.intersect(&view)) {
                    if sure {
                        act = Some(Do::Delete(*i));
                    } else {
                        self.removing = Some((asked, ui.time));
                    }
                }
                let other = if stray {
                    let tip = "Adds this comment to the review's message";
                    let (at, hit) = chip(ui, Chip { key: &format!("review-move:{i}"), word: "To message", tip, off: None, on: false }, bin.x - pad, row, view);
                    act = if hit { Some(Do::Move(*i)) } else { act };
                    if here {
                        let tip = "Then click the number of the line it belongs to";
                        let (at, hit) = chip(ui, Chip { key: &format!("review-place:{i}"), word: "Place it", tip, off: None, on: false }, at.x - ui.px(S4), row, view);
                        act = if hit { Some(Do::Edit(*i)) } else { act };
                        at
                    } else {
                        at
                    }
                } else {
                    let at = icon_chip(ui, &format!("review-edit:{i}"), inspect::EDIT, bin.x - pad, row, view);
                    ui.hint(at.intersect(&view), "Edit this comment");
                    ui.describe(format!("review-edit:{i}"), Role::Button, format!("Edit the comment on {}", heading(d)), at.intersect(&view));
                    act = if ui.clicked(at.intersect(&view)) { Some(Do::Edit(*i)) } else { act };
                    at
                };
                let who = if stray { "Not sent yet".into() } else { format!("{} · not sent yet", heading(d)) };
                let who = ui.fit(&who, small, Font::Text, other.x - inner.x - pad);
                ui.text_in(&who, row, small, AMBER, Font::Text, Some(clip));
                let mut y = inner.y + head;
                if stray {
                    let (whole, line) = (lost(p, d), Rect { y, h: head, ..inner });
                    let said = ui.fit(&whole, small, Font::Text, inner.w);
                    if said != whole {
                        ui.hint(line.intersect(&clip), &whole);
                    }
                    ui.text_in(&said, Rect { y, h: head, ..inner }, small, DIM, Font::Text, Some(clip));
                    y += head;
                }
                ui.markdown(&d.body, Vec2::new(inner.x, y), ui.px(13.0), TEXT, inner.w, clip);
                web_only(ui);
                ui.describe(format!("review-draft:{i}"), Role::Comment, format!("{}: {}", heading(d), d.body), Rect { y: inner.y + head, h: inner.h - head, ..inner }.intersect(&clip));
            }
            Bed::Write => {
                let (Some((d, editing)), Some([input, _])) = (&kept.open, self.code.review.inputs) else { return None };
                let head_said = match review::file(p, &d.path) {
                    Some(_) if d.lost => "Click the number of the line it belongs to".into(),
                    Some(_) => heading(d),
                    None => lost(p, d),
                };
                let head_said = ui.fit(&head_said, small, Font::Text, inner.w);
                ui.text_in(&head_said, Rect { h: head, ..inner }, small, AMBER, Font::Text, Some(clip));
                let tall = box_height(ui, input, [3, 10]);
                let field = Rect { y: inner.y + head, h: tall, ..inner };
                let typing = focused && self.code.review.typing == Some(Typing::Comment);
                let empty = ui.inputs[input].text().trim().is_empty();
                let send = typing && ui.input.mods.control_key() && ui.key(NamedKey::Enter);
                if text_box(ui, input, field, view, typing, "Write a comment. Nothing is sent until you submit the review", "review-comment") {
                    self.code.review.typing = Some(Typing::Comment);
                }
                let row = Rect { y: field.y + tall + ui.px(S4), h: ui.px(ROW), ..inner };
                let word = if editing.is_some() { "Save comment" } else { "Add comment" };
                let (at, add) = chip(ui, Chip { key: "review-add", word, tip: "Keeps it with your review (Ctrl+Enter)", off: empty.then_some("Write the comment first"), on: false }, inner.x + inner.w, row, view);
                let (_, cancel) = chip(ui, Chip { key: "review-cancel", word: "Cancel", tip: if editing.is_some() { "Keeps the comment as it was" } else { "" }, off: None, on: false }, at.x - pad, row, view);
                act = if add || (send && !empty) { Some(Do::Add) } else if cancel { Some(Do::Cancel) } else { act };
            }
        }
        act
    }

    fn bed_do(&mut self, ui: &mut Ui, act: Option<Do>) {
        let c = &mut self.code.review;
        let time = ui.time;
        let Some(act) = act else { return };
        c.read_inputs(ui);
        match act {
            Do::Fold(id) => _ = c.opened.remove(&id) || c.opened.insert(id),
            Do::Edit(i) => {
                if let Some(d) = c.mine().drafts.get(i).cloned() {
                    c.compose(ui, d, Some(i));
                }
            }
            Do::Delete(i) | Do::Move(i) => {
                let moved = matches!(act, Do::Move(_));
                let gone = c.mine().drafts.remove(i);
                self.removing = None;
                c.change(time, |k| {
                    if let Some(o) = &mut k.open {
                        o.1 = o.1.filter(|n| *n != i).map(|n| n - (n > i) as usize);
                    }
                });
                if let Some([_, message]) = c.inputs.filter(|_| moved) {
                    let old = ui.inputs[message].text();
                    let said = format!("`{}` {}: {}", gone.path, heading(&gone).to_lowercase(), gone.body.trim());
                    ui.edit_input(message, &if old.trim().is_empty() { said } else { format!("{}\n\n{said}", old.trim_end()) });
                    c.finishing = true;
                }
            }
            Do::Add | Do::Cancel => {
                c.typing = None;
                c.change(time, |k| {
                    let Some((d, was)) = k.open.take().filter(|_| matches!(act, Do::Add)) else { return };
                    match was.and_then(|i| k.drafts.get_mut(i)) {
                        Some(old) => *old = d,
                        None => k.drafts.push(d),
                    }
                });
                if let Some([comment, _]) = c.inputs {
                    ui.set_input(comment, "");
                }
            }
        }
    }

    fn pull_over(&mut self, ui: &mut Ui, p: &Arc<Pull>, area: Rect, focused: bool, keyed: bool) {
        let (size, row) = (ui.px(13.0), ui.px(ROW_LIST));
        let view = ui.well(area);
        let view = Rect { x: view.x + ui.px(S8), w: view.w - ui.px(S16), ..view };
        if keyed {
            let page = ui.key(NamedKey::PageDown) as i32 - ui.key(NamedKey::PageUp) as i32;
            self.code.review.over.target += page as f32 * view.h * 0.85;
        }
        let kept = self.code.review.mine().clone();
        let content = self.code.review.over.content;
        let top = ui.scroll_top(&mut self.code.review.over, view, content);
        let mut y = top;
        let head = ui.px(20.0);
        let h = ui.wrapped_height(&crate::privacy::title(&p.title), head, view.w);
        ui.selectable(&crate::privacy::title(&p.title), Vec2::new(view.x, y), head, TEXT, Font::Title, view.w, Some(view));
        ui.describe("review-title", Role::Heading, crate::privacy::title(&p.title), Rect { y, h, ..view }.intersect(&view));
        y += h + ui.px(S8);
        let tone = match p.state {
            "Open" => ADDED,
            "Closed" => REMOVED,
            _ => TEXT,
        };
        let w = ui.text(p.state, Vec2::new(view.x, y), size, tone, Font::Text, Some(view)) + ui.px(S8);
        let sizes = ui.counted(&format!("review:size:{}#{}", p.repo, p.number), [p.changed as f64, p.added as f64, p.removed as f64], |[files, added, removed]| format!("{} · +{added} −{removed}", inspect::plural(files as usize, "file")));
        let about = format!("{} into {} by {} · {sizes}", crate::privacy::branch(&p.head), crate::privacy::branch(&p.base), crate::privacy::account(&p.author));
        let h = ui.wrapped_height(&about, size, view.w - w);
        ui.selectable(&about, Vec2::new(view.x + w, y), size, DIM, Font::Text, view.w - w, Some(view));
        ui.describe("review-about", Role::Label, format!("{}, {about}", p.state), Rect { y, h, ..view }.intersect(&view));
        y += h + ui.px(S16);
        if !p.checks.is_empty() {
            let passed = p.checks.iter().filter(|c| c.1 == Some(Ci::Passing)).count();
            let mut open: Vec<_> = p.checks.iter().filter(|c| c.1 != Some(Ci::Passing)).collect();
            open.sort_by_key(|c| c.1 != Some(Ci::Failing));
            let mut lines: Vec<(&str, [u8; 4], String, &str)> = open.iter().take(CHECKS).map(|c| if c.1 == Some(Ci::Failing) { (CROSS, REMOVED, format!("{} failed", c.0), c.2.as_str()) } else { (REFRESH, AMBER, format!("{} is running", c.0), c.2.as_str()) }).collect();
            if open.len() > CHECKS {
                lines.push((MORE, DIM, ui.counted(&format!("review:open:{}#{}", p.repo, p.number), [(open.len() - CHECKS) as f64], |[n]| format!("{n} more are not green")), ""));
            }
            if passed > 0 {
                lines.push((CHECK, ADDED, format!("{} passed", ui.tally(&format!("review:passed:{}#{}", p.repo, p.number), passed, "check")), ""));
            }
            for (i, (icon, tone, said, url)) in lines.into_iter().enumerate() {
                let r = Rect { y, h: row, ..view };
                let shown = r.intersect(&view);
                let live = url.starts_with("https://");
                ui.text_in(icon, r, ui.px(11.0), tone, Font::Icon, Some(view));
                let text = ui.fit(&said, size, Font::Text, r.w - ui.px(S24));
                ui.text_in(&text, Rect { x: r.x + ui.px(S24), ..r }, size, if live && ui.hovered(shown) { TEXT } else { DIM }, Font::Text, Some(view));
                ui.describe(format!("review-check:{i}"), if live { Role::Link } else { Role::Label }, said, shown);
                if live {
                    ui.hint(shown, "Opens this check");
                    if ui.clicked(shown) {
                        ui.link = Some(url.into());
                    }
                }
                y += row;
            }
            y += ui.px(S16);
        }
        let body = if p.body.is_empty() { "No description" } else { &p.body };
        let web = ui.link.take();
        let h = ui.markdown(body, Vec2::new(view.x, y), size, if p.body.is_empty() { DIM } else { TEXT }, view.w, view);
        web_only(ui);
        ui.link = web.or(ui.link.take());
        ui.describe("review-body", Role::Label, body, Rect { y, h, ..view }.intersect(&view));
        y += h + ui.px(S24);
        let now = crate::context::now();
        for (i, (did, s)) in p.reviews.iter().enumerate() {
            let from = y;
            y += say(ui, &crate::privacy::account(&s.author), &format!("{did} {}", source_card::since(now, s.at)), &s.text, Rect { y, ..view }, view);
            ui.describe(format!("review-by:{i}"), Role::Comment, format!("{} {did}: {}", crate::privacy::account(&s.author), s.text), Rect { y: from, h: y - from, ..view }.intersect(&view));
        }
        let mut act = None;
        let gone = |d: &Draft| p.whole && review::file(p, &d.path).is_none();
        let open = kept.open.as_ref().filter(|o| gone(&o.0));
        let beds = kept.drafts.iter().enumerate().filter(|(i, d)| gone(d) && !open.is_some_and(|o| o.1 == Some(*i))).map(|(i, _)| Bed::Note(i));
        for bed in beds.chain(open.map(|_| Bed::Write)) {
            let h = self.bed_height(ui, p, &kept, &bed, view.w, true);
            act = self.bed(ui, p, &kept, &bed, Rect { y, h, ..view }, view, focused).or(act);
            y += h;
        }
        self.code.review.over.content = y - top;
        ui.scroll_cue(self.code.review.over.pos, y - top, view);
        self.bed_do(ui, act);
    }

    fn pull_said(&mut self, p: &Pull, sent: &Sent, error: &Option<String>) -> (String, bool) {
        let c = &mut self.code.review;
        let (n, doubt) = (c.mine().drafts.len(), c.mine().doubt());
        const FIRST: &str = "The first one may or may not be there: look at the pull request on GitHub, then choose below";
        match (sent, error) {
            (Sent::Failed(e), _) if doubt => (format!("Not sent again. {e}. {FIRST}"), true),
            (Sent::Moved, _) if doubt => (format!("Not sent again: the branch got new commits. {FIRST}"), true),
            (Sent::Failed(e), _) => (format!("Not sent. {e}. Your comments are kept"), true),
            _ if doubt => (format!("{}, so your review may or may not be there. Look at the pull request on GitHub, then choose below", review::SILENT), true),
            (Sent::Moved, _) => ("The branch got new commits after you loaded it. Your comments are kept".into(), true),
            (_, Some(e)) => (e.clone(), true),
            _ if c.warned && c.mine().unsent() => (review::unsaved(STORE).unwrap_or_default(), true),
            (Sent::Busy, _) => ("Sending your review…".into(), false),
            _ if n > 0 => (format!("{} not sent yet", inspect::plural(n, "comment")), false),
            _ if !p.shut.is_empty() => (p.shut.into(), false),
            _ => (String::new(), false),
        }
    }

    fn pull_foot_height(&mut self, ui: &mut Ui, p: &Pull, sent: &Sent, error: &Option<String>, area: Rect) -> f32 {
        let e = ui.collapse("review-finish", self.code.review.finishing || self.code.review.mine().doubt());
        let (said, bad) = self.pull_said(p, sent, error);
        let note = if bad { (ui.wrapped_height(&said, ui.px(12.0), area.w)).max(ui.px(S16)) + ui.px(S8) } else { 0.0 };
        let tight = tight(ui, area);
        let input = self.code.review.inputs.map_or(0.0, |i| box_height(ui, i[1], if tight { [1, 3] } else { [3, 8] }));
        let more = if tight { ui.px(ROW) } else { 0.0 };
        let h = ui.px(S16) + note + ((input + ui.px(S8) + more) * e).round() + ui.px(ROW);
        if area.h - h < ui.px(240.0) { h + ((area.h - h).max(0.0) * e).round() } else { h }
    }

    fn pull_foot(&mut self, ui: &mut Ui, p: &Arc<Pull>, sent: &Sent, error: &Option<String>, area: Rect, focused: bool) -> Option<Action> {
        let (small, row_h, gap) = (ui.px(12.0), ui.px(ROW), ui.px(S8));
        let demo = self.repos.demo.is_some();
        let doubt = self.code.review.mine().doubt();
        let finishing = self.code.review.finishing || doubt;
        let e = ui.collapse("review-finish", finishing);
        let (said, bad) = self.pull_said(p, sent, error);
        let mut y = area.y + ui.px(S16);
        if bad {
            let h = ui.wrapped_height(&said, small, area.w);
            ui.wrapped(&said, Vec2::new(area.x, y), small, if doubt || *sent == Sent::Moved { AMBER } else { RED }, Font::Text, area.w, Some(area));
            ui.describe("review-said", Role::Label, said.clone(), Rect { y, h, ..area });
            y += h.max(ui.px(S16)) + gap;
        }
        let row = Rect { y: area.y + area.h - row_h, h: row_h, ..area };
        let tight = tight(ui, area);
        let events = if tight { Rect { y: row.y - row_h, ..row } } else { row };
        let input = self.code.review.inputs.map_or(0, |i| i[1]);
        let mut kept = self.code.review.mine().clone();
        let mut submit = false;
        let typing = focused && self.code.review.typing == Some(Typing::Message);
        if e > 0.0 {
            let view = Rect { y, h: (events.y - y - gap).max(0.0), ..area };
            let field = Rect { h: box_height(ui, input, if tight { [1, 3] } else { [3, 8] }).max(view.h), ..view };
            submit = typing && ui.input.mods.control_key() && ui.key(NamedKey::Enter);
            if text_box(ui, input, field, view, typing, "Message for the whole review", "review-message") {
                self.code.review.typing = Some(Typing::Message);
            }
        }
        if finishing {
            let mut x = area.x;
            let widths: Vec<f32> = review::EVENTS.iter().map(|v| ui.measure(v.0, small, Font::Text) + ui.px(S24)).collect();
            for (i, (word, _)) in review::EVENTS.iter().enumerate() {
                x += widths[i];
                let off = review::barred(p, i);
                let (_, hit) = chip(ui, Chip { key: &format!("review-event:{i}"), word, tip: "", off, on: kept.event == i && off.is_none() }, x, events, area);
                if hit {
                    self.code.review.change(ui.time, |k| k.event = i);
                    kept.event = i;
                }
                x += ui.px(S4);
            }
            if review::barred(p, kept.event).is_some() && kept.event != 0 {
                self.code.review.change(ui.time, |k| k.event = 0);
            }
            let busy = *sent == Sent::Busy;
            let off = if busy { Some("Sending your review…") } else { review::unready(p, &kept) };
            let word = match sent {
                Sent::Busy => "Sending…",
                _ if doubt => "Send again",
                Sent::Moved => "Submit anyway",
                _ => "Submit review",
            };
            let tip = if *sent == Sent::Moved { "Sends it against the commit you read" } else { "Sends the message and every comment as one review (Ctrl+Enter)" };
            let (at, hit) = chip(ui, Chip { key: "review-submit", word, tip, off, on: off.is_none() && !doubt }, area.x + area.w, row, area);
            let (_, second) = match sent {
                _ if doubt => chip(ui, Chip { key: "review-there", word: "It is there", tip: "Removes what was sent from this card", off: None, on: false }, at.x - gap, row, area),
                Sent::Moved => chip(ui, Chip { key: "review-newer", word: "Load new commits", tip: "Your comments move with their lines", off: None, on: false }, at.x - gap, row, area),
                _ => chip(ui, Chip { key: "review-hide", word: "Hide", tip: "Keeps your message", off: None, on: false }, at.x - gap, row, area),
            };
            if second && doubt {
                let c = &mut self.code.review;
                c.read_inputs(ui);
                c.change(ui.time, Kept::landed);
                c.finishing = !c.mine().message.is_empty();
                c.typing.take_if(|t| *t == Typing::Message);
                c.refill(ui);
                self.load_pull();
            } else if second && *sent == Sent::Moved {
                self.load_pull();
            } else if second {
                (self.code.review.finishing, self.code.review.typing) = (false, None);
            }
            if hit || (submit && off.is_none()) {
                if demo {
                    (self.notice_ok, self.notice) = (true, Some("The demo sends nothing".into()));
                } else {
                    let c = &mut self.code.review;
                    c.read_inputs(ui);
                    c.dirty = Some(f32::MIN);
                    let (id, hub) = (c.id(), c.hub.clone());
                    review::submit(&hub, &id, p, c.mine(), *sent == Sent::Moved);
                }
            }
            return None;
        }
        let (at, open) = chip(ui, Chip { key: "review-finish", word: "Finish review", tip: "Write the message, then comment, approve or request changes", off: (!p.shut.is_empty()).then_some(p.shut), on: false }, area.x + area.w, row, area);
        if open {
            (self.code.review.finishing, self.code.review.typing) = (true, Some(Typing::Message));
        }
        let (at, agent) = chip(ui, Chip { key: "review-agent", word: "Review with an agent", tip: "Starts a chat that reads this pull request and tells you what it finds. It posts nothing", off: (!p.whole).then_some("The changed files are still loading"), on: false }, at.x - gap, row, area);
        if !bad && !said.is_empty() {
            let text = ui.fit(&said, small, Font::Text, (at.x - area.x - gap).max(0.0));
            ui.text_in(&text, row, small, DIM, Font::Text, Some(area));
            ui.describe("review-said", Role::Label, said, Rect { w: at.x - area.x - gap, ..row });
        }
        if agent && demo {
            (self.notice_ok, self.notice) = (true, Some("The demo starts no review".into()));
            return None;
        }
        agent.then(|| {
            self.next_role = "review".into();
            Action::Task(self.code.review.home.clone(), review::prompt(p), crate::workflows::Act::Review)
        })
    }
}

impl Card {
    fn see(&mut self, time: f32, f: &File) {
        self.change(time, |k| {
            if k.viewed.get(&f.path) == Some(&f.sha) {
                k.viewed.remove(&f.path);
            } else {
                k.viewed.insert(f.path.clone(), f.sha.clone());
            }
        });
    }

    fn put(&mut self, time: f32, f: &File, line: u32, left: bool) {
        self.anchor = line;
        self.change(time, |k| k.open.iter_mut().for_each(|o| review::aim(f, &mut o.0, None, line, left)));
    }

    fn reach(&mut self, time: f32, f: &File, line: u32, left: bool) {
        let Some((d, _)) = self.mine().open.clone().filter(|o| o.0.left == left && o.0.path == f.path && !o.0.lost) else { return };
        let (a, b) = (line.min(self.anchor), line.max(self.anchor));
        if (d.start.unwrap_or(d.line), d.line) != (a, b) && review::holds(&f.hunks, a, b, left) {
            self.change(time, |k| k.open.iter_mut().for_each(|o| review::aim(f, &mut o.0, Some(a), b, left)));
        }
    }

    fn nudge(&mut self, time: f32, f: &File, step: i32, wider: bool) {
        let Some((d, _)) = self.mine().open.clone().filter(|o| step != 0 && o.0.path == f.path) else { return };
        if wider && !d.lost {
            let end = if d.line == self.anchor { d.start.unwrap_or(d.line) } else { d.line };
            return self.reach(time, f, end.saturating_add_signed(step), d.left);
        }
        let spots: Vec<(u32, bool)> = f.hunks.iter().flat_map(review::walk).map(|l| if l.0 == '-' { (l.1, true) } else { (l.2, false) }).collect();
        let near = spots.iter().enumerate().min_by_key(|(_, s)| (s.1 != d.left, s.0.abs_diff(d.line))).map_or(0, |s| s.0);
        let at = if d.lost { near } else { (near as i32 + step).clamp(0, spots.len() as i32 - 1) as usize };
        if let Some(&(line, left)) = spots.get(at) {
            self.put(time, f, line, left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> (Ui, Shell) {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.repos.demo = Some(Default::default());
        shell.open_pull(&mut ui, "joe/nova", 42, "/work/nova".into());
        (ui, shell)
    }

    #[test]
    fn a_comment_is_written_widened_kept_edited_and_deleted_before_it_is_sent() {
        let (mut ui, mut shell) = open();
        shell.tend_pull(&mut ui);
        let p = review::lock(&shell.code.review.hub).pull.clone().unwrap();
        let f = p.files.iter().find(|f| f.path == "src/limits.rs").unwrap();
        let start = |line| {
            let mut d = Draft::default();
            review::aim(f, &mut d, None, line, false);
            d
        };
        shell.code.review.compose(&mut ui, start(10), None);
        shell.code.review.nudge(0.0, f, 1, true);
        shell.code.review.reach(0.0, f, 46, false);
        let input = shell.code.review.inputs.unwrap()[0];
        ui.set_input(input, "Why?");
        shell.code.review.compose(&mut ui, start(3), None);
        assert_eq!(ui.inputs[input].text(), "Why?", "another line keeps what was typed");
        shell.code.review.nudge(0.0, f, 1, true);
        shell.bed_do(&mut ui, Some(Do::Add));
        assert_eq!(shell.code.review.mine().drafts.iter().map(|d| (d.start, d.line, d.body.as_str())).collect::<Vec<_>>(), [(Some(3), 4, "Why?")]);
        shell.bed_do(&mut ui, Some(Do::Edit(0)));
        ui.set_input(input, "Because?");
        shell.bed_do(&mut ui, Some(Do::Add));
        assert_eq!(shell.code.review.mine().drafts[0].body, "Because?");
        shell.bed_do(&mut ui, Some(Do::Edit(0)));
        ui.set_input(input, "No");
        shell.bed_do(&mut ui, Some(Do::Cancel));
        assert_eq!(shell.code.review.mine().drafts[0].body, "Because?", "Cancel keeps the old text");
        shell.open_pull(&mut ui, "joe/nova", 7, PathBuf::new());
        shell.open_pull(&mut ui, "joe/nova", 42, PathBuf::new());
        assert_eq!(shell.code.review.mine().drafts.len(), 1, "another pull request keeps this one's comments");
        shell.bed_do(&mut ui, Some(Do::Move(0)));
        let message = shell.code.review.inputs.unwrap()[1];
        assert!(shell.code.review.mine().drafts.is_empty() && ui.inputs[message].text().contains("lines 3 to 4: Because?"));
    }

    #[test]
    fn typing_in_a_box_that_is_scrolled_away_is_not_lost() {
        let mut ui = Ui::new();
        let input = ui.new_input();
        ui.begin(Vec2::new(640.0, 420.0), 1.0, 0.016);
        ui.input.keys = vec![Key::Text("Why?".into())];
        text_box(&mut ui, input, Rect::new(0.0, 500.0, 300.0, 60.0), Rect::new(0.0, 0.0, 300.0, 90.0), true, "", "review-comment");
        assert_eq!(ui.inputs[input].text(), "Why?");
    }

    #[test]
    fn a_selection_shrinks_and_turns_around_its_first_line() {
        let (mut ui, mut shell) = open();
        let p = review::lock(&shell.code.review.hub).pull.clone().unwrap();
        let f = review::file(&p, "src/limits.rs").unwrap();
        let c = &mut shell.code.review;
        let mut d = Draft::default();
        review::aim(f, &mut d, None, 7, false);
        c.compose(&mut ui, d, None);
        let to = |c: &mut Card, line| {
            c.reach(0.0, f, line, false);
            let d = &c.mine().open.as_ref().unwrap().0;
            (d.start, d.line)
        };
        assert_eq!([10, 8, 7, 5, 9].map(|line| to(c, line)), [(Some(7), 10), (Some(7), 8), (None, 7), (Some(5), 7), (Some(7), 9)]);
        let step = |c: &mut Card, by| {
            c.nudge(0.0, f, by, true);
            let d = &c.mine().open.as_ref().unwrap().0;
            (d.start, d.line)
        };
        assert_eq!([-1, -1, -1, 1, 1].map(|by| step(c, by)), [(Some(7), 8), (None, 7), (Some(6), 7), (None, 7), (Some(7), 8)]);
    }

    #[test]
    fn a_comment_that_lost_its_line_is_placed_with_a_new_one() {
        let (mut ui, mut shell) = open();
        let p = review::lock(&shell.code.review.hub).pull.clone().unwrap();
        let f = review::file(&p, "src/limits.rs").unwrap();
        let c = &mut shell.code.review;
        c.mine().drafts.push(Draft { path: f.path.clone(), line: 700, body: "Why?".into(), lost: true, ..Draft::default() });
        shell.bed_do(&mut ui, Some(Do::Edit(0)));
        let c = &mut shell.code.review;
        c.put(0.0, f, 9, false);
        shell.bed_do(&mut ui, Some(Do::Add));
        let d = &shell.code.review.mine().drafts;
        assert!(d.len() == 1 && d[0].line == 9 && d[0].body == "Why?" && review::fits(&p, &d[0]));
    }

    #[test]
    fn a_second_file_takes_the_keys_and_the_first_comment_stays_in_its_own() {
        let (mut ui, mut shell) = open();
        let p = review::lock(&shell.code.review.hub).pull.clone().unwrap();
        let c = &mut shell.code.review;
        c.pick = Some("src/limits.rs".into());
        let mut d = Draft::default();
        review::aim(review::file(&p, "src/limits.rs").unwrap(), &mut d, None, 9, false);
        c.compose(&mut ui, d, None);
        let input = c.inputs.unwrap()[0];
        ui.set_input(input, "Half");
        let mut draw = |shell: &mut Shell, keys: Vec<Key>| {
            ui.begin(Vec2::new(1400.0, 900.0), 1.0, 0.016);
            ui.input.keys = keys;
            shell.tend_pull(&mut ui);
            shell.pull_card(&mut ui, Rect::new(0.0, 0.0, 1300.0, 850.0), true);
            ui.end();
            ui.inputs[input].text()
        };
        assert_eq!(draw(&mut shell, vec![Key::Text("!".into())]), "Half!");
        shell.code.review.pick = Some("Cargo.lock".into());
        draw(&mut shell, Vec::new());
        assert!(shell.code.review.typing.is_none());
        let other = review::File { path: "src/two.rs".into(), hunks: review::file(&p, "src/limits.rs").unwrap().hunks.clone(), ..Default::default() };
        let two = review::Pull { files: p.files.iter().cloned().chain([other]).collect(), ..(*p).clone() };
        review::lock(&shell.code.review.hub).pull = Some(Arc::new(two));
        shell.code.review.pick = Some("src/two.rs".into());
        assert_eq!(draw(&mut shell, vec![Key::Text("c".into())]), "");
        assert_eq!(draw(&mut shell, vec![Key::Text("Second".into())]), "Second");
        assert!(shell.notice.as_ref().is_some_and(|n| n.contains("src/limits.rs")));
        let k = shell.code.review.mine();
        assert!(k.drafts.len() == 1 && k.drafts[0].path == "src/limits.rs" && k.drafts[0].body == "Half!" && k.open.as_ref().is_some_and(|o| o.0.path == "src/two.rs"));
    }

    #[test]
    fn a_half_typed_comment_of_a_file_that_is_gone_is_in_the_overview() {
        let (mut ui, mut shell) = open();
        ui.begin(Vec2::new(1400.0, 900.0), 1.0, 0.016);
        shell.code.review.mine().open = Some((Draft { path: "src/gone.rs".into(), line: 3, body: "Half".into(), ..Draft::default() }, None));
        let p = review::lock(&shell.code.review.hub).pull.clone().unwrap();
        shell.code.review.fill(&mut ui);
        shell.pull_over(&mut ui, &p, Rect::new(0.0, 0.0, 900.0, 3000.0), true, true);
        assert!(ui.access.iter().any(|a| a.key == "review-comment" && a.value.as_deref() == Some("Half")) && ui.access.iter().any(|a| a.key == "review-cancel"));
    }

    #[test]
    fn a_result_reaches_its_own_pull_request_whatever_is_open() {
        let (mut ui, mut shell) = open();
        let message = shell.code.review.inputs.unwrap()[1];
        ui.set_input(message, "Nice");
        shell.tend_pull(&mut ui);
        let (hub, p) = (shell.code.review.hub.clone(), review::lock(&shell.code.review.hub).pull.clone().unwrap());
        assert!(review::submit(&hub, "joe/nova#42", &p, shell.code.review.mine(), false));
        ui.set_input(message, "Nice\nand more");
        let end = |shell: &mut Shell, ui: &mut Ui, sent| {
            review::lock(&hub).ended.push(("joe/nova#42".into(), sent));
            shell.notice = None;
            shell.tend_pull(ui);
            shell.notice.take()
        };
        assert!(end(&mut shell, &mut ui, Sent::Unsure).is_none() && shell.code.review.mine().sent == Sent::Unsure, "the open card says it itself");
        shell.open_pull(&mut ui, "joe/nova", 7, PathBuf::new());
        ui.set_input(message, "Other");
        assert!(end(&mut shell, &mut ui, Sent::Unsure).is_some_and(|n| n.contains("joe/nova#42 may or may not be there")));
        let k = shell.code.review.kept.as_mut().unwrap().get_mut("joe/nova#42").unwrap();
        assert!(review::submit(&hub, "joe/nova#42", &p, k, false));
        k.posted[1].0 = "Nice".into();
        assert!(end(&mut shell, &mut ui, Sent::Failed("offline".into())).is_some_and(|n| n.contains("was not sent") && n.contains("first one may already be there")));
        assert!(shell.code.review.kept.as_ref().unwrap()["joe/nova#42"].doubt());
        assert!(end(&mut shell, &mut ui, Sent::Done).is_some_and(|n| n.contains("joe/nova#42 is on GitHub")));
        assert_eq!(shell.code.review.mine().message, "Other");
        shell.open_pull(&mut ui, "joe/nova", 42, PathBuf::new());
        assert_eq!(ui.inputs[message].text(), "and more", "only what was sent is cleared");
    }
}
