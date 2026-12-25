use super::review_card::{Chip, chip, text_box};
use super::*;
use crate::privacy::{account, label, milestone};
use crate::issue::{self, Facts, Form, Place, Sent};
use crate::review;
use std::sync::Arc;

pub(super) const SIZE: [f32; 2] = [820.0, 760.0];
const STORE: &str = "issue.json";
const SAVE_SECS: f32 = 1.0;
const NO_REMOTE: &str = "None of your projects has a GitHub remote. Add one with git remote add origin, then open this again";
const NOT_YOURS: &str = "Only people who can sort issues in this repository can set this";

#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Spot {
    Repo,
    Template,
    #[default]
    Title,
    Body,
    Labels,
    People,
    Milestone,
}

const SPOTS: [Spot; 7] = [Spot::Repo, Spot::Template, Spot::Title, Spot::Body, Spot::Labels, Spot::People, Spot::Milestone];

impl Spot {
    fn key(self) -> &'static str {
        match self {
            Spot::Repo => "issue-repo",
            Spot::Template => "issue-template",
            Spot::Title => "issue-title",
            Spot::Body => "issue-body",
            Spot::Labels => "issue-labels",
            Spot::People => "issue-people",
            Spot::Milestone => "issue-milestone",
        }
    }
}

#[derive(Default)]
pub struct Card {
    pub(super) hub: issue::Hub,
    pub(super) form: Option<Form>,
    here: Option<PathBuf>,
    inputs: Option<[usize; 2]>,
    at: Spot,
    fitted: Option<Arc<Facts>>,
    clearing: bool,
    seen: bool,
    warned: bool,
    dirty: Option<f32>,
}

impl Card {
    fn save(&mut self, wait: bool) {
        if let (Some(f), true) = (&self.form, self.dirty.take().is_some() || review::unsaved(STORE).is_some()) {
            review::keep(STORE, issue::render(f), wait);
        }
    }

    pub(super) fn flush(&mut self, ui: &Ui, demo: bool) {
        self.read(ui);
        if !demo {
            self.save(true);
        }
    }

    pub(super) fn focus_key(&self) -> &'static str {
        self.at.key()
    }

    fn read(&mut self, ui: &Ui) {
        let (Some(f), Some([title, body])) = (&mut self.form, self.inputs) else { return };
        let (title, body) = (ui.inputs[title].text(), ui.inputs[body].text());
        if (&f.title, &f.body) != (&title, &body) {
            (f.title, f.body, self.clearing) = (title, body, false);
            self.dirty.get_or_insert(ui.time);
        }
    }

    fn fill(&mut self, ui: &mut Ui) {
        let [title, body] = *self.inputs.get_or_insert_with(|| [ui.new_input(), ui.new_input()]);
        let f = self.form.get_or_insert_with(Form::default);
        ui.set_input(title, &f.title);
        ui.set_input(body, &f.body);
    }

    fn choose(&mut self, repo: &str, time: f32) {
        let f = self.form.get_or_insert_with(Form::default);
        if f.repo != repo {
            (f.repo, self.fitted) = (repo.into(), None);
            self.dirty.get_or_insert(time);
        }
    }
}

struct Pick<'a> {
    spot: Spot,
    word: String,
    tip: &'a str,
    off: Option<&'a str>,
}

fn picker(ui: &mut Ui, p: Pick, at: Rect, lit: bool) -> bool {
    let (size, pad, caret) = (ui.px(13.0), ui.px(S8), ui.px(S16));
    let hot = p.off.is_none() && ui.hovered(at);
    ui.fill(at, ui.px(ROUND), if hot { KEY_HOVER } else { super::super::KEY });
    let tone = if p.off.is_some() { [DIM[0], DIM[1], DIM[2], 110] } else { TEXT };
    let shown = ui.fit(&p.word, size, Font::Text, at.w - pad * 2.0 - caret);
    ui.text_in(&shown, Rect { x: at.x + pad, ..at }, size, tone, Font::Text, Some(at));
    ui.text_in(CHEVRON_DOWN, Rect { x: at.x + at.w - pad - ui.px(10.0), ..at }, ui.px(9.0), if p.off.is_some() { tone } else { DIM }, Font::Icon, Some(at));
    let tip = p.off.unwrap_or(p.tip);
    ui.hint(at, &if shown == p.word { tip.to_string() } else { format!("{}\n{tip}", p.word) });
    let node = ui.access.len();
    ui.describe(p.spot.key(), Role::Button, format!("{}. {tip}", p.word), at);
    ui.access[node].value = p.off.map(|_| "unavailable".into());
    if lit {
        ui.focus(at, ui.px(ROUND));
    }
    p.off.is_none() && (ui.clicked(at) || (lit && ui.key(NamedKey::Enter)))
}

