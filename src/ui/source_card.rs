use super::*;
use crate::pulls::{self, Row as Pull};

const NONE: &str = "Nothing here yet. Pull requests and issues that your agents make, comment on, view or merge on GitHub show up here";
const HEADS: [&str; 3] = ["Time", "Project", "Number"];
const SYNC_SECS: f32 = 3.0;

#[derive(Default)]
pub struct Code {
    pub pulls: pulls::Hub,
    pub(super) review: review_card::Card,
    pub(super) issue: issue_card::Card,
    pub(super) trees: worktrees_card::Hub,
    pub(super) sorts: [Sort; 2],
    synced: Option<(f32, usize, u64)>,
}

impl Code {
    pub fn names(&self, each: &mut dyn FnMut(crate::privacy::Name)) {
        use crate::privacy::{Kind, Name};
        worktrees_card::lock(&self.trees).names(each);
        for r in &pulls::lock(&self.pulls).rows {
            if let Some((owner, name)) = r.repo.split_once('/') {
                each(Name::Text(Kind::Account, "", owner));
                each(Name::Text(Kind::Project, "", name));
            }
            each(Name::Text(Kind::Chat, &r.chat, &r.chat_title));
            each(Name::Dir(&r.home));
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sort {
    by: usize,
    up: bool,
}

#[derive(Default)]
pub(super) struct Line {
    pub key: String,
    pub text: String,
    pub about: String,
    pub side: String,
    pub tip: String,
    pub warn: bool,
    pub click: bool,
    pub chips: Vec<(&'static str, &'static str, &'static str)>,
    pub sort: (u64, String, u64),
}

pub(super) enum Press {
    Row(usize),
    Chip(usize, &'static str),
}

fn arranged(sort: Sort, head: &str, lines: &[Line]) -> Vec<usize> {
    use std::cmp::Reverse;
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_cached_key(|&i| {
        let (at, project, number) = &lines[i].sort;
        let (at, project) = (Reverse(*at), project.to_lowercase());
        match head {
            "Project" => (project, Reverse(0), at),
            "Number" => (String::new(), Reverse(*number), at),
            _ => (String::new(), at, Reverse(0)),
        }
    });
    if sort.up {
        order.reverse();
    }
    order
}

fn way(head: &str, up: bool) -> &'static str {
    match (head, up) {
        ("Project", false) => "A to Z",
        ("Project", true) => "Z to A",
        ("Number", false) => "highest first",
        ("Number", true) => "lowest first",
        (_, false) => "newest first",
        (_, true) => "oldest first",
    }
}

pub(super) fn listed(ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool, key: &str, (note, busy): (&str, bool), heads: &[&str], sort: &mut Sort, lines: &[Line], none: &str) -> Option<Press> {
    let (size, small, bar, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(ROW + 18.0));
    let view = ui.well(area);
    let top = Rect { x: view.x + ui.px(S8), w: view.w - ui.px(S16), h: bar, ..view };
    let mut right = top.x + top.w;
    for (i, word) in heads.iter().enumerate().rev().filter(|_| !lines.is_empty()) {
        let on = sort.by == i;
        let (w, caret) = (ui.measure(word, small, Font::Text), ui.px(14.0));
        let hit = Rect { x: right - w - caret, w: w + caret, ..top };
        let lit = on || ui.hovered(hit);
        ui.text_in(word, Rect { x: right - w, w, ..top }, small, if lit { TEXT } else { DIM }, Font::Text, Some(view));
        if on {
            ui.text_in(if sort.up { CHEVRON_UP } else { CHEVRON_DOWN }, hit, ui.px(9.0), TEXT, Font::Icon, Some(view));
        }
        let word = word.to_lowercase();
        let said = if on { format!("Sorted by {word}, {}", way(heads[i], sort.up)) } else { format!("Sort by {word}") };
        ui.hint(hit, &if on { format!("{said}. Click to turn it around") } else { said.clone() });
        ui.describe(format!("{key}-sort:{word}"), Role::Button, said, hit);
        if ui.clicked(hit) {
            (*sort, p.row) = (Sort { by: i, up: on && !sort.up }, None);
        }
        right = hit.x - ui.px(S8);
    }
    let lead = if busy { ui.row_orb(top, Some(view)) } else { 0.0 };
    let shown = ui.fit(note, small, Font::Text, right - top.x - lead);
    ui.text_in(&shown, Rect { x: top.x + lead, ..top }, small, DIM, Font::Text, Some(view));
    if shown != note {
        ui.hint(Rect { w: right - top.x, ..top }, note);
    }
    ui.describe(format!("{key}-note"), Role::Label, note, Rect { w: right - top.x, ..top });
    let list = Rect { y: view.y + bar, h: (view.h - bar).max(0.0), ..view };
    if lines.is_empty() {
        let room = list.w - ui.px(S16);
        let h = ui.wrapped_height(none, size, room);
        ui.wrapped(none, Vec2::new(top.x, list.y), size, DIM, Font::Text, room, Some(list));
        ui.describe(format!("{key}-none"), Role::Label, none, Rect { h, ..list }.intersect(&list));
        p.scroll.content = h;
        return None;
    }
    let order = arranged(*sort, heads.get(sort.by).copied().unwrap_or_default(), lines);
    let step = if focused { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
    if step != 0 {
        let at = p.row.map_or(if step > 0 { 0 } else { order.len() as i32 - 1 }, |r| (r as i32 + step).clamp(0, order.len() as i32 - 1)) as usize;
        p.row = Some(at);
        let (y, pos) = (at as f32 * row, p.scroll.target);
        p.scroll.target = pos.min(y).max(y + row - list.h);
    }
    let enter = focused && p.row.is_some() && ui.key(NamedKey::Enter);
    let mut press = None;
    let mut y = ui.scroll_top(&mut p.scroll, list, row * order.len() as f32);
    for (k, i) in order.into_iter().enumerate() {
        let l = &lines[i];
        let at = Rect::new(list.x, y, list.w, row);
        y += row;
        let shown = at.intersect(&list);
        if shown.h < 1.0 {
            continue;
        }
        let lit = focused && p.row == Some(k);
        if ui.hovered(shown) || lit {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let mut right = at.x + at.w - ui.px(S8);
        for (n, (icon, word, tip)) in l.chips.iter().enumerate().rev() {
            let name = format!("{}-{}", l.key, word.to_lowercase().replace(' ', "-"));
            let c = icon_chip(ui, &name, icon, right, Rect { y: at.y + ((row - bar) * 0.5).round(), h: bar, ..at }, list);
            right = c.x - ui.px(S8);
            ui.hint(c.intersect(&list), &format!("{word}\n{tip}"));
            ui.describe(name, Role::Button, format!("{word}: {}", l.text), c.intersect(&list));
            if ui.clicked(c.intersect(&list)) || (enter && lit && n == 0 && !l.click) {
                press = Some(Press::Chip(i, *word));
            }
        }
        let hit = Rect { w: (right - shown.x).max(0.0), ..shown };
        let x = at.x + ui.px(S8);
        let (first, second) = (Rect::new(x, at.y + ui.px(S4), right - x, ui.px(20.0)), Rect::new(x, at.y + ui.px(S4 + 19.0), right - x, ui.px(18.0)));
        let sw = ui.measure(&l.side, small, Font::Text);
        ui.text_in(&l.side, Rect { x: right - sw, w: sw, ..first }, small, DIM, Font::Text, Some(list));
        let text = ui.fit(&l.text, size, Font::Text, (first.w - sw - ui.px(S12)).max(0.0));
        ui.text_in(&text, first, size, if l.warn { RED } else { TEXT }, Font::Text, Some(list));
        let about = ui.fit(&l.about, small, Font::Text, second.w);
        ui.text_in(&about, second, small, DIM, Font::Text, Some(list));
        let cut = if text != l.text || about != l.about { format!("{}\n{}\n", l.text, l.about) } else { String::new() };
        let tip = format!("{cut}{}", l.tip);
        if !tip.is_empty() {
            ui.hint_row(hit, shown, tip.trim_end());
        }
        let spoken = [&l.text, &l.about, &l.side].into_iter().filter(|s| !s.is_empty()).map(String::as_str).collect::<Vec<_>>().join(", ");
        ui.describe(l.key.clone(), if l.click { Role::Button } else { Role::Label }, spoken, hit);
        if l.click && (ui.clicked(hit) || (enter && lit)) {
            press = Some(Press::Row(i));
        }
    }
    ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
    press
}

pub(super) fn since(now: u64, at: u64) -> String {
    match at {
        0 => String::new(),
        _ => format!("{} ago", inspect::ago(now.saturating_sub(at))),
    }
}

pub fn shown(a: &Agent) -> String {
    a.title.lines().next().filter(|t| !t.is_empty()).map_or("Untitled agent".into(), |t| crate::privacy::chat(&a.id, t).into_owned())
}

pub fn title(a: &Agent) -> String {
    a.title.lines().next().filter(|t| !t.is_empty()).unwrap_or("Untitled agent").to_string()
}

pub(super) fn url(r: &Pull) -> String {
    format!("https://github.com/{}/{}/{}", r.repo, if r.issue { "issues" } else { "pull" }, r.number)
}

pub(super) fn to(r: &Pull) -> dashboard::Go {
    if r.issue { dashboard::Go::Link(url(r)) } else { dashboard::Go::Pull(r.repo.clone(), r.number, r.home.clone()) }
}

impl Shell {
    pub fn toggle_source(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.source && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { source: true, ..Panel::default() });
    }

    pub(super) fn note_code(&mut self, time: f32, store: &Store) {
        if let Some((ok, said)) = worktrees_card::lock(&self.code.trees).said.pop() {
            (self.notice_ok, self.notice) = (ok, Some(said));
        }
        if self.repos.demo.is_some() || self.code.synced.is_some_and(|s| time - s.0 < SYNC_SECS) {
            return;
        }
        let touched = || store.agents.iter().flat_map(|a| a.pulls.iter().filter(|t| t.number > 0).map(move |t| (a, t)));
        let now = (touched().count(), touched().map(|t| t.1.at).max().unwrap_or(0));
        let same = self.code.synced.is_some_and(|s| (s.1, s.2) == now);
        self.code.synced = Some((time, now.0, now.1));
        if same {
            return;
        }
        let found = touched().map(|(a, t)| {
            let mut root = a;
            while let Some(p) = root.parent.as_deref().and_then(|p| store.get(p)) {
                root = p;
            }
            pulls::Found { touch: t.clone(), folder: a.folder.clone(), home: root.home.clone(), chat: root.id.clone(), chat_title: title(root) }
        });
        pulls::sync(&self.code.pulls, found.collect());
    }

    pub(super) fn known_pulls(&self) -> (Vec<Pull>, bool, Option<String>, bool) {
        let demo = self.repos.demo.is_some();
        if !demo {
            pulls::refresh(&self.code.pulls);
        }
        let l = pulls::lock(&self.code.pulls);
        (if demo { pulls::demo() } else { l.rows.iter().filter(|r| r.state != pulls::GONE).cloned().collect() }, l.busy, l.error.clone(), l.loaded || demo || cfg!(test))
    }

    pub(super) fn source_card(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        let demo = self.repos.demo.is_some();
        let (rows, busy, error, loaded) = self.known_pulls();
        let now = crate::context::now();
        let lines: Vec<Line> = rows
            .iter()
            .map(|r| {
                let project = super::super::sessions::group_name(&self.config, &r.home);
                let chat = v.store.get(&r.chat).map_or_else(|| crate::privacy::chat(&r.chat, &r.chat_title).into_owned(), shown);
                let what = if r.issue { "Issue" } else { "Pull request" };
                let about = [r.state.as_str(), &project, &r.did, &chat].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                let chat = (!r.chat.is_empty()).then_some((CHATS, "Open chat", "Opens the chat that last worked on it"));
                let chips = chat.into_iter().chain((!r.issue).then_some((GLOBE, "Open on GitHub", "Opens it in your browser"))).collect();
                Line { key: format!("pull:{}#{}", r.repo, r.number), text: format!("#{} {}", r.number, if r.title.is_empty() { what.into() } else { crate::privacy::title(&r.title) }), about, side: since(now, r.at), tip: format!("{what} in {}. {}", crate::privacy::repo(&r.repo), if r.issue { "Opens it on GitHub" } else { "Opens it here to read and review" }), click: true, chips, sort: (r.at, project, r.number), ..Line::default() }
            })
            .collect();
        let note = match &error {
            Some(e) => format!("Titles and states could not be read: {e}"),
            None => ui.counted("source:count", [rows.len() as f64], |[n]| inspect::plural(n as usize, "pull request or issue").replace("or issues", "and issues").replace("request and", "requests and")),
        };
        let none = if loaded { NONE } else { "Looking for pull requests and issues…" };
        let note = if rows.is_empty() { "Pull requests and issues" } else { &note };
        match listed(ui, p, area, focused, "source", (note, busy), &HEADS, &mut self.code.sorts[0], &lines, none)? {
            Press::Row(i) if !rows[i].issue => self.went = Some(to(&rows[i])),
            Press::Row(i) | Press::Chip(i, "Open on GitHub") if demo => (self.notice_ok, self.notice) = (true, Some(format!("The demo opens nothing: {}", url(&rows[i])))),
            Press::Row(i) | Press::Chip(i, "Open on GitHub") => ui.link = Some(url(&rows[i])),
            Press::Chip(i, _) => {
                let id = rows[i].chat.clone();
                p.closing = !p.pinned;
                return self.bring(ui, v.store, id);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_sorts_by_time_project_and_number_and_turns_around() {
        let line = |at, project: &str, n| Line { sort: (at, project.into(), n), ..Line::default() };
        let lines = [line(5, "web", 2), line(9, "Api", 30), line(7, "web", 4)];
        let order = |by: usize, up| arranged(Sort { by, up }, HEADS[by], &lines);
        assert_eq!([order(0, false), order(0, true)], [[1, 2, 0], [0, 2, 1]]);
        assert_eq!([order(1, false), order(1, true)], [[1, 2, 0], [0, 2, 1]], "newest first inside a project");
        assert_eq!([order(2, false), order(2, true)], [[1, 2, 0], [0, 2, 1]]);
    }
}
