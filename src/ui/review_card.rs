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
    hub: review::Hub,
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
    ui.access[node].value = Some(text);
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

fn web_only(ui: &mut Ui) {
    ui.link.take_if(|l| !l.starts_with("https://") && !l.starts_with("http://"));
    ui.preview = None;
}

fn said_height(ui: &mut Ui, s: &Said, w: f32) -> f32 {
    ui.px(ROW_LIST) + ui.markdown_height(&s.text, ui.px(13.0), w) + ui.px(S8)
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
        format!("{} #{}", self.repo, self.number)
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
        if self.dirty.take().is_some() {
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
        let [comment, message] = *self.inputs.get_or_insert_with(|| [ui.new_input(), ui.new_input()]);
        let (body, said) = {
            let k = self.mine();
            (k.open.as_ref().map_or(String::new(), |o| o.0.body.clone()), k.message.clone())
        };
        ui.set_input(comment, &body);
        ui.set_input(message, &said);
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
                None if editing.is_none() => d.body = o.body,
                None => self.mine().drafts.push(o),
            }
        }
        if let Some([comment, _]) = self.inputs {
            ui.set_input(comment, &d.body);
        }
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
        if c.kept.is_none() {
            c.kept = Some(if demo { Default::default() } else { review::fetch(STORE).map_or(Default::default(), |t| review::parse(&t)) });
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
    }

    fn load_pull(&mut self) {
        let c = &self.code.review;
        review::load(&c.hub, &c.repo, c.number, self.repos.demo.is_some() || cfg!(test));
    }

    pub(super) fn tend_pull(&mut self, ui: &mut Ui) {
        let demo = self.repos.demo.is_some();
        let c = &mut self.code.review;
        if c.number == 0 {
            return;
        }
        c.read_inputs(ui);
        let (pull, sent) = {
            let l = review::lock(&c.hub);
            (l.pull.clone(), l.sent.clone())
        };
        if let Some(p) = pull.filter(|p| p.whole && c.mine().commit != p.commit) {
            let was = std::mem::replace(&mut c.mine().commit, p.commit.clone());
            c.change(ui.time, |k| k.drafts.iter_mut().chain(k.open.iter_mut().map(|o| &mut o.0)).for_each(|d| review::settle(&p, d)));
            if !was.is_empty() && !c.mine().drafts.is_empty() {
                (self.notice_ok, self.notice) = (true, Some("The branch has new commits. Your comments moved with their lines".into()));
            }
        }
        if sent == Sent::Done {
            c.change(ui.time, |k| (k.message, k.drafts, k.open, k.event) = (String::new(), Vec::new(), None, 0));
            (c.finishing, c.typing, c.dirty) = (false, None, Some(f32::MIN));
            c.fill(ui);
            review::lock(&c.hub).sent = Sent::No;
            (self.notice_ok, self.notice) = (true, Some(format!("Your review of #{} is on GitHub", c.number)));
            self.load_pull();
        }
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
        let (pull, busy, error, sent) = {
            let l = review::lock(&self.code.review.hub);
            (l.pull.clone(), l.busy, l.error.clone(), l.sent.clone())
        };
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
        let file = self.code.review.pick.clone().and_then(|x| p.files.iter().find(|f| f.path == x));
        match file {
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
                let dir = review::safe(dir);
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
                let side = if p.files.is_empty() { String::new() } else { format!("{done}/{} viewed", p.files.len()) };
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
            let (viewed, notes) = (seen(k, f), k.drafts.iter().filter(|d| d.path == f.path).count());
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
            let path = review::safe(&f.path);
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
        let path = review::safe(&f.path);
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
                    let d = Draft { path: f.path.clone(), left, start: None, line, text: review::text_at(&f.hunks, line, left), body: String::new() };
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
        let rows = beds.iter().map(|(b, at)| (*at, self.bed_height(ui, p, &kept, b, w))).collect();
        let range = writing.map(|(d, _)| (d.start.unwrap_or(d.line), d.line, d.left));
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
            let h = self.bed_height(ui, p, &kept, &beds[k].0, r.w).min(r.h);
            act = self.bed(ui, p, &kept, &beds[k].0, Rect { h, ..r }, view, focused).or(act);
        }
        self.bed_do(ui, act);
        match picked {
            Some(inspect::DiffPick::Line(path, line, sign)) => {
                let left = sign == '-';
                let text = review::text_at(&f.hunks, line, left);
                match (writing, ui.input.mods.shift_key()) {
                    (Some((d, _)), true) if d.left == left => self.code.review.reach(ui.time, f, line, left),
                    _ => {
                        self.code.review.compose(ui, Draft { path, left, start: None, line, text, body: String::new() }, None);
                        self.code.review.dragging = true;
                    }
                }
            }
            Some(inspect::DiffPick::Reach(line, sign)) if self.code.review.dragging => self.code.review.reach(ui.time, f, line, sign == '-'),
            _ => {}
        }
        self.code.review.dragging &= ui.input.down;
    }

    fn bed_height(&self, ui: &mut Ui, p: &Pull, kept: &Kept, bed: &Bed, w: f32) -> f32 {
        let (pad, inner) = (ui.px(S8), w - ui.px(S32));
        match bed {
            Bed::Talk(t) => {
                let (head, open) = (ui.px(ROW_LIST), !t.resolved || self.code.review.opened.contains(&t.id));
                let folds = t.resolved || t.at.is_none();
                let e = if t.resolved { ui.collapse(&format!("review-thread:{}", t.id), open) } else { 1.0 };
                let body: f32 = if e > 0.0 { t.said.iter().map(|s| said_height(ui, s, inner)).sum::<f32>() + if t.more > 0 { head } else { 0.0 } } else { 0.0 };
                (body * e) + if folds { head } else { 0.0 } + pad * 2.0
            }
            Bed::Note(i) => {
                let d = &kept.drafts[*i];
                let lost = if review::fits(p, d) { 0.0 } else { ui.px(ROW_LIST) };
                ui.px(ROW_LIST) + lost + ui.markdown_height(&d.body, ui.px(13.0), inner) + pad * 3.0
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
                    let said = about.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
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
                        y += say(ui, &s.author, &source_card::since(now, s.at), &s.text, Rect { y, ..inner }, clip);
                        ui.describe(format!("review-said:{}:{i}", t.id), Role::Comment, format!("{}: {}", s.author, s.text), Rect { y: from, h: y - from, ..inner }.intersect(&clip));
                    }
                    if t.more > 0 {
                        let more = format!("{} more on GitHub", inspect::plural(t.more, "reply").replace("replys", "replies"));
                        ui.text_in(&more, Rect { y, h: head, ..inner }, small, DIM, Font::Text, Some(clip));
                    }
                }
            }
            Bed::Note(i) => {
                let d = &kept.drafts[*i];
                let lost = !review::fits(p, d);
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
                let other = if lost {
                    let tip = "Adds this comment to the review's message";
                    let (at, hit) = chip(ui, Chip { key: &format!("review-move:{i}"), word: "To message", tip, off: None, on: false }, bin.x - pad, row, view);
                    act = if hit { Some(Do::Move(*i)) } else { act };
                    at
                } else {
                    let at = icon_chip(ui, &format!("review-edit:{i}"), inspect::EDIT, bin.x - pad, row, view);
                    ui.hint(at.intersect(&view), "Edit this comment");
                    ui.describe(format!("review-edit:{i}"), Role::Button, format!("Edit the comment on {}", heading(d)), at.intersect(&view));
                    act = if ui.clicked(at.intersect(&view)) { Some(Do::Edit(*i)) } else { act };
                    at
                };
                let who = format!("{} · not sent yet", heading(d));
                let who = ui.fit(&who, small, Font::Text, other.x - inner.x - pad);
                ui.text_in(&who, row, small, AMBER, Font::Text, Some(clip));
                let mut y = inner.y + head;
                if lost {
                    let said = ui.fit(&format!("{} is not in this diff any more", if review::folder(&d.path).is_empty() { d.path.clone() } else { d.path.rsplit('/').next().unwrap_or_default().into() }), small, Font::Text, inner.w);
                    ui.text_in(&said, Rect { y, h: head, ..inner }, small, DIM, Font::Text, Some(clip));
                    y += head;
                }
                ui.markdown(&d.body, Vec2::new(inner.x, y), ui.px(13.0), TEXT, inner.w, clip);
                web_only(ui);
                ui.describe(format!("review-draft:{i}"), Role::Comment, format!("{}: {}", heading(d), d.body), Rect { y: inner.y + head, h: inner.h - head, ..inner }.intersect(&clip));
            }
            Bed::Write => {
                let (Some((d, editing)), Some([input, _])) = (&kept.open, self.code.review.inputs) else { return None };
                ui.text_in(&heading(d), Rect { h: head, ..inner }, small, AMBER, Font::Text, Some(clip));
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
        let h = ui.wrapped_height(&p.title, head, view.w);
        ui.selectable(&p.title, Vec2::new(view.x, y), head, TEXT, Font::Title, view.w, Some(view));
        ui.describe("review-title", Role::Heading, p.title.clone(), Rect { y, h, ..view }.intersect(&view));
        y += h + ui.px(S8);
        let tone = match p.state {
            "Open" => ADDED,
            "Closed" => REMOVED,
            _ => TEXT,
        };
        let w = ui.text(p.state, Vec2::new(view.x, y), size, tone, Font::Text, Some(view)) + ui.px(S8);
        let about = format!("{} into {} by {} · {} · +{} −{}", p.head, p.base, p.author, inspect::plural(p.changed, "file"), p.added, p.removed);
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
                lines.push((MORE, DIM, format!("{} more are not green", open.len() - CHECKS), ""));
            }
            if passed > 0 {
                lines.push((CHECK, ADDED, format!("{} passed", inspect::plural(passed, "check")), ""));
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
            y += say(ui, &s.author, &format!("{did} {}", source_card::since(now, s.at)), &s.text, Rect { y, ..view }, view);
            ui.describe(format!("review-by:{i}"), Role::Comment, format!("{} {did}: {}", s.author, s.text), Rect { y: from, h: y - from, ..view }.intersect(&view));
        }
        let mut act = None;
        for (i, _) in kept.drafts.iter().enumerate().filter(|(_, d)| p.whole && !p.files.iter().any(|f| f.path == d.path)) {
            let h = self.bed_height(ui, p, &kept, &Bed::Note(i), view.w);
            act = self.bed(ui, p, &kept, &Bed::Note(i), Rect { y, h, ..view }, view, focused).or(act);
            y += h;
        }
        self.code.review.over.content = y - top;
        ui.scroll_cue(self.code.review.over.pos, y - top, view);
        self.bed_do(ui, act);
    }

    fn pull_said(&mut self, p: &Pull, sent: &Sent, error: &Option<String>) -> (String, bool) {
        let c = &mut self.code.review;
        let n = c.mine().drafts.len();
        match (sent, error) {
            (Sent::Failed(e), _) => (format!("Not sent. {e}. Your comments are kept"), true),
            (Sent::Moved, _) => ("The branch got new commits after you loaded it. Your comments are kept".into(), true),
            (_, Some(e)) => (e.clone(), true),
            (Sent::Busy, _) => ("Sending your review…".into(), false),
            _ if n > 0 => (format!("{} not sent yet", inspect::plural(n, "comment")), false),
            _ if !p.shut.is_empty() => (p.shut.into(), false),
            _ => (String::new(), false),
        }
    }

    fn pull_foot_height(&mut self, ui: &mut Ui, p: &Pull, sent: &Sent, error: &Option<String>, area: Rect) -> f32 {
        let e = ui.collapse("review-finish", self.code.review.finishing);
        let (said, bad) = self.pull_said(p, sent, error);
        let note = if bad { (ui.wrapped_height(&said, ui.px(12.0), area.w)).max(ui.px(S16)) + ui.px(S8) } else { 0.0 };
        let tight = tight(ui, area);
        let input = self.code.review.inputs.map_or(0.0, |i| box_height(ui, i[1], if tight { [1, 3] } else { [3, 8] }));
        let more = if tight { ui.px(ROW) } else { 0.0 };
        ui.px(S16) + note + ((input + ui.px(S8) + more) * e).round() + ui.px(ROW)
    }

    fn pull_foot(&mut self, ui: &mut Ui, p: &Arc<Pull>, sent: &Sent, error: &Option<String>, area: Rect, focused: bool) -> Option<Action> {
        let (small, row_h, gap) = (ui.px(12.0), ui.px(ROW), ui.px(S8));
        let demo = self.repos.demo.is_some();
        let e = ui.collapse("review-finish", self.code.review.finishing);
        let (said, bad) = self.pull_said(p, sent, error);
        let mut y = area.y + ui.px(S16);
        if bad {
            let h = ui.wrapped_height(&said, small, area.w);
            ui.wrapped(&said, Vec2::new(area.x, y), small, if *sent == Sent::Moved { AMBER } else { RED }, Font::Text, area.w, Some(area));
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
            let field = Rect { y, h: box_height(ui, input, if tight { [1, 3] } else { [3, 8] }), ..area };
            let view = Rect { y, h: (events.y - y - gap).max(0.0), ..area };
            submit = typing && ui.input.mods.control_key() && ui.key(NamedKey::Enter);
            if text_box(ui, input, field, view, typing, "Message for the whole review", "review-message") {
                self.code.review.typing = Some(Typing::Message);
            }
        }
        if self.code.review.finishing {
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
            let word = if busy { "Sending…" } else if *sent == Sent::Moved { "Submit anyway" } else { "Submit review" };
            let tip = if *sent == Sent::Moved { "Sends it against the commit you read" } else { "Sends the message and every comment as one review (Ctrl+Enter)" };
            let (at, hit) = chip(ui, Chip { key: "review-submit", word, tip, off, on: off.is_none() }, area.x + area.w, row, area);
            let (at, second) = match sent {
                Sent::Moved => chip(ui, Chip { key: "review-newer", word: "Load new commits", tip: "Your comments move with their lines", off: None, on: false }, at.x - gap, row, area),
                _ => chip(ui, Chip { key: "review-hide", word: "Hide", tip: "Keeps your message", off: None, on: false }, at.x - gap, row, area),
            };
            _ = at;
            if second && *sent == Sent::Moved {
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
                    let k = c.mine().clone();
                    review::submit(&c.hub, &k, *sent == Sent::Moved);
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

    fn reach(&mut self, time: f32, f: &File, line: u32, left: bool) {
        let Some((d, _)) = self.mine().open.clone().filter(|o| o.0.left == left) else { return };
        let from = d.start.unwrap_or(d.line);
        let (a, b) = if line < from { (line, d.line) } else if line > d.line { (from, line) } else { return };
        if review::holds(&f.hunks, a, b, left) {
            self.change(time, |k| {
                if let Some((d, _)) = &mut k.open {
                    (d.start, d.line, d.text) = ((a < b).then_some(a), b, review::text_at(&f.hunks, b, left));
                }
            });
        }
    }

    fn nudge(&mut self, time: f32, f: &File, step: i32, wider: bool) {
        let Some((d, _)) = self.mine().open.clone().filter(|o| step != 0 && o.0.path == f.path) else { return };
        if wider {
            let to = if step < 0 { d.start.unwrap_or(d.line).saturating_sub(1) } else { d.line + 1 };
            return self.reach(time, f, to, d.left);
        }
        let spots: Vec<(u32, bool)> = f.hunks.iter().flat_map(review::walk).map(|l| if l.0 == '-' { (l.1, true) } else { (l.2, false) }).collect();
        let at = spots.iter().position(|s| *s == (d.line, d.left)).map_or(0, |i| (i as i32 + step).clamp(0, spots.len() as i32 - 1) as usize);
        if let Some(&(line, left)) = spots.get(at) {
            self.change(time, |k| {
                if let Some((d, _)) = &mut k.open {
                    (d.start, d.line, d.left, d.text) = (None, line, left, review::text_at(&f.hunks, line, left));
                }
            });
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
        let start = |line| Draft { path: f.path.clone(), left: false, start: None, line, text: review::text_at(&f.hunks, line, false), body: String::new() };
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
    fn a_sent_review_empties_the_drafts_and_a_failed_one_keeps_them() {
        let (mut ui, mut shell) = open();
        let message = shell.code.review.inputs.unwrap()[1];
        ui.set_input(message, "Nice");
        review::lock(&shell.code.review.hub).sent = Sent::Failed("offline".into());
        shell.tend_pull(&mut ui);
        assert_eq!(shell.code.review.mine().message, "Nice");
        review::lock(&shell.code.review.hub).sent = Sent::Done;
        shell.tend_pull(&mut ui);
        assert!(shell.code.review.mine().message.is_empty() && ui.inputs[message].text().is_empty());
        assert_eq!(review::lock(&shell.code.review.hub).sent, Sent::No);
    }
}