fn repos(places: &[Place]) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    places.iter().for_each(|p| if !out.contains(&p.repo.as_str()) { out.push(&p.repo) });
    out
}

fn short(name: &str) -> String {
    crate::pr::clean(name, 80)
}

fn ticked(on: bool, name: &str) -> String {
    if on { format!("{} {CHECK}", short(name)) } else { short(name) }
}

fn toggle<T: PartialEq>(list: &mut Vec<T>, one: T) {
    match list.iter().position(|x| *x == one) {
        Some(i) => drop(list.remove(i)),
        None => list.push(one),
    }
}

impl Shell {
    pub fn open_issue(&mut self, ui: &mut Ui, title: &str, folder: Option<PathBuf>) {
        let demo = self.repos.demo.is_some();
        let here = folder.or_else(|| self.config.folder.clone());
        let mut folders: Vec<PathBuf> = here.iter().cloned().collect();
        folders.extend(self.projects().into_iter().filter(|f| Some(f) != here.as_ref()));
        let c = &mut self.code.issue;
        c.read(ui);
        let mut bad = None;
        let f = c.form.get_or_insert_with(|| {
            let text = if demo { None } else { review::fetch(STORE).unwrap_or_else(|e| { bad = Some(e); None }) };
            text.map_or(Form::default(), |t| issue::parse(&t))
        });
        let blank = f.title.trim().is_empty() && f.body.trim().is_empty() && f.posted.is_empty();
        if blank {
            *f = Form { title: title.into(), ..Form::default() };
            c.dirty = Some(ui.time);
        } else if !title.is_empty() && f.title.trim().is_empty() {
            f.title = title.into();
        }
        let doubt = !f.posted.is_empty();
        let other = !title.is_empty() && f.title != title;
        (c.here, c.at, c.clearing, c.fitted) = (here, if f.title.is_empty() { Spot::Title } else { Spot::Body }, false, None);
        c.fill(ui);
        {
            let mut l = issue::lock(&c.hub);
            if matches!(l.sent, Sent::Done(..)) && (c.seen || !title.is_empty()) {
                l.sent = Sent::No;
            } else if doubt && l.sent == Sent::No {
                l.sent = Sent::Unsure;
            }
            if demo {
                l.places = crate::pulls::demo().into_iter().map(|r| Place { repo: r.repo, folder: r.home }).collect();
            }
        }
        if !demo && !cfg!(test) {
            issue::look(&c.hub, folders);
        }
        self.focus_on(ui, "", Panel { issue: true, ..Panel::default() });
        if other {
            (self.notice_ok, self.notice) = (true, Some("An issue you did not create yet is still here. Create or clear it first".into()));
        }
        if bad.is_some() {
            (self.notice_ok, self.notice) = (false, bad);
        }
        let repo = self.code.issue.form.as_ref().map_or(String::new(), |f| f.repo.clone());
        if !repo.is_empty() {
            self.learn_repo(&repo);
        }
    }

    pub(super) fn issue_chip(&mut self, ui: &mut Ui, row: Rect, pin: Rect) -> Rect {
        let (at, hit) = chip(ui, Chip { key: "source-new-issue", word: "New issue", tip: "Write a GitHub issue for one of your projects", off: None, on: false }, pin.x - ui.px(S8), Rect { y: row.y + ((row.h - ui.px(ROW)) * 0.5).round(), h: ui.px(ROW), ..row }, row);
        if hit {
            self.went = Some(dashboard::Go::Issue);
        }
        at
    }

    fn learn_repo(&mut self, repo: &str) {
        let c = &self.code.issue;
        if self.repos.demo.is_some() || cfg!(test) {
            issue::lock(&c.hub).facts = Some(Arc::new(issue::demo(repo)));
        } else {
            issue::learn(&c.hub, repo);
        }
    }

    pub(super) fn tend_issue(&mut self, ui: &mut Ui) {
        let demo = self.repos.demo.is_some();
        let c = &mut self.code.issue;
        if c.form.is_none() {
            return;
        }
        c.read(ui);
        let (place, facts, done, news) = {
            let mut l = issue::lock(&c.hub);
            let place = issue::first(&l.places, c.here.as_deref().unwrap_or(Path::new("")), !l.looking).map(|p| p.repo.clone());
            (place, l.facts.clone(), matches!(l.sent, Sent::Done(..)), std::mem::take(&mut l.news).then(|| l.sent.clone()))
        };
        if let Some(sent) = news {
            let name = c.form.as_ref().map_or(String::new(), |f| f.repo.clone());
            let name = crate::privacy::repo(&name);
            let first = if c.form.as_ref().is_some_and(|f| f.posted.len() > 1) { ". The first one may already be there" } else { "" };
            let said = match &sent {
                Sent::Done(repo, number, _) => format!("Issue #{number} is created in {}", crate::privacy::repo(repo)),
                Sent::Failed(e) => format!("Your issue for {name} was not created. {e}{first}"),
                _ => format!("{}, so your issue for {name} may or may not be there. Open it to choose", review::SILENT),
            };
            c.seen = self.open && self.panels.iter().any(|p| p.issue && !p.closing);
            if !c.seen {
                (self.notice_ok, self.notice) = (done, Some(said));
            }
            c.form.iter_mut().for_each(|f| f.end(&sent));
            c.dirty = Some(f32::MIN);
        }
        let bad = review::unsaved(STORE);
        if let Some(e) = bad.as_ref().filter(|_| !c.warned) {
            (self.notice_ok, self.notice) = (false, Some(e.clone()));
        }
        c.warned = bad.is_some();
        let blank = c.form.as_ref().is_some_and(|f| f.repo.is_empty());
        if let Some(repo) = place.filter(|_| blank && !done) {
            c.choose(&repo, ui.time);
            self.learn_repo(&repo);
        }
        let c = &mut self.code.issue;
        let Some(f) = &mut c.form else { return };
        if done && *f != Form::default() {
            *f = Form::default();
            c.dirty = Some(f32::MIN);
            c.fill(ui);
        } else if let Some(x) = facts.filter(|x| x.repo == f.repo && !c.fitted.as_ref().is_some_and(|o| Arc::ptr_eq(o, x))) {
            if issue::fit(f, &x) {
                c.dirty.get_or_insert(ui.time);
            }
            c.fitted = Some(x);
        }
        if !demo && c.dirty.is_some_and(|t| ui.time - t > SAVE_SECS) {
            c.save(false);
        }
    }

    pub(super) fn issue_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        let demo = self.repos.demo.is_some();
        let (places, looking, facts, busy, error, sent, reason) = {
            let (l, none) = (issue::lock(&self.code.issue.hub), Form::default());
            let f = self.code.issue.form.as_ref().unwrap_or(&none);
            (l.places.clone(), l.looking, l.facts.clone().filter(|x| x.repo == f.repo), l.busy, l.error.clone(), l.sent.clone(), issue::unready(&l, f))
        };
        if let Sent::Done(repo, number, title) = &sent {
            self.code.issue.seen = true;
            return self.issue_made(ui, (repo, *number, title), area, focused);
        }
        let (row, gap, small, size) = (ui.px(ROW), ui.px(S8), ui.px(12.0), ui.px(13.0));
        let Some([title, body]) = self.code.issue.inputs else { return };
        let Some(form) = self.code.issue.form.clone() else { return };
        let sending = sent == Sent::Busy;
        let templates = facts.as_ref().map_or(0, |f| f.templates.len());
        let open = p.menu.as_ref().is_some_and(|m| !m.2.closing);
        let live = focused && !open && !sending;
        let mut submit = false;
        if live {
            if ui.key(NamedKey::Tab) {
                let spots: Vec<Spot> = SPOTS.into_iter().filter(|s| *s != Spot::Template || templates > 0).collect();
                let at = spots.iter().position(|s| *s == self.code.issue.at).unwrap_or(0);
                self.code.issue.at = spots[(at + if ui.input.mods.shift_key() { spots.len() - 1 } else { 1 }) % spots.len()];
            }
            submit = ui.input.mods.control_key() && ui.key(NamedKey::Enter);
            if self.code.issue.at == Spot::Title && ui.key(NamedKey::Enter) {
                self.code.issue.at = Spot::Body;
            }
        }
        let at = self.code.issue.at;
        let lit = |s: Spot| live && at == s;
        let mut opened = None;

        let box_h = row - ui.px(S4);
        let two = Rect { h: box_h, ..area };
        let half = if templates > 0 { ((area.w - gap) * 0.6).round() } else { area.w };
        let word = match form.repo.as_str() {
            "" if looking => "Looking for your repositories…".to_string(),
            "" => "No repository".into(),
            r => crate::privacy::repo(r),
        };
        let off = if sending { Some("The issue is being sent") } else if places.is_empty() { Some(if looking { "Your projects are still being read" } else { NO_REMOTE }) } else { None };
        let r = Rect { w: half, ..two };
        if picker(ui, Pick { spot: Spot::Repo, word, tip: "The repository that gets the issue", off }, r, lit(Spot::Repo)) {
            opened = Some((Spot::Repo, r));
        }
        if templates > 0 {
            let r = Rect { x: area.x + half + gap, w: area.w - half - gap, ..two };
            if picker(ui, Pick { spot: Spot::Template, word: "Template".into(), tip: "Fills in the description. Text you wrote stays above it", off: sending.then_some("The issue is being sent") }, r, lit(Spot::Template)) {
                opened = Some((Spot::Template, r));
            }
        }
        let mut y = area.y + box_h + gap;

        let line = (size * LINE).round();
        let h = ui.inputs[title].lines().clamp(1, if area.h < ui.px(260.0) { 1 } else { 3 }) as f32 * line + gap * 2.0;
        let r = Rect { y, h, ..area };
        if text_box(ui, title, r, area, lit(Spot::Title), "Title", Spot::Title.key()) && !sending {
            self.code.issue.at = Spot::Title;
        }
        y += h + gap;

        let missing = !form.repo.is_empty() && !places.iter().any(|p| Some(&p.folder) == self.code.issue.here.as_ref()) && !looking;
        let here = self.code.issue.here.as_deref().and_then(crate::config::folder_shown).filter(|_| missing && !demo);
        let doubt = !sending && !form.posted.is_empty();
        let (said, bad) = match (&sent, &error, reason) {
            (Sent::Failed(e), ..) if doubt => (format!("Not created again. {e}. The first one may or may not be there: look at the repository's issues first"), true),
            _ if doubt => (format!("{}, so the issue may or may not be there. Look at the repository's issues first", review::SILENT), true),
            (Sent::Failed(e), ..) => (format!("Not created. {e}. Your text is kept"), true),
            (Sent::Busy, ..) => ("Creating the issue…".into(), false),
            (_, Some(e), _) => (e.clone(), true),
            _ if self.code.issue.warned => (review::unsaved(STORE).unwrap_or_default(), true),
            _ if form.repo.is_empty() && !looking => (NO_REMOTE.into(), true),
            _ if facts.as_ref().is_some_and(|f| !f.shut.is_empty()) => (facts.as_ref().map_or("", |f| f.shut).into(), true),
            _ if busy || form.repo.is_empty() => ("Reading the repository…".into(), false),
            _ => (here.map_or(String::new(), |n| format!("{n} has no GitHub remote")), false),
        };
        let foot = area.y + area.h - row;
        let note = if bad { ui.wrapped_height(&said, small, area.w) + gap } else { 0.0 };
        let above = bad && foot - gap * 2.0 - note - box_h - y >= line + gap * 2.0;
        let note = if above { note } else { 0.0 };
        let picks = foot - gap - note - box_h;
        let r = Rect { y, h: (picks - gap - y).max(line + gap * 2.0), ..area };
        if text_box(ui, body, r, area, lit(Spot::Body), "Description, in Markdown", Spot::Body.key()) && !sending {
            self.code.issue.at = Spot::Body;
        }

        let third = ((area.w - gap * 2.0) / 3.0).floor();
        let sorts = facts.as_ref().is_some_and(|f| f.sorts);
        let off = |empty: bool, none: &'static str| match &facts {
            _ if sending => Some("The issue is being sent"),
            None => Some("The repository is not loaded"),
            Some(_) if !sorts => Some(NOT_YOURS),
            Some(_) if empty => Some(none),
            _ => None,
        };
        let list = |names: &[String], none: &str, face: fn(&str) -> std::borrow::Cow<'_, str>| if names.is_empty() { none.to_string() } else { names.iter().map(|n| short(&face(n))).collect::<Vec<_>>().join(", ") };
        let f = facts.as_deref();
        let chosen = form.milestone.and_then(|m| f?.milestones.iter().find(|x| x.0 == m)).map_or("Milestone".to_string(), |m| milestone(&m.1).into_owned());
        let row_of = [
            Pick { spot: Spot::Labels, word: list(&form.labels, "Labels", label), tip: "Labels for the issue", off: off(f.is_some_and(|f| f.labels.is_empty()), "This repository has no labels") },
            Pick { spot: Spot::People, word: list(&form.people, "Assignees", account), tip: "Who works on it", off: off(f.is_some_and(|f| f.people.is_empty()), "Nobody can be assigned here") },
            Pick { spot: Spot::Milestone, word: chosen, tip: "The milestone it belongs to", off: off(f.is_some_and(|f| f.milestones.is_empty()), "This repository has no open milestone") },
        ];
        for (i, pick) in row_of.into_iter().enumerate() {
            let (r, spot) = (Rect::new(area.x + i as f32 * (third + gap), picks, third, box_h), pick.spot);
            if picker(ui, pick, r, lit(spot)) {
                opened = Some((spot, r));
            }
        }

        let bar = Rect { y: foot, h: row, ..area };
        if above {
            let r = Rect { y: foot - note, h: note, ..area };
            ui.wrapped(&said, Vec2::new(r.x, r.y), small, if doubt { super::super::AMBER } else { RED }, Font::Text, area.w, Some(area));
            ui.describe("issue-said", Role::Label, said.clone(), r);
        }
        let (r, go) = chip(ui, Chip { key: "issue-create", word: if sending { "Creating…" } else if doubt { "Create again" } else { "Create issue" }, tip: "Sends it to GitHub (Ctrl+Enter)", off: reason, on: reason.is_none() && !doubt }, area.x + area.w, bar, area);
        let mut left = r.x - gap;
        if error.is_some() && !form.repo.is_empty() {
            let (r, again) = chip(ui, Chip { key: "issue-again", word: "Try again", tip: "Reads the repository again", off: busy.then_some("It is loading"), on: false }, left, bar, area);
            left = r.x - gap;
            if again {
                self.learn_repo(&form.repo);
            }
        }
        if doubt {
            let (r, hit) = chip(ui, Chip { key: "issue-there", word: "It is there", tip: "Removes what was sent from this form", off: None, on: false }, left, bar, area);
            left = r.x - gap;
            if hit {
                self.issue_there(ui);
            }
        } else if !(form.title.is_empty() && form.body.is_empty()) && !sending {
            let sure = self.code.issue.clearing;
            let (r, hit) = chip(ui, Chip { key: "issue-clear", word: if sure { "Clear it?" } else { "Clear" }, tip: if sure { "Click again to delete this text" } else { "Empties the form" }, off: None, on: sure }, left, bar, area);
            left = r.x - gap;
            if hit && sure {
                self.wipe_issue(ui);
            } else if hit {
                self.code.issue.clearing = true;
            }
        }
        if !above && !said.is_empty() {
            let r = Rect { w: (left - area.x).max(0.0), ..bar };
            if (sending || busy) && !bad {
                ui.loading(&said, r, small, DIM, Some(r));
            } else {
                let text = ui.fit(&said, small, Font::Text, r.w);
                ui.text_in(&text, r, small, if doubt { super::super::AMBER } else if bad { RED } else { DIM }, Font::Text, Some(r));
                if text != said {
                    ui.hint(r, &said);
                }
            }
            ui.describe("issue-said", Role::Label, said, r);
        }
        if (go || submit) && reason.is_none() {
            if demo {
                issue::lock(&self.code.issue.hub).sent = Sent::Done(form.repo.clone(), 43, form.title.trim().into());
            } else if issue::create(&self.code.issue.hub, &form) {
                let c = &mut self.code.issue;
                (c.seen, c.dirty) = (false, Some(f32::MIN));
                c.form.iter_mut().for_each(|f| f.posted.push((form.title.clone(), form.body.clone())));
            }
        } else if submit {
            (self.notice_ok, self.notice) = (false, reason.map(String::from));
        }
        if let Some((spot, r)) = opened {
            self.code.issue.at = spot;
            p.menu = Some((spot as usize, r, Menu::default()));
        }
        self.issue_menu(ui, p, &places, facts.as_deref(), focused && !sending);
    }

    fn issue_menu(&mut self, ui: &mut Ui, p: &mut Panel, places: &[Place], facts: Option<&Facts>, live: bool) {
        let Some((k, anchor, mut menu)) = p.menu.take() else { return };
        let (spot, none) = (SPOTS[k.min(SPOTS.len() - 1)], Facts::default());
        let (facts, Some(form)) = (facts.unwrap_or(&none), self.code.issue.form.as_mut()) else { return };
        let names = repos(places);
        let items: Vec<String> = match spot {
            Spot::Repo => names.iter().map(|r| ticked(*r == form.repo, &crate::privacy::repo(r))).collect(),
            Spot::Template => facts.templates.iter().map(|t| if t.about.is_empty() { t.name.clone() } else { format!("{}\t{}", t.name, t.about) }).collect(),
            Spot::Labels => facts.labels.iter().map(|(l, about)| ticked(form.labels.contains(l), &label(l)) + &if about.is_empty() || crate::privacy::on() { String::new() } else { format!("\t{about}") }).collect(),
            Spot::People => facts.people.iter().map(|p| ticked(form.people.contains(p), &account(p))).collect(),
            _ => std::iter::once(ticked(form.milestone.is_none(), "No milestone")).chain(facts.milestones.iter().map(|m| ticked(form.milestone == Some(m.0), &milestone(&m.1)))).collect(),
        };
        let picked = ui.menu(&mut menu, anchor, matches!(spot, Spot::Labels | Spot::People | Spot::Milestone), anchor.w, &items).filter(|_| !menu.closing);
        let mut repo = None;
        if let Some(i) = picked {
            self.code.issue.dirty.get_or_insert(ui.time);
            menu.closing = !matches!(spot, Spot::Labels | Spot::People);
            match spot {
                Spot::Repo => repo = names.get(i).map(|r| r.to_string()),
                Spot::Template => {
                    issue::apply(form, &facts.templates[i], &facts.templates);
                    issue::fit(form, facts);
                    self.code.issue.at = Spot::Body;
                }
                Spot::Labels => toggle(&mut form.labels, facts.labels[i].0.clone()),
                Spot::People => toggle(&mut form.people, facts.people[i].clone()),
                _ => form.milestone = i.checked_sub(1).map(|i| facts.milestones[i].0),
            }
            if spot == Spot::Template {
                self.code.issue.fill(ui);
            }
        } else if !menu.closing && (!live || ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) {
            menu.closing = true;
        }
        if let Some(r) = repo {
            self.code.issue.choose(&r, ui.time);
            self.learn_repo(&r);
        }
        if !menu.done() {
            p.menu = Some((k, anchor, menu));
        }
    }

    fn issue_there(&mut self, ui: &mut Ui) {
        let c = &mut self.code.issue;
        c.read(ui);
        c.form.iter_mut().for_each(Form::landed);
        (c.at, c.dirty) = (Spot::Title, Some(f32::MIN));
        c.fill(ui);
        issue::lock(&c.hub).sent = Sent::No;
    }

    fn wipe_issue(&mut self, ui: &mut Ui) {
        let c = &mut self.code.issue;
        let repo = c.form.take().map_or(String::new(), |f| f.repo);
        (c.form, c.clearing, c.at, c.dirty) = (Some(Form { repo, ..Form::default() }), false, Spot::Title, Some(f32::MIN));
        c.fill(ui);
        issue::lock(&c.hub).sent = Sent::No;
    }

    fn issue_made(&mut self, ui: &mut Ui, (repo, number, title): (&str, u64, &str), area: Rect, focused: bool) {
        let (row, size, big) = (ui.px(ROW), ui.px(13.0), ui.px(20.0));
        let head = format!("#{number} {}", crate::privacy::title(title));
        let h = ui.wrapped_height(&head, big, area.w);
        ui.selectable(&head, Vec2::new(area.x, area.y), big, TEXT, Font::Title, area.w, Some(area));
        ui.describe("issue-made", Role::Heading, format!("Created {head} in {repo}"), Rect { h, ..area }.intersect(&area));
        let r = Rect { y: area.y + h + ui.px(S4), h: ui.px(ROW_LIST), ..area };
        ui.text_in(CHECK, r, ui.px(11.0), super::super::ADDED, Font::Icon, Some(area));
        let said = ui.fit(&format!("Created in {repo}"), size, Font::Text, area.w - ui.px(S24));
        ui.text_in(&said, Rect { x: r.x + ui.px(S24), ..r }, size, DIM, Font::Text, Some(area));
        let bar = Rect { y: r.y + r.h + ui.px(S16), h: row, ..area };
        let url = format!("https://github.com/{repo}/issues/{number}");
        let w = ui.measure("Open on GitHub", ui.px(12.0), Font::Text) + ui.px(S24);
        let (at, open) = chip(ui, Chip { key: "issue-open", word: "Open on GitHub", tip: &url, off: None, on: false }, area.x + w, bar, area);
        let w = ui.measure("New issue", ui.px(12.0), Font::Text) + ui.px(S24);
        let (_, again) = chip(ui, Chip { key: "issue-new", word: "New issue", tip: "", off: None, on: false }, at.x + at.w + ui.px(S8) + w, bar, area);
        if open || (focused && ui.key(NamedKey::Enter)) {
            if self.repos.demo.is_some() {
                (self.notice_ok, self.notice) = (true, Some(format!("The demo opens nothing: {url}")));
            } else {
                ui.link = Some(url);
            }
        } else if again {
            let here = self.code.issue.here.clone();
            self.wipe_issue(ui);
            self.open_issue(ui, "", here);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_is_kept_until_it_is_created_or_cleared_and_the_current_project_comes_first() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let place = |repo: &str, folder: &str| Place { repo: repo.into(), folder: folder.into() };
        issue::lock(&shell.code.issue.hub).places = vec![place("joe/web", "/work/web"), place("joe/api", "/work/api")];
        shell.open_issue(&mut ui, "Paste crashes", Some("/work/api".into()));
        shell.tend_issue(&mut ui);
        let form = |s: &Shell| s.code.issue.form.clone().unwrap();
        assert!(form(&shell).repo == "joe/api" && form(&shell).title == "Paste crashes" && shell.code.issue.at == Spot::Body);
        let [title, body] = shell.code.issue.inputs.unwrap();
        ui.set_input(body, "Every time");
        shell.open_issue(&mut ui, "Another", Some("/work/web".into()));
        shell.tend_issue(&mut ui);
        assert!(form(&shell).body == "Every time" && form(&shell).title == "Paste crashes" && form(&shell).repo == "joe/api" && shell.notice.is_some());
        issue::lock(&shell.code.issue.hub).sent = Sent::Failed("offline".into());
        shell.tend_issue(&mut ui);
        assert_eq!(ui.inputs[title].text(), "Paste crashes", "a failure keeps the form");
        let end = |s: &Shell, sent| {
            let mut l = issue::lock(&s.code.issue.hub);
            (l.sent, l.news) = (sent, true);
        };
        (shell.open, shell.notice) = (false, None);
        shell.code.issue.form.as_mut().unwrap().posted.push(("Paste crashes".into(), "Every time".into()));
        end(&shell, Sent::Unsure);
        shell.tend_issue(&mut ui);
        assert!(form(&shell).posted.len() == 1 && shell.notice.take().is_some_and(|n| n.contains("may or may not be there")));
        issue::lock(&shell.code.issue.hub).sent = Sent::No;
        shell.open_issue(&mut ui, "", None);
        assert_eq!(issue::lock(&shell.code.issue.hub).sent, Sent::Unsure, "the doubt is still there after a restart");
        ui.set_input(body, "Every time, and on Linux");
        shell.issue_there(&mut ui);
        assert!(ui.inputs[body].text() == ", and on Linux" && ui.inputs[title].text().is_empty() && form(&shell).posted.is_empty());
        ui.set_input(title, "Paste crashes");
        shell.open = false;
        end(&shell, Sent::Done("joe/api".into(), 7, "Paste crashes".into()));
        shell.tend_issue(&mut ui);
        assert!(form(&shell) == Form::default() && ui.inputs[title].text().is_empty() && shell.notice.take().is_some_and(|n| n.contains("#7")));
        shell.open_issue(&mut ui, "", None);
        assert!(matches!(issue::lock(&shell.code.issue.hub).sent, Sent::Done(..)), "the number is shown once when the card was closed");
        shell.code.issue.seen = true;
        shell.open_issue(&mut ui, "", Some("/work/web".into()));
        shell.tend_issue(&mut ui);
        assert!(form(&shell).repo == "joe/web" && issue::lock(&shell.code.issue.hub).sent == Sent::No, "opening it again starts a new one");
    }
}
